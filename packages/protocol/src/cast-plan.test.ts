import { describe, expect, it } from 'bun:test';
import { castBarLines, castPlaysIn, planCast } from './cast-plan.js';
import type { Room } from './rooms.js';
import type { SpeakerAvailability } from './sonos.js';

/**
 * A room in a Sonos group.
 * @param name - The room's name
 * @param ip - Its IP
 * @param coordinator - The group's coordinator room name and IP; itself when absent
 * @returns The room
 */
function room(name: string, ip: string, coordinator?: [string, string]): Room {
  const [coordinatorName, coordinatorIp] = coordinator ?? [name, ip];
  return {
    id: `RINCON_${name.toUpperCase()}`,
    name,
    ip,
    groupId: `${coordinatorName}:1`,
    coordinatorId: `RINCON_${coordinatorName.toUpperCase()}`,
    coordinatorIp,
    isCoordinator: coordinatorName === name,
    groupedWith: [],
  };
}

const KITCHEN = room('Kitchen', '10.0.0.1');
const PATIO = room('Patio', '10.0.0.2', ['Kitchen', '10.0.0.1']);
const DECK = room('Deck', '10.0.0.3', ['Kitchen', '10.0.0.1']);
const STUDY = room('Study', '10.0.0.4');
const ROOMS = [DECK, KITCHEN, PATIO, STUDY];
const list = (names: string[]) => names.join(' and ');
/** Every room is free. */
const free = (): SpeakerAvailability => 'available';
/** Which cast holds a room is not known. */
const none = (): undefined => undefined;

describe('planCast', () => {
  it('should cast a room alone in its group to itself, with nothing extra', () => {
    const plan = planCast([STUDY.id], ROOMS);
    expect(plan).toEqual({
      rooms: [STUDY],
      targets: [STUDY.ip],
      targetOf: { [STUDY.id]: STUDY.ip },
      extraRooms: [],
      leaving: [],
      restarting: [],
    });
  });

  it('should cast a grouped room to its whole group, through the coordinator', () => {
    const plan = planCast([PATIO.id], ROOMS);
    expect(plan.targets).toEqual([KITCHEN.ip]);
    expect(plan.targetOf).toEqual({ [PATIO.id]: KITCHEN.ip });
    expect(plan.extraRooms).toEqual([DECK, KITCHEN]);
  });

  it('should add nothing when the chosen rooms are exactly a group', () => {
    const plan = planCast([KITCHEN.id, PATIO.id, DECK.id], ROOMS);
    expect(plan.targets).toEqual([KITCHEN.ip]);
    expect(plan.extraRooms).toEqual([]);
  });

  it('should send one target per group, in the order chosen', () => {
    const plan = planCast([STUDY.id, PATIO.id, KITCHEN.id], ROOMS);
    expect(plan.targets).toEqual([STUDY.ip, KITCHEN.ip]);
    expect(plan.rooms).toEqual([STUDY, PATIO, KITCHEN]);
    expect(plan.extraRooms).toEqual([DECK]);
  });

  it('should leave out a chosen room that is not here, and repeats', () => {
    const plan = planCast(['RINCON_GONE', STUDY.id, STUDY.id], ROOMS);
    expect(plan.rooms).toEqual([STUDY]);
    expect(planCast(['RINCON_GONE'], ROOMS).targets).toEqual([]);
  });
});

describe('castBarLines with an older companion', () => {
  it('should name one room that plays too, and the chosen rooms it is grouped with', () => {
    expect(castBarLines(planCast([KITCHEN.id, DECK.id], ROOMS), ROOMS, free, none, list)).toEqual([
      {
        key: 'cast_plays_too',
        params: { count: 1, name: 'Patio', with: 'Deck and Kitchen', names: 'Patio' },
      },
    ]);
  });

  it('should list every room that plays too', () => {
    expect(
      castBarLines(planCast([PATIO.id], ROOMS), ROOMS, free, none, list)[0].params,
    ).toMatchObject({
      count: 2,
      names: 'Deck and Kitchen',
    });
  });
});

