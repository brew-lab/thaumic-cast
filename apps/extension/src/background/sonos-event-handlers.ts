/**
 * Sonos Event Handlers Module
 *
 * Routes and handles Sonos events from the desktop app.
 *
 * Responsibilities:
 * - Process each event type
 * - Trigger side effects (stopping casts on source change)
 * - Update state via sonos-state module
 * - Notify popup of changes
 *
 * Dependencies:
 * - sonos-state: for state updates
 * - session-manager: for session lookups
 * - transport-states: for the transport states that count
 */

import { createLogger } from '@thaumic-cast/shared';
import type {
  BroadcastEvent,
  PlaybackSession,
  SonosStateSnapshot,
  TransportState,
  LatencyBroadcastEvent,
} from '@thaumic-cast/protocol';
import {
  updateGroups,
  updateVolume,
  updateMute,
  updateVolumeFixed,
  getSonosState,
  addRemoteSession,
  removeRemoteSessions,
} from './sonos-state';
import {
  addToSession,
  getAllSessions,
  getSession,
  getSessionBySpeakerIp,
  getSessionByStreamId,
  isOwnStream,
  removeSession,
  removeSpeakerFromSession,
  undoRemoval,
  keepLeftSpeakers,
  type ActiveCastSession,
} from './session-manager';
import { notifyPopup } from './notification-service';
import {
  castRoomsOf,
  recordCastEnded,
  recordSpeakerLeft,
  recordStopFailed,
  speakerNameOf,
} from './away-log';
import { offscreenBroker } from './offscreen-broker';
import { noteLeft, noteStarted } from './pending-starts';
import type { CastAutoStopReason } from '../lib/message-schemas';
import { noop } from '../lib/noop';
import {
  CompanionAudioSchema,
  HEAD_START_MS_MAX,
  isRemoteSession,
  JITTER_BUFFER_MS_MAX,
  roomsOf,
  SpeakerRemovalReasonSchema,
  StreamEventSchema,
  type Room,
  type SpeakerRemovalReason,
} from '@thaumic-cast/protocol';
import { applyIngestGapsEvent, ingestGapsBroadcast } from './ingest-gaps-state';
import { applyCastMoved, castMovedBroadcast } from './cast-moved-state';
import { forgetNoReplyDismissal, getConnectionState, setCompanionAudio } from './connection-state';
import { hearTransport, leaveTransport, onTransportState } from './transport-states';
import { handleVideoSyncLatency, resumeVideoSync, stopVideoSync } from './video-sync/service';

const log = createLogger('SonosEvents');

onTransportState((speakerIp, state) => void handleTransportState(speakerIp, state));

/**
 * How long after a speaker joins a cast its `Stopped` does not count yet. A speaker can
 * report `Stopped` until its first audio, which the companion holds back for up to
 * `JITTER_BUFFER_MS_MAX` plus `HEAD_START_MS_MAX`; the rest is time for it to fetch and play. A
 * `Playing` does not end the wait early, as it may be a late report about what played before.
 */
export const START_GRACE_MS = JITTER_BUFFER_MS_MAX + HEAD_START_MS_MAX + 2000;

/** When each speaker last left a cast, for a report of it that comes late */
const recentlyRemovedSpeakers = new Map<string, number>();
const REMOVAL_DEDUPE_MS = 2000;

/**
 * Handles a broadcast event from the desktop app.
 * Routes to appropriate handler based on event category and type.
 * @param event - The broadcast event from WebSocket
 */
