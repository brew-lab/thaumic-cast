import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'bun:test';
import { effect } from '@preact/signals';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { AppCast, AppCastEnded, AppCastsState, CastableApp } from '../lib/app-casts';
import { lastApp, lastRooms, loadLowDelay, loadTiles } from '../lib/cast-memory';
import { availabilityOf } from '../lib/cast-rooms';
import type { CastView } from './cast';
import type { ToastMessage } from './store';

/** A command's answer that comes when the test says so. */
interface Answer {
  /** Answers. */
  resolve: (value?: unknown) => void;
  /** Refuses with a code. */
  reject: (code: string) => void;
}

const ROOMS = ['Bedroom', 'Kitchen', 'Office'];
const GROUPS = ROOMS.map((name, i) => ({
  id: `${name}:1`,
  name,
  coordinatorUuid: name,
  coordinatorIp: `ip-${name}`,
  members: [{ uuid: name, ip: `ip-${name}`, zoneName: name, model: `One ${i}` }],
}));
const APPS: CastableApp[] = ['Spotify', 'VLC'].map((name) => ({
  id: `${name}-now`,
  rememberKey: name,
  name,
  blocked: false,
}));

/** What the window stores: for good, and until the app quits. */
const store = new Map<string, string>();
const thisRun = new Map<string, string>();
const storageOf = (values: Map<string, string>) => ({
  getItem: (key: string) => values.get(key) ?? null,
  setItem: (key: string, value: string) => void values.set(key, value),
});
const globals: Record<string, unknown> = {
  window: globalThis,
  localStorage: storageOf(store),
  sessionStorage: storageOf(thisRun),
  document: { activeElement: null, querySelector: () => null, getElementById: () => null },
  requestAnimationFrame: () => 0,
};
const before = Object.fromEntries(
  Object.keys(globals).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)]),
);

/** Commands asked and not answered yet, by name. */
const asked: Record<string, Answer & { args: Record<string, unknown> }> = {};
const HELD = ['start_app_cast', 'add_app_cast_rooms', 'remove_app_cast_room', 'stop_app_cast'];

/** The rooms whose level was read, and how the next reads come out. */
const reads: string[] = [];
const KNOWN = { volume: 20, muted: false, fixed: false };
let readRoom = (): Promise<typeof KNOWN> => Promise.resolve(KNOWN);

/** What the core last heard of the speakers, and the casts it has. */
let transports: Record<string, string> = {};
let sessions: { streamId: string; speakerIp: string }[] = [];

/** What happens before the core says that apps cannot be cast. */
let beforeCanCast = (): Promise<void> => Promise.resolve();

/** The Toast as the store started, before the rooms were known and once they were. */
const toldFirst: (ToastMessage | null)[] = [];

/** A tile kept before the window reloaded, and the tiles it began with. */
const KEPT = { 'Winamp-cast': { fold: true } };
let firstTiles: CastView['tiles'];

let cast: typeof import('./cast');
let main: typeof import('./store');

const NOTHING: AppCastsState = { casts: [], ended: [], mute: { on: false, failed: false } };
const aCast = (name: string, rest: Partial<AppCast> = {}): AppCast => ({
  castId: `${name}-cast`,
  phase: 'casting',
  played: true,
  appId: `${name}-now`,
  rememberKey: name,
  name,
  icon: null,
  rooms: ['ip-Kitchen'],
  joining: [],
  streamId: `${name}-stream`,
  sounding: true,
  heard: true,
  lowDelay: false,
  ...rest,
});
/** A start, none of whose rooms has played. */
const aStart = (name: string, rooms: string[]): AppCast =>
  aCast(name, { phase: 'starting', played: false, rooms, joining: rooms, heard: false });
const anEnd = (name: string, rest: Partial<AppCastEnded> = {}): AppCastEnded => ({
  castId: `${name}-cast`,
  name,
  reason: 'app_closed',
  rooms: ['ip-Kitchen'],
  ...rest,
});
const state = (rest: Partial<AppCastsState> = {}): Promise<void> =>
  emit('app-casts-changed', { ...NOTHING, ...rest });
const settle = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));
const view = (): CastView => cast.castView.value;
const played = (ip: string) => ({ speakerIp: ip, success: true });

beforeAll(async () => {
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  }
  mockIPC(
    (command, args) => {
      if (HELD.includes(command)) {
        return new Promise((resolve, reject) => {
          asked[command] = {
            args: args as Record<string, unknown>,
            resolve,
            reject: (code) => reject({ code, message: code }),
          };
        });
      }
      if (command === 'get_capture_capabilities') {
        return beforeCanCast().then(() => ({ canCastApps: false }));
      }
      if (command === 'get_app_casts') return { ...NOTHING, ended: [anEnd('Winamp')] };
      if (command === 'list_castable_apps') return APPS;
      if (command === 'get_room_volume') {
        reads.push((args as { speakerIp: string }).speakerIp);
        return readRoom();
      }
      if (command === 'get_groups') return GROUPS;
      if (command === 'get_transport_states') return transports;
      if (command === 'get_playback_sessions') return sessions;
      if (command === 'get_stats') return { maxStreams: 5, port: 1, streamCount: 0 };
      if (command === 'get_network_health') return { health: 'ok', reason: null };
      if (command === 'set_drift_compensation') return { ...args, envOverride: null };
      return {};
    },
    { shouldMockEvents: true },
  );
  thisRun.set('thaumic-cast-tiles', JSON.stringify(KEPT));
  cast = await import('./cast');
  firstTiles = view().tiles;
  main = await import('./store');
  // As after a reload: the core's casts are known before its rooms.
  await cast.startCastListener();
  toldFirst.push(main.toast.value);
  main.groups.value = GROUPS;
  toldFirst.push(main.toast.value);
  await main.fetchStats();
});

