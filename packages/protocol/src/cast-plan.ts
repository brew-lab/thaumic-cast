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
    | 'cast_leaves_group'
    | 'cast_music_restarts'
    | 'cast_plays_too'
    | 'hint_replace_cast'
    | 'hint_replace_source';
  /** The values it takes. */
  params: Record<string, string | number>;
}

/**
 * What a cast to the plan's rooms does, for the line above Cast, in order: which rooms leave
 * their Sonos groups ("Kitchen leaves its Sonos group until you stop."), whose music starts
 * again ("Music in Patio starts again from the top."), with an older companion which unchosen
 * rooms play too, which rooms leave the cast they are in ("Kitchen leaves its cast."), and
 * which stop what they play. None for free rooms that are exactly Sonos groups.
 *
 * A cast plays on in the rooms it keeps when another takes one of them, whoever started it, so
 * a room leaves its cast and the cast is not said to end. The Sonos group of a cast is the
 * cast's own, so nothing is said of that group: neither that a room leaves it, nor that the
 * rooms left behind start again.
 * @param plan - The cast plan
 * @param doing - Says what a room is doing now
 * @param list - Joins names as a list in the UI language ("Kitchen and Study")
 * @returns The lines, at most three
 */
export function castBarLines(
  plan: CastPlan,
  doing: (room: Room) => SpeakerAvailability,
  list: (names: string[]) => string,
): CastLine[] {
  const lines: CastLine[] = [];
  const names = (rooms: Room[]): string => list(rooms.map((room) => room.name));
  const inCast = (room: Room): boolean => ['casting', 'remote_cast'].includes(doing(room));
  const leaving = plan.leaving.filter((room) => !inCast(room));
  if (leaving.length > 0) {
    lines.push({
      key: 'cast_leaves_group',
      params: { count: leaving.length, name: leaving[0].name, names: names(leaving) },
    });
  }
  const restarting = plan.restarting.filter((room) => !inCast(room));
  if (restarting.length > 0) {
    lines.push({ key: 'cast_music_restarts', params: { names: names(restarting) } });
  }
  const extra = plan.extraRooms;
  if (extra.length > 0) {
    const first = extra[0];
    const grouped = plan.rooms.filter((room) => room.groupId === first.groupId).sort(byName);
    lines.push({
      key: 'cast_plays_too',
      params: { count: extra.length, name: first.name, with: names(grouped), names: names(extra) },
    });
  }
  // With an older companion the unchosen rooms of a group go along, out of their cast too.
  const taken = [...plan.rooms, ...plan.extraRooms].filter(inCast).sort(byName);
  if (taken.length > 0) {
    lines.push({ key: 'hint_replace_cast', params: { count: taken.length, names: names(taken) } });
  }
  // Of a room whose music starts again in the rooms it leaves, "stops" would mean two things.
  const playsOn = (room: Room): boolean =>
    restarting.some((other) => other.groupId === room.groupId);
  const stopping = plan.rooms
    .filter((room) => doing(room) === 'in_use' && !playsOn(room))
    .sort(byName);
  if (stopping.length > 0) {
    lines.push({
      key: 'hint_replace_source',
      params: { count: stopping.length, names: names(stopping) },
    });
  }
  return lines.slice(0, 3);
}
