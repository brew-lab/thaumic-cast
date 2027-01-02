/**
 * Session Manager Module
 *
 * Manages active cast sessions and their lifecycle.
 *
 * Responsibilities:
 * - Track active cast sessions
 * - Coordinate start/stop lifecycle
 * - Combine session data with cached metadata
 * - Keep Last cast as the rooms the user asked for
 * - Notify popup of changes
 *
 * Dependencies:
 * - metadata-cache: for media states
 * - transport-states: to start afresh with a speaker that a cast leaves
 */

import type {
  ActiveCast,
  EncoderConfig,
  RoomId,
  RoomRef,
  TabMediaState,
} from '@thaumic-cast/protocol';
import { refOf, roomsOf } from '@thaumic-cast/protocol';
import { createLogger } from '@thaumic-cast/shared';
import { recordLastCast } from '../lib/room-sets';
import { getCachedState } from './metadata-cache';
import { notifyPopup } from './notification-service';
import type { Leavers } from './pending-starts';
import { persistenceManager } from './persistence-manager';
import { captureHealthBroadcast, clearCaptureHealthForTab } from './capture-health-state';
import { clearIngestGaps, ingestGapsBroadcast } from './ingest-gaps-state';
import { castMovedBroadcast, clearCastMoved } from './cast-moved-state';
import { getSonosState } from './sonos-state';
import { clearSpeakerHealth, speakerHealthBroadcast } from './speaker-health-state';
import { leaveTransport } from './transport-states';

const log = createLogger('SessionManager');

// ─────────────────────────────────────────────────────────────────────────────
// Power Management
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Requests system keep-awake to prevent throttling during casting.
 * Only requests if not already held.
 */
function requestKeepAwake(): void {
  try {
    chrome.power.requestKeepAwake('system');
    log.info('Requested system keep-awake');
  } catch (err) {
    log.warn('Failed to request keep-awake:', err);
  }
}

/**
 * Releases keep-awake when no active sessions remain.
 */
function releaseKeepAwake(): void {
  try {
    chrome.power.releaseKeepAwake();
    log.info('Released system keep-awake');
  } catch (err) {
    log.warn('Failed to release keep-awake:', err);
  }
}

/** A room the user asked a cast for. */
export interface AskedRoom extends RoomRef {
  /** It was said not to have joined, so Last cast leaves it out unless it joins after all. */
  refused?: true;
}

/**
 * Internal representation of an active cast session.
 * Supports multi-group casting (one stream to multiple speaker groups).
 */
export interface ActiveCastSession {
  /** Unique stream ID from server */
  streamId: string;
  /** Tab ID being captured */
  tabId: number;
  /** Target speaker IP addresses (multi-group support) */
  speakerIps: string[];
  /** Speaker/group display names (parallel array with speakerIps) */
  speakerNames: string[];
  /** The rooms the user chose (player UUIDs), in order. */
  roomIds: string[];
  /** The target (a speakerIps entry) each chosen room plays through, keyed by room id. */
  roomTargets: Record<string, string>;
  /**
   * The rooms the user asked for, in order, which Last cast keeps but for the refused: those
   * cast to and those added, less those they removed. A room that left by itself stays, and one
   * that joined in the Sonos app was never asked for.
   */
  askedRooms: AskedRoom[];
  /** Speakers the user is taking out, until the companion says each has stopped or will not. */
  removingIps: string[];
  /**
   * Speakers that left the cast here which the companion may still hold for it: one that
   * stopped from the Sonos side keeps its session there. A reconnect does not add them back.
   */
  leftSpeakerIps: string[];
  /** When each speaker joined the cast, by IP. */
  joinedAt: Record<string, number>;
  /** Encoder configuration used */
  encoderConfig: EncoderConfig;
  /** Timestamp when cast started */
  startedAt: number;
  /**
   * Whether the cast plays as one Sonos group: regrouped by a companion that regroups (or
   * joined by an older extension's "Play speakers as one group").
   */
  syncSpeakers: boolean;
  /** Capture mode used for this session */
  captureMode: 'tab' | 'browser';
  /**
   * Whether the cast was started with video sync on. The companion latches
   * its measuring for video sync at the start of playback, so this, not the
   * setting as it stands now, says whether the cast's controls can work.
   */
  videoSync: boolean;
  /**
   * Whether video sync is switched on for this cast from its card. Starts on
   * for a cast started with video sync (the setting is the opt-in), and
   * means nothing without {@link videoSync}.
   */
  videoSyncOn: boolean;
  /** Whether the cast was started with Keep the tab awake on. */
  keepTabAudible: boolean;
}

