import { describe, expect, it } from 'bun:test';
import { planCast, type Room } from '@thaumic-cast/protocol';

import { playbackTargets } from './cast-plan';

/**
 * A room in a Sonos group.
 * @param name - The room's name
 * @param ip - Its IP
 * @param coordinator - The group's coordinator room name and IP; itself when absent
 * @returns The room
 */
function room(name: string, ip: string, coordinator?: [string, string]): Room {
  const [coordinatorName, coordinatorIp] = coordinator ?? [name, ip];
  return {
    id: `RINCON_${name.toUpperCase()}`,
    name,
    ip,
    groupId: `${coordinatorName}:1`,
    coordinatorId: `RINCON_${coordinatorName.toUpperCase()}`,
    coordinatorIp,
    isCoordinator: coordinatorName === name,
    groupedWith: [],
  };
}

const KITCHEN = room('Kitchen', '10.0.0.1');
const PATIO = room('Patio', '10.0.0.2', ['Kitchen', '10.0.0.1']);
const STUDY = room('Study', '10.0.0.4');
const ROOMS = [KITCHEN, PATIO, STUDY];

describe('playbackTargets', () => {
  it('should name the rooms, by their own IPs in the same order, to a companion that regroups', () => {
    const plan = planCast([STUDY.id, PATIO.id], ROOMS, { regroup: true });
    expect(playbackTargets(plan, true)).toEqual({
      speakerIps: [STUDY.ip, PATIO.ip],
      rooms: [STUDY.id, PATIO.id],
    });
  });

  it('should send an older companion the coordinators only', () => {
    const plan = planCast([STUDY.id, PATIO.id], ROOMS);
    expect(playbackTargets(plan, false)).toEqual({ speakerIps: [STUDY.ip, KITCHEN.ip] });
  });
});