export async function handleSonosEvent(event: BroadcastEvent): Promise<void> {
  log.debug('Received event:', event.type);

  const eventData = event as unknown as Record<string, unknown>;

  if (event.category === 'sonos') {
    switch (event.type) {
      case 'transportState':
        forgetNoReplyDismissal();
        hearTransport(eventData.speakerIp as string, eventData.state as TransportState);
        break;

      case 'sourceChanged':
        await handleSourceChanged(eventData.speakerIp as string, eventData.currentUri as string);
        break;

      case 'groupVolume':
        handleGroupVolume(
          eventData.speakerIp as string,
          eventData.volume as number,
          eventData.fixed as boolean | undefined,
          eventData.own === true,
        );
        break;

      case 'groupMute':
        handleGroupMute(
          eventData.speakerIp as string,
          eventData.muted as boolean,
          eventData.own === true,
        );
        break;

      case 'zoneGroupsUpdated':
        handleZoneGroupsUpdated(eventData.groups as SonosStateSnapshot['groups']);
        break;
    }
  } else if (event.category === 'stream') {
    switch (event.type) {
      case 'playbackStarted':
        handlePlaybackStarted(
          eventData.streamId as string,
          eventData.speakerIp as string,
          // Unvalidated, and absent from older companions.
          typeof eventData.app === 'string' ? eventData.app : undefined,
        );
        break;

      case 'ended':
        await handleStreamEnded(eventData.streamId as string);
        break;

      case 'playbackStopped':
        await handlePlaybackStopped(
          eventData.streamId as string,
          eventData.speakerIp as string,
          // Broadcast events pass through unvalidated, so this is whatever
          // string the companion sent - normalized in handlePlaybackStopped.
          eventData.reason as string | undefined,
        );
        break;

      case 'playbackStopFailed':
        handlePlaybackStopFailed(
          eventData.streamId as string,
          eventData.speakerIp as string,
          eventData.error as string,
        );
        break;

      case 'ingestGaps':
      case 'castMoved':
      case 'companionAudioChanged':
        handleCompanionNoticeEvent(eventData);
        break;
    }
  } else if (event.category === 'latency') {
    await handleLatencyEvent(event as LatencyBroadcastEvent);
  }
}

/**
 * Handles the stream events that feed notices: `ingestGaps` and `castMoved`
 * for one of this extension's streams, and `companionAudioChanged`, which keeps the head start
 * shown and the notice wording current. Broadcast events arrive unvalidated,
 * so these are checked against the protocol schema and dropped if malformed.
 * @param eventData - The raw stream event
 */
function handleCompanionNoticeEvent(eventData: Record<string, unknown>): void {
  const parsed = StreamEventSchema.safeParse(eventData);
  if (!parsed.success) {
    log.warn(`Dropping malformed ${String(eventData.type)} event`);
    return;
  }
  const event = parsed.data;
  if (event.type === 'ingestGaps') {
    // The companion sends this only to the stream's owner; a late one for a
    // cast that just ended must not raise a notice.
    if (!getSessionByStreamId(event.streamId)) {
      log.debug(`Ignoring ingest gaps for stream ${event.streamId}: not an active cast`);
      return;
    }
    applyIngestGapsEvent(event, Date.now());
    notifyPopup(ingestGapsBroadcast());
  } else if (event.type === 'castMoved') {
    if (!getSessionByStreamId(event.streamId)) {
      log.debug(`Ignoring a move of stream ${event.streamId}: not an active cast`);
      return;
    }
    applyCastMoved(event.streamId, Date.now());
    notifyPopup(castMovedBroadcast());
  } else if (event.type === 'companionAudioChanged') {
    const audio = CompanionAudioSchema.parse(event);
    log.info(
      `Companion audio settings: head start ${audio.headStartMs} ms` +
        `${audio.headStartFixed ? ' (fixed by env)' : ''}, ` +
        `speaker monitor ${audio.speakerMonitor ? 'on' : 'off'}`,
    );
    setCompanionAudio(audio);
    notifyPopup({ type: 'COMPANION_AUDIO_CHANGED', audio });
  }
}

/**
 * The last action the tab of each cast was sent, or `play` when it started by itself. A new cast
 * has none, so its speakers start a tab that was cast while paused.
 */
const lastTabMediaAction = new WeakMap<ActiveCastSession, 'pause' | 'play'>();