/** The rooms a session was started for, or that were added to it. */
export interface SessionRooms {
  /** The chosen rooms (player UUIDs), in order. */
  ids: string[];
  /** The target each plays through, keyed by room id. */
  targets: Record<string, string>;
  /** The rooms the user asked for, when a cast starts. */
  asked?: AskedRoom[];
  /** The speakers that have left already, when a cast starts. The caller takes them out of it. */
  left?: Leavers;
}

/** In-memory storage of active sessions by tab ID */
const sessions = new Map<number, ActiveCastSession>();

/** Every stream this client has started, from before a session lists it. */
const ownStreams = new Set<string>();

/**
 * Debounced storage for session persistence, registered with manager.
 * Uses immediate persist() calls (not schedule()) since session data is critical
 * and changes are infrequent.
 */
const storage = persistenceManager.register<[number, ActiveCastSession][]>(
  {
    storageKey: 'activeSessions',
    debounceMs: 0, // Not used - we call persist() directly for immediate writes
    loggerName: 'SessionManager',
    serialize: () => Array.from(sessions.entries()),
    restore: (stored) => {
      if (!Array.isArray(stored)) return undefined;

      // Migrate old session formats
      const migrated = (stored as [number, ActiveCastSession][]).map(([tabId, session]) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const legacy = session as any;
        // Migrate single-speaker format to multi-speaker arrays
        if (legacy.speakerIp && !legacy.speakerIps) {
          session.speakerIps = [legacy.speakerIp];
          session.speakerNames = [legacy.speakerName || legacy.speakerIp];
          delete legacy.speakerIp;
          delete legacy.speakerName;
          log.info(`Migrated session for tab ${tabId} from single to multi-speaker format`);
        }
        // Default syncSpeakers to false for sessions created before this field existed
        if (session.syncSpeakers === undefined) {
          session.syncSpeakers = false;
        }
        // Default captureMode to 'tab' for sessions created before this field existed
        if (!session.captureMode) {
          session.captureMode = 'tab';
        }
        // A session stored before this field existed says nothing about how it
        // started, so it gets no video sync controls
        if (session.videoSync === undefined) {
          session.videoSync = false;
        }
        if (session.videoSyncOn === undefined) {
          session.videoSyncOn = session.videoSync;
        }
        // A session stored before this field existed is taken to have had the default
        if (session.keepTabAudible === undefined) {
          session.keepTabAudible = true;
        }
        // A session stored before rooms names none
        if (!Array.isArray(session.roomIds)) session.roomIds = [];
        if (!session.roomTargets) session.roomTargets = {};
        if (!Array.isArray(session.askedRooms)) session.askedRooms = [];
        if (!Array.isArray(session.removingIps)) session.removingIps = [];
        if (!Array.isArray(session.leftSpeakerIps)) session.leftSpeakerIps = [];
        if (!session.joinedAt) session.joinedAt = {};
        return [tabId, session] as [number, ActiveCastSession];
      });

      return migrated;
    },
  },
  (data) => {
    if (data && data.length > 0) {
      sessions.clear();
      for (const [tabId, session] of data) {
        sessions.set(tabId, session);
      }
      log.info(`Restored ${sessions.size} sessions`);
      // Re-request keep-awake for restored sessions
      requestKeepAwake();
    }
  },
);

/**
 * Registers a new cast session.
 * @param tabId - The Chrome tab ID being captured
 * @param streamId - Unique stream ID from server
 * @param speakerIps - Target speaker IP addresses (multi-group support)
 * @param speakerNames - Speaker display names (parallel array)
 * @param encoderConfig - Encoder configuration used
 * @param syncSpeakers - Whether the cast plays as one Sonos group
 * @param captureMode - Whether this session uses tab or browser-wide capture
 * @param videoSync - Whether the cast was started with video sync on
 * @param rooms - The rooms the user chose, and the target each plays through
 * @param keepTabAudible - Whether the cast was started with Keep the tab awake on
 */
