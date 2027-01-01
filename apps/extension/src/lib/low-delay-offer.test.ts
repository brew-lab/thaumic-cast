import { describe, expect, it } from 'bun:test';
import type { CompanionAudio, SupportedCodecsResult } from '@thaumic-cast/protocol';

import { offersLowDelay } from './low-delay-offer';
import { getDefaultExtensionSettings, type ExtensionSettings } from './settings';

/** A browser that encodes AAC-LC, so that only Luxurious is PCM. */
const SUPPORT: SupportedCodecsResult = {
  supported: [
    { codec: 'pcm', bitrate: 0, supported: true },
    { codec: 'aac-lc', bitrate: 192, supported: true },
    { codec: 'aac-lc', bitrate: 128, supported: true },
  ],
  sampleRateSupport: (['pcm', 'aac-lc'] as const).map((codec) => ({
    codec,
    sampleRate: 48000 as const,
    supported: true,
  })),
  availableCodecs: ['pcm', 'aac-lc'],
  defaultCodec: 'pcm',
  defaultBitrate: 0,
};

const settings = (overrides: Partial<ExtensionSettings> = {}): ExtensionSettings => ({
  ...getDefaultExtensionSettings(),
  lowDelay: true,
  ...overrides,
});

const AUDIO: CompanionAudio = { headStartMs: 500, headStartFixed: false, speakerMonitor: true };
const GIVES: CompanionAudio = { ...AUDIO, lowDelay: true };

describe('offersLowDelay', () => {
  it('should offer it only while it is on in the settings, whatever was last chosen', () => {
    expect(offersLowDelay(settings(), SUPPORT, GIVES)).toBe(true);
    expect(offersLowDelay(settings({ lowDelayChosen: false }), SUPPORT, GIVES)).toBe(true);
    expect(offersLowDelay(settings({ lowDelay: false }), SUPPORT, GIVES)).toBe(false);
  });

  it('should go by the Quality for a tab cast, and not for a browser-wide one', () => {
    for (const audioMode of ['mid', 'low'] as const) {
      expect(offersLowDelay(settings({ audioMode }), SUPPORT, GIVES)).toBe(false);
      const browserWide = settings({ audioMode, captureMode: 'browser' });
      expect(offersLowDelay(browserWide, SUPPORT, GIVES)).toBe(true);
    }
  });

  it('should not offer what the companion cannot give, and offer it until that is known', () => {
    expect(offersLowDelay(settings(), SUPPORT, { ...AUDIO, lowDelay: false })).toBe(false);
    // One from before low delay, which says nothing of it, or of any audio setting.
    expect(offersLowDelay(settings(), SUPPORT, AUDIO)).toBe(false);
    expect(offersLowDelay(settings(), SUPPORT, null)).toBe(false);
    expect(offersLowDelay(settings(), SUPPORT, undefined)).toBe(true);
  });

  it('should not offer it without knowing what the browser encodes', () => {
    expect(offersLowDelay(settings(), null, GIVES)).toBe(false);
  });
});
