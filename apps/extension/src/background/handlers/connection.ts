/**
 * Connection Handlers
 *
 * Manages desktop app discovery and WebSocket connection lifecycle.
 *
 * Responsibilities:
 * - Desktop app discovery
 * - WebSocket connection via offscreen
 * - Connection state management
 * - Handle connection events
 *
 * Non-responsibilities:
 * - Offscreen document lifecycle (handled by offscreen-manager.ts)
 * - Sonos state management (handled by sonos-state.ts)
 */

import { createLogger } from '@thaumic-cast/shared';
import type { SonosStateSnapshot } from '@thaumic-cast/protocol';
import type {
  EnsureConnectionResponse,
  NetworkEventMessage,
  TopologyEventMessage,
  WsConnectedMessage,
} from '../../lib/messages';
import { noop } from '../../lib/noop';
import { discoverDesktopApp, discoveryFailureError } from '../discovery';
import {
  getConnectionState,
  setConnected,
  setConnectionError,
  setConnectionMetadata,
  clearConnectionState,
  setNetworkHealth,
  forgetNoReplyDismissal,
  setDesktopApp,
  setCompanionAudio,
} from '../connection-state';
import { setSonosState, getSonosState as getStoredSonosState, updateGroups } from '../sonos-state';
import { checkAndReconnect, ensureOffscreen } from '../offscreen-manager';
import { offscreenBroker } from '../offscreen-broker';
import { notifyPopup } from '../notification-service';
import {
  clearAllSessions,
  getAllSessions,
  getSessionBySpeakerIp,
  getSessionCount,
  removeAllSessions,
} from '../session-manager';
import {
  castRoomsOf,
  markConnectionRecovered,
  recordCastEnded,
  recordConnectionLost,
  speakerNameOf,
} from '../away-log';
import {
  applySpeakerHealthEvent,
  clearAllSpeakerHealth,
  speakerHealthBroadcast,
} from '../speaker-health-state';
import { clearAllIngestGaps, ingestGapsBroadcast } from '../ingest-gaps-state';
import { addRoomsJoinedWhileAway } from '../sonos-event-handlers';
import { castMovedBroadcast, clearAllCastMoved } from '../cast-moved-state';

const log = createLogger('Background');

/** Result of discovering and caching desktop app info. */
export interface DiscoverResult {
  /** The discovered app URL */
  url: string;
  /** Maximum concurrent streams allowed */
  maxStreams: number;
}

/**
 * Connects to the desktop app WebSocket via offscreen document.
 * @param serverUrl - The desktop app HTTP URL
 */
export async function connectWebSocket(serverUrl: string): Promise<void> {
  await ensureOffscreen();
  const wsUrl = serverUrl.replace(/^http/, 'ws') + '/ws';
  log.info(`Connecting WebSocket to: ${wsUrl}`);
  await offscreenBroker.connectWebSocket(wsUrl);
}

/**
 * Handles WS_CONNECT request from popup.
 * Caches the desktop app URL and initiates WebSocket connection.
 * @param url - The desktop app URL (HTTP or WS format)
 * @param maxStreams - Optional max streams limit to cache
 */
export async function handleWsConnectRequest(url: string, maxStreams?: number): Promise<void> {
  // Convert HTTP URL to WebSocket URL if needed, normalize to base URL
  const baseUrl = url.replace(/\/ws$/, '').replace(/^ws/, 'http');

  // Cache the URL for instant popup display
  if (maxStreams !== undefined) {
    setDesktopApp(baseUrl, maxStreams);
  }

  await connectWebSocket(baseUrl);
}

/**
 * Discovers the desktop app and returns the result.
 * Discovery now updates connection-state internally via setDesktopApp().
 * @returns The discovered app info, or null if not found
 */
export async function discoverAndCache(): Promise<DiscoverResult | null> {
  const app = await discoverDesktopApp();
  if (!app) return null;
  // Note: setDesktopApp is now called inside discoverDesktopApp
  return { url: app.url, maxStreams: app.maxStreams };
}

/**
 * Handles WebSocket connected event from offscreen: it comes with every `INITIAL_STATE`, which
 * the companion also sends again on a connection that fell behind.
 * @param msg - The Sonos state, the companion's versions, its audio settings and the speakers'
 *   health
 */
export function handleWsConnected(msg: WsConnectedMessage): void {
  const { state, companionAudio = null, networkHealth, networkHealthReason } = msg;
  setConnected(true);
  setConnectionMetadata(msg);
  setCompanionAudio(companionAudio);
  notifyPopup({ type: 'COMPANION_AUDIO_CHANGED', audio: companionAudio });
  setSonosState(state);
  addRoomsJoinedWhileAway(state);
  void markConnectionRecovered();
  log.info('WebSocket connected');

  // The companion reports the health again only when it changes, so what it says here also
  // replaces what an earlier connection left behind.
  log.info('Initial network health:', networkHealth, networkHealthReason);
  setNetworkHealth(networkHealth, networkHealthReason);
  if (Object.keys(state.transportStates).length > 0) forgetNoReplyDismissal();

  // An open popup takes the Sonos state from this, and asks for the connection state again.
  notifyPopup({
    type: 'WS_STATE_CHANGED',
    state,
  });
}

