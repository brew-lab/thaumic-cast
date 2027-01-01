import { describe, expect, it } from 'bun:test';
import type { SupportedCodecsResult } from '@thaumic-cast/protocol';
import { EncoderConfigSchema } from '@thaumic-cast/protocol';

import { getDefaultExtensionSettings, type ExtensionSettings } from './settings';
import { resolveAudio } from './audio-resolver';
import { castKeepsOldSettings, nextCastSettings, type CastSettings } from './next-cast';

/** A browser that encodes AAC-LC and FLAC at both rate families; PCM needs no encoder. */
const SUPPORT: SupportedCodecsResult = {
  supported: [
    { codec: 'pcm', bitrate: 0, supported: true },
    ...[128, 192, 256].map((bitrate) => ({
      codec: 'aac-lc' as const,
      bitrate: bitrate as 128 | 192 | 256,
      supported: true,
    })),
    { codec: 'flac', bitrate: 0, supported: true },
  ],
  sampleRateSupport: (['pcm', 'aac-lc', 'flac'] as const).flatMap((codec) => [
    { codec, sampleRate: 48000 as const, supported: true },
    { codec, sampleRate: 44100 as const, supported: true },
  ]),
  availableCodecs: ['pcm', 'aac-lc', 'flac'],
  defaultCodec: 'pcm',
  defaultBitrate: 0,
};

const defaults = getDefaultExtensionSettings();

/**
 * Bespoke PCM settings, with changes.
 * @param overrides - The settings that differ
 * @returns The settings
 */
function settings(overrides: Partial<ExtensionSettings> = {}): ExtensionSettings {
  return {
    ...defaults,
    audioMode: 'custom',
    customAudioSettings: { ...defaults.customAudioSettings, codec: 'pcm', bitrate: 0 },
    ...overrides,
  };
}

/**
 * What a cast started now with these settings would keep, as the options page works it out and
 * the background stores it.
 * @param s - The stored settings
 * @returns The cast's settings
 */
function castWith(s: ExtensionSettings): CastSettings {
  return nextCastSettings(s, resolveAudio(s, SUPPORT).config);
}

/**
 * Every setting but the capture mode, changed from what a Bespoke PCM cast started with, and
 * which casts keep it: every one, only a tab's, or none, as it applies at once, is read again by
 * a running cast, or has nothing to do with one. A new setting has to be weighed here.
 */
const SETTINGS: {
  [K in Exclude<keyof ExtensionSettings, 'captureMode'>]: {
    to: ExtensionSettings[K];
    keptBy: 'all' | 'tab' | 'none';
  };
} = {
  serverUrl: { to: 'http://192.168.1.2:49400', keptBy: 'none' },
  useAutoDiscover: { to: false, keptBy: 'none' },
  theme: { to: 'dark', keptBy: 'none' },
  language: { to: 'en', keptBy: 'none' },
  audioMode: { to: 'low', keptBy: 'tab' },
  customAudioSettings: {
    to: { ...defaults.customAudioSettings, codec: 'pcm', bitrate: 0, channels: 1 },
    keptBy: 'tab',
  },
  pcmSmoothingMs: { to: 500, keptBy: 'all' },
  pcmFrameDurationMs: { to: 40, keptBy: 'tab' },
  audioSettingsVersion: { to: 0, keptBy: 'none' },
  smoothingMigrationNotice: { to: { from: 200, to: 500 }, keptBy: 'none' },
  videoSyncEnabled: { to: true, keptBy: 'all' },
  lowDelay: { to: true, keptBy: 'none' },
  lowDelayChosen: { to: false, keptBy: 'none' },
  keepTabAudible: { to: false, keptBy: 'tab' },
  startCeilingEnabled: { to: false, keptBy: 'none' },
  startCeiling: { to: 80, keptBy: 'none' },
};