afterAll(async () => {
  // The rooms are fetched 150 ms after a cast ends, which needs the mocks too.
  await new Promise((resolve) => setTimeout(resolve, 200));
  clearMocks();
  for (const [name, descriptor] of Object.entries(before)) {
    if (descriptor) Object.defineProperty(globalThis, name, descriptor);
    else Reflect.deleteProperty(globalThis, name);
  }
});

beforeEach(async () => {
  await state();
  store.clear();
  thisRun.clear();
  main.toast.value = null;
  main.castingSpeakers.value = new Set();
  main.groups.value = GROUPS;
  await cast.refreshApps();
  cast.patchCast({
    app: { key: 'Spotify', name: 'Spotify' },
    choice: ['Kitchen', 'Office'],
    startLevels: {},
    picking: false,
    adding: null,
    failure: null,
    lastRooms: [],
    tiles: {},
  });
});

describe('whether apps can be cast', () => {
  let atFirst = false;

  beforeAll(async () => {
    // The computer gets ready while the window asks, which is told "no".
    beforeCanCast = () => state();
    await cast.watchCanCastApps();
    atFirst = cast.canCastApps.value;
  });

  it('should keep the yes of the casts when a no arrives after it', () => {
    expect(atFirst).toBe(true);
  });

  it('should be a yes when the casts are told of only after the window opened', async () => {
    cast.canCastApps.value = false;
    await state();
    expect(cast.canCastApps.value).toBe(true);
  });
});

describe('a start', () => {
  const starting = aStart('Spotify', ['ip-Kitchen', 'ip-Office']);

  it('should show its tile, open, and remember the app and rooms only once it plays', async () => {
    cast.patchCast({ startLevels: { Kitchen: 45, Bedroom: 9 } });
    const start = cast.startCast();
    expect(asked.start_app_cast!.args).toEqual({
      appId: 'Spotify-now',
      rooms: [
        { uuid: 'Kitchen', ip: 'ip-Kitchen' },
        { uuid: 'Office', ip: 'ip-Office' },
      ],
      startVolume: { limit: 30, rooms: { Kitchen: 45 } },
      lowDelay: false,
    });
    await state({ casts: [starting] });
    expect(view().newest).toBe('Spotify-cast');
    expect(cast.barJob.value).toBeNull();
    expect(view().lastRooms).toEqual([]);

    await state({ casts: [{ ...starting, phase: 'casting', played: true, joining: [] }] });
    asked.start_app_cast!.resolve({
      castId: 'Spotify-cast',
      rooms: [played('ip-Kitchen'), played('ip-Office')],
    });
    await start;
    expect(view().lastRooms.map((room) => room.name)).toEqual(['Kitchen', 'Office']);
    expect(cast.barJob.value).toBe('another');
    expect(cast.spoken.value).toEqual({
      key: 'rooms_joined',
      params: { count: 2, names: ['Kitchen', 'Office'] },
    });
  });

  it('should start a room at the level set for it when it is tried again', async () => {
    await state({ casts: [aCast('Spotify')] });
    void cast.addRooms('Spotify-cast', ['Office'], { Office: 10 });
    asked.add_app_cast_rooms!.resolve([{ speakerIp: 'ip-Office', success: false }]);
    await settle();
    void cast.retryRoom('Spotify-cast', 'Office');
    expect(asked.add_app_cast_rooms!.args.startVolume).toEqual({
      limit: 30,
      rooms: { Office: 10 },
    });
    asked.add_app_cast_rooms!.resolve([played('ip-Office')]);
    await settle();
  });

  it('should keep a row for a room that did not join', async () => {
    const start = cast.startCast();
    await state({ casts: [starting] });
    asked.start_app_cast!.resolve({
      castId: 'Spotify-cast',
      rooms: [played('ip-Kitchen'), { speakerIp: 'ip-Office', success: false, error: 'x' }],
    });
    await start;
    expect(cast.tileOf('Spotify-cast').joinFailed).toEqual([{ ip: 'ip-Office', dismissed: false }]);
    expect(cast.tileOf('Spotify-cast').fold).toBe(true);
  });

  for (const first of ['the answer', 'the state']) {
    it(`should give back the picker and the reason, when ${first} comes first`, async () => {
      cast.patchCast({ startLevels: { Kitchen: 45 } });
      const start = cast.startCast();
      await state({ casts: [aCast('VLC', { rooms: ['ip-Bedroom'] }), starting] });
      expect(cast.pickerShown.value).toBe(false);
      const answer = async (): Promise<void> => {
        asked.start_app_cast!.reject('app_gone');
        await start;
      };
      const gone = (): Promise<void> => state({ casts: [aCast('VLC', { rooms: ['ip-Bedroom'] })] });
      if (first === 'the answer') {
        await answer();
        await gone();
      } else {
        await gone();
        await answer();
      }
      expect(cast.pickerShown.value).toBe(true);
      expect(view().app?.key).toBe('Spotify');
      expect(cast.chosenRooms.value).toEqual(['Kitchen', 'Office']);
      expect(view().startLevels).toEqual({ Kitchen: 45 });
      expect(view().failure?.text?.key).toBe('auto_stop_process_exited');
      expect(main.toast.value).toBeNull();
    });
  }

  it('should say the limit without a tile, and keep the choice', async () => {
    const start = cast.startCast();
    asked.start_app_cast!.reject('too_many_casts');
    await start;
    expect(view().failure?.lead).toEqual({ key: 'castbar_lead_max_sessions', params: { max: 5 } });
    expect(cast.chosenRooms.value).toEqual(['Kitchen', 'Office']);
  });

  it('should leave a room that never fetched to its Notice', async () => {
    const start = cast.startCast();
    asked.start_app_cast!.resolve({
      castId: 'Spotify-cast',
      rooms: [{ speakerIp: 'ip-Kitchen', success: false, error: 'never_fetched' }],
    });
    await start;
    expect(view().failure).toBeNull();
    expect(main.neverFetchedSpeakers.value).toEqual(['ip-Kitchen']);
    main.clearNeverFetched('ip-Kitchen');
  });

  it('should give the picker back when it is stopped, and say nothing in the bar', async () => {
    const start = cast.startCast();
    await state({ casts: [starting] });
    await state({ casts: [{ ...starting, phase: 'stopping' }] });
    // Its rooms have still not played, so nothing can be added or started yet.
    expect(cast.barJob.value).toBeNull();
    await state();
    asked.start_app_cast!.reject('stopped');
    await start;
    expect(cast.chosenRooms.value).toEqual(['Kitchen', 'Office']);
    expect(view().failure).toBeNull();
  });
});