export function registerSession(
  tabId: number,
  streamId: string,
  speakerIps: string[],
  speakerNames: string[],
  encoderConfig: EncoderConfig,
  syncSpeakers: boolean,
  captureMode: 'tab' | 'browser' = 'tab',
  videoSync = false,
  rooms: SessionRooms = { ids: [], targets: {} },
  keepTabAudible = true,
): void {
  const wasEmpty = sessions.size === 0;
  const startedAt = Date.now();

  // Own copies: removeSpeakerFromSession splices these in place, so sharing
  // the caller's arrays would let a later removal reach into whatever else
  // still holds them (a request payload, a popup snapshot).
  sessions.set(tabId, {
    streamId,
    tabId,
    speakerIps: [...speakerIps],
    speakerNames: [...speakerNames],
    roomIds: [...rooms.ids],
    roomTargets: { ...rooms.targets },
    askedRooms: [...(rooms.asked ?? [])],
    removingIps: [],
    leftSpeakerIps: [],
    joinedAt: Object.fromEntries(speakerIps.map((ip) => [ip, startedAt])),
    encoderConfig,
    startedAt,
    syncSpeakers,
    captureMode,
    videoSync,
    videoSyncOn: videoSync,
    keepTabAudible,
  });

  leaveOtherCasts(tabId, rooms);
  void recordLastCast(notRefused(rooms.asked ?? []));

  // Request keep-awake on first session to prevent system throttling
  if (wasEmpty) {
    requestKeepAwake();
  }

  persistSessions();
  notifySessionsChanged();
  log.info(
    `Registered session for tab ${tabId}, stream ${streamId}, ${speakerIps.length} speaker(s)`,
  );
}

/**
 * Takes rooms that now play in one cast out of what the other casts were asked for: the user
 * moved them. A room that has left that cast already, and is back in another, stays there.
 * @param tabId - The tab ID of the cast they play in
 * @param rooms - The rooms
 */
function leaveOtherCasts(tabId: number, rooms: SessionRooms): void {
  for (const other of sessions.values()) {
    if (other.tabId === tabId) continue;
    const isBack = (id: RoomId): boolean | undefined =>
      rooms.left?.has(rooms.targets[id]!) && other.roomIds.includes(id);
    const drop = rooms.ids.filter((id) => !isBack(id));
    if (other.askedRooms.some(({ id }) => drop.includes(id))) changeAskedRooms(other, { drop });
  }
}

/**
 * The rooms a speaker plays a cast for.
 * @param session - The cast
 * @param speakerIp - The speaker
 * @returns Their ids
 */
function roomIdsAt(session: ActiveCastSession, speakerIp: string): RoomId[] {
  return session.roomIds.filter((id) => session.roomTargets[id] === speakerIp);
}

/**
 * Names rooms as a set keeps them.
 * @param ids - The rooms
 * @returns Those the household has
 */
function roomRefs(ids: readonly RoomId[]): RoomRef[] {
  return roomsOf(getSonosState().groups)
    .filter(({ id }) => ids.includes(id))
    .map(refOf);
}

/**
 * The rooms Last cast keeps of those a cast was asked for.
 * @param asked - The rooms asked for
 * @returns Those that were not refused
 */
function notRefused(asked: readonly AskedRoom[]): RoomRef[] {
  return asked.filter(({ refused }) => !refused);
}

/**
 * Changes the rooms the user asked a cast for. They are Last cast, unless a later cast runs.
 * With none left that was asked for, the rooms the cast has stand in. Taking out its last room
 * is a stop, which changes nothing.
 * @param session - The cast. It may have ended since the user asked.
 * @param change - What to change
 * @param change.add - Rooms to put at the end
 * @param change.drop - Rooms to take out
 */