describe('planCast with a companion that regroups', () => {
  const PLAYING = { [KITCHEN.ip]: 'Playing' as const };

  it('should send each chosen room by its own IP, in the order chosen, with nothing extra', () => {
    const plan = planCast([STUDY.id, PATIO.id], ROOMS, { regroup: true });
    expect(plan.targets).toEqual([STUDY.ip, PATIO.ip]);
    expect(plan.targetOf).toEqual({ [STUDY.id]: STUDY.ip, [PATIO.id]: PATIO.ip });
    expect(plan.extraRooms).toEqual([]);
  });

  it('should say a member leaves its group, and restart nothing when its coordinator stays', () => {
    const plan = planCast([STUDY.id, PATIO.id], ROOMS, { regroup: true, transport: PLAYING });
    expect(plan.leaving).toEqual([PATIO]);
    expect(plan.restarting).toEqual([]);
  });

  it("should say a chosen coordinator's partners start again when their group plays", () => {
    const plan = planCast([KITCHEN.id], ROOMS, { regroup: true, transport: PLAYING });
    expect(plan.leaving).toEqual([KITCHEN]);
    expect(plan.restarting).toEqual([DECK, PATIO]);
  });

  it('should restart nothing when the group is not playing', () => {
    expect(planCast([KITCHEN.id], ROOMS, { regroup: true }).restarting).toEqual([]);
    const paused = { [KITCHEN.ip]: 'PAUSED_PLAYBACK' as const };
    expect(planCast([KITCHEN.id], ROOMS, { regroup: true, transport: paused }).restarting).toEqual(
      [],
    );
  });

  it('should leave and restart only the unchosen rooms of a group partly chosen', () => {
    const plan = planCast([KITCHEN.id, DECK.id], ROOMS, { regroup: true, transport: PLAYING });
    expect(plan.leaving).toEqual([DECK, KITCHEN]);
    expect(plan.restarting).toEqual([PATIO]);
  });

  it('should say nothing when the chosen rooms are exactly a group', () => {
    const plan = planCast([PATIO.id, KITCHEN.id, DECK.id, STUDY.id], ROOMS, {
      regroup: true,
      transport: PLAYING,
    });
    expect(plan.leaving).toEqual([]);
    expect(plan.restarting).toEqual([]);
  });

  it('should measure added rooms against the rooms not in the cast', () => {
    // Add mode: only the rooms being added are chosen; Study already casts.
    const plan = planCast([DECK.id], ROOMS, { regroup: true, transport: PLAYING });
    expect(plan.targets).toEqual([DECK.ip]);
    expect(plan.leaving).toEqual([DECK]);
  });
});

describe('castBarLines with a companion that regroups', () => {
  const PLAYING = { [KITCHEN.ip]: 'Playing' as const };

  it('should say who leaves, then whose music starts again', () => {
    const plan = planCast([KITCHEN.id, STUDY.id], ROOMS, { regroup: true, transport: PLAYING });
    expect(castBarLines(plan, ROOMS, free, none, list)).toEqual([
      { key: 'cast_leaves_group', params: { count: 1, name: 'Kitchen', names: 'Kitchen' } },
      { key: 'cast_music_restarts', params: { names: 'Deck and Patio' } },
    ]);
  });

  it('should count every room that leaves, by name', () => {
    const plan = planCast([PATIO.id, DECK.id], ROOMS, { regroup: true, transport: PLAYING });
    expect(castBarLines(plan, ROOMS, free, none, list)).toEqual([
      { key: 'cast_leaves_group', params: { count: 2, name: 'Deck', names: 'Deck and Patio' } },
    ]);
  });
});

