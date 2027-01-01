/**
 * What the Cast page shows and does. It lives here and not in the page, so that a start's
 * failure, a cast's end and the choice made so far outlive a change of page. The core's word is
 * in `appCasts` (state/store.ts); what this window keeps beside it is in {@link castView}.
 */
import { batch, computed, effect, signal } from '@preact/signals';
import { listen } from '@tauri-apps/api/event';
import {
  handSetLevelsOf,
  refOf,
  roomByIp,
  roomsOf,
  startVolumeOf,
  type PlaybackResult,
  type Room,
  type RoomId,
  type RoomRef,
  type SonosStateSnapshot,
} from '@thaumic-cast/protocol';
import { createLogger } from '@thaumic-cast/shared';
import {
  addAppCastRooms,
  getAppCasts,
  getCanCastApps,
  getRoomVolume,
  listCastableApps,
  removeAppCastRoom,
  setAppCastMute,
  setRoomMute,
  setRoomVolume,
  startAppCast,
  stopAppCast,
  type AppCast,
  type AppCastEnded,
  type AppCastsState,
  type CastRoom,
  type CastableApp,
  type RoomMutePayload,
  type RoomVolume,
  type RoomVolumePayload,
} from '../lib/app-casts';
import {
  appTrouble,
  choiceInList,
  chosenApp,
  listedApps,
  sameApps,
  type AppChoice,
} from '../lib/cast-apps';
import {
  endingOf,
  endingWords,
  failedRooms,
  isTold,
  refusedStart,
  withEnding,
  type FailureNames,
  type StartFailure,
} from '../lib/cast-endings';
import {
  ANOTHER_ID,
  APP_ID,
  askFocus,
  holdPlace,
  showPlaying,
  showTop,
  tileId,
} from '../lib/cast-focus';
import {
  lastApp,
  lastRooms,
  loadLowDelay,
  loadStartLimit,
  loadTiles,
  rememberCast,
  saveLowDelay,
  saveStartLimit,
  saveTiles,
  saveToldEndings,
  toldEndings,
  type LowDelay,
  type StartLimit,
} from '../lib/cast-memory';
import {
  describeMedia,
  openChoice,
  returnedChoice,
  withoutTaken,
  type CastHere,
  type RoomsNow,
} from '../lib/cast-rooms';
import { commandErrorCode } from '../lib/command-error';
import type { PlaybackStoppedPayload } from '../lib/events';
import type { Words } from '../lib/words';
import {
  appCasts,
  castingSpeakers,
  castingStreams,
  debouncedFetchGroups,
  driftToggle,
  forgetStreams,
  groups,
  noteNeverFetched,
  nowPlaying,
  settledTransportStates,
  stats,
  toast,
} from './store';

const log = createLogger('Cast');

/** A room that did not join, or would not stop. */
export interface RowFailure {
  /** The room. */
  ip: string;
  /** Its line was dismissed (the status beside its name stays). */
  dismissed: boolean;
}

/** What the window keeps for one cast's tile. Rooms are named by IP, as in {@link AppCast}. */
export interface TileView {
  /** Opened or shut by hand; undefined leaves it to the rule. */
  open?: boolean;
  /** Its rooms fold is open. */
  fold: boolean;
  /** The start levels set by hand, for the picker that comes back. */
  levels: Record<RoomId, number>;
  /**
   * The levels its rooms were last asked for at, for their rows while they join and to try one
   * again. Undo's are among them, which nobody set by hand.
   */
  joinLevels: Record<RoomId, number | undefined>;
  /** Rooms that did not join. */
  joinFailed: RowFailure[];
  /** Rooms that would not stop. */
  stopFailed: RowFailure[];
  /** Rooms that left by themselves, each with why. */
  left: { id: number; name: string; key: string }[];
  /** Rooms another cast took from it. */
  taken: string[];
  /**
   * The rooms the user asked it for, as Last cast keeps them (DESIGN.md P-picker). Null until
   * its start is answered, and when the window reloaded before that: the rooms it has stand in.
   */
  asked: Room[] | null;
}

const NEW_TILE: TileView = {
  fold: false,
  levels: {},
  joinLevels: {},
  joinFailed: [],
  stopFailed: [],
  left: [],
  taken: [],
  asked: null,
};

/** The start levels of one list of rooms: the picker's, or a tile's "Add a room". */
export interface StartLevels {
  /** Start levels set by hand. */
  startLevels: Record<RoomId, number>;
  /** The rooms whose start level is open. */
  startOpen: RoomId[];
}

/** A tile's open "Add a room". */
export interface Adding extends StartLevels {
  /** The cast. */
  castId: string;
  /** The rooms ticked. */
  choice: RoomId[];
}

