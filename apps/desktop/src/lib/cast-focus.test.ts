import { describe, expect, it } from 'bun:test';
import { APP_ID, nextPlace } from './cast-focus';

const order = ['one', 'two', 'three'];

describe('nextPlace', () => {
  it('should stay in the tile that lost a row or a note', () => {
    expect(nextPlace({ tile: 'two', order, above: true }, order, false)).toBe('two');
  });

  it('should go to the next tile when a cast ends, else to the one before', () => {
    expect(nextPlace({ tile: 'two', order, above: true }, ['one', 'three'], false)).toBe('three');
    expect(nextPlace({ tile: 'three', order, above: true }, ['one', 'two'], false)).toBe('two');
  });

  it('should go to the App select when the last cast ends', () => {
    expect(nextPlace({ tile: 'one', order: ['one'], above: true }, [], true)).toBe(APP_ID);
  });

  it('should go to the first cast from a Notice above them, and to the App select without one', () => {
    expect(nextPlace({ tile: null, order, above: true }, order, true)).toBe('one');
    expect(nextPlace({ tile: null, order: [], above: true }, [], true)).toBe(APP_ID);
  });

  it('should go to the App select from the bar, and to the first cast while it does not show', () => {
    expect(nextPlace({ tile: null, order, above: false }, order, true)).toBe(APP_ID);
    expect(nextPlace({ tile: null, order, above: false }, order, false)).toBe('one');
  });
});
