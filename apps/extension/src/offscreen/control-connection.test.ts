import { afterEach, beforeEach, describe, expect, it } from 'bun:test';

import { resetChromeStub, runtimeMessages } from '../test-support/chrome-stub';
import { installFakeClock, type FakeClock } from '../test-support/fake-clock';
import { HandshakeSocket } from '../test-support/handshake-socket';
import {
  connectControlWebSocket,
  disconnectControlWebSocket,
  getWsStatus,
} from './control-connection';

const OLD_URL = 'ws://localhost:49400/ws';
const NEW_URL = 'ws://localhost:49401/ws';

const realWebSocket = globalThis.WebSocket;
let clock: FakeClock;
/** Every socket opened, oldest first. */
let sockets: HandshakeSocket[] = [];

/**
 * What the background was told, oldest first.
 * @param type - The message type
 * @returns The messages of that type
 */
const told = (type: string): unknown[] =>
  runtimeMessages.filter((m) => (m as { type: string }).type === type);

/**
 * Lets time pass with the desktop app down: every new attempt is refused.
 * @param ms - How long
 */
async function waitRefused(ms: number): Promise<void> {
  for (let t = 0; t < ms; t += 500) {
    sockets
      .filter((s) => s.readyState !== HandshakeSocket.CLOSED)
      .forEach((s) => s.serverClose(1006));
    await clock.advance(500);
  }
}

/**
 * The companion accepts a connection and sends its first message.
 * @param socket - The connection
 */
function answer(socket: HandshakeSocket): void {
  socket.open();
  socket.receive({ type: 'INITIAL_STATE', payload: {} });
}

beforeEach(() => {
  resetChromeStub();
  sockets = HandshakeSocket.instances = [];
  globalThis.WebSocket = HandshakeSocket as unknown as typeof WebSocket;
  clock = installFakeClock();
});

afterEach(() => {
  disconnectControlWebSocket();
  clock.restore();
  globalThis.WebSocket = realWebSocket;
});

describe('connectControlWebSocket', () => {
  it('should report a failed attempt and try the same address again', async () => {
    connectControlWebSocket(OLD_URL);
    sockets[0]!.serverClose(1006);

    expect(told('WS_DISCONNECTED')).toHaveLength(1);
    await clock.advance(500);
    expect(sockets.map((s) => s.url)).toEqual([OLD_URL, OLD_URL]);
  });

  it('should not report the connection lost when a replaced attempt fails late', () => {
    connectControlWebSocket(OLD_URL);
    connectControlWebSocket(NEW_URL);
    answer(sockets[1]!);
    expect(sockets[0]!.readyState).toBe(HandshakeSocket.CLOSED);
    sockets[0]!.serverClose(1006);

    expect(told('WS_DISCONNECTED')).toEqual([]);
    expect(getWsStatus().connected).toBe(true);
  });

  it('should cancel the waiting retry when it connects elsewhere', async () => {
    connectControlWebSocket(OLD_URL);
    sockets[0]!.serverClose(1006);
    connectControlWebSocket(NEW_URL);
    answer(sockets[1]!);
    await clock.advance(1000);

    expect(sockets.map((s) => s.url)).toEqual([OLD_URL, NEW_URL]);
  });

  it('should leave a connection to the same address alone, and replace one elsewhere', () => {
    connectControlWebSocket(OLD_URL);
    connectControlWebSocket(OLD_URL);
    answer(sockets[0]!);
    connectControlWebSocket(OLD_URL);
    expect(sockets).toHaveLength(1);

    connectControlWebSocket(NEW_URL);
    expect(sockets[0]!.readyState).toBe(HandshakeSocket.CLOSED);
    expect(sockets.map((s) => s.url)).toEqual([OLD_URL, NEW_URL]);
  });

  it('should give up after ten attempts, even when asked to connect again meanwhile', async () => {
    connectControlWebSocket(OLD_URL);
    await waitRefused(3000);
    connectControlWebSocket(OLD_URL);
    await waitRefused(60_000);

    // The first one, the one asked for, and ten more.
    expect(sockets).toHaveLength(12);
    expect(told('WS_PERMANENTLY_DISCONNECTED')).toHaveLength(1);
  });

  it('should look elsewhere and give up on time however often it is asked meanwhile', async () => {
    connectControlWebSocket(OLD_URL);
    answer(sockets[0]!);
    /** Opens the popup every 4 s, sooner than the later attempts come. */
    const waitImpatiently = async (ms: number): Promise<void> => {
      for (let t = 0; t < ms; t += 4000) {
        connectControlWebSocket(OLD_URL);
        await waitRefused(4000);
      }
    };

    // The time a restart takes.
    await waitImpatiently(20_000);
    expect(told('WS_NOT_ANSWERING')).toEqual([]);
    await waitImpatiently(4000);
    expect(told('WS_NOT_ANSWERING')).toHaveLength(1);

    await waitImpatiently(12_000);
    expect(told('WS_PERMANENTLY_DISCONNECTED')).toEqual([]);
    await waitRefused(4000);
    expect(told('WS_PERMANENTLY_DISCONNECTED')).toHaveLength(1);
    // None with giving up: what it found would start a new round.
    expect(told('WS_NOT_ANSWERING')).toHaveLength(3);
  });

  it('should start a whole new round after a companion that answered', async () => {
    connectControlWebSocket(OLD_URL);
    await waitRefused(27_500);
    expect(sockets.at(-1)!.readyState).toBe(HandshakeSocket.CONNECTING);
    answer(sockets.at(-1)!);
    const before = sockets.length;
    await waitRefused(30_000);

    expect(told('WS_PERMANENTLY_DISCONNECTED')).toEqual([]);
    expect(sockets.length - before).toBe(8);
  });

  it('should report the old companion lost when it leaves it for another', () => {
    connectControlWebSocket(OLD_URL);
    answer(sockets[0]!);
    connectControlWebSocket(NEW_URL);
    expect(told('WS_DISCONNECTED')).toHaveLength(1);

    // Its own close comes late, and is not the new one's.
    sockets[0]!.serverClose(1006);
    expect(told('WS_DISCONNECTED')).toHaveLength(1);
  });

  it("should pass on the speakers' health from the companion's first message", () => {
    connectControlWebSocket(OLD_URL);
    sockets[0]!.open();
    const health = { networkHealth: 'degraded', networkHealthReason: 'speakers_not_responding' };
    sockets[0]!.receive({ type: 'INITIAL_STATE', payload: health });

    expect(told('WS_CONNECTED')).toEqual([expect.objectContaining(health)]);
  });

  it('should end the attempts, and say nothing, when it is closed on purpose', async () => {
    connectControlWebSocket(OLD_URL);
    await waitRefused(5000);
    const [attempts, reports] = [sockets.length, told('WS_DISCONNECTED').length];
    disconnectControlWebSocket();
    await waitRefused(60_000);

    expect(sockets).toHaveLength(attempts);
    expect(told('WS_DISCONNECTED')).toHaveLength(reports);
    expect(getWsStatus().connected).toBe(false);
  });
});

