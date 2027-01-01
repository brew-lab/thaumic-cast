import { describe, expect, it } from 'bun:test';
import { roomsOf, type SonosStateSnapshot, type ZoneGroup } from '@thaumic-cast/protocol';
import {
  availabilityOf,
  castName,
  describeMedia,
  openChoice,
  returnedChoice,
  roomsLine,
  toggled,
  withoutTaken,
  type RoomsNow,
} from './cast-rooms';
import { listFormat } from './words';

const NAMES = ['Bedroom', 'Kitchen', 'Office', 'Patio'];
const ip = (name: string): string => `10.0.0.${NAMES.indexOf(name) + 1}`;
const list = listFormat('en');

/**
 * Rooms by themselves, but for those listed as one Sonos group.
 * @param now - The group, the rooms playing something, casting, and on their way into a cast
 * @param now.together - The rooms of one group, its coordinator first
 * @param now.playing - The rooms playing
 * @param now.casting - The rooms a cast plays in
 * @param now.held - The rooms held by a cast of this window
 * @param now.casts - The rooms of each cast; one cast of the held rooms when left out
 * @returns What the rules read
 */
function house({
  together = [],
  playing = [],
  casting = [],
  held = [],
  casts = held.length > 0 ? [held] : [],
}: {
  together?: string[];
  playing?: string[];
  casting?: string[];
  held?: string[];
  casts?: string[][];
} = {}): RoomsNow {
  const alone = NAMES.filter((name) => !together.includes(name)).map((name) => [name]);
  const groups: ZoneGroup[] = [...(together.length > 0 ? [together] : []), ...alone].map(
    (names) => ({
      id: names.join(),
      name: names.join(' + '),
      coordinatorUuid: names[0]!,
      coordinatorIp: ip(names[0]!),
      members: names.map((name) => ({ uuid: name, ip: ip(name), zoneName: name, model: 'One' })),
    }),
  );
  const sonos: SonosStateSnapshot = {
    groups,
    transportStates: Object.fromEntries(playing.map((name) => [ip(name), 'Playing'])),
    groupVolumes: {},
    groupMutes: {},
    groupVolumeFixed: {},
    sessions: [],
  };
  return {
    rooms: roomsOf(groups),
    sonos,
    casting: casting.map(ip),
    held: new Set(held.map(ip)),
    casts: casts.map((names) => ({ ips: names.map(ip) })),
  };
}

const refs = (...names: string[]) => names.map((name) => ({ id: name, name }));
const roomIn = (now: RoomsNow, name: string) => now.rooms.find((room) => room.name === name)!;

describe('availabilityOf', () => {
  it('should count a room on its way into a cast as casting, though it plays nothing yet', () => {
    const now = house({ held: ['Kitchen'] });
    expect(availabilityOf(roomIn(now, 'Kitchen'), now)).toBe('casting');
  });

  it('should count it by its own address, not for the group it is still in', () => {
    const now = house({ together: ['Kitchen', 'Office'], held: ['Kitchen'] });
    expect(availabilityOf(roomIn(now, 'Office'), now)).toBe('available');
  });

  it('should count a room of a browser cast as casting', () => {
    const now = house({ casting: ['Patio'], playing: ['Patio'] });
    expect(availabilityOf(roomIn(now, 'Patio'), now)).toBe('casting');
  });

  it('should say in use for a room that plays something else', () => {
    const now = house({ playing: ['Patio'] });
    expect(availabilityOf(roomIn(now, 'Patio'), now)).toBe('in_use');
  });
});

describe('openChoice', () => {
  it('should choose the rooms of the last cast', () => {
    expect(openChoice(refs('Kitchen', 'Office'), house())).toEqual(['Kitchen', 'Office']);
  });

  it('should leave out a room another cast holds, or is about to', () => {
    const last = refs('Kitchen', 'Office');
    expect(openChoice(last, house({ held: ['Kitchen'] }))).toEqual(['Office']);
    expect(openChoice(last, house({ casting: ['Office'] }))).toEqual(['Kitchen']);
  });

  it('should choose the first free room when none of the last ones is', () => {
    expect(openChoice(refs('Kitchen'), house({ held: ['Kitchen', 'Bedroom'] }))).toEqual([
      'Office',
    ]);
  });

  it('should choose none when every room is held', () => {
    expect(openChoice(refs('Kitchen'), house({ held: NAMES }))).toEqual([]);
  });
});

