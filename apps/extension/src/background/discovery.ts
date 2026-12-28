/**
 * Desktop App Discovery Module
 *
 * Discovers the Thaumic Cast Desktop App on localhost.
 * This module is background-only as it depends on connection-state.
 *
 * Responsibilities:
 * - Probe localhost ports for desktop app
 * - Handle custom server URL from settings
 * - Cache discovery results in connection-state
 *
 * Non-responsibilities:
 * - Connection management (handled by handlers/connection.ts)
 * - WebSocket lifecycle (handled by offscreen-manager.ts)
 */

import {
  DEFAULT_MAX_CONCURRENT_STREAMS,
  HealthResponseSchema,
  type AppType,
} from '@thaumic-cast/protocol';
import { createLogger } from '@thaumic-cast/shared';
import { hasHostPermission } from '../lib/hostPermission';
import { loadExtensionSettings, type ExtensionSettings } from '../lib/settings';
import { getConnectionState, setDesktopApp } from './connection-state';

const log = createLogger('Discovery');

/**
 * Expected port range for the Thaumic Cast Desktop App.
 */
const PORT_RANGE = { start: 49400, end: 49410 };

/**
 * Discovered Desktop App information including system limits.
 */
export interface DiscoveredApp {
  /** The base URL of the app (e.g. http://localhost:49400). */
  url: string;
  /** Maximum concurrent streams allowed by the server. */
  maxStreams: number;
  /**
   * Which companion the extension is talking to. Absent when the companion
   * predates `/health` reporting `appType` (pre-0.4.0).
   */
  appType?: AppType;
  /**
   * Whether the companion would capture the whole browser for this extension.
   * Absent when the companion predates `/health` reporting it: unknown.
   */
  browserCapture?: boolean;
  /**
   * Whether the companion plays the rooms a cast names as one Sonos group.
   * False when the companion predates it: casts go to whole Sonos groups.
   */
  regroup?: boolean;
}

/**
 * TTL for the discovery cache (5 minutes).
 */
const CACHE_TTL = 5 * 60 * 1000;

/**
 * Explains a failed discovery to the user: a custom server the extension has
 * no permission to reach is a different problem from a server that is down.
 * Only called on the failure path, so the permission lookup costs nothing
 * when discovery succeeds.
 * @returns The i18n key describing why discovery found nothing
 */
export async function discoveryFailureError(): Promise<
  'error_desktop_not_found' | 'error_permission_needed'
> {
  const settings = await loadExtensionSettings();
  if (
    !settings.useAutoDiscover &&
    settings.serverUrl &&
    !(await hasHostPermission(settings.serverUrl))
  ) {
    return 'error_permission_needed';
  }
  return 'error_desktop_not_found';
}

/**
 * Probes a specific URL to check if it's a valid Thaumic Cast Desktop App.
 * @param url - The URL to probe
 * @param timeoutMs - How long it may take to answer
 * @returns Discovered app info or null if not valid
 */
async function probeUrl(url: string, timeoutMs = 500): Promise<DiscoveredApp | null> {
  try {
    const response = await fetch(`${url}/health`, {
      signal: AbortSignal.timeout(timeoutMs),
    });

    if (response.ok) {
      const health = HealthResponseSchema.safeParse(await response.json());

      if (health.success && health.data.service === 'thaumic-cast') {
        return {
          url,
          maxStreams: health.data.limits?.maxStreams ?? DEFAULT_MAX_CONCURRENT_STREAMS,
          appType: health.data.appType,
          browserCapture: health.data.browserCapture,
          regroup: health.data.regroup ?? false,
        };
      }
    }
  } catch {
    // URL is unreachable or timed out
  }

  return null;
}

/**
 * Looks for the companion where the settings say it is: at the server entered by hand, or on
 * the localhost ports 49400-49410, the known address first.
 * @param settings - The extension settings
 * @returns Discovered app info or null if not found
 */
async function findDesktopApp(settings: ExtensionSettings): Promise<DiscoveredApp | null> {
  if (!settings.useAutoDiscover && settings.serverUrl) {
    log.info(`Using custom server URL: ${settings.serverUrl}`);
    return probeUrl(settings.serverUrl);
  }

  const { desktopAppUrl, lastDiscoveredAt } = getConnectionState();
  if (desktopAppUrl && Date.now() - (lastDiscoveredAt ?? 0) < CACHE_TTL) {
    const known = await probeUrl(desktopAppUrl, 200);
    if (known) return known;
  }

  // Scan all ports in parallel
  const ports = Array.from(
    { length: PORT_RANGE.end - PORT_RANGE.start + 1 },
    (_, i) => PORT_RANGE.start + i,
  );
  const results = await Promise.all(ports.map((port) => probeUrl(`http://localhost:${port}`)));
  // The companion already known keeps its place when another one answers too.
  return (
    results.find((app) => app?.url === desktopAppUrl) ?? results.find((app) => app !== null) ?? null
  );
}

/**
 * Discovers the companion and records what it says of itself in connection-state, the single
 * source of truth for its address.
 * @returns Discovered app info or null if not found.
 */
export async function discoverDesktopApp(): Promise<DiscoveredApp | null> {
  const settings = await loadExtensionSettings();
  const app = await findDesktopApp(settings);

  const now = await loadExtensionSettings();
  if (now.useAutoDiscover !== settings.useAutoDiscover || now.serverUrl !== settings.serverUrl) {
    log.info('Server settings changed while looking, looking again');
    return discoverDesktopApp();
  }

  if (!app) {
    // Ordinary while the app restarts; a caller that needs it now tells the user.
    log.info('Desktop App not found.');
    return null;
  }
  log.info(`Desktop App discovered at: ${app.url} (Limit: ${app.maxStreams})`);
  setDesktopApp(app.url, app.maxStreams, app.appType, app.browserCapture, app.regroup);
  return app;
}
