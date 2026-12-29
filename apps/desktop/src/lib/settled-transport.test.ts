import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { signal } from '@preact/signals';
import { TRANSPORT_SETTLE_MS } from '@thaumic-cast/protocol';
import { installFakeClock, type FakeClock } from '../../../extension/src/test-support/fake-clock';
import { settledTransport, type TransportStates } from './settled-transport';

const NONE: ReadonlySet<string> = new Set();
const CAST = new Set(['a']);

let clock: FakeClock;
/** The states that count. */
const shown = signal<TransportStates>({});
let update: ReturnType<typeof settledTransport>;

beforeEach(() => {
  clock = installFakeClock();
  shown.value = {};
  update = settledTransport(shown);
});

afterEach(() => clock.restore());

describe('settledTransport', () => {
  it('should count the first state of a speaker at once', () => {
    update({ a: 'Playing' }, NONE);
    update({ a: 'Playing', b: 'Stopped' }, NONE);
    expect(shown.value).toEqual({ a: 'Playing', b: 'Stopped' });
  });

  it('should count another state only once it has held', async () => {
    update({ a: 'Playing' }, NONE);
    update({ a: 'Stopped' }, NONE);
    await clock.advance(TRANSPORT_SETTLE_MS - 1);
    expect(shown.value).toEqual({ a: 'Playing' });
    await clock.advance(1);
    expect(shown.value).toEqual({ a: 'Stopped' });
  });

  it('should not blink between two tracks', async () => {
    update({ a: 'Playing' }, NONE);
    for (const state of ['Transitioning', 'Stopped', 'Transitioning', 'Playing'] as const) {
      update({ a: state }, NONE);
      await clock.advance(TRANSPORT_SETTLE_MS / 2);
      expect(shown.value).toEqual({ a: 'Playing' });
    }
    await clock.advance(TRANSPORT_SETTLE_MS);
    expect(shown.value).toEqual({ a: 'Playing' });
  });

  it('should not start the wait again when only another speaker has news', async () => {
    update({ a: 'Playing' }, NONE);
    update({ a: 'Stopped' }, NONE);
    await clock.advance(TRANSPORT_SETTLE_MS - 1);
    update({ a: 'Stopped', b: 'Playing' }, NONE);
    await clock.advance(1);
    expect(shown.value).toEqual({ a: 'Stopped', b: 'Playing' });
  });

  it('should leave out what a cast plays, and what it still says as the cast goes', async () => {
    update({ a: 'Playing' }, CAST);
    expect(shown.value).toEqual({});
    update({ a: 'Playing' }, NONE);
    // The rooms and the casts are asked for again meanwhile.
    update({ a: 'Playing' }, NONE);
    expect(shown.value).toEqual({});
    await clock.advance(TRANSPORT_SETTLE_MS - 1);
    update({ a: 'Stopped' }, NONE);
    await clock.advance(TRANSPORT_SETTLE_MS);
    expect(shown.value).toEqual({ a: 'Stopped' });
  });

  it('should count what took the speaker from a cast', async () => {
    update({ a: 'Playing' }, CAST);
    update({ a: 'Playing' }, NONE);
    await clock.advance(TRANSPORT_SETTLE_MS);
    expect(shown.value).toEqual({ a: 'Playing' });
  });

  it('should forget a speaker that is gone', () => {
    update({ a: 'Playing', b: 'Playing' }, NONE);
    update({ b: 'Playing' }, NONE);
    expect(shown.value).toEqual({ b: 'Playing' });
  });
});
