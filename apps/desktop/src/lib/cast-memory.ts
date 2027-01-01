/**
 * What this window keeps about casting: the last app and rooms, "Start no louder than", low
 * delay, each cast's tile, and which endings it has told. The mute is never kept.
 */
import {
  EMPTY_ROOM_SETS,
  parseRoomSets,
  VolumeLevelSchema,
  type RoomRef,
} from '@thaumic-cast/protocol';
import type { TileView } from '../state/cast';
import type { AppChoice } from './cast-apps';

const LAST_APP_KEY = 'thaumic-cast-last-app';
const ROOM_SETS_KEY = 'thaumic-cast-room-sets';
const START_LIMIT_KEY = 'thaumic-cast-start-limit';
const LOW_DELAY_KEY = 'thaumic-cast-low-delay';
const TILES_KEY = 'thaumic-cast-tiles';
const TOLD_KEY = 'thaumic-cast-told-endings';

/** "Start no louder than". */
export interface StartLimit {
  /** On. */
  on: boolean;
  /** The level, 0 to 100, kept while it is off. */
  level: number;
}

/** On at 30, as in the extension and on Android. */
export const START_LIMIT_DEFAULT: StartLimit = { on: true, level: 30 };

/** Low delay, for the apps cast from here. */
export interface LowDelay {
  /** On in Settings: each cast can have it. */
  on: boolean;
  /** What was last chosen beside Cast. */
  chosen: boolean;
}

/**
 * Reads a stored value.
 * @param storage - Where
 * @param key - Its key
 * @returns The value, or null when it is missing or damaged
 */
function read(storage: () => Storage, key: string): Record<string, unknown> | null {
  try {
    const value: unknown = JSON.parse(storage().getItem(key) ?? 'null');
    return typeof value === 'object' ? (value as Record<string, unknown> | null) : null;
  } catch {
    return null;
  }
}

/**
 * Keeps a value.
 * @param storage - Where
 * @param key - Its key
 * @param value - The value
 */
function write(storage: () => Storage, key: string, value: unknown): void {
  try {
    storage().setItem(key, JSON.stringify(value));
  } catch {
    // Kept for this run only.
  }
}

const kept = (): Storage => localStorage;
const forThisRun = (): Storage => sessionStorage;

/**
 * Reads the app cast last.
 * @returns The app, or null
 */
export function lastApp(): AppChoice | null {
  const stored = read(kept, LAST_APP_KEY);
  return typeof stored?.key === 'string' && typeof stored.name === 'string'
    ? { key: stored.key, name: stored.name }
    : null;
}

/**
 * Reads the rooms of the last cast.
 * @returns The rooms
 */
export const lastRooms = (): RoomRef[] => parseRoomSets(read(kept, ROOM_SETS_KEY))?.lastCast ?? [];

/**
 * Keeps what was cast, and where, once it plays and as the user changes its rooms.
 * @param app - The app
 * @param rooms - The rooms it was asked for
 */
export function rememberCast(app: AppChoice, rooms: RoomRef[]): void {
  write(kept, LAST_APP_KEY, { key: app.key, name: app.name });
  write(kept, ROOM_SETS_KEY, { ...EMPTY_ROOM_SETS, lastCast: rooms });
}

/**
 * Reads "Start no louder than".
 * @returns The limit
 */
export function loadStartLimit(): StartLimit {
  const stored = read(kept, START_LIMIT_KEY);
  const level = VolumeLevelSchema.safeParse(stored?.level);
  return typeof stored?.on === 'boolean' && level.success
    ? { on: stored.on, level: level.data }
    : START_LIMIT_DEFAULT;
}

/**
 * Keeps "Start no louder than".
 * @param limit - The limit
 * @returns Nothing
 */
export const saveStartLimit = (limit: StartLimit): void => write(kept, START_LIMIT_KEY, limit);

/**
 * Reads low delay.
 * @returns Off until the user has turned it on, and chosen until they choose against it
 */
export function loadLowDelay(): LowDelay {
  const stored = read(kept, LOW_DELAY_KEY);
  return { on: stored?.on === true, chosen: stored?.chosen !== false };
}

/**
 * Keeps low delay.
 * @param lowDelay - The setting and the choice
 * @returns Nothing
 */
export const saveLowDelay = (lowDelay: LowDelay): void => write(kept, LOW_DELAY_KEY, lowDelay);

/**
 * Reads what was kept for each cast's tile, so that a reloaded window still has it.
 * @returns The tiles, by the cast's id
 */
export const loadTiles = (): Record<string, TileView> =>
  (read(forThisRun, TILES_KEY) ?? {}) as Record<string, TileView>;

/**
 * Keeps the tiles.
 * @param tiles - The tiles, by the cast's id
 * @returns Nothing
 */
export const saveTiles = (tiles: Record<string, TileView>): void =>
  write(forThisRun, TILES_KEY, tiles);

/**
 * Reads which endings were told, so that a reloaded window does not tell them again.
 * @returns The casts' ids
 */
export function toldEndings(): string[] {
  const stored: unknown = read(forThisRun, TOLD_KEY);
  return Array.isArray(stored) ? stored.filter((id) => typeof id === 'string') : [];
}

/**
 * Keeps which endings were told.
 * @param ids - The casts' ids
 * @returns Nothing
 */
export const saveToldEndings = (ids: string[]): void => write(forThisRun, TOLD_KEY, ids);