describe('a companion that goes silent', () => {
  /**
   * Lets time pass with the connection open.
   * @param ms - How long
   * @param answering - Whether the companion answers each heartbeat
   */
  async function waitOpen(ms: number, answering: boolean): Promise<void> {
    for (let t = 0; t < ms; t += 1000) {
      const sent = sockets[0]!.sent.length;
      await clock.advance(1000);
      if (answering && sockets[0]!.sent.length > sent) {
        sockets[0]!.receive({ type: 'HEARTBEAT_ACK' });
      }
    }
  }

  beforeEach(() => {
    connectControlWebSocket(OLD_URL);
    answer(sockets[0]!);
  });

  it('should keep a connection whose heartbeats are answered', async () => {
    await waitOpen(120_000, true);

    expect(sockets).toHaveLength(1);
    expect(getWsStatus().connected).toBe(true);
  });

  it('should send one heartbeat at a time after replacing a connection that is closing', async () => {
    sockets[0]!.readyState = HandshakeSocket.CLOSING;
    connectControlWebSocket(OLD_URL);
    answer(sockets[1]!);
    await clock.advance(5000);

    expect(sockets[1]!.sent).toHaveLength(1);
  });

  it('should count any message as an answer', async () => {
    await waitOpen(15_000, false);
    sockets[0]!.receive({ category: 'sonos', type: 'groupVolume' });
    await waitOpen(15_000, false);

    expect(getWsStatus().connected).toBe(true);
  });

  it('should drop the connection and connect again when nothing is answered', async () => {
    await waitOpen(21_000, false);

    expect(sockets[0]!.readyState).toBe(HandshakeSocket.CLOSED);
    expect(told('WS_DISCONNECTED')).toHaveLength(1);
    // It may have moved: no restart leaves an address that accepts and says nothing.
    expect(told('WS_NOT_ANSWERING')).toHaveLength(1);
    expect(sockets.map((s) => s.url)).toEqual([OLD_URL, OLD_URL]);
  });

  it('should not report the loss again when the dead connection closes late', async () => {
    await waitOpen(20_000, false);
    expect(told('WS_DISCONNECTED')).toHaveLength(1);
    sockets[0]!.serverClose(1006);

    expect(told('WS_DISCONNECTED')).toHaveLength(1);
  });
});

describe('an address that never answers', () => {
  /**
   * Lets time pass on an address where nothing answers, opening the popup every 4 s.
   * @param ms - How long
   * @param accepting - Whether it accepts each connection
   */
  async function waitSilent(ms: number, accepting: boolean): Promise<void> {
    for (let t = 0; t < ms && !told('WS_PERMANENTLY_DISCONNECTED').length; t += 500) {
      if (t % 4000 === 0) connectControlWebSocket(OLD_URL);
      const last = sockets.at(-1)!;
      if (accepting && last.readyState === HandshakeSocket.CONNECTING) last.open();
      await clock.advance(500);
    }
  }

  for (const [what, accepting] of [
    ['accepts nothing and refuses nothing', false],
    ['belongs to another program', true],
  ] as const) {
    it(`should have the other ports looked at soon when it ${what}`, async () => {
      await waitSilent(6000, accepting);

      expect(told('WS_NOT_ANSWERING')).toHaveLength(1);
    });

    it(`should give up when it ${what}`, async () => {
      await waitSilent(120_000, accepting);

      expect(told('WS_PERMANENTLY_DISCONNECTED')).toHaveLength(1);
      expect(told('WS_NOT_ANSWERING')).toHaveLength(10);
    });
  }
});
