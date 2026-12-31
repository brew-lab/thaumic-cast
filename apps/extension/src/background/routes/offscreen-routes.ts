/**
 * Offscreen Routes
 *
 * Handles message routing for offscreen document communication:
 * - WS_CONNECTED, WS_DISCONNECTED, WS_NOT_ANSWERING, WS_PERMANENTLY_DISCONNECTED
 * - SONOS_EVENT, NETWORK_EVENT, TOPOLOGY_EVENT
 * - OFFSCREEN_READY, BROWSER_CAPTURE_ERROR, CAPTURE_HEALTH_EVENT
 */

import type { BroadcastEvent } from '@thaumic-cast/protocol';
import { registerRoute, registerValidatedRoute } from '../router';
import {
  handleWsConnected,
  handleWsTemporarilyDisconnected,
  handleWsNotAnswering,
  handleWsPermanentlyDisconnected,
  handleNetworkEvent,
  handleTopologyEvent,
} from '../handlers/connection';
import { endCast, handleSonosEvent } from '../sonos-event-handlers';
import { handleOffscreenReady } from '../offscreen-manager';
import { hasSession } from '../session-manager';
import {
  WsConnectedMessageSchema,
  SonosEventMessageSchema,
  NetworkEventMessageSchema,
  TopologyEventMessageSchema,
  BrowserCaptureErrorMessageSchema,
  CaptureHealthEventMessageSchema,
} from '../../lib/message-schemas';
import { notifyPopup } from '../notification-service';
import {
  applyCaptureHealthEvent,
  captureHealthBroadcast,
  clearCaptureHealthForTab,
} from '../capture-health-state';

/**
 * Registers all offscreen communication routes.
 */
export function registerOffscreenRoutes(): void {
  registerValidatedRoute('WS_CONNECTED', WsConnectedMessageSchema, (msg) => {
    handleWsConnected(msg);
    return { success: true };
  });

  registerRoute('WS_DISCONNECTED', () => {
    handleWsTemporarilyDisconnected();
    return { success: true };
  });

  registerRoute('WS_NOT_ANSWERING', async () => {
    await handleWsNotAnswering();
    return { success: true };
  });

  registerRoute('WS_PERMANENTLY_DISCONNECTED', async () => {
    await handleWsPermanentlyDisconnected();
    return { success: true };
  });

  // Uses registerRoute because BroadcastEventSchema uses passthrough(),
  // which produces a type incompatible with registerValidatedRoute's constraints
  registerRoute('SONOS_EVENT', async (msg) => {
    const validated = SonosEventMessageSchema.parse(msg);
    await handleSonosEvent(validated.payload as BroadcastEvent);
    return { success: true };
  });

  registerValidatedRoute('NETWORK_EVENT', NetworkEventMessageSchema, (msg) => {
    handleNetworkEvent(msg.payload);
    return { success: true };
  });

  registerValidatedRoute('TOPOLOGY_EVENT', TopologyEventMessageSchema, (msg) => {
    handleTopologyEvent(msg.payload);
    return { success: true };
  });

  registerRoute('OFFSCREEN_READY', () => {
    handleOffscreenReady();
    return { success: true };
  });

  registerValidatedRoute('CAPTURE_HEALTH_EVENT', CaptureHealthEventMessageSchema, (msg) => {
    if (applyCaptureHealthEvent(msg.tabId, msg.degraded, msg.detectedAt)) {
      notifyPopup(captureHealthBroadcast());
    }
    return { success: true };
  });

  registerValidatedRoute(
    'BROWSER_CAPTURE_ERROR',
    BrowserCaptureErrorMessageSchema,
    async (validated) => {
      const { tabId, reason, params } = validated;

      if (hasSession(tabId)) {
        await endCast(tabId, reason, params);
      } else if (clearCaptureHealthForTab(tabId)) {
        // The cast stopped before it reached START_PLAYBACK, so there is no
        // session to stop; drop its capture-health state, so no stale alert stays.
        notifyPopup(captureHealthBroadcast());
      }

      return { success: true };
    },
  );
}
