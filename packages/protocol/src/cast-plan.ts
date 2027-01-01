/**
 * Cast Plan
 *
 * Turns the rooms the user chose into the speakers a cast is sent to.
 *
 * A companion that regroups (`/health` says `regroup`) plays exactly the
 * chosen rooms as one Sonos group: each room is named by its own IP and UUID,
 * a room in a group that also holds unchosen rooms leaves that group until
 * the cast stops, and the companion puts it back. The plan names those rooms
 * (`leaving`), and the unchosen rooms whose music starts again from the top
 * because their group's coordinator leaves (`restarting`).
 *
 * An older companion cannot regroup, so a chosen room casts to its whole
 * Sonos group, through the group's coordinator, as a group row did before
 * rooms. Rooms grouped with a chosen room then play too (`extraRooms`), and
 * the popup says so once. This fallback goes once the extension requires a
 * companion that regroups.
 *
 * The popup, the background and the desktop window all plan here, from the
 * same rooms, so the line shown and what is sent always agree.
 */

import { EVERYWHERE_FROM } from './room-sets.js';
import type { Room, RoomId } from './rooms.js';
import type { SpeakerAvailability, TransportState } from './sonos.js';

/** What a cast to the chosen rooms will do. */
export interface CastPlan {
  /** The chosen rooms that are present, in the order chosen. */
  rooms: Room[];
  /**
   * The speakers the cast is sent to, in the order chosen: each room's own IP when the
   * companion regroups, else one coordinator IP per Sonos group that holds a chosen room.
   */
  targets: string[];
  /** The target each chosen room plays through, keyed by room id. */
  targetOf: Record<RoomId, string>;
  /** Rooms that will play although not chosen (grouped partners, older companion), by name. */
  extraRooms: Room[];
  /** Chosen rooms pulled from their Sonos groups for the cast, by name. */
  leaving: Room[];
  /** Unchosen rooms whose music starts again from the top as their coordinator leaves, by name. */
  restarting: Room[];
}

/** How a cast is planned. */
export interface PlanOptions {
  /** The companion plays the chosen rooms as one Sonos group (`/health` `regroup`). */
  regroup?: boolean;
  /** Each Sonos group's transport state, keyed by coordinator IP. */
  transport?: Readonly<Record<string, TransportState>>;
}

/**
 * Sorts rooms the way the lines name them.
 * @param a - One room
 * @param b - The other
 * @returns Negative, zero or positive, as for `Array.prototype.sort`
 */
const byName = (a: Room, b: Room): number => a.name.localeCompare(b.name);

/**
 * Plans a cast to the chosen rooms.
 * @param chosen - The chosen room ids, in order
 * @param rooms - The rooms present now
 * @param options - Whether the companion regroups, and what each group plays
 * @returns The plan; a chosen room that is not present is left out
 */
export function planCast(
  chosen: readonly RoomId[],
  rooms: readonly Room[],
  options: PlanOptions = {},
): CastPlan {
  const picked: Room[] = [];
  for (const id of chosen) {
    const room = rooms.find((r) => r.id === id);
    if (room && !picked.includes(room)) picked.push(room);
  }
  const unchosenIn = (groupId: string): Room[] =>
    rooms.filter((room) => room.groupId === groupId && !picked.includes(room));

  if (options.regroup) {
    const leaving = picked.filter((room) => unchosenIn(room.groupId).length > 0).sort(byName);
    // A chosen coordinator leaves its group, so the rooms left behind are promoted, and Sonos
    // starts their music again from the top. A group that is not playing has nothing to restart.
    const restarting = picked
      .filter((room) => room.isCoordinator && options.transport?.[room.coordinatorIp] === 'Playing')
      .flatMap((room) => unchosenIn(room.groupId))
      .sort(byName);
    return {
      rooms: picked,
      targets: picked.map((room) => room.ip),
      targetOf: Object.fromEntries(picked.map((room) => [room.id, room.ip])),
      extraRooms: [],
      leaving,
      restarting,
    };
  }

  const targets = [...new Set(picked.map((room) => room.coordinatorIp))];
  const targetOf = Object.fromEntries(picked.map((room) => [room.id, room.coordinatorIp]));
  const groupIds = new Set(picked.map((room) => room.groupId));
  const extraRooms = rooms
    .filter((room) => groupIds.has(room.groupId) && !picked.includes(room))
    .sort(byName);
  return { rooms: picked, targets, targetOf, extraRooms, leaving: [], restarting: [] };
}

/** One CastBar line, ready for `t`. */
export interface CastLine {
  /** The string key (a plural when `params.count` is set). */
  key:
    | 'cast_plays_in'
    | 'cast_plays_in_low_delay'
    | 'cast_plays_everywhere'
    | 'cast_plays_everywhere_low_delay'
    | 'cast_leaves_group'
    | 'cast_music_restarts'
    | 'cast_plays_too'
    | 'hint_replace_cast'
    | 'hint_end_cast'
    | 'hint_replace_source';
  /** The values it takes. */
  params: Record<string, string | number>;
}

/**
 * Where a cast to the chosen rooms plays: "Plays in Kitchen and Study.", or "Plays everywhere."
 * for every room from {@link EVERYWHERE_FROM}, and with low delay "Plays in Kitchen and Study
 * with low delay." It is what there is to say when nothing is known of what the rooms are doing.
 * @param chosen - The chosen rooms
 * @param rooms - Every room
 * @param list - Joins names as a list in the UI language ("Kitchen and Study")
 * @param lowDelay - Whether the cast is to have low delay
 * @returns The line
 */
