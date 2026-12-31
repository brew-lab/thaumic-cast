import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { createEmptySonosState, createEncoderConfig } from '@thaumic-cast/protocol';

import { actionCalls, chromeStorageData, resetChromeStub } from '../test-support/chrome-stub';
import { installFakeClock } from '../test-support/fake-clock';
import { recordCastEnded, resetAwayLogForTests } from './away-log';
import { applyIngestGapsEvent, clearAllIngestGaps } from './ingest-gaps-state';
import { clearAllSessions, registerSession } from './session-manager';
import { setSonosState } from './sonos-state';
import { applySpeakerHealthEvent } from './speaker-health-state';
import { resetToolbarBadgeForTests } from './toolbar-badge';
import { REFRESH_DELAY_MS, refreshToolbarBadge, startToolbarBadge } from './toolbar-badge-runner';
import { resetToolbarIconForTests, toolbarIconFor } from './toolbar-icon';
import { setToolbarDark } from './toolbar-badge';

const KITCHEN = '192.168.1.10';
const cast = (): void =>
  registerSession(4, 's1', [KITCHEN], ['Kitchen'], createEncoderConfig({ codec: 'pcm' }), false);
const icon = () => actionCalls.filter(([method]) => method === 'setIcon').at(-1)?.[1];
const title = () => actionCalls.filter(([method]) => method === 'setTitle').at(-1)?.[1];

beforeEach(() => {
  resetChromeStub();
  resetAwayLogForTests();
  resetToolbarBadgeForTests();
  resetToolbarIconForTests();
  clearAllSessions();
  clearAllIngestGaps();
});

afterEach(() => {
  clearAllIngestGaps();
});

describe('refreshToolbarBadge', () => {
  it('should show gaps on a running cast, and clear once the cast is gone', async () => {
    cast();
    applyIngestGapsEvent(
      {
        type: 'ingestGaps',
        streamId: 's1',
        gapsLastMinute: 3,
        worstGapMs: 80,
        smoothingMs: 200,
        timestamp: 0,
      },
      Date.now(),
    );

    await refreshToolbarBadge();
    expect(title()).toEqual({ title: 'Thaumic Cast: Gaps in the sound' });

    clearAllSessions();
    await refreshToolbarBadge();
    expect(title()).toEqual({ title: 'Thaumic Cast' });
    expect(actionCalls.at(-2)).toEqual(['setBadgeText', { text: '' }]);
  });

  it('should name a speaker gone from the topology as its cast does', async () => {
    setSonosState(createEmptySonosState());
    cast();
    applySpeakerHealthEvent({
      type: 'speakerHealth',
      streamId: 's1',
      speakerIp: KITCHEN,
      epochId: 1,
      state: 'low',
      reserveMs: 90,
      reserveAcked: true,
      targetMs: 520,
      notice: { kind: 'running_low', noticeId: 1, leftMs: 90, restartHelps: true },
      timestamp: 0,
    });

    await refreshToolbarBadge();

    expect(title()).toEqual({ title: 'Thaumic Cast: Kitchen may cut out soon' });
  });

  it('should show an unseen fault from the away log', async () => {
    await recordCastEnded(4, 'Song', 'Kitchen', 'capture_error');

    await refreshToolbarBadge();

    expect(title()).toEqual({ title: 'Thaumic Cast: Cast to Song ended' });
  });
});

describe('the toolbar icon', () => {
  it('should light while a cast runs and go out when it stops', async () => {
    await setToolbarDark(false);
    await refreshToolbarBadge();
    expect(icon()).toEqual({ path: toolbarIconFor(false, false) });

    cast();
    await refreshToolbarBadge();
    expect(icon()).toEqual({ path: toolbarIconFor(true, false) });

    clearAllSessions();
    await refreshToolbarBadge();
    expect(icon()).toEqual({ path: toolbarIconFor(false, false) });
  });

  it('should follow the theme the popup or offscreen document reports', async () => {
    cast();
    await refreshToolbarBadge();
    expect(icon()).toEqual({ path: toolbarIconFor(true, false) });

    await setToolbarDark(true);
    expect(chromeStorageData.session.toolbarDark).toBe(true);
    await refreshToolbarBadge();
    expect(icon()).toEqual({ path: toolbarIconFor(true, true) });

    await setToolbarDark(false);
    await refreshToolbarBadge();
    expect(icon()).toEqual({ path: toolbarIconFor(true, false) });
  });

  it('should not write the same icon twice', async () => {
    await setToolbarDark(true);
    await refreshToolbarBadge();
    await refreshToolbarBadge();
    expect(actionCalls.filter(([method]) => method === 'setIcon')).toHaveLength(1);
  });

  it('should wait for the restored casts, then follow a theme change by itself', async () => {
    let restore = (): void => {};
    const restored = new Promise<void>((resolve) => (restore = resolve));
    const clock = installFakeClock();
    const stop = startToolbarBadge(restored);
    try {
      await clock.advance(REFRESH_DELAY_MS);
      expect(icon()).toBeUndefined();

      cast();
      restore();
      await clock.advance(REFRESH_DELAY_MS);
      expect(icon()).toEqual({ path: toolbarIconFor(true, false) });

      await setToolbarDark(true);
      await clock.advance(REFRESH_DELAY_MS);
      expect(icon()).toEqual({ path: toolbarIconFor(true, true) });
    } finally {
      stop();
      clock.restore();
    }
  });
});
