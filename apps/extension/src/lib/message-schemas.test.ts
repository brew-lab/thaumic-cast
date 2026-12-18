import { describe, expect, it } from 'bun:test';

import {
  CaptureDelayMessageSchema,
  CastAutoStoppedMessageSchema,
  ExtensionResponseSchema,
  NetworkEventMessageSchema,
  PLAYBACK_TIMEOUT_MS,
  playbackTimeoutMs,
  RawMediaStateSchema,
  REGROUP_PLAYBACK_TIMEOUT_MS,
  SpeakerIpSchema,
  SpeakerRemovedMessageSchema,
  StartCastMessageSchema,
  StartPlaybackMessageSchema,
  StopCastMessageSchema,
  TabIdSchema,
  TopologyEventMessageSchema,
  VideoSyncHookStatusMessageSchema,
  VideoSyncLeadMessageSchema,
  SetVideoSyncTrimMessageSchema,
  VideoSyncRearmMessageSchema,
  VideoSyncStateChangedMessageSchema,
  VolumeSchema,
  WsConnectedMessageSchema,
  WsStateChangedMessageSchema,
} from './message-schemas';

const KITCHEN_ROOM = 'RINCON_000E58A0B1C2D01400';
const SPEAKER = '192.168.1.10';

describe('primitive schemas', () => {
  it('should only accept dotted-quad speaker addresses', () => {
    expect(SpeakerIpSchema.safeParse(SPEAKER).success).toBe(true);
    expect(SpeakerIpSchema.safeParse('sonos.local').success).toBe(false);
    expect(SpeakerIpSchema.safeParse('fe80::1').success).toBe(false);
    // Digits and dots alone are not enough: it has to be four octets.
    expect(SpeakerIpSchema.safeParse('1.2.3').success).toBe(false);
    expect(SpeakerIpSchema.safeParse('1.2.3.4.5').success).toBe(false);
    expect(SpeakerIpSchema.safeParse('1..2.3.4').success).toBe(false);
  });

  it('should only accept positive integer tab ids', () => {
    expect(TabIdSchema.safeParse(1).success).toBe(true);
    expect(TabIdSchema.safeParse(0).success).toBe(false);
    expect(TabIdSchema.safeParse(1.5).success).toBe(false);
  });

  it('should keep volume to whole numbers between 0 and 100', () => {
    expect(VolumeSchema.safeParse(0).success).toBe(true);
    expect(VolumeSchema.safeParse(100).success).toBe(true);
    expect(VolumeSchema.safeParse(101).success).toBe(false);
    expect(VolumeSchema.safeParse(-1).success).toBe(false);
    expect(VolumeSchema.safeParse(33.3).success).toBe(false);
  });
});

describe('StartCastMessageSchema', () => {
  it('should carry the chosen rooms, and refuse an empty room id', () => {
    const message = (roomIds: string[]) => ({ type: 'START_CAST', payload: { roomIds } });

    expect(StartCastMessageSchema.safeParse(message([KITCHEN_ROOM])).success).toBe(true);
    // An empty choice reaches the background, which says no room is chosen.
    expect(StartCastMessageSchema.safeParse(message([])).success).toBe(true);
    expect(StartCastMessageSchema.safeParse(message([''])).success).toBe(false);
    expect(StartCastMessageSchema.safeParse({ type: 'START_CAST', payload: {} }).success).toBe(
      false,
    );
  });

  it('should let the background choose the encoder when none is given', () => {
    const parsed = StartCastMessageSchema.parse({
      type: 'START_CAST',
      payload: { roomIds: [KITCHEN_ROOM] },
    });

    expect(parsed.payload.encoderConfig).toBeUndefined();
  });

  it('should accept hand-set start levels from 0 to 100 keyed by room', () => {
    const message = (startLevels: unknown) => ({
      type: 'START_CAST',
      payload: { roomIds: [KITCHEN_ROOM], startLevels },
    });

    expect(StartCastMessageSchema.safeParse(message({ [KITCHEN_ROOM]: 45 })).success).toBe(true);
    expect(StartCastMessageSchema.safeParse(message({ [KITCHEN_ROOM]: 101 })).success).toBe(false);
    expect(StartCastMessageSchema.safeParse(message({ [KITCHEN_ROOM]: 2.5 })).success).toBe(false);
  });
});