describe('castBarLines with rooms that are busy', () => {
  const PLAYING = { [KITCHEN.ip]: 'Playing' as const };
  /** Says what each room named is doing; any other is free. */
  const doing =
    (now: Record<string, SpeakerAvailability>) =>
    (room: Room): SpeakerAvailability =>
      now[room.name] ?? 'available';
  /** `casts` are the rooms of each cast, where they are known. */
  const effects = (
    chosen: Room[],
    now: Record<string, SpeakerAvailability>,
    casts: Room[][] = [],
  ) =>
    castBarLines(
      planCast(
        chosen.map((room) => room.id),
        ROOMS,
        { regroup: true, transport: PLAYING },
      ),
      ROOMS,
      doing(now),
      (room) => casts.find((cast) => cast.includes(room)),
      list,
    );
  const leavesCast = (count: number, names: string) => ({
    key: 'hint_replace_cast' as const,
    params: { count, names },
  });

  it("should say only that a room leaves its cast, not the cast's own Sonos group", () => {
    // Kitchen leads the cast's group, so its going restarts the rooms left: they are the cast's.
    const cast = { Kitchen: 'casting', Patio: 'casting', Deck: 'casting' } as const;
    expect(effects([KITCHEN], cast)).toEqual([leavesCast(1, 'Kitchen')]);
    expect(effects([KITCHEN, PATIO], cast)).toEqual([leavesCast(2, 'Kitchen and Patio')]);
  });

  it("should say the same of another client's cast, which plays on too", () => {
    const cast = { Kitchen: 'remote_cast', Patio: 'remote_cast', Deck: 'remote_cast' } as const;
    expect(effects([KITCHEN], cast)).toEqual([leavesCast(1, 'Kitchen')]);
  });

  it('should name the rooms an older companion takes out of a cast unchosen', () => {
    const cast = { Kitchen: 'casting', Patio: 'casting', Deck: 'casting' } as const;
    const lines = castBarLines(planCast([PATIO.id], ROOMS), ROOMS, doing(cast), none, list);
    expect(lines.map((line) => line.key)).toEqual(['cast_plays_too', 'hint_replace_cast']);
    expect(lines[1]).toEqual(leavesCast(3, 'Deck and Kitchen and Patio'));
  });

  it('should say a cast ends only when it keeps no room', () => {
    const cast = {
      Deck: 'casting',
      Kitchen: 'casting',
      Patio: 'casting',
      Study: 'casting',
    } as const;
    const casts = [[DECK, KITCHEN, PATIO], [STUDY]];
    const ends = (count: number, names: string) => ({
      key: 'hint_end_cast' as const,
      params: { count, names },
    });
    expect(effects([STUDY], cast, casts)).toEqual([ends(1, 'Study')]);
    expect(effects([PATIO, STUDY], cast, casts)).toEqual([
      leavesCast(1, 'Patio'),
      ends(1, 'Study'),
    ]);
    // Counted by cast, not by room.
    expect(effects([DECK, KITCHEN, PATIO], cast, casts)).toEqual([
      ends(1, 'Deck and Kitchen and Patio'),
    ]);
    expect(effects([DECK, KITCHEN, PATIO, STUDY], cast, casts)).toEqual([
      ends(2, 'Deck and Kitchen and Patio and Study'),
    ]);
  });

  it('should say what ends before what moves, so that three lines never leave it out', () => {
    // Patio leaves a cast that plays on, Study's ends, and Kitchen breaks up its Sonos group.
    const now = { Deck: 'casting', Patio: 'casting', Study: 'casting' } as const;
    const keys = effects([KITCHEN, PATIO, STUDY], now, [[DECK, PATIO], [STUDY]]).map(
      (line) => line.key,
    );
    expect(keys).toEqual(['hint_replace_cast', 'hint_end_cast', 'cast_leaves_group']);
  });

  it('should name rooms in one order, however they were chosen', () => {
    expect(effects([STUDY, PATIO], { Study: 'casting', Patio: 'casting' })).toEqual([
      leavesCast(2, 'Patio and Study'),
    ]);
  });

  it('should say both that a room leaves its cast and that another stops', () => {
    expect(effects([PATIO, STUDY], { Patio: 'casting', Study: 'in_use' })).toEqual([
      leavesCast(1, 'Patio'),
      { key: 'hint_replace_source', params: { count: 1, names: 'Study' } },
    ]);
  });

  it('should say which room stops what it plays', () => {
    expect(effects([STUDY], { Study: 'in_use' })).toEqual([
      { key: 'hint_replace_source', params: { count: 1, names: 'Study' } },
    ]);
  });

  it('should not say a room stops beside music that starts again elsewhere', () => {
    const keys = effects([KITCHEN], { Kitchen: 'in_use' }).map((line) => line.key);
    expect(keys).toEqual(['cast_leaves_group', 'cast_music_restarts']);
  });

  it('should still say that an unrelated room stops', () => {
    const lines = effects([KITCHEN, STUDY], { Kitchen: 'in_use', Study: 'in_use' });
    expect(lines.map((line) => line.key)).toEqual([
      'hint_replace_source',
      'cast_leaves_group',
      'cast_music_restarts',
    ]);
    expect(lines[0].params).toEqual({ count: 1, names: 'Study' });
  });
});

