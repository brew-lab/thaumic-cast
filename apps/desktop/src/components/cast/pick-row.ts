import type { Room } from '@thaumic-cast/protocol';
import { roomLevel } from '@thaumic-cast/protocol';
import type { PickerRoom } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import { availabilityOf, castHolding, castName, toggled } from '../../lib/cast-rooms';
import { limitNow, roomsNow, type StartLevels } from '../../state/cast';

/** The start levels of the list a row is in. */
interface ListLevels {
  /** The levels now. */
  levels: StartLevels;
  /** Changes them. */
  patch: (change: (now: StartLevels) => Partial<StartLevels>) => void;
}

/**
 * One room of the picker, or of a tile's "Add a room", as the extension's popup shows it.
 * @param room - The room
 * @param checked - It is chosen
 * @param onCheckedChange - Called with the new choice
 * @param list - Its list's start levels
 * @param list.levels - The levels now
 * @param list.patch - Changes them
 * @param words - The words
 * @returns The row
 */
export function pickRow(
  room: Room,
  checked: boolean,
  onCheckedChange: (on: boolean) => void,
  { levels, patch }: ListLevels,
  words: CastWords,
): PickerRoom {
  const { t, list } = words;
  const { startLevels, startOpen } = levels;
  const now = roomsNow.value;
  const doing = availabilityOf(room, now);
  const level = roomLevel(room, now.sonos, now.held.has(room.ip));
  // As in the popup: a room in a cast names it. Its Sonos group is the cast's own rooms.
  const heldBy = doing === 'casting' ? castName(castHolding(room, now.casts), t) : undefined;
  return {
    room: { id: room.id, name: room.name },
    heldBy,
    grouped:
      !heldBy && room.groupedWith.length > 0
        ? t('device.grouped_with', { names: list(room.groupedWith) })
        : undefined,
    badge:
      doing === 'casting'
        ? { tone: 'casting', label: t('device.streaming') }
        : doing === 'in_use'
          ? { tone: 'warning', label: t('transport.in_use') }
          : undefined,
    level: { now: level.now, fixed: level.fixed, set: startLevels[room.id] },
    limit: limitNow.value,
    checked,
    onCheckedChange,
    startOpen: startOpen.includes(room.id),
    onStartOpenChange: (open) =>
      patch((view) => ({ startOpen: toggled(view.startOpen, room.id, open) })),
    onStartSet: (value) =>
      patch((view) => ({ startLevels: { ...view.startLevels, [room.id]: value } })),
  };
}