/** What the Cast page keeps beside the core's state. */
export interface CastView extends StartLevels {
  /** The open apps, or null before the first list. */
  apps: CastableApp[] | null;
  /** The system gave no list when last asked. */
  appsFailed: boolean;
  /** The app chosen. */
  app: AppChoice | null;
  /** The rooms chosen, in order; null until there are rooms to choose from. */
  choice: RoomId[] | null;
  /** The rooms of the last cast. */
  lastRooms: RoomRef[];
  /** The rooms fold. */
  pickerFold: boolean;
  /** The search in it. */
  query: string;
  /** The picker is open under running casts. */
  picking: boolean;
  /** The "Add a room" that is open. The picker may wait under it, with its own levels. */
  adding: Adding | null;
  /** What is kept per tile, by cast. */
  tiles: Record<string, TileView>;
  /** The cast this window started last: open, where the others are compact. */
  newest: string | null;
  /** Why the last start failed. */
  failure: StartFailure | null;
}

/** A picker with nothing done in it. */
const FRESH_PICKER = {
  startLevels: {},
  startOpen: [],
  pickerFold: false,
  query: '',
} satisfies Partial<CastView>;

const firstView = (): CastView => ({
  ...FRESH_PICKER,
  apps: null,
  appsFailed: false,
  app: lastApp(),
  choice: null,
  lastRooms: lastRooms(),
  picking: false,
  adding: null,
  tiles: loadTiles(),
  newest: null,
  failure: null,
});

/** Whether this computer's apps can be cast. */
export const canCastApps = signal(false);

/** What the Cast page keeps. */
export const castView = signal<CastView>(firstView());

/** What to say to a screen reader next, for a change that no component says by itself. */
export const spoken = signal<Words | null>(null);

/** "Start no louder than". */
export const startLimit = signal<StartLimit>(loadStartLimit());

/** Low delay: the setting, and the choice beside Cast. */
export const lowDelay = signal<LowDelay>(loadLowDelay());

/**
 * Whether a cast from here can have low delay: it is on in Settings, and so is clock drift
 * correction, without which the core gives none.
 */
export const lowDelayOffered = computed(() => lowDelay.value.on && driftToggle.value.checked);

/** Whether the next cast is to have low delay, as the bar shows it. */
export const nextLowDelay = computed(() => lowDelayOffered.value && lowDelay.value.chosen);

/** The levels known, by speaker IP. */
const levels = signal<Record<string, Partial<RoomVolume>>>({});

/**
 * Changes what the page keeps. Values that are what they were change nothing, so nothing is drawn.
 * @param change - The new values, or how to work them out
 */
export function patchCast(
  change: Partial<CastView> | ((now: CastView) => Partial<CastView>),
): void {
  const now = castView.peek();
  const next = { ...now, ...(typeof change === 'function' ? change(now) : change) };
  const keys = Object.keys(next) as (keyof CastView)[];
  if (keys.some((key) => next[key] !== now[key])) castView.value = next;
  if (next.tiles !== now.tiles) saveTiles(next.tiles);
}

/**
 * Reads what is kept for a tile.
 * @param castId - The cast
 * @returns Its view
 */
export const tileOf = (castId: string): TileView => castView.value.tiles[castId] ?? NEW_TILE;

/**
 * Changes what is kept for a tile.
 * @param castId - The cast
 * @param change - The new values, or how to work them out
 */
export function patchTile(
  castId: string,
  change: Partial<TileView> | ((tile: TileView) => Partial<TileView>),
): void {
  patchCast(({ tiles }) => {
    const tile = tiles[castId] ?? NEW_TILE;
    const next = typeof change === 'function' ? change(tile) : change;
    return { tiles: { ...tiles, [castId]: { ...tile, ...next } } };
  });
}

/**
 * Changes what the open "Add a room" holds.
 * @param change - Works out the new values
 */
export function patchAdding(change: (adding: Adding) => Partial<Adding>): void {
  patchCast(({ adding }) => ({ adding: adding && { ...adding, ...change(adding) } }));
}

// ─────────────────────────────────────────────────────────────────────────────
// What is worked out
// ─────────────────────────────────────────────────────────────────────────────

/** The rooms here now, by name. */
export const rooms = computed<Room[]>(() => roomsOf(groups.value));

let ownLast: (CastHere & Pick<AppCast, 'streamId'>)[] = [];

/** This window's casts: the same array until one changes, as each sound an app makes sends them. */
const ownCasts = computed(() => {
  const now = appCasts.value.casts.map(({ streamId, rooms: ips, name, icon }) => ({
    streamId,
    ips,
    name,
    art: icon ?? undefined,
  }));
  if (JSON.stringify(now) !== JSON.stringify(ownLast)) ownLast = now;
  return ownLast;
});

/** The rooms in this window's casts or on their way into one. */
const held = computed<ReadonlySet<string>>(
  () => new Set(ownCasts.value.flatMap((cast) => cast.ips)),
);

/** Every cast by the rooms it holds: this window's, then the browsers'. */
export const castsHere = computed<CastHere[]>(() => {
  const own = new Set(ownCasts.value.map((cast) => cast.streamId));
  const browsers = new Map<string, string[]>();
  for (const [ip, streamId] of Object.entries(castingStreams.value)) {
    if (!own.has(streamId)) browsers.set(streamId, [...(browsers.get(streamId) ?? []), ip]);
  }
  return [
    ...ownCasts.value,
    ...[...browsers].map(([streamId, ips]) => ({
      ips,
      ...describeMedia(nowPlaying.value[streamId]),
    })),
  ];
});

