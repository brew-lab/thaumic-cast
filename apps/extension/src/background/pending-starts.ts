/**
 * Pending Starts
 *
 * The companion answers a start once it has tried every room, and says how each room's start
 * went. A room that started first can have left by then, and the answer does not say so. An event
 * did, before it, so who left is kept here until the answer is in. Each start keeps its own: a room
 * that left during one add may be part of the next, which runs beside it.
 */

import type { SpeakerRemovalReason } from '@thaumic-cast/protocol';

/** The speakers that left a stream, and why. */
export type Leavers = ReadonlyMap<string, SpeakerRemovalReason>;

/** The starts that wait for their answer, and who has left the stream of each since it was sent. */
const pending = new Set<{ streamId: string; left: Map<string, SpeakerRemovalReason> }>();

/**
 * Sends a start and waits for its answer.
 * @param streamId - The stream it starts
 * @param start - Sends it
 * @returns The answer, and the speakers that left the stream before it came
 */
export async function awaitStart<T>(
  streamId: string,
  start: () => Promise<T>,
): Promise<{ answer: T; left: Leavers }> {
  const waiting = { streamId, left: new Map<string, SpeakerRemovalReason>() };
  pending.add(waiting);
  try {
    return { answer: await start(), left: waiting.left };
  } finally {
    pending.delete(waiting);
  }
}

/**
 * Notes that a speaker left a stream.
 * @param streamId - The stream
 * @param speakerIp - The speaker
 * @param reason - Why it left
 */
export function noteLeft(streamId: string, speakerIp: string, reason: SpeakerRemovalReason): void {
  for (const start of pending) {
    if (start.streamId === streamId) start.left.set(speakerIp, reason);
  }
}

/**
 * Notes that a speaker plays a stream: one that had left it is back.
 * @param streamId - The stream
 * @param speakerIp - The speaker
 */
export function noteStarted(streamId: string, speakerIp: string): void {
  for (const start of pending) {
    if (start.streamId === streamId) start.left.delete(speakerIp);
  }
}