describe('returnedChoice', () => {
  it('should give back the rooms the cast had, but not one another cast holds', () => {
    const had = [ip('Kitchen'), ip('Office'), 'unplugged'];
    expect(returnedChoice(had, house())).toEqual(['Kitchen', 'Office']);
    expect(returnedChoice(had, house({ held: ['Office'] }))).toEqual(['Kitchen']);
  });

  it('should tick nothing in their place', () => {
    expect(returnedChoice([ip('Kitchen')], house({ held: ['Kitchen'] }))).toEqual([]);
  });
});

describe('describeMedia', () => {
  it('should give the title, then who it is by and where it comes from', () => {
    const media = {
      title: 'Harvest Moon',
      artist: 'Neil Young',
      source: 'YouTube',
      wholeBrowser: false,
    };
    expect(describeMedia(media)).toEqual({ name: 'Harvest Moon', detail: 'Neil Young · YouTube' });
    expect(describeMedia({ ...media, artist: null }).detail).toBe('YouTube');
  });

  it('should name a page without a title by its site, and say nothing with neither', () => {
    expect(
      describeMedia({ title: null, artist: null, source: 'YouTube', wholeBrowser: false }),
    ).toEqual({
      name: 'YouTube',
    });
    expect(describeMedia(undefined).name).toBeUndefined();
  });

  it('should call a whole browser that, and not by the tab it was started from', () => {
    const tab = { title: 'The news', artist: null, source: 'chrome.exe', wholeBrowser: true };
    const cast = { ips: [], ...describeMedia(tab) };
    expect(castName(cast, (key) => key)).toBe('whole_browser');
    expect(cast.detail).toBeUndefined();
  });
});

describe('withoutTaken', () => {
  it('should untick a room taken since, and keep one the user ticked while it was held', () => {
    const now = house({ held: ['Kitchen', 'Office'] });
    expect(withoutTaken(['Kitchen', 'Office', 'Patio'], new Set([ip('Office')]), now)).toEqual([
      'Office',
      'Patio',
    ]);
  });
});

describe('toggled', () => {
  it('should keep the order chosen', () => {
    expect(toggled(['Office'], 'Kitchen', true)).toEqual(['Office', 'Kitchen']);
    expect(toggled(['Office', 'Kitchen'], 'Office', false)).toEqual(['Kitchen']);
  });
});

describe('roomsLine', () => {
  it('should name the rooms when a cast to them does nothing else', () => {
    expect(roomsLine(['Kitchen', 'Office'], house(), list)).toEqual([
      { key: 'cast_plays_in', params: { names: 'Kitchen and Office' } },
    ]);
  });

  it('should name them all before what happens to one, as their list may be out of view', () => {
    expect(roomsLine(['Kitchen', 'Patio'], house({ playing: ['Patio'] }), list)).toEqual([
      { key: 'cast_plays_in', params: { names: 'Kitchen and Patio' } },
      { key: 'hint_replace_source', params: { count: 1, names: 'Patio' } },
    ]);
  });

  it('should say that the cast is to have low delay', () => {
    expect(roomsLine(['Kitchen'], house(), list, true)).toEqual([
      { key: 'cast_plays_in_low_delay', params: { names: 'Kitchen' } },
    ]);
  });

  it("should say only that a room leaves its cast, not the cast's own Sonos group", () => {
    const cast = ['Kitchen', 'Office'];
    const now = house({ together: cast, casting: cast, held: cast, playing: ['Kitchen'] });
    expect(roomsLine(['Kitchen'], now, list)).toEqual([
      { key: 'hint_replace_cast', params: { count: 1, names: 'Kitchen' } },
    ]);
  });

  it('should say that a cast ends when it keeps no room', () => {
    const now = house({ casting: ['Office'], casts: [['Office']] });
    expect(roomsLine(['Office'], now, list)).toEqual([
      { key: 'hint_end_cast', params: { count: 1, names: 'Office' } },
    ]);
  });
});
