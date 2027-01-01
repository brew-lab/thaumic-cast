import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import {
  createEmptySonosState,
  createEncoderConfig,
  type BroadcastEvent,
} from '@thaumic-cast/protocol';

import { loadRoomSets } from '../lib/room-sets';
import { resetChromeStub } from '../test-support/chrome-stub';
import { installFakeClock, type FakeClock } from '../test-support/fake-clock';
// The broker is mocked for every test file: test-support/offscreen-broker-mock.ts.
import { brokerReplies, resetBrokerCalls } from '../test-support/offscreen-broker-mock';
import { group } from '../test-support/sonos-fixtures';
import { handleAddRooms, handleRemoveSpeaker } from './handlers/cast';
import {
  addToSession,
  clearAllSessions,
  getSession,
  hasSession,
  registerSession,
  removeSession,
} from './session-manager';
import { handleSonosEvent } from './sonos-event-handlers';
import { setSonosState } from './sonos-state';

const ENCODER = createEncoderConfig({ codec: 'pcm' });
const ROOMS = ['Kitchen', 'Office', 'Study', 'Patio'];
const idOf = (room: string): string => `RINCON_${room.toUpperCase()}`;
const ipOf = (room: string): string => `10.2.0.${ROOMS.indexOf(room)}`;

const roomsFor = (names: string[]) => ({
  ids: names.map(idOf),
  targets: Object.fromEntries(names.map((name) => [idOf(name), ipOf(name)])),
});

let clock: FakeClock;

/** Casts a tab to rooms, a second after whatever came before. */
async function castTo(tabId: number, ...names: string[]): Promise<void> {
  await clock.advance(1000);
  registerSession(tabId, `stream-${tabId}`, names.map(ipOf), names, ENCODER, false, 'tab', false, {
    ...roomsFor(names),
    asked: names.map((name) => ({ id: idOf(name), name })),
  });
}

/** Adds rooms to a cast; those in `refused` do not join. */
async function add(tabId: number, names: string[], refused: string[] = []): Promise<void> {
  brokerReplies.playbackResult ??= (speakerIp) => ({
    speakerIp,
    success: !refused.map(ipOf).includes(speakerIp),
  });
  await handleAddRooms({ type: 'ADD_ROOMS', payload: { tabId, roomIds: names.map(idOf) } });
  brokerReplies.playbackResult = undefined;
}

const pressRemove = (tabId: number, name: string) =>
  handleRemoveSpeaker({ type: 'REMOVE_SPEAKER', payload: { tabId, speakerIp: ipOf(name) } });

const tell = (type: string, tabId: number, name: string, rest?: object): Promise<void> =>
  handleSonosEvent({
    category: 'stream',
    timestamp: 0,
    type,
    streamId: `stream-${tabId}`,
    speakerIp: ipOf(name),
    ...rest,
  } as unknown as BroadcastEvent);

/** The companion says a room plays a cast: one that joins late, or was added in the Sonos app. */
const joins = (tabId: number, name: string): Promise<void> => tell('playbackStarted', tabId, name);

/** The companion says a room stopped playing a cast. */
const stopped = (tabId: number, name: string, reason = 'user_removed'): Promise<void> =>
  tell('playbackStopped', tabId, name, { reason });

/** The names of Last cast's rooms, once stored: nothing waits for the write. */
async function lastCast(): Promise<string[]> {
  await clock.advance(0);
  return (await loadRoomSets([])).lastCast.map((room) => room.name);
}

beforeEach(() => {
  clock = installFakeClock();
  resetChromeStub();
  resetBrokerCalls();
  clearAllSessions();
  setSonosState({
    ...createEmptySonosState(),
    groups: ROOMS.map((name) => group([name, ipOf(name)])),
  });
});

afterEach(() => {
  clearAllSessions();
  clock.restore();
});

