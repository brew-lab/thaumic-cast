import { afterEach, beforeEach, describe, expect, it, spyOn } from 'bun:test';
import {
  createEmptySonosState,
  createEncoderConfig,
  TRANSPORT_SETTLE_MS,
  type BroadcastEvent,
  type PlaybackSession,
  type SonosStateSnapshot,
} from '@thaumic-cast/protocol';

import type { BackgroundToPopupMessage, WsConnectedMessage } from '../lib/messages';
import { resetChromeStub, tabMessages } from '../test-support/chrome-stub';
import { installFakeClock, type FakeClock } from '../test-support/fake-clock';
// The offscreen broker is mocked process-wide by the test preload; see
// test-support/offscreen-broker-mock.ts.
import {
  brokerCalls as broker,
  brokerReplies,
  resetBrokerCalls,
} from '../test-support/offscreen-broker-mock';
import { notificationService } from './notification-service';
import { clearConnectionState, setDesktopApp } from './connection-state';
import { offscreenBroker } from './offscreen-broker';
import {
  addToSession,
  clearAllSessions,
  getSession,
  hasSession,
  registerSession,
  removeSession,
} from './session-manager';
import {
  endCast,
  handleSonosEvent,
  onSourcePlaybackStarted,
  START_GRACE_MS,
  stopCastForTab,
  stopCastOrThrow,
} from './sonos-event-handlers';
import { resetVideoSyncService } from './video-sync/service';
import { getSonosState, setSonosState, updateTransportState } from './sonos-state';
import { endAllCasts, handleWsConnected } from './handlers/connection';

const ENCODER = createEncoderConfig({ codec: 'pcm' });
const NOW = 1_700_000_000_000;

/**
 * What a speaker says itself does not remove it within two seconds of an earlier
 * removal, so every test that removes a speaker gets addresses nobody else used.
 */
let ipCounter = 0;
function freshIp(): string {
  ipCounter += 1;
  return `10.1.${Math.floor(ipCounter / 256)}.${ipCounter % 256}`;
}

function streamEvent(fields: Record<string, unknown>): BroadcastEvent {
  return { category: 'stream', timestamp: NOW, ...fields } as unknown as BroadcastEvent;
}

function sonosEvent(fields: Record<string, unknown>): BroadcastEvent {
  return { category: 'sonos', timestamp: NOW, ...fields } as unknown as BroadcastEvent;
}

/** What a cast of {@link registerOwnCast} calls a speaker. */
const nameOf = (speakerIp: string): string => `Speaker ${speakerIp}`;

function registerOwnCast(tabId: number, streamId: string, speakerIps: string[]): void {
  // Distinct arrays: the session manager splices speakers and names in place.
  registerSession(tabId, streamId, speakerIps, speakerIps.map(nameOf), ENCODER, false, 'tab');
}

let clock: FakeClock;

/** Lets `ms` pass: by default, the start of every cast there is. */
function later(ms = START_GRACE_MS): Promise<void> {
  return clock.advance(ms);
}

/** Lets a transport state hold until it counts. */
const pastSettling = (): Promise<void> => later(TRANSPORT_SETTLE_MS);

const notifications: BackgroundToPopupMessage[] = [];
let unsubscribe = (): void => {};

beforeEach(() => {
  clock = installFakeClock();
  resetChromeStub();
  clearAllSessions();
  setSonosState(createEmptySonosState());
  resetBrokerCalls();
  notifications.length = 0;
  unsubscribe = notificationService.subscribe((msg) => notifications.push(msg));
});

afterEach(() => {
  unsubscribe();
  resetVideoSyncService();
  // What a cast leaves behind waits on this test's clock, not on the next one's.
  clearAllSessions();
  clock.restore();
});