describe('castBarLines with nothing else to say', () => {
  const doing = (busy: Room[]) => (room: Room) =>
    busy.includes(room) ? ('in_use' as const) : ('available' as const);
  const lines = (
    chosen: Room[],
    busy: Room[] = [],
    nameAll?: boolean,
    rooms = ROOMS,
    lowDelay?: boolean,
  ) =>
    castBarLines(
      planCast(
        chosen.map((room) => room.id),
        rooms,
        { regroup: true },
      ),
      rooms,
      doing(busy),
      none,
      list,
      { nameAll, lowDelay },
    );
  const playsIn = (names: string) => ({ key: 'cast_plays_in' as const, params: { names } });
  const stops = (names: string) => ({
    key: 'hint_replace_source' as const,
    params: { count: 1, names },
  });
  const everywhere = { key: 'cast_plays_everywhere' as const, params: {} };

  it('should say where the cast plays, by name, however the rooms were chosen', () => {
    expect(lines([STUDY])).toEqual([playsIn('Study')]);
    expect(lines([PATIO, KITCHEN, DECK])).toEqual([playsIn('Deck and Kitchen and Patio')]);
  });

  it('should say everywhere for every room, from three', () => {
    expect(lines([STUDY, KITCHEN, PATIO, DECK])).toEqual([everywhere]);
    const two = [STUDY, room('Attic', '10.0.0.5')];
    expect(lines(two, [], false, two)).toEqual([playsIn('Attic and Study')]);
  });

  it('should say where a cast plays without knowing what the rooms are doing', () => {
    // Kitchen is grouped with rooms that are not chosen, which is not said either.
    expect(castPlaysIn([STUDY, KITCHEN], ROOMS, list)).toEqual(playsIn('Kitchen and Study'));
  });

  it('should say nothing with no room chosen, or none that is here', () => {
    expect(lines([])).toEqual([]);
    expect(lines([room('Gone', '10.0.0.9')], [], true)).toEqual([]);
  });

  it('should give way to what the cast does', () => {
    expect(lines([STUDY, KITCHEN, PATIO, DECK], [STUDY])).toEqual([stops('Study')]);
  });

  it('should name every room first where the list may be out of view', () => {
    const chosen = [KITCHEN, PATIO, DECK];
    expect(lines([...chosen, STUDY], [STUDY], true)).toEqual([everywhere, stops('Study')]);
    const rooms = [...ROOMS, room('Attic', '10.0.0.5')];
    expect(lines([...chosen, STUDY], [STUDY], true, rooms)).toEqual([
      playsIn('Deck and Kitchen and Patio and Study'),
      stops('Study'),
    ]);
    // Each is named by what happens to it, so there is nothing to add.
    expect(lines([STUDY], [STUDY], true)).toEqual([stops('Study')]);
    expect(lines([STUDY], [], true)).toEqual([playsIn('Study')]);
  });

  it('should say low delay where it says the cast plays, and nowhere else', () => {
    const low = (chosen: Room[], busy: Room[] = [], nameAll = false) =>
      lines(chosen, busy, nameAll, ROOMS, true);
    const lowIn = (names: string) => ({
      key: 'cast_plays_in_low_delay' as const,
      params: { names },
    });
    const lowEverywhere = { key: 'cast_plays_everywhere_low_delay' as const, params: {} };
    const all = [STUDY, KITCHEN, PATIO, DECK];
    expect(low([STUDY])).toEqual([lowIn('Study')]);
    expect(low(all)).toEqual([lowEverywhere]);
    expect(castPlaysIn([STUDY, KITCHEN], ROOMS, list, true)).toEqual(lowIn('Kitchen and Study'));
    // What the cast does to the rooms is said as without it, and nothing is added to that.
    expect(low([STUDY], [STUDY])).toEqual([stops('Study')]);
    expect(low(all, [STUDY], true)).toEqual([lowEverywhere, stops('Study')]);
  });

  it('should count a room whose sentence was the fourth as not named', () => {
    // Patio leaves its cast, Attic's ends and Study stops, so three sentences are said before
    // Kitchen leaving its Sonos group.
    const attic = room('Attic', '10.0.0.5');
    const rooms = [attic, ...ROOMS];
    const now: Record<string, SpeakerAvailability> = {
      Attic: 'casting',
      Deck: 'casting',
      Patio: 'casting',
      Study: 'in_use',
    };
    const casts = [[attic], [DECK, PATIO]];
    const chosen = [attic, KITCHEN, PATIO, STUDY].map((r) => r.id);
    const said = castBarLines(
      planCast(chosen, rooms, { regroup: true }),
      rooms,
      ({ name }) => now[name] ?? 'available',
      (r) => casts.find((cast) => cast.includes(r)),
      list,
      { nameAll: true },
    );
    expect(said.map((line) => line.key)).toEqual([
      'cast_plays_in',
      'hint_replace_cast',
      'hint_end_cast',
      'hint_replace_source',
    ]);
  });
});
