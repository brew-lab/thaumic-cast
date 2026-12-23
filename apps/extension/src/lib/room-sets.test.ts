import { beforeEach, describe, expect, it } from 'bun:test';
import { EMPTY_ROOM_SETS, parseRoomSets, type Room, type RoomSets } from '@thaumic-cast/protocol';

import { chromeStorageData, resetChromeStub } from '../test-support/chrome-stub';
import {
  LEGACY_SELECTION_KEY,
  ROOM_SETS_KEY,
  checkSetName,
  loadRoomSets,
  migrateSelection,
  recordLastCast,
  removeRoomSet,
  renameRoomSet,
  restoreRoomSet,
  saveRoomSet,
} from './room-sets';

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

beforeEach(() => {
  resetChromeStub();
});

describe('migrateSelection', () => {
  it('should map each old IP to its room, dropping unknown IPs and repeats', () => {
    expect(
      migrateSelection(['192.168.1.12', '10.0.0.9', '192.168.1.10', '192.168.1.12'], ROOMS),
    ).toEqual([ref(STUDY), ref(KITCHEN)]);
  });
});

describe('loadRoomSets', () => {
  it('should move the old selection into Last cast once, and remove it', async () => {
    chromeStorageData.local[LEGACY_SELECTION_KEY] = { selectedIps: ['192.168.1.11'] };

    const sets = await loadRoomSets(ROOMS);

    expect(sets.lastCast).toEqual([ref(PATIO)]);
    expect(chromeStorageData.local[ROOM_SETS_KEY]).toEqual(sets);
    expect(chromeStorageData.local[LEGACY_SELECTION_KEY]).toBeUndefined();
  });

  it('should not migrate before rooms are known', async () => {
    chromeStorageData.local[LEGACY_SELECTION_KEY] = { selectedIps: ['192.168.1.11'] };

    expect(await loadRoomSets([])).toEqual(EMPTY_ROOM_SETS);
    expect(chromeStorageData.local[LEGACY_SELECTION_KEY]).toBeDefined();
    expect(chromeStorageData.local[ROOM_SETS_KEY]).toBeUndefined();
  });

  it('should keep stored sets and never migrate over them', async () => {
    const stored: RoomSets = { version: 1, lastCast: [ref(KITCHEN)], saved: [] };
    chromeStorageData.local[ROOM_SETS_KEY] = stored;
    chromeStorageData.local[LEGACY_SELECTION_KEY] = { selectedIps: ['192.168.1.11'] };

    expect(await loadRoomSets(ROOMS)).toEqual(stored);
  });

  it('should start empty with no old selection', async () => {
    expect(await loadRoomSets(ROOMS)).toEqual(EMPTY_ROOM_SETS);
  });
});

describe('recordLastCast and saveRoomSet', () => {
  it('should record Last cast and keep the saved sets', async () => {
    await saveRoomSet(' Downstairs ', [ref(KITCHEN), ref(PATIO)]);
    await recordLastCast([ref(STUDY)]);

    const sets = parseRoomSets(chromeStorageData.local[ROOM_SETS_KEY]);
    expect(sets?.lastCast).toEqual([ref(STUDY)]);
    expect(sets?.saved.map((s) => s.name)).toEqual(['Downstairs']);
  });

  it('should refuse a set with no name', async () => {
    expect(await saveRoomSet('   ', [ref(KITCHEN)])).toEqual({ error: 'set_name_required' });
    expect(checkSetName(' Up ')).toEqual({ name: 'Up' });
    expect(chromeStorageData.local[ROOM_SETS_KEY]).toBeUndefined();
  });

  it('should show a new set once though its storage change arrives before the save resolves', async () => {
    // The popup shows the sets a storage change carries (another popup, the
    // background) and then what the save resolves with. Chrome may fire the
    // change first; the save must not add the set to what is shown again.
    let shown: RoomSets = EMPTY_ROOM_SETS;
    const listener = (changes: Record<string, chrome.storage.StorageChange>): void => {
      const parsed = parseRoomSets(changes[ROOM_SETS_KEY]?.newValue);
      if (parsed) shown = parsed;
    };
    chrome.storage.local.onChanged.addListener(listener);
    try {
      const result = await saveRoomSet('guff', [ref(KITCHEN), ref(PATIO)]);
      if ('error' in result) throw new Error(result.error);
      expect(shown.saved.map((s) => s.name)).toEqual(['guff']);
      shown = result.sets;
    } finally {
      chrome.storage.local.onChanged.removeListener(listener);
    }

    expect(shown.saved.map((s) => s.name)).toEqual(['guff']);
  });

  it('should not record an empty cast', async () => {
    await recordLastCast([]);
    expect(chromeStorageData.local[ROOM_SETS_KEY]).toBeUndefined();
  });
});

describe('renameRoomSet, removeRoomSet and restoreRoomSet', () => {
  /**
   * Saves sets named in order.
   * @param names - Their names
   * @returns Their ids
   */
  async function saveAll(...names: string[]): Promise<string[]> {
    const ids: string[] = [];
    for (const name of names) {
      const result = await saveRoomSet(name, [ref(KITCHEN)]);
      if ('error' in result) throw new Error(result.error);
      ids.push(result.set.id);
    }
    return ids;
  }
  const names = () =>
    parseRoomSets(chromeStorageData.local[ROOM_SETS_KEY])?.saved.map((s) => s.name);

  it('should rename a set, trimmed, and keep its place', async () => {
    const [, middle] = await saveAll('Up', 'Down', 'Out');
    const result = await renameRoomSet(middle, ' Downstairs ');
    expect('sets' in result && result.sets.saved.map((s) => s.name)).toEqual([
      'Up',
      'Downstairs',
      'Out',
    ]);
    expect(names()).toEqual(['Up', 'Downstairs', 'Out']);
  });

  it('should refuse an empty name and leave the set as it was', async () => {
    const [id] = await saveAll('Up');
    expect(await renameRoomSet(id, '  ')).toEqual({ error: 'set_name_required' });
    expect(names()).toEqual(['Up']);
  });

  it('should remove a set at once and put it back at its place on Undo', async () => {
    const [, middle] = await saveAll('Up', 'Down', 'Out');
    await recordLastCast([ref(STUDY)]);
    const { removed, sets } = await removeRoomSet(middle);
    expect(removed?.index).toBe(1);
    expect(sets.saved.map((s) => s.name)).toEqual(['Up', 'Out']);
    expect(sets.lastCast).toEqual([ref(STUDY)]);
    if (!removed) throw new Error('nothing removed');
    expect((await restoreRoomSet(removed)).saved.map((s) => s.name)).toEqual(['Up', 'Down', 'Out']);
    // A second Undo changes nothing.
    await restoreRoomSet(removed);
    expect(names()).toEqual(['Up', 'Down', 'Out']);
  });

  it('should remove nothing for a set already gone', async () => {
    await saveAll('Up');
    const { removed, sets } = await removeRoomSet('gone');
    expect(removed).toBeNull();
    expect(sets.saved.map((s) => s.name)).toEqual(['Up']);
  });
});
