import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import {
  createEmptySonosState,
  createEncoderConfig,
  type BroadcastEvent,
} from '@thaumic-cast/protocol';

import { resetChromeStub } from '../../test-support/chrome-stub';
// The broker is mocked for every test file: test-support/offscreen-broker-mock.ts.
import {
  answerAfter,
  brokerCalls,
  brokerReplies,
  resetBrokerCalls,
} from '../../test-support/offscreen-broker-mock';
import { group } from '../../test-support/sonos-fixtures';
import { setCachedCodecSupport } from '../../lib/codec-cache';
import { loadRoomSets } from '../../lib/room-sets';
import { saveExtensionSettings } from '../../lib/settings';
import { getAwayEvents } from '../away-log';
import {
  clearConnectionState,
  getConnectionState,
  setCompanionAudio,
  setConnected,
  setDesktopApp,
} from '../connection-state';
import { clearAllSessions, getActiveCasts, getSession, registerSession } from '../session-manager';
import { handleSonosEvent } from '../sonos-event-handlers';
import { getSonosState, setSonosState } from '../sonos-state';
import { handleStartCast } from './cast';
import { handleWsConnected } from './connection';

const KITCHEN = '192.168.1.10';
const PATIO = '192.168.1.11';
const STUDY = '192.168.1.12';
const APP_URL = 'http://localhost:49400';

/** The `chrome` stub, widened to the members this file adds for a cast. */
const chromeStub = chrome as unknown as Record<string, Record<string, unknown>>;
const realFetch = globalThis.fetch;

/**
 * Makes the companion at `APP_URL` answer discovery, saying whether it regroups.
 * @param regroup - The companion plays `rooms` as one Sonos group
 */
function companion(regroup: boolean): void {
  clearConnectionState();
  setDesktopApp(APP_URL, 10, 'desktop', undefined, regroup);
  setConnected(true);
  globalThis.fetch = (async () =>
    new Response(JSON.stringify({ service: 'thaumic-cast', regroup }), {
      status: 200,
    })) as unknown as typeof fetch;
}

const cast = (roomIds: string[], startLevels?: Record<string, number>, lowDelay = false) =>
  handleStartCast({ type: 'START_CAST', payload: { roomIds, startLevels, lowDelay } });

/**
 * The companion says that a room plays a cast, or no longer does.
 * @param type - Which
 * @param speakerIp - The room's speaker
 * @param streamId - The cast's stream
 * @returns The event
 */
const says = (
  type: 'playbackStarted' | 'playbackStopped',
  speakerIp: string,
  streamId: string,
): BroadcastEvent => ({ category: 'stream', type, streamId, speakerIp }) as BroadcastEvent;
const started = (speakerIp: string): BroadcastEvent =>
  says('playbackStarted', speakerIp, 'stream-1');
const stopped = (speakerIp: string, streamId = 'stream-1'): BroadcastEvent =>
  says('playbackStopped', speakerIp, streamId);

const tell = (...events: BroadcastEvent[]): void =>
  events.forEach((event) => void handleSonosEvent(event));

/** The names of Last cast's rooms, once stored: nothing waits for the write. */
async function lastCast(): Promise<string[]> {
  await Bun.sleep(0);
  return (await loadRoomSets([])).lastCast.map((room) => room.name);
}

beforeEach(async () => {
  resetChromeStub();
  resetBrokerCalls();
  clearAllSessions();
  setSonosState({
    ...createEmptySonosState(),
    groups: [group(['Kitchen', KITCHEN], ['Patio', PATIO]), group(['Study', STUDY])],
  });
  chromeStub.tabs.query = async () => [{ id: 1, url: 'https://example.com/', title: 'Tab' }];
  chromeStub.tabCapture = {
    getMediaStreamId: (_options: unknown, callback: (id: string) => void) => callback('media-1'),
  };
  chromeStub.runtime.getContexts = async () => [{}];
  chromeStub.runtime.ContextType = { OFFSCREEN_DOCUMENT: 'OFFSCREEN_DOCUMENT' };
  await setCachedCodecSupport({
    supported: [{ codec: 'pcm', bitrate: 0, supported: true }],
    sampleRateSupport: [{ codec: 'pcm', sampleRate: 48000, supported: true }],
    availableCodecs: ['pcm'],
    defaultCodec: 'pcm',
    defaultBitrate: 0,
  });
});

afterEach(() => {
  globalThis.fetch = realFetch;
  delete chromeStub.tabs.query;
  delete chromeStub.tabCapture;
  delete chromeStub.runtime.getContexts;
  delete chromeStub.runtime.ContextType;
  clearConnectionState();
  clearAllSessions();
});

