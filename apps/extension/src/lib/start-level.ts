/**
 * Start Level
 *
 * The level a cast starts each speaker at. Before Cast the popup only keeps a
 * pending value; nothing reaches a speaker until Cast, when the companion
 * applies the rule in `plannedStartLevel` (protocol) to every room. What a
 * row shows before Cast is StartLevel's own rule (`@thaumic-cast/ui`), and
 * START_PLAYBACK's `startVolume` is built by `startVolumeOf` (protocol).
 *
 * Responsibilities:
 * - Read the start limit from the settings
 * - Keep the popup's hand-set levels until Cast
 *
 * Non-responsibilities:
 * - Setting any volume (the companion does that, at Cast)
 */

import type { ExtensionSettings } from './settings';

/** The settings the start level reads. */
export type StartLimitSettings = Pick<ExtensionSettings, 'startCeilingEnabled' | 'startCeiling'>;

/**
 * Reads the start limit from the settings.
 * @param settings - The extension settings
 * @returns The limit, or undefined when the user turned it off
 */
export function startLimitOf(settings: StartLimitSettings): number | undefined {
  return settings.startCeilingEnabled ? settings.startCeiling : undefined;
}

/**
 * Records a start level set by hand before Cast. It stays in the popup: the
 * speaker is not touched until Cast.
 * @param pending - The levels set so far, keyed by speaker IP
 * @param speakerIp - The speaker the level is for
 * @param level - The level, 0 to 100
 * @returns The levels with this one added or replaced
 */
export function withPendingStart(
  pending: Readonly<Record<string, number>>,
  speakerIp: string,
  level: number,
): Record<string, number> {
  return { ...pending, [speakerIp]: level };
}
