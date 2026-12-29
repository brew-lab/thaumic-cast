/**
 * The transport states as the Cast page reads them. The Rooms page shows each state as it comes;
 * here a new one counts only once it has held, by the rule the extension has too
 * (`transportSettler`), so that a track change does not make a room read as free and in use again.
 */
import type { Signal } from '@preact/signals';
import { transportSettler, type TransportState } from '@thaumic-cast/protocol';

/** Each speaker's transport state, by IP. */
export type TransportStates = Record<string, TransportState>;

/**
 * Keeps the states that count.
 *
 * The first state known of a speaker counts at once: there is nothing it could blink from. The
 * state of a speaker that plays a cast is left out, and what it still says when the cast has gone
 * must hold first: that is the cast's own "Playing" for a moment, and every Stop would leave its
 * rooms "In use" until the speaker says it has stopped.
 * @param counted - Holds the states that count. It is only peeked at, so that an effect can run
 *   what is returned
 * @returns Takes what was last heard of every speaker, and the IPs of those that play a cast; to
 *   be called when either changes
 */
export function settledTransport(
  counted: Signal<TransportStates>,
): (heard: Readonly<TransportStates>, casting: ReadonlySet<string>) => void {
  let wasCasting: ReadonlySet<string> = new Set();
  const settler = transportSettler((ip, state) => {
    counted.value = { ...counted.peek(), [ip]: state };
  });

  return (heard, casting) => {
    const before = counted.peek();
    const next: TransportStates = {};
    for (const [ip, state] of Object.entries(heard)) {
      if (casting.has(ip)) {
        settler.take(ip);
      } else if (wasCasting.has(ip)) {
        settler.left(ip, state);
      } else {
        const waiting = settler.waiting(ip);
        const now = before[ip] ?? (waiting === undefined ? state : undefined);
        if (now !== undefined) next[ip] = now;
        if (state === now) settler.take(ip);
        else if (state !== waiting) settler.heard(ip, state);
      }
    }
    wasCasting = casting;
    counted.value = next;
  };
}