/** The rooms as the page's rules read them. */
export const roomsNow = computed<RoomsNow>(() => {
  const known = <K extends keyof RoomVolume>(key: K): Record<string, NonNullable<RoomVolume[K]>> =>
    Object.fromEntries(
      Object.entries(levels.value).flatMap(([ip, level]) => {
        const value = level[key];
        return value === undefined ? [] : [[ip, value]];
      }),
    );
  const sonos: SonosStateSnapshot = {
    groups: groups.value,
    transportStates: settledTransportStates.value,
    groupVolumes: known('volume'),
    groupMutes: known('muted'),
    groupVolumeFixed: known('fixed'),
    sessions: [],
  };
  return {
    rooms: rooms.value,
    sonos,
    casting: [...castingSpeakers.value],
    held: held.value,
    casts: castsHere.value,
  };
});

/** The apps the list offers. */
export const offeredApps = computed<CastableApp[]>(() =>
  listedApps(castView.value.apps ?? [], appCasts.value.casts),
);

/** The app Cast would cast, or null. */
export const appToCast = computed(() => chosenApp(castView.value.app, offeredApps.value));

/** Why the chosen app cannot be cast, or null. */
export const appProblem = computed(() => {
  const { app, apps, appsFailed } = castView.value;
  return appTrouble(app, apps, appsFailed, offeredApps.value);
});

/** The rooms chosen that are here. */
export const chosenRooms = computed<RoomId[]>(() =>
  (castView.value.choice ?? []).filter((id) => rooms.value.some((room) => room.id === id)),
);

/** The App and rooms cards show; a tile's open "Add a room" makes them wait. */
export const pickerShown = computed<boolean>(() => {
  const { adding, picking } = castView.value;
  return adding === null && (appCasts.value.casts.length === 0 || picking);
});

/** The bar's one job now, or null for no bar. */
export const barJob = computed<'cast' | 'add' | 'another' | null>(() => {
  if (castView.value.adding !== null) return 'add';
  if (pickerShown.value) return 'cast';
  return appCasts.value.casts.every((cast) => cast.played) ? 'another' : null;
});

/** The level no room starts above, or null when that is off. */
export const limitNow = computed<number | null>(() =>
  startLimit.value.on ? startLimit.value.level : null,
);

/**
 * A room's own level.
 * @param ip - The room
 * @returns What is known of it
 */
export const levelAt = (ip: string): Partial<RoomVolume> => levels.value[ip] ?? {};

/**
 * The rooms a cast plays in, without those still joining.
 * @param cast - The cast
 * @returns Their IPs; none until it plays
 */
export const playingRooms = (cast: AppCast): string[] =>
  cast.rooms.filter((ip) => !cast.joining.includes(ip));

/**
 * The rooms a cast's tile is titled with: those that play, or all it asked for while none does.
 * @param cast - The cast
 * @returns Their IPs
 */
export function titleRooms(cast: AppCast): string[] {
  const playing = playingRooms(cast);
  return playing.length > 0 ? playing : cast.rooms;
}

/** Names of rooms that were here: one that is lost is still named in what is said of it. */
const roomNames = new Map<string, string>();

/**
 * Names a room.
 * @param ip - The room
 * @returns Its name, or its IP while it was never seen
 */
export const roomName = (ip: string): string =>
  roomByIp(rooms.value, ip)?.name ?? roomNames.get(ip) ?? ip;

const roomsWith = (ids: readonly RoomId[]): Room[] =>
  rooms.peek().filter((room) => ids.includes(room.id));

// The rooms to cast to, as the commands take them.
const castRooms = (chosen: readonly Room[]): CastRoom[] =>
  chosen.map(({ id, ip }) => ({ uuid: id, ip }));

const failureNames = (app: string): FailureNames => ({
  app,
  max: stats.peek()?.maxStreams ?? 0,
  room: roomName,
});

// ─────────────────────────────────────────────────────────────────────────────
// The core's state
// ─────────────────────────────────────────────────────────────────────────────

/** A start this window asked for. */
interface PendingStart {
  /** The app. */
  appId: string;
  /** The levels set by hand. */
  levels: Record<RoomId, number>;
  /** The cast, once the core has it. */
  castId: string | null;
}

/** The start waited for, from the press of Cast to the command's answer. */
let pending: PendingStart | null = null;

/** The rooms casts held when the window was left. */
let heldBefore = new Set<string>();

const castOf = (castId: string): AppCast | undefined =>
  appCasts.peek().casts.find((cast) => cast.castId === castId);

const isCasting = (castId: string): boolean => castOf(castId)?.phase === 'casting';

const roomsAt = (ips: readonly string[]): Room[] =>
  ips.flatMap((ip) => roomByIp(rooms.peek(), ip) ?? []);

const without = (list: readonly Room[], ips: readonly string[]): Room[] =>
  list.filter((room) => !ips.includes(room.ip));

