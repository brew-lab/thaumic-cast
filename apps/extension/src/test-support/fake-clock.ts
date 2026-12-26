/**
 * A clock that moves only when a test moves it.
 *
 * Stands in for the timer globals and `Date.now()`, so a test of something
 * that waits takes no real time, and a slow machine cannot move a wait past
 * the moment the test looks. Bun has fake timers of its own from 1.3.4; the
 * repo's pinned version is older.
 */

import { setSystemTime } from 'bun:test';

/** One pending timer. */
interface FakeTimer {
  at: number;
  /** How often it repeats, or `null` for once. */
  every: number | null;
  run: () => void;
}

/** A clock in place of the real one, until it is restored. */
export interface FakeClock {
  /**
   * Moves the clock on, running each timer at its moment and letting what it
   * started settle before the next.
   * @param ms - How far to move it
   */
  advance(ms: number): Promise<void>;
  /** Puts the real clock and timers back. Timers still pending never run. */
  restore(): void;
}

/**
 * Puts a fake clock in place, starting at the present.
 * @returns The clock, to move and to restore
 */
export function installFakeClock(): FakeClock {
  const { setTimeout, clearTimeout, setInterval, clearInterval } = globalThis;
  const real = { setTimeout, clearTimeout, setInterval, clearInterval };
  const timers = new Map<number, FakeTimer>();
  let lastId = 0;
  let now = Date.now();
  setSystemTime(now);

  const add = (run: () => void, ms = 0, repeats = false): number => {
    lastId += 1;
    timers.set(lastId, { at: now + ms, every: repeats ? ms : null, run });
    return lastId;
  };
  const drop = (id?: number): void => void timers.delete(id as number);
  Object.assign(globalThis, {
    setTimeout: (run: () => void, ms?: number) => add(run, ms),
    setInterval: (run: () => void, ms?: number) => add(run, Math.max(1, ms ?? 0), true),
    clearTimeout: drop,
    clearInterval: drop,
  });

  const moveTo = (at: number): void => {
    now = at;
    setSystemTime(now);
  };
  // A turn of the real event loop, so every promise that can settle does.
  const settle = (): Promise<void> => new Promise((resolve) => real.setTimeout(resolve, 0));

  return {
    async advance(ms) {
      const until = now + ms;
      await settle();
      for (;;) {
        // The earliest due; of two at one moment, the one set first.
        const due = [...timers].filter(([, timer]) => timer.at <= until);
        const [id, timer] = due.sort(([, a], [, b]) => a.at - b.at)[0] ?? [];
        if (id === undefined || !timer) break;
        moveTo(timer.at);
        if (timer.every === null) timers.delete(id);
        else timer.at += timer.every;
        timer.run();
        await settle();
      }
      moveTo(until);
    },
    restore() {
      Object.assign(globalThis, real);
      setSystemTime();
    },
  };
}