/**
 * Acts on a speaker's transport state that counts: while a cast plays there, it ends the cast on
 * the speaker or controls the tab's media playback.
 * @param speakerIp - The speaker IP address
 * @param state - The new transport state
 */
async function handleTransportState(speakerIp: string, state: TransportState): Promise<void> {
  // If Sonos stopped (e.g., stream killed due to underflow), remove speaker from session
  if (state === 'Stopped') {
    const session = getSessionBySpeakerIp(speakerIp);
    if (session) {
      const graceLeft = (session.joinedAt[speakerIp] ?? 0) + START_GRACE_MS - Date.now();
      if (graceLeft > 0) {
        log.info(`Speaker ${speakerIp} is stopped but has just joined; waiting ${graceLeft} ms`);
        hearTransport(speakerIp, state, graceLeft);
        return;
      }
      log.warn(`Speaker ${speakerIp} stopped while casting - removing from session`);
      await handleSpeakerRemoval(session, speakerIp, 'speaker_stopped');
      return;
    }
  }

  // Control tab media when Sonos transport state changes
  await handleTransportMediaControl(speakerIp, state);
}

/**
 * Forgets other clients' casts that have ended, and tells the popup once. An app this computer
 * casts is the user's own cast too, whose room reads "Casting:", so its speakers start afresh.
 * Any other client's reads "In use" as other music does, so what is left of it may go on saying
 * so.
 * @param ended - Which sessions have ended
 */
function endRemoteSessions(ended: (session: PlaybackSession) => boolean): void {
  const sessions = getSonosState().sessions ?? [];
  const apps = sessions.filter((session) => session.app !== undefined && ended(session));
  leaveTransport(apps.map(({ speakerIp }) => speakerIp));
  notifyPopup({ type: 'WS_STATE_CHANGED', state: removeRemoteSessions(ended) });
}

/**
 * Determines if all speakers in a session are in the Playing state. A room
 * that follows another is left out: it plays what its leader does, and the
 * companion hears transport states from leaders only.
 * @param session - The session to check
 * @param session.speakerIps - Array of speaker IP addresses in the session
 * @returns True if all speakers are playing
 */
function areAllSessionSpeakersPlaying(session: { speakerIps: string[] }): boolean {
  const sonosState = getSonosState();
  const follows = (ip: string): boolean =>
    sonosState.groups.some(
      (group) => group.coordinatorIp !== ip && group.members.some((member) => member.ip === ip),
    );
  return session.speakerIps.every(
    (ip) => sonosState.transportStates[ip] === 'Playing' || follows(ip),
  );
}

/**
 * Controls the tab's media playback based on Sonos transport state.
 * - Pause: Sent when ANY speaker in the session pauses
 * - Play: Sent only when ALL speakers in the session are playing
 * @param speakerIp - The speaker IP address that changed
 * @param state - The new transport state
 */
async function handleTransportMediaControl(
  speakerIp: string,
  state: TransportState,
): Promise<void> {
  // Only act on Playing or PAUSED_PLAYBACK states
  if (state !== 'Playing' && state !== 'PAUSED_PLAYBACK') {
    return;
  }

  // Find if we have an active cast to this speaker
  const session = getSessionBySpeakerIp(speakerIp);
  if (!session) {
    return;
  }

  const lastAction = lastTabMediaAction.get(session);

  if (state === 'PAUSED_PLAYBACK') {
    // Pause immediately when any speaker pauses
    if (lastAction === 'pause') {
      return; // Already paused
    }
    await sendMediaControlToTab(session, 'pause', speakerIp);
  } else {
    // Only play when ALL speakers in the session are playing
    if (lastAction === 'play') {
      return; // Already playing
    }
    if (areAllSessionSpeakersPlaying(session)) {
      await sendMediaControlToTab(session, 'play', speakerIp);
    }
  }
}

