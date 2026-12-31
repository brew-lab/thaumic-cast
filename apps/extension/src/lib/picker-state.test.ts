import { describe, expect, it } from 'bun:test';
import { pickerState, type PickerInputs } from './picker-state';

/**
 * What the popup knows as it draws the room picker: connected, with an answer from the
 * background, and nothing found.
 * @param over - What of it differs
 * @returns The inputs
 */
function inputs(over: Partial<PickerInputs> = {}): PickerInputs {
  return {
    phase: 'connected',
    networkHealth: 'ok',
    loading: false,
    rooms: 0,
    chosen: true,
    ...over,
  };
}

describe('pickerState', () => {
  it('should go on asking while the companion reports no problem, as its first search still runs', () => {
    expect(pickerState(inputs())).toBe('loading');
  });

  it('should stop asking once the companion reports a problem', () => {
    expect(pickerState(inputs({ networkHealth: 'degraded' }))).toBe('empty');
  });

  it('should show the rooms there are, whatever the health', () => {
    expect(pickerState(inputs({ rooms: 2 }))).toBe('ready');
    expect(pickerState(inputs({ rooms: 2, networkHealth: 'degraded' }))).toBe('ready');
  });

  it('should wait for the choice of rooms, and for the background', () => {
    expect(pickerState(inputs({ rooms: 2, chosen: false }))).toBe('loading');
    expect(pickerState(inputs({ loading: true, networkHealth: 'degraded' }))).toBe('loading');
    expect(pickerState(inputs({ phase: 'checking', networkHealth: 'degraded' }))).toBe('loading');
  });

  it('should offer no room without a connection', () => {
    for (const phase of ['error', 'reconnecting'] as const) {
      expect(pickerState(inputs({ phase, rooms: 2 }))).toBe('disconnected');
    }
  });
});
