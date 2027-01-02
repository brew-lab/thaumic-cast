/**
 * Cast Session Handlers
 *
 * Handles starting, stopping, and querying cast sessions.
 *
 * Responsibilities:
 * - Orchestrate cast session lifecycle
 * - Coordinate discovery, capture, and playback
 * - Handle session registration
 *
 * Non-responsibilities:
 * - Offscreen document management (handled by offscreen-manager.ts)
 * - Codec detection (handled by codec-support.ts)
 * - Session storage (handled by session-manager.ts)
 */

import { createLogger } from '@thaumic-cast/shared';
import type { Room, StreamMetadata } from '@thaumic-cast/protocol';
import {
  FLAC_NEEDS_UPNP,
  SPEAKER_NEVER_FETCHED,
  SPEAKER_NOT_ANSWERING,
  SPEAKERS_UPNP_DISABLED,
  countRemoteStreams,
  planCast,
  refOf,
  roomByIp,
  roomsOf,
  startVolumeOf,
} from '@thaumic-cast/protocol';
import type {
  StartCastMessage,
  StopCastMessage,
  RemoveSpeakerMessage,
  AddRoomsMessage,
  AddRoomsResponse,
  ExtensionResponse,
} from '../../lib/messages';
import { KeyedError, errorParamsOf } from '../../lib/keyed-error';
import { captureDeniedError } from '../../lib/capture-denied';
import { getSourceFromUrl } from '../../lib/url-utils';
import { getActiveTab, getActiveTabId } from '../../lib/tab-utils';
import { loadExtensionSettings } from '../../lib/settings';
import { startLimitOf } from '../../lib/start-level';
import { playbackTargets } from '../../lib/cast-plan';
import { getCachedCodecSupport } from '../../lib/codec-cache';
import { nextCastSettings } from '../../lib/next-cast';
import { describeEncoderConfig } from '../../lib/presets';
import { resolveAudio } from '../../lib/audio-resolver';
import { companionCapability } from '../../lib/capture-capability';
import { getCachedState, updateCache } from '../metadata-cache';
import {
  registerSession,
  addToSession,
  beginRemoval,
  changeAskedRooms,
  claimStream,
  hasSession,
  getSession,
  getSessionByStreamId,
  getSessionCount,
  getAllSessions,
  hasTabCaptureSessions,
  hasBrowserCaptureSessions,
  undoRemoval,
  type AskedRoom,
} from '../session-manager';
import { getSpeakerGroups, getSonosState } from '../sonos-state';
import { recordJoinFailed } from '../away-log';
import { getConnectionState } from '../connection-state';
import { awaitStart, type Leavers } from '../pending-starts';
import { handleSpeakerRemoval, stopCastOrThrow } from '../sonos-event-handlers';
import { ensureOffscreen } from '../offscreen-manager';
import { offscreenBroker } from '../offscreen-broker';
import { detectBrowserExecutable } from '../../lib/browser-detect';
import { detectAndCacheCodecSupport } from '../codec-support';
import { discoverAndCache, connectWebSocket } from './connection';

const log = createLogger('Background');

/**
 * The metadata a speaker shows when it starts playing a tab's cast.
 * @param tabId - The cast's tab
 * @returns The title, artist and source known for the tab, if any
 */
function metadataFor(tabId: number): StreamMetadata | undefined {
  const cachedState = getCachedState(tabId);
  if (cachedState?.metadata) {
    return {
      title: cachedState.metadata.title,
      artist: cachedState.metadata.artist,
      source: cachedState.source,
    };
  }
  return cachedState?.source ? { source: cachedState.source } : undefined;
}

/**
 * Names the targets that began playing, sorted by name. With a companion that regroups each
 * target is a room's own IP, named by the room; with an older one it is a Sonos group's
 * coordinator, named by its group.
 * @param ips - The targets that began playing
 * @param rooms - The rooms planned, when each target is a room's own IP
 * @returns The targets and their names, in parallel arrays
 */
