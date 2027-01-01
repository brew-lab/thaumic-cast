import { beforeEach, describe, expect, it } from 'bun:test';
import type { SupportedCodecsResult } from '@thaumic-cast/protocol';

import { resetChromeStub } from '../test-support/chrome-stub';
import { getCachedCodecSupport, loadCodecSupport, setCachedCodecSupport } from './codec-cache';

describe('loadCodecSupport', () => {
  beforeEach(resetChromeStub);

  it('should detect once, and keep what it found for the browser session', async () => {
    const found = await loadCodecSupport();
    expect(found.availableCodecs).toEqual(['pcm']);
    expect(await getCachedCodecSupport()).toEqual(found);
  });

  it('should take what an earlier page or cast found', async () => {
    const earlier: SupportedCodecsResult = {
      ...(await loadCodecSupport()),
      availableCodecs: ['pcm', 'flac'],
    };
    await setCachedCodecSupport(earlier);
    expect(await loadCodecSupport()).toEqual(earlier);
  });
});