/**
 * Called when the source (MediaSession) playback state transitions to 'playing'.
 * Sends START_PLAYBACK to the server, which resumes any paused speakers.
 *
 * This enables bi-directional control: source play → Sonos resume.
 * Complements handleTransportMediaControl which handles Sonos → source.
 *
 * Note: The server checks transport state and only sends Play to paused speakers,
 * so we don't need to filter here.
 *
 * @param tabId - The tab ID that started playing
 */
export async function onSourcePlaybackStarted(tabId: number): Promise<void> {
  const session = getSession(tabId);
  if (!session) return;

  // Noted now, not when the speakers play: the user may have paused the tab again by then.
  const lastAction = lastTabMediaAction.get(session);
  lastTabMediaAction.set(session, 'play');

  log.info(`Source started playing for tab ${tabId}, notifying server`);
  let started = false;
  try {
    // A cast played as one Sonos group by a companion that regroups names its rooms again:
    // the companion keeps their group, and leaves alone a room someone moved elsewhere.
    const rooms = session.roomIds.filter((id) => session.roomTargets[id] !== undefined);
    const regrouped =
      session.syncSpeakers && rooms.length > 0 && getConnectionState().regroup === true;
    const answer = await offscreenBroker.startPlayback(
      tabId,
      regrouped
        ? { speakerIps: rooms.map((id) => session.roomTargets[id]), rooms }
        : { speakerIps: session.speakerIps, syncSpeakers: session.syncSpeakers },
    );
    started = answer?.success === true && answer.results.every((result) => result.success);
  } catch (err) {
    // Expected when WS is disconnected; server will catch up on reconnect
    log.debug(`Failed to notify server of source playback: ${err}`);
  }
  // A speaker that stays paused still starts the tab when it plays. An answer can also come too
  // late, with the speakers playing.
  if (!started && lastAction === 'pause' && !areAllSessionSpeakersPlaying(session)) {
    lastTabMediaAction.set(session, 'pause');
  }
}

/**
 * Sends a media control command to the content script of a cast's tab.
 * @param session - The cast
 * @param action - The action to perform ('pause' or 'play')
 * @param speakerIp - The speaker IP (for logging)
 */
async function sendMediaControlToTab(
  session: ActiveCastSession,
  action: 'pause' | 'play',
  speakerIp: string,
): Promise<void> {
  const { tabId } = session;
  try {
    await chrome.tabs.sendMessage(tabId, { type: 'CONTROL_MEDIA', action });
    lastTabMediaAction.set(session, action);
    log.info(`Sent ${action} command to tab ${tabId} (triggered by ${speakerIp})`);
  } catch {
    // Content script may not be available (tab closed, navigated, etc.)
    log.debug(`Failed to send ${action} to tab ${tabId} - content script unavailable`);
  }
}

/**
 * Handles source changed events.
 * Auto-removes speaker from cast when user switches to another source (Spotify, AirPlay, etc.).
 * If no speakers remain, stops the entire cast.
 * @param speakerIp - The speaker IP address
 * @param currentUri - The current playback URI
 */
async function handleSourceChanged(speakerIp: string, currentUri: string): Promise<void> {
  log.warn(`Source changed on ${speakerIp}: ${currentUri}`);
  const session = getSessionBySpeakerIp(speakerIp);
  if (!session) return;
  // The companion reports one removal twice: `playbackStopped`, which names the cast, then this,
  // which does not. The speaker may play in a new cast by now.
  if (Date.now() - (recentlyRemovedSpeakers.get(speakerIp) ?? 0) < REMOVAL_DEDUPE_MS) {
    log.debug(`Ignoring a late source change on ${speakerIp}`);
    return;
  }
  await handleSpeakerRemoval(session, speakerIp, 'source_changed');
}

/**
 * Handles volume change events.
 * @param speakerIp - The speaker IP address
 * @param volume - The new volume (0-100)
 * @param fixed - Whether volume is fixed (line-level output)
 * @param own - The level is the room's own, not its group's
 */
