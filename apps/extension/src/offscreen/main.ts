/**
 * Offscreen Document Entry Point
 *
 * This is the main entry point for the offscreen document.
 * All logic is delegated to extracted modules:
 * - control-connection.ts: WebSocket lifecycle and commands
 * - stream-session.ts: Audio capture and streaming
 * - handlers.ts: Message routing and dispatch
 */

import { createLogger } from '@thaumic-cast/shared';
import { setupMessageHandlers } from './handlers';
import { disconnectControlWebSocket } from './control-connection';
import { watchToolbarTheme } from '../lib/toolbar-theme';
import { holdLifeline } from './lifeline';

const log = createLogger('Offscreen');

// Set up message handlers for all offscreen operations
setupMessageHandlers();

// Signal to background that offscreen is ready
log.info('Offscreen document ready');
chrome.runtime.sendMessage({ type: 'OFFSCREEN_READY' }).catch(() => {
  // Background may be suspended during startup
});

// Tell the worker when this document goes away (lifeline.ts), and reopen the port whenever a
// message shows the worker is awake again after a restart.
holdLifeline();
chrome.runtime.onMessage.addListener(() => {
  holdLifeline();
});

// The toolbar badge's colours follow the browser's theme, which only a document can read.
watchToolbarTheme();

// Gracefully close WebSocket on document unload
globalThis.addEventListener('beforeunload', () => {
  disconnectControlWebSocket();
});