describe('Last cast', () => {
  it('should be the rooms cast to, then those that joined, and not one that was refused', async () => {
    await castTo(1, 'Kitchen');
    await add(1, ['Study', 'Office'], ['Office']);
    expect(await lastCast()).toEqual(['Kitchen', 'Study']);
  });

  it('should have a room that joins after it was refused, and not one nobody asked for', async () => {
    await castTo(1, 'Kitchen');
    await add(1, ['Study'], ['Study']);
    await joins(1, 'Study');
    await joins(1, 'Patio');
    expect(getSession(1)?.speakerNames).toEqual(['Kitchen', 'Study', 'Patio']);
    expect(await lastCast()).toEqual(['Kitchen', 'Study']);
  });

  it('should not have a refused room again once it was removed, before or after it joined', async () => {
    await castTo(1, 'Kitchen');
    await add(1, ['Study', 'Office'], ['Study', 'Office']);
    expect(await pressRemove(1, 'Study')).toEqual({ success: true });
    await joins(1, 'Study');

    await joins(1, 'Office');
    await pressRemove(1, 'Office');
    await stopped(1, 'Office');
    await joins(1, 'Office');
    expect(getSession(1)?.speakerNames).toEqual(['Kitchen', 'Study', 'Office']);
    expect(await lastCast()).toEqual(['Kitchen']);
  });

  it('should stay that of a later cast when a refused room is removed', async () => {
    await castTo(1, 'Kitchen');
    await add(1, ['Study'], ['Study']);
    await castTo(2, 'Patio');
    removeSession(2);
    await pressRemove(1, 'Study');
    expect(await lastCast()).toEqual(['Patio']);
  });

  it('should not have a room again that was removed before its refusal came', async () => {
    await castTo(1, 'Kitchen');
    brokerReplies.playbackResult = (speakerIp) => {
      void pressRemove(1, 'Study');
      return { speakerIp, success: false };
    };
    await add(1, ['Study']);
    await joins(1, 'Study');
    expect(getSession(1)?.speakerNames).toEqual(['Kitchen', 'Study']);
    expect(await lastCast()).toEqual(['Kitchen']);
  });

  it("should not have a refused room again once it was in another tab's cast", async () => {
    await castTo(1, 'Kitchen');
    await add(1, ['Study'], ['Study']);
    await castTo(2, 'Study');
    removeSession(2);
    await joins(1, 'Study');
    await add(1, ['Office']);
    expect(await lastCast()).toEqual(['Kitchen', 'Office']);
  });

  it('should have a room that was still joining when the cast ended', async () => {
    await castTo(1, 'Kitchen');
    brokerReplies.playbackResult = (speakerIp) => {
      removeSession(1);
      return { speakerIp, success: false };
    };
    await add(1, ['Study']);
    expect(await lastCast()).toEqual(['Kitchen', 'Study']);
  });

  it("should be the tab's next cast's when that began while the room was joining", async () => {
    await castTo(1, 'Kitchen');
    let next: Promise<void> | undefined;
    brokerReplies.playbackResult = (speakerIp) => {
      removeSession(1);
      next = castTo(1, 'Office');
      return { speakerIp, success: true };
    };
    await add(1, ['Study']);
    await next;
    expect(await lastCast()).toEqual(['Office']);
    expect(getSession(1)?.speakerIps).toEqual([ipOf('Office')]);
  });

  it('should lose a room as its Remove is pressed, before it has stopped', async () => {
    await castTo(1, 'Kitchen', 'Office');
    await pressRemove(1, 'Kitchen');
    removeSession(1);
    expect(await lastCast()).toEqual(['Office']);
  });

  it('should have a removed room again when it will not stop', async () => {
    await castTo(1, 'Kitchen', 'Office');
    await pressRemove(1, 'Kitchen');
    await tell('playbackStopFailed', 1, 'Kitchen', { error: 'timeout' });
    expect(await lastCast()).toEqual(['Office', 'Kitchen']);
  });

  it('should not have it again when the companion does not know it', async () => {
    await castTo(1, 'Kitchen', 'Office');
    await pressRemove(1, 'Kitchen');
    await tell('playbackStopFailed', 1, 'Kitchen', { error: 'Session not found' });
    expect(await lastCast()).toEqual(['Office']);
  });

  it('should have the last room when all are removed at once', async () => {
    await castTo(1, 'Kitchen', 'Office');
    await pressRemove(1, 'Kitchen');
    await pressRemove(1, 'Office');
    await stopped(1, 'Kitchen');
    await stopped(1, 'Office');
    expect(hasSession(1)).toBe(false);
    expect(await lastCast()).toEqual(['Office']);
  });

  it('should stay as it was when the only room is removed', async () => {
    await castTo(1, 'Kitchen');
    await pressRemove(1, 'Kitchen');
    await stopped(1, 'Kitchen');
    expect(hasSession(1)).toBe(false);
    expect(await lastCast()).toEqual(['Kitchen']);
  });

  it('should keep the rooms the companion stopped because one could not be removed', async () => {
    await castTo(1, 'Kitchen', 'Office', 'Study');
    await pressRemove(1, 'Kitchen');
    for (const name of ['Office', 'Study', 'Kitchen']) await stopped(1, name);
    expect(hasSession(1)).toBe(false);
    expect(await lastCast()).toEqual(['Office', 'Study']);
  });

  it('should keep a room that left by itself, until it is refused', async () => {
    await castTo(1, 'Kitchen', 'Office');
    await stopped(1, 'Office', 'source_changed');
    await add(1, ['Study']);
    expect(await lastCast()).toEqual(['Kitchen', 'Office', 'Study']);

    await add(1, ['Office'], ['Office']);
    expect(await lastCast()).toEqual(['Kitchen', 'Study']);
  });

  it('should have a room that joined in the Sonos app only while no other is left', async () => {
    await castTo(1, 'Kitchen', 'Office');
    addToSession(1, [ipOf('Patio')], ['Patio'], roomsFor(['Patio']));
    await pressRemove(1, 'Kitchen');
    await stopped(1, 'Kitchen');
    expect(await lastCast()).toEqual(['Office']);

    await pressRemove(1, 'Office');
    await stopped(1, 'Office');
    expect(await lastCast()).toEqual(['Patio']);

    await add(1, ['Study']);
    expect(await lastCast()).toEqual(['Study']);
  });

  it('should not follow a cast while one that began later runs', async () => {
    await castTo(1, 'Kitchen', 'Office');
    await castTo(2, 'Study');
    await pressRemove(1, 'Office');
    expect(await lastCast()).toEqual(['Study']);

    removeSession(2);
    await add(1, ['Patio']);
    expect(await lastCast()).toEqual(['Kitchen', 'Patio']);
  });

  it("should not have a room moved to another tab's cast", async () => {
    await castTo(1, 'Kitchen', 'Office');
    await stopped(1, 'Office', 'speaker_taken_over');
    await castTo(2, 'Office');
    removeSession(2);
    await add(1, ['Study']);
    expect(await lastCast()).toEqual(['Kitchen', 'Study']);
  });

  it('should lose a room that an older cast takes from it', async () => {
    await castTo(1, 'Kitchen');
    await castTo(2, 'Office', 'Study');
    await add(1, ['Study']);
    expect(await lastCast()).toEqual(['Office']);
  });
});