function handleGroupVolume(
  speakerIp: string,
  volume: number,
  fixed: boolean | undefined,
  own: boolean,
): void {
  updateVolume(speakerIp, volume, own);

  if (fixed !== undefined) {
    updateVolumeFixed(speakerIp, fixed);
  }

  notifyPopup({
    type: 'VOLUME_UPDATE',
    speakerIp,
    volume,
    fixed,
  });
}

/**
 * Handles mute state change events.
 * @param speakerIp - The speaker IP address
 * @param muted - The new mute state
 * @param own - The mute is the room's own, not its group's
 */
function handleGroupMute(speakerIp: string, muted: boolean, own: boolean): void {
  updateMute(speakerIp, muted, own);

  notifyPopup({
    type: 'MUTE_UPDATE',
    speakerIp,
    muted,
  });
}

/**
 * Handles zone groups updated events.
 * @param groups - The updated zone groups array
 */
function handleZoneGroupsUpdated(groups: SonosStateSnapshot['groups']): void {
  const newState = updateGroups(groups);

  notifyPopup({
    type: 'WS_STATE_CHANGED',
    state: newState,
  });

  log.info(`Zone groups updated: ${groups.length} groups`);
}

/**
 * What every stop does before it asks the offscreen document to stop the capture.
 * @param tabId - The tab ID to stop
 */
async function prepareStop(tabId: number): Promise<void> {
  // Look up session before removal to determine capture mode
  const session = getSession(tabId);
  const captureMode = session?.captureMode ?? 'tab';

  // Only tab capture needs these — browser capture doesn't touch tab state
  if (captureMode === 'tab') {
    // Re-enable auto-discardable (was disabled to prevent Memory Saver)
    chrome.tabs.update(tabId, { autoDiscardable: true }).catch(noop);
    // Put the page's sound back in step before capture stops
    if (session?.videoSync) await stopVideoSync(tabId).catch(noop);
  }
}

/**
 * Asks the offscreen document to stop a capture whose cast is over whatever it answers, so a
 * failure is only logged.
 * @param tabId - The tab ID to stop
 */
async function stopCapture(tabId: number): Promise<void> {
  await offscreenBroker.stopSession(tabId).catch((err) => {
    log.warn(`Offscreen stop failed for tab ${tabId}: ${String(err)}`);
  });
}

/**
 * Stops a cast for a tab that has closed, and forgets it whatever the offscreen document says:
 * there is nothing left to try again from.
 * @param tabId - The tab ID to stop
 */
export async function stopCastForTab(tabId: number): Promise<void> {
  await prepareStop(tabId);
  await stopCapture(tabId);
  removeSession(tabId);
}

/**
 * Ends a cast that stopped by itself, and says why: to an open popup, and in the away log. The
 * cast leaves the list at once, so a second report of the same end finds nothing to announce.
 *
 * The tab can then be cast again, and every stop goes by the tab. So the capture's stop is sent
 * now, ahead of anything the next cast sends, and does not wait for the page.
 * @param tabId - The cast's tab
 * @param reason - Why it ended
 * @param params - Values the reason's sentence prints
 * @returns Resolves when the end is recorded and the capture has stopped
 */
export async function endCast(
  tabId: number,
  reason: CastAutoStopReason,
  params?: Record<string, string | number>,
): Promise<void> {
  const session = getSession(tabId);
  if (!session) return;
  log.info(`Ending the cast of tab ${tabId}: ${reason}`);
  const speakerIp = session.speakerIps[0]!;
  const castRooms = castRoomsOf(session);
  const speakerName = speakerNameOf(session, speakerIp);

  // It reads the session before it first waits, so the session can go.
  void prepareStop(tabId).catch(noop);
  const stopped = stopCapture(tabId);
  removeSession(tabId);
  notifyPopup({
    type: 'CAST_AUTO_STOPPED',
    tabId,
    speakerIp,
    reason,
    rooms: castRooms,
    name: speakerName,
    params,
  });
  await recordCastEnded(tabId, castRooms.join(' + '), speakerName, reason, params);
  await stopped;
}

