import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import {
  createEmptySonosState,
  createEncoderConfig,
  TRANSPORT_SETTLE_MS,
} from '@thaumic-cast/protocol';

import type { BackgroundToPopupMessage } from '../../lib/messages';
import { NO_REPLY_DISMISSED_KEY } from '../../lib/speaker-notices';
import { chromeStorageData, resetChromeStub } from '../../test-support/chrome-stub';
import { installFakeClock, type FakeClock } from '../../test-support/fake-clock';
import { group } from '../../test-support/sonos-fixtures';
import { notificationService } from '../notification-service';
import { dispatch } from '../router';
import { clearAllSessions, getSession, registerSession } from '../session-manager';
import { clearAllSpeakerHealth, getSpeakerHealth } from '../speaker-health-state';
import { clearAllIngestGaps, getIngestGaps } from '../ingest-gaps-state';
import { clearConnectionState, getConnectionState } from '../connection-state';
import { getAwayEvents } from '../away-log';
import { getSonosState, setSonosState } from '../sonos-state';
import { registerOffscreenRoutes } from './offscreen-routes';

const ENCODER = createEncoderConfig({ codec: 'pcm' });
const KITCHEN = '192.168.1.10';
const NOW = 1_700_000_000_000;
const SENDER = {} as chrome.runtime.MessageSender;

// The router registry is process-wide and refuses duplicate registrations.
registerOffscreenRoutes();

function networkEvent(payload: Record<string, unknown>): Promise<unknown> {
  return dispatch(
    { type: 'NETWORK_EVENT', payload: { category: 'network', ...payload } } as never,
    SENDER,
  );
}

function streamEvent(payload: Record<string, unknown>): Promise<unknown> {
  return dispatch(
    { type: 'SONOS_EVENT', payload: { category: 'stream', ...payload } } as never,
    SENDER,
  );
}

/** The offscreen document reports that the cast of tab 1 failed. */
function captureError(reason: string): Promise<unknown> {
  return dispatch(
    { type: 'BROWSER_CAPTURE_ERROR', tabId: 1, error: `auto_stop_${reason}`, reason } as never,
    SENDER,
  );
}

function speakerHealthPayload(fields: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    type: 'speakerHealth',
    streamId: 'stream-1',
    speakerIp: KITCHEN,
    epochId: 1,
    state: 'low',
    reserveMs: 310,
    reserveP10Ms: 180,
    reserveAcked: true,
    targetMs: 520,
    timestamp: NOW,
    ...fields,
  };
}

const notifications: BackgroundToPopupMessage[] = [];
let unsubscribe = (): void => {};

beforeEach(() => {
  resetChromeStub();
  clearAllSessions();
  clearAllSpeakerHealth();
  clearAllIngestGaps();
  clearConnectionState();
  setSonosState(createEmptySonosState());
  notifications.length = 0;
  unsubscribe = notificationService.subscribe((msg) => notifications.push(msg));
});

afterEach(() => {
  unsubscribe();
});

describe('NETWORK_EVENT route', () => {
  it('should turn a speakerHealth event for a casting speaker into a popup notification', async () => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    notifications.length = 0;

    const result = await networkEvent(speakerHealthPayload());

    expect(result).toEqual({ success: true });
    expect(notifications).toEqual([
      {
        type: 'SPEAKER_HEALTH_CHANGED',
        speakers: {
          [KITCHEN]: {
            streamId: 'stream-1',
            epochId: 1,
            state: 'low',
            reserveMs: 310,
            reserveP10Ms: 180,
            reserveAcked: true,
            targetMs: 520,
            updatedAt: NOW,
          },
        },
      },
    ]);
  });

  it('should ignore speaker health for a stream the speaker is not casting', async () => {
    registerSession(1, 'stream-2', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    notifications.length = 0;

    await networkEvent(speakerHealthPayload());
    await networkEvent(speakerHealthPayload({ speakerIp: '192.168.1.99' }));

    expect(getSpeakerHealth()).toEqual({});
    expect(notifications).toEqual([]);
  });

  it('should still forward healthChanged as NETWORK_HEALTH_CHANGED', async () => {
    await networkEvent({
      type: 'healthChanged',
      health: 'degraded',
      reason: 'speakers_not_responding',
      timestamp: NOW,
    });

    expect(notifications).toEqual([
      { type: 'NETWORK_HEALTH_CHANGED', health: 'degraded', reason: 'speakers_not_responding' },
    ]);
  });

  it('should accept an unknown network event type without notifying anyone', async () => {
    const result = await networkEvent({ type: 'somethingNewer', timestamp: NOW });

    expect(result).toEqual({ success: true });
    expect(notifications).toEqual([]);
  });

  it('should reject a known event type whose body is invalid', async () => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    notifications.length = 0;

    await expect(networkEvent(speakerHealthPayload({ state: 'terrible' }))).rejects.toThrow();
    expect(notifications).toEqual([]);
  });
});

