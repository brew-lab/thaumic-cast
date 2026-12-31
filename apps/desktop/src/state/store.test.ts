import { afterEach, describe, expect, it } from 'bun:test';
import { searching, updateNetworkHealth } from './store';

describe('searching', () => {
  afterEach(() => updateNetworkHealth('ok', null));

  it('should go on while core reports no problem, as its first search may still run', () => {
    expect(searching.value).toBe(true);
  });

  it('should be over with any problem, also when speakers were found but do not reply', () => {
    for (const reason of ['speakers_unreachable', 'speakers_not_responding']) {
      updateNetworkHealth('degraded', reason);
      expect(searching.value).toBe(false);
    }
  });
});
