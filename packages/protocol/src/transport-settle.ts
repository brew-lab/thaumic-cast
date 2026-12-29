/**
 * Transport Settle
 *
 * The one rule for when a speaker's transport state counts.
 *
 * A speaker passes through other states between two tracks (`Transitioning`,
 * a short `Stopped`). Taken at once, each would make its room read as free
 * and then in use again, so a state counts only once it has held.
 *
 * While one of the user's own casts plays on a speaker, its state is the
 * cast's and says nothing of anyone else. So once the cast leaves, the state
 * that counted is forgotten, and what the speaker last said has to hold again.
 */

import type { TransportState } from './sonos.js';

/** How long a transport state must hold before it counts. */
export const TRANSPORT_SETTLE_MS = 500;

/** Holds each speaker's newest transport state back until it has held. */
export interface TransportSettler {
  /**
   * A speaker reported a state. It takes the place of one still waiting.
   * @param speakerIp - The speaker
   * @param state - Its state
   * @param holdMs - How long it must hold
   */
  heard(speakerIp: string, state: TransportState, holdMs?: number): void;
  /**
   * A cast left a speaker, whose state that counted the caller forgets. What it
   * last said has to hold again, and is then told as left over from the cast.
   * @param speakerIp - The speaker
   * @param said - What it last said, if anything; a state still waiting is newer
   */
  left(speakerIp: string, said?: TransportState): void;
  /**
   * Reads the state a speaker waits with.
   * @param speakerIp - The speaker
   * @returns The state, or undefined with none waiting
   */
  waiting(speakerIp: string): TransportState | undefined;
  /**
   * Ends a speaker's wait before its time: the state will not be told by itself.
   * @param speakerIp - The speaker
   * @returns The state it waited with, or undefined with none waiting
   */
  take(speakerIp: string): TransportState | undefined;
}

/**
 * Makes a settler.
 * @param settled - Called with a speaker's state once it has held. One left
 *   over from a cast is to be recorded and not acted on: the speaker may be in
 *   another cast by then.
 * @returns The settler
 */
export function transportSettler(
  settled: (speakerIp: string, state: TransportState, leftOver: boolean) => void,
): TransportSettler {
  const waits = new Map<string, { timer: ReturnType<typeof setTimeout>; state: TransportState }>();
  const take = (speakerIp: string): TransportState | undefined => {
    const wait = waits.get(speakerIp);
    clearTimeout(wait?.timer);
    waits.delete(speakerIp);
    return wait?.state;
  };
  const hold = (
    speakerIp: string,
    state: TransportState,
    holdMs: number,
    leftOver: boolean,
  ): void => {
    take(speakerIp);
    const timer = setTimeout(() => {
      waits.delete(speakerIp);
      settled(speakerIp, state, leftOver);
    }, holdMs);
    waits.set(speakerIp, { timer, state });
  };
  return {
    heard: (speakerIp, state, holdMs = TRANSPORT_SETTLE_MS) =>
      hold(speakerIp, state, holdMs, false),
    left(speakerIp, said) {
      const last = take(speakerIp) ?? said;
      if (last) hold(speakerIp, last, TRANSPORT_SETTLE_MS, true);
    },
    waiting: (speakerIp) => waits.get(speakerIp)?.state,
    take,
  };
}