describe('low delay', () => {
  const drift = (mode: 'on' | 'observe', monitor = true): void => {
    main.driftCompensation.value = { mode, envOverride: null };
    main.speakerMonitor.value = { enabled: monitor, envOverride: null, origin: 'file' };
  };

  beforeEach(() => {
    cast.setLowDelay(false);
    store.clear();
    drift('on');
  });

  it('should be off at first, and chosen once it is on', () => {
    expect(loadLowDelay()).toEqual({ on: false, chosen: true });
    cast.setLowDelay(true);
    expect(loadLowDelay()).toEqual({ on: true, chosen: true });
  });

  it('should keep the choice, until it is turned on again', () => {
    cast.setLowDelay(true);
    cast.chooseLowDelay(false);
    expect(cast.lowDelay.value).toEqual({ on: true, chosen: false });
    expect(loadLowDelay()).toEqual({ on: true, chosen: false });
    cast.setLowDelay(false);
    cast.setLowDelay(true);
    expect(loadLowDelay()).toEqual({ on: true, chosen: true });
  });

  it('should be offered while it is on, and drift correction too', () => {
    expect(cast.lowDelayOffered.value).toBe(false);
    cast.setLowDelay(true);
    expect(cast.lowDelayOffered.value).toBe(true);
    drift('observe');
    expect(cast.lowDelayOffered.value).toBe(false);
    drift('on', false);
    expect(cast.lowDelayOffered.value).toBe(false);
  });

  it('should be asked for as it was chosen when Cast was pressed', async () => {
    const asksWith = async (change: () => void): Promise<unknown> => {
      cast.patchCast({ app: { key: 'Spotify', name: 'Spotify' }, choice: ['Kitchen'] });
      const start = cast.startCast();
      change();
      asked.start_app_cast!.reject('app_gone');
      await start;
      return asked.start_app_cast!.args.lowDelay;
    };
    cast.setLowDelay(true);
    expect(await asksWith(() => cast.chooseLowDelay(false))).toBe(true);
    expect(await asksWith(() => cast.chooseLowDelay(true))).toBe(false);
  });

  it('should go as drift correction is turned off in Settings, and come back as it was', async () => {
    cast.setLowDelay(true);
    cast.chooseLowDelay(false);
    await main.setDriftCompensation('observe');
    expect(cast.lowDelayOffered.value).toBe(false);
    await main.setDriftCompensation('on');
    expect(cast.lowDelayOffered.value).toBe(true);
    expect(cast.lowDelay.value.chosen).toBe(false);
  });
});