export function changeAskedRooms(
  session: ActiveCastSession,
  { add = [], drop = [] }: { add?: readonly AskedRoom[]; drop?: readonly RoomId[] },
): void {
  const staying = session.roomIds.filter(
    (id) => !drop.includes(id) && !session.removingIps.includes(session.roomTargets[id]!),
  );
  if (staying.length === 0 && add.length === 0) return;
  const moved = [...drop, ...add.map(({ id }) => id)];
  const refused = session.askedRooms.filter((room) => room.refused).map(({ id }) => id);
  session.askedRooms = [...session.askedRooms.filter(({ id }) => !moved.includes(id)), ...add];
  persistSessions();
  // Last cast never had the refused, and may be that of a later cast that is over.
  if (add.length === 0 && drop.every((id) => refused.includes(id))) return;
  if ([...sessions.values()].some(({ startedAt }) => startedAt > session.startedAt)) return;
  const last = notRefused(session.askedRooms);
  void recordLastCast(last.length > 0 ? last : roomRefs(staying));
}

/**
 * The user takes a speaker out of a cast: its rooms are no longer asked for.
 * @param session - The cast
 * @param speakerIp - The speaker
 */
export function beginRemoval(session: ActiveCastSession, speakerIp: string): void {
  session.removingIps.push(speakerIp);
  changeAskedRooms(session, { drop: roomIdsAt(session, speakerIp) });
}

/**
 * A speaker the user took out plays on, so its rooms are asked for again.
 * @param session - The cast
 * @param speakerIp - The speaker
 */
export function undoRemoval(session: ActiveCastSession, speakerIp: string): void {
  if (!session.removingIps.includes(speakerIp)) return;
  session.removingIps = session.removingIps.filter((ip) => ip !== speakerIp);
  changeAskedRooms(session, { add: roomRefs(roomIdsAt(session, speakerIp)) });
}

/**
 * Removes a cast session.
 * @param tabId - The Chrome tab ID to remove
 */
export function removeSession(tabId: number): void {
  const session = sessions.get(tabId);
  if (session) {
    sessions.delete(tabId);

    // Release keep-awake when no sessions remain
    if (sessions.size === 0) {
      releaseKeepAwake();
    }

    // Drop any capture-health state tied to this session so the popup's
    // alert clears as soon as the cast stops.
    if (clearCaptureHealthForTab(tabId)) {
      notifyPopup(captureHealthBroadcast());
    }
    speakersLeft(session.speakerIps);
    if (clearIngestGaps(session.streamId)) {
      notifyPopup(ingestGapsBroadcast());
    }
    if (clearCastMoved(session.streamId)) {
      notifyPopup(castMovedBroadcast());
    }

    persistSessions();
    notifySessionsChanged();
    log.info(`Removed session for tab ${tabId}`);
  }
}

/**
 * Removes every cast session, each as removeSession does. For tests, which start from none.
 */
export function clearAllSessions(): void {
  for (const tabId of getActiveTabIds()) removeSession(tabId);
}

/**
 * Forgets what was known of speakers that have just left a session, unless another one holds
 * them. The companion reports a speaker's health only while it plays a stream, and its transport
 * state was the cast's. To be called before the popup hears that the cast is gone, so it never
 * sees a speaker in no cast with a cast's state.
 * @param speakerIps - The speakers
 */
function speakersLeft(speakerIps: readonly string[]): void {
  const free = speakerIps.filter((speakerIp) => !getSessionBySpeakerIp(speakerIp));
  let healthChanged = false;
  for (const speakerIp of free) {
    if (clearSpeakerHealth(speakerIp)) healthChanged = true;
  }
  if (healthChanged) {
    notifyPopup(speakerHealthBroadcast());
  }
  if (leaveTransport(free)) {
    notifyPopup({ type: 'WS_STATE_CHANGED', state: getSonosState() });
  }
}

/**
 * Checks if a tab has an active session.
 * @param tabId - The Chrome tab ID
 * @returns True if the tab has an active session
 */
export function hasSession(tabId: number): boolean {
  return sessions.has(tabId);
}

/**
 * Gets the session for a specific tab.
 * @param tabId - The Chrome tab ID
 * @returns The session or undefined if not found
 */
export function getSession(tabId: number): ActiveCastSession | undefined {
  return sessions.get(tabId);
}

/**
 * Finds a session by speaker IP address.
 * Used when Sonos reports a source change to find the affected cast.
 * Searches within the speakerIps array for multi-group support.
 * @param speakerIp - The speaker IP address
 * @returns The session or undefined if not found
 */