/**
 * Keeps an app and the rooms it was asked for as the last cast.
 * @param app - The app
 * @param asked - The rooms
 */
function keepLast(app: AppChoice, asked: readonly Room[]): void {
  const lastRooms = asked.map(refOf);
  rememberCast(app, lastRooms);
  patchCast({ lastRooms });
}

/**
 * Changes the rooms a cast was asked for. They are the last cast's, unless a later cast runs.
 * With none left that was asked for, the rooms it has stand in. Taking out its last room is a
 * stop, which changes nothing.
 * @param castId - The cast
 * @param drop - The IPs to take out
 * @param add - The rooms to put at the end
 */
function changeAsked(castId: string, drop: readonly string[], add: readonly Room[] = []): void {
  const cast = castOf(castId);
  if (!cast) return;
  const staying = without(roomsAt(cast.rooms), drop);
  if (staying.length === 0 && add.length === 0) return;
  const before = tileOf(castId).asked ?? roomsAt(playingRooms(cast));
  const asked = [...without(before, [...drop, ...add.map((room) => room.ip)]), ...add];
  patchTile(castId, { asked });
  // One that is still starting may never play.
  if (appCasts.peek().casts.findLast(({ played }) => played) !== cast) return;
  keepLast({ key: cast.rememberKey, name: cast.name }, asked.length > 0 ? asked : staying);
}

/**
 * The rooms a command's answer says did not join. Stop calls off those on their way in, which
 * are answered the same way: they were asked for, and did not fail.
 * @param castId - The cast
 * @param refused - The rooms answered as refused
 * @returns Those that failed
 */
const failedOf = (castId: string, refused: string[]): string[] => {
  const phase = castOf(castId)?.phase;
  return phase === undefined || phase === 'stopping' ? [] : refused;
};

/**
 * The picker as it comes back after a cast: what that cast was, without rooms held by another.
 * A room another cast took is left out by the reason the core gives: the older cast ends before
 * anything says that the newer one plays.
 * @param cast - The cast
 * @param tile - What was kept for its tile
 * @param ended - How it ended, if it had played
 * @returns The picker
 */
function returned(
  cast: AppCast,
  tile: TileView = NEW_TILE,
  ended?: AppCastEnded,
): Partial<CastView> {
  const last = ended?.lastRoom;
  const taken = [...tile.taken, ...(last?.reason === 'speaker_taken_over' ? [last.speakerIp] : [])];
  const free = (ips: readonly string[]): string[] => ips.filter((ip) => !taken.includes(ip));
  const asked = free(tile.asked?.map((room) => room.ip) ?? []);
  const ips = asked.length > 0 ? asked : free(cast.rooms);
  return {
    ...FRESH_PICKER,
    app: { key: cast.rememberKey, name: cast.name, id: cast.appId },
    choice: returnedChoice(ips, roomsNow.peek()),
    startLevels: tile.levels,
  };
}

/**
 * Tells the casts that ended, each once and those for one reason together.
 * @param ended - The core's list
 */
function tellEndings(ended: readonly AppCastEnded[]): void {
  const told = toldEndings();
  const fresh = ended.filter((cast) => !told.includes(cast.castId));
  if (fresh.length === 0) return;
  // No longer than the core's own list: what it has dropped does not come back.
  saveToldEndings(ended.map((cast) => cast.castId));
  const before = toast.peek()?.ending ?? null;
  let shown = before;
  for (const cast of fresh) {
    const ending = endingOf(cast);
    if (ending) shown = withEnding(shown, ending);
  }
  if (!shown || shown === before) return;
  toast.value = { words: endingWords(shown, roomName), ending: shown };
}

/**
 * Takes a new state from the core: a start of ours has its tile, and casts that went give back
 * their rooms and the picker.
 * @param next - The state
 */
export function takeCasts(next: AppCastsState): void {
  const before = appCasts.peek().casts;
  const gone = before.filter((cast) => !next.casts.some((c) => c.castId === cast.castId));
  const { picking } = castView.peek();
  // An open picker stays where it is on the screen while the tiles above it go.
  const keepsPicker = picking && pickerShown.peek();
  if (gone.length > 0 && keepsPicker) holdPlace();

  batch(() => {
    appCasts.value = next;
    for (const cast of next.casts) {
      const { castId, played, appId } = cast;
      const known = before.find((cast) => cast.castId === castId);
      if (!known && pending?.appId === appId && !pending.castId) {
        pending.castId = castId;
        askFocus({ id: tileId(castId) });
        patchCast({ newest: castId, picking: false });
        patchTile(castId, { levels: pending.levels, joinLevels: pending.levels });
      }
      if (played && !known?.played) showPlaying(castId);
      noteJoinedLate(cast);
    }
    // Neither can be answered once their cast stops, which can take seconds.
    const { adding } = castView.peek();
    if (adding && !isCasting(adding.castId)) setAdding(null);
    const undoable = toast.peek()?.castId;
    if (undoable && !isCasting(undoable)) toast.value = null;
    if (gone.length > 0) dropCasts(gone, next, picking);
  });
  if (gone.length > 0 && next.casts.length === 0 && !keepsPicker) showTop();
}

