/**
 * Sonos topology for tests.
 */

import type { ZoneGroup } from '@thaumic-cast/protocol';

/**
 * A Sonos group.
 * @param members - Room names and IPs, the coordinator first
 * @returns The group
 */
export function group(...members: [string, string][]): ZoneGroup {
  const [coordinatorName, coordinatorIp] = members[0];
  return {
    id: `${coordinatorName}:1`,
    name: coordinatorName,
    coordinatorUuid: `RINCON_${coordinatorName.toUpperCase()}`,
    coordinatorIp,
    members: members.map(([name, ip]) => ({
      uuid: `RINCON_${name.toUpperCase()}`,
      ip,
      zoneName: name,
    })),
  };
}
