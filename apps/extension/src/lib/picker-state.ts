import type { RoomPickerProps } from '@thaumic-cast/ui';
import type { NoticeConnection } from './popup-notices';

/** What the picker's state is worked out from. */
export interface PickerInputs extends Pick<NoticeConnection, 'phase' | 'networkHealth'> {
  /** The background has not answered the popup yet. */
  loading: boolean;
  /** How many rooms there are. */
  rooms: number;
  /** The rooms to start with are chosen. */
  chosen: boolean;
}

/**
 * What the room picker shows. The companion says its speakers are `ok` until its first search
 * has ended, and reports a problem if that found none, so `ok` without rooms is a search still
 * under way.
 * @param inputs - What the popup knows
 * @returns The state
 */
export function pickerState(inputs: PickerInputs): RoomPickerProps['state'] {
  const { phase, networkHealth, loading, rooms, chosen } = inputs;
  // While reconnecting, the rooms the companion listed are stale, so the picker waits as it
  // does when not connected.
  if (phase === 'error' || phase === 'reconnecting') return 'disconnected';
  if (rooms > 0) return chosen ? 'ready' : 'loading';
  return loading || phase !== 'connected' || networkHealth === 'ok' ? 'loading' : 'empty';
}