function namedTargets(ips: string[], rooms?: readonly Room[]): { ips: string[]; names: string[] } {
  const speakerGroups = getSpeakerGroups();
  const nameOf = (ip: string): string =>
    rooms?.find((room) => room.ip === ip)?.name ?? speakerGroups.getGroupName(ip);
  const sorted = [...ips].sort((a, b) => nameOf(a).localeCompare(nameOf(b)));
  return { ips: sorted, names: sorted.map(nameOf) };
}

/**
 * Names a room that was asked for and did not join.
 * @param room - The room
 * @returns Its entry among the rooms asked for
 */
const refusedRef = (room: Room): AskedRoom => ({ ...refOf(room), refused: true });

/**
 * Logic for starting a new cast session.
 *
 * @param msg - The start cast message.
 * @returns Response indicating success or failure.
 */
export async function handleStartCast(msg: StartCastMessage): Promise<ExtensionResponse> {
  let disabledAutoDiscard = false;
  /**
   * True once a capture request has been sent to the offscreen document. From
   * then on the offscreen may hold a session for this tab, so any failure before
   * registerSession() must stop it or nothing in the popup can ever stop it.
   */
  let captureRequested = false;
  let tab: chrome.tabs.Tab | null | undefined;

  try {
    const { roomIds, startLevels, lowDelay } = msg.payload;
    if (planCast(roomIds, roomsOf(getSonosState().groups)).rooms.length === 0) {
      throw new Error('error_no_speakers_selected');
    }

    tab = await getActiveTab();
    if (!tab?.id) throw new Error('error_no_active_tab');
    const tabId = tab.id;

    // 1. Discover Desktop App and its limits (do this early to fail fast)
    const app = await discoverAndCache();
    if (!app) throw new Error('error_desktop_not_found');

    // The chosen rooms, planned from this worker's own Sonos state so the
    // popup's line and what is sent agree (lib/cast-plan.ts): one Sonos group
    // of exactly these rooms with a companion that regroups (discovery has
    // just asked it), else their whole groups through the coordinators.
    const regroup = getConnectionState().regroup === true;
    const plan = planCast(roomIds, roomsOf(getSonosState().groups), { regroup });
    if (!plan.targets.length) throw new Error('error_no_speakers_selected');

    // 2. Check session limits. The companion's cap is global, not per-client,
    //    so other clients' streams occupy slots too - counting only our own map
    //    lets two browsers each think the last slot is theirs and fails the
    //    second one after tab capture has already started. The companion sends
    //    other clients' sessions redacted, which is enough to count them;
    //    countRemoteStreams drops the ones whose speakers have since stopped so
    //    a connect-time snapshot can't block a cast the companion would accept.
    const ownSpeakerIps = getAllSessions().flatMap((session) => session.speakerIps);
    if (getSessionCount() + countRemoteStreams(getSonosState(), ownSpeakerIps) >= app.maxStreams) {
      throw new KeyedError('error_max_sessions', { max: app.maxStreams });
    }

    // 3. Create offscreen document (needed for audio capture)
    await ensureOffscreen();

    // 4. Select encoder config based on extension settings
    const settings = await loadExtensionSettings();
    let codecSupport = await getCachedCodecSupport();

    // Ensure codec support is cached (should rarely need re-detection after startup)
    if (!codecSupport || codecSupport.availableCodecs.length === 0) {
      log.info('Codec support not cached, detecting now...');
      codecSupport = await detectAndCacheCodecSupport();
    }

    // Codec detection should always succeed (PCM is always supported)
    if (!codecSupport) {
      throw new Error('error_codec_detection_failed');
    }

    // Resolve the config this cast sends, through the resolver the options
    // page renders from. PCM is always supported, so this will always succeed.
    // What discovery just learned about the companion answers for it here,
    // whether or not the control connection is up yet. Its audio settings come
    // over that connection, so without it they are not known.
    const { connected, appType, browserCapture, companionAudio } = getConnectionState();
    const { config: encoderConfig, captureRefused } = resolveAudio(
      settings,
      codecSupport,
      companionCapability({
        connected: true,
        appType,
        browserCapture,
        companionAudio: connected ? companionAudio : undefined,
      }),
      lowDelay,
    );
    if (captureRefused) {
      // Not stopped here: what the companion said at discovery may be out of
      // date, and its own refusal is the one that counts.
      log.warn('Browser-wide capture is on, and the companion reported it cannot capture');
    }
    log.info(
      `Encoder config (${settings.audioMode} mode, ${settings.captureMode} capture): ` +
        describeEncoderConfig(encoderConfig),
    );

    // 5. Prevent mixing capture modes (tab + browser capture cannot coexist)
    if (settings.captureMode === 'browser' && hasTabCaptureSessions()) {
      throw new Error('error_stop_tab_capture_first');
    }
    if (settings.captureMode === 'tab' && hasBrowserCaptureSessions()) {
      throw new Error('error_stop_browser_capture_first');
    }

    // 6. Branch on capture mode
    let captureResponse: ExtensionResponse;

    if (settings.captureMode === 'browser') {
      // ─── Browser-wide capture path (WASAPI) ─────────────────────────────
      // Name our own browser, so the companion captures this one and no other.
      // Refused here too, as an older companion would capture whichever it found.
      const browser = detectBrowserExecutable();
      if (!browser) throw new Error('error_browser_unsupported');

      // The rooms are controlled through the companion that plays the cast.
      await connectWebSocket(app.url);

      captureRequested = true;
      const response = await offscreenBroker.startBrowserCapture(
        tabId,
        app.url,
        encoderConfig,
        browser,
      );
      if (!response) throw new Error('error_offscreen_unavailable');
      captureResponse = response;
    } else {
      // ─── Tab capture path (default) ──────────────────────────────────────
      const mediaStreamId = await new Promise<string>((resolve, reject) => {
        chrome.tabCapture.getMediaStreamId({ targetTabId: tabId }, (id) => {
          if (id) {
            resolve(id);
            return;
          }
          // Chrome's reason is only readable inside this callback, and reading
          // it also stops Chrome logging an unchecked lastError.
          const reason = chrome.runtime.lastError?.message;
          log.warn(`Tab capture refused for tab ${tabId}: ${reason ?? 'no reason given'}`);
          reject(captureDeniedError(reason));
        });
      });

      await chrome.tabs.update(tabId, { autoDiscardable: false });
      disabledAutoDiscard = true;

      // The rooms are controlled through the companion that plays the cast.
      await connectWebSocket(app.url);

      captureRequested = true;
      const response = await offscreenBroker.startCapture(
        tabId,
        mediaStreamId,
        encoderConfig,
        app.url,
        { keepTabAudible: settings.keepTabAudible },
      );
      if (!response) throw new Error('error_offscreen_unavailable');
      captureResponse = response;
    }

    // ─── Shared post-capture flow (playback, session registration) ─────────

    if (captureResponse.success && captureResponse.streamId) {
      const { streamId } = captureResponse;
      claimStream(streamId);
      const initialMetadata = metadataFor(tabId);

      // Each room starts no louder than the limit, or at the level set by
      // hand in the popup. The companion applies it before anything plays.
      const { answer: playbackResponse, left } = await awaitStart(streamId, () =>
        offscreenBroker.startPlayback(tabId, {
          ...playbackTargets(plan, regroup),
          metadata: initialMetadata,
          videoSyncEnabled: settings.videoSyncEnabled,
          startVolume: startVolumeOf(
            plan.rooms.map((room) => room.id),
            startLimitOf(settings),
            startLevels,
          ),
        }),
      );
      if (!playbackResponse) throw new Error('error_offscreen_unavailable');

      const successfulResults = playbackResponse.results.filter((r) => r.success);
      if (successfulResults.length === 0) {
        // The catch block below stops the offscreen session
        log.error('All playback attempts failed, cleaning up capture');
        // A session that stopped itself says why, with the values its message
        // prints (a PCM rate stop); anything else is the general failure.
        if (playbackResponse.error && playbackResponse.errorParams) {
          throw new KeyedError(playbackResponse.error, playbackResponse.errorParams);
        }
        // FLAC asked of a household with UPnP off, where it never plays.
        if (playbackResponse.results.some((r) => r.error === FLAC_NEEDS_UPNP)) {
          throw new Error('error_flac_needs_upnp');
        }
        // The speakers refused control: the Sonos app's UPnP switch is off.
        if (playbackResponse.results.some((r) => r.error === SPEAKERS_UPNP_DISABLED)) {
          throw new Error('error_upnp_disabled');
        }
        const { results } = playbackResponse;
        const blamed =
          results.find((r) => r.error === SPEAKER_NEVER_FETCHED) ??
          results.find((r) => r.error === SPEAKER_NOT_ANSWERING);
        if (blamed) {
          const { names } = namedTargets([blamed.speakerIp], regroup ? plan.rooms : undefined);
          throw new KeyedError(
            blamed.error === SPEAKER_NEVER_FETCHED
              ? 'auto_stop_never_fetched'
              : 'error_not_answering',
            { name: names[0]! },
          );
        }
        throw new Error('error_playback_failed');
      }

      for (const failed of playbackResponse.results.filter((r) => !r.success)) {
        log.warn(`Playback failed on ${failed.speakerIp}: ${failed.error}`);
      }

      const { ips: successfulIps, names: successfulNames } = namedTargets(
        successfulResults.map((r) => r.speakerIp),
        regroup ? plan.rooms : undefined,
      );

      const source = getSourceFromUrl(tab.url);
      if (!getCachedState(tabId)) {
        updateCache(tabId, { title: tab.title, favIconUrl: tab.favIconUrl, source }, null);
      }

      // The chosen rooms whose target began playing, and the others.
      const castRooms = plan.rooms.filter((room) => successfulIps.includes(plan.targetOf[room.id]));
      const notJoined = plan.rooms.filter((room) => !castRooms.includes(room));
      // The session keeps what the cast plays with. Low delay was asked for if the companion had
      // not been heard yet, but one heard by now to refuse it did not give it. Not heard yet
      // either, it stays as asked.
      const refused = companionCapability(getConnectionState()).lowDelay === false;
      const kept = nextCastSettings(
        settings,
        refused ? { ...encoderConfig, lowDelay: undefined } : encoderConfig,
      );
      registerSession(
        tabId,
        streamId,
        successfulIps,
        successfulNames,
        kept.encoderConfig,
        regroup,
        kept.captureMode,
        kept.videoSync,
        {
          ids: castRooms.map((room) => room.id),
          targets: Object.fromEntries(castRooms.map((room) => [room.id, plan.targetOf[room.id]])),
          asked: [...castRooms.map(refOf), ...notJoined.map(refusedRef)],
          left,
        },
        kept.keepTabAudible,
      );

      // One that left while the others were starting had no session yet to leave. They all leave
      // it before this waits for anything.
      await Promise.all(
        [...left].map(async ([speakerIp, reason]) => {
          const session = getSessionByStreamId(streamId);
          if (session?.speakerIps.includes(speakerIp)) {
            await handleSpeakerRemoval(session, speakerIp, reason, false);
          }
        }),
      );

      // A room that did not start gets its row line and Try again in the popup, or a line
      // in the away log when the popup has shut. With the cast over, its end is the news.
      const missing = getSessionByStreamId(streamId) ? notJoined : [];
      for (const room of missing) await recordJoinFailed(tabId, room.name);

      return {
        success: true,
        streamId,
        notJoined: missing.length > 0 ? missing.map((room) => room.id) : undefined,
      };
    } else {
      if (disabledAutoDiscard) {
        chrome.tabs.update(tabId, { autoDiscardable: true }).catch(() => {});
      }
      return captureResponse;
    }
  } catch (err) {
    // Re-enable auto-discard if we disabled it but failed before registering session
    if (disabledAutoDiscard && tab?.id) {
      chrome.tabs.update(tab.id, { autoDiscardable: true }).catch(() => {});
    }
    const message = err instanceof Error ? err.message : String(err);
    log.error(`Cast failed: ${message}`);

    // Stop any session the offscreen may have started (including when our
    // request timed out but the offscreen finished anyway), so an orphaned
    // stream never keeps playing with no registered session to stop it.
    if (captureRequested && tab?.id) {
      try {
        await offscreenBroker.stopSession(tab.id);
      } catch (cleanupErr) {
        log.warn(`Failed to stop offscreen session after cast failure: ${String(cleanupErr)}`);
      }
    }

    return { success: false, error: message, errorParams: errorParamsOf(err) };
  }
}