describe('castKeepsOldSettings', () => {
  for (const captureMode of ['tab', 'browser'] as const) {
    for (const [name, { to, keptBy }] of Object.entries(SETTINGS)) {
      const counts = keptBy === 'all' || keptBy === captureMode;
      it(`should ${counts ? '' : 'not '}count a change of ${name} for a ${captureMode} cast`, () => {
        const before = settings({ captureMode });
        expect(to).not.toEqual(before[name as keyof ExtensionSettings]);
        const after = { ...before, [name]: to };
        expect(castKeepsOldSettings(castWith(before), castWith(after))).toBe(counts);
        expect(castKeepsOldSettings(castWith(after), castWith(before))).toBe(counts);
      });
    }
  }

  it('should say nothing while the settings match the cast', () => {
    expect(castKeepsOldSettings(castWith(settings()), castWith(settings()))).toBe(false);
  });

  it('should count the codec, falling behind and the bit depth', () => {
    const cast = castWith(settings());
    const aac = settings();
    aac.customAudioSettings = { ...aac.customAudioSettings, codec: 'aac-lc', bitrate: 192 };
    expect(castKeepsOldSettings(cast, castWith(aac))).toBe(true);
    const realtime = settings();
    realtime.customAudioSettings = { ...realtime.customAudioSettings, latencyMode: 'realtime' };
    expect(castKeepsOldSettings(cast, castWith(realtime))).toBe(true);

    const flac = settings();
    flac.customAudioSettings = { ...flac.customAudioSettings, codec: 'flac', bitsPerSample: 16 };
    const deep = settings();
    deep.customAudioSettings = { ...deep.customAudioSettings, codec: 'flac', bitsPerSample: 24 };
    expect(castKeepsOldSettings(castWith(flac), castWith(deep))).toBe(true);
  });

  it('should count the sample rate for an encoded codec, not for PCM, which follows capture', () => {
    const aac = settings();
    aac.customAudioSettings = { ...aac.customAudioSettings, codec: 'aac-lc', bitrate: 192 };
    const aac44 = settings();
    aac44.customAudioSettings = { ...aac.customAudioSettings, sampleRate: 44100 };
    expect(castKeepsOldSettings(castWith(aac), castWith(aac44))).toBe(true);

    const pcm44 = settings();
    pcm44.customAudioSettings = { ...pcm44.customAudioSettings, sampleRate: 44100 };
    expect(castKeepsOldSettings(castWith(settings()), castWith(pcm44))).toBe(false);
  });

  it('should not count PCM smoothing or frame size for an encoded codec', () => {
    const aac = settings();
    aac.customAudioSettings = { ...aac.customAudioSettings, codec: 'aac-lc', bitrate: 192 };
    const aacSmoothed = { ...aac, pcmSmoothingMs: 500 as const, pcmFrameDurationMs: 40 as const };
    expect(castKeepsOldSettings(castWith(aac), castWith(aacSmoothed))).toBe(false);
  });

  it('should not count Bespoke choices while a preset decides', () => {
    const high = settings({ audioMode: 'high' });
    const changed = settings({ audioMode: 'high' });
    changed.customAudioSettings = { ...changed.customAudioSettings, channels: 1 };
    expect(castKeepsOldSettings(castWith(high), castWith(changed))).toBe(false);
  });

  it('should not count falling behind for a browser-wide cast, which core decides', () => {
    const browser = settings({ captureMode: 'browser' });
    const realtime = settings({ captureMode: 'browser' });
    realtime.customAudioSettings = { ...realtime.customAudioSettings, latencyMode: 'realtime' };
    expect(castKeepsOldSettings(castWith(browser), castWith(realtime))).toBe(false);
  });

  it('should not count low delay, which is chosen for each cast', () => {
    for (const captureMode of ['tab', 'browser'] as const) {
      const next = castWith(settings({ captureMode }));
      const cast = { ...next, encoderConfig: { ...next.encoderConfig, lowDelay: true } };
      expect(castKeepsOldSettings(cast, next)).toBe(false);
    }
  });

  it('should count the capture mode, even where the format would match', () => {
    // A PCM tab cast in 10 ms frames sends what browser-wide capture declares.
    const tab = settings({ pcmFrameDurationMs: 10 });
    expect(castKeepsOldSettings(castWith(tab), castWith({ ...tab, captureMode: 'browser' }))).toBe(
      true,
    );
  });

  it('should still compare right after the cast went through storage (a restored worker)', () => {
    const cast = castWith(settings());
    const stored = JSON.parse(JSON.stringify(cast)) as CastSettings;
    const restored: CastSettings = {
      ...stored,
      encoderConfig: EncoderConfigSchema.parse(stored.encoderConfig),
    };
    expect(castKeepsOldSettings(restored, castWith(settings()))).toBe(false);
    expect(castKeepsOldSettings(restored, castWith(settings({ pcmSmoothingMs: 500 })))).toBe(true);
  });
});