/**
 * Handles temporary WebSocket disconnect (will attempt reconnect).
 */
export function handleWsTemporarilyDisconnected(): void {
  setConnected(false);
  forgetSpeakerReadings();
  // The companion quitting, restarting or sleeping; the offscreen document reconnects. Only
  // giving up (handleWsPermanentlyDisconnected) is worth a warning.
  log.info('WebSocket disconnected, reconnecting...');
  notifyPopup({ type: 'WS_CONNECTION_LOST', reason: 'reconnecting' });
}

/**
 * Looks for the companion once its address answers nothing, or has refused connections for
 * longer than a restart takes, and connects where it answers. The desktop app takes the first
 * free port of its range each time it starts, while the offscreen document retries only the
 * address it was given.
 */
export async function handleWsNotAnswering(): Promise<void> {
  const app = await discoverAndCache();
  if (app) await connectWebSocket(app.url);
}

/**
 * Handles WebSocket permanently disconnected event.
 * Clears all sessions since desktop is unreachable.
 */
export function handleWsPermanentlyDisconnected(): void {
  // Remembered for the away line: it says so once the connection is back.
  void recordConnectionLost(getSessionCount());
  // Clear all sessions - offscreen's stopAllSessions() terminates workers
  // synchronously, so SESSION_DISCONNECTED messages are never sent
  clearAllSessions();
  forgetSpeakerReadings();
  setConnectionError('error_connection_lost');
  log.warn('WebSocket permanently disconnected');
  notifyPopup({ type: 'WS_CONNECTION_LOST', reason: 'max_retries_exceeded' });
}

/**
 * Ends every cast the worker still lists after the offscreen document that held them has
 * gone: their audio and the companion connection went with it. Each one is announced as an
 * auto-stop (`offscreen_gone`), to an open popup and in the away log, so the cast is not
 * simply missing the next time the popup opens.
 * @returns Resolves when every ended cast is recorded
 */
export async function endCastsWithoutOffscreen(): Promise<void> {
  const ended = getAllSessions().map((session) => {
    const speakerIp = session.speakerIps[0] ?? '0.0.0.0';
    return {
      tabId: session.tabId,
      speakerIp,
      castRooms: castRoomsOf(session.speakerIps.length > 0 ? session.speakerIps : [speakerIp]),
      speakerName: speakerNameOf(speakerIp),
    };
  });
  if (removeAllSessions() === 0) return;
  log.warn(`The offscreen document has gone; ended ${ended.length} cast(s)`);

  for (const cast of ended) {
    notifyPopup({
      type: 'CAST_AUTO_STOPPED',
      tabId: cast.tabId,
      speakerIp: cast.speakerIp,
      reason: 'offscreen_gone',
    });
    await recordCastEnded(cast.tabId, cast.castRooms, cast.speakerName, 'offscreen_gone');
  }
}

/**
 * Handles the offscreen document's lifeline port dropping (lib/offscreen-lifeline). If the
 * document is really gone, its casts and companion connection are over: ends the casts,
 * marks the connection lost and opens a new document to reconnect. A port that drops while
 * the document is still there changes nothing.
 */
export async function handleOffscreenGone(): Promise<void> {
  const existing = await chrome.runtime.getContexts({
    contextTypes: [chrome.runtime.ContextType.OFFSCREEN_DOCUMENT],
  });
  if (existing.length > 0) return;

  await endCastsWithoutOffscreen();
  setConnected(false);
  forgetSpeakerReadings();
  notifyPopup({ type: 'WS_CONNECTION_LOST', reason: 'reconnecting' });
  await checkAndReconnect(connectWebSocket);
}

/**
 * Drops every speaker-health reading and ingest-gaps report and tells the
 * popup. The companion's verdicts only hold while it is connected and
 * reporting; after a reconnect it sends fresh ones for whatever is still
 * playing.
 */
export function forgetSpeakerReadings(): void {
  if (clearAllSpeakerHealth()) {
    notifyPopup(speakerHealthBroadcast());
  }
  if (clearAllIngestGaps()) {
    notifyPopup(ingestGapsBroadcast());
  }
  if (clearAllCastMoved()) {
    notifyPopup(castMovedBroadcast());
  }
}

/**
 * Ensures connection to the desktop app.
 * Discovers and connects if needed, returns current connection state.
 * This centralizes all discovery/connection logic in the background.
 * @returns The connection result
 */