describe('SONOS_EVENT route (notice-related stream events)', () => {
  const gaps = {
    type: 'ingestGaps',
    streamId: 'stream-1',
    gapsLastMinute: 3,
    worstGapMs: 280,
    smoothingMs: 200,
    suggestedSmoothingMs: 500,
    timestamp: NOW,
  };

  it('should keep an ingestGaps report for an active cast and tell the popup', async () => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    notifications.length = 0;

    await streamEvent(gaps);

    expect(getIngestGaps()['stream-1']).toMatchObject({
      gapsLastMinute: 3,
      worstGapMs: 280,
      smoothingMs: 200,
      suggestedSmoothingMs: 500,
    });
    expect(notifications).toEqual([{ type: 'INGEST_GAPS_CHANGED', streams: getIngestGaps() }]);
  });

  it('should ignore ingestGaps for a stream that is not an active cast', async () => {
    await streamEvent(gaps);

    expect(getIngestGaps()).toEqual({});
    expect(notifications).toEqual([]);
  });

  it('should drop the report when its cast ends', async () => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    await streamEvent(gaps);

    clearAllSessions();

    expect(getIngestGaps()).toEqual({});
  });

  it('should record companionAudioChanged and tell the popup', async () => {
    await streamEvent({
      type: 'companionAudioChanged',
      headStartMs: 750,
      headStartFixed: false,
      speakerMonitor: true,
      driftCompensation: 'on',
      lowDelay: true,
      timestamp: NOW,
    });

    const audio = {
      headStartMs: 750,
      headStartFixed: false,
      speakerMonitor: true,
      driftCompensation: 'on' as const,
      lowDelay: true,
    };
    expect(getConnectionState().companionAudio).toEqual(audio);
    expect(notifications).toEqual([{ type: 'COMPANION_AUDIO_CHANGED', audio }]);
  });

  it('should drop a malformed companionAudioChanged without touching the settings', async () => {
    await streamEvent({ type: 'companionAudioChanged', headStartMs: 'lots', timestamp: NOW });

    expect(getConnectionState().companionAudio).toBeUndefined();
    expect(notifications).toEqual([]);
  });
});

describe('BROWSER_CAPTURE_ERROR route', () => {
  it('should say why a cast ended when its connection was lost, now and later', async () => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');

    await captureError('connection_lost');

    expect(getSession(1)).toBeUndefined();
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 1,
      speakerIp: KITCHEN,
      reason: 'connection_lost',
      rooms: ['Kitchen'],
      name: 'Kitchen',
    });
    expect(await getAwayEvents()).toMatchObject([
      { kind: 'cast_ended', sev: 'warning', key: 'auto_stop_connection_lost' },
    ]);
  });
});

describe('WS_PERMANENTLY_DISCONNECTED route', () => {
  it('should say why each cast still listed ended', async () => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    registerSession(2, 'stream-2', ['192.168.1.12'], ['Study'], ENCODER, false, 'tab');

    await dispatch({ type: 'WS_PERMANENTLY_DISCONNECTED' } as never, SENDER);

    expect(getSession(1)).toBeUndefined();
    expect(getSession(2)).toBeUndefined();
    const why = { type: 'CAST_AUTO_STOPPED', reason: 'connection_lost' };
    expect(notifications.filter((msg) => msg.type === why.type)).toMatchObject([
      { ...why, tabId: 1 },
      { ...why, tabId: 2 },
    ]);
    expect((await getAwayEvents()).map((event) => event.subject)).toEqual(['Kitchen', 'Study']);
  });
});

