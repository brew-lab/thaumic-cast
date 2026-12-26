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
 */

import { createLogger } from '@thaumic-cast/shared';
import type {
  BroadcastEvent,
  SonosStateSnapshot,
  TransportState,
  LatencyBroadcastEvent,
} from '@thaumic-cast/protocol';
import {
  updateGroups,
  updateVolume,
  updateMute,
  updateVolumeFixed,
  updateTransportState,
  getSonosState,
  addRemoteSession,
  removeRemoteSessionForSpeaker,
  removeRemoteSessionsForStream,
} from './sonos-state';
import {
  addToSession,
  getAllSessions,
  getSession,
  getSessionBySpeakerIp,
  getSessionByStreamId,
  removeSession,
  removeSpeakerFromSession,
  hasSession,
  keepLeftSpeakers,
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
import { noop } from '../lib/noop';
import {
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
import { getConnectionState, setCompanionAudio } from './connection-state';
import { handleVideoSyncLatency, resumeVideoSync, stopVideoSync } from './video-sync/service';

const log = createLogger('SonosEvents');

/** A transport state waiting out its debounce, and its timer. */
interface PendingTransport {
  timer: ReturnType<typeof setTimeout>;
  state: TransportState;
}

/** Per-speaker debounce timers for transport state changes */
const transportDebounceTimers = new Map<string, PendingTransport>();
/** How long a transport state must hold before it counts. */
export const TRANSPORT_DEBOUNCE_MS = 500;

/**
 * How long after a speaker joins a cast its `Stopped` does not count yet. A speaker can
 * report `Stopped` until its first audio, which the companion holds back for up to
 * `JITTER_BUFFER_MS_MAX` plus `HEAD_START_MS_MAX`; the rest is time for it to fetch and play. A
 * `Playing` does not end the wait early, as it may be a late report about what played before.
 */
export const START_GRACE_MS = JITTER_BUFFER_MS_MAX + HEAD_START_MS_MAX + 2000;

/** Tracks recently removed speakers to dedupe events from multiple sources */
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
        handleTransportState(eventData.speakerIp as string, eventData.state as TransportState);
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
        handlePlaybackStarted(eventData.streamId as string, eventData.speakerIp as string);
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
    const audio = {
      headStartMs: event.headStartMs,
      headStartFixed: event.headStartFixed,
      speakerMonitor: event.speakerMonitor,
      ...(event.driftCompensation !== undefined && {
        driftCompensation: event.driftCompensation,
      }),
    };
    log.info(
      `Companion audio settings: head start ${audio.headStartMs} ms` +
        `${audio.headStartFixed ? ' (fixed by env)' : ''}, ` +
        `speaker monitor ${audio.speakerMonitor ? 'on' : 'off'}`,
    );
    setCompanionAudio(audio);
    notifyPopup({ type: 'COMPANION_AUDIO_CHANGED', audio });
  }
}

/** Tracks the last media control action sent to each tab to avoid duplicates. */
const lastTabMediaAction = new Map<number, 'pause' | 'play'>();

/**
 * Clears the tracked media action state for a tab.
 * Should be called when a session ends.
 * @param tabId - The tab ID
 */
export function clearTabMediaActionState(tabId: number): void {
  lastTabMediaAction.delete(tabId);
}

/**
 * Handles transport state change events.
 * Debounces rapid changes per-speaker during transitions.
 * When casting, also controls the tab's media playback.
 * @param speakerIp - The speaker IP address
 * @param state - The new transport state
 * @param delayMs - How long the state must hold before it counts
 */
