/**
 * Room Sets, stored
 *
 * Keeps the room sets (Last cast and the saved sets, `@thaumic-cast/protocol`)
 * in `chrome.storage.local`: speakers are on this network, so nothing is
 * synced to the user's other browsers.
 *
 * Responsibilities:
 * - Read and write the stored sets
 * - Move the old speaker selection (by IP) into Last cast, once
 * - Rename and remove saved sets, and put a removed one back (Settings › Saved sets)
 */

import { createLogger } from '@thaumic-cast/shared';
import type { Room, RoomRef, RoomSets, SavedSet } from '@thaumic-cast/protocol';
import { EMPTY_ROOM_SETS, parseRoomSets, refOf } from '@thaumic-cast/protocol';

const log = createLogger('RoomSets');

/** The storage key of the sets. */
export const ROOM_SETS_KEY = 'roomSets';

/** The old selection, by speaker IP, migrated into Last cast once. */
export const LEGACY_SELECTION_KEY = 'speakerSelection';

/**
 * Maps the old selection (group coordinator IPs) to rooms: each IP to the room
 * whose primary has it. IPs that match no room are dropped.
 * @param selectedIps - The old selection
 * @param rooms - The rooms present now
 * @returns The rooms, in the old order, without repeats
 */
export function migrateSelection(
  selectedIps: readonly string[],
  rooms: readonly Room[],
): RoomRef[] {
  const out: RoomRef[] = [];
  for (const ip of selectedIps) {
    const room = rooms.find((r) => r.ip === ip);
    if (room && !out.some((ref) => ref.id === room.id)) out.push(refOf(room));
  }
  return out;
}

/**
 * Loads the sets. The first time rooms are known and no sets are stored, the
 * old speaker selection becomes Last cast and is removed.
 * @param rooms - The rooms present now; with none, nothing is migrated yet
 * @returns The sets
 */
export async function loadRoomSets(rooms: readonly Room[]): Promise<RoomSets> {
  try {
    const stored = await chrome.storage.local.get([ROOM_SETS_KEY, LEGACY_SELECTION_KEY]);
    const sets = parseRoomSets(stored[ROOM_SETS_KEY]);
    if (sets) return sets;
    if (rooms.length === 0) return EMPTY_ROOM_SETS;

    const legacy = stored[LEGACY_SELECTION_KEY] as { selectedIps?: unknown } | undefined;
    const ips = Array.isArray(legacy?.selectedIps)
      ? legacy.selectedIps.filter((ip): ip is string => typeof ip === 'string')
      : [];
    const migrated: RoomSets = { ...EMPTY_ROOM_SETS, lastCast: migrateSelection(ips, rooms) };
    await chrome.storage.local.set({ [ROOM_SETS_KEY]: migrated });
    await chrome.storage.local.remove(LEGACY_SELECTION_KEY);
    return migrated;
  } catch (err) {
    log.error('Failed to load the room sets:', err);
    return EMPTY_ROOM_SETS;
  }
}

/**
 * Changes the stored sets, reading them fresh so two writers do not undo each
 * other's change.
 * @param change - Builds the new sets from the stored ones
 * @returns The sets written
 */
async function updateRoomSets(change: (sets: RoomSets) => RoomSets): Promise<RoomSets> {
  const stored = await chrome.storage.local.get(ROOM_SETS_KEY);
  const next = change(parseRoomSets(stored[ROOM_SETS_KEY]) ?? EMPTY_ROOM_SETS);
  await chrome.storage.local.set({ [ROOM_SETS_KEY]: next });
  return next;
}

/**
 * Records the rooms a cast was asked for as Last cast, as it starts and each time the user
 * adds or removes one. With none, records nothing.
 * @param rooms - The rooms, in order
 * @returns Resolves when stored
 */
export async function recordLastCast(rooms: readonly RoomRef[]): Promise<void> {
  if (rooms.length === 0) return;
  try {
    await updateRoomSets((sets) => ({ ...sets, lastCast: [...rooms] }));
  } catch (err) {
    log.error('Failed to record the last cast:', err);
  }
}

/** Why a set could not be saved: the string key the save form shows. */
export type SaveSetError = 'set_name_required';

/**
 * Checks a set's name.
 * @param name - The name typed
 * @returns The trimmed name, or the error
 */
export function checkSetName(name: string): { name: string } | { error: SaveSetError } {
  const trimmed = name.trim();
  return trimmed ? { name: trimmed } : { error: 'set_name_required' };
}

/**
 * Saves the chosen rooms as a set.
 *
 * The caller shows the sets returned in place of its own: the storage change
 * the write fires carries the same sets, and may arrive before or after this
 * resolves, so adding the new set to the caller's copy again would show it
 * twice.
 * @param name - The set's name
 * @param rooms - The rooms, in order
 * @returns The new set and every set as stored, or the reason it was not saved
 */
export async function saveRoomSet(
  name: string,
  rooms: readonly RoomRef[],
): Promise<{ set: SavedSet; sets: RoomSets } | { error: SaveSetError }> {
  const checked = checkSetName(name);
  if ('error' in checked) return checked;
  const set: SavedSet = { id: crypto.randomUUID(), name: checked.name, rooms: [...rooms] };
  const sets = await updateRoomSets((stored) => ({ ...stored, saved: [...stored.saved, set] }));
  return { set, sets };
}

/**
 * Renames a saved set.
 * @param id - The set's id
 * @param name - The new name
 * @returns Every set as stored, or the reason it was not renamed
 */
export async function renameRoomSet(
  id: string,
  name: string,
): Promise<{ sets: RoomSets } | { error: SaveSetError }> {
  const checked = checkSetName(name);
  if ('error' in checked) return checked;
  const sets = await updateRoomSets((stored) => ({
    ...stored,
    saved: stored.saved.map((set) => (set.id === id ? { ...set, name: checked.name } : set)),
  }));
  return { sets };
}

/** A set taken out of the list, with its place, so Undo can put it back where it was. */
export interface RemovedSet {
  /** The set. */
  set: SavedSet;
  /** Its place among the saved sets. */
  index: number;
}

/**
 * Removes a saved set at once (Undo puts it back; there is no confirm).
 * @param id - The set's id
 * @returns The set and its place, and every set as stored; no set when it was already gone
 */
export async function removeRoomSet(
  id: string,
): Promise<{ removed: RemovedSet | null; sets: RoomSets }> {
  let removed: RemovedSet | null = null;
  const sets = await updateRoomSets((stored) => {
    const index = stored.saved.findIndex((set) => set.id === id);
    if (index < 0) return stored;
    removed = { set: stored.saved[index], index };
    return { ...stored, saved: stored.saved.filter((set) => set.id !== id) };
  });
  return { removed, sets };
}

/**
 * Puts a removed set back at its place (Undo). A set with its id already back is left alone.
 * @param removed - The set and its place
 * @returns Every set as stored
 */
export async function restoreRoomSet(removed: RemovedSet): Promise<RoomSets> {
  return updateRoomSets((stored) => {
    if (stored.saved.some((set) => set.id === removed.set.id)) return stored;
    const saved = [...stored.saved];
    saved.splice(Math.min(removed.index, saved.length), 0, removed.set);
    return { ...stored, saved };
  });
}