describe('an ending', () => {
  it('should wait for the rooms it names, when the window has just reloaded', () => {
    expect(toldFirst[0]).toBeNull();
    expect(toldFirst[1]?.words[0]).toEqual({ key: 'cast_ended', params: { name: 'Kitchen' } });
  });

  it('should be told once, also by a state that repeats it', async () => {
    await state({ casts: [aCast('Spotify')] });
    await state({ ended: [anEnd('Spotify')] });
    expect(main.toast.value?.words[1]).toEqual({
      key: 'auto_stop_process_exited',
      params: { app: 'Spotify', name: [] },
    });
    main.toast.value = null;
    await state({ ended: [anEnd('Spotify')], mute: { on: true, failed: false } });
    expect(main.toast.value).toBeNull();
  });

  it('should be told together with another for the same reason, and not after it was dismissed', async () => {
    const slept = (name: string, room: string) => anEnd(name, { reason: 'slept', rooms: [room] });
    const spotify = slept('Spotify', 'ip-Kitchen');
    await state({ ended: [spotify] });
    await state({ ended: [spotify, slept('VLC', 'ip-Office')] });
    expect(main.toast.value?.words[0]?.params).toEqual({ name: 'Kitchen + Office' });
    main.toast.value = null;
    await state({
      ended: [spotify, slept('VLC', 'ip-Office'), slept('Winamp', 'ip-Bedroom')],
    });
    expect(main.toast.value!.words[0]?.params).toEqual({ name: 'Bedroom' });
  });

  it('should give back its app and rooms', async () => {
    cast.patchCast({ app: null, choice: ['Bedroom'] });
    await state({ casts: [aCast('Spotify', { rooms: ['ip-Kitchen', 'ip-Office'] })] });
    await state({ ended: [anEnd('Spotify')] });
    expect(view().app).toEqual({ key: 'Spotify', name: 'Spotify', id: 'Spotify-now' });
    expect(cast.chosenRooms.value).toEqual(['Kitchen', 'Office']);
    expect(cast.pickerShown.value).toBe(true);
  });

  it('should not give back a room another cast took, though nothing says yet that it plays', async () => {
    await state({ casts: [aCast('Spotify')] });
    await state({
      ended: [
        anEnd('Spotify', {
          reason: 'rooms_lost',
          lastRoom: { speakerIp: 'ip-Kitchen', reason: 'speaker_taken_over' },
        }),
      ],
    });
    expect(view().app?.key).toBe('Spotify');
    expect(cast.chosenRooms.value).toEqual([]);
  });

  it('should not give back one that was taken from it before it ended', async () => {
    const both = aCast('Spotify', { rooms: ['ip-Kitchen', 'ip-Office'] });
    await state({ casts: [both] });
    await emit('playback-stopped', {
      streamId: 'Spotify-stream',
      speakerIp: 'ip-Kitchen',
      reason: 'speaker_taken_over',
    });
    // The state's own list of rooms may lag behind.
    await state({ ended: [anEnd('Spotify')] });
    expect(cast.chosenRooms.value).toEqual(['Office']);
  });

  it('should untick a room of it that was taken while the window was away', async () => {
    await state({ casts: [aCast('Spotify')] });
    dispatchEvent(new Event('blur'));
    await state({ ended: [anEnd('Spotify')] });
    expect(cast.chosenRooms.value).toEqual(['Kitchen']);
    main.castingSpeakers.value = new Set(['ip-Kitchen']);
    dispatchEvent(new Event('focus'));
    expect(cast.chosenRooms.value).toEqual([]);
  });

  it('should leave a picker that is open under it as it is', async () => {
    await state({ casts: [aCast('Spotify'), aCast('VLC', { rooms: ['ip-Office'] })] });
    cast.openPicker();
    expect(view().app).toBeNull();
    cast.patchCast({ choice: ['Bedroom'] });
    await state({ casts: [aCast('VLC', { rooms: ['ip-Office'] })] });
    await state();
    expect(cast.pickerShown.value).toBe(true);
    expect(cast.chosenRooms.value).toEqual(['Bedroom']);
    expect(view().app).toBeNull();
  });
});