function handleTransportState(
  speakerIp: string,
  state: TransportState,
  delayMs = TRANSPORT_DEBOUNCE_MS,
): void {
  // Clear existing timer for this specific speaker
  const existing = transportDebounceTimers.get(speakerIp);
  if (existing) {
    clearTimeout(existing.timer);
  }

  // Set new timer for this speaker (debounce per-speaker, not globally)
  const timer = setTimeout(async () => {
    transportDebounceTimers.delete(speakerIp);
    recordTransportState(speakerIp, state);

    // If Sonos stopped (e.g., stream killed due to underflow), remove speaker from session
    if (state === 'Stopped') {
      const session = getSessionBySpeakerIp(speakerIp);
      if (session) {
        const graceLeft = (session.joinedAt[speakerIp] ?? 0) + START_GRACE_MS - Date.now();
        if (graceLeft > 0) {
          log.info(`Speaker ${speakerIp} is stopped but has just joined; waiting ${graceLeft} ms`);
          handleTransportState(speakerIp, state, graceLeft);
          return;
        }
        log.warn(`Speaker ${speakerIp} stopped while casting - removing from session`);
        await handleSpeakerRemoval(speakerIp, 'speaker_stopped');
        return;
      }
    }

    // Control tab media when Sonos transport state changes
    await handleTransportMediaControl(speakerIp, state);
  }, delayMs);

  transportDebounceTimers.set(speakerIp, { timer, state });
}

/**
 * Records a speaker's transport state and tells the offscreen document and the popup.
 * @param speakerIp - The speaker IP address
 * @param state - Its transport state
 */
