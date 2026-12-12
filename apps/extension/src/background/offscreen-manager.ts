/**
 * Offscreen Document Manager
 *
 * Manages the lifecycle of the offscreen document required for
 * DOM APIs (AudioContext, AudioEncoder) not available in service workers.
 *
 * Responsibilities:
 * - Create/verify offscreen document existence
 * - Wait for document ready signal
 * - Recover WebSocket state from existing offscreen
 * - Send messages to offscreen with error handling
 *
 * Non-responsibilities:
 * - WebSocket connection logic (handled by handlers/connection.ts)
 * - Message routing (handled by main.ts)
 */

import { createLogger } from '@thaumic-cast/shared';
import {
  OFFSCREEN_MESSAGE_TARGET,
  type ExtensionResponse,
  type WsStatusResponse,
} from '../lib/messages';
import { setConnected, getConnectionState } from './connection-state';
import { setSonosState } from './sonos-state';
import { notifyPopup } from './notification-service';
import { noop } from '../lib/noop';

const log = createLogger('Background');

/** Maximum time to wait for an offscreen message response (ms). */
const OFFSCREEN_MESSAGE_TIMEOUT_MS = 10_000;

/**
 * Timeout for long-running offscreen operations (capture and playback start).
 *
 * Must exceed the offscreen document's own internal timeouts (15 s session init,
 * 10 s waiting for STREAM_READY plus 15 s waiting for playback results) so the
 * offscreen always answers first and this timeout is only a last resort. If the
 * background gave up earlier, the offscreen would still finish and hold a session
 * the background never registered.
 */
export const OFFSCREEN_LONG_OPERATION_TIMEOUT_MS = 30_000;

/** Promise to track ongoing offscreen creation to avoid duplicates. */
let offscreenCreationPromise: Promise<void> | null = null;

/** Resolver for offscreen ready signal. */
let offscreenReadyResolver: (() => void) | null = null;

/** Promise that resolves when offscreen document signals it's ready. */
let offscreenReadyPromise: Promise<void> | null = null;

/**
 * Sends a message to the offscreen document with error handling.
 *
 * The message is stamped with `target: 'offscreen'` so the offscreen listener can
 * distinguish it from the same message type broadcast by other contexts (e.g. the
 * popup's SET_VOLUME, which every extension context receives).
 *
 * @param message - The message to send
 * @param timeoutMs - Maximum time to wait for a response (defaults to 10 s)
 * @returns The response from the offscreen document
 */