/**
 * Stops a cast for a person pressing Stop. If the offscreen document cannot stop it, it may still
 * be playing, so it stays listed and carries on as it was, and Stop can be pressed again.
 *
 * The cast can end some other way while this waits, and the tab be cast again. Then there is
 * nothing left to stop, and nothing failed.
 * @param tabId - The tab ID to stop
 * @throws When the offscreen document says the stop failed or does not answer
 */
export async function stopCastOrThrow(tabId: number): Promise<void> {
  const session = getSession(tabId);
  if (!session) return;
  const listed = (): boolean => getSession(tabId)?.streamId === session.streamId;

  await prepareStop(tabId);
  if (!listed()) return;
  try {
    await offscreenBroker.stopSession(tabId);
  } catch (err) {
    if (!listed()) return;
    if (session.captureMode === 'tab') {
      chrome.tabs.update(tabId, { autoDiscardable: false }).catch(noop);
      if (session.videoSync) resumeVideoSync(tabId);
    }
    throw err;
  }
  if (listed()) removeSession(tabId);
}

/**
 * Takes a speaker out of a cast and says so, or ends the cast if it is the last one.
 *
 * @param session - The cast that holds the speaker
 * @param speakerIp - The speaker IP address being removed
 * @param reason - Why the speaker is being removed
 * @param stillHeld - Whether the companion may still hold a session for the speaker: false
 *   when it stopped the speaker itself
 * @returns Resolves when the speaker has been removed and notifications sent
 */
export async function handleSpeakerRemoval(
  session: ActiveCastSession,
  speakerIp: string,
  reason: SpeakerRemovalReason,
  stillHeld = true,
): Promise<void> {
  recentlyRemovedSpeakers.set(speakerIp, Date.now());
  noteLeft(session.streamId, speakerIp, reason);

  const tabId = session.tabId;

  if (session.speakerIps.length === 1) {
    await endCast(tabId, reason);
    return;
  }

  // Named while the cast still holds it.
  const speakerName = speakerNameOf(session, speakerIp);
  removeSpeakerFromSession(tabId, speakerIp, stillHeld);
  log.info(`Removed speaker ${speakerIp} from cast for tab ${tabId} due to ${reason}`);
  notifyPopup({
    type: 'SPEAKER_REMOVED',
    tabId,
    streamId: session.streamId,
    speakerIp,
    name: speakerName,
    reason,
  });
  await recordSpeakerLeft(tabId, speakerName, reason);
}

/**
 * Handles stream ended events.
 * Cleans up the session when the desktop app ends the stream.
 * @param streamId - The stream ID that ended
 */
async function handleStreamEnded(streamId: string): Promise<void> {
  const session = getSessionByStreamId(streamId);

  if (!session) {
    // Another client's stream, named by its alias: its speakers are free now.
    endRemoteSessions((other) => other.streamId === streamId);
    return;
  }

  await endCast(session.tabId, 'stream_ended');
}

/**
 * Handles playback started events.
 *
 * Our own starts are acknowledged on the streaming socket. This event comes before that, with no
 * session yet to name the stream, so a stream this client has started is skipped. A speaker that
 * our session lacks is a room someone added to the cast's group in the Sonos app, and joins it.
 * Any other stream is another client's, under an opaque alias; recording it keeps what the picker
 * says of the room and the slot count current between snapshots.
 * @param streamId - The stream id, aliased when the stream is another client's
 * @param speakerIp - The speaker that started playing it
 * @param app - The app this computer casts there, when the companion named it
 */
