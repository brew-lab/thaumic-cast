/**
 * Room Sets
 *
 * The rooms a cast went to last ("Last cast") and the sets the user saved, as
 * the pickers of the extension's popup and the desktop window offer them
 * (P-picker). Everything here is pure: each app keeps its own sets, in its own
 * storage.
 *
 * Each room is kept with its name as it was when stored, so a set whose room
 * no longer answers can still say which room is missing.
 *
 * Responsibilities:
 * - Read stored sets, tolerating a damaged entry
 * - Decide which sets are offered, and which one the choice reads as
 * - Decide which rooms are chosen when the picker opens
 */

import { z } from 'zod';
import type { Room, RoomId } from './rooms.js';
import { roomAvailability } from './rooms.js';
import type { SonosStateSnapshot } from './sonos.js';

/** A room as a set keeps it: its id, and its name when it was stored. */
export const RoomRefSchema = z.object({
  id: z.string().min(1),
  name: z.string(),
});
export type RoomRef = z.infer<typeof RoomRefSchema>;

/** A set the user saved. */
export const SavedSetSchema = z.object({
  id: z.string().min(1),
  name: z.string().min(1),
  rooms: z.array(RoomRefSchema),
});
export type SavedSet = z.infer<typeof SavedSetSchema>;

/** Everything stored. */
export interface RoomSets {
  /** The stored shape's version. */
  version: 1;
  /** The rooms the last cast went to, in order, with those added and without those removed. */
  lastCast: RoomRef[];
  /** The saved sets, oldest first. */
  saved: SavedSet[];
}

/** No sets at all. */
export const EMPTY_ROOM_SETS: RoomSets = { version: 1, lastCast: [], saved: [] };

/**
 * Reads the stored sets. Damaged rooms and sets are dropped one by one, so
 * one bad entry never loses the rest.
 * @param raw - The stored value
 * @returns The sets, or null when nothing (usable) is stored
 */
export function parseRoomSets(raw: unknown): RoomSets | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const record = raw as Record<string, unknown>;
  if (record.version !== 1) return null;
  const refs = (value: unknown): RoomRef[] =>
    Array.isArray(value)
      ? value.flatMap((item) => {
          const parsed = RoomRefSchema.safeParse(item);
          return parsed.success ? [parsed.data] : [];
        })
      : [];
  const saved = Array.isArray(record.saved)
    ? record.saved.flatMap((item) => {
        const parsed = SavedSetSchema.safeParse(
          typeof item === 'object' && item !== null
            ? { ...item, rooms: refs((item as Record<string, unknown>).rooms) }
            : item,
        );
        return parsed.success ? [parsed.data] : [];
      })
    : [];
  return { version: 1, lastCast: refs(record.lastCast), saved };
}

/**
 * Names a room for a set.
 * @param room - The room
 * @returns Its id and name
 */
export function refOf(room: Pick<Room, 'id' | 'name'>): RoomRef {
  return { id: room.id, name: room.name };
}

/** A set's rooms, split by whether they are here now. */
export interface SetRooms {
  /** The rooms present, in the set's order. */
  present: Room[];
  /** The rooms not present, with their stored names. */
  missing: RoomRef[];
}

/**
 * Splits a set's rooms into those present now and those missing.
 * @param refs - The set's rooms
 * @param rooms - The rooms present now
 * @returns The present and missing rooms
 */
export function setRooms(refs: readonly RoomRef[], rooms: readonly Room[]): SetRooms {
  const present: Room[] = [];
  const missing: RoomRef[] = [];
  for (const ref of refs) {
    const room = rooms.find((r) => r.id === ref.id);
    if (room) present.push(room);
    else missing.push(ref);
  }
  return { present, missing };
}

/**
 * Whether a choice is exactly a set's present rooms, so the set reads pressed.
 * @param choice - The chosen room ids
 * @param refs - The set's rooms
 * @param rooms - The rooms present now
 * @returns True when they are the same rooms, in any order
 */
export function choiceIsSet(
  choice: readonly RoomId[],
  refs: readonly RoomRef[],
  rooms: readonly Room[],
): boolean {
  const { present } = setRooms(refs, rooms);
  if (present.length === 0 || present.length !== new Set(choice).size) return false;
  return present.every((room) => choice.includes(room.id));
}

/** The id of the Last cast set. */
export const LAST_CAST_ID = 'last';

/** The id of the Everywhere set. */
export const EVERYWHERE_ID = 'everywhere';

/** Everywhere is offered from this many rooms. */
export const EVERYWHERE_FROM = 3;

/** One set as the picker shows it, before its words are translated. */
export interface SetView {
  /** Its id: `last`, `everywhere`, or a saved set's. */
  id: string;
  /** last, saved or everywhere. */
  kind: 'last' | 'saved' | 'everywhere';
  /** A saved set's name (Last cast and Everywhere are named by the app). */
  name?: string;
  /** The rooms it holds that are here now. */
  present: Room[];
  /** The rooms it holds that are not here, by their stored names. */
  missing: RoomRef[];
  /**
   * The set the choice reads as: at most one set is pressed. Of the sets the choice is exactly,
   * Everywhere wins, then the first saved set, then Last cast.
   */
  pressed: boolean;
}

