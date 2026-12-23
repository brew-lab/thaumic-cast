/**
 * The Cast page's rules over rooms: which are held, which are chosen for the user, and what a
 * cast to the chosen ones does. The rules shared with the extension are in
 * `@thaumic-cast/protocol` (`room-sets`, `cast-plan`).
 */
import {
  castBarLines,
  choiceOnOpen,
  EVERYWHERE_FROM,
  planCast,
  roomAvailability,
  type Room,
  type RoomId,
  type RoomRef,
  type SonosStateSnapshot,
  type SpeakerAvailability,
  type StartVolume,
} from '@thaumic-cast/protocol';
import type { Words } from './words';

/** What the rules read. */
export interface RoomsNow {
  /** The rooms here now, by name. */
  rooms: readonly Room[];
  /** The Sonos state. */
  sonos: SonosStateSnapshot;
  /** The IPs of the speakers that play a cast. */
  casting: readonly string[];
  /**
   * The IPs of the rooms in a cast or on their way into one. Until a room plays it is still in
   * its old Sonos group, so it counts by its own IP and not by its coordinator's.
   */
  held: ReadonlySet<string>;
}

/**
 * What a room is doing.
 * @param room - The room
 * @param now - The rooms now
 * @returns Its availability
 */
export function availabilityOf(room: Room, now: RoomsNow): SpeakerAvailability {
  return now.held.has(room.ip) ? 'casting' : roomAvailability(room, now.sonos, [...now.casting]);
}

/**
 * The rooms chosen for the user as the picker opens: the last cast's that no cast holds, else a
 * free one. Nothing else ever chooses a room for them.
 * @param lastCast - The rooms of the last cast
 * @param now - The rooms now
 * @returns The rooms
 */
export function openChoice(lastCast: RoomRef[], now: RoomsNow): RoomId[] {
  return choiceOnOpen(
    { version: 1, lastCast, saved: [] },
    now.rooms.filter((room) => !now.held.has(room.ip)),
    now.sonos,
    [...now.casting],
  );
}

/**
 * The rooms a picker that comes back has: those its cast had, without any another cast holds.
 * @param ips - The rooms the cast had
 * @param now - The rooms now
 * @returns The rooms
 */
export function returnedChoice(ips: readonly string[], now: RoomsNow): RoomId[] {
  return ips.flatMap((ip) => {
    const room = now.rooms.find((r) => r.ip === ip);
    return room && availabilityOf(room, now) !== 'casting' ? [room.id] : [];
  });
}

/**
 * Unticks the rooms another cast has taken since the window was last looked at. One the user
 * had ticked although a cast held it stays.
 * @param choice - The rooms chosen
 * @param heldBefore - The IPs held when the window was left
 * @param now - The rooms now
 * @returns The rooms still chosen
 */
export function withoutTaken(
  choice: readonly RoomId[],
  heldBefore: ReadonlySet<string>,
  now: RoomsNow,
): RoomId[] {
  return choice.filter((id) => {
    const ip = now.rooms.find((room) => room.id === id)?.ip;
    return ip === undefined || heldBefore.has(ip) || !now.held.has(ip);
  });
}

/**
 * Chooses or unchooses a room, keeping the order chosen.
 * @param ids - The rooms chosen
 * @param id - The room
 * @param on - Choose it
 * @returns The rooms chosen now
 */
export function toggled(ids: readonly RoomId[], id: RoomId, on: boolean): RoomId[] {
  return [...ids.filter((x) => x !== id), ...(on ? [id] : [])];
}

/** The line above Cast, before its words are translated. */
export interface RoomsLine {
  /** The rooms to begin with, or 'everywhere'; empty when what follows names the only one. */
  rooms: string[] | 'everywhere';
  /** What the cast does to them, naming the rooms it does it to. */
  effects: Words[];
}

/**
 * The line above Cast: the rooms, always, because their list may be out of view, then what a cast
 * to them does.
 * @param ids - The rooms chosen
 * @param now - The rooms now
 * @param list - Joins names into a list
 * @returns The line
 */
export function roomsLine(
  ids: readonly RoomId[],
  now: RoomsNow,
  list: (names: readonly string[]) => string,
): RoomsLine {
  const names = now.rooms.filter((room) => ids.includes(room.id)).map((room) => room.name);
  const all = planCast(ids, now.rooms, { regroup: true, transport: now.sonos.transportStates });
  // A cast's Sonos group is its own: "leaves its cast" says all there is to say of its rooms.
  const uncast = (room: Room): boolean => availabilityOf(room, now) !== 'casting';
  const plan = {
    ...all,
    leaving: all.leaving.filter(uncast),
    restarting: all.restarting.filter(uncast),
  };
  const replaced = (key: string, ...kinds: SpeakerAvailability[]): Words[] => {
    const busy = plan.rooms.filter((room) => kinds.includes(availabilityOf(room, now)));
    return busy.length > 0
      ? [{ key, params: { count: busy.length, names: busy.map((room) => room.name) } }]
      : [];
  };
  const effects = [
    ...castBarLines(plan, list),
    ...replaced('hint_replace_cast', 'casting'),
    // Beside "Music in Patio starts again from the top", "stops" would mean two things.
    ...(plan.restarting.length > 0 ? [] : replaced('hint_replace_source', 'in_use')),
  ];
  if (names.length === 1 && effects.length > 0) return { rooms: [], effects };
  const every = names.length === now.rooms.length && names.length >= EVERYWHERE_FROM;
  return { rooms: every ? 'everywhere' : names, effects };
}

/**
 * The levels a start or an add sends.
 * @param ids - The rooms
 * @param limit - "Start no louder than", or null when it is off
 * @param levels - The levels set by hand, by room
 * @returns The start volume, or undefined when there is nothing to say
 */
export function startVolumeOf(
  ids: readonly RoomId[],
  limit: number | null,
  levels: Readonly<Record<RoomId, number>>,
): StartVolume | undefined {
  const rooms = Object.fromEntries(Object.entries(levels).filter(([id]) => ids.includes(id)));
  const set = Object.keys(rooms).length > 0;
  if (limit === null && !set) return undefined;
  return { ...(limit !== null && { limit }), ...(set && { rooms }) };
}
