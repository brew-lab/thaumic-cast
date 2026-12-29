import { describe, expect, it } from 'bun:test';
import type { ConnectionState as BackgroundConnectionState } from '../../background/connection-state';
import { connectionReducer, initialConnectionState } from './useConnectionStatus';

/**
 * The background's answer to GET_CONNECTION_STATUS.
 * @param answer - What of it matters
 * @returns The action it becomes
 */
function answered(answer: Partial<BackgroundConnectionState>) {
  const payload = {
    connected: false,
    lastError: null,
    desktopAppUrl: 'http://192.168.77.2:49400',
    ...answer,
  } as BackgroundConnectionState;
  return { type: 'CACHED_STATE_RECEIVED', payload } as const;
}

describe('connectionReducer', () => {
  const reconnecting = connectionReducer(initialConnectionState, { type: 'WS_RECONNECTING' });

  it('should go on reconnecting when the background is only not connected yet', () => {
    expect(connectionReducer(reconnecting, answered({})).phase).toBe('reconnecting');
  });

  it('should end a reconnect once connected, or with an error', () => {
    expect(connectionReducer(reconnecting, answered({ connected: true })).phase).toBe('connected');
    expect(connectionReducer(reconnecting, answered({ lastError: 'lost' })).phase).toBe('error');
  });

  it('should be checking as the popup opens, and after a retry', () => {
    expect(connectionReducer(initialConnectionState, answered({})).phase).toBe('checking');
    const retried = connectionReducer(reconnecting, { type: 'RETRY_STARTED' });
    expect(connectionReducer(retried, answered({})).phase).toBe('checking');
  });
});