describe('StopCastMessageSchema', () => {
  it('should accept a bare stop as well as a tab-specific stop', () => {
    expect(StopCastMessageSchema.safeParse({ type: 'STOP_CAST' }).success).toBe(true);
    expect(StopCastMessageSchema.safeParse({ type: 'STOP_CAST', payload: {} }).success).toBe(true);
    expect(
      StopCastMessageSchema.safeParse({ type: 'STOP_CAST', payload: { tabId: 4 } }).success,
    ).toBe(true);
  });
});

describe('StartPlaybackMessageSchema', () => {
  it('should default sync and video sync flags to off', () => {
    const parsed = StartPlaybackMessageSchema.parse({
      type: 'START_PLAYBACK',
      payload: { tabId: 4, speakerIps: [SPEAKER] },
    });

    expect(parsed.payload.syncSpeakers).toBe(false);
    expect(parsed.payload.videoSyncEnabled).toBe(false);
    expect(parsed.payload.startVolume).toBeUndefined();
  });

  it('should carry the rooms for a companion that regroups, and leave them out otherwise', () => {
    const parsed = StartPlaybackMessageSchema.parse({
      type: 'START_PLAYBACK',
      payload: { tabId: 4, speakerIps: [SPEAKER], rooms: ['RINCON_KITCHEN'] },
    });
    expect(parsed.payload.rooms).toEqual(['RINCON_KITCHEN']);
    expect(
      StartPlaybackMessageSchema.parse({
        type: 'START_PLAYBACK',
        payload: { tabId: 4, speakerIps: [SPEAKER] },
      }).payload.rooms,
    ).toBeUndefined();
    expect(
      StartPlaybackMessageSchema.safeParse({
        type: 'START_PLAYBACK',
        payload: { tabId: 4, speakerIps: [SPEAKER], rooms: [''] },
      }).success,
    ).toBe(false);
  });

  it('should carry a start volume to the offscreen document', () => {
    const parsed = StartPlaybackMessageSchema.parse({
      type: 'START_PLAYBACK',
      payload: {
        tabId: 4,
        speakerIps: [SPEAKER],
        startVolume: { limit: 30, rooms: { RINCON_KITCHEN: 45 } },
      },
    });

    expect(parsed.payload.startVolume).toEqual({ limit: 30, rooms: { RINCON_KITCHEN: 45 } });
  });
});

describe('removal reasons', () => {
  it('should accept cast-level reasons only on CAST_AUTO_STOPPED', () => {
    const autoStopped = (reason: string) => ({
      type: 'CAST_AUTO_STOPPED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason,
    });
    const removed = (reason: string) => ({
      type: 'SPEAKER_REMOVED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason,
    });

    expect(CastAutoStoppedMessageSchema.safeParse(autoStopped('stream_ended')).success).toBe(true);
    expect(CastAutoStoppedMessageSchema.safeParse(autoStopped('device_disconnected')).success).toBe(
      true,
    );
    expect(SpeakerRemovedMessageSchema.safeParse(removed('stream_ended')).success).toBe(false);
  });

  it('should accept speaker_taken_over on both removal messages', () => {
    const autoStopped = {
      type: 'CAST_AUTO_STOPPED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'speaker_taken_over',
    };
    const removed = {
      type: 'SPEAKER_REMOVED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'speaker_taken_over',
    };

    expect(CastAutoStoppedMessageSchema.safeParse(autoStopped).success).toBe(true);
    expect(SpeakerRemovedMessageSchema.safeParse(removed).success).toBe(true);
  });

  it('should accept continuation_failed on both removal messages', () => {
    const autoStopped = {
      type: 'CAST_AUTO_STOPPED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'continuation_failed',
    };
    const removed = {
      type: 'SPEAKER_REMOVED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'continuation_failed',
    };

    expect(CastAutoStoppedMessageSchema.safeParse(autoStopped).success).toBe(true);
    expect(SpeakerRemovedMessageSchema.safeParse(removed).success).toBe(true);
  });

  it('should accept speaker_lost on both removal messages', () => {
    const autoStopped = {
      type: 'CAST_AUTO_STOPPED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'speaker_lost',
    };
    const removed = {
      type: 'SPEAKER_REMOVED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'speaker_lost',
    };

    expect(CastAutoStoppedMessageSchema.safeParse(autoStopped).success).toBe(true);
    expect(SpeakerRemovedMessageSchema.safeParse(removed).success).toBe(true);
  });

  it('should accept network_lost on both removal messages', () => {
    const autoStopped = {
      type: 'CAST_AUTO_STOPPED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'network_lost',
    };
    const removed = {
      type: 'SPEAKER_REMOVED',
      tabId: 4,
      speakerIp: SPEAKER,
      reason: 'network_lost',
    };

    expect(CastAutoStoppedMessageSchema.safeParse(autoStopped).success).toBe(true);
    expect(SpeakerRemovedMessageSchema.safeParse(removed).success).toBe(true);
  });

  it('should reject a reason neither message knows', () => {
    const removed = { type: 'SPEAKER_REMOVED', tabId: 4, speakerIp: SPEAKER, reason: 'gremlins' };

    expect(SpeakerRemovedMessageSchema.safeParse(removed).success).toBe(false);
  });
});