describe('the rooms of a cast', () => {
  const two = aCast('Spotify', { rooms: ['ip-Kitchen', 'ip-Office'] });
  const stopped = (reason: string): Promise<void> =>
    emit('playback-stopped', { streamId: 'Spotify-stream', speakerIp: 'ip-Kitchen', reason });

  it('should have a note for one that left by itself', async () => {
    await state({ casts: [two] });
    await stopped('source_changed');
    expect(cast.tileOf('Spotify-cast').left).toMatchObject([
      { name: 'Kitchen', key: 'speaker_removed_source_changed' },
    ]);
  });

  it('should have none for one the user took out, or gave to a newer cast', async () => {
    await state({ casts: [two] });
    await stopped('user_removed');
    await state({ casts: [two, aStart('VLC', ['ip-Kitchen'])] });
    await stopped('speaker_taken_over');
    expect(cast.tileOf('Spotify-cast').left).toEqual([]);
  });

  it('should have none for the last one, whose loss is the end of the cast', async () => {
    await state({ casts: [aCast('Spotify')] });
    await stopped('source_changed');
    expect(cast.tileOf('Spotify-cast').left).toEqual([]);
  });

  it('should count as held while they are being added', async () => {
    await state({ casts: [aCast('Spotify')] });
    const adding = cast.addRooms('Spotify-cast', ['Office'], {});
    await state({ casts: [{ ...two, joining: ['ip-Office'] }] });
    expect(cast.roomsNow.value.held.has('ip-Office')).toBe(true);
    await state({ casts: [aCast('Spotify')] });
    asked.add_app_cast_rooms!.resolve([{ speakerIp: 'ip-Office', success: false, error: 'x' }]);
    await adding;
    expect(cast.roomsNow.value.held.has('ip-Office')).toBe(false);
    expect(cast.tileOf('Spotify-cast').joinFailed).toEqual([{ ip: 'ip-Office', dismissed: false }]);
  });

  it('should come back at the level they had, on Undo', async () => {
    await state({ casts: [two] });
    await settle();
    await emit('room-volume-changed', { speakerIp: 'ip-Kitchen', volume: 61, own: true });
    const removing = cast.removeRoom('Spotify-cast', 'ip-Kitchen');
    asked.remove_app_cast_room!.resolve();
    await removing;
    await state({ casts: [{ ...two, rooms: ['ip-Office'] }] });
    const undo = main.toast.value!.onUndo!();
    expect(asked.add_app_cast_rooms!.args.startVolume).toEqual({
      limit: 30,
      rooms: { Kitchen: 61 },
    });
    asked.add_app_cast_rooms!.resolve([played('ip-Kitchen')]);
    await undo;
  });

  it('should keep that level when they are seen to leave before the answer', async () => {
    const [bedroom, kitchen, office] = GROUPS;
    main.groups.value = [
      bedroom!,
      { ...office!, members: [...office!.members, ...kitchen!.members] },
    ];
    await state({ casts: [two] });
    await settle();
    await emit('room-volume-changed', { speakerIp: 'ip-Kitchen', volume: 61, own: true });
    const removing = cast.removeRoom('Spotify-cast', 'ip-Kitchen');
    await state({ casts: [{ ...two, rooms: ['ip-Office'] }] });
    asked.remove_app_cast_room!.resolve();
    await removing;
    const undo = main.toast.value!.onUndo!();
    expect(asked.add_app_cast_rooms!.args.startVolume).toEqual({
      limit: 30,
      rooms: { Kitchen: 61 },
    });
    asked.add_app_cast_rooms!.resolve([played('ip-Kitchen')]);
    await undo;
  });

  it('should have no Undo once their cast is going', async () => {
    await state({ casts: [two] });
    const removing = cast.removeRoom('Spotify-cast', 'ip-Kitchen');
    asked.remove_app_cast_room!.resolve();
    await removing;
    const undo = main.toast.value!.onUndo!;
    await state({ casts: [{ ...two, rooms: ['ip-Office'], phase: 'stopping' }] });
    expect(main.toast.value).toBeNull();
    await state();
    await undo();
    expect(view().tiles).toEqual({});
  });

  it('should not be said to have left a cast that went before the answer', async () => {
    await state({ casts: [two] });
    const removing = cast.removeRoom('Spotify-cast', 'ip-Kitchen');
    await state();
    asked.remove_app_cast_room!.resolve();
    await removing;
    expect(main.toast.value).toBeNull();
    expect(view().tiles).toEqual({});
  });

  it('should title it once they play, not while they join', async () => {
    // Known from the core alone, so it holds after a reload too.
    const joining = { ...two, joining: ['ip-Office'] };
    await state({ casts: [joining] });
    expect(cast.playingRooms(joining)).toEqual(['ip-Kitchen']);
    expect(cast.titleRooms(joining)).toEqual(['ip-Kitchen']);
    expect(cast.titleRooms(two)).toEqual(['ip-Kitchen', 'ip-Office']);
  });

  it('should title a start with all it asked for', async () => {
    const start = aStart('Spotify', two.rooms);
    await state({ casts: [start] });
    expect(cast.titleRooms(start)).toEqual(['ip-Kitchen', 'ip-Office']);
  });

  it('should forget the level of a room that joins a Sonos group', async () => {
    expect(cast.levelAt('ip-Bedroom').volume).toBe(20);
    const [bedroom, kitchen, office] = GROUPS;
    const joined = { ...kitchen!, members: [...kitchen!.members, ...bedroom!.members] };
    main.groups.value = [joined, office!];
    await settle();
    expect(cast.levelAt('ip-Bedroom').volume).toBeUndefined();
    main.groups.value = GROUPS;
    await settle();
    expect(cast.levelAt('ip-Bedroom').volume).toBe(20);
  });

  it('should have a level that is read again after a read that failed', async () => {
    readRoom = () => Promise.reject(new Error('no answer'));
    await state({ casts: [two] });
    await settle();
    readRoom = () => Promise.resolve(KNOWN);
    reads.length = 0;
    // As the 30-second fetch does.
    main.groups.value = [...GROUPS];
    await settle();
    expect(reads.sort()).toEqual(['ip-Kitchen', 'ip-Office']);
    main.groups.value = [...GROUPS];
    await settle();
    expect(reads).toHaveLength(2);
  });

  it('should keep a level that was set while an older one was being read', async () => {
    let answer: (level: typeof KNOWN) => void = () => undefined;
    readRoom = () => new Promise((resolve) => (answer = resolve));
    await state({ casts: [aCast('Spotify')] });
    await emit('room-volume-changed', { speakerIp: 'ip-Kitchen', volume: 55, own: true });
    answer({ ...KNOWN, muted: true });
    readRoom = () => Promise.resolve(KNOWN);
    await settle();
    expect(cast.levelAt('ip-Kitchen')).toEqual({ volume: 55, muted: true, fixed: false });
  });

  it('should say which one would not stop', async () => {
    await state({ casts: [two] });
    const removing = cast.removeRoom('Spotify-cast', 'ip-Kitchen');
    asked.remove_app_cast_room!.reject('still_playing');
    await removing;
    expect(cast.tileOf('Spotify-cast').stopFailed).toEqual([
      { ip: 'ip-Kitchen', dismissed: false },
    ]);
    expect(main.toast.value).toBeNull();
  });

  it("should not take a Sonos group's level for a room's own", async () => {
    await state({ casts: [two] });
    await settle();
    await emit('room-volume-changed', { speakerIp: 'ip-Kitchen', volume: 70, own: false });
    expect(cast.levelAt('ip-Kitchen').volume).toBe(20);
  });
});