/**
 * Logic for stopping the active cast session.
 *
 * @param msg - The stop cast message.
 * @returns Response indicating success or failure.
 */
export async function handleStopCast(msg: StopCastMessage): Promise<ExtensionResponse> {
  try {
    // Prefer explicitly provided tabId if available
    let tabId = msg.payload?.tabId;

    if (!tabId) {
      tabId = (await getActiveTabId()) ?? undefined;
    }

    if (tabId && hasSession(tabId)) {
      await stopCastOrThrow(tabId);
    }
    return { success: true };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    log.error(`Stop cast failed: ${message}`);
    return { success: false, error: message };
  }
}

/**
 * Returns the cast status for the current tab.
 *
 * @returns Response with cast status.
 */
export async function handleGetStatus(): Promise<ExtensionResponse> {
  try {
    const tabId = await getActiveTabId();
    const isActive = !!(tabId && hasSession(tabId));
    return { success: true, isActive };
  } catch {
    return { success: false, isActive: false };
  }
}

/**
 * Removes a single speaker from an active cast session.
 * Sends the command to desktop - event flow handles session cleanup.
 *
 * @param msg - The remove speaker message.
 * @returns Response indicating success or failure.
 */
export async function handleRemoveSpeaker(msg: RemoveSpeakerMessage): Promise<ExtensionResponse> {
  const { tabId, speakerIp } = msg.payload;
  const session = getSession(tabId);

  if (!session) {
    return { success: false, error: 'No active session' };
  }

  if (!session.speakerIps.includes(speakerIp)) {
    const room = roomByIp(roomsOf(getSonosState().groups), speakerIp);
    if (!room || !session.askedRooms.some(({ id }) => id === room.id)) {
      return { success: false, error: 'Speaker not in session' };
    }
    // It did not join, or has just left: no longer asked for, should it join later.
    changeAskedRooms(session, { drop: [room.id] });
    return { success: true };
  }

  beginRemoval(session, speakerIp);
  try {
    // Pass 'user_removed' reason - server will propagate it in the PlaybackStopped event
    const success = await offscreenBroker.stopPlaybackSpeaker(
      session.streamId,
      speakerIp,
      'user_removed',
    );
    if (success) return { success: true };
  } catch {
    // Not sent, as when it says so.
  }
  undoRemoval(session, speakerIp);
  return { success: false, error: 'Failed to send command' };
}