function handlePlaybackStarted(streamId: string, speakerIp: string, app?: string): void {
  noteStarted(streamId, speakerIp);
  const session = getSessionByStreamId(streamId);
  if (session) {
    if (!session.speakerIps.includes(speakerIp)) addJoinedRooms(session.tabId, [speakerIp]);
    return;
  }
  if (isOwnStream(streamId)) return;
  log.info(`Speaker ${speakerIp} is now held by another client of the companion`);
  notifyPopup({ type: 'WS_STATE_CHANGED', state: addRemoteSession(streamId, speakerIp, app) });
}

/**
 * The household's rooms, by IP.
 * @returns Each room the stored Sonos state knows, keyed by its IP
 */
function roomsByIp(): Map<string, Room> {
  return new Map(roomsOf(getSonosState().groups).map((room) => [room.ip, room]));
}

/**
 * Adds the rooms at `speakerIps`, which the companion says joined a cast's Sonos group, to
 * the cast.
 * @param tabId - The tab ID of the cast
 * @param speakerIps - The rooms' IPs
 * @param rooms - The household's rooms, by IP
 */
function addJoinedRooms(
  tabId: number,
  speakerIps: readonly string[],
  rooms: ReadonlyMap<string, Room> = roomsByIp(),
): void {
  const joined = speakerIps.flatMap((speakerIp) => {
    const room = rooms.get(speakerIp);
    if (!room) log.warn(`Speaker ${speakerIp} joined the cast, but no room is known there`);
    return room ? [room] : [];
  });
  if (joined.length === 0) return;
  addToSession(
    tabId,
    joined.map(({ ip }) => ip),
    joined.map(({ name }) => name),
    {
      ids: joined.map(({ id }) => id),
      targets: Object.fromEntries(joined.map(({ id, ip }) => [id, ip])),
    },
  );
}

/**
 * Adds the rooms the companion's snapshot holds for this client's casts that the casts do
 * not list: rooms that joined in the Sonos app while the control socket was reconnecting,
 * whose `playbackStarted` never arrived. A room that left a cast here stays out while the
 * companion still holds it, as it keeps a session for a room stopped from the Sonos side;
 * once the snapshot no longer lists it, the companion has let it go and a later join counts.
 * @param state - The snapshot from `INITIAL_STATE`, already stored
 */
export function addRoomsJoinedWhileAway(state: SonosStateSnapshot): void {
  const own = (state.sessions ?? []).filter((session) => !isRemoteSession(session));
  // A cast that is still starting has no session: a room it lost and that is held again is back.
  // With a session, a room stopped from the Sonos side is held too (see `leftSpeakerIps`).
  for (const { streamId, speakerIp } of own) {
    if (!getSessionByStreamId(streamId)) noteStarted(streamId, speakerIp);
  }
  const rooms = roomsByIp();
  for (const session of getAllSessions()) {
    const held = own
      .filter(({ streamId }) => streamId === session.streamId)
      .map(({ speakerIp }) => speakerIp);
    keepLeftSpeakers(session.tabId, (ip) => held.includes(ip));
    const joined = held.filter(
      (ip) => !session.speakerIps.includes(ip) && !session.leftSpeakerIps.includes(ip),
    );
    if (joined.length === 0) continue;
    log.info(`Speaker(s) ${joined.join(', ')} joined the cast while the connection was down`);
    addJoinedRooms(session.tabId, joined, rooms);
  }
}

/**
 * Handles playback stopped events.
 * Removes speaker from session when playback stops on it.
 * If no speakers remain, stops the entire cast.
 *
 * Uses streamId to find the correct session, ensuring we don't accidentally
 * remove a speaker from a newly started session during recast scenarios.
 *
 * @param streamId - The stream ID that was stopped
 * @param speakerIp - The speaker IP where playback stopped
 * @param reason - Optional raw reason string from server
 */
