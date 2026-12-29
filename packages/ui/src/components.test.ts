import { describe, expect, it } from 'bun:test';
import {
  allMuted,
  castHasMaster,
  masterName,
  meanVolume,
  volumeSummary,
} from './GroupVolume/summary';
import { filterRooms } from './RoomPicker/filter';
import { artBand, GREY_SEED } from './MediaHeader/band';
import { levelWords, startValueText, type StartLevelStrings } from './StartLevel/start';

// The pure parts of the popup's components (DESIGN.md §5–§8, Phase 3); their behaviour in
// a browser is in catalogue/tests/components.pw.ts.

const START: StartLevelStrings = {
  label: (name) => `${name} start level`,
  levelNow: (now) => `at ${now} now`,
  startsAt: (start) => `starts at ${start}`,
  cappedFrom: (now) => `capped from ${now}`,
  nowShort: (now) => `now ${now}`,
  unknown: (limit) =>
    limit === null ? 'not known yet' : `not known yet; starts no louder than ${limit}`,
  fixed: 'Fixed',
  fixedSpoken: 'fixed level; turn the amplifier instead',
};

describe("the level on a picker's row (P-start)", () => {
  it('should show only the level now on a room that is not chosen', () => {
    expect(levelWords({ now: 72 }, 30, false, START)).toEqual({ now: '72', spoken: 'at 72 now' });
    // A level left from when it was chosen is not where it starts: it does not start.
    expect(levelWords({ now: 72, set: 40 }, 30, false, START).start).toBeUndefined();
  });

  it('should show where a chosen room starts when the limit turns it down', () => {
    expect(levelWords({ now: 72 }, 30, true, START)).toEqual({
      now: '72',
      start: '30',
      spoken: 'at 72 now, starts at 30',
    });
  });

  it('should let a level set by hand win, lower or higher than the limit', () => {
    expect(levelWords({ now: 41, set: 12 }, 30, true, START).start).toBe('12');
    expect(levelWords({ now: 14, set: 40 }, 30, true, START).start).toBe('40');
  });

  it('should show one level when a chosen room starts at the level it is at', () => {
    const plain = { now: '18', spoken: 'at 18 now' };
    expect(levelWords({ now: 18 }, 30, true, START)).toEqual(plain);
    expect(levelWords({ now: 18, set: 18 }, 30, true, START)).toEqual(plain);
    expect(levelWords({ now: 18 }, null, true, START)).toEqual(plain);
  });

  it('should show "…" while the level is not known, and say the limit only where it applies', () => {
    const limited = 'not known yet; starts no louder than 30';
    expect(levelWords({}, 30, true, START)).toEqual({ now: '…', spoken: limited });
    expect(levelWords({}, 30, false, START)).toEqual({ now: '…', spoken: 'not known yet' });
    expect(levelWords({}, null, true, START).spoken).toBe('not known yet');
  });

  it('should show a level set by hand while the level now is not known', () => {
    expect(levelWords({ set: 20 }, 30, true, START)).toEqual({
      now: '…',
      start: '20',
      spoken: 'not known yet, starts at 20',
    });
  });

  it('should show "Fixed" for a fixed output, whatever else is known', () => {
    expect(levelWords({ now: 75, set: 20, fixed: true }, 30, true, START)).toEqual({
      now: 'Fixed',
      spoken: 'fixed level; turn the amplifier instead',
    });
  });
});

describe("the start slider's words (P-start)", () => {
  it('should say why the start is not the level now', () => {
    expect(startValueText({ now: 72 }, 30, START)).toBe('30, capped from 72');
    expect(startValueText({ now: 41, set: 12 }, 30, START)).toBe('12, now 41');
  });

  it('should say the level alone when there is nothing to explain', () => {
    expect(startValueText({ now: 18 }, 30, START)).toBe('18');
    expect(startValueText({ now: 41, set: 41 }, 30, START)).toBe('41');
    expect(startValueText({ set: 20 }, 30, START)).toBe('20');
  });

  it('should say that the level is not known yet', () => {
    expect(startValueText({}, 30, START)).toBe('not known yet; starts no louder than 30');
    expect(startValueText({}, null, START)).toBe('not known yet');
  });
});

