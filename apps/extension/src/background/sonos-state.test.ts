import { beforeEach, describe, expect, it } from 'bun:test';
import {
  createEmptySonosState,
  type PlaybackSession,
  type ZoneGroup,
} from '@thaumic-cast/protocol';

import { persistenceManager } from './persistence-manager';
import {
  addRemoteSession,
  getSonosState,
  removeRemoteSessions,
  setSonosState,
  updateGroups,
  updateMute,
  updateTransportState,
  updateVolume,
  updateVolumeFixed,
} from './sonos-state';

const SPEAKER_A = '192.168.1.10';
const SPEAKER_B = '192.168.1.11';

function remote(speakerIp: string, streamId: string): PlaybackSession {
  return { streamId, speakerIp, streamUrl: '', redacted: true };
}

function own(speakerIp: string, streamId: string): PlaybackSession {
  return { streamId, speakerIp, streamUrl: `http://companion/stream/${streamId}` };
}

function group(id: string, coordinatorIp: string): ZoneGroup {
  return {
    id,
    name: id,
    coordinatorUuid: `RINCON_${id}`,
    coordinatorIp,
    members: [{ uuid: `RINCON_${id}`, ip: coordinatorIp, zoneName: id }],
  };
}

beforeEach(() => {
  setSonosState({
    ...createEmptySonosState(),
    groupVolumes: { [SPEAKER_A]: 20 },
    groupMutes: { [SPEAKER_A]: false },
    transportStates: { [SPEAKER_A]: 'Playing' },
  });
});

describe('addRemoteSession', () => {
  it('should keep the app when the companion names it, and no other', () => {
    expect(addRemoteSession('alias-1', SPEAKER_A, 'Spotify').sessions?.[0]?.app).toBe('Spotify');
    expect(addRemoteSession('alias-2', SPEAKER_A).sessions?.[0]?.app).toBeUndefined();
  });

  it('should record another client’s session as redacted with no stream URL', () => {
    addRemoteSession('alias-1', SPEAKER_A);

    expect(getSonosState().sessions).toEqual([remote(SPEAKER_A, 'alias-1')]);
  });

  it('should replace an existing remote entry for the same speaker', () => {
    addRemoteSession('alias-1', SPEAKER_A);
    addRemoteSession('alias-2', SPEAKER_A);

    expect(getSonosState().sessions).toEqual([remote(SPEAKER_A, 'alias-2')]);
  });

  it('should leave remote entries for other speakers alone', () => {
    addRemoteSession('alias-1', SPEAKER_A);
    addRemoteSession('alias-2', SPEAKER_B);

    expect(getSonosState().sessions).toEqual([
      remote(SPEAKER_A, 'alias-1'),
      remote(SPEAKER_B, 'alias-2'),
    ]);
  });
});

describe('removeRemoteSessions', () => {
  it('should drop the remote entry for that speaker only', () => {
    addRemoteSession('alias-1', SPEAKER_A);
    addRemoteSession('alias-2', SPEAKER_B);

    removeRemoteSessions(({ speakerIp }) => speakerIp === SPEAKER_A);

    expect(getSonosState().sessions).toEqual([remote(SPEAKER_B, 'alias-2')]);
  });

  it('should never remove this client’s own session on that speaker', () => {
    setSonosState({ ...getSonosState(), sessions: [own(SPEAKER_A, 'mine')] });

    removeRemoteSessions(({ speakerIp }) => speakerIp === SPEAKER_A);

    expect(getSonosState().sessions).toEqual([own(SPEAKER_A, 'mine')]);
  });

  it('should keep the same state object when nothing matched', () => {
    addRemoteSession('alias-1', SPEAKER_A);
    const before = getSonosState();

    removeRemoteSessions(({ speakerIp }) => speakerIp === SPEAKER_B);

    expect(getSonosState()).toBe(before);
  });

  it('should drop every speaker the aliased stream was playing on', () => {
    setSonosState({
      ...getSonosState(),
      sessions: [
        remote(SPEAKER_A, 'alias-1'),
        remote(SPEAKER_B, 'alias-1'),
        remote('10.0.0.3', 'alias-2'),
      ],
    });

    removeRemoteSessions(({ streamId }) => streamId === 'alias-1');

    expect(getSonosState().sessions).toEqual([remote('10.0.0.3', 'alias-2')]);
  });

  it('should never remove this client’s own session even when the ids collide', () => {
    setSonosState({
      ...getSonosState(),
      sessions: [own(SPEAKER_A, 'shared-id'), remote(SPEAKER_B, 'shared-id')],
    });

    removeRemoteSessions(({ streamId }) => streamId === 'shared-id');

    expect(getSonosState().sessions).toEqual([own(SPEAKER_A, 'shared-id')]);
  });
});