describe('the last cast', () => {
  const ips = (names: string[]): string[] => names.map((name) => `ip-${name}`);
  const on = (...names: string[]): Promise<void> =>
    state({ casts: [aCast('Spotify', { rooms: ips(names) })] });
  const stopping = (...names: string[]): Promise<void> =>
    state({ casts: [aCast('Spotify', { rooms: ips(names), phase: 'stopping' })] });
  const answer = (name: string, success = true) => ({ ...played(`ip-${name}`), success });
  /** The names of its rooms, as the window has them and as a new one would read them. */
  const last = (): string[] => {
    const names = view().lastRooms.map((room) => room.name);
    expect(lastRooms().map((room) => room.name)).toEqual(names);
    return names;
  };
  /** Casts to Kitchen and Office, which answer `office`. */
  const start = async (office = true): Promise<void> => {
    const starting = cast.startCast();
    await state({ casts: [aStart('Spotify', ips(['Kitchen', 'Office']))] });
    await (office ? on('Kitchen', 'Office') : on('Kitchen'));
    asked.start_app_cast!.resolve({
      castId: 'Spotify-cast',
      rooms: [answer('Kitchen'), answer('Office', office)],
    });
    await starting;
  };
  const add = async (name: string, success = true): Promise<void> => {
    const adding = cast.addRooms('Spotify-cast', [name], {});
    asked.add_app_cast_rooms!.resolve([answer(name, success)]);
    await adding;
  };
  const remove = async (name: string): Promise<void> => {
    const removing = cast.removeRoom('Spotify-cast', `ip-${name}`);
    asked.remove_app_cast_room!.resolve();
    await removing;
  };

  it('should have the rooms added to it and not those taken out', async () => {
    await start();
    await add('Bedroom');
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);

    await remove('Kitchen');
    expect(last()).toEqual(['Office', 'Bedroom']);

    const undo = main.toast.value!.onUndo!();
    asked.add_app_cast_rooms!.resolve([answer('Kitchen')]);
    await undo;
    expect(last()).toEqual(['Office', 'Bedroom', 'Kitchen']);
  });

  it('should be what the picker comes back with', async () => {
    await start();
    await add('Bedroom');
    await on('Kitchen', 'Bedroom');
    await state();
    expect(view().choice).toEqual(['Kitchen', 'Office', 'Bedroom']);
  });

  it('should have a room that was still joining as the cast ended', async () => {
    await start();
    const adding = cast.addRooms('Spotify-cast', ['Bedroom'], {});
    await state();
    expect(view().choice).toEqual(['Kitchen', 'Office', 'Bedroom']);
    asked.add_app_cast_rooms!.reject('no_cast');
    await adding;
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);
  });

  it('should come back with the start level set last for each room', async () => {
    const addAt = async (name: string, startLevels: Record<string, number>): Promise<void> => {
      cast.setAdding('Spotify-cast');
      cast.patchAdding(() => ({ choice: [name], startLevels }));
      const adding = cast.addChosen();
      asked.add_app_cast_rooms!.resolve([answer(name)]);
      await adding;
    };
    cast.patchCast({ startLevels: { Kitchen: 45, Office: 20 } });
    await start();
    await addAt('Bedroom', { Bedroom: 50 });
    await remove('Office');
    await addAt('Office', {});
    await state();
    expect(view().startLevels).toEqual({ Kitchen: 45, Bedroom: 50 });
  });

  it('should come back without the level that Undo gave a room', async () => {
    await start();
    await settle();
    await emit('room-volume-changed', { speakerIp: 'ip-Kitchen', volume: 61, own: true });
    await remove('Kitchen');
    const undo = main.toast.value!.onUndo!();
    asked.add_app_cast_rooms!.resolve([answer('Kitchen', false)]);
    await undo;
    const retry = cast.retryRoom('Spotify-cast', 'Kitchen');
    expect(asked.add_app_cast_rooms!.args.startVolume).toEqual({
      limit: 30,
      rooms: { Kitchen: 61 },
    });
    asked.add_app_cast_rooms!.resolve([answer('Kitchen')]);
    await retry;
    await state();
    expect(view().choice).toEqual(['Office', 'Kitchen']);
    expect(view().startLevels).toEqual({});
  });

  it('should have a room that did not join only once it plays', async () => {
    await start(false);
    await add('Bedroom', false);
    expect(last()).toEqual(['Kitchen']);

    await on('Kitchen', 'Office');
    expect(last()).toEqual(['Kitchen', 'Office']);
    expect(cast.tileOf('Spotify-cast').joinFailed).toEqual([
      { ip: 'ip-Bedroom', dismissed: false },
    ]);
  });

  it('should keep a room that left by itself, until it is refused', async () => {
    await start();
    await on('Kitchen');
    await add('Bedroom');
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);

    await add('Office', false);
    expect(last()).toEqual(['Kitchen', 'Bedroom']);
  });

  it('should have every room of a start that Stop cut short', async () => {
    const starting = cast.startCast();
    await state({ casts: [aStart('Spotify', ips(['Kitchen', 'Office']))] });
    await stopping('Kitchen');
    asked.start_app_cast!.resolve({
      castId: 'Spotify-cast',
      rooms: [answer('Kitchen'), answer('Office', false)],
    });
    await starting;
    expect(last()).toEqual(['Kitchen', 'Office']);
    expect(cast.tileOf('Spotify-cast').joinFailed).toEqual([]);
  });

  it('should have what was added and taken out just before Stop', async () => {
    await start();
    const removing = cast.removeRoom('Spotify-cast', 'ip-Kitchen');
    const adding = cast.addRooms('Spotify-cast', ['Bedroom'], {});
    await stopping('Kitchen', 'Office');
    asked.remove_app_cast_room!.resolve();
    asked.add_app_cast_rooms!.resolve([answer('Bedroom')]);
    await Promise.all([removing, adding]);
    expect(last()).toEqual(['Office', 'Bedroom']);
  });

  it('should stay as it was when the last room playing is taken out', async () => {
    await start();
    await on('Office');
    await remove('Office');
    expect(last()).toEqual(['Kitchen', 'Office']);
  });

  it('should be the rooms that play once none that was asked for is left', async () => {
    await start();
    await on('Kitchen', 'Office', 'Bedroom');
    await remove('Kitchen');
    await on('Office', 'Bedroom');
    expect(last()).toEqual(['Office']);
    await remove('Office');
    expect(last()).toEqual(['Bedroom']);
  });

  /** Spotify plays in Kitchen and Office, Office is taken from it, and Bedroom is added. */
  const loseOffice = async (...others: AppCast[]): Promise<void> => {
    await start();
    await state({ casts: [aCast('Spotify', { rooms: ips(['Kitchen', 'Office']) }), ...others] });
    await emit('playback-stopped', {
      streamId: 'Spotify-stream',
      speakerIp: 'ip-Office',
      reason: 'speaker_taken_over',
    });
    await on('Kitchen');
    await add('Bedroom');
  };

  it('should keep a room that someone else took', async () => {
    await loseOffice();
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);
  });

  it('should lose a room moved to another cast here', async () => {
    await loseOffice(aCast('VLC', { rooms: ['ip-Office'], joining: ['ip-Office'] }));
    expect(last()).toEqual(['Kitchen', 'Bedroom']);
  });

  it('should not follow a cast while one that began later runs', async () => {
    await start();
    const spotify = aCast('Spotify', { rooms: ips(['Kitchen', 'Office']) });
    await state({ casts: [spotify, aCast('VLC', { rooms: ['ip-Bedroom'] })] });
    await remove('Office');
    expect(last()).toEqual(['Kitchen', 'Office']);

    await on('Kitchen');
    await add('Bedroom');
    expect(last()).toEqual(['Kitchen', 'Bedroom']);
  });

  it('should follow a cast while a later one is only starting', async () => {
    await start();
    const spotify = aCast('Spotify', { rooms: ips(['Kitchen', 'Office']) });
    await state({ casts: [spotify, aStart('VLC', ['ip-Bedroom'])] });
    await remove('Office');
    expect(last()).toEqual(['Kitchen']);
  });

  it('should lose a room that an older cast takes from it', async () => {
    await start();
    const vlc = aCast('VLC', { rooms: ['ip-Bedroom', 'ip-Office'], joining: ['ip-Office'] });
    await state({ casts: [vlc, aCast('Spotify', { rooms: ips(['Kitchen', 'Office']) })] });
    await emit('playback-stopped', {
      streamId: 'Spotify-stream',
      speakerIp: 'ip-Office',
      reason: 'speaker_taken_over',
    });
    expect(last()).toEqual(['Kitchen']);
  });

  /** The window forgets its tiles, and reads what it stored. */
  const reload = (): void => cast.patchCast({ tiles: loadTiles() });

  it('should keep a room that left by itself when the window reloads', async () => {
    await start();
    await on('Kitchen');
    reload();
    await add('Bedroom');
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);
  });

  it('should have a room that was still joining when the window reloads', async () => {
    await start();
    void cast.addRooms('Spotify-cast', ['Bedroom'], {});
    reload();
    await on('Kitchen', 'Office', 'Bedroom');
    await state();
    expect(view().choice).toEqual(['Kitchen', 'Office', 'Bedroom']);
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);
  });

  it('should know the start levels and the refused rooms when the window reloads', async () => {
    expect<object>(firstTiles).toEqual(KEPT);
    cast.patchCast({ startLevels: { Kitchen: 45 } });
    await start();
    await add('Bedroom', false);
    reload();
    await on('Kitchen', 'Office', 'Bedroom');
    await state();
    expect(view().choice).toEqual(['Kitchen', 'Office', 'Bedroom']);
    expect(view().startLevels).toEqual({ Kitchen: 45 });
  });

  it('should have a refused room that joined before the reloaded window knew its rooms', async () => {
    await start();
    await add('Bedroom', false);
    reload();
    main.groups.value = [];
    await on('Kitchen', 'Office', 'Bedroom');
    main.groups.value = GROUPS;
    await on('Kitchen', 'Office', 'Bedroom');
    expect(last()).toEqual(['Kitchen', 'Office', 'Bedroom']);
  });

  it('should not have a room that joined in the Sonos app when the window reloads', async () => {
    await start();
    await on('Kitchen', 'Office', 'Bedroom');
    reload();
    await remove('Kitchen');
    expect(last()).toEqual(['Office']);
    await state();
    expect(view().choice).toEqual(['Office']);
  });

  it('should leave nothing of a cast that is over, nor of any once the app quits', async () => {
    await start();
    await state({ casts: [aCast('VLC')] });
    const adding = cast.addRooms('VLC-cast', ['Bedroom'], {});
    asked.add_app_cast_rooms!.resolve([answer('Bedroom')]);
    await adding;
    expect([...thisRun.values()].join()).toContain('VLC-cast');
    expect([...thisRun.values()].join()).not.toContain('Spotify-cast');
    expect([...store.values()].join()).not.toContain('-cast');
  });

  it('should go by the rooms that play when the window reloaded during the start', async () => {
    await state({
      casts: [aCast('Spotify', { rooms: ips(['Kitchen', 'Office']), joining: ['ip-Office'] })],
    });
    await add('Bedroom');
    expect(last()).toEqual(['Kitchen', 'Bedroom']);
    expect(lastApp()).toEqual({ key: 'Spotify', name: 'Spotify' });
  });
});

