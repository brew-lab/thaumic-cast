/**
 * Control WebSocket Connection Module
 *
 * Manages the WebSocket connection to the desktop app for:
 * - State monitoring (INITIAL_STATE, events)
 * - Control commands (volume, mute)
 * - Heartbeat to keep connection alive
 *
 * Responsibilities:
 * - WebSocket lifecycle (connect, reconnect, disconnect)
 * - Heartbeat management
 * - Command sending
 *
 * Non-responsibilities:
 * - Audio streaming (handled by StreamSession)
 * - Message routing (handled by handlers.ts)
 */

import { createLogger } from '@thaumic-cast/shared';
import { CompanionAudioSchema } from '@thaumic-cast/protocol';
import type { SonosStateSnapshot, WsControlCommand } from '@thaumic-cast/protocol';
import type { WsStatusResponse } from '../lib/messages';
import { stopAllSessions } from './stream-session';
import { noop } from '../lib/noop';
import { exponentialBackoff } from '../lib/backoff';
import { isExpectedClose } from './ws-close';

const log = createLogger('Offscreen');

const MAX_RECONNECT_ATTEMPTS = 10;
/**
 * Attempts that give the companion the time a restart takes: an update from 0.12 kept it away
 * for 21 s, and the seventh comes after 22 s. Only then may it be at another port.
 */
const RESTART_ATTEMPTS = 7;
/** How long an attempt may take, up to the companion's first message. */
const ANSWER_TIMEOUT = 5000;
/** Heartbeat interval (5 seconds - the companion gives up on a silent client after 30 s) */
const CONTROL_HEARTBEAT_INTERVAL = 5000;
/** Heartbeats the companion may leave unanswered, each with 5 s to answer, before it is gone. */
const MAX_UNANSWERED_HEARTBEATS = 3;

interface ControlConnection {
  ws: WebSocket;
  url: string;
  /** Runs until the companion's first message. */
  answerTimer: ReturnType<typeof setTimeout>;
  heartbeatTimer: ReturnType<typeof setInterval> | null;
  /** Heartbeats sent since the companion last sent anything. */
  unansweredHeartbeats: number;
}

/** Control WebSocket connection state. */
let controlConnection: ControlConnection | null = null;
/** Attempts of this round, made or waiting; connections asked for do not count. */
let reconnectAttempts = 0;
/** Waits for the next attempt of the round. */
let reconnectTimer: ReturnType<typeof setTimeout> | null = null;

/**
 * Connects the control WebSocket to the desktop app. Changes nothing when it is connected or
 * connecting to that address already, and nothing about when the next attempt is due.
 * @param url - The WebSocket URL to connect to
 */
export function connectControlWebSocket(url: string): void {
  const state = controlConnection?.ws.readyState;
  if (
    controlConnection?.url === url &&
    (state === WebSocket.OPEN || state === WebSocket.CONNECTING)
  ) {
    log.info('Control WS already connected or connecting');
    return;
  }

  log.info(`Connecting control WebSocket to: ${url}`);
  // Leaving one companion for another: nothing known of the first holds any more.
  if (state === WebSocket.OPEN) {
    chrome.runtime.sendMessage({ type: 'WS_DISCONNECTED' }).catch(noop);
  }
  closeControlSocket();

  const ws = new WebSocket(url);

  const connection: ControlConnection = {
    ws,
    url,
    answerTimer: setTimeout(handleControlSilent, ANSWER_TIMEOUT),
    heartbeatTimer: null,
    unansweredHeartbeats: 0,
  };
  controlConnection = connection;

  ws.onopen = () => {
    log.info('Control WebSocket connected');
    startControlHeartbeat();
  };

  ws.onmessage = (event) => {
    connection.unansweredHeartbeats = 0;
    if (typeof event.data !== 'string') return;

    try {
      const message = JSON.parse(event.data);
      log.debug('Control WS received:', message.type || message.category);

      // INITIAL_STATE on connect
      if (message.type === 'INITIAL_STATE') {
        // Only this says that the companion is there: any program can accept a connection.
        clearTimeout(connection.answerTimer);
        stopControlReconnect();
        // Forward Sonos state + companion version metadata in a single
        // message. Combining them avoids ordering races at the background:
        // by the time the popup re-fetches connection state in response to
        // WS_CONNECTED, the companion fields are already populated.
        //
        // Pre-0.4.0 companions omit the version fields; we send nulls in
        // that case so the popup can tell "old companion that can't report
        // its version" apart from "never connected".
        const payload = message.payload as {
          appVersion?: unknown;
          protocolVersion?: unknown;
          appType?: unknown;
          companionAudio?: unknown;
          networkHealth?: unknown;
          networkHealthReason?: unknown;
        };
        // Malformed or absent settings become null rather than failing the
        // whole WS_CONNECTED message at the background's validation.
        const companionAudio = CompanionAudioSchema.safeParse(payload.companionAudio);
        chrome.runtime
          .sendMessage({
            type: 'WS_CONNECTED',
            state: message.payload as SonosStateSnapshot,
            appVersion: typeof payload.appVersion === 'string' ? payload.appVersion : null,
            protocolVersion:
              typeof payload.protocolVersion === 'string' ? payload.protocolVersion : null,
            appType:
              payload.appType === 'desktop' || payload.appType === 'server'
                ? payload.appType
                : null,
            companionAudio: companionAudio.success ? companionAudio.data : null,
            networkHealth: payload.networkHealth,
            networkHealthReason: payload.networkHealthReason,
          })
          .catch(noop);
      }
      // Network broadcast events (separate category)
      else if (message.category === 'network') {
        chrome.runtime
          .sendMessage({
            type: 'NETWORK_EVENT',
            payload: message,
          })
          .catch(noop);
      }
      // Topology broadcast events (discovery results)
      else if (message.category === 'topology') {
        chrome.runtime
          .sendMessage({
            type: 'TOPOLOGY_EVENT',
            payload: message,
          })
          .catch(noop);
      }
      // Broadcast events (sonos/stream)
      else if (message.category) {
        chrome.runtime
          .sendMessage({
            type: 'SONOS_EVENT',
            payload: message,
          })
          .catch(noop);
      }
    } catch (err) {
      log.warn('Failed to parse control WS message:', err);
    }
  };

  ws.onclose = (event) => {
    // Reconnecting below is the recovery; only giving up is worth a warning.
    const message = `Control WebSocket closed: ${event.code}`;
    if (isExpectedClose(event.code)) log.info(message);
    else log.warn(message);
    handleControlLost();
  };

  ws.onerror = () => {
    // An error event carries nothing; the close that always follows says what happened.
    log.debug('Control WebSocket error');
  };
}

