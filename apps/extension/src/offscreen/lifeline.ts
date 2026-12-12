/**
 * Holds the offscreen document's lifeline port to the service worker (lib/offscreen-lifeline).
 *
 * When the worker stops, the port drops with it. It is not reopened at once, as that would
 * wake the worker straight away and keep it from ever sleeping; it is reopened the next time
 * the worker (or anything else) sends this document a message, when the worker is awake.
 */
import { OFFSCREEN_LIFELINE_PORT } from '../lib/offscreen-lifeline';

let port: chrome.runtime.Port | null = null;

/**
 * Opens the lifeline port if it is not already open.
 */
export function holdLifeline(): void {
  if (port) return;
  try {
    port = chrome.runtime.connect({ name: OFFSCREEN_LIFELINE_PORT });
  } catch {
    // The extension is reloading; there is no worker to tell.
    return;
  }
  port.onDisconnect.addListener(() => {
    port = null;
  });
}