describe('field updates', () => {
  it('should replace the groups without touching the rest of the snapshot', () => {
    const before = getSonosState();
    const groups = [group('kitchen', SPEAKER_A)];

    const after = updateGroups(groups);

    expect(after).not.toBe(before);
    expect(after.groups).toEqual(groups);
    expect(before.groups).toEqual([]);
    expect(after.groupVolumes).toEqual(before.groupVolumes);
  });

  it('should drop the group level of a speaker that stopped leading a group', () => {
    // Patio (B) stood alone at 80, then joined Kitchen's (A) group in the Sonos app.
    updateGroups([group('kitchen', SPEAKER_A), group('patio', SPEAKER_B)]);
    updateVolume(SPEAKER_B, 80);
    updateMute(SPEAKER_B, true);

    const after = updateGroups([group('kitchen', SPEAKER_A)]);

    expect(after.groupVolumes).toEqual({ [SPEAKER_A]: 20 });
    expect(after.groupMutes).toEqual({ [SPEAKER_A]: false });
  });

  it('should keep a member’s own level, written while it was not leading a group', () => {
    updateGroups([group('kitchen', SPEAKER_A)]);
    updateVolume(SPEAKER_B, 35);

    const after = updateGroups([group('kitchen', SPEAKER_A)]);

    expect(after.groupVolumes).toEqual({ [SPEAKER_A]: 20, [SPEAKER_B]: 35 });
  });

  it('should set one speaker’s volume and keep the others', () => {
    const before = getSonosState();

    const after = updateVolume(SPEAKER_B, 55);

    expect(after.groupVolumes).toEqual({ [SPEAKER_A]: 20, [SPEAKER_B]: 55 });
    expect(before.groupVolumes).toEqual({ [SPEAKER_A]: 20 });
  });

  it('should set one speaker’s mute state and keep the others', () => {
    const before = getSonosState();

    const after = updateMute(SPEAKER_B, true);

    expect(after.groupMutes).toEqual({ [SPEAKER_A]: false, [SPEAKER_B]: true });
    expect(before.groupMutes).toEqual({ [SPEAKER_A]: false });
  });

  it('should set one speaker’s transport state and keep the others', () => {
    const before = getSonosState();

    const after = updateTransportState(SPEAKER_A, 'Stopped');

    expect(after.transportStates).toEqual({ [SPEAKER_A]: 'Stopped' });
    expect(before.transportStates).toEqual({ [SPEAKER_A]: 'Playing' });
  });

  it('should record fixed-volume speakers separately from their volume', () => {
    const after = updateVolumeFixed(SPEAKER_A, true);

    expect(after.groupVolumeFixed).toEqual({ [SPEAKER_A]: true });
    expect(after.groupVolumes).toEqual({ [SPEAKER_A]: 20 });
  });

  it('should expose the latest snapshot through getSonosState', () => {
    const after = updateVolume(SPEAKER_A, 1);

    expect(getSonosState()).toBe(after);
  });
});

describe('a worker that starts again', () => {
  it('should have the rooms and levels it last knew', async () => {
    updateVolume(SPEAKER_A, 61);
    await persistenceManager.persistAll();
    const known = structuredClone(getSonosState());
    setSonosState(createEmptySonosState());

    await persistenceManager.restoreAll();

    expect(getSonosState()).toEqual(known);
    expect(getSonosState().groupVolumes[SPEAKER_A]).toBe(61);
  });
});