describe('stream events for other clients’ streams', () => {
  it('should record a remote session on playbackStarted and push the new state to the popup', async () => {
    const speakerIp = freshIp();

    await handleSonosEvent(
      streamEvent({ type: 'playbackStarted', streamId: 'alias-1', speakerIp, streamUrl: '' }),
    );

    expect(getSonosState().sessions).toEqual([
      { streamId: 'alias-1', speakerIp, streamUrl: '', redacted: true },
    ]);
    expect(notifications).toEqual([{ type: 'WS_STATE_CHANGED', state: getSonosState() }]);
  });

  it('should ignore playbackStarted for this client’s own stream', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({ type: 'playbackStarted', streamId: 'own-stream', speakerIp, streamUrl: '' }),
    );

    expect(getSonosState().sessions).toBeUndefined();
    expect(notifications).toEqual([]);
  });

  it('should add a room that joined this client’s cast in the Sonos app', async () => {
    const leader = freshIp();
    const added = freshIp();
    registerOwnCast(1, 'own-stream', [leader]);
    setSonosState({
      ...createEmptySonosState(),
      groups: [
        {
          id: 'RINCON_K:1',
          name: 'Kitchen + 1',
          coordinatorUuid: 'RINCON_K',
          coordinatorIp: leader,
          members: [
            { uuid: 'RINCON_K', ip: leader, zoneName: 'Kitchen', model: 'One' },
            { uuid: 'RINCON_O', ip: added, zoneName: 'Office', model: 'One' },
          ],
        },
      ],
    });
    const started = { type: 'playbackStarted', streamId: 'own-stream', streamUrl: '' };

    await handleSonosEvent(streamEvent({ ...started, speakerIp: added }));

    const session = getSession(1);
    expect(session?.speakerIps).toEqual([leader, added]);
    expect(session?.speakerNames[1]).toBe('Office');
    expect(session?.roomIds).toEqual(['RINCON_O']);
    expect(session?.roomTargets).toEqual({ RINCON_O: added });
    expect(getSonosState().sessions).toBeUndefined();

    await handleSonosEvent(streamEvent({ ...started, speakerIp: freshIp() }));
    expect(getSession(1)?.speakerIps).toEqual([leader, added]);
  });

  it('should resume the tab when the leader plays, with a room that follows it', async () => {
    const leader = freshIp();
    const follower = freshIp();
    registerOwnCast(21, 'own-stream', [leader, follower]);
    setSonosState({
      ...createEmptySonosState(),
      groups: [
        {
          id: 'RINCON_K:1',
          name: 'Kitchen + 1',
          coordinatorUuid: 'RINCON_K',
          coordinatorIp: leader,
          members: [
            { uuid: 'RINCON_K', ip: leader, zoneName: 'Kitchen', model: 'One' },
            { uuid: 'RINCON_O', ip: follower, zoneName: 'Office', model: 'One' },
          ],
        },
      ],
    });

    for (const state of ['PAUSED_PLAYBACK', 'Playing']) {
      await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp: leader, state }));
      await pastSettling();
    }

    expect(tabMessages.map(({ message }) => message)).toEqual([
      { type: 'CONTROL_MEDIA', action: 'pause' },
      { type: 'CONTROL_MEDIA', action: 'play' },
    ]);
  });

  it('should forget the speaker’s remote session on playbackStopped', async () => {
    const stopped = freshIp();
    const stillPlaying = freshIp();
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStarted',
        streamId: 'alias-1',
        speakerIp: stopped,
        streamUrl: '',
      }),
    );
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStarted',
        streamId: 'alias-1',
        speakerIp: stillPlaying,
        streamUrl: '',
      }),
    );
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({ type: 'playbackStopped', streamId: 'alias-1', speakerIp: stopped }),
    );

    expect(getSonosState().sessions?.map((s) => s.speakerIp)).toEqual([stillPlaying]);
    expect(notifications).toEqual([{ type: 'WS_STATE_CHANGED', state: getSonosState() }]);
  });

  it('should forget every speaker of an aliased stream when it ends', async () => {
    const first = freshIp();
    const second = freshIp();
    const other = freshIp();
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStarted',
        streamId: 'alias-1',
        speakerIp: first,
        streamUrl: '',
      }),
    );
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStarted',
        streamId: 'alias-1',
        speakerIp: second,
        streamUrl: '',
      }),
    );
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStarted',
        streamId: 'alias-2',
        speakerIp: other,
        streamUrl: '',
      }),
    );
    notifications.length = 0;

    await handleSonosEvent(streamEvent({ type: 'ended', streamId: 'alias-1' }));

    expect(getSonosState().sessions?.map((s) => s.speakerIp)).toEqual([other]);
    expect(notifications).toEqual([{ type: 'WS_STATE_CHANGED', state: getSonosState() }]);
    expect(broker.stoppedTabs).toEqual([]);
  });
});

describe('reconnecting the control socket', () => {
  /**
   * The companion's first message on a new connection.
   * @param state - The Sonos state in it
   */
  function connectWith(state: WsConnectedMessage['state']): void {
    handleWsConnected({
      type: 'WS_CONNECTED',
      state,
      appVersion: null,
      protocolVersion: null,
      networkHealth: 'ok',
      networkHealthReason: null,
    });
  }

  let leader = '';
  let office = '';
  beforeEach(() => {
    leader = freshIp();
    office = freshIp();
  });

  /** A Kitchen-led group with Office and Den in it, as the companion reports it. */
  function kitchenGroup(den = freshIp()): SonosStateSnapshot {
    return {
      ...createEmptySonosState(),
      groups: [
        {
          id: 'RINCON_K:1',
          name: 'Kitchen + 2',
          coordinatorUuid: 'RINCON_K',
          coordinatorIp: leader,
          members: [
            { uuid: 'RINCON_K', ip: leader, zoneName: 'Kitchen', model: 'One' },
            { uuid: 'RINCON_O', ip: office, zoneName: 'Office', model: 'One' },
            { uuid: 'RINCON_D', ip: den, zoneName: 'Den', model: 'One' },
          ],
        },
      ],
    };
  }

  function ownSession(speakerIp: string): PlaybackSession {
    return { streamId: 'own-stream', speakerIp, streamUrl: 'http://companion/stream/own-stream' };
  }

  /** Reconnects to a companion that holds the cast's stream on `speakerIps`. */
  function reconnect(...speakerIps: string[]): void {
    connectWith({ ...kitchenGroup(), sessions: speakerIps.map(ownSession) });
  }

  /** The room at `speakerIp` stops from the Sonos side and leaves the cast here. */
  async function leaveFromSonos(speakerIp: string): Promise<void> {
    await later();
    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Stopped' }));
    await pastSettling();
  }

  /** The companion stops the room at `speakerIp` and tells this client. */
  async function stopFromCompanion(speakerIp: string): Promise<void> {
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp,
        reason: 'user_removed',
      }),
    );
  }

  it('should add a room that joined the cast in the Sonos app while it was away', () => {
    const den = freshIp();
    registerOwnCast(1, 'own-stream', [leader]);

    connectWith({
      ...kitchenGroup(den),
      sessions: [
        ownSession(leader),
        ownSession(office),
        { streamId: 'own-stream', speakerIp: den, streamUrl: '', redacted: true },
      ],
    });

    const session = getSession(1);
    expect(session?.speakerIps).toEqual([leader, office]);
    expect(session?.speakerNames).toEqual([`Speaker ${leader}`, 'Office']);
    expect(session?.roomIds).toEqual(['RINCON_O']);
    expect(session?.roomTargets).toEqual({ RINCON_O: office });
  });

  it('should add every room that joined the cast while it was away', () => {
    const den = freshIp();
    registerOwnCast(1, 'own-stream', [leader]);

    connectWith({
      ...kitchenGroup(den),
      sessions: [ownSession(leader), ownSession(office), ownSession(den)],
    });

    const session = getSession(1);
    expect(session?.speakerIps).toEqual([leader, office, den]);
    expect(session?.roomTargets).toEqual({ RINCON_O: office, RINCON_D: den });
  });

  it('should not add back a room that left the cast but that the companion still lists', async () => {
    registerOwnCast(1, 'own-stream', [leader, office]);
    await leaveFromSonos(office);
    expect(getSession(1)?.speakerIps).toEqual([leader]);

    reconnect(leader, office);

    expect(getSession(1)?.speakerIps).toEqual([leader]);
  });

  it('should add a room that left, was let go while away, and then joined again', async () => {
    registerOwnCast(1, 'own-stream', [leader, office]);
    await leaveFromSonos(office);
    expect(getSession(1)?.speakerIps).toEqual([leader]);

    // The companion let Office go while the socket was down, so its snapshot lacks it.
    reconnect(leader);
    expect(getSession(1)?.speakerIps).toEqual([leader]);

    reconnect(leader, office);

    expect(getSession(1)?.speakerIps).toEqual([leader, office]);
  });

  it('should add a room that left and that the companion then stopped and rejoined', async () => {
    registerOwnCast(1, 'own-stream', [leader, office]);
    await leaveFromSonos(office);
    await stopFromCompanion(office);

    reconnect(leader, office);

    expect(getSession(1)?.speakerIps).toEqual([leader, office]);
  });

  it('should forget that a room left once it rejoins the cast live', async () => {
    registerOwnCast(1, 'own-stream', [leader, office]);
    await leaveFromSonos(office);
    reconnect(leader, office);
    expect(getSession(1)?.leftSpeakerIps).toEqual([office]);

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStarted',
        streamId: 'own-stream',
        speakerIp: office,
        streamUrl: '',
      }),
    );

    expect(getSession(1)?.speakerIps).toEqual([leader, office]);
    expect(getSession(1)?.leftSpeakerIps).toEqual([]);
  });

  it('should add a room the companion let go of and that then joined again', async () => {
    registerOwnCast(1, 'own-stream', [leader, office]);
    await stopFromCompanion(office);
    expect(getSession(1)?.speakerIps).toEqual([leader]);

    reconnect(leader, office);

    expect(getSession(1)?.speakerIps).toEqual([leader, office]);
  });
});

