import { describe, expect, it } from 'bun:test';
import { TRANSPORT_SETTLE_MS, transportSettler } from './transport-settle.js';

/** Lets every wait of `ms` below be over: a millisecond, where a test may choose. */
const over = (ms = 1): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms + 20));

describe('transportSettler', () => {
  it('should tell only the last state of each speaker, once it has held', async () => {
    const told: string[] = [];
    const settler = transportSettler((ip, state) => told.push(`${ip} ${state}`));
    settler.heard('a', 'Transitioning', 1);
    settler.heard('a', 'Playing', 1);
    settler.heard('b', 'Stopped', 1);
    expect(told).toEqual([]);
    expect(settler.waiting('a')).toBe('Playing');
    await over();
    expect(told).toEqual(['a Playing', 'b Stopped']);
    expect(settler.waiting('a')).toBeUndefined();
  });

  it('should give a waiting state to whoever takes it, and not tell it too', async () => {
    const told: string[] = [];
    const settler = transportSettler((ip, state) => told.push(`${ip} ${state}`));
    settler.heard('a', 'Stopped', 1);
    expect(settler.take('a')).toBe('Stopped');
    expect(settler.take('a')).toBeUndefined();
    await over();
    expect(told).toEqual([]);
  });

  it('should tell what is left over from a cast as such, once it has held', async () => {
    const told: string[] = [];
    const settler = transportSettler((ip, state, leftOver) =>
      told.push(`${ip} ${state} ${leftOver}`),
    );
    // One still waits with a newer state, one has said nothing, one speaks up again.
    settler.heard('a', 'Stopped');
    settler.left('a', 'Playing');
    settler.left('b', 'Playing');
    settler.left('c');
    settler.left('d', 'Playing');
    settler.heard('d', 'PAUSED_PLAYBACK');
    expect(settler.waiting('c')).toBeUndefined();
    await over();
    expect(told).toEqual([]);
    await over(TRANSPORT_SETTLE_MS);
    expect(told).toEqual(['a Stopped true', 'b Playing true', 'd PAUSED_PLAYBACK false']);
  });
});
