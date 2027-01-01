/**
 * Capture Capability
 *
 * What the extension knows about what the companion can do: capture the whole
 * browser, and play a cast with low delay. And what the first means for the
 * browser-wide capture control. The cast handler and the options page both read
 * it from here.
 */

import type { AppType, CompanionAudio } from '@thaumic-cast/protocol';
import type { CompanionCapability } from './audio-resolver';
import type { ExtensionSettings } from './settings';

/** What is known about the companion, as the connection state holds it. */
export interface CaptureCompanion {
  /** Whether a companion is connected. Nothing is known about one that is not. */
  connected: boolean;
  /** Which companion it is; null when it does not say. */
  appType: AppType | null;
  /** Whether it says it would capture the whole browser; null when it does not say. */
  browserCapture: boolean | null;
  /** Its speaker-side audio settings; null when it reports none, undefined when not yet known. */
  companionAudio: CompanionAudio | null | undefined;
}

/**
 * Whether the companion gives low delay. One that leaves it out of its audio settings, or
 * reports none, predates it and cannot.
 * @param companionAudio - Its speaker-side audio settings; null when it reports none, undefined
 *   when not yet known
 * @returns Its answer, undefined when unknown
 */
export const givesLowDelay = (
  companionAudio: CompanionAudio | null | undefined,
): boolean | undefined =>
  companionAudio === undefined ? undefined : companionAudio?.lowDelay === true;

/**
 * Works out what the companion can do.
 *
 * On browser-wide capture its own answer wins. A server that predates the
 * answer still cannot capture: only the desktop app ever could. Anything else
 * is unknown.
 *
 * @param companion - What the connection state holds about the companion
 * @returns The capability, with each answer undefined when unknown
 */
export function companionCapability(companion: CaptureCompanion): CompanionCapability {
  if (!companion.connected) return {};
  const { appType, browserCapture, companionAudio } = companion;
  return {
    browserCapture: browserCapture ?? (appType === 'server' ? false : undefined),
    lowDelay: givesLowDelay(companionAudio),
  };
}

/** How the browser-wide capture control is shown. */
export interface CaptureToggleState {
  /** Whether the control is shown at all. */
  visible: boolean;
  /** Whether the control is disabled. Only ever true while it is unticked. */
  disabled: boolean;
  /** Keys of the sentences shown under the control, in order. */
  noteKeys: string[];
}

/**
 * Decides how the browser-wide capture control is shown.
 *
 * A companion that can capture, or one nothing is known about, leaves the
 * control as it is. Against a companion known not to capture, or in a browser
 * no companion captures, the control cannot be turned on and says why; a control that is already on stays
 * enabled so it can always be turned off; and it is hidden only when it is
 * off and the companion is a server, which never captures.
 *
 * @param stored - The stored capture mode
 * @param appType - Which companion is connected; null when unknown
 * @param capability - What the companion can do
 * @param supportedBrowser - Whether this is a browser companions capture
 * @returns Whether the control shows, whether it is disabled, and its notes
 */
export function captureToggleState(
  stored: ExtensionSettings['captureMode'],
  appType: AppType | null,
  capability: CompanionCapability,
  supportedBrowser: boolean,
): CaptureToggleState {
  if (supportedBrowser && capability.browserCapture !== false) {
    return { visible: true, disabled: false, noteKeys: [] };
  }

  const reason =
    appType === 'server'
      ? 'capture_mode_unavailable_server'
      : !supportedBrowser
        ? 'capture_mode_unavailable_browser'
        : appType === 'desktop'
          ? 'capture_mode_unavailable_desktop'
          : 'capture_mode_unavailable_companion';

  if (stored === 'browser') {
    return { visible: true, disabled: false, noteKeys: [reason, 'capture_mode_untick'] };
  }
  if (appType === 'server') {
    return { visible: false, disabled: true, noteKeys: [] };
  }
  return { visible: true, disabled: true, noteKeys: [reason] };
}
