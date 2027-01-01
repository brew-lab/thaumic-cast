import { describe, expect, it } from 'bun:test';
import {
  EMPTY_ROOM_SETS,
  choiceIsSet,
  choiceAfterCast,
  choiceOnOpen,
  parseRoomSets,
  setRooms,
  setViews,
  type RoomSets,
} from './room-sets.js';
import type { Room } from './rooms.js';
import { createEmptySonosState, type SonosStateSnapshot } from './sonos.js';

/**
 * A room alone in its group.
 * @param name - The room's name
 * @param ip - Its IP
 * @returns The room
 */
function room(name: string, ip: string): Room {
  return {
    id: `RINCON_${name.toUpperCase()}`,
    name,
    ip,
    groupId: `${name}:1`,
    coordinatorId: `RINCON_${name.toUpperCase()}`,
    coordinatorIp: ip,
    isCoordinator: true,
    groupedWith: [],
  };
}

const KITCHEN = room('Kitchen', '192.168.1.10');
const PATIO = room('Patio', '192.168.1.11');
const STUDY = room('Study', '192.168.1.12');
const ROOMS = [KITCHEN, PATIO, STUDY];
const ref = (r: Room) => ({ id: r.id, name: r.name });

describe('parseRoomSets', () => {
  it('should have nothing for a missing or unknown shape', () => {
    expect(parseRoomSets(undefined)).toBeNull();
    expect(parseRoomSets({ version: 2, lastCast: [] })).toBeNull();
  });

  it('should drop a damaged room or set and keep the rest', () => {
    const parsed = parseRoomSets({
      version: 1,
      lastCast: [ref(KITCHEN), { id: 7 }],
      saved: [
        { id: 's1', name: 'Downstairs', rooms: [ref(KITCHEN), 'bad', ref(PATIO)] },
        { id: 's2', name: '', rooms: [] },
        null,
      ],
    });
    expect(parsed).toEqual({
      version: 1,
      lastCast: [ref(KITCHEN)],
      saved: [{ id: 's1', name: 'Downstairs', rooms: [ref(KITCHEN), ref(PATIO)] }],
    });
  });
});

describe('setRooms and choiceIsSet', () => {
  const garden = { id: 'RINCON_GARDEN', name: 'Garden' };

  it('should name the rooms of a set that are missing', () => {
    expect(setRooms([garden, ref(STUDY)], ROOMS)).toEqual({ present: [STUDY], missing: [garden] });
  });

  it('should read pressed when the choice is the set’s present rooms, in any order', () => {
    const set = [ref(PATIO), ref(KITCHEN), garden];
    expect(choiceIsSet([KITCHEN.id, PATIO.id], set, ROOMS)).toBe(true);
    expect(choiceIsSet([KITCHEN.id], set, ROOMS)).toBe(false);
    expect(choiceIsSet([KITCHEN.id, PATIO.id, STUDY.id], set, ROOMS)).toBe(false);
    expect(choiceIsSet([], [garden], ROOMS)).toBe(false);
  });
});

describe('setViews', () => {
  it('should offer Last cast, the saved sets, then Everywhere from three rooms', () => {
    const sets: RoomSets = {
      version: 1,
      lastCast: [ref(KITCHEN)],
      saved: [{ id: 'evenings', name: 'Evenings', rooms: [ref(KITCHEN), ref(STUDY)] }],
    };
    const views = setViews(sets, ROOMS, [KITCHEN.id]);
    expect(views.map((view) => [view.id, view.pressed])).toEqual([
      ['last', true],
      ['evenings', false],
      ['everywhere', false],
    ]);
    expect(views[1].name).toBe('Evenings');
    expect(setViews(EMPTY_ROOM_SETS, [KITCHEN, STUDY], []).map((view) => view.id)).toEqual([]);
  });

  it('should keep a set with a missing room, naming it, and drop one with none here', () => {
    const gone = { id: 'RINCON_GARDEN', name: 'Garden' };
    const sets: RoomSets = {
      version: 1,
      lastCast: [gone],
      saved: [{ id: 'out', name: 'Outside', rooms: [gone, ref(STUDY)] }],
    };
    const views = setViews(sets, [KITCHEN, STUDY], [STUDY.id]);
    expect(views.map((view) => view.id)).toEqual(['out']);
    expect(views[0].missing).toEqual([gone]);
    expect(views[0].present).toEqual([STUDY]);
    expect(views[0].pressed).toBe(true);
  });

  it('should press Everywhere only when every room is chosen', () => {
    const all = setViews(
      EMPTY_ROOM_SETS,
      ROOMS,
      ROOMS.map((r) => r.id),
    );
    expect(all.find((view) => view.id === 'everywhere')?.pressed).toBe(true);
  });

  it('should press only one set when the choice is several: Everywhere, then saved, then Last cast', () => {
    const pressed = (sets: RoomSets, choice: string[]) =>
      setViews(sets, ROOMS, choice)
        .filter((view) => view.pressed)
        .map((view) => view.id);
    const both = [KITCHEN.id, STUDY.id];
    const all = ROOMS.map((r) => r.id);
    const sets = (lastCast: Room[]): RoomSets => ({
      version: 1,
      lastCast: lastCast.map(ref),
      saved: [
        { id: 'evenings', name: 'Evenings', rooms: [ref(KITCHEN), ref(STUDY)] },
        { id: 'again', name: 'Again', rooms: [ref(STUDY), ref(KITCHEN)] },
        { id: 'house', name: 'House', rooms: ROOMS.map(ref) },
      ],
    });

    expect(pressed(sets([KITCHEN, STUDY]), both)).toEqual(['evenings']);
    expect(pressed(sets(ROOMS), all)).toEqual(['everywhere']);
    expect(pressed(sets([KITCHEN]), [KITCHEN.id])).toEqual(['last']);
  });

  it('should leave out Last cast when a saved set or Everywhere holds exactly its rooms', () => {
    const ids = (lastCast: Room[]) =>
      setViews(
        {
          version: 1,
          lastCast: lastCast.map(ref),
          saved: [{ id: 'evenings', name: 'Evenings', rooms: [ref(STUDY), ref(KITCHEN)] }],
        },
        ROOMS,
        [],
      ).map((view) => view.id);
    expect(ids([KITCHEN, STUDY])).toEqual(['evenings', 'everywhere']);
    expect(ids(ROOMS)).toEqual(['evenings', 'everywhere']);
    expect(ids([KITCHEN])).toEqual(['last', 'evenings', 'everywhere']);
  });
});

