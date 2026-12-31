import { describe, expect, it } from 'bun:test';
import { lowDelayWaits } from './next-cast';

const usual = { phase: 'casting', streamId: 'one', lowDelay: false } as const;
const low = { ...usual, streamId: 'two', lowDelay: true };

describe('lowDelayWaits', () => {
  it('should wait while a running cast has low delay otherwise than the next one', () => {
    expect(lowDelayWaits([usual], true)).toBe(true);
    expect(lowDelayWaits([low], false)).toBe(true);
    expect(lowDelayWaits([low, usual], true)).toBe(true);
  });

  it('should not wait without a cast, or once they agree', () => {
    expect(lowDelayWaits([], true)).toBe(false);
    expect(lowDelayWaits([usual], false)).toBe(false);
    expect(lowDelayWaits([low], true)).toBe(false);
  });

  it('should not count a cast that is stopping, or has yet to settle it', () => {
    expect(lowDelayWaits([{ ...usual, phase: 'stopping' }], true)).toBe(false);
    expect(lowDelayWaits([{ ...usual, phase: 'starting', streamId: null }], true)).toBe(false);
  });
});
