import { describe, expect, it } from 'bun:test';

import { StartVolumeSchema, handSetLevelsOf, plannedStartLevel, startVolumeOf } from './stream.js';

describe('plannedStartLevel', () => {
  it('should turn a room above the limit down to it', () => {
    expect(plannedStartLevel(72, 30)).toBe(30);
  });

  it('should never turn a room up', () => {
    expect(plannedStartLevel(10, 30)).toBe(10);
    expect(plannedStartLevel(30, 30)).toBe(30);
  });

  it('should not know the start before the room reports its level', () => {
    expect(plannedStartLevel(undefined, 30)).toBeUndefined();
  });

  it('should use a hand-set level, even above the limit', () => {
    expect(plannedStartLevel(20, 30, 45)).toBe(45);
    expect(plannedStartLevel(undefined, 30, 45)).toBe(45);
  });

  it('should start where the room is when the limit is off', () => {
    expect(plannedStartLevel(90, undefined)).toBe(90);
  });
});

describe('handSetLevelsOf', () => {
  it('should keep the levels of the rooms asked for, 0 included', () => {
    expect(handSetLevelsOf(['A', 'B'], { A: 0, C: 12 })).toEqual({ A: 0 });
  });
});

describe('startVolumeOf', () => {
  it('should send the limit when it is on', () => {
    expect(startVolumeOf(['A'], 30)).toEqual({ limit: 30 });
  });

  it('should send nothing with the limit off and nothing set by hand for these rooms', () => {
    expect(startVolumeOf(['A'], undefined)).toBeUndefined();
    expect(startVolumeOf(['A'], undefined, { B: 10 })).toBeUndefined();
  });

  it('should send hand-set levels for these rooms only', () => {
    expect(startVolumeOf(['A'], undefined, { A: 45, B: 12 })).toEqual({ rooms: { A: 45 } });
    expect(startVolumeOf(['A', 'B'], 30, { B: 12 })).toEqual({ limit: 30, rooms: { B: 12 } });
  });
});

describe('StartVolumeSchema', () => {
  it('should accept an empty start volume, which changes nothing', () => {
    expect(StartVolumeSchema.parse({})).toEqual({});
  });

  it('should only accept whole levels from 0 to 100', () => {
    expect(StartVolumeSchema.safeParse({ limit: 100 }).success).toBe(true);
    expect(StartVolumeSchema.safeParse({ limit: 101 }).success).toBe(false);
    expect(StartVolumeSchema.safeParse({ rooms: { RINCON_A: -1 } }).success).toBe(false);
  });
});