describe('handleStartCast with a companion that regroups', () => {
  beforeEach(() => companion(true));

  it('should send the chosen rooms in order, by their own IPs and UUIDs, with their levels', async () => {
    brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: true });

    // Patio leaves Kitchen's Sonos group to join Study.
    const response = await cast(['RINCON_STUDY', 'RINCON_PATIO'], { RINCON_PATIO: 20 });

    expect(response).toEqual({ success: true, streamId: 'stream-1', notJoined: undefined });
    expect(brokerCalls.startedPlayback).toEqual([
      {
        tabId: 1,
        speakerIps: [STUDY, PATIO],
        rooms: ['RINCON_STUDY', 'RINCON_PATIO'],
        startVolume: { limit: 30, rooms: { RINCON_PATIO: 20 } },
      },
    ]);
    expect(getSession(1)?.speakerIps).toEqual([PATIO, STUDY]);
    expect(getSession(1)?.speakerNames).toEqual(['Patio', 'Study']);
    expect(getActiveCasts()[0].roomIds).toEqual(['RINCON_STUDY', 'RINCON_PATIO']);
  });

  it('should cast the rooms that started and name the ones that did not join', async () => {
    brokerReplies.playbackResult = (speakerIp) =>
      speakerIp === STUDY
        ? { speakerIp, success: true }
        : { speakerIp, success: false, error: 'Failed to join group: refused' };

    const response = await cast(['RINCON_STUDY', 'RINCON_PATIO']);

    expect(response).toEqual({
      success: true,
      streamId: 'stream-1',
      notJoined: ['RINCON_PATIO'],
    });
    expect(getSession(1)?.speakerIps).toEqual([STUDY]);
    expect(getActiveCasts()[0].roomIds).toEqual(['RINCON_STUDY']);
    expect(await lastCast()).toEqual(['Study']);

    // Patio joins after all.
    await handleSonosEvent(started(PATIO));
    expect(getSession(1)?.speakerIps).toEqual([STUDY, PATIO]);
    expect(await lastCast()).toEqual(['Study', 'Patio']);
  });

  it("should not take its own start for another client's cast", async () => {
    // The companion tells every client that a room plays, before it answers the start.
    answerAfter(() => tell(started(STUDY)));

    await cast(['RINCON_STUDY']);

    expect(getSession(1)?.speakerIps).toEqual([STUDY]);
    // Kept, it would say "The cast in Study ends." the moment this one is stopped.
    expect(getSonosState().sessions).toBeUndefined();
  });

  it('should not list a room that left before the others had started', async () => {
    answerAfter(() => tell(started(PATIO), stopped(PATIO)));

    const response = await cast(['RINCON_STUDY', 'RINCON_PATIO']);

    // It did join, so it is not among the rooms that did not.
    expect(response).toEqual({ success: true, streamId: 'stream-1', notJoined: undefined });
    expect(getSession(1)?.speakerIps).toEqual([STUDY]);
    expect(getActiveCasts()[0].roomIds).toEqual(['RINCON_STUDY']);
  });

  describe('with a room of another cast', () => {
    const asked = [
      { id: 'RINCON_PATIO', name: 'Patio' },
      { id: 'RINCON_KITCHEN', name: 'Kitchen' },
    ];
    const ENCODER = createEncoderConfig({ codec: 'pcm' });

    beforeEach(() =>
      registerSession(
        2,
        'stream-2',
        [PATIO, KITCHEN],
        ['Patio', 'Kitchen'],
        ENCODER,
        true,
        'tab',
        false,
        {
          ids: asked.map((room) => room.id),
          targets: { RINCON_PATIO: PATIO, RINCON_KITCHEN: KITCHEN },
          asked,
        },
      ),
    );

    it('should leave it to that cast when that has it back before the others had started', async () => {
      answerAfter(() => tell(started(PATIO), stopped(PATIO)));

      await cast(['RINCON_STUDY', 'RINCON_PATIO']);

      expect(getSession(2)?.askedRooms).toEqual(asked);
    });

    it('should take it from that cast even when it left for other music by then', async () => {
      answerAfter(() => tell(stopped(PATIO, 'stream-2'), started(PATIO), stopped(PATIO)));

      await cast(['RINCON_STUDY', 'RINCON_PATIO']);

      expect(getSession(2)?.askedRooms.map((room) => room.name)).toEqual(['Kitchen']);
    });
  });

  it('should list a room that left and came back before the others had started', async () => {
    answerAfter(() => tell(started(PATIO), stopped(PATIO), started(PATIO)));

    await cast(['RINCON_STUDY', 'RINCON_PATIO']);

    expect(getSession(1)?.speakerIps).toEqual([PATIO, STUDY]);
  });

  it('should list a room that the connection, back again, says plays after all', async () => {
    const session = {
      streamId: 'stream-1',
      speakerIp: PATIO,
      streamUrl: '',
      codec: 'pcm' as const,
    };
    answerAfter(() => {
      tell(started(PATIO), stopped(PATIO));
      handleWsConnected({
        type: 'WS_CONNECTED',
        state: { ...getSonosState(), sessions: [session] },
        appVersion: null,
        protocolVersion: null,
        networkHealth: 'ok',
        networkHealthReason: null,
      });
    });

    await cast(['RINCON_STUDY', 'RINCON_PATIO']);

    expect(getSession(1)?.speakerIps).toEqual([PATIO, STUDY]);
  });

  it('should end a cast whose rooms had all left, and say only that', async () => {
    answerAfter(() => tell(started(KITCHEN), stopped(KITCHEN)), STUDY);

    const response = await cast(['RINCON_KITCHEN', 'RINCON_STUDY']);

    expect(getSession(1)).toBeUndefined();
    expect(brokerCalls.stoppedTabs).toEqual([1]);
    // Not that Study did not join a cast that is over, nor that Patio, in Kitchen's Sonos group,
    // was in it.
    expect(response).toEqual({ success: true, streamId: 'stream-1', notJoined: undefined });
    expect((await getAwayEvents()).map(({ kind, subject }) => [kind, subject])).toEqual([
      ['cast_ended', 'Kitchen'],
    ]);
  });

  it('should stop the capture and fail when no room starts', async () => {
    brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: false, error: 'No' });

    const response = await cast(['RINCON_STUDY']);

    expect(response).toMatchObject({ success: false, error: 'error_playback_failed' });
    expect(brokerCalls.stoppedTabs).toEqual([1]);
    expect(getSession(1)).toBeUndefined();
  });

  it('should name the Sonos UPnP switch when the speakers refuse control', async () => {
    brokerReplies.playbackResult = (speakerIp) => ({
      speakerIp,
      success: false,
      error: 'speakers_upnp_disabled',
    });

    const response = await cast(['RINCON_STUDY', 'RINCON_PATIO']);

    expect(response).toMatchObject({ success: false, error: 'error_upnp_disabled' });
    expect(brokerCalls.stoppedTabs).toEqual([1]);
    expect(getSession(1)).toBeUndefined();
  });

  it.each([
    ['never_fetched', 'auto_stop_never_fetched'],
    ['not_answering', 'error_not_answering'],
  ] as const)('should name the room when no room starts (%s)', async (reason, key) => {
    brokerReplies.playbackResult = (speakerIp) => ({
      speakerIp,
      success: false,
      error: speakerIp === STUDY ? reason : 'No',
    });

    const response = await cast(['RINCON_STUDY', 'RINCON_PATIO']);

    expect(response).toMatchObject({
      success: false,
      error: key,
      errorParams: { name: 'Study' },
    });
    expect(brokerCalls.stoppedTabs).toEqual([1]);
    expect(getSession(1)).toBeUndefined();
  });

  it('should say FLAC needs UPnP when a household with it off refuses FLAC', async () => {
    brokerReplies.playbackResult = (speakerIp) => ({
      speakerIp,
      success: false,
      error: 'flac_needs_upnp',
    });

    const response = await cast(['RINCON_STUDY']);

    expect(response).toMatchObject({ success: false, error: 'error_flac_needs_upnp' });
    expect(brokerCalls.stoppedTabs).toEqual([1]);
    expect(getSession(1)).toBeUndefined();
  });
});