export async function ensureConnection(): Promise<EnsureConnectionResponse> {
  // After giving up on it, the companion may be at another port by now.
  const known = getConnectionState();
  if (known.desktopAppUrl && known.lastError) await discoverAndCache();

  // Read only now: the connection may have come back while it was looked for.
  const connState = getConnectionState();

  // Already connected - notify popup and return current state
  if (connState.connected) {
    // Send state update in case popup missed the original WS_STATE_CHANGED
    notifyPopup({
      type: 'WS_STATE_CHANGED',
      state: getStoredSonosState(),
    });
    return {
      connected: true,
      desktopAppUrl: connState.desktopAppUrl,
      maxStreams: connState.maxStreams,
      error: null,
    };
  }

  // Have a cached URL - try to reconnect
  if (connState.desktopAppUrl) {
    try {
      await connectWebSocket(connState.desktopAppUrl);
      // Connection is async - return optimistically, WS_STATE_CHANGED will confirm
      return {
        connected: getConnectionState().connected, // Usually not yet confirmed, but connecting
        desktopAppUrl: connState.desktopAppUrl,
        maxStreams: connState.maxStreams,
        error: null,
      };
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      log.warn('Reconnection failed, will try discovery:', message);
      // Fall through to discovery
    }
  }

  // No cached URL or reconnection failed - discover desktop app
  try {
    const app = await discoverAndCache();
    if (!app) {
      const error = await discoveryFailureError();
      clearConnectionState();
      setConnectionError(error);
      notifyPopup({
        type: 'CONNECTION_ATTEMPT_FAILED',
        error,
        canRetry: true, // No auto-retry for discovery, user can retry manually
      });
      return {
        connected: false,
        desktopAppUrl: null,
        maxStreams: null,
        error,
      };
    }

    // Connect WebSocket
    await connectWebSocket(app.url);

    // Connection is async - return optimistically
    return {
      connected: false, // Not yet confirmed, but connecting
      desktopAppUrl: app.url,
      maxStreams: app.maxStreams,
      error: null,
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    log.error('Discovery/connection failed:', message);
    notifyPopup({
      type: 'CONNECTION_ATTEMPT_FAILED',
      error: message,
      canRetry: true, // Network errors may be transient
    });
    return {
      connected: false,
      desktopAppUrl: null,
      maxStreams: null,
      error: message,
    };
  }
}

/**
 * Drops the current connection and connects to whatever the server settings
 * now point at. Runs when the server settings change and when the host
 * permission for a custom server is granted or revoked, since that server is
 * only reachable while the permission is held.
 */
export async function reapplyServerConfig(): Promise<void> {
  log.info('Server settings changed, reconnecting...');

  // Also when only trying to connect: the attempts at the old address must end
  await offscreenBroker.disconnectWebSocket().catch(noop);

  // Clear connection state to force fresh discovery
  forgetSpeakerReadings();
  clearConnectionState();
  // It was for the old server's speakers. After the clearing: it is kept while "No reply" lasts
  forgetNoReplyDismissal();

  // Notify popup of connection state change
  notifyPopup({ type: 'WS_CONNECTION_LOST', reason: 'settings_changed' });

  // Connects to what it finds, and tells the popup when it finds nothing
  await ensureConnection();
}

/**
 * Returns the current Sonos state.
 * @returns Object with state (null if no groups discovered)
 */
export function getSonosState(): { state: SonosStateSnapshot | null } {
  const state = getStoredSonosState();
  // Return null if state is empty (no groups)
  const hasState = state.groups.length > 0;
  return { state: hasState ? state : null };
}

/**
 * Handles NETWORK_EVENT from offscreen: overall network health changes and
 * speaker buffer health, with the companion's speaker notices. Event types
 * this build does not know arrive tagged `unrecognized` by the message schema
 * and are ignored.
 * @param payload - The network event payload
 */
export function handleNetworkEvent(payload: NetworkEventMessage['payload']): void {
  switch (payload.type) {
    case 'healthChanged': {
      const reason = payload.reason ?? null;
      setNetworkHealth(payload.health, reason);
      forgetNoReplyDismissal();
      notifyPopup({
        type: 'NETWORK_HEALTH_CHANGED',
        health: payload.health,
        reason,
      });
      break;
    }
    case 'speakerHealth': {
      // The companion sends this only to the stream's owner, but a reading
      // for a stream this speaker has since left (a late event from a cast
      // that just ended or was replaced) must not raise a warning.
      if (getSessionBySpeakerIp(payload.speakerIp)?.streamId !== payload.streamId) {
        log.debug(
          `Ignoring speaker health for ${payload.speakerIp}: stream ${payload.streamId} ` +
            'is not its active cast',
        );
        return;
      }
      applySpeakerHealthEvent(payload);
      notifyPopup(speakerHealthBroadcast());
      break;
    }
    case 'unrecognized':
      log.debug(`Ignoring unknown network event type: ${payload.eventType}`);
      break;
  }
}

/**
 * Handles TOPOLOGY_EVENT from offscreen (group discovery results). Other
 * topology event types arrive tagged `unrecognized` and are ignored.
 * @param payload - The topology event payload
 */
export function handleTopologyEvent(payload: TopologyEventMessage['payload']): void {
  if (payload.type === 'groupsDiscovered') {
    const newState = updateGroups(payload.groups);
    notifyPopup({
      type: 'WS_STATE_CHANGED',
      state: newState,
    });
    log.info(`Groups discovered: ${payload.groups.length} groups`);
  } else {
    log.debug(`Ignoring topology event type: ${payload.eventType}`);
  }
}