describe('stream events for this client’s own cast', () => {
  it('should drop a taken-over speaker from a multi-speaker cast and keep casting', async () => {
    const taken = freshIp();
    const kept = freshIp();
    registerOwnCast(1, 'own-stream', [taken, kept]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp: taken,
        reason: 'speaker_taken_over',
      }),
    );

    expect(getSession(1)?.speakerIps).toEqual([kept]);
    expect(broker.stoppedTabs).toEqual([]);
    expect(notifications).toContainEqual({
      type: 'SPEAKER_REMOVED',
      tabId: 1,
      streamId: 'own-stream',
      speakerIp: taken,
      name: nameOf(taken),
      reason: 'speaker_taken_over',
    });
  });

  it('should stop the cast when its only speaker is taken over', async () => {
    const taken = freshIp();
    registerOwnCast(1, 'own-stream', [taken]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp: taken,
        reason: 'speaker_taken_over',
      }),
    );

    expect(hasSession(1)).toBe(false);
    expect(broker.stoppedTabs).toEqual([1]);
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 1,
      speakerIp: taken,
      reason: 'speaker_taken_over',
      rooms: [nameOf(taken)],
      name: nameOf(taken),
    });
  });

  it('should stop the cast with its own reason when its speaker cannot continue', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp,
        reason: 'continuation_failed',
      }),
    );

    expect(hasSession(1)).toBe(false);
    expect(broker.stoppedTabs).toEqual([1]);
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 1,
      speakerIp,
      reason: 'continuation_failed',
      rooms: [nameOf(speakerIp)],
      name: nameOf(speakerIp),
    });
  });

  it('should stop the cast with its own reason when the companion lost its network', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp,
        reason: 'network_lost',
      }),
    );

    expect(hasSession(1)).toBe(false);
    expect(broker.stoppedTabs).toEqual([1]);
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 1,
      speakerIp,
      reason: 'network_lost',
      rooms: [nameOf(speakerIp)],
      name: nameOf(speakerIp),
    });
  });

  it('should end the cast with its own reason when the speaker never fetched the audio', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp,
        reason: 'never_fetched',
      }),
    );

    expect(getSession(1)).toBeUndefined();
    expect(notifications).toContainEqual(
      expect.objectContaining({ type: 'CAST_AUTO_STOPPED', reason: 'never_fetched' }),
    );
  });

  it('should keep the cast with its own reason when its lost leader is handed on', async () => {
    const lost = freshIp();
    const kept = freshIp();
    registerOwnCast(1, 'own-stream', [lost, kept]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp: lost,
        reason: 'speaker_lost',
      }),
    );

    expect(getSession(1)?.speakerIps).toEqual([kept]);
    expect(broker.stoppedTabs).toEqual([]);
    expect(notifications).toContainEqual({
      type: 'SPEAKER_REMOVED',
      tabId: 1,
      streamId: 'own-stream',
      speakerIp: lost,
      name: nameOf(lost),
      reason: 'speaker_lost',
    });
  });

  it('should degrade a reason this build does not know to playback_stopped', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp, freshIp()]);

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp,
        reason: 'solar_flare',
      }),
    );

    expect(notifications).toContainEqual({
      type: 'SPEAKER_REMOVED',
      tabId: 1,
      streamId: 'own-stream',
      speakerIp,
      name: nameOf(speakerIp),
      reason: 'playback_stopped',
    });
  });

  it('should ignore playbackStopped for a speaker the stream never played on', async () => {
    const casting = freshIp();
    registerOwnCast(1, 'own-stream', [casting]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({ type: 'playbackStopped', streamId: 'own-stream', speakerIp: freshIp() }),
    );

    expect(getSession(1)?.speakerIps).toEqual([casting]);
    expect(notifications).toEqual([]);
  });

  it('should stop the cast and report stream_ended when the companion ends the stream', async () => {
    const [first, second] = [freshIp(), freshIp()];
    registerOwnCast(3, 'own-stream', [first, second]);
    notifications.length = 0;

    await handleSonosEvent(streamEvent({ type: 'ended', streamId: 'own-stream' }));

    expect(hasSession(3)).toBe(false);
    expect(broker.stoppedTabs).toEqual([3]);
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 3,
      speakerIp: first,
      reason: 'stream_ended',
      rooms: [first, second].map(nameOf),
      name: nameOf(first),
    });
  });

  it('should tell the popup when a speaker could not be stopped', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    notifications.length = 0;

    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopFailed',
        streamId: 'own-stream',
        speakerIp,
        error: 'timeout',
      }),
    );

    expect(hasSession(1)).toBe(true);
    expect(notifications).toEqual([
      { type: 'SPEAKER_STOP_FAILED', tabId: 1, speakerIp, error: 'timeout' },
    ]);
  });

  it('should ignore playbackStopFailed for a stream it does not own', async () => {
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopFailed',
        streamId: 'alias-1',
        speakerIp: freshIp(),
        error: 'timeout',
      }),
    );

    expect(notifications).toEqual([]);
  });
});

