/**
 * Offscreen Routes
 *
 * Handles message routing for offscreen document communication:
 * - WS_CONNECTED, WS_DISCONNECTED, WS_NOT_ANSWERING, WS_PERMANENTLY_DISCONNECTED
 * - SONOS_EVENT, NETWORK_EVENT, TOPOLOGY_EVENT
 * - OFFSCREEN_READY, SESSION_DISCONNECTED
 */

import { createLogger } from '@thaumic-cast/shared';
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
import { handleSonosEvent } from '../sonos-event-handlers';
import { handleOffscreenReady } from '../offscreen-manager';
import { getSession, removeSession, hasSession } from '../session-manager';
import {
  WsConnectedMessageSchema,
  SonosEventMessageSchema,
  NetworkEventMessageSchema,
  TopologyEventMessageSchema,
  SessionDisconnectedMessageSchema,
  BrowserCaptureErrorMessageSchema,
  CaptureHealthEventMessageSchema,
} from '../../lib/message-schemas';
import { stopCastForTab } from '../sonos-event-handlers';
import { notifyPopup } from '../notification-service';
import { castRoomsOf, recordCastEnded, speakerNameOf } from '../away-log';
import {
  applyCaptureHealthEvent,
  captureHealthBroadcast,
  clearCaptureHealthForTab,
} from '../capture-health-state';
import type { CastAutoStopReason } from '../../lib/message-schemas';

const log = createLogger('OffscreenRoutes');

/**
 * Registers all offscreen communication routes.
 */
export function registerOffscreenRoutes(): void {
  registerValidatedRoute('WS_CONNECTED', WsConnectedMessageSchema, (msg) => {
    handleWsConnected(
      msg.state,
      {
        appType: msg.appType ?? null,
        appVersion: msg.appVersion,
        protocolVersion: msg.protocolVersion,
      },
      msg.companionAudio ?? null,
    );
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

  registerRoute('WS_PERMANENTLY_DISCONNECTED', () => {
    handleWsPermanentlyDisconnected();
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

  registerValidatedRoute('SESSION_DISCONNECTED', SessionDisconnectedMessageSchema, (validated) => {
    const { tabId } = validated;

    if (hasSession(tabId)) {
      // Usually the companion going away; the worker logged the close at its level.
      log.info(`Session for tab ${tabId} disconnected unexpectedly`);
      removeSession(tabId);
    } else if (clearCaptureHealthForTab(tabId)) {
      // Session never reached START_PLAYBACK — removeSession skipped it, so
      // drop capture-health state directly to avoid a stale degraded alert.
      notifyPopup(captureHealthBroadcast());
    }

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
      const { tabId, error, reason: serverReason, params } = validated;

      if (hasSession(tabId)) {
        log.warn(`Browser capture error for tab ${tabId}: ${error}`);

        // Use structured reason from server, fall back to generic
        const reason: CastAutoStopReason = serverReason ?? 'capture_error';

        const session = getSession(tabId);
        const speakerIp = session?.speakerIps[0] ?? '0.0.0.0';
        const castRooms = castRoomsOf(session?.speakerIps ?? [speakerIp]);

        await stopCastForTab(tabId);

        notifyPopup({
          type: 'CAST_AUTO_STOPPED',
          tabId,
          speakerIp,
          reason,
          params,
        });
        await recordCastEnded(tabId, castRooms, speakerNameOf(speakerIp), reason, params);
      } else if (clearCaptureHealthForTab(tabId)) {
        // The cast stopped before it reached START_PLAYBACK, so there is no
        // session to stop; drop its capture-health state as a disconnect does.
        notifyPopup(captureHealthBroadcast());
      }

      return { success: true };
    },
  );
}