function recordTransportState(speakerIp: string, state: TransportState): void {
  updateTransportState(speakerIp, state);

  // Sync updated state to offscreen for service worker recovery
  syncStateToOffscreen();

  notifyPopup({
    type: 'TRANSPORT_STATE_UPDATE',
    speakerIp,
    state,
  });

  log.info(`Transport state: ${speakerIp} → ${state}`);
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

  const tabId = session.tabId;
  const lastAction = lastTabMediaAction.get(tabId);

  if (state === 'PAUSED_PLAYBACK') {
    // Pause immediately when any speaker pauses
    if (lastAction === 'pause') {
      return; // Already paused
    }
    await sendMediaControlToTab(tabId, 'pause', speakerIp);
  } else {
    // Only play when ALL speakers in the session are playing
    if (lastAction === 'play') {
      return; // Already playing
    }
    if (areAllSessionSpeakersPlaying(session)) {
      await sendMediaControlToTab(tabId, 'play', speakerIp);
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
 * so we don't need to filter here. This keeps the extension stateless for playback
 * decisions and avoids stale state issues.
 *
 * @param tabId - The tab ID that started playing
 */
export async function onSourcePlaybackStarted(tabId: number): Promise<void> {
  const session = getSession(tabId);
  if (!session) return;

  log.info(`Source started playing for tab ${tabId}, notifying server`);
  try {
    // A cast played as one Sonos group by a companion that regroups names its rooms again:
    // the companion keeps their group, and leaves alone a room someone moved elsewhere.
    const rooms = session.roomIds.filter((id) => session.roomTargets[id] !== undefined);
    const regrouped =
      session.syncSpeakers && rooms.length > 0 && getConnectionState().regroup === true;
    await offscreenBroker.startPlayback(
      tabId,
      regrouped
        ? { speakerIps: rooms.map((id) => session.roomTargets[id]), rooms }
        : { speakerIps: session.speakerIps, syncSpeakers: session.syncSpeakers },
    );
  } catch (err) {
    // Expected when WS is disconnected; server will catch up on reconnect
    log.debug(`Failed to notify server of source playback: ${err}`);
  }
}

/**
 * Sends a media control command to a tab's content script.
 * @param tabId - The tab ID to send to
 * @param action - The action to perform ('pause' or 'play')
 * @param speakerIp - The speaker IP (for logging)
 */
async function sendMediaControlToTab(
  tabId: number,
  action: 'pause' | 'play',
  speakerIp: string,
): Promise<void> {
  try {
    await chrome.tabs.sendMessage(tabId, { type: 'CONTROL_MEDIA', action });
    lastTabMediaAction.set(tabId, action);
    log.info(`Sent ${action} command to tab ${tabId} (triggered by ${speakerIp})`);
  } catch {
    // Content script may not be available (tab closed, navigated, etc.)
    log.debug(`Failed to send ${action} to tab ${tabId} - content script unavailable`);
  }
}

/**
 * Syncs current Sonos state to offscreen document for service worker recovery.
 */
function syncStateToOffscreen(): void {
  const state = getSonosState();
  offscreenBroker.syncSonosState(state);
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
  await handleSpeakerRemoval(speakerIp, 'source_changed');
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
  // Clear tracked media action state for this tab
  clearTabMediaActionState(tabId);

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
 * Stops a cast for a specific tab, and forgets it whatever the offscreen document says: its tab
 * has closed or its stream has ended, so there is nothing left to try again from.
 * @param tabId - The tab ID to stop
 */
export async function stopCastForTab(tabId: number): Promise<void> {
  await prepareStop(tabId);
  await offscreenBroker.stopSession(tabId).catch((err) => {
    log.warn(`Offscreen stop failed for tab ${tabId}: ${String(err)}`);
  });
  removeSession(tabId);
}

/**
 * Stops a cast for a person pressing Stop. If the offscreen document cannot stop it, it may still
 * be playing, so it stays listed and carries on as it was, and Stop can be pressed again.
 * @param tabId - The tab ID to stop
 * @throws When the offscreen document says the stop failed or does not answer
 */
export async function stopCastOrThrow(tabId: number): Promise<void> {
  await prepareStop(tabId);
  try {
    await offscreenBroker.stopSession(tabId);
  } catch (err) {
    const session = getSession(tabId);
    // It ended some other way while the stop was waiting, so nothing failed.
    if (!session) return;
    if (session.captureMode === 'tab') {
      chrome.tabs.update(tabId, { autoDiscardable: false }).catch(noop);
      if (session.videoSync) resumeVideoSync(tabId);
    }
    throw err;
  }
  removeSession(tabId);
}

/**
 * Handles removal of a speaker from an active cast session.
 * Consolidates the common pattern of:
 * 1. Deduping rapid removals from multiple event sources
 * 2. Finding session (by speaker IP or pre-resolved)
 * 3. Removing speaker from session
 * 4. Stopping cast if last speaker, or notifying popup of partial removal
 *
 * Deduplication is needed because a single speaker stop can trigger both
 * a GENA transportState:Stopped event and a stream playbackStopped event.
 *
 * @param speakerIp - The speaker IP address being removed
 * @param reason - Why the speaker is being removed
 * @param preResolvedSession - Optional pre-resolved session (avoids lookup by speaker IP)
 * @param preResolvedSession.tabId
 * @param preResolvedSession.speakerIps
 * @param stillHeld - Whether the companion may still hold a session for the speaker: false
 *   when it stopped the speaker itself
 * @returns Resolves when the speaker has been removed and notifications sent
 */
async function handleSpeakerRemoval(
  speakerIp: string,
  reason: SpeakerRemovalReason,
  preResolvedSession?: { tabId: number; speakerIps: string[] },
  stillHeld = true,
): Promise<void> {
  // A transport state still in its debounce is recorded now, without acting on it: the
  // speaker is leaving the cast either way, and a later timer must not remove it from a cast
  // it has joined since. Dropping it would leave the room's last state standing: a room
  // removed while it stopped would read as playing, so as in use, with nothing on it.
  const pending = transportDebounceTimers.get(speakerIp);
  if (pending) {
    clearTimeout(pending.timer);
    transportDebounceTimers.delete(speakerIp);
    recordTransportState(speakerIp, pending.state);
  }

  // Dedupe rapid removals from multiple event sources (GENA + stream events)
  const lastRemoval = recentlyRemovedSpeakers.get(speakerIp);
  if (lastRemoval && Date.now() - lastRemoval < REMOVAL_DEDUPE_MS) {
    log.debug(`Ignoring duplicate removal for ${speakerIp} (reason: ${reason})`);
    return;
  }

  const session = preResolvedSession ?? getSessionBySpeakerIp(speakerIp);
  if (!session) return;

  recentlyRemovedSpeakers.set(speakerIp, Date.now());

  const tabId = session.tabId;

  // Remove this speaker from the session
  removeSpeakerFromSession(tabId, speakerIp, stillHeld);

  // Check if session still has other speakers
  const speakerName = speakerNameOf(speakerIp);
  if (hasSession(tabId)) {
    log.info(`Removed speaker ${speakerIp} from cast for tab ${tabId} due to ${reason}`);

    notifyPopup({
      type: 'SPEAKER_REMOVED',
      tabId,
      speakerIp,
      reason,
    });
    await recordSpeakerLeft(tabId, speakerName, reason);
  } else {
    log.info(`Stopping cast for tab ${tabId} due to ${reason} (last speaker)`);

    await stopCastForTab(tabId);

    notifyPopup({
      type: 'CAST_AUTO_STOPPED',
      tabId,
      speakerIp,
      reason,
    });
    await recordCastEnded(tabId, speakerName, speakerName, reason);
  }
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
    notifyPopup({ type: 'WS_STATE_CHANGED', state: removeRemoteSessionsForStream(streamId) });
    return;
  }

  log.info(`Stream ${streamId} ended, cleaning up session for tab ${session.tabId}`);

  const { tabId } = session;
  const speakerIp = session.speakerIps[0];
  const castRooms = castRoomsOf(session.speakerIps);

  // Stop the capture in offscreen
  await stopCastForTab(tabId);

  // Notify popup that the cast was stopped (use first speaker for backward compat)
  notifyPopup({
    type: 'CAST_AUTO_STOPPED',
    tabId,
    speakerIp,
    reason: 'stream_ended',
  });
  await recordCastEnded(tabId, castRooms, speakerNameOf(speakerIp), 'stream_ended');
}

/**
 * Handles playback started events.
 *
 * Our own starts are acknowledged on the streaming socket. A speaker of our
 * own stream that the session lacks is a room someone added to the cast's
 * group in the Sonos app, and joins the session. Any other stream is another
 * client's, sent under an opaque alias; recording it keeps the picker's "in
 * use by another client" state and the slot count current between snapshots.
 * @param streamId - The stream id, aliased when the stream is another client's
 * @param speakerIp - The speaker that started playing it
 */
function handlePlaybackStarted(streamId: string, speakerIp: string): void {
  const session = getSessionByStreamId(streamId);
  if (session) {
    if (!session.speakerIps.includes(speakerIp)) addJoinedRooms(session.tabId, [speakerIp]);
    return;
  }
  log.info(`Speaker ${speakerIp} is now held by another client of the companion`);
  notifyPopup({ type: 'WS_STATE_CHANGED', state: addRemoteSession(streamId, speakerIp) });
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
  // Use streamId to find the correct session (avoids race conditions during recast)
  const session = getSessionByStreamId(streamId);
  if (!session) {
    // Another client's cast left this speaker, so it is no longer held.
    notifyPopup({ type: 'WS_STATE_CHANGED', state: removeRemoteSessionForSpeaker(speakerIp) });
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

  // Delegate to shared removal logic with pre-resolved session
  // The companion stopped it, so it holds no session for it.
  await handleSpeakerRemoval(speakerIp, normalizeStopReason(reason), session, false);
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

  // Notify popup so it can show error toast (speaker remains in session for retry)
  notifyPopup({
    type: 'SPEAKER_STOP_FAILED',
    tabId: session.tabId,
    speakerIp,
    error,
  });
  // A popup that shut before the answer came hears of it in its away line.
  void recordStopFailed(session.tabId, speakerNameOf(speakerIp));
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