describe('WsStateChangedMessageSchema', () => {
  it('should accept a snapshot from a companion that predates sessions', () => {
    const message = {
      type: 'WS_STATE_CHANGED',
      state: { groups: [], transportStates: {}, groupVolumes: {}, groupMutes: {} },
    };

    const parsed = WsStateChangedMessageSchema.parse(message);
    expect(parsed.state.sessions).toBeUndefined();
    expect(parsed.state.groupVolumeFixed).toEqual({});
  });
});

describe('RawMediaStateSchema', () => {
  it('should default the MediaSession fields a page never set', () => {
    expect(RawMediaStateSchema.parse({ title: 'Song' })).toEqual({
      title: 'Song',
      supportedActions: [],
      playbackState: 'none',
    });
  });

  it('should reject an action the MediaSession API does not define', () => {
    expect(RawMediaStateSchema.safeParse({ supportedActions: ['rewind'] }).success).toBe(false);
  });
});

describe('NetworkEventMessageSchema', () => {
  const message = (payload: Record<string, unknown>) => ({
    type: 'NETWORK_EVENT',
    payload: { category: 'network', timestamp: 1, ...payload },
  });
  it('should accept healthChanged as before', () => {
    const parsed = NetworkEventMessageSchema.parse(
      message({ type: 'healthChanged', health: 'degraded', reason: 'vpn' }),
    );

    expect(parsed.payload).toMatchObject({ type: 'healthChanged', health: 'degraded' });
  });

  it('should tag the retired speakerLinkQuality event as unrecognized', () => {
    // An older companion still sends it; it must not fail validation.
    const parsed = NetworkEventMessageSchema.parse(
      message({ type: 'speakerLinkQuality', speakerIp: SPEAKER, quality: 'poor' }),
    );

    expect(parsed.payload).toEqual({ type: 'unrecognized', eventType: 'speakerLinkQuality' });
  });

  it('should accept speakerHealth with the protocol fields', () => {
    const parsed = NetworkEventMessageSchema.parse(
      message({
        type: 'speakerHealth',
        streamId: 'stream-1',
        speakerIp: SPEAKER,
        epochId: 2,
        state: 'low',
        reserveMs: 310,
        reserveP10Ms: 180,
        reserveAcked: true,
        targetMs: 520,
      }),
    );

    expect(parsed.payload).toMatchObject({
      type: 'speakerHealth',
      speakerIp: SPEAKER,
      state: 'low',
      reserveP10Ms: 180,
    });
  });

  it('should carry the companion notice on speakerHealth', () => {
    const notice = {
      kind: 'head_start_ran_out',
      noticeId: 4,
      stallMs: 620,
      leftMs: -120,
      headStartMs: 500,
      suggestedHeadStartMs: 750,
      restartHelps: false,
    };
    const parsed = NetworkEventMessageSchema.parse(
      message({
        type: 'speakerHealth',
        streamId: 'stream-1',
        speakerIp: SPEAKER,
        epochId: 2,
        state: 'low',
        reserveAcked: true,
        headStartMs: 500,
        floorMs: 150,
        notice,
      }),
    );

    expect(parsed.payload).toMatchObject({ type: 'speakerHealth', floorMs: 150, notice });
  });

  it('should reject a speakerHealth event with an unknown state', () => {
    expect(
      NetworkEventMessageSchema.safeParse(
        message({
          type: 'speakerHealth',
          streamId: 'stream-1',
          speakerIp: SPEAKER,
          epochId: 2,
          state: 'empty',
          reserveAcked: false,
        }),
      ).success,
    ).toBe(false);
  });

  it('should tag an unknown event type as unrecognized instead of failing', () => {
    const parsed = NetworkEventMessageSchema.parse(message({ type: 'somethingNewer', extra: 1 }));

    expect(parsed.payload).toEqual({ type: 'unrecognized', eventType: 'somethingNewer' });
  });
});