/**
 * Adds rooms to a running cast.
 *
 * A cast played as one Sonos group by a companion that regroups names the new
 * rooms (`rooms`, each by its own IP): the companion makes each one standalone,
 * sets its start level, and joins it to the cast's group. A room already in
 * the cast is added at once.
 *
 * With an older companion each new target plays the cast's stream on its own,
 * as a cast to several rooms does with "Play speakers as one group" off, and
 * starts at its start level; a room whose Sonos group already plays the cast
 * is added at once. Sending such a companion a member's own IP would pull the
 * member out of its group with nothing to put it back.
 *
 * @param msg - The add rooms message
 * @returns How each room went
 */
export async function handleAddRooms(msg: AddRoomsMessage): Promise<AddRoomsResponse> {
  const { tabId, roomIds, startLevels } = msg.payload;
  const session = getSession(tabId);
  if (!session) return { success: false, error: 'No active session', rooms: [] };

  const regroup = session.syncSpeakers && getConnectionState().regroup === true;
  const plan = planCast(roomIds, roomsOf(getSonosState().groups), { regroup });
  if (plan.rooms.length === 0) {
    return { success: false, error: 'error_no_speakers_selected', rooms: [] };
  }

  // As they are asked for: the cast may end before they answer.
  changeAskedRooms(session, { add: plan.rooms.map(refOf) });

  // The rooms already in the cast are added at once; the others start.
  const playing = (room: Room): boolean =>
    regroup
      ? session.roomIds.includes(room.id)
      : session.speakerIps.includes(plan.targetOf[room.id]);
  const starting = plan.rooms.filter((room) => !playing(room));
  const newTargets = [...new Set(starting.map((room) => plan.targetOf[room.id]))];
  const results = new Map<string, { success: boolean; error?: string }>();
  let gone: Leavers = new Map();
  let castEnded = false;

  if (newTargets.length > 0) {
    try {
      const settings = await loadExtensionSettings();
      const startPlan = { ...plan, rooms: starting, targets: newTargets };
      const { answer: response, left } = await awaitStart(session.streamId, () =>
        offscreenBroker.startPlayback(tabId, {
          ...playbackTargets(startPlan, regroup),
          metadata: metadataFor(tabId),
          videoSyncEnabled: session.videoSync,
          startVolume: startVolumeOf(
            starting.map((room) => room.id),
            startLimitOf(settings),
            startLevels,
          ),
        }),
      );
      gone = left;
      for (const result of response?.results ?? []) {
        results.set(result.speakerIp, { success: result.success, error: result.error });
      }
      castEnded = response?.ended === true;
      if (!response) log.warn('Adding rooms: the offscreen document did not answer');
      else if (response.error) log.warn(`Adding rooms failed: ${response.error}`);
    } catch (err) {
      log.warn(`Adding rooms failed: ${String(err)}`);
    }
  }

  // The cast ended while they were joining, and the tab may have its next one.
  if (getSession(tabId) !== session) {
    return { success: false, error: 'No active session', rooms: [] };
  }

  const joined = (room: Room): boolean =>
    playing(room) || results.get(plan.targetOf[room.id])?.success === true;
  // One that joined can have left while the others were joining.
  const added = plan.rooms.filter((room) => joined(room) && !gone.has(plan.targetOf[room.id]));
  const addedTargets = newTargets.filter((ip) => results.get(ip)?.success && !gone.has(ip));
  const named = namedTargets(addedTargets, regroup ? plan.rooms : undefined);
  addToSession(tabId, named.ips, named.names, {
    ids: added.map((room) => room.id),
    targets: Object.fromEntries(added.map((room) => [room.id, plan.targetOf[room.id]])),
  });
  // With the whole cast ending, none of them was refused.
  const refused = castEnded ? [] : plan.rooms.filter((room) => !joined(room));
  // One taken out while this waited is no longer asked for.
  const marked = refused.filter(({ id }) => session.askedRooms.some((asked) => asked.id === id));
  if (marked.length > 0) changeAskedRooms(session, { add: marked.map(refusedRef) });

  // A popup that shut while the rooms were joining hears of a failure in its away line, unless
  // the whole cast ended: the line then leads with that.
  for (const room of refused) await recordJoinFailed(tabId, room.name);

  return {
    success: plan.rooms.some(joined),
    rooms: plan.rooms.map((room) =>
      joined(room)
        ? { roomId: room.id, joined: true }
        : {
            roomId: room.id,
            joined: false,
            error: results.get(plan.targetOf[room.id])?.error ?? 'error_playback_failed',
          },
    ),
  };
}