export async function sendToOffscreen<T = unknown>(
  message: object,
  timeoutMs: number = OFFSCREEN_MESSAGE_TIMEOUT_MS,
): Promise<T | undefined> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeoutPromise = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error('Offscreen message timed out')), timeoutMs);
  });

  try {
    return await Promise.race([
      chrome.runtime.sendMessage({ ...message, target: OFFSCREEN_MESSAGE_TARGET }),
      timeoutPromise,
    ]);
  } catch (err) {
    const errorMessage = err instanceof Error ? err.message : String(err);
    if (
      errorMessage.includes('context invalidated') ||
      errorMessage.includes('Receiving end does not exist')
    ) {
      log.warn('Offscreen not available, may need recreation');
    }
    throw err;
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Stops a tab's session in the offscreen document.
 *
 * With no document there is nothing to stop: the capture went with it. That is asked of Chrome
 * rather than read from the send, because an open popup also listens: with the popup open and
 * no document the send answers with nothing, and with the popup shut it throws.
 *
 * @param tabId - The tab whose session stops
 * @throws When the document says the stop failed or does not answer, so it may still be playing
 */
export async function stopOffscreenSession(tabId: number): Promise<void> {
  const existing = await chrome.runtime.getContexts({
    contextTypes: [chrome.runtime.ContextType.OFFSCREEN_DOCUMENT],
  });
  if (existing.length === 0) return;

  const response = await sendToOffscreen<ExtensionResponse>({
    type: 'STOP_SESSION',
    payload: { tabId },
  });
  if (!response?.success) {
    throw new Error(response?.error ?? 'The offscreen document did not answer');
  }
}

/**
 * Ensures the offscreen document is created and ready.
 *
 * Manifest V3 requires an offscreen document to access DOM APIs like AudioContext.
 * This function waits for the OFFSCREEN_READY message to ensure the document's
 * message listener is set up before returning.
 *
 * @returns A promise that resolves when the offscreen document is ready.
 */
export async function ensureOffscreen(): Promise<void> {
  // If already creating, wait for the existing promise
  if (offscreenCreationPromise) {
    await offscreenCreationPromise;
    // Also wait for ready signal if we have one pending
    if (offscreenReadyPromise) await offscreenReadyPromise;
    return;
  }

  const existing = await chrome.runtime.getContexts({
    contextTypes: [chrome.runtime.ContextType.OFFSCREEN_DOCUMENT],
  });

  // Already exists and ready
  if (existing.length > 0) return;

  // Create promise for ready signal BEFORE creating document
  // This ensures we don't miss the signal if it comes quickly
  offscreenReadyPromise = new Promise<void>((resolve) => {
    offscreenReadyResolver = resolve;
  });

  offscreenCreationPromise = chrome.offscreen
    .createDocument({
      url: 'src/offscreen/offscreen.html',
      reasons: [chrome.offscreen.Reason.USER_MEDIA, chrome.offscreen.Reason.AUDIO_PLAYBACK],
      justification: 'Capture tab audio and maintain audio processing to prevent throttling',
    })
    .then(() => {
      offscreenCreationPromise = null;
    })
    .catch((err) => {
      offscreenCreationPromise = null;
      offscreenReadyPromise = null;
      offscreenReadyResolver = null;
      throw err;
    });

  // Wait for document creation
  await offscreenCreationPromise;

  // Wait for ready signal (with timeout to avoid hanging forever)
  const timeoutPromise = new Promise<void>((_, reject) =>
    setTimeout(() => reject(new Error('Offscreen ready timeout')), 5000),
  );

  try {
    await Promise.race([offscreenReadyPromise, timeoutPromise]);
  } finally {
    offscreenReadyPromise = null;
    offscreenReadyResolver = null;
  }
}

/**
 * Handles the OFFSCREEN_READY message from the offscreen document.
 * Resolves the ready promise if we're waiting for it.
 */
export function handleOffscreenReady(): void {
  log.info('Offscreen document ready');
  if (offscreenReadyResolver) {
    offscreenReadyResolver();
  }
}

/**
 * Recovers WebSocket state from offscreen on service worker startup.
 * @returns Whether an offscreen document exists; true when the check failed, so casts are
 *   never ended on a guess
 */
export async function recoverOffscreenState(): Promise<boolean> {
  try {
    const existing = await chrome.runtime.getContexts({
      contextTypes: [chrome.runtime.ContextType.OFFSCREEN_DOCUMENT],
    });

    if (existing.length > 0) {
      log.info('Recovering state from existing offscreen document');

      const status = await sendToOffscreen<WsStatusResponse>({ type: 'GET_WS_STATUS' });
      if (status) {
        setConnected(status.connected);
        if (status.state) {
          setSonosState(status.state);
          log.info('Recovered Sonos state from offscreen cache');

          // Notify popup of recovered state (it may already be open)
          if (status.connected) {
            notifyPopup({
              type: 'WS_STATE_CHANGED',
              state: status.state,
            });
          }
        }

        // If not connected but has URL, trigger reconnection
        if (!status.connected && status.url) {
          log.info('Triggering WebSocket reconnection...');
          sendToOffscreen({ type: 'WS_RECONNECT' }).catch(noop);
        }
      }
    } else {
      // No offscreen document exists - we're definitely not connected
      // Clear stale connected state from session storage
      setConnected(false);
      log.info('No offscreen document found, cleared stale connection state');
      return false;
    }
    return true;
  } catch (err) {
    log.warn('Failed to recover offscreen state:', err);
    // On error, assume not connected to prevent stale state
    setConnected(false);
    return true;
  }
}

/**
 * Checks if WebSocket reconnection is needed and triggers it.
 * Used for background reconnection on service worker wake.
 * @param connectWebSocket - Function to establish WebSocket connection
 */
export async function checkAndReconnect(
  connectWebSocket: (url: string) => Promise<void>,
): Promise<void> {
  const connState = getConnectionState();
  if (connState.desktopAppUrl && !connState.connected) {
    // Check if offscreen already has an active connection
    const existing = await chrome.runtime.getContexts({
      contextTypes: [chrome.runtime.ContextType.OFFSCREEN_DOCUMENT],
    });

    if (existing.length > 0) {
      // Offscreen exists, connection should be recovered via recoverOffscreenState
      return;
    }

    // No offscreen and not connected - attempt background reconnection
    log.info('Attempting background reconnection...');
    connectWebSocket(connState.desktopAppUrl).catch(noop);
  }
}