export function castPlaysIn(
  chosen: readonly Room[],
  rooms: readonly Room[],
  list: (names: string[]) => string,
  lowDelay = false,
): CastLine {
  if (chosen.length === rooms.length && rooms.length >= EVERYWHERE_FROM) {
    return {
      key: lowDelay ? 'cast_plays_everywhere_low_delay' : 'cast_plays_everywhere',
      params: {},
    };
  }
  const names = [...chosen].sort(byName).map((room) => room.name);
  return {
    key: lowDelay ? 'cast_plays_in_low_delay' : 'cast_plays_in',
    params: { names: list(names) },
  };
}

/**
 * What a cast to the plan's rooms does, for the line above Cast. First what ends or stops: with
 * an older companion which unchosen rooms play too, which rooms leave the cast they are in
 * ("Kitchen leaves its cast."), which casts end ("The cast in Study ends."), and which rooms stop
 * what they play. Then what moves: which rooms leave their Sonos groups ("Kitchen leaves its
 * Sonos group until you stop."), and whose music starts again ("Music in Patio starts again from
 * the top."). With nothing of that to say it says where the cast plays ({@link castPlaysIn}), so
 * a choice always has a line and its words change in place. No room chosen, no line.
 *
 * A cast plays on in the rooms it keeps when another takes one of them, whoever started it, so
 * it ends only when it keeps none. The Sonos group of a cast is the cast's own, so nothing is
 * said of that group: neither that a room leaves it, nor that the rooms left behind start again.
 * @param plan - The cast plan
 * @param rooms - Every room, as given to `planCast`
 * @param doing - Says what a room is doing now
 * @param castOf - Says which cast holds a room, by anything that tells two casts apart;
 *   undefined when that is not known
 * @param list - Joins names as a list in the UI language ("Kitchen and Study")
 * @param options - How it is worded
 * @param options.nameAll - Name every chosen room, for a list that may be scrolled out of view:
 *   when the sentences leave one out, "Plays in …" with all of them leads
 * @param options.lowDelay - The cast is to have low delay, which "Plays in …" says; the sentences
 *   about what it does to rooms stay as they are
 * @returns The lines: at most three of what the cast does, as a fourth would be the least of
 *   them, or where it plays; with `nameAll` both when some room would go unnamed
 */
export function castBarLines(
  plan: CastPlan,
  rooms: readonly Room[],
  doing: (room: Room) => SpeakerAvailability,
  castOf: (room: Room) => unknown,
  list: (names: string[]) => string,
  { nameAll = false, lowDelay = false }: { nameAll?: boolean; lowDelay?: boolean } = {},
): CastLine[] {
  const names = (named: Room[]): string => list(named.map((room) => room.name));
  /** What is said, each sentence with the rooms it names. */
  const said: { line: CastLine; of: Room[] }[] = [];
  const say = (
    of: Room[],
    key: CastLine['key'],
    params: CastLine['params'] = { count: of.length },
  ): void => {
    if (of.length > 0) said.push({ line: { key, params: { ...params, names: names(of) } }, of });
  };
  const inCast = (room: Room): boolean => ['casting', 'remote_cast'].includes(doing(room));

  const extra = plan.extraRooms;
  if (extra.length > 0) {
    const grouped = plan.rooms.filter((room) => room.groupId === extra[0].groupId).sort(byName);
    say(extra, 'cast_plays_too', {
      count: extra.length,
      name: extra[0].name,
      with: names(grouped),
    });
  }
  // With an older companion the unchosen rooms of a group go along, out of their cast too.
  const taken = [...plan.rooms, ...plan.extraRooms].filter(inCast).sort(byName);
  const takenIds = new Set(taken.map((room) => room.id));
  const playingOn = new Set(rooms.filter((room) => !takenIds.has(room.id)).map(castOf));
  const ends = (room: Room): boolean => castOf(room) !== undefined && !playingOn.has(castOf(room));
  const parting = taken.filter((room) => !ends(room));
  say(parting, 'hint_replace_cast');
  const ending = taken.filter(ends);
  // Counted by cast: one cast in two rooms is "The cast in Kitchen and Study ends."
  say(ending, 'hint_end_cast', { count: new Set(ending.map(castOf)).size });
  const restarting = plan.restarting.filter((room) => !inCast(room));
  // Of a room whose music starts again in the rooms it leaves, "stops" would mean two things.
  const playsOn = (room: Room): boolean =>
    restarting.some((other) => other.groupId === room.groupId);
  const stopping = plan.rooms
    .filter((room) => doing(room) === 'in_use' && !playsOn(room))
    .sort(byName);
  say(stopping, 'hint_replace_source');
  const leaving = plan.leaving.filter((room) => !inCast(room));
  if (leaving.length > 0) {
    say(leaving, 'cast_leaves_group', { count: leaving.length, name: leaving[0].name });
  }
  say(restarting, 'cast_music_restarts', {});

  const shown = said.slice(0, 3);
  const lines = shown.map(({ line }) => line);
  const allNamed = plan.rooms.every((room) => shown.some(({ of }) => of.includes(room)));
  if (allNamed || (lines.length > 0 && !nameAll)) return lines;
  return [castPlaysIn(plan.rooms, rooms, list, lowDelay), ...lines];
}
