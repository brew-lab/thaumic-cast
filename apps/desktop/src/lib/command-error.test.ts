import { describe, expect, it } from 'bun:test';

import { commandErrorCode } from './command-error';

describe('commandErrorCode', () => {
  it('should read the code off the object a Tauri command rejects with', () => {
    expect(commandErrorCode({ code: 'ip_unreachable', message: 'No route to host' })).toBe(
      'ip_unreachable',
    );
  });

  it('should fall back to the value as text when there is no code', () => {
    expect(commandErrorCode('not_sonos_device: no device description')).toBe(
      'not_sonos_device: no device description',
    );
    expect(commandErrorCode(new Error('boom'))).toBe('Error: boom');
    expect(commandErrorCode({ code: 42 })).toBe('[object Object]');
    expect(commandErrorCode(null)).toBe('null');
  });
});