/**
 * Takes a room off a cast's failures once it plays: one can join after it was said not to have.
 * In a window that has just reloaded it waits until the rooms are known.
 * @param cast - The cast
 */
function noteJoinedLate(cast: AppCast): void {
  const { castId } = cast;
  const { joinFailed } = tileOf(castId);
  const late = roomsAt(playingRooms(cast)).filter(({ ip }) =>
    joinFailed.some((row) => row.ip === ip),
  );
  if (late.length === 0) return;
  patchTile(castId, {
    joinFailed: joinFailed.filter((row) => !late.some(({ ip }) => ip === row.ip)),
  });
  changeAsked(castId, [], late);
}

/**
 * Forgets the casts that went. With none left the picker returns with the newest one's choice,
 * unless a picker is open; beside others only a start that never played gives its own back.
 * @param gone - The casts that went
 * @param next - The new state
 * @param picking - A picker was open under the casts
 */
function dropCasts(gone: readonly AppCast[], next: AppCastsState, picking: boolean): void {
  const { tiles } = castView.peek();
  forgetStreams(gone.map((cast) => cast.streamId));
  debouncedFetchGroups();
  patchCast({
    tiles: Object.fromEntries(Object.entries(tiles).filter(([id]) => castOf(id))),
  });
  // Free now, so one that is held when the window comes back was taken meanwhile.
  for (const ip of gone.flatMap((cast) => cast.rooms)) heldBefore.delete(ip);
  const alone = next.casts.length === 0;
  const last = gone.findLast((cast) => alone || !cast.played);
  if (last && !picking) {
    if (!last.played) askFocus({ id: APP_ID });
    const ended = next.ended.find((cast) => cast.castId === last.castId);
    patchCast({ ...returned(last, tiles[last.castId], ended), picking: !alone });
  }
  if (alone) patchCast({ picking: false });
}

// Whether one of this window's casts is getting the room.
const isBeingTaken = (ip: string): boolean =>
  appCasts.peek().casts.some((cast) => cast.joining.includes(ip));

/**
 * A room left a cast by itself: a note in its tile. The cast's last room is told by its end.
 * @param stopped - What the core says of it
 */
function noteLeft(stopped: PlaybackStoppedPayload): void {
  const { streamId, speakerIp, reason } = stopped;
  const cast = appCasts.peek().casts.find((c) => c.streamId === streamId);
  if (cast && reason === 'speaker_taken_over') {
    patchTile(cast.castId, ({ taken }) => ({ taken: [...taken, speakerIp] }));
    // The user moved it to another of the casts here.
    if (isBeingTaken(speakerIp)) changeAsked(cast.castId, [speakerIp]);
  }
  if (cast?.phase !== 'casting' || !cast.rooms.some((ip) => ip !== speakerIp)) return;
  if (!isTold(reason) || isBeingTaken(speakerIp)) return;
  const note = { name: roomName(speakerIp), key: `speaker_removed_${reason}` };
  patchTile(cast.castId, ({ left }) => ({
    // Numbered, so that two for one room are two.
    left: [...left, { id: (left.at(-1)?.id ?? 0) + 1, ...note }],
  }));
}

// ─────────────────────────────────────────────────────────────────────────────
// Levels
// ─────────────────────────────────────────────────────────────────────────────

/** What was set of a room's level since a read of it was asked for, by IP. */
const setSince = new Map<string, Partial<RoomVolume>>();

const setLevel = (ip: string, change: Partial<RoomVolume>): void => {
  Object.assign(setSince.get(ip) ?? {}, change);
  levels.value = { ...levels.peek(), [ip]: { ...levels.peek()[ip], ...change } };
};

/** What each room's level was last read as: its own in a cast, or that of a room by itself. */
let readAs = new Map<string, string>();

const readLevel = async (ip: string): Promise<void> => {
  const since: Partial<RoomVolume> = {};
  setSince.set(ip, since);
  try {
    const level = await getRoomVolume(ip);
    // What was set meanwhile is newer than the answer, and so is a later read.
    if (setSince.get(ip) === since) setLevel(ip, { ...level, ...since });
  } catch (error) {
    log.debug(`No level from ${ip}:`, error);
    // Read again when the rooms or the casts are next heard of.
    readAs.delete(ip);
  } finally {
    if (setSince.get(ip) === since) setSince.delete(ip);
  }
};

/**
 * Reads the level of every room whose level is its own to show, once and again when it goes into
 * a cast or out of one. The events carry on from there.
 */
