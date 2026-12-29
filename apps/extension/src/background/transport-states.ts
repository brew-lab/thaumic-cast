/**
 * Transport States Module
 *
 * Decides which transport state counts for each speaker, by the rule all the apps share
 * (`transportSettler`).
 *
 * Responsibilities:
 * - Hold back each state a speaker reports until it counts
 * - Record a state that counts, tell the popup and have it acted on
 * - Start afresh with a speaker that a cast leaves
 *
 * Non-responsibilities:
 * - What a state means for a cast (handled by sonos-event-handlers.ts)
 */

import { transportSettler, type TransportState } from '@thaumic-cast/protocol';
import { createLogger } from '@thaumic-cast/shared';
import { noop } from '../lib/noop';
import { notifyPopup } from './notification-service';
import { forgetTransportStates, getSonosState, updateTransportState } from './sonos-state';

const log = createLogger('TransportStates');

/** Acts on a speaker's transport state that counts. */
type TransportHandler = (speakerIp: string, state: TransportState) => void;

let act: TransportHandler = noop;

const settler = transportSettler((speakerIp, state, leftOver) => {
  // Only a snapshot can have said something since the cast left, and it is newer.
  if (leftOver && speakerIp in getSonosState().transportStates) return;
  updateTransportState(speakerIp, state);
  notifyPopup({ type: 'TRANSPORT_STATE_UPDATE', speakerIp, state });
  log.info(`Transport state: ${speakerIp} → ${state}`);
  if (!leftOver) act(speakerIp, state);
});

/**
 * Sets what is done about a state that counts, once it is recorded.
 * @param handler - Called with the speaker and its state
 */
export function onTransportState(handler: TransportHandler): void {
  act = handler;
}

/**
 * Takes a transport state a speaker reported. It counts once it has held.
 * @param speakerIp - The speaker
 * @param state - Its state
 * @param holdMs - How long it must hold, when not the usual time
 */
export function hearTransport(speakerIp: string, state: TransportState, holdMs?: number): void {
  settler.heard(speakerIp, state, holdMs);
}

/**
 * Starts afresh with speakers that one of the user's casts leaves. Until a speaker reports that
 * it has stopped, what it says is the cast's own "Playing", and its room would read "In use".
 * The popup is to hear of it no later than of the cast going.
 * @param speakerIps - The speakers
 * @returns True if a state was forgotten (caller should broadcast)
 */
export function leaveTransport(speakerIps: readonly string[]): boolean {
  const before = getSonosState();
  for (const speakerIp of speakerIps) settler.left(speakerIp, before.transportStates[speakerIp]);
  return forgetTransportStates(speakerIps) !== before;
}