/**
 * Drops a connection on which nothing is answered.
 */
function handleControlSilent(): void {
  log.info('The companion does not answer');
  handleControlLost(true);
}

/**
 * Tells the background that the connection is lost, and sets about getting it back: with
 * attempts of its own, further and further apart, and by having the background look for the
 * companion at the other ports.
 * @param silent - Whether the address accepts connections and answers nothing. A companion
 *   that restarts refuses them, so this one hangs or has moved.
 */
function handleControlLost(silent = false): void {
  closeControlSocket();
  // Notify background immediately so UI updates
  chrome.runtime.sendMessage({ type: 'WS_DISCONNECTED' }).catch(noop);

  // One that was asked for failed; the next attempt is already waiting its turn.
  if (!controlConnection || reconnectTimer) return;

  if (reconnectAttempts >= MAX_RECONNECT_ATTEMPTS) {
    // The companion is gone (quit, or the computer it runs on is off). Not a fault in the
    // extension, but the casts have to stop, so it is worth a warning.
    log.warn('Control WS max reconnect attempts exceeded');
    // Stop all active sessions (tab + browser capture) - desktop is unreachable
    stopAllSessions();
    chrome.runtime.sendMessage({ type: 'WS_PERMANENTLY_DISCONNECTED' }).catch(noop);
    disconnectControlWebSocket();
    return;
  }

  if (silent || reconnectAttempts >= RESTART_ATTEMPTS) {
    chrome.runtime.sendMessage({ type: 'WS_NOT_ANSWERING' }).catch(noop);
  }

  reconnectAttempts++;
  const delay = exponentialBackoff(reconnectAttempts, 500, 5000);
  log.info(`Reconnecting control WS in ${delay}ms (attempt ${reconnectAttempts})...`);
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    if (controlConnection) connectControlWebSocket(controlConnection.url);
  }, delay);
}

/**
 * Ends the round of attempts, so the next one has them all to go.
 */
function stopControlReconnect(): void {
  if (reconnectTimer) clearTimeout(reconnectTimer);
  reconnectTimer = null;
  reconnectAttempts = 0;
}

/**
 * Closes the current socket and cancels its timers. Nothing is heard from it again: with a
 * companion that hangs its close event would come late, over whatever has replaced it.
 */
function closeControlSocket(): void {
  if (!controlConnection) return;
  clearTimeout(controlConnection.answerTimer);
  stopControlHeartbeat();
  controlConnection.ws.onclose = null;
  controlConnection.ws.close();
}

/**
 * Starts the control WebSocket heartbeat timer. A companion that leaves several heartbeats
 * unanswered is gone, even when nothing ever closed the connection: the socket alone would go
 * on saying it is open. One up to 0.12 answers late while a speaker keeps it waiting.
 */
function startControlHeartbeat(): void {
  stopControlHeartbeat(); // Clear any existing timer
  if (!controlConnection) return;

  controlConnection.heartbeatTimer = setInterval(() => {
    if (controlConnection?.ws.readyState !== WebSocket.OPEN) return;

    if (controlConnection.unansweredHeartbeats >= MAX_UNANSWERED_HEARTBEATS) {
      handleControlSilent();
      return;
    }
    controlConnection.unansweredHeartbeats++;
    controlConnection.ws.send(JSON.stringify({ type: 'HEARTBEAT' }));
  }, CONTROL_HEARTBEAT_INTERVAL);
}

/**
 * Stops the control WebSocket heartbeat timer.
 */
function stopControlHeartbeat(): void {
  if (controlConnection?.heartbeatTimer) {
    clearInterval(controlConnection.heartbeatTimer);
    controlConnection.heartbeatTimer = null;
  }
}

/**
 * Ends the control connection, or the attempts to get one. Tells the background nothing: it
 * asked for this, or has been told already.
 */
export function disconnectControlWebSocket(): void {
  stopControlReconnect();
  closeControlSocket();
  controlConnection = null;
}

/**
 * Sends a control command via WebSocket.
 * @param command - The typed command to send (from @thaumic-cast/protocol)
 * @returns True if the command was sent successfully
 */
export function sendControlCommand(command: WsControlCommand): boolean {
  if (controlConnection?.ws.readyState !== WebSocket.OPEN) {
    log.warn('Control WS not connected, cannot send command');
    return false;
  }

  controlConnection.ws.send(JSON.stringify(command));
  return true;
}

/**
 * Returns current WebSocket status for background queries.
 * @returns The current WebSocket status
 */
export function getWsStatus(): WsStatusResponse {
  return { connected: controlConnection?.ws.readyState === WebSocket.OPEN };
}