function readNewLevels(): void {
  const as = new Map<string, string>();
  for (const { castId, played, rooms: ips } of appCasts.value.casts) {
    if (played) for (const ip of ips) as.set(ip, castId);
  }
  for (const { ip, groupedWith } of rooms.value) {
    if (!as.has(ip) && groupedWith.length === 0) as.set(ip, 'alone');
  }
  const changed = [...as].filter(([ip, how]) => readAs.get(ip) !== how);
  // In a Sonos group a room's level is no longer told: the last one would go stale.
  const grouped = [...readAs.keys()].filter((ip) => !as.has(ip));
  if (grouped.length > 0) {
    const kept = { ...levels.peek() };
    for (const ip of grouped) {
      delete kept[ip];
      setSince.delete(ip);
    }
    levels.value = kept;
  }
  readAs = as;
  for (const [ip] of changed) void readLevel(ip);
}

// A Sonos group's level is not that of a room which plays in a cast with others.
const isGroupLevel = (ip: string, own: boolean): boolean =>
  !own && appCasts.peek().casts.some((cast) => cast.rooms.length > 1 && cast.rooms.includes(ip));

/**
 * Sets a room's level.
 * @param ip - The room
 * @param volume - 0 to 100
 */
export async function setVolume(ip: string, volume: number): Promise<void> {
  setLevel(ip, { volume });
  await setRoomVolume(ip, volume, false).catch(() => readLevel(ip));
}

/**
 * Mutes or unmutes a room.
 * @param ip - The room
 * @param muted - Mute it
 */
export async function setMuted(ip: string, muted: boolean): Promise<void> {
  setLevel(ip, { muted });
  await setRoomMute(ip, muted, false).catch(() => readLevel(ip));
}

/**
 * Sets a whole cast's level; the rooms keep their balance, and each says where it went.
 * @param ips - The rooms that play in it
 * @param volume - 0 to 100
 */
export async function setCastVolume(ips: readonly string[], volume: number): Promise<void> {
  if (ips[0] === undefined) return;
  await setRoomVolume(ips[0], volume, true).catch(() => Promise.all(ips.map(readLevel)));
}

/**
 * Mutes or unmutes a whole cast.
 * @param ips - The rooms that play in it
 * @param muted - Mute them
 */
export async function setCastMuted(ips: readonly string[], muted: boolean): Promise<void> {
  if (ips[0] === undefined) return;
  batch(() => ips.forEach((ip) => setLevel(ip, { muted })));
  await setRoomMute(ips[0], muted, true).catch(() => Promise.all(ips.map(readLevel)));
}

// ─────────────────────────────────────────────────────────────────────────────
// The picker
// ─────────────────────────────────────────────────────────────────────────────

/** Asks which apps are open. If that fails, the last list stays; so does one that is the same. */
export async function refreshApps(): Promise<void> {
  try {
    const apps = await listCastableApps();
    patchCast(({ app, apps: shown }) => ({
      apps: shown && sameApps(shown, apps) ? shown : apps,
      appsFailed: false,
      app: choiceInList(app, apps),
    }));
  } catch (error) {
    log.warn('No list of open apps:', error);
    patchCast({ appsFailed: true });
  }
}

/** "Cast another app": the picker opens under the casts, with rooms chosen and no app. */
export function openPicker(): void {
  askFocus({ id: APP_ID, take: true, top: true });
  patchCast({
    ...FRESH_PICKER,
    picking: true,
    app: null,
    choice: openChoice(castView.peek().lastRooms, roomsNow.peek()),
    failure: null,
  });
}

/** Cancel in the picker: it goes, and the choice with it. */
export function cancelPicker(): void {
  askFocus({ id: ANOTHER_ID, take: true });
  patchCast({ picking: false, failure: null });
}

/**
 * Opens "Add a room" on a tile, or shuts it. Opening it shuts the picker.
 * @param castId - The cast, or null to shut it
 */