describe('TopologyEventMessageSchema', () => {
  it('should accept a groupsDiscovered event', () => {
    const parsed = TopologyEventMessageSchema.parse({
      type: 'TOPOLOGY_EVENT',
      payload: { type: 'groupsDiscovered', groups: [], timestamp: 1 },
    });

    expect(parsed.payload).toEqual({ type: 'groupsDiscovered', groups: [], timestamp: 1 });
  });

  it('should tag a memberChanged event as unrecognized instead of failing', () => {
    const parsed = TopologyEventMessageSchema.parse({
      type: 'TOPOLOGY_EVENT',
      payload: {
        type: 'memberChanged',
        change: { kind: 'satelliteMissing', primaryUuid: 'RINCON_A', uuid: 'RINCON_B', role: 'LR' },
        timestamp: 1,
      },
    });

    expect(parsed.payload).toEqual({ type: 'unrecognized', eventType: 'memberChanged' });
  });

  it('should reject a malformed groupsDiscovered event', () => {
    expect(
      TopologyEventMessageSchema.safeParse({
        type: 'TOPOLOGY_EVENT',
        payload: { type: 'groupsDiscovered', timestamp: 1 },
      }).success,
    ).toBe(false);
  });
});

describe('WsConnectedMessageSchema', () => {
  const base = {
    type: 'WS_CONNECTED',
    state: { groups: [], transportStates: {}, groupVolumes: {}, groupMutes: {} },
    appVersion: '1.0.0',
    protocolVersion: '0.5.0',
  };

  it('should accept the companion audio settings, null, or their absence', () => {
    const companionAudio = { headStartMs: 250, headStartFixed: false, speakerMonitor: true };

    expect(WsConnectedMessageSchema.parse({ ...base, companionAudio }).companionAudio).toEqual(
      companionAudio,
    );
    expect(WsConnectedMessageSchema.parse({ ...base, companionAudio: null }).companionAudio).toBe(
      null,
    );
    expect(WsConnectedMessageSchema.parse(base).companionAudio).toBeUndefined();
  });
});

describe('ExtensionResponseSchema', () => {
  it('should carry the values an error key needs beside the key', () => {
    const parsed = ExtensionResponseSchema.parse({
      success: false,
      error: 'error_max_sessions',
      errorParams: { max: 10, where: 'offscreen' },
    });
    expect(parsed.errorParams).toEqual({ max: 10, where: 'offscreen' });
  });

  it('should accept a response with no values, as every older sender gives', () => {
    expect(ExtensionResponseSchema.parse({ success: false, error: 'error_cast_failed' })).toEqual({
      success: false,
      error: 'error_cast_failed',
    });
  });

  it('should reject values that are neither text nor a number', () => {
    const result = ExtensionResponseSchema.safeParse({
      success: false,
      error: 'error_max_sessions',
      errorParams: { max: { nested: true } },
    });
    expect(result.success).toBe(false);
  });
});

