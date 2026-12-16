import { describe, expect, it } from 'bun:test';

import { meetsEngineFloor } from './engine-floor';

/**
 * Stands in for an engine that supports everything but the given values.
 * @param missing - Values the engine does not support
 * @returns A CSS.supports stand-in
 */
function engineWithout(...missing: string[]) {
  return (_property: string, value: string) => !missing.some((m) => value.includes(m));
}

describe('meetsEngineFloor', () => {
  it('should pass an engine at Safari 16.4 or later', () => {
    expect(meetsEngineFloor(engineWithout())).toBe(true);
  });

  it('should fail an engine without color-mix() (before Safari 16.2)', () => {
    expect(meetsEngineFloor(engineWithout('color-mix', 'lh'))).toBe(false);
  });

  it('should fail an engine without lh (before Safari 16.4)', () => {
    expect(meetsEngineFloor(engineWithout('lh'))).toBe(false);
  });
});