export function getSessionBySpeakerIp(speakerIp: string): ActiveCastSession | undefined {
  for (const session of sessions.values()) {
    if (session.speakerIps.includes(speakerIp)) {
      return session;
    }
  }
  return undefined;
}

/**
 * Adds speakers and rooms to a running session (ADD_ROOMS). Speakers and
 * rooms it already has are skipped.
 * @param tabId - The tab ID of the session
 * @param speakerIps - The new targets that began playing
 * @param speakerNames - Their display names (parallel array)
 * @param rooms - The rooms added, and the target each plays through
 * @returns True if the session exists
 */
export function addToSession(
  tabId: number,
  speakerIps: string[],
  speakerNames: string[],
  rooms: SessionRooms,
): boolean {
  const session = sessions.get(tabId);
  if (!session) return false;

  speakerIps.forEach((ip, index) => {
    if (session.speakerIps.includes(ip)) return;
    session.speakerIps.push(ip);
    session.speakerNames.push(speakerNames[index] ?? ip);
    session.joinedAt[ip] = Date.now();
  });
  session.leftSpeakerIps = session.leftSpeakerIps.filter((ip) => !speakerIps.includes(ip));
  for (const id of rooms.ids) {
    if (!session.roomIds.includes(id)) session.roomIds.push(id);
    const target = rooms.targets[id];
    if (target) session.roomTargets[id] = target;
  }
  leaveOtherCasts(tabId, rooms);
  // Said not to have joined, and here after all.
  const late = session.askedRooms.filter(({ id, refused }) => refused && rooms.ids.includes(id));
  if (late.length > 0) changeAskedRooms(session, { add: late.map(refOf) });

  persistSessions();
  notifySessionsChanged();
  log.info(`Added ${rooms.ids.length} room(s) to the session for tab ${tabId}`);
  return true;
}

/**
 * Removes a specific speaker from a session.
 * Used for partial speaker removal when one speaker changes source externally.
 * The last one is not removed this way: the cast ends with it (endCast). A speaker the
 * companion may still hold is remembered as having left (see {@link keepLeftSpeakers}).
 * @param tabId - The tab ID of the session
 * @param speakerIp - The speaker IP address to remove
 * @param stillHeld - Whether the companion may still hold a session for the speaker: false
 *   when it stopped the speaker itself
 * @returns True if the speaker was removed, false if not found
 */
export function removeSpeakerFromSession(
  tabId: number,
  speakerIp: string,
  stillHeld = true,
): boolean {
  const session = sessions.get(tabId);
  if (!session) return false;

  const index = session.speakerIps.indexOf(speakerIp);
  if (index === -1) return false;

  // Remove the speaker, its name and the rooms it played for
  session.speakerIps.splice(index, 1);
  session.speakerNames.splice(index, 1);
  delete session.joinedAt[speakerIp];
  session.removingIps = session.removingIps.filter((ip) => ip !== speakerIp);
  session.roomIds = session.roomIds.filter((id) => session.roomTargets[id] !== speakerIp);
  for (const [id, target] of Object.entries(session.roomTargets)) {
    if (target === speakerIp) delete session.roomTargets[id];
  }

  if (stillHeld && !session.leftSpeakerIps.includes(speakerIp)) {
    session.leftSpeakerIps.push(speakerIp);
  }
  speakersLeft([speakerIp]);
  persistSessions();
  notifySessionsChanged();
  log.info(
    `Removed speaker ${speakerIp} from session for tab ${tabId}, ${session.speakerIps.length} speaker(s) remaining`,
  );
  return true;
}

/**
 * Keeps only the speakers that left a cast which the companion may still hold, forgetting
 * the rest: once the companion has let a speaker go, a session it records for the speaker
 * after that is a new join.
 * @param tabId - The tab ID of the session
 * @param keep - Whether the companion may still hold the speaker that left
 */
export function keepLeftSpeakers(tabId: number, keep: (speakerIp: string) => boolean): void {
  const session = sessions.get(tabId);
  if (!session) return;
  const kept = session.leftSpeakerIps.filter(keep);
  if (kept.length === session.leftSpeakerIps.length) return;
  session.leftSpeakerIps = kept;
  persistSessions();
}

/**
 * Switches video sync on or off for a cast, from its card.
 * @param tabId - The tab ID of the session
 * @param on - On or off
 * @returns True when the session exists
 */