/**
 * The sets the picker offers: Last cast, then the saved sets, then Everywhere
 * from three rooms. A set none of whose rooms is here is left out, and so is
 * Last cast when a saved set or Everywhere holds exactly its rooms: the same
 * rooms twice under two names read as two choices.
 *
 * One set at most reads pressed, although a choice can be exactly several: Last cast is often
 * also a saved set or every room, and two rows selected for one choice read as two choices.
 * The most specific name wins: Everywhere when every room is chosen, else the first saved set
 * of exactly those rooms, else Last cast.
 * @param sets - The stored sets
 * @param rooms - The rooms here now
 * @param choice - The chosen room ids
 * @returns The sets, in order
 */
export function setViews(
  sets: RoomSets,
  rooms: readonly Room[],
  choice: readonly RoomId[],
): SetView[] {
  const out: SetView[] = [];
  const add = (id: string, kind: SetView['kind'], refs: readonly RoomRef[], name?: string) => {
    const { present, missing } = setRooms(refs, rooms);
    if (present.length === 0) return;
    out.push({ id, kind, name, present, missing, pressed: choiceIsSet(choice, refs, rooms) });
  };
  add(LAST_CAST_ID, 'last', sets.lastCast);
  for (const saved of sets.saved) add(saved.id, 'saved', saved.rooms, saved.name);
  if (rooms.length >= EVERYWHERE_FROM) {
    add(
      EVERYWHERE_ID,
      'everywhere',
      rooms.map((room) => ({ id: room.id, name: room.name })),
    );
  }
  const idsOf = (view: SetView) =>
    [...view.present.map((room) => room.id), ...view.missing.map((ref) => ref.id)].sort().join();
  const last = out.find((view) => view.kind === 'last');
  if (last && out.some((view) => view !== last && idsOf(view) === idsOf(last))) {
    out.splice(out.indexOf(last), 1);
  }
  const rank: Record<SetView['kind'], number> = { everywhere: 0, saved: 1, last: 2 };
  const winner = out
    .filter((view) => view.pressed)
    .reduce<SetView | undefined>(
      (best, view) => (best && rank[best.kind] <= rank[view.kind] ? best : view),
      undefined,
    );
  return out.map((view) => (view.pressed && view !== winner ? { ...view, pressed: false } : view));
}

/**
 * The rooms no cast holds: neither one of this client's own nor another client's.
 * @param rooms - The rooms present now
 * @param state - The Sonos state, for who is casting where
 * @param castingIps - The speaker IPs this client is casting to
 * @returns The rooms, in the same order
 */
function freeRooms(
  rooms: readonly Room[],
  state: SonosStateSnapshot,
  castingIps: string[],
): Room[] {
  return rooms.filter((room) => {
    const now = roomAvailability(room, state, castingIps);
    return now !== 'casting' && now !== 'remote_cast';
  });
}

/**
 * The rooms chosen when a picker comes back after a cast ended: Last cast's
 * that are present and that no other cast holds. Nothing is chosen in the
 * place of those left out.
 * @param sets - The stored sets
 * @param rooms - The rooms present now
 * @param state - The Sonos state, for who is casting where
 * @param castingIps - The speaker IPs this client is casting to
 * @returns The chosen room ids
 */
export function choiceAfterCast(
  sets: RoomSets,
  rooms: readonly Room[],
  state: SonosStateSnapshot,
  castingIps: string[],
): RoomId[] {
  const { present } = setRooms(sets.lastCast, freeRooms(rooms, state, castingIps));
  return present.map((room) => room.id);
}

/**
 * The rooms chosen when a picker opens. A room another cast holds (one of
 * this browser's other tabs, or another client) is never chosen, so one press
 * of Cast does not quietly take it over. The choice is Last cast's rooms that
 * are present and not held; with none, the first room that is free, alone in
 * its Sonos group and playing nothing, so a first cast moves no group; else
 * the first free room playing nothing, then the first free room; else
 * nothing. The choice is not stored until a cast starts.
 * @param sets - The stored sets
 * @param rooms - The rooms present now, sorted
 * @param state - The Sonos state, for who is casting where
 * @param castingIps - The speaker IPs this browser is casting to
 * @returns The chosen room ids
 */
export function choiceOnOpen(
  sets: RoomSets,
  rooms: readonly Room[],
  state: SonosStateSnapshot,
  castingIps: string[],
): RoomId[] {
  const last = choiceAfterCast(sets, rooms, state, castingIps);
  if (last.length > 0) return last;
  const free = freeRooms(rooms, state, castingIps);
  const idle = free.filter((room) => roomAvailability(room, state, castingIps) === 'available');
  const first = idle.find((room) => room.groupedWith.length === 0) ?? idle[0] ?? free[0];
  return first ? [first.id] : [];
}
