import type { CastPlan } from '@thaumic-cast/protocol';
import type { PlaybackRequest } from './messages';

/**
 * Who a START_PLAYBACK for a plan names. A companion that regroups gets the rooms (player
 * UUIDs) with each room's own IP in the same order, and plays them as one Sonos group. An
 * older companion gets the coordinators only, each playing the stream on its own.
 * @param plan - The cast plan (made with the same `regroup`)
 * @param regroup - The companion regroups
 * @returns The request's speakers and rooms
 */
export function playbackTargets(
  plan: CastPlan,
  regroup: boolean,
): Pick<PlaybackRequest, 'speakerIps' | 'rooms'> {
  return regroup
    ? { speakerIps: plan.targets, rooms: plan.rooms.map((room) => room.id) }
    : { speakerIps: plan.targets };
}