async function handlePlaybackStopped(
  streamId: string,
  speakerIp: string,
  reason?: string,
): Promise<void> {
  const why = normalizeStopReason(reason);
  noteLeft(streamId, speakerIp, why);
  // Use streamId to find the correct session (avoids race conditions during recast)
  const session = getSessionByStreamId(streamId);
  if (!session) {
    // Another client's cast left this speaker, so it is no longer held.
    endRemoteSessions((other) => other.speakerIp === speakerIp);
    return;
  }
  if (!session.speakerIps.includes(speakerIp)) {
    // Left already (stopped from the Sonos side, say); the companion has let it go now too.
    keepLeftSpeakers(session.tabId, (ip) => ip !== speakerIp);
    log.debug(`PlaybackStopped: stream ${streamId} / speaker ${speakerIp} not found, ignoring`);
    return;
  }

  if (reason === 'speaker_taken_over') {
    log.warn(`Speaker ${speakerIp} was taken over by another client of the companion`);
  } else if (reason === 'continuation_failed') {
    log.warn(`Speaker ${speakerIp} would not start the next part of a long cast`);
  } else if (reason === 'speaker_lost') {
    log.warn(`Speaker ${speakerIp} stopped answering, and another room took the cast on`);
  } else if (reason === 'network_lost') {
    log.warn(
      `Speaker ${speakerIp} could not be started again after the companion lost its network`,
    );
  } else if (reason === 'never_fetched') {
    log.warn(`Speaker ${speakerIp} never requested the stream from the companion`);
  } else if (reason === 'move_failed') {
    log.warn(`Speaker ${speakerIp} could not be moved off UPnP, which was switched off`);
  }

  // The companion stopped it, so it holds no session for it.
  await handleSpeakerRemoval(session, speakerIp, why, false);
}

/**
 * Maps the raw `reason` on a stream event onto a reason the popup can render.
 *
 * Broadcast events reach us unvalidated, and the companion may name a reason
 * this build predates, so anything unrecognised degrades to a message the user
 * can actually read instead of surfacing a raw key.
 * @param reason - The raw reason string from the companion, if any
 * @returns A reason with a localised message behind it
 */
function normalizeStopReason(reason: string | undefined): SpeakerRemovalReason {
  const parsed = SpeakerRemovalReasonSchema.safeParse(reason);
  if (parsed.success) return parsed.data;
  return 'playback_stopped';
}

/** What the companion answers when a speaker it was asked to stop does not play the cast. */
const SESSION_NOT_FOUND = 'Session not found';

/**
 * Handles playback stop failure events.
 * Notifies popup so user can retry.
 * @param streamId - The stream ID that failed to stop
 * @param speakerIp - The speaker IP where stop failed
 * @param error - The error message from the server
 */
function handlePlaybackStopFailed(streamId: string, speakerIp: string, error: string): void {
  // Find session to get tabId
  const session = getSessionByStreamId(streamId);
  if (!session) {
    log.debug(`PlaybackStopFailed: stream ${streamId} not found, ignoring`);
    return;
  }

  log.warn(`Failed to stop playback on ${speakerIp}: ${error}`);
  if (error !== SESSION_NOT_FOUND) undoRemoval(session, speakerIp);

  // Notify popup so it can show error toast (speaker remains in session for retry)
  notifyPopup({
    type: 'SPEAKER_STOP_FAILED',
    tabId: session.tabId,
    speakerIp,
    error,
  });
  // A popup that shut before the answer came hears of it in its away line.
  void recordStopFailed(session.tabId, speakerNameOf(session, speakerIp));
}

/**
 * Handles latency measurement events: the video sync service turns the
 * followed speaker's playout estimate into the audio lead for the casting tab.
 * @param event - The latency event (updated or stale)
 */
async function handleLatencyEvent(event: LatencyBroadcastEvent): Promise<void> {
  if (!getSessionByStreamId(event.streamId)) {
    log.debug(`Latency event for unknown stream ${event.streamId}`);
    return;
  }
  await handleVideoSyncLatency(event);
}