describe('"Add a room"', () => {
  const vlc = aCast('VLC', { rooms: ['ip-Bedroom'] });
  const starting = aStart('Spotify', ['ip-Kitchen']);

  it('should keep its levels apart from those of a start that fails meanwhile', async () => {
    await state({ casts: [vlc] });
    cast.patchCast({ picking: true, choice: ['Kitchen'], startLevels: { Kitchen: 45 } });
    const start = cast.startCast();
    await state({ casts: [vlc, starting] });
    cast.setAdding('VLC-cast');
    cast.patchAdding(() => ({ choice: ['Office'], startLevels: { Office: 5 } }));
    await state({ casts: [vlc] });
    asked.start_app_cast!.reject('app_gone');
    await start;

    const adding = cast.addChosen();
    expect(asked.add_app_cast_rooms!.args.startVolume).toEqual({ limit: 30, rooms: { Office: 5 } });
    expect(cast.pickerShown.value).toBe(true);
    expect(view().startLevels).toEqual({ Kitchen: 45 });
    asked.add_app_cast_rooms!.resolve([played('ip-Office')]);
    await adding;
  });

  it('should shut as soon as its cast stops', async () => {
    await state({ casts: [vlc] });
    cast.setAdding('VLC-cast');
    expect(cast.barJob.value).toBe('add');
    await state({ casts: [{ ...vlc, phase: 'stopping' }] });
    expect(cast.barJob.value).toBe('another');
  });
});

