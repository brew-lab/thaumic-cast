/**
 * Low Delay Offer
 *
 * Whether the popup has the low delay button beside Cast (DESIGN.md §11 call 117).
 */

import type { CompanionAudio, SupportedCodecsResult } from '@thaumic-cast/protocol';
import { resolveAudio, type AudioResolverSettings } from './audio-resolver';
import { givesLowDelay } from './capture-capability';
import type { ExtensionSettings } from './settings';

/**
 * Whether the next cast can be given low delay: it is on in the settings, and nothing known keeps
 * it from the cast. While the companion is not connected its last answer stands, so that the
 * button does not come and go with the connection.
 * @param settings - The stored settings
 * @param codecSupport - What this browser encodes; null when it could not be found out
 * @param companionAudio - The companion's speaker-side audio settings; null when it reports none,
 *   undefined when not yet known
 * @returns True when the popup has the button
 */
export function offersLowDelay(
  settings: AudioResolverSettings & Pick<ExtensionSettings, 'lowDelay'>,
  codecSupport: SupportedCodecsResult | null,
  companionAudio: CompanionAudio | null | undefined,
): boolean {
  if (!settings.lowDelay || codecSupport === null) return false;
  const companion = { lowDelay: givesLowDelay(companionAudio) };
  return resolveAudio(settings, codecSupport, companion).lowDelayBlocked === null;
}