describe('handleStartCast with an older companion', () => {
  beforeEach(() => companion(false));

  it("should send each chosen room's coordinator and no rooms", async () => {
    brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: true });

    const response = await cast(['RINCON_PATIO', 'RINCON_STUDY']);

    expect(response).toMatchObject({ success: true, streamId: 'stream-1' });
    expect(brokerCalls.startedPlayback).toHaveLength(1);
    expect(brokerCalls.startedPlayback[0].rooms).toBeUndefined();
    expect([...brokerCalls.startedPlayback[0].speakerIps].sort()).toEqual([KITCHEN, STUDY]);
  });
});

describe('handleStartCast with browser-wide capture', () => {
  const realUserAgent = Object.getOwnPropertyDescriptor(navigator, 'userAgent');

  /** Runs the extension in the browser with this user agent. */
  function runIn(userAgent: string): void {
    Object.defineProperty(navigator, 'userAgent', { value: userAgent, configurable: true });
  }

  beforeEach(async () => {
    companion(true);
    brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: true });
    await saveExtensionSettings({ captureMode: 'browser' });
  });

  afterEach(() => {
    if (realUserAgent) Object.defineProperty(navigator, 'userAgent', realUserAgent);
    else delete (navigator as unknown as Record<string, unknown>).userAgent;
  });

  it('should name the browser it runs in', async () => {
    runIn('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/129.0.0.0 Safari/537.36 Edg/129.0.0.0');

    expect(await cast(['RINCON_KITCHEN'])).toMatchObject({ success: true });
    expect(brokerCalls.capturedBrowsers).toEqual(['msedge.exe']);
  });

  it('should refuse a browser the companion cannot capture, and ask for nothing', async () => {
    runIn('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/129.0.0.0 Safari/537.36 Vivaldi/6.9');

    expect(await cast(['RINCON_KITCHEN'])).toMatchObject({
      success: false,
      error: 'error_browser_unsupported',
    });
    expect(brokerCalls.capturedBrowsers).toEqual([]);
    expect(brokerCalls.startedCapture).toEqual([]);
  });
});