describe('what an ended cast is called, in the away log and an open popup', () => {
  const BEDROOM = '192.168.1.11';
  const STUDY = '192.168.1.12';
  const ROOMS: Record<string, string> = {
    [BEDROOM]: 'Bedroom',
    [KITCHEN]: 'Kitchen',
    [STUDY]: 'Study',
  };

  /** Sonos groups as the companion names them: by every room, the leader first. */
  function sonosGroups(...groups: string[][]): void {
    setSonosState({
      ...createEmptySonosState(),
      groups: groups.map((ips) => ({
        ...group(...ips.map((ip): [string, string] => [ROOMS[ip]!, ip])),
        name: ips.map((ip) => ROOMS[ip]).join(', '),
      })),
    });
  }

  /** A cast to rooms, played as one Sonos group by a companion that regroups. */
  function castTo(...ips: string[]): void {
    const names = ips.map((ip) => ROOMS[ip]!);
    const ids = names.map((name) => `RINCON_${name.toUpperCase()}`);
    const targets = Object.fromEntries(ids.map((id, i) => [id, ips[i]!]));
    registerSession(1, 'stream-1', ips, names, ENCODER, true, 'tab', false, { ids, targets });
  }

  /** The cast ends, and the popup and the away log say the same: to what. */
  async function endedCastTo(): Promise<string | undefined> {
    await streamEvent({ type: 'ended', streamId: 'stream-1', timestamp: NOW });
    const told = notifications.find((msg) => msg.type === 'CAST_AUTO_STOPPED');
    const logged = (await getAwayEvents()).at(-1)?.subject;
    expect(told?.rooms.join(' + ')).toBe(logged);
    return logged;
  }

  afterEach(() => setSonosState(createEmptySonosState()));

  it('should name each room of a cast played as one Sonos group once', async () => {
    sonosGroups([BEDROOM, KITCHEN]);
    castTo(BEDROOM, KITCHEN);
    expect(await endedCastTo()).toBe('Bedroom + Kitchen');
  });

  it("should not name a room of the leader's Sonos group that is not in the cast", async () => {
    sonosGroups([BEDROOM, KITCHEN, STUDY]);
    castTo(BEDROOM, KITCHEN);
    expect(await endedCastTo()).toBe('Bedroom + Kitchen');
  });

  it('should name every room of a Sonos group an older companion casts to', async () => {
    sonosGroups([BEDROOM, KITCHEN]);
    registerSession(1, 'stream-1', [BEDROOM], ['Bedroom, Kitchen'], ENCODER, false, 'tab');
    expect(await endedCastTo()).toBe('Bedroom + Kitchen');
  });

  it('should name rooms that play each on their own', async () => {
    sonosGroups([BEDROOM], [KITCHEN]);
    castTo(BEDROOM, KITCHEN);
    expect(await endedCastTo()).toBe('Bedroom + Kitchen');
  });

  it('should name a room no longer found as the cast did', async () => {
    sonosGroups([KITCHEN]);
    castTo(BEDROOM, KITCHEN);
    expect(await endedCastTo()).toBe('Bedroom + Kitchen');
  });

  it('should name only the leader when it leaves a cast that goes on', async () => {
    sonosGroups([BEDROOM, KITCHEN]);
    castTo(BEDROOM, KITCHEN);
    const left = { type: 'playbackStopped', streamId: 'stream-1', speakerIp: BEDROOM };
    await streamEvent({ ...left, reason: 'speaker_taken_over', timestamp: NOW });

    expect(notifications).toContainEqual(
      expect.objectContaining({ type: 'SPEAKER_REMOVED', streamId: 'stream-1', name: 'Bedroom' }),
    );
    expect((await getAwayEvents()).at(-1)).toMatchObject({
      kind: 'speaker_left',
      subject: 'Bedroom',
      params: { name: 'Bedroom' },
    });
  });

  it('should still name a room that has left the cast when it could not be stopped', async () => {
    sonosGroups([BEDROOM], [KITCHEN]);
    castTo(BEDROOM, KITCHEN);
    const kitchen = { streamId: 'stream-1', speakerIp: KITCHEN, timestamp: NOW };
    await streamEvent({ type: 'playbackStopped', ...kitchen, reason: 'speaker_stopped' });
    expect(getSession(1)?.speakerIps).toEqual([BEDROOM]);
    await streamEvent({ type: 'playbackStopFailed', ...kitchen, error: 'UPnP error 701' });

    expect((await getAwayEvents()).at(-1)).toMatchObject({
      kind: 'stop_failed',
      subject: 'Kitchen',
    });
  });
});