describe('sonos events', () => {
  it('should apply group volume and the fixed flag and notify the popup', async () => {
    const speakerIp = freshIp();

    await handleSonosEvent(sonosEvent({ type: 'groupVolume', speakerIp, volume: 42, fixed: true }));

    expect(getSonosState().groupVolumes[speakerIp]).toBe(42);
    expect(getSonosState().groupVolumeFixed[speakerIp]).toBe(true);
    expect(notifications).toEqual([{ type: 'VOLUME_UPDATE', speakerIp, volume: 42, fixed: true }]);
  });

  it('should apply group mute and notify the popup', async () => {
    const speakerIp = freshIp();

    await handleSonosEvent(sonosEvent({ type: 'groupMute', speakerIp, muted: true }));

    expect(getSonosState().groupMutes[speakerIp]).toBe(true);
    expect(notifications).toEqual([{ type: 'MUTE_UPDATE', speakerIp, muted: true }]);
  });

  it('should replace the zone groups and push the whole state to the popup', async () => {
    const coordinatorIp = freshIp();
    const groups = [
      {
        id: 'g1',
        name: 'Kitchen',
        coordinatorUuid: 'RINCON_1',
        coordinatorIp,
        members: [{ uuid: 'RINCON_1', ip: coordinatorIp, zoneName: 'Kitchen' }],
      },
    ];

    await handleSonosEvent(sonosEvent({ type: 'zoneGroupsUpdated', groups }));

    expect(getSonosState().groups).toEqual(groups);
    expect(notifications).toEqual([{ type: 'WS_STATE_CHANGED', state: getSonosState() }]);
  });

  it('should keep an added room’s own level when the topology then shows it joined', async () => {
    // Kitchen casts; Office, alone at 60, is added. The companion reads Office's own level as
    // it joins (RenderingControl, marked own), before the topology shows Office no longer
    // leading its own group. The level must survive that topology update.
    const kitchen = freshIp();
    const office = freshIp();
    const member = (uuid: string, ip: string, zoneName: string) => ({ uuid, ip, zoneName });
    const alone = (uuid: string, ip: string, name: string) => ({
      id: `${uuid}:1`,
      name,
      coordinatorUuid: uuid,
      coordinatorIp: ip,
      members: [member(uuid, ip, name)],
    });
    await handleSonosEvent(
      sonosEvent({
        type: 'zoneGroupsUpdated',
        groups: [alone('RINCON_K', kitchen, 'Kitchen'), alone('RINCON_O', office, 'Office')],
      }),
    );
    await handleSonosEvent(sonosEvent({ type: 'groupVolume', speakerIp: office, volume: 60 }));
    await handleSonosEvent(sonosEvent({ type: 'groupMute', speakerIp: office, muted: true }));

    await handleSonosEvent(
      sonosEvent({ type: 'groupVolume', speakerIp: office, volume: 14, own: true }),
    );
    await handleSonosEvent(
      sonosEvent({ type: 'groupMute', speakerIp: office, muted: false, own: true }),
    );
    await handleSonosEvent(
      sonosEvent({
        type: 'zoneGroupsUpdated',
        groups: [
          {
            ...alone('RINCON_K', kitchen, 'Kitchen'),
            members: [member('RINCON_K', kitchen, 'Kitchen'), member('RINCON_O', office, 'Office')],
          },
        ],
      }),
    );

    expect(getSonosState().groupVolumes[office]).toBe(14);
    expect(getSonosState().groupMutes[office]).toBe(false);
  });

  it('should still drop a group’s level when its leader joins another group', async () => {
    const kitchen = freshIp();
    const patio = freshIp();
    const alone = (uuid: string, ip: string, name: string) => ({
      id: `${uuid}:1`,
      name,
      coordinatorUuid: uuid,
      coordinatorIp: ip,
      members: [{ uuid, ip, zoneName: name }],
    });
    await handleSonosEvent(
      sonosEvent({
        type: 'zoneGroupsUpdated',
        groups: [alone('RINCON_K', kitchen, 'Kitchen'), alone('RINCON_P', patio, 'Patio')],
      }),
    );
    // Patio's own level was followed once (an earlier cast), then its group's level came back.
    await handleSonosEvent(
      sonosEvent({ type: 'groupVolume', speakerIp: patio, volume: 30, own: true }),
    );
    await handleSonosEvent(sonosEvent({ type: 'groupVolume', speakerIp: patio, volume: 80 }));

    await handleSonosEvent(
      sonosEvent({
        type: 'zoneGroupsUpdated',
        groups: [
          {
            ...alone('RINCON_K', kitchen, 'Kitchen'),
            members: [
              { uuid: 'RINCON_K', ip: kitchen, zoneName: 'Kitchen' },
              { uuid: 'RINCON_P', ip: patio, zoneName: 'Patio' },
            ],
          },
        ],
      }),
    );

    expect(getSonosState().groupVolumes[patio]).toBeUndefined();
  });

  it('should count a transport state once it has held, and only the last one per speaker', async () => {
    const speakerIp = freshIp();

    await handleSonosEvent(
      sonosEvent({ type: 'transportState', speakerIp, state: 'Transitioning' }),
    );
    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Playing' }));
    expect(getSonosState().transportStates[speakerIp]).toBeUndefined();

    await pastSettling();

    expect(getSonosState().transportStates[speakerIp]).toBe('Playing');
    expect(notifications).toEqual([
      { type: 'TRANSPORT_STATE_UPDATE', speakerIp, state: 'Playing' },
    ]);
  });

  it('should drop a casting speaker whose source changed and say why', async () => {
    const changed = freshIp();
    const kept = freshIp();
    registerOwnCast(1, 'own-stream', [changed, kept]);
    notifications.length = 0;

    await handleSonosEvent(
      sonosEvent({ type: 'sourceChanged', speakerIp: changed, currentUri: 'x-sonosapi:spotify' }),
    );

    expect(getSession(1)?.speakerIps).toEqual([kept]);
    expect(broker.stoppedTabs).toEqual([]);
    expect(notifications).toContainEqual({
      type: 'SPEAKER_REMOVED',
      tabId: 1,
      streamId: 'own-stream',
      speakerIp: changed,
      name: nameOf(changed),
      reason: 'source_changed',
    });
  });

  it('should keep a new cast whose speaker reports Stopped before its first audio', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);

    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Stopped' }));
    await pastSettling();
    expect(hasSession(1)).toBe(true);

    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Playing' }));
    await later();
    await pastSettling();
    expect(hasSession(1)).toBe(true);
    expect(getSonosState().transportStates[speakerIp]).toBe('Playing');
  });

  it('should stop a new cast whose speaker is still Stopped once its start is over', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    await later(START_GRACE_MS - 800);

    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Stopped' }));
    await later(799);
    expect(hasSession(1)).toBe(true);

    await later(1);
    expect(hasSession(1)).toBe(false);
  });

  it('should keep a room just added to a cast that reports Stopped before its first audio', async () => {
    const leader = freshIp();
    const added = freshIp();
    registerOwnCast(1, 'own-stream', [leader]);
    await later();
    addToSession(1, [added], ['Office'], { ids: [], targets: {} });

    await handleSonosEvent(
      sonosEvent({ type: 'transportState', speakerIp: added, state: 'Stopped' }),
    );
    await pastSettling();

    expect(getSession(1)?.speakerIps).toEqual([leader, added]);
  });

  it('should stop the cast when its only speaker reports Stopped', async () => {
    const speakerIp = freshIp();
    registerOwnCast(1, 'own-stream', [speakerIp]);
    await later();
    notifications.length = 0;

    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Stopped' }));
    await pastSettling();

    expect(hasSession(1)).toBe(false);
    expect(broker.stoppedTabs).toEqual([1]);
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 1,
      speakerIp,
      reason: 'speaker_stopped',
      rooms: [nameOf(speakerIp)],
      name: nameOf(speakerIp),
    });
  });

  it('should keep the Stopped a removed speaker reported just before its playbackStopped', async () => {
    // Remove stops the room (a Stopped transport) and then ends its session
    // (playbackStopped) well before that state has held. The room is no
    // longer this cast's, so the picker reads its transport: a lost Stopped
    // leaves it Playing, and it reads as in use when nothing plays on it.
    const removed = freshIp();
    const kept = freshIp();
    registerOwnCast(1, 'own-stream', [removed, kept]);
    await handleSonosEvent(
      sonosEvent({ type: 'transportState', speakerIp: removed, state: 'Playing' }),
    );
    await pastSettling();
    notifications.length = 0;

    await handleSonosEvent(
      sonosEvent({ type: 'transportState', speakerIp: removed, state: 'Stopped' }),
    );
    await handleSonosEvent(
      streamEvent({
        type: 'playbackStopped',
        streamId: 'own-stream',
        speakerIp: removed,
        reason: 'user_removed',
      }),
    );
    await pastSettling();

    expect(getSession(1)?.speakerIps).toEqual([kept]);
    expect(getSonosState().transportStates[removed]).toBe('Stopped');
    expect(notifications).toContainEqual({
      type: 'TRANSPORT_STATE_UPDATE',
      speakerIp: removed,
      state: 'Stopped',
    });
  });

  describe('when a cast leaves a speaker', () => {
    /** Lets a speaker that plays a cast say so for long enough to count. */
    async function plays(speakerIp: string): Promise<void> {
      await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Playing' }));
      await pastSettling();
      expect(getSonosState().transportStates[speakerIp]).toBe('Playing');
      notifications.length = 0;
    }
    /** What the popup was told that `speakerIp` does, message by message. */
    const toldOf = (speakerIp: string): unknown[] =>
      notifications.flatMap((msg) =>
        msg.type === 'WS_STATE_CHANGED'
          ? [msg.state.transportStates[speakerIp]]
          : msg.type === 'TRANSPORT_STATE_UPDATE' && msg.speakerIp === speakerIp
            ? [msg.state]
            : [],
      );

    it('should forget that it played before the popup hears that the cast is gone', async () => {
      const speakerIp = freshIp();
      registerOwnCast(1, 'own-stream', [speakerIp]);
      await plays(speakerIp);

      await stopCastForTab(1);
      expect(notifications.map((msg) => msg.type)).toEqual([
        'WS_STATE_CHANGED',
        'ACTIVE_CASTS_CHANGED',
      ]);
      // The speaker says that it has stopped only a moment later, and that has to hold too.
      await later(TRANSPORT_SETTLE_MS - 1);
      await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state: 'Stopped' }));
      await pastSettling();

      expect(toldOf(speakerIp)).toEqual([undefined, 'Stopped']);
    });

    it('should count what it still plays once that has held', async () => {
      const speakerIp = freshIp();
      registerOwnCast(1, 'own-stream', [speakerIp]);
      await plays(speakerIp);

      await handleSonosEvent(
        sonosEvent({ type: 'sourceChanged', speakerIp, currentUri: 'x-sonosapi:spotify' }),
      );
      expect(getSonosState().transportStates[speakerIp]).toBeUndefined();
      await pastSettling();
      expect(getSonosState().transportStates[speakerIp]).toBe('Playing');
    });

    it('should do so when every cast ends at once', async () => {
      const speakerIp = freshIp();
      registerOwnCast(1, 'own-stream', [speakerIp]);
      await plays(speakerIp);

      await endAllCasts('offscreen_gone');
      expect(notifications.map((msg) => msg.type)).toEqual([
        'WS_STATE_CHANGED',
        'ACTIVE_CASTS_CHANGED',
        'CAST_AUTO_STOPPED',
      ]);
      await pastSettling();
      expect(toldOf(speakerIp)).toEqual([undefined, 'Playing']);
    });

    it('should keep what a speaker does that another cast has taken', async () => {
      const speakerIp = freshIp();
      registerOwnCast(1, 'own-stream', [speakerIp]);
      await plays(speakerIp);
      registerOwnCast(2, 'next-stream', [speakerIp]);

      await stopCastForTab(1);
      expect(getSonosState().transportStates[speakerIp]).toBe('Playing');
    });

    it('should believe the snapshot of a new connection over what is left of a cast', async () => {
      const connect = (transportStates: SonosStateSnapshot['transportStates']): void =>
        handleWsConnected({
          type: 'WS_CONNECTED',
          state: { ...createEmptySonosState(), transportStates },
          appType: null,
          appVersion: null,
          protocolVersion: null,
          networkHealth: 'ok',
          networkHealthReason: null,
        });
      const speakerIp = freshIp();
      connect({});
      registerOwnCast(1, 'own-stream', [speakerIp]);
      await plays(speakerIp);
      await stopCastForTab(1);

      connect({ [speakerIp]: 'Stopped' });
      await pastSettling();
      expect(getSonosState().transportStates[speakerIp]).toBe('Stopped');
    });

    it('should not act on what is left of one cast in the next', async () => {
      const speakerIp = freshIp();
      registerOwnCast(1, 'own-stream', [speakerIp]);
      await handleSonosEvent(
        sonosEvent({ type: 'transportState', speakerIp, state: 'PAUSED_PLAYBACK' }),
      );
      await pastSettling();
      await stopCastForTab(1);
      registerOwnCast(2, 'next-stream', [speakerIp]);
      tabMessages.length = 0;
      await pastSettling();

      expect(tabMessages).toEqual([]);
    });

    it("should do the same for the desktop app's cast, and not for another client's", async () => {
      const [app, other] = [freshIp(), freshIp()];
      const started = { type: 'playbackStarted', streamUrl: '' };
      await handleSonosEvent(
        streamEvent({ ...started, streamId: 'alias-1', speakerIp: app, app: 'Spotify' }),
      );
      await handleSonosEvent(streamEvent({ ...started, streamId: 'alias-2', speakerIp: other }));
      await plays(app);
      await plays(other);

      await handleSonosEvent(
        streamEvent({ type: 'playbackStopped', streamId: 'alias-1', speakerIp: app }),
      );
      // One message: the app's cast and its state go together.
      expect(notifications).toEqual([{ type: 'WS_STATE_CHANGED', state: getSonosState() }]);
      await handleSonosEvent(
        streamEvent({ type: 'playbackStopped', streamId: 'alias-2', speakerIp: other }),
      );

      // Both rooms read as something else playing: "Casting: Spotify" must not turn into that,
      // while the other room said it all along.
      expect(getSonosState().transportStates).toEqual({ [other]: 'Playing' });
    });
  });

  it('should ignore a second removal of the same speaker arriving within two seconds', async () => {
    // A speaker's stop reaches us twice (stream event, then the transport
    // notification). If the user has already recast to it in between, the
    // late duplicate must not tear the new cast down.
    const speakerIp = freshIp();
    registerOwnCast(1, 'old-stream', [speakerIp]);
    await handleSonosEvent(
      sonosEvent({ type: 'sourceChanged', speakerIp, currentUri: 'x-sonosapi:spotify' }),
    );
    expect(hasSession(1)).toBe(false);

    registerOwnCast(2, 'new-stream', [speakerIp]);
    notifications.length = 0;
    await handleSonosEvent(
      sonosEvent({ type: 'sourceChanged', speakerIp, currentUri: 'x-sonosapi:spotify' }),
    );

    expect(hasSession(2)).toBe(true);
    expect(broker.stoppedTabs).toEqual([1]);
    expect(notifications).toEqual([]);
  });

  describe('when a room leaves twice within two seconds', () => {
    /** The companion says that a room stopped playing a stream. */
    const stopped = (streamId: string, speakerIp: string): Promise<void> =>
      handleSonosEvent(
        streamEvent({ type: 'playbackStopped', streamId, speakerIp, reason: 'user_removed' }),
      );

    it('should take it out again once it is back in the cast', async () => {
      const back = freshIp();
      const kept = freshIp();
      registerOwnCast(1, 'own-stream', [back, kept]);
      await stopped('own-stream', back);
      await later(1000);
      addToSession(1, [back], ['Kitchen'], { ids: [], targets: {} });
      await stopped('own-stream', back);

      expect(getSession(1)?.speakerIps).toEqual([kept]);
    });

    it("should take it out of another tab's cast that it has moved to", async () => {
      const moved = freshIp();
      const kept = freshIp();
      registerOwnCast(1, 'old-stream', [moved, kept]);
      await stopped('old-stream', moved);
      registerOwnCast(2, 'new-stream', [moved, kept]);
      await stopped('new-stream', moved);

      expect(getSession(2)?.speakerIps).toEqual([kept]);
    });
  });
});