describe('choiceAfterCast', () => {
  const idle: SonosStateSnapshot = createEmptySonosState();
  const sets = { ...EMPTY_ROOM_SETS, lastCast: [ref(STUDY), ref(KITCHEN)] };

  it('should choose Last cast’s rooms, without those another cast holds', () => {
    expect(choiceAfterCast(sets, ROOMS, idle, [])).toEqual([STUDY.id, KITCHEN.id]);
    expect(choiceAfterCast(sets, ROOMS, idle, [STUDY.ip])).toEqual([KITCHEN.id]);
  });

  it('should choose no other room in their place', () => {
    expect(choiceAfterCast(sets, ROOMS, idle, [STUDY.ip, KITCHEN.ip])).toEqual([]);
  });
});

describe('choiceOnOpen', () => {
  const idle: SonosStateSnapshot = createEmptySonosState();

  it('should choose Last cast’s present rooms', () => {
    const sets = { ...EMPTY_ROOM_SETS, lastCast: [ref(STUDY), { id: 'X', name: 'Gone' }] };
    expect(choiceOnOpen(sets, ROOMS, idle, [])).toEqual([STUDY.id]);
  });

  it('should choose the first room nobody else casts to, with no Last cast', () => {
    const busy: SonosStateSnapshot = {
      ...idle,
      sessions: [{ streamId: 'x', speakerIp: KITCHEN.ip, streamUrl: '', redacted: true }],
    };
    expect(choiceOnOpen(EMPTY_ROOM_SETS, ROOMS, busy, [])).toEqual([PATIO.id]);
  });

  it('should leave out Last cast’s rooms that another tab of this browser casts to', () => {
    const sets = { ...EMPTY_ROOM_SETS, lastCast: [ref(KITCHEN), ref(PATIO)] };
    expect(choiceOnOpen(sets, ROOMS, idle, [KITCHEN.ip])).toEqual([PATIO.id]);
  });

  it('should choose no room another cast holds, even when Last cast is all held', () => {
    const sets = { ...EMPTY_ROOM_SETS, lastCast: [ref(KITCHEN), ref(PATIO)] };
    expect(choiceOnOpen(sets, ROOMS, idle, [KITCHEN.ip, PATIO.ip])).toEqual([STUDY.id]);
    expect(
      choiceOnOpen(
        sets,
        ROOMS,
        idle,
        ROOMS.map((r) => r.ip),
      ),
    ).toEqual([]);
  });

  it('should first choose a room alone in its group and playing nothing', () => {
    const grouped = { ...KITCHEN, groupedWith: ['Patio'] };
    const playing: SonosStateSnapshot = { ...idle, transportStates: { [PATIO.ip]: 'Playing' } };
    expect(choiceOnOpen(EMPTY_ROOM_SETS, [grouped, PATIO, STUDY], playing, [])).toEqual([STUDY.id]);
  });

  it('should choose nothing with no rooms', () => {
    expect(choiceOnOpen(EMPTY_ROOM_SETS, [], idle, [])).toEqual([]);
  });
});
