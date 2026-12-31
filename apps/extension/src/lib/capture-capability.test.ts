import { describe, expect, it } from 'bun:test';
import type { AppType } from '@thaumic-cast/protocol';

import {
  captureToggleState,
  companionCapability,
  type CaptureCompanion,
  type CaptureToggleState,
} from './capture-capability';
import en from '../locales/en.json';

const strings = en as Record<string, string>;

/** A connected desktop app of which nothing more is known, but for `overrides`. */
function companion(overrides: Partial<CaptureCompanion> = {}): CaptureCompanion {
  return {
    connected: true,
    appType: 'desktop',
    browserCapture: null,
    companionAudio: undefined,
    ...overrides,
  };
}

/** The four companions the control has to be right about. */
const COMPANIONS: Record<string, CaptureCompanion> = {
  unknown: companion({ connected: false, appType: null }),
  'desktop-local': companion({ browserCapture: true }),
  'desktop-remote': companion({ browserCapture: false }),
  server: companion({ appType: 'server', browserCapture: false }),
};

function toggle(
  stored: 'tab' | 'browser',
  companion: CaptureCompanion,
  supportedBrowser = true,
): CaptureToggleState {
  const appType: AppType | null = companion.connected ? companion.appType : null;
  return captureToggleState(stored, appType, companionCapability(companion), supportedBrowser);
}

describe('companionCapability', () => {
  it('should know nothing about a companion that is not connected', () => {
    expect(
      companionCapability(
        companion({
          connected: false,
          appType: 'server',
          browserCapture: false,
          companionAudio: null,
        }),
      ),
    ).toEqual({});
  });

  it('should take the companion at its word when it reports the capability', () => {
    expect(companionCapability(COMPANIONS['desktop-local']!)).toEqual({ browserCapture: true });
    expect(companionCapability(COMPANIONS['desktop-remote']!)).toEqual({ browserCapture: false });
    expect(companionCapability(COMPANIONS.server!)).toEqual({ browserCapture: false });
  });

  it('should treat a companion that does not report the capability as unknown, unless it is a server', () => {
    expect(companionCapability(companion())).toEqual({});
    expect(companionCapability(companion({ appType: null }))).toEqual({});
    expect(companionCapability(companion({ appType: 'server' }))).toEqual({
      browserCapture: false,
    });
  });
});

describe('companionCapability for low delay', () => {
  const audio = { headStartMs: 500, headStartFixed: false, speakerMonitor: true };
  const lowDelay = (overrides: Partial<CaptureCompanion>): boolean | undefined =>
    companionCapability(companion(overrides)).lowDelay;

  it('should take the companion at its word', () => {
    expect(lowDelay({ companionAudio: { ...audio, lowDelay: true } })).toBe(true);
    expect(
      lowDelay({ companionAudio: { ...audio, driftCompensation: 'off', lowDelay: false } }),
    ).toBe(false);
  });

  it('should rule it out for a companion that does not know of it', () => {
    expect(lowDelay({ companionAudio: { ...audio, driftCompensation: 'on' } })).toBe(false);
    expect(lowDelay({ companionAudio: null })).toBe(false);
  });

  it('should know nothing before the companion has been heard from', () => {
    const companionAudio = { ...audio, lowDelay: false };
    expect(lowDelay({ connected: false, companionAudio })).toBeUndefined();
    expect(lowDelay({ companionAudio: undefined })).toBeUndefined();
  });
});

describe('captureToggleState', () => {
  const EXPECTED: Record<'tab' | 'browser', Record<string, CaptureToggleState>> = {
    tab: {
      unknown: { visible: true, disabled: false, noteKeys: [] },
      'desktop-local': { visible: true, disabled: false, noteKeys: [] },
      'desktop-remote': {
        visible: true,
        disabled: true,
        noteKeys: ['capture_mode_unavailable_desktop'],
      },
      server: { visible: false, disabled: true, noteKeys: [] },
    },
    browser: {
      unknown: { visible: true, disabled: false, noteKeys: [] },
      'desktop-local': { visible: true, disabled: false, noteKeys: [] },
      'desktop-remote': {
        visible: true,
        disabled: false,
        noteKeys: ['capture_mode_unavailable_desktop', 'capture_mode_untick'],
      },
      server: {
        visible: true,
        disabled: false,
        noteKeys: ['capture_mode_unavailable_server', 'capture_mode_untick'],
      },
    },
  };

  for (const stored of ['tab', 'browser'] as const) {
    for (const [name, companion] of Object.entries(COMPANIONS)) {
      it(`should show the right control with ${stored} stored and a companion that is ${name}`, () => {
        expect(toggle(stored, companion)).toEqual(EXPECTED[stored][name]!);
      });
    }
  }

  it('should never disable a control that is ticked, so it can always be unticked', () => {
    for (const companion of Object.values(COMPANIONS)) {
      const state = toggle('browser', companion);
      expect(state.visible).toBe(true);
      expect(state.disabled).toBe(false);
    }
  });

  it('should leave the control alone against a desktop app that does not report the capability', () => {
    expect(toggle('tab', companion())).toEqual({ visible: true, disabled: false, noteKeys: [] });
  });

  it('should name the companion when its type is unknown and it reports it cannot capture', () => {
    const untyped = companion({ appType: null, browserCapture: false });
    expect(toggle('tab', untyped)).toEqual({
      visible: true,
      disabled: true,
      noteKeys: ['capture_mode_unavailable_companion'],
    });
  });

  it('should not be turned on in a browser no companion captures', () => {
    const capable = COMPANIONS['desktop-local']!;
    expect(toggle('tab', capable, false)).toEqual({
      visible: true,
      disabled: true,
      noteKeys: ['capture_mode_unavailable_browser'],
    });
    expect(toggle('browser', capable, false)).toEqual({
      visible: true,
      disabled: false,
      noteKeys: ['capture_mode_unavailable_browser', 'capture_mode_untick'],
    });
  });

  it('should have a string for every note it can show', () => {
    const untyped = companion({ appType: null, browserCapture: false });
    const keys = [...Object.values(COMPANIONS), untyped].flatMap((companion) =>
      (['tab', 'browser'] as const).flatMap((stored) =>
        [true, false].flatMap((supported) => toggle(stored, companion, supported).noteKeys),
      ),
    );
    for (const key of keys) {
      expect(strings[key]).toBeString();
    }
  });
});