describe('latency events', () => {
  it('should turn measurements into a lead and send nothing raw to the tab or popup', async () => {
    const speakerIp = freshIp();
    registerSession(4, 'own-stream', [speakerIp], ['Kitchen'], ENCODER, false, 'tab', true);
    const event = {
      category: 'latency' as const,
      type: 'updated' as const,
      streamId: 'own-stream',
      speakerIp,
      epochId: 1,
      latencyMs: 150,
      jitterMs: 5,
      confidence: 0.9,
      timestamp: NOW,
    };
    notifications.length = 0;

    await handleSonosEvent(event);

    const types = tabMessages.map((m) => (m.message as { type: string }).type);
    expect(types.every((type) => type === 'VIDEO_SYNC_LEAD')).toBe(true);
    expect(
      notifications.every((msg) => msg.type === 'VIDEO_SYNC_STATE_CHANGED' && msg.tabId === 4),
    ).toBe(true);
  });

  it('should ignore latency events for streams it does not own', async () => {
    await handleSonosEvent({
      category: 'latency',
      type: 'stale',
      streamId: 'alias-1',
      speakerIp: freshIp(),
      epochId: 1,
      timestamp: NOW,
    });

    expect(tabMessages).toEqual([]);
    expect(notifications).toEqual([]);
  });
});