describe('a cast that the companion says has ended, and whose connection closes', () => {
  const says = (): Promise<unknown> =>
    streamEvent({ type: 'ended', streamId: 'stream-1', timestamp: NOW });
  const closes = (): Promise<unknown> => captureError('connection_lost');

  it.each([
    ['stopped when it says so first', [says, closes], 'stream_ended', 'neutral'],
    // Versions up to 0.15 close every connection before they stop the casts.
    ['lost when the connection closes first', [closes, says], 'connection_lost', 'warning'],
  ])('should be told once, as %s', async (_, reports, reason, sev) => {
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');

    await Promise.all(reports.map((report) => report()));

    const announced = notifications.filter((msg) => msg.type === 'CAST_AUTO_STOPPED');
    expect(announced).toMatchObject([{ reason }]);
    expect(await getAwayEvents()).toMatchObject([{ key: `auto_stop_${reason}`, sev }]);
  });
});

describe("the room's own state when its cast fails", () => {
  let clock: FakeClock;

  /** The speaker reports a state, which holds until it counts. */
  async function says(state: string): Promise<void> {
    await dispatch(
      {
        type: 'SONOS_EVENT',
        payload: { category: 'sonos', type: 'transportState', speakerIp: KITCHEN, state },
      } as never,
      SENDER,
    );
    await clock.advance(TRANSPORT_SETTLE_MS);
  }
  const kitchen = (): string | undefined => getSonosState().transportStates[KITCHEN];

  // A cast plays, and its worker fails while the companion can still be reached.
  beforeEach(async () => {
    clock = installFakeClock();
    setSonosState(createEmptySonosState());
    registerSession(1, 'stream-1', [KITCHEN], ['Kitchen'], ENCODER, false, 'tab');
    await says('Playing');
    expect(kitchen()).toBe('Playing');
    notifications.length = 0;
    await captureError('connection_lost');
  });

  afterEach(() => {
    setSonosState(createEmptySonosState());
    clock.restore();
  });

  it("should not leave the room playing by the cast's own state", async () => {
    expect(kitchen()).toBeUndefined();
    // The popup hears of it before the cast is gone.
    expect(notifications.map((msg) => msg.type)).toEqual([
      'WS_STATE_CHANGED',
      'ACTIVE_CASTS_CHANGED',
      'CAST_AUTO_STOPPED',
    ]);
    expect(notifications[0]).toMatchObject({ state: { transportStates: {} } });

    await clock.advance(TRANSPORT_SETTLE_MS - 1);
    expect(kitchen()).toBeUndefined();
    await says('Stopped');
    expect(kitchen()).toBe('Stopped');
  });

  it('should count the room as playing again if it goes on', async () => {
    await clock.advance(TRANSPORT_SETTLE_MS);
    expect(kitchen()).toBe('Playing');
  });
});

