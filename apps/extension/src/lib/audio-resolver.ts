/**
 * Audio Resolver
 *
 * The one place that turns stored audio settings into the config a cast sends
 * and the list of controls that do something for that cast. The cast handler
 * sends what it returns and the options page renders from it, so the page
 * cannot show one thing while the cast does another.
 */

import type { EncoderConfig, SupportedCodecsResult } from '@thaumic-cast/protocol';
import {
  CODEC_METADATA,
  DEFAULT_BITS_PER_SAMPLE,
  getSupportedBitDepths,
} from '@thaumic-cast/protocol';
import type { ExtensionSettings } from './settings';
import { resolveAudioMode } from './presets';
import { videoSyncBlock, type VideoSyncBlock } from './video-sync-block';

/**
 * Frame size core uses for browser-wide capture, whatever the extension asks
 * for (`CAPTURE_PACKET_DURATION_MS` in `stream_coordinator.rs`).
 */
export const BROWSER_CAPTURE_FRAME_DURATION_MS = 10;

/** The stored settings the resolver reads. */
export type AudioResolverSettings = Pick<
  ExtensionSettings,
  | 'audioMode'
  | 'customAudioSettings'
  | 'pcmSmoothingMs'
  | 'pcmFrameDurationMs'
  | 'captureMode'
  | 'lowDelay'
>;

/**
 * What the connected companion can do. The capture mode is the user's, and a
 * companion that cannot capture refuses the cast. Low delay is only asked of a
 * companion that is not known to refuse it.
 */
export interface CompanionCapability {
  /** Whether the companion can capture the whole browser; undefined when unknown. */
  browserCapture?: boolean;
  /** Whether the companion gives low delay to a cast that asks; undefined when unknown. */
  lowDelay?: boolean;
}

/**
 * What keeps low delay from the next cast:
 * - `companion`: the companion is known not to give it.
 * - `format`: the Quality choice is not stereo PCM, which a tab cast needs for it.
 */
export type LowDelayBlock = 'companion' | 'format';

/**
 * Where the fall-behind choice (`latencyMode`) is edited:
 * - `format`: with the other Bespoke format choices, for a codec the browser
 *   encodes (AAC, FLAC).
 * - `advanced`: under Advanced, for Bespoke PCM.
 * - `null`: nowhere. A preset decides it, or browser-wide capture bypasses the
 *   browser's own queue and the choice does nothing.
 */
export type FallBehindPlacement = 'format' | 'advanced' | null;

/** Which audio controls do something for the cast the settings produce. */
export interface AudioControls {
  /**
   * Smoothing: any PCM cast, including one browser-wide capture forces to PCM,
   * unless it is played with low delay.
   */
  smoothing: boolean;
  /** Frame size: a PCM tab cast. Core fixes it under browser-wide capture. */
  frameSize: boolean;
  /** Bit depth: Bespoke with a codec that offers more than one depth. */
  bitDepth: boolean;
  /** The fall-behind choice: the one place it is edited, or null for none. */
  fallBehind: FallBehindPlacement;
}

/** The outcome of resolving stored audio settings. */
export interface ResolvedAudio {
  /** The config the cast sends: the format the speakers actually get. */
  config: EncoderConfig;
  /** What the Quality choice resolves to, whatever the capture mode and low delay. */
  tabConfig: EncoderConfig;
  /** True when browser-wide capture decides the format, whatever the Quality choice. */
  formatForced: boolean;
  /**
   * True when browser-wide capture is chosen and the companion is known not
   * to capture: it will refuse this cast.
   */
  captureRefused: boolean;
  /** What keeps low delay from this cast, whether or not it is on; null when nothing does. */
  lowDelayBlocked: LowDelayBlock | null;
  /** What keeps video sync from this cast, whether or not it is on; null when nothing does. */
  videoSyncBlocked: VideoSyncBlock | null;
  /** The controls that apply to this cast. */
  controls: AudioControls;
}

/**
 * Says where the fall-behind choice is edited for the stored settings. Only
 * Bespoke edits it: a preset sets its own (`presets.ts`). An encoded codec
 * keeps it among the format choices, which stay on the page under browser-wide
 * capture for when it is turned off. PCM has it under Advanced, and only for a
 * tab cast, since browser-wide capture never runs the browser's queue.
 * @param settings - The stored audio settings and capture mode
 * @returns The single place the control belongs, or null
 */
function fallBehindPlacement(settings: AudioResolverSettings): FallBehindPlacement {
  if (settings.audioMode !== 'custom') return null;
  if (CODEC_METADATA[settings.customAudioSettings.codec].webCodecsId !== null) return 'format';
  return settings.captureMode === 'browser' ? null : 'advanced';
}

/**
 * Resolves stored audio settings to the config a cast sends and the controls
 * that apply to it.
 *
 * A tab cast sends what {@link resolveAudioMode} returns. Under
 * browser-wide capture the companion captures the audio itself and core sends
 * it as 16-bit PCM in 10 ms frames, at the capture device's own rate and
 * channel count, so only the smoothing and low delay reach the cast; the config
 * says PCM and keeps the Quality choice's rate and channels as the declared
 * values core replaces.
 *
 * With low delay on, either cast asks for it unless something is in the way (see
 * {@link LowDelayBlock}).
 *
 * @param settings - The stored audio settings and capture mode
 * @param codecSupport - Runtime codec support info
 * @param companion - What the companion can do; leave out when unknown
 * @returns The effective config, the tab-cast config and the applicable controls
 * @throws Error if no supported codecs are found
 */
export function resolveAudio(
  settings: AudioResolverSettings,
  codecSupport: SupportedCodecsResult,
  companion?: CompanionCapability,
): ResolvedAudio {
  const tabConfig = resolveAudioMode(
    settings.audioMode,
    codecSupport,
    settings.customAudioSettings,
    {
      smoothingMs: settings.pcmSmoothingMs,
      frameDurationMs: settings.pcmFrameDurationMs,
    },
  );

  const browserWide = settings.captureMode === 'browser';

  // The rule of core's `low_delay::applies_to`, which has the last word. The sample
  // rate is left out: PCM follows the capture device's, which is not known here.
  // Browser-wide capture is not asked about its format: core sends it as PCM.
  const isStereoPcm = tabConfig.codec === 'pcm' && tabConfig.channels === 2;
  let lowDelayBlocked: LowDelayBlock | null = null;
  if (companion?.lowDelay === false) lowDelayBlocked = 'companion';
  else if (!browserWide && !isStereoPcm) lowDelayBlocked = 'format';

  const config: EncoderConfig = {
    ...tabConfig,
    ...(browserWide && {
      codec: 'pcm',
      bitrate: 0,
      bitsPerSample: DEFAULT_BITS_PER_SAMPLE,
      frameDurationMs: BROWSER_CAPTURE_FRAME_DURATION_MS,
    }),
    ...(settings.lowDelay && lowDelayBlocked === null && { lowDelay: true }),
  };
  const isPcm = config.codec === 'pcm';

  return {
    config,
    tabConfig,
    formatForced: browserWide,
    captureRefused: browserWide && companion?.browserCapture === false,
    lowDelayBlocked,
    videoSyncBlocked: videoSyncBlock(settings.captureMode, tabConfig.codec),
    controls: {
      smoothing: isPcm && !config.lowDelay,
      frameSize: isPcm && !browserWide,
      bitDepth:
        settings.audioMode === 'custom' &&
        getSupportedBitDepths(settings.customAudioSettings.codec).length > 1,
      fallBehind: fallBehindPlacement(settings),
    },
  };
}