describe('stopCastForTab', () => {
  type TabsWithSend = { sendMessage: (tabId: number, message: unknown) => Promise<unknown> };
  const tabs = chrome.tabs as unknown as TabsWithSend;

  it('should take the lead off every frame before it stops the capture', async () => {
    const original = tabs.sendMessage;
    const stopsSeenAtLeadOff: number[] = [];
    tabs.sendMessage = async (tabId, message) => {
      tabMessages.push({ tabId, message });
      const m = message as { type: string; enabled?: boolean };
      if (m.type === 'VIDEO_SYNC_LEAD' && m.enabled === false) {
        stopsSeenAtLeadOff.push(broker.stoppedTabs.length);
      }
      return { paired: true, status: null };
    };
    try {
      registerSession(6, 'vs-stream', [freshIp()], ['Kitchen'], ENCODER, false, 'tab', true);
      await stopCastForTab(6);
    } finally {
      tabs.sendMessage = original;
    }
    expect(stopsSeenAtLeadOff).toEqual([0]);
    expect(broker.stoppedTabs).toEqual([6]);
    expect(hasSession(6)).toBe(false);
  });

  it('should send no lead for a cast without video sync', async () => {
    registerOwnCast(7, 'plain-stream', [freshIp()]);
    await stopCastForTab(7);
    expect(tabMessages).toEqual([]);
    expect(broker.stoppedTabs).toEqual([7]);
  });

  it('should forget the cast even when the offscreen document cannot stop it', async () => {
    brokerReplies.stopError = new Error('Offscreen message timed out');
    registerOwnCast(8, 'closed-tab-stream', [freshIp()]);
    await stopCastForTab(8);
    expect(hasSession(8)).toBe(false);
  });
});