describe('WS_CONNECTED route', () => {
  const state = {
    groups: [],
    transportStates: {},
    groupVolumes: {},
    groupMutes: {},
    groupVolumeFixed: {},
  };

  /**
   * The companion's first message comes in.
   * @param fields - What it says beside the Sonos state, or in place of the versions
   */
  function connectWith(fields: Record<string, unknown>): Promise<unknown> {
    return dispatch(
      {
        type: 'WS_CONNECTED',
        state,
        appType: 'desktop',
        appVersion: '1.0.0',
        protocolVersion: '0.5.0',
        ...fields,
      } as never,
      SENDER,
    );
  }

  it('should take over a problem the speakers had before connecting', async () => {
    await connectWith({
      networkHealth: 'degraded',
      networkHealthReason: 'speakers_not_responding',
    });

    expect(getConnectionState()).toMatchObject({
      networkHealth: 'degraded',
      networkHealthReason: 'speakers_not_responding',
    });
    // What makes an open popup ask for the connection state again.
    expect(notifications.map((n) => n.type)).toContain('WS_STATE_CHANGED');
  });

  it.each([
    ['reports ok', { networkHealth: 'ok' }],
    ['does not report the health', {}],
    [
      'reports a health this build does not know',
      { networkHealth: 'splendid', networkHealthReason: 'speakers_not_responding' },
    ],
  ])('should clear an old warning when the companion %s', async (_, health) => {
    await networkEvent({
      type: 'healthChanged',
      health: 'degraded',
      reason: 'speakers_not_responding',
      timestamp: NOW,
    });

    await connectWith(health);

    expect(getConnectionState()).toMatchObject({
      networkHealth: 'ok',
      networkHealthReason: null,
    });
  });

  it('should record the companion audio settings from INITIAL_STATE', async () => {
    const companionAudio = { headStartMs: 500, headStartFixed: true, speakerMonitor: true };
    await connectWith({ companionAudio });

    expect(getConnectionState().companionAudio).toEqual(companionAudio);
    expect(notifications).toContainEqual({
      type: 'COMPANION_AUDIO_CHANGED',
      audio: companionAudio,
    });
  });

  describe('a dismissed "No reply"', () => {
    const PLAYING = { ...state, transportStates: { [KITCHEN]: 'Playing' } };
    const NO_REPLY = { networkHealth: 'degraded', networkHealthReason: 'speakers_not_responding' };
    const isDismissed = (): boolean => chromeStorageData.local[NO_REPLY_DISMISSED_KEY] === true;

    beforeEach(() => {
      chromeStorageData.local[NO_REPLY_DISMISSED_KEY] = true;
    });

    it('should stay so when the companion has just started and heard no speaker', async () => {
      await connectWith({ networkHealth: 'ok' });
      expect(isDismissed()).toBe(true);

      await networkEvent({
        type: 'healthChanged',
        health: 'degraded',
        reason: 'speakers_not_responding',
        timestamp: NOW,
      });
      expect(isDismissed()).toBe(true);
    });

    it('should stay so while it lasts, whatever a speaker once said', async () => {
      await connectWith({ ...NO_REPLY, state: PLAYING });
      expect(isDismissed()).toBe(true);
    });

    it('should be over when the companion has heard a speaker', async () => {
      await connectWith({ networkHealth: 'ok', state: PLAYING });
      // Kept as `false`, not removed: an open popup does not hear of a removal.
      expect(chromeStorageData.local[NO_REPLY_DISMISSED_KEY]).toBe(false);
    });

    it('should be over with the first word of a speaker after connecting', async () => {
      await connectWith({ networkHealth: 'ok' });
      await dispatch(
        {
          type: 'SONOS_EVENT',
          payload: {
            category: 'sonos',
            type: 'transportState',
            speakerIp: KITCHEN,
            state: 'Playing',
            timestamp: NOW,
          },
        } as never,
        SENDER,
      );
      expect(isDismissed()).toBe(false);
    });
  });

  it('should clear stale settings when a companion does not report them', async () => {
    await connectWith({
      companionAudio: { headStartMs: 500, headStartFixed: true, speakerMonitor: true },
    });
    await connectWith({ appType: 'server', appVersion: null, protocolVersion: null });

    expect(getConnectionState().companionAudio).toBeNull();
  });
});
