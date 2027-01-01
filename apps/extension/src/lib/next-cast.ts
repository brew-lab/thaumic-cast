/**
 * Next cast
 *
 * Says whether a running cast is playing with settings other than the ones a
 * cast would start with now. A cast keeps the settings it started with (the
 * background stores them in its session, so they survive a restored service
 * worker), and the options page says so while the two differ: "The cast
 * playing now keeps its settings. Changes apply from the next cast."
 * (DESIGN.md §11 call 103).
 *
 * Only what reaches the cast counts. Settings that apply at once (theme,
 * language), or that a running cast reads again (the start level, read when
 * rooms are added), never do. Nor does low delay, which is chosen for each cast.
 */

import type { ActiveCast, EncoderConfig } from '@thaumic-cast/protocol';
import type { ExtensionSettings } from './settings';

/** The settings a cast keeps from its start: the resolver's config, and those read beside it. */
export type CastSettings = Pick<
  ActiveCast,
  'encoderConfig' | 'captureMode' | 'videoSync' | 'keepTabAudible'
>;

/**
 * What a cast started now would keep.
 * @param settings - The stored settings
 * @param encoderConfig - What the resolver makes of them
 * @returns The cast's settings
 */
export function nextCastSettings(
  settings: ExtensionSettings,
  encoderConfig: EncoderConfig,
): CastSettings {
  return {
    encoderConfig,
    captureMode: settings.captureMode,
    videoSync: settings.videoSyncEnabled,
    keepTabAudible: settings.keepTabAudible,
  };
}

/**
 * Takes a cast's settings down to the fields that reach it. A tab cast leaves its own out by
 * name, so a field that is new to the config counts.
 *
 * - Every cast: the capture mode, and video sync, which decides whether its
 *   tile has the controls.
 * - Browser-wide capture: only the smoothing besides. The companion captures
 *   and core sends 16-bit PCM in 10 ms frames at the device's rate and channel
 *   count, so the Quality choice's codec, rate, channels and fall-behind choice
 *   do nothing, and there is no tab to keep awake.
 * - A tab cast: everything else, but for PCM not the sample rate, which follows
 *   the capture, and for the codecs the browser encodes not the smoothing and
 *   frame size.
 * @param settings - The cast's settings
 * @param settings.encoderConfig - Its encoder config
 * @param settings.captureMode - Its capture mode
 * @param settings.videoSync - Whether it has video sync
 * @param settings.keepTabAudible - Whether it keeps the tab awake
 * @returns The fields that reach the cast
 */
function castFields({
  encoderConfig,
  captureMode,
  videoSync,
  keepTabAudible,
}: CastSettings): Record<string, unknown> {
  const { sampleRate, jitterBufferMs, frameDurationMs, ...format } = {
    ...encoderConfig,
    lowDelay: undefined,
  };
  if (captureMode === 'browser') return { captureMode, videoSync, jitterBufferMs };
  const byCodec = format.codec === 'pcm' ? { jitterBufferMs, frameDurationMs } : { sampleRate };
  return { captureMode, videoSync, keepTabAudible, ...format, ...byCodec };
}

/**
 * Whether a running cast plays with settings other than the next cast's.
 * @param started - What the cast started with
 * @param next - What a cast would start with now
 * @returns True when a field that reaches the cast differs
 */
export function castKeepsOldSettings(started: CastSettings, next: CastSettings): boolean {
  const was = castFields(started);
  const now = castFields(next);
  return Object.keys({ ...was, ...now }).some((key) => was[key] !== now[key]);
}