describe('endCast', () => {
  it("should leave the tab's next cast alone when the page answers late", async () => {
    const tabs = chrome.tabs as unknown as { sendMessage: () => Promise<unknown> };
    const original = tabs.sendMessage;
    let answer = (): void => {};
    tabs.sendMessage = () =>
      new Promise((resolve) => {
        answer = () => resolve({ paired: true, status: null });
      });
    try {
      registerSession(13, 'over-stream', [freshIp()], ['Kitchen'], ENCODER, false, 'tab', true);
      await endCast(13, 'connection_lost');
      expect(broker.stoppedTabs).toEqual([13]);

      registerOwnCast(13, 'next-stream', [freshIp()]);
      answer();
      await later(0);
    } finally {
      tabs.sendMessage = original;
    }
    expect(broker.stoppedTabs).toEqual([13]);
    expect(getSession(13)?.streamId).toBe('next-stream');
  });

  it('should drop the cast and say so even when the offscreen document cannot stop it', async () => {
    brokerReplies.stopError = new Error('Offscreen message timed out');
    const speakerIp = freshIp();
    registerOwnCast(14, 'over-stream', [speakerIp]);
    await endCast(14, 'stream_ended');
    expect(hasSession(14)).toBe(false);
    expect(notifications).toContainEqual({
      type: 'CAST_AUTO_STOPPED',
      tabId: 14,
      speakerIp,
      reason: 'stream_ended',
      rooms: [nameOf(speakerIp)],
      name: nameOf(speakerIp),
    });
  });
});

describe('stopCastOrThrow', () => {
  it('should forget the cast once the offscreen document has stopped it', async () => {
    registerOwnCast(9, 'stopped-stream', [freshIp()]);
    await stopCastOrThrow(9);
    expect(broker.stoppedTabs).toEqual([9]);
    expect(hasSession(9)).toBe(false);
  });

  it('should keep the cast when the offscreen document cannot stop it', async () => {
    brokerReplies.stopError = new Error('Offscreen message timed out');
    registerOwnCast(10, 'still-playing-stream', [freshIp()]);
    await expect(stopCastOrThrow(10)).rejects.toThrow('Offscreen message timed out');
    expect(hasSession(10)).toBe(true);
  });

  it('should keep a kept cast from being discarded', async () => {
    const tabsApi = chrome.tabs as unknown as { update: (...args: unknown[]) => Promise<void> };
    const original = tabsApi.update;
    const updates: unknown[] = [];
    tabsApi.update = async (_tabId, change) => void updates.push(change);
    try {
      brokerReplies.stopError = new Error('Offscreen message timed out');
      registerSession(11, 'kept-stream', [freshIp()], ['Kitchen'], ENCODER, false, 'tab', false);
      await expect(stopCastOrThrow(11)).rejects.toThrow();
    } finally {
      tabsApi.update = original;
    }
    expect(updates).toEqual([{ autoDiscardable: true }, { autoDiscardable: false }]);
  });

  it("should leave the tab's next cast alone when the page answers late", async () => {
    const tabs = chrome.tabs as unknown as { sendMessage: () => Promise<unknown> };
    const original = tabs.sendMessage;
    let answer = (): void => {};
    tabs.sendMessage = () =>
      new Promise((resolve) => {
        answer = () => resolve({ paired: true, status: null });
      });
    try {
      registerSession(15, 'stopped-stream', [freshIp()], ['Kitchen'], ENCODER, false, 'tab', true);
      const stopping = stopCastOrThrow(15);
      await endCast(15, 'stream_ended');
      registerOwnCast(15, 'next-stream', [freshIp()]);
      expect(broker.stoppedTabs).toEqual([15]);

      answer();
      await stopping;
    } finally {
      tabs.sendMessage = original;
    }
    expect(broker.stoppedTabs).toEqual([15]);
    expect(getSession(15)?.streamId).toBe('next-stream');
  });

  for (const failure of [undefined, new Error('Offscreen message timed out')]) {
    const answer = failure ? 'fails to stop' : 'stops';
    it(`should leave the tab's next cast alone when the capture ${answer} late`, async () => {
      registerOwnCast(16, 'stopped-stream', [freshIp()]);
      spyOn(offscreenBroker, 'stopSession').mockImplementationOnce(async () => {
        removeSession(16);
        registerOwnCast(16, 'next-stream', [freshIp()]);
        if (failure) throw failure;
      });
      await stopCastOrThrow(16);
      expect(getSession(16)?.streamId).toBe('next-stream');
    });
  }

  it('should report no failure for a cast that ended while the stop was waiting', async () => {
    registerOwnCast(12, 'ended-stream', [freshIp()]);
    spyOn(offscreenBroker, 'stopSession').mockImplementationOnce(async () => {
      removeSession(12);
      throw new Error('Offscreen message timed out');
    });
    await stopCastOrThrow(12);
    expect(hasSession(12)).toBe(false);
  });
});