describe('the artwork-seeded band (T-colour)', () => {
  it('should swap a near-grey seed for purple-grey', () => {
    expect(artBand([0.55, 0.005, 0])).toEqual({ ...GREY_SEED, red: false });
    expect(artBand([0.5, Number.NaN, 10])).toEqual({ ...GREY_SEED, red: false });
  });

  it('should set the red guard for hue 20 to 40 above chroma .1 only', () => {
    expect(artBand([0.5, 0.2, 27]).red).toBe(true);
    expect(artBand([0.5, 0.1, 27]).red).toBe(false);
    expect(artBand([0.5, 0.2, 45]).red).toBe(false);
  });

  it('should keep the hue and chroma of a coloured seed, the hue in 0 to 360', () => {
    expect(artBand([0.55, 0.11, 200])).toEqual({ hue: 200, chroma: 0.11, red: false });
    expect(artBand([0.55, 0.11, -160]).hue).toBe(200);
  });
});

describe('the group volume (M-groupvol)', () => {
  const words = {
    muted: 'muted',
    joining: (name: string) => `${name} is joining…`,
    condition: (name: string, word: string) => `${name} ${word.toLowerCase()}`,
  };

  it('should read the master as the mean of the known levels, rounded', () => {
    expect(
      meanVolume([
        { name: 'A', volume: 30, muted: false },
        { name: 'B', volume: 45, muted: false },
        { name: 'C', muted: false },
      ]),
    ).toBe(38);
    expect(meanVolume([{ name: 'A', muted: false }])).toBeUndefined();
  });

  it('should leave a joining room out of the mean and out of muted', () => {
    const rooms = [
      { name: 'A', volume: 20, muted: true },
      { name: 'B', volume: 80, muted: false, joining: { level: 80 } },
    ];
    expect(meanVolume(rooms)).toBe(20);
    expect(allMuted(rooms)).toBe(true);
    expect(
      allMuted([
        { name: 'A', volume: 20, muted: true },
        { name: 'C', muted: false },
      ]),
    ).toBe(false);
  });

  it('should name the master by, and read the level of, only the rooms it moves', () => {
    // A one-room cast with a room joining and one that did not join (#407).
    const rooms = [
      { name: 'Kitchen', muted: true },
      { name: 'Bedroom', volume: 80, muted: false, outside: true },
      { name: 'Study', volume: 60, muted: false, joining: { level: 60 } },
    ];
    expect(masterName(rooms)).toBe('Kitchen');
    expect(meanVolume(rooms)).toBeUndefined();
    expect(allMuted(rooms)).toBe(true);
    expect(masterName([...rooms, { name: 'TV Room', muted: false }])).toBe('Kitchen + TV Room');
  });

  it('should list conditions first, then levels, then joining rooms', () => {
    expect(
      volumeSummary(
        [
          { name: 'Kitchen', volume: 30, muted: false },
          { name: 'Living Room', volume: 46, muted: true },
          { name: 'TV Room', volume: 25, muted: false, condition: 'May cut out' },
          { name: 'Bedroom', volume: 30, muted: false, joining: { level: 30 } },
          { name: 'Garden', muted: false },
        ],
        words,
      ),
    ).toBe('TV Room may cut out · Kitchen 30 · Living Room muted · Garden … · Bedroom is joining…');
  });
});

describe('whether a cast shows a master (M-groupvol)', () => {
  it('should show no master for one playing room alone', () => {
    expect(castHasMaster(1, 0, 0)).toBe(false);
  });

  it('should show the master as soon as a room starts joining a one-room cast', () => {
    expect(castHasMaster(1, 0, 1)).toBe(true);
  });

  it('should keep the master when a join fails next to one playing room', () => {
    expect(castHasMaster(1, 1, 0)).toBe(true);
  });

  it('should show the master for two playing rooms', () => {
    expect(castHasMaster(2, 0, 0)).toBe(true);
  });

  it('should show no master when no row is playing', () => {
    expect(castHasMaster(0, 1, 1)).toBe(false);
  });
});

describe('the picker search (C-picker)', () => {
  const rooms = ['Bathroom', 'Bedroom', 'Kitchen', 'Study', 'Café'].map((name) => ({
    room: { id: name, name },
    checked: name === 'Kitchen' || name === 'Bedroom' || name === 'Study',
  }));

  it('should show every room for an empty query', () => {
    expect(filterRooms(rooms, '  ')).toEqual({ shown: rooms, hiddenChosen: 0 });
  });

  it('should filter by name ignoring case and accents, and count the chosen rooms it hides', () => {
    const { shown, hiddenChosen } = filterRooms(rooms, 'ROOM');
    expect(shown.map((r) => r.room.name)).toEqual(['Bathroom', 'Bedroom']);
    expect(hiddenChosen).toBe(2);
    expect(filterRooms(rooms, 'cafe').shown.map((r) => r.room.name)).toEqual(['Café']);
  });

  it('should never change a choice', () => {
    filterRooms(rooms, 'x');
    expect(rooms.filter((r) => r.checked)).toHaveLength(3);
  });
});