export function setAdding(castId: string | null): void {
  patchCast(
    castId === null
      ? { adding: null }
      : {
          adding: { castId, choice: [], startLevels: {}, startOpen: [] },
          picking: false,
          failure: null,
        },
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Casting
// ─────────────────────────────────────────────────────────────────────────────

const refusedIps = (results: readonly PlaybackResult[]): string[] =>
  results.filter((result) => !result.success).map((result) => result.speakerIp);

const sayJoined = (ips: readonly string[]): void => {
  if (ips.length === 0) return;
  spoken.value = { key: 'rooms_joined', params: { count: ips.length, names: ips.map(roomName) } };
};

const didNotJoin = (ips: readonly string[]): RowFailure[] =>
  ips.map((ip) => ({ ip, dismissed: false }));

/**
 * Casts the chosen app to the chosen rooms. Its tile shows as soon as the core has the cast;
 * the promise settles when every room was tried.
 */
export async function startCast(): Promise<void> {
  const app = appToCast.peek();
  const ids = chosenRooms.peek();
  if (!app || ids.length === 0 || pending) return;
  const start: PendingStart = {
    appId: app.id,
    levels: castView.peek().startLevels,
    castId: null,
  };
  const chosen = roomsWith(ids);
  pending = start;
  patchCast({ failure: null });
  toast.value = null;
  try {
    const volume = startVolumeOf(ids, limitNow.peek() ?? undefined, start.levels);
    const { castId, rooms: results } = await startAppCast(
      app.id,
      castRooms(chosen),
      volume,
      nextLowDelay.peek(),
    );
    const refused = refusedIps(results);
    if (refused.length === results.length) {
      noneBegan(results, app.name);
      return;
    }
    const failed = failedOf(castId, refused);
    const asked = without(chosen, failed);
    if (castOf(castId)) patchTile(castId, { asked });
    keepLast({ key: app.rememberKey, name: app.name }, asked);
    if (failed.length > 0) patchTile(castId, { fold: true, joinFailed: didNotJoin(failed) });
    sayJoined(results.filter((result) => result.success).map((result) => result.speakerIp));
  } catch (error) {
    log.warn('The start was refused:', error);
    // Refused before it had a tile: Cast has been pressed, and the reason is beside it.
    if (start.castId === null) askFocus({ id: APP_ID, take: true });
    patchCast({ failure: refusedStart(commandErrorCode(error), failureNames(app.name)) });
    void refreshApps();
  } finally {
    pending = null;
  }
}

/**
 * No room of a start played: the bar says why, or the Notice at the page's top does.
 * @param results - What each room did
 * @param app - The app
 */
function noneBegan(results: readonly PlaybackResult[], app: string): void {
  const why = failedRooms(results, failureNames(app));
  if ('neverFetched' in why) {
    noteNeverFetched(why.neverFetched);
    showTop();
  } else {
    patchCast({ failure: why });
  }
}

/**
 * Stops a cast, or a start under way.
 * @param castId - The cast
 */
export async function stopCast(castId: string): Promise<void> {
  const cast = castOf(castId);
  const name = cast && titleRooms(cast).map(roomName).join(' + ');
  await stopAppCast(castId);
  if (name) spoken.value = { key: 'cast_stopped', params: { name } };
}

/**
 * Adds rooms to a cast.
 * @param castId - The cast
 * @param ids - The rooms
 * @param set - The levels set by hand
 */
export async function addRooms(
  castId: string,
  ids: readonly RoomId[],
  set: Readonly<Record<RoomId, number>>,
): Promise<void> {
  const chosen = roomsWith(ids);
  if (chosen.length === 0 || !isCasting(castId)) return;
  const ips = chosen.map((room) => room.ip);
  patchTile(castId, ({ joinLevels, taken }) => ({
    joinLevels: { ...joinLevels, ...Object.fromEntries(ids.map((id) => [id, set[id]])) },
    taken: taken.filter((ip) => !ips.includes(ip)),
  }));
  // As they are asked for: the cast may end, or the window reload, before they answer.
  changeAsked(castId, [], chosen);
  let refused = ips;
  try {
    refused = refusedIps(
      await addAppCastRooms(
        castId,
        castRooms(chosen),
        startVolumeOf(ids, limitNow.peek() ?? undefined, set),
      ),
    );
  } catch (error) {
    log.warn('The rooms were not added:', error);
  }
  const failed = failedOf(castId, refused);
  if (failed.length > 0) changeAsked(castId, failed);
  // The cast has gone or is going, and its tile with it.
  if (!isCasting(castId)) return;
  patchTile(castId, ({ joinFailed }) => ({
    joinFailed: [...joinFailed.filter((room) => !ips.includes(room.ip)), ...didNotJoin(refused)],
  }));
  sayJoined(ips.filter((ip) => !refused.includes(ip)));
}

/**
 * Tries a room again that did not join, at the level set for it if one was.
 * @param castId - The cast
 * @param id - The room
 */
export async function retryRoom(castId: string, id: RoomId): Promise<void> {
  const level = tileOf(castId).joinLevels[id];
  await addRooms(castId, [id], level === undefined ? {} : { [id]: level });
}

/** Adds the rooms ticked in "Add a room". */
export async function addChosen(): Promise<void> {
  const { adding } = castView.peek();
  if (adding === null) return;
  const { castId, choice, startLevels } = adding;
  // "Add a room" takes focus back; with no room left to add, the title does.
  askFocus({ id: tileId(castId) });
  patchTile(castId, ({ levels }) => ({
    fold: true,
    levels: {
      // One added again with no level set has none.
      ...Object.fromEntries(Object.entries(levels).filter(([id]) => !choice.includes(id))),
      ...handSetLevelsOf(choice, startLevels),
    },
  }));
  setAdding(null);
  await addRooms(castId, choice, startLevels);
}

/** The rooms being removed, so that a second press does nothing. */
const removing = new Set<string>();

/**
 * Takes a room out of a cast, with Undo in the Toast.
 * @param castId - The cast
 * @param ip - The room
 */
export async function removeRoom(castId: string, ip: string): Promise<void> {
  if (removing.has(ip)) return;
  removing.add(ip);
  const others = (list: readonly RowFailure[]): RowFailure[] => list.filter((f) => f.ip !== ip);
  // For Undo. Once the room has left, its level is no longer known.
  const id = roomByIp(rooms.peek(), ip)?.id;
  const level = levels.peek()[ip]?.volume;
  try {
    await removeAppCastRoom(castId, ip);
    changeAsked(castId, [ip]);
    if (!isCasting(castId)) return;
    patchTile(castId, ({ stopFailed }) => ({ stopFailed: others(stopFailed) }));
    toast.value = {
      castId,
      words: [{ key: 'room_left_cast', params: { name: roomName(ip) } }],
      onUndo: id
        ? async () => {
            askFocus({ id: tileId(castId) });
            toast.value = null;
            await addRooms(castId, [id], level === undefined ? {} : { [id]: level });
          }
        : undefined,
    };
  } catch (error) {
    if (commandErrorCode(error) === 'no_cast') return;
    log.warn(`${ip} did not stop:`, error);
    patchTile(castId, ({ stopFailed }) => ({
      stopFailed: [...others(stopFailed), { ip, dismissed: false }],
    }));
  } finally {
    removing.delete(ip);
  }
}

/**
 * The Switch "Mute this computer while casting". The state says when the system refuses it.
 * @param on - On
 */
export async function setMute(on: boolean): Promise<void> {
  appCasts.value = { ...appCasts.peek(), mute: { on, failed: false } };
  try {
    await setAppCastMute(on);
  } catch (error) {
    log.warn('The mute was not set:', error);
  }
}

/**
 * Sets and keeps "Start no louder than".
 * @param limit - The limit
 */
export function setStartLimit(limit: StartLimit): void {
  startLimit.value = limit;
  saveStartLimit(limit);
}

const keepLowDelay = (next: LowDelay): void => {
  lowDelay.value = next;
  saveLowDelay(next);
};

/**
 * Turns low delay on or off in Settings. Once on, it is chosen until the user chooses against it.
 * @param on - On
 * @returns Nothing
 */
export const setLowDelay = (on: boolean): void => keepLowDelay({ on, chosen: true });

/**
 * Chooses beside Cast whether the next casts have low delay.
 * @param chosen - They do
 * @returns Nothing
 */
export const chooseLowDelay = (chosen: boolean): void =>
  keepLowDelay({ ...lowDelay.peek(), chosen });

// ─────────────────────────────────────────────────────────────────────────────
// Starting up
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Finds out whether apps can be cast here. The system may be ready for it only after the window
 * opened: the core tells of casts only where there can be any, so hearing of them is a yes too.
 * Listens before it asks, so nothing is missed.
 */
export async function watchCanCastApps(): Promise<void> {
  try {
    await listen('app-casts-changed', () => {
      canCastApps.value = true;
    });
  } catch (error) {
    log.error('Failed to listen for the casts:', error);
  }
  const can = await getCanCastApps().catch((error) => {
    log.error('Failed to read what can be captured:', error);
    return false;
  });
  // A "no" may have been on its way while the casts were told of.
  canCastApps.value ||= can;
}

/**
 * Keeps the casts, the levels and the choice up to date for as long as the window lives.
 * Listens before it asks, so nothing is missed. Idempotent.
 */
export const startCastListener = (() => {
  let started = false;
  return async (): Promise<void> => {
    if (started) return;
    started = true;
    let told = false;
    await Promise.all([
      listen<AppCastsState>('app-casts-changed', ({ payload }) => {
        told = true;
        takeCasts(payload);
      }),
      listen<PlaybackStoppedPayload>('playback-stopped', ({ payload }) => noteLeft(payload)),
      listen<RoomVolumePayload>('room-volume-changed', ({ payload }) => {
        const { speakerIp, volume, fixed, own } = payload;
        if (isGroupLevel(speakerIp, own)) return;
        setLevel(speakerIp, { volume, ...(fixed !== undefined && { fixed }) });
      }),
      listen<RoomMutePayload>('room-mute-changed', ({ payload }) => {
        const { speakerIp, muted, own } = payload;
        if (!isGroupLevel(speakerIp, own)) setLevel(speakerIp, { muted });
      }),
    ]);
    try {
      const now = await getAppCasts();
      // An event since is newer than this answer.
      if (!told) takeCasts(now);
    } catch (error) {
      log.error('Failed to read the casts:', error);
    }

    effect(readNewLevels);
    effect(() => {
      for (const { ip, name } of rooms.value) roomNames.set(ip, name);
      const { ended } = appCasts.value;
      // After a reload the casts can be known before the rooms, which an ending names.
      if (roomNames.size > 0) tellEndings(ended);
    });
    // Rooms are chosen for the user once, when the first ones are known.
    effect(() => {
      if (rooms.value.length === 0 || castView.value.choice !== null) return;
      patchCast(({ lastRooms: last }) => ({ choice: openChoice(last, roomsNow.peek()) }));
    });

    // While the window is away, another cast may take a room chosen here.
    const heldNow = (): Set<string> =>
      new Set([...roomsNow.peek().held, ...castingSpeakers.peek()]);
    window.addEventListener('blur', () => {
      heldBefore = heldNow();
    });
    window.addEventListener('focus', () => {
      patchCast(({ choice }) => ({
        choice: choice && withoutTaken(choice, heldBefore, { ...roomsNow.peek(), held: heldNow() }),
      }));
    });
  };
})();