describe('the tab of a cast and its speakers', () => {
  let speakerIp: string;

  beforeEach(() => {
    speakerIp = freshIp();
    registerOwnCast(31, 'stream-tab', [speakerIp]);
    answers(true);
  });

  /** Has the next starts answer that the speaker plays, or that it does not. */
  function answers(success: boolean): void {
    brokerReplies.playbackResult = (ip) => ({ speakerIp: ip, success });
  }

  /** Lets the speaker report a state, and the state hold until it counts. */
  async function says(state: string): Promise<void> {
    await handleSonosEvent(sonosEvent({ type: 'transportState', speakerIp, state }));
    await pastSettling();
  }

  const told = (): unknown[] =>
    tabMessages.map(({ message }) => (message as { action?: string }).action);

  it('should start a tab that was cast while paused, once the speakers play', async () => {
    await says('Playing');
    expect(told()).toEqual(['play']);
  });

  it('should start a paused tab in its next cast, though it played as the last one stopped', async () => {
    await says('Playing');
    const stopped = stopCastOrThrow(31);
    await onSourcePlaybackStarted(31);
    await stopped;
    registerOwnCast(31, 'stream-next', [speakerIp]);
    await says('Playing');
    expect(told()).toEqual(['play', 'play']);
  });

  it('should leave the tab alone when it is paused again before the speakers play', async () => {
    await says('PAUSED_PLAYBACK');
    // Play in the tab, and its pause, both before the speaker plays again.
    await onSourcePlaybackStarted(31);
    await says('Playing');
    expect(told()).toEqual(['pause']);
  });

  it('should pause a tab that started by itself when the speakers pause again', async () => {
    await says('PAUSED_PLAYBACK');
    await onSourcePlaybackStarted(31);
    await says('PAUSED_PLAYBACK');
    expect(told()).toEqual(['pause', 'pause']);
  });

  it('should start the tab when the speakers play after they failed to start with it', async () => {
    await says('PAUSED_PLAYBACK');
    answers(false);
    await onSourcePlaybackStarted(31);
    await says('Playing');
    expect(told()).toEqual(['pause', 'play']);
  });

  it('should start the tab when the only speaker that failed to start with it plays', async () => {
    const playing = freshIp();
    addToSession(31, [playing], ['Patio'], { ids: [], targets: {} });
    updateTransportState(playing, 'Playing');
    await says('PAUSED_PLAYBACK');
    brokerReplies.playbackResult = (ip) => ({ speakerIp: ip, success: ip === playing });
    await onSourcePlaybackStarted(31);
    await says('Playing');
    expect(told()).toEqual(['pause', 'play']);
  });

  it('should pause the tab with speakers that play although their start was said to fail', async () => {
    await says('PAUSED_PLAYBACK');
    answers(false);
    brokerReplies.beforeAnswer = () => updateTransportState(speakerIp, 'Playing');
    await onSourcePlaybackStarted(31);
    await says('PAUSED_PLAYBACK');
    expect(told()).toEqual(['pause', 'pause']);
  });
});

describe('resuming a cast from the tab', () => {
  it('should ask the companion to resume without a start volume, so no volume changes', async () => {
    const speakerIp = freshIp();
    registerOwnCast(7, 'stream-resume', [speakerIp]);

    await onSourcePlaybackStarted(7);

    expect(broker.startedPlayback).toEqual([
      { tabId: 7, speakerIps: [speakerIp], startVolume: undefined },
    ]);
  });

  it('should name the rooms of a regrouped cast again, with no start volume', async () => {
    const [kitchen, patio] = [freshIp(), freshIp()];
    setDesktopApp('http://localhost:49400', 10, 'desktop', undefined, true);
    registerSession(
      8,
      'stream-rooms',
      [kitchen, patio],
      ['Kitchen', 'Patio'],
      ENCODER,
      true,
      'tab',
      false,
      {
        ids: ['RINCON_PATIO', 'RINCON_KITCHEN'],
        targets: { RINCON_PATIO: patio, RINCON_KITCHEN: kitchen },
      },
    );

    await onSourcePlaybackStarted(8);

    expect(broker.startedPlayback).toEqual([
      {
        tabId: 8,
        speakerIps: [patio, kitchen],
        rooms: ['RINCON_PATIO', 'RINCON_KITCHEN'],
        startVolume: undefined,
      },
    ]);
    clearConnectionState();
  });

  it('should resume a joined cast by its speakers when the companion cannot regroup', async () => {
    const [kitchen, patio] = [freshIp(), freshIp()];
    setDesktopApp('http://localhost:49400', 10, 'desktop', undefined, false);
    registerSession(
      9,
      'stream-old',
      [kitchen, patio],
      ['Kitchen', 'Patio'],
      ENCODER,
      true,
      'tab',
      false,
      {
        ids: ['RINCON_KITCHEN'],
        targets: { RINCON_KITCHEN: kitchen },
      },
    );

    await onSourcePlaybackStarted(9);

    expect(broker.startedPlayback).toEqual([
      { tabId: 9, speakerIps: [kitchen, patio], startVolume: undefined },
    ]);
    clearConnectionState();
  });
});
