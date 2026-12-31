import { afterEach, beforeEach, describe, expect, it, setSystemTime } from 'bun:test';
import { DEFAULT_MAX_CONCURRENT_STREAMS } from '@thaumic-cast/protocol';

import { chromeStorageData, resetChromeStub } from '../../test-support/chrome-stub';
import { brokerCalls, resetBrokerCalls } from '../../test-support/offscreen-broker-mock';
import { saveExtensionSettings } from '../../lib/settings';
import { NO_REPLY_DISMISSED_KEY } from '../../lib/speaker-notices';
import {
  clearConnectionState,
  getConnectionState,
  setConnected,
  setDesktopApp,
  setNetworkHealth,
} from '../connection-state';
import {
  ensureConnection,
  handleWsNotAnswering,
  handleWsPermanentlyDisconnected,
  reapplyServerConfig,
} from './connection';

const OLD_URL = 'http://localhost:49400';
const NEW_URL = 'http://localhost:49401';

/** The `chrome` stub, widened to what opening the offscreen document reads. */
const runtime = chrome.runtime as unknown as Record<string, unknown>;
const realFetch = globalThis.fetch;

/** The addresses asked for `/health`, oldest first. */
let asked: string[] = [];

/**
 * Makes companions answer at some addresses and nothing at any other.
 * @param urls - The companions' addresses; none when no companion is running
 */
function companionsAt(...urls: string[]): void {
  globalThis.fetch = (async (input: string) => {
    asked.push(input);
    if (!urls.some((url) => input === `${url}/health`)) throw new TypeError('Failed to fetch');
    return new Response(JSON.stringify({ service: 'thaumic-cast', regroup: true }));
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  resetChromeStub();
  resetBrokerCalls();
  clearConnectionState();
  asked = [];
  runtime.ContextType = { OFFSCREEN_DOCUMENT: 'OFFSCREEN_DOCUMENT' };
  runtime.getContexts = async () => [{}];
});

afterEach(() => {
  setSystemTime();
  globalThis.fetch = realFetch;
  delete runtime.getContexts;
  delete runtime.ContextType;
  clearConnectionState();
});

describe('handleWsNotAnswering', () => {
  it('should connect to a companion that came back on another port', async () => {
    setDesktopApp(OLD_URL, 10);
    companionsAt(NEW_URL);

    await handleWsNotAnswering();

    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49401/ws']);
    expect(getConnectionState().desktopAppUrl).toBe(NEW_URL);
  });

  it('should connect at once to a companion that is back at the same address', async () => {
    setDesktopApp(OLD_URL, 10);
    companionsAt(OLD_URL);

    await handleWsNotAnswering();

    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49400/ws']);
  });

  it('should keep the known address while nothing answers', async () => {
    setDesktopApp(OLD_URL, 10);
    companionsAt();

    await handleWsNotAnswering();

    expect(brokerCalls.connectedUrls).toEqual([]);
    expect(getConnectionState().desktopAppUrl).toBe(OLD_URL);
  });

  it('should not take another program at the known address for the companion', async () => {
    setDesktopApp(OLD_URL, 10);
    companionsAt(NEW_URL);
    const companion = globalThis.fetch;
    globalThis.fetch = (async (input: string) =>
      input === `${OLD_URL}/health`
        ? new Response(JSON.stringify({ service: 'something-else' }))
        : companion(input)) as unknown as typeof fetch;

    await handleWsNotAnswering();

    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49401/ws']);
  });

  it('should follow a server setting that changed while it was looking', async () => {
    const custom = 'http://192.168.1.20:49400';
    setDesktopApp(OLD_URL, 10);
    companionsAt(NEW_URL, custom);
    const companion = globalThis.fetch;
    globalThis.fetch = (async (input: string) => {
      await saveExtensionSettings({ useAutoDiscover: false, serverUrl: custom });
      return companion(input);
    }) as unknown as typeof fetch;

    await handleWsNotAnswering();

    expect(brokerCalls.connectedUrls).toEqual(['ws://192.168.1.20:49400/ws']);
    expect(getConnectionState().desktopAppUrl).toBe(custom);
  });

  it('should ask only the address entered by hand when there is one', async () => {
    const custom = 'http://192.168.1.20:49400';
    await saveExtensionSettings({ useAutoDiscover: false, serverUrl: custom });
    setDesktopApp(custom, 10);
    companionsAt(NEW_URL);

    await handleWsNotAnswering();

    expect(asked).toEqual([`${custom}/health`]);
    expect(brokerCalls.connectedUrls).toEqual([]);
  });

  it('should stay with its own companion when another answers at a lower port', async () => {
    setDesktopApp(NEW_URL, 10);
    companionsAt(OLD_URL, NEW_URL);
    // Known for longer than the discovery is trusted without a scan.
    setSystemTime(Date.now() + 6 * 60 * 1000);

    await handleWsNotAnswering();

    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49401/ws']);
    expect(getConnectionState().desktopAppUrl).toBe(NEW_URL);
  });
});

describe('ensureConnection', () => {
  it('should try the known address first while it is still being retried', async () => {
    setDesktopApp(OLD_URL, 10);
    companionsAt(NEW_URL);

    await ensureConnection();

    expect(asked).toEqual([]);
    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49400/ws']);
  });

  it('should find a companion that moved, once the old address was given up', async () => {
    setDesktopApp(OLD_URL, 3);
    handleWsPermanentlyDisconnected();
    companionsAt(NEW_URL);

    expect(await ensureConnection()).toMatchObject({
      desktopAppUrl: NEW_URL,
      maxStreams: DEFAULT_MAX_CONCURRENT_STREAMS,
      error: null,
    });
    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49401/ws']);
  });

  it('should try the old address again when nothing answers anywhere', async () => {
    setDesktopApp(OLD_URL, 10);
    handleWsPermanentlyDisconnected();
    companionsAt();

    expect(await ensureConnection()).toMatchObject({ desktopAppUrl: OLD_URL, error: null });
    expect(brokerCalls.connectedUrls).toEqual(['ws://localhost:49400/ws']);
  });

  it('should say it is connected when the companion came back while it was looked for', async () => {
    setDesktopApp(OLD_URL, 10);
    handleWsPermanentlyDisconnected();
    companionsAt(OLD_URL);
    const companion = globalThis.fetch;
    globalThis.fetch = (async (input: string) => {
      setConnected(true);
      return companion(input);
    }) as unknown as typeof fetch;

    expect(await ensureConnection()).toMatchObject({ connected: true, desktopAppUrl: OLD_URL });
  });

  it('should say it is connected when the connection came back while it was asked for', async () => {
    setDesktopApp(OLD_URL, 10);
    runtime.getContexts = async () => {
      setConnected(true);
      return [{}];
    };

    expect(await ensureConnection()).toMatchObject({ connected: true, desktopAppUrl: OLD_URL });
  });
});

describe('reapplyServerConfig', () => {
  it('should forget a dismissed "No reply", as it was for another server', async () => {
    const custom = 'http://192.168.1.20:49400';
    setDesktopApp(OLD_URL, 10);
    setNetworkHealth('degraded', 'speakers_not_responding');
    chromeStorageData.local[NO_REPLY_DISMISSED_KEY] = true;
    await saveExtensionSettings({ useAutoDiscover: false, serverUrl: custom });
    companionsAt(custom);

    await reapplyServerConfig();

    expect(getConnectionState().desktopAppUrl).toBe(custom);
    expect(chromeStorageData.local[NO_REPLY_DISMISSED_KEY]).toBe(false);
  });
});