describe('handleStartCast with low delay', () => {
  const castLowDelay = () => cast(['RINCON_KITCHEN'], undefined, true);
  const audio = { headStartMs: 500, headStartFixed: false, speakerMonitor: true };

  beforeEach(() => {
    companion(true);
    brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: true });
  });

  it('should go by what was chosen beside Cast, whatever is stored by then', async () => {
    setCompanionAudio({ ...audio, lowDelay: true });
    for (const lowDelay of [true, false]) {
      await saveExtensionSettings({ lowDelay: !lowDelay, lowDelayChosen: !lowDelay });
      expect(await cast(['RINCON_KITCHEN'], undefined, lowDelay)).toMatchObject({ success: true });
      const { encoderConfig } = getSession(1)!;
      expect(encoderConfig.lowDelay).toBe(lowDelay || undefined);
      clearAllSessions();
    }
  });

  it('should ask for it unless the companion has said it cannot', async () => {
    for (const [connected, companionAudio, asks] of [
      [true, { ...audio, lowDelay: true }, true],
      [true, { ...audio, lowDelay: false }, false],
      // One from before low delay
      [true, null, false],
      // Not heard from yet
      [false, null, true],
    ] as const) {
      setConnected(connected);
      setCompanionAudio(companionAudio);
      expect(await castLowDelay()).toMatchObject({ success: true });
      const { encoderConfig } = getSession(1)!;
      expect([connected, companionAudio, encoderConfig.lowDelay]).toEqual([
        connected,
        companionAudio,
        asks || undefined,
      ]);
      clearAllSessions();
    }
  });

  it('should remember what the companion gave when it is only heard once the cast starts', async () => {
    for (const [companionAudio, gives] of [
      [{ ...audio, lowDelay: true }, true],
      [{ ...audio, lowDelay: false }, false],
      [null, false],
    ] as const) {
      setConnected(false);
      brokerReplies.playbackResult = (speakerIp) => {
        setConnected(true);
        setCompanionAudio(companionAudio);
        return { speakerIp, success: true };
      };
      expect(await castLowDelay()).toMatchObject({ success: true });
      expect([companionAudio, getSession(1)!.encoderConfig.lowDelay]).toEqual([
        companionAudio,
        gives || undefined,
      ]);
      clearAllSessions();
    }
  });
});

describe('handleStartCast and the companion it goes through', () => {
  beforeEach(() => companion(true));

  it('should keep the known address when the companion does not answer', async () => {
    globalThis.fetch = (async () => {
      throw new TypeError('Failed to fetch');
    }) as unknown as typeof fetch;

    expect(await cast(['RINCON_STUDY'])).toMatchObject({ success: false });
    expect(getConnectionState().desktopAppUrl).toBe(APP_URL);
  });

  it('should control the rooms through the companion that plays the cast', async () => {
    const other = 'http://localhost:49401';
    globalThis.fetch = (async (input: string) => {
      if (!input.startsWith(other)) throw new TypeError('Failed to fetch');
      return new Response(JSON.stringify({ service: 'thaumic-cast', regroup: true }));
    }) as unknown as typeof fetch;
    brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: true });

    expect(await cast(['RINCON_STUDY'])).toMatchObject({ success: true });
    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49401/ws']);
  });
});