export function setVideoSyncOn(tabId: number, on: boolean): boolean {
  const session = sessions.get(tabId);
  if (!session) return false;
  if (session.videoSyncOn !== on) {
    session.videoSyncOn = on;
    persistSessions();
  }
  return true;
}

/**
 * Records that a stream is this client's own. Its cast is only starting, so no session lists it.
 * @param streamId - The stream ID from the server
 */
export function claimStream(streamId: string): void {
  ownStreams.add(streamId);
}

/**
 * Tells this client's own streams from other clients'.
 * @param streamId - The stream ID from the server
 * @returns True for a stream this client has started, its cast starting, running or over
 */
export function isOwnStream(streamId: string): boolean {
  return ownStreams.has(streamId);
}

/**
 * Finds a session by stream ID.
 * Used when the desktop app reports a stream ended to find the affected cast.
 * @param streamId - The stream ID from the server
 * @returns The session or undefined if not found
 */
export function getSessionByStreamId(streamId: string): ActiveCastSession | undefined {
  for (const session of sessions.values()) {
    if (session.streamId === streamId) {
      return session;
    }
  }
  return undefined;
}

/**
 * Checks if any active session uses tab capture mode.
 * @returns True if at least one tab capture session exists
 */
export function hasTabCaptureSessions(): boolean {
  for (const session of sessions.values()) {
    if (session.captureMode === 'tab') return true;
  }
  return false;
}

/**
 * Checks if any active session uses browser-wide capture mode.
 * @returns True if at least one browser capture session exists
 */
export function hasBrowserCaptureSessions(): boolean {
  for (const session of sessions.values()) {
    if (session.captureMode === 'browser') return true;
  }
  return false;
}

/**
 * Gets all active sessions.
 * @returns Array of all active sessions
 */
export function getAllSessions(): ActiveCastSession[] {
  return Array.from(sessions.values());
}

/**
 * Gets the number of active sessions.
 * @returns The session count
 */
export function getSessionCount(): number {
  return sessions.size;
}

/**
 * Gets all tab IDs with active sessions.
 * @returns Array of tab IDs
 */
export function getActiveTabIds(): number[] {
  return Array.from(sessions.keys());
}

/**
 * Creates an ActiveCast object by combining session data with cached media state.
 * @param session - The active cast session
 * @returns The complete ActiveCast object for display
 */
function toActiveCast(session: ActiveCastSession): ActiveCast {
  // Get cached media state or create a minimal fallback
  const mediaState: TabMediaState = getCachedState(session.tabId) ?? {
    tabId: session.tabId,
    tabTitle: '',
    tabFavicon: undefined,
    tabOgImage: undefined,
    metadata: null,
    supportedActions: [],
    playbackState: 'none',
    updatedAt: Date.now(),
  };

  return {
    streamId: session.streamId,
    tabId: session.tabId,
    mediaState,
    speakerIps: session.speakerIps,
    speakerNames: session.speakerNames,
    roomIds: session.roomIds,
    encoderConfig: session.encoderConfig,
    startedAt: session.startedAt,
    syncSpeakers: session.syncSpeakers,
    videoSync: session.videoSync,
    keepTabAudible: session.keepTabAudible,
    captureMode: session.captureMode,
  };
}

/**
 * Converts all sessions to ActiveCast array for popup display.
 * Combines session data with cached media state.
 * @returns Array of ActiveCast objects
 */
export function getActiveCasts(): ActiveCast[] {
  return Array.from(sessions.values()).map(toActiveCast);
}

/**
 * Notifies popup that sessions have changed.
 * Called after session registration or removal.
 */
function notifySessionsChanged(): void {
  notifyPopup({
    type: 'ACTIVE_CASTS_CHANGED',
    casts: getActiveCasts(),
  });
}

/**
 * Called when metadata updates for a casting tab.
 * Notifies popup so it can update the display.
 * @param tabId - The tab ID that had metadata updated
 */
export function onMetadataUpdate(tabId: number): void {
  if (sessions.has(tabId)) {
    notifySessionsChanged();
  }
}

/**
 * Persists sessions to session storage immediately.
 * Uses storage.persist() directly (not schedule()) for critical data.
 */
function persistSessions(): void {
  storage.persist();
}