describe('a room that plays something else', () => {
  it('should not read as free between two tracks here, though the Rooms page says so', () => {
    const kitchen = cast.rooms.value.find((room) => room.name === 'Kitchen')!;
    const reads = () => availabilityOf(kitchen, cast.roomsNow.value);
    main.updateTransportState('ip-Kitchen', 'Playing');
    expect(reads()).toBe('in_use');
    main.updateTransportState('ip-Kitchen', 'Transitioning');
    expect(reads()).toBe('in_use');
    expect(main.transportStates.value['ip-Kitchen']).toBe('Transitioning');
  });

  it('should not be chosen as the first rooms and what they do arrive together', async () => {
    transports = { 'ip-Bedroom': 'Playing' };
    main.groups.value = [];
    cast.patchCast({ choice: null });
    await main.fetchGroups();
    expect(view().choice).toEqual(['Kitchen']);
    transports = {};
    await main.fetchGroups();
  });
});

describe('a room whose cast has stopped', () => {
  it('should read as free at once, though the speaker still says it plays', async () => {
    const office = cast.rooms.value.find((room) => room.name === 'Office')!;
    const seen: string[] = [];
    const stop = effect(() => void seen.push(availabilityOf(office, cast.roomsNow.value)));
    transports = { 'ip-Office': 'Playing' };
    sessions = [{ streamId: 'tab-stream', speakerIp: 'ip-Office' }];
    await main.fetchGroups();
    main.forgetStreams(['tab-stream']);
    sessions = [];
    await main.fetchGroups();
    stop();
    expect(new Set(seen)).toEqual(new Set(['available', 'casting']));
    expect(seen.at(-1)).toBe('available');
    transports = {};
    await main.fetchGroups();
  });
});

describe('what has not changed', () => {
  it('should leave the page alone when the list of apps is the same', async () => {
    const before = view();
    const offered = cast.offeredApps.value;
    await cast.refreshApps();
    expect(view()).toBe(before);
    expect(cast.offeredApps.value).toBe(offered);
  });

  it('should leave the rooms alone when only the page or a sound changed', async () => {
    await state({ casts: [aCast('Spotify')] });
    const before = cast.roomsNow.value;
    cast.patchCast({ query: 'kit' });
    await state({ casts: [aCast('Spotify', { sounding: false })] });
    expect(cast.roomsNow.value).toBe(before);
    await state();
    expect(cast.roomsNow.value).not.toBe(before);
  });
});