describe('video sync lead and hook status', () => {
  it('should accept a lead within 0..6000 ms and nothing extra', () => {
    const lead = { type: 'VIDEO_SYNC_LEAD', enabled: true, leadMs: 900 };
    expect(VideoSyncLeadMessageSchema.safeParse(lead).success).toBe(true);
    expect(VideoSyncLeadMessageSchema.safeParse({ ...lead, rearm: true }).success).toBe(true);
    expect(VideoSyncLeadMessageSchema.safeParse({ ...lead, leadMs: 6001 }).success).toBe(false);
    expect(VideoSyncLeadMessageSchema.safeParse({ ...lead, leadMs: -1 }).success).toBe(false);
    expect(VideoSyncLeadMessageSchema.safeParse({ ...lead, tabId: 4 }).success).toBe(false);
  });

  it('should accept only the states and reasons the hook knows', () => {
    const msg = (status: Record<string, unknown>) => ({ type: 'VIDEO_SYNC_HOOK_STATUS', status });
    const ok = { state: 'unavailable', reason: 'muxed', appliedLeadMs: 0, playing: true };
    expect(VideoSyncHookStatusMessageSchema.safeParse(msg(ok)).success).toBe(true);
    expect(VideoSyncHookStatusMessageSchema.safeParse(msg({ ...ok, state: 'great' })).success).toBe(
      false,
    );
    expect(
      VideoSyncHookStatusMessageSchema.safeParse(msg({ ...ok, reason: 'because' })).success,
    ).toBe(false);
    expect(VideoSyncHookStatusMessageSchema.safeParse(msg({ ...ok, url: 'x' })).success).toBe(
      false,
    );
  });
});

describe('video sync controls and status', () => {
  it('should accept a trim on the slider range only', () => {
    const msg = (trimMs: number) => ({
      type: 'SET_VIDEO_SYNC_TRIM',
      payload: { tabId: 3, trimMs },
    });
    expect(SetVideoSyncTrimMessageSchema.safeParse(msg(-500)).success).toBe(true);
    expect(SetVideoSyncTrimMessageSchema.safeParse(msg(500)).success).toBe(true);
    expect(SetVideoSyncTrimMessageSchema.safeParse(msg(510)).success).toBe(false);
    expect(SetVideoSyncTrimMessageSchema.safeParse(msg(12.5)).success).toBe(false);
  });

  it('should accept a rearm for a tab', () => {
    expect(
      VideoSyncRearmMessageSchema.safeParse({ type: 'VIDEO_SYNC_REARM', payload: { tabId: 3 } })
        .success,
    ).toBe(true);
  });

  it('should carry the status with its tab', () => {
    const status = {
      enabled: true,
      state: 'unavailable',
      reason: 'reload',
      speakerIp: SPEAKER,
      speakerName: 'Kitchen',
      trimMs: 20,
    };
    const msg = { type: 'VIDEO_SYNC_STATE_CHANGED', tabId: 3, status };
    expect(VideoSyncStateChangedMessageSchema.safeParse(msg).success).toBe(true);
    expect(
      VideoSyncStateChangedMessageSchema.safeParse({
        ...msg,
        status: { ...status, state: 'locked' },
      }).success,
    ).toBe(false);
    expect(
      VideoSyncStateChangedMessageSchema.safeParse({
        ...msg,
        status: { ...status, reason: 'because' },
      }).success,
    ).toBe(false);
  });

  it('should accept a capture delay in range', () => {
    const msg = (ms: number) => ({ type: 'CAPTURE_DELAY', tabId: 3, ms });
    expect(CaptureDelayMessageSchema.safeParse(msg(25)).success).toBe(true);
    expect(CaptureDelayMessageSchema.safeParse(msg(-1)).success).toBe(false);
    expect(CaptureDelayMessageSchema.safeParse(msg(Number.POSITIVE_INFINITY)).success).toBe(false);
  });
});

describe('playbackTimeoutMs', () => {
  it('should give a call that regroups rooms longer than a plain start', () => {
    expect(playbackTimeoutMs({})).toBe(PLAYBACK_TIMEOUT_MS);
    expect(playbackTimeoutMs({ rooms: ['RINCON_A'] })).toBe(REGROUP_PLAYBACK_TIMEOUT_MS);
    expect(REGROUP_PLAYBACK_TIMEOUT_MS).toBeGreaterThan(PLAYBACK_TIMEOUT_MS);
  });
});
