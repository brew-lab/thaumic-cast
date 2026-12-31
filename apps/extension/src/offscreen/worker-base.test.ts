import { afterEach, beforeEach, describe, expect, it, mock, spyOn } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  createEncoderConfig,
  getStreamingPolicy,
  toWireEncoderConfig,
  WsMessageSchema,
} from '@thaumic-cast/protocol';

import { autoStopMessageKey } from '../lib/auto-stop-message';
import { installFakeClock, type FakeClock } from '../test-support/fake-clock';
import { HandshakeSocket } from '../test-support/handshake-socket';
import {
  connectWebSocket,
  createWorkerState,
  enqueueFrame,
  flushFrameQueue,
  flushQueuedFrames,
  FRAME_QUEUE_MAX_BYTES,
  handleCommonMessage,
  FRAME_QUEUE_TARGET_BYTES,
  HEARTBEAT_INTERVAL_MS,
  isWsBackpressured,
  parseServerMessage,
  refusalKey,
  sendOrEnqueue,
  type WorkerState,
} from './worker-base';

/**
 * Stand-in for the streaming WebSocket. Every send grows `bufferedAmount` the
 * way a real socket does until the test drains it, so backpressure can be
 * driven from the test without timing.
 */
interface FakeSocket {
  readyState: number;
  bufferedAmount: number;
  sent: Uint8Array[];
  send(frame: Uint8Array): void;
}

function createSocket(readyState: number = WebSocket.OPEN): FakeSocket {
  return {
    readyState,
    bufferedAmount: 0,
    sent: [],
    send(frame) {
      this.sent.push(frame);
      this.bufferedAmount += frame.byteLength;
    },
  };
}

function frame(marker: number, length = 4): Uint8Array<ArrayBuffer> {
  return new Uint8Array(new ArrayBuffer(length)).fill(marker);
}

function markers(frames: Uint8Array[]): number[] {
  return frames.map((f) => f[0]!);
}

/** A worker state with a fresh socket and a policy whose high-water mark fits small test frames. */
function createState(
  mode: 'quality' | 'realtime',
  socket: FakeSocket,
  wsBufferHighWater = 8,
): WorkerState {
  const state = createWorkerState('test-worker');
  state.socket = socket as unknown as WebSocket;
  state.policy = { ...getStreamingPolicy(mode), wsBufferHighWater };
  // Overflow trimming logs a warning; keep the test output readable.
  spyOn(state.log, 'warn').mockImplementation(() => {});
  return state;
}

let socket: FakeSocket;

beforeEach(() => {
  socket = createSocket();
});

describe('isWsBackpressured', () => {
  it('should report backpressure once the socket buffer reaches the high-water mark', () => {
    const state = createState('quality', socket, 8);

    expect(isWsBackpressured(state)).toBe(false);
    socket.bufferedAmount = 8;
    expect(isWsBackpressured(state)).toBe(true);
  });

  it('should report no backpressure without a socket or policy', () => {
    expect(isWsBackpressured(createWorkerState('bare'))).toBe(false);
  });
});

describe('sendOrEnqueue in realtime mode', () => {
  it('should send straight to the socket when there is room', () => {
    const state = createState('realtime', socket);

    expect(sendOrEnqueue(state, frame(1))).toBe(true);
    expect(markers(socket.sent)).toEqual([1]);
    expect(state.frameQueue).toHaveLength(0);
  });

  it('should drop the frame instead of queueing when the socket is backpressured', () => {
    const state = createState('realtime', socket);
    socket.bufferedAmount = 8;

    expect(sendOrEnqueue(state, frame(1))).toBe(false);
    expect(socket.sent).toHaveLength(0);
    expect(state.frameQueue).toHaveLength(0);
  });
});

describe('sendOrEnqueue in quality mode', () => {
  it('should send straight to the socket when the queue is empty and there is room', () => {
    const state = createState('quality', socket);

    expect(sendOrEnqueue(state, frame(1))).toBe(true);
    expect(markers(socket.sent)).toEqual([1]);
    expect(state.frameQueue).toHaveLength(0);
  });

  it('should queue the frame instead of dropping it when the socket is backpressured', () => {
    const state = createState('quality', socket);
    socket.bufferedAmount = 8;

    expect(sendOrEnqueue(state, frame(1))).toBe(true);
    expect(socket.sent).toHaveLength(0);
    expect(markers(state.frameQueue)).toEqual([1]);
    expect(state.frameQueueBytes).toBe(4);
  });

  it('should flush queued frames ahead of a new frame once the socket has room', () => {
    const state = createState('quality', socket, 100);
    socket.bufferedAmount = 100;
    sendOrEnqueue(state, frame(1));
    sendOrEnqueue(state, frame(2));
    socket.bufferedAmount = 0;

    sendOrEnqueue(state, frame(3));

    expect(markers(socket.sent)).toEqual([1, 2, 3]);
    expect(state.frameQueue).toHaveLength(0);
  });

  it('should append behind frames that could not be flushed so order is preserved', () => {
    // High-water mark of 8 with 4-byte frames: only two sends fit before the socket fills.
    const state = createState('quality', socket, 8);
    socket.bufferedAmount = 8;
    sendOrEnqueue(state, frame(1));
    sendOrEnqueue(state, frame(2));
    sendOrEnqueue(state, frame(3));
    socket.bufferedAmount = 0;

    sendOrEnqueue(state, frame(4));

    expect(markers(socket.sent)).toEqual([1, 2]);
    expect(markers(state.frameQueue)).toEqual([3, 4]);
  });

  it('should copy the frame on request so a reused buffer cannot corrupt the queue', () => {
    const state = createState('quality', socket);
    socket.bufferedAmount = 8;
    const reused = frame(1);

    sendOrEnqueue(state, reused, true);
    reused.fill(9);

    expect(markers(state.frameQueue)).toEqual([1]);
  });

  it('should refuse to send or queue while the socket is not open', () => {
    const state = createState('quality', createSocket(WebSocket.CLOSED));

    expect(sendOrEnqueue(state, frame(1))).toBe(false);
    expect(state.frameQueue).toHaveLength(0);
  });
});

describe('enqueueFrame overflow', () => {
  it('should drop the oldest frames down to the target size and count them', () => {
    const state = createState('quality', socket);
    const mib = 1024 * 1024;
    const frameCount = Math.ceil(FRAME_QUEUE_MAX_BYTES / mib) + 1;

    for (let i = 1; i <= frameCount; i++) enqueueFrame(state, frame(i, mib));

    expect(state.frameQueueBytes).toBeLessThanOrEqual(FRAME_QUEUE_TARGET_BYTES);
    expect(state.frameQueueBytes).toBe(state.frameQueue.length * mib);
    expect(state.frameQueueOverflowDrops).toBe(frameCount - state.frameQueue.length);
    expect(markers(state.frameQueue).at(-1)).toBe(frameCount);
    expect(markers(state.frameQueue)).toEqual(
      markers(state.frameQueue).map((_, i, all) => all[0]! + i),
    );
  });
});

describe('flushFrameQueue', () => {
  it('should send queued frames in order until the socket fills and report the count', () => {
    const state = createState('quality', socket, 8);
    for (const marker of [1, 2, 3]) enqueueFrame(state, frame(marker));

    expect(flushFrameQueue(state)).toBe(2);
    expect(markers(socket.sent)).toEqual([1, 2]);
    expect(markers(state.frameQueue)).toEqual([3]);
    expect(state.frameQueueBytes).toBe(4);
  });

  it('should send nothing while the socket is not open', () => {
    const state = createState('quality', createSocket(WebSocket.CONNECTING));
    enqueueFrame(state, frame(1));

    expect(flushFrameQueue(state)).toBe(0);
    expect(markers(state.frameQueue)).toEqual([1]);
  });
});

describe('flushQueuedFrames', () => {
  it('should drain the whole queue on shutdown regardless of backpressure', () => {
    const state = createState('quality', socket, 8);
    for (const marker of [1, 2, 3, 4]) enqueueFrame(state, frame(marker));
    socket.bufferedAmount = 8;

    flushQueuedFrames(state);

    expect(markers(socket.sent)).toEqual([1, 2, 3, 4]);
    expect(state.frameQueue).toHaveLength(0);
    expect(state.frameQueueBytes).toBe(0);
  });

  it('should keep the queue when the socket is already gone', () => {
    const state = createState('quality', createSocket(WebSocket.CLOSED));
    enqueueFrame(state, frame(1));

    flushQueuedFrames(state);

    expect(markers(state.frameQueue)).toEqual([1]);
  });
});

/** The `ERROR` message as core serialises it; a thaumic-core test pins the same file. */
const WS_ERROR_FIXTURE: unknown = JSON.parse(
  readFileSync(
    join(import.meta.dir, '../../../../packages/protocol/fixtures/ws-error.json'),
    'utf8',
  ),
);

describe('refusalKey', () => {
  it('should use this extension’s words for a refusal it knows', () => {
    const message = "'brave.exe' is not running";
    expect(refusalKey({ message, code: 'browser_not_running' })).toBe('error_browser_not_running');
  });

  it('should tell a cast stopped while it started as one that was stopped later', () => {
    const message = 'The cast was stopped before it began';
    expect(refusalKey({ message, code: 'cast_stopped' })).toBe(
      autoStopMessageKey('stream_ended', false),
    );
  });

  it('should show the companion’s own words for any other refusal', () => {
    expect(refusalKey({ message: 'Invalid channels: 6' })).toBe('Invalid channels: 6');
    expect(refusalKey({ message: 'Not today', code: 'new_reason' })).toBe('Not today');
  });
});

describe('parseServerMessage', () => {
  it('should keep the code of a refusal', () => {
    const payload = { message: 'not running', code: 'browser_not_running' };
    expect(parseServerMessage({ type: 'ERROR', payload })).toEqual({ type: 'ERROR', payload });
  });

  it('should read the ERROR message core sends', () => {
    expect(parseServerMessage(WS_ERROR_FIXTURE)).toEqual({
      type: 'ERROR',
      payload: { message: 'Unsupported codec "opus"' },
    });
  });

  it('should read the ERROR shape older companions send', () => {
    expect(parseServerMessage({ type: 'ERROR', message: 'Invalid channels: 6' })).toEqual({
      type: 'ERROR',
      payload: { message: 'Invalid channels: 6' },
    });
  });

  it('should skip broadcasts, initial state and anything malformed', () => {
    expect(parseServerMessage({ category: 'sonos', type: 'transportState' })).toBeNull();
    expect(parseServerMessage({ type: 'INITIAL_STATE', payload: {} })).toBeNull();
    expect(parseServerMessage({ type: 'ERROR' })).toBeNull();
    expect(parseServerMessage({ type: 'ERROR', message: 42 })).toBeNull();
    expect(parseServerMessage('ERROR')).toBeNull();
    expect(parseServerMessage(null)).toBeNull();
  });
});

describe('connectWebSocket handshake', () => {
  const realWebSocket = globalThis.WebSocket;
  const handshake = {
    type: 'HANDSHAKE' as const,
    payload: { encoderConfig: toWireEncoderConfig(createEncoderConfig({ codec: 'aac-lc' })) },
  };
  let state: WorkerState;

  /** Starts a connection and returns the socket once it has sent its handshake. */
  function connect(): { socket: HandshakeSocket; streamId: Promise<string> } {
    const streamId = connectWebSocket(state, 'ws://companion/ws', handshake);
    const opened = HandshakeSocket.instances.at(-1)!;
    opened.open();
    return { socket: opened, streamId };
  }

  beforeEach(() => {
    HandshakeSocket.instances = [];
    globalThis.WebSocket = HandshakeSocket as unknown as typeof WebSocket;
    state = createWorkerState('test-worker');
    for (const level of ['info', 'warn', 'error'] as const) {
      spyOn(state.log, level).mockImplementation(() => {});
    }
  });

  afterEach(() => {
    if (state.heartbeatInterval) clearInterval(state.heartbeatInterval);
    globalThis.WebSocket = realWebSocket;
  });

  it('should send the handshake and resolve with the stream id', async () => {
    const { socket: opened, streamId } = connect();
    expect(opened.sent).toEqual([JSON.stringify(handshake)]);

    opened.receive({ type: 'HANDSHAKE_ACK', payload: { streamId: 'stream-1' } });

    expect(await streamId).toBe('stream-1');
    expect(state.streamId).toBe('stream-1');
  });

  it("should reject with the server's message when it refuses the handshake", async () => {
    const { socket: opened, streamId } = connect();

    // Core sends ERROR and then closes; the close must not replace the message.
    opened.receive(WS_ERROR_FIXTURE);
    opened.serverClose(1005);

    expect(streamId).rejects.toThrow('Unsupported codec "opus"');
  });

  it('should reject with the message of an older companion too', async () => {
    const { socket: opened, streamId } = connect();

    opened.receive({
      type: 'ERROR',
      message: 'Invalid channels: 6. Must be 1 (mono) or 2 (stereo).',
    });
    opened.serverClose(1005);

    expect(streamId).rejects.toThrow('Invalid channels: 6');
  });

  it('should fall back to the close code when the server says nothing', async () => {
    const { socket: opened, streamId } = connect();

    opened.serverClose(1006);

    expect(streamId).rejects.toThrow('WebSocket closed during handshake: Code 1006');
  });

  describe('a connection that is lost', () => {
    let clock: FakeClock;
    let opened: HandshakeSocket;
    /** What the main thread was told, oldest first. */
    let posted: unknown[];

    beforeEach(async () => {
      clock = installFakeClock();
      posted = [];
      spyOn(self, 'postMessage').mockImplementation((message: unknown) => {
        posted.push(message);
      });
      const connection = connect();
      opened = connection.socket;
      opened.receive({ type: 'HANDSHAKE_ACK', payload: { streamId: 'stream-1' } });
      await connection.streamId;
    });

    afterEach(() => {
      mock.restore();
      clock.restore();
    });

    it('should say so once six heartbeats are unanswered, and only once', async () => {
      await clock.advance(34_000);
      expect(posted).toEqual([]);

      await clock.advance(60_000);
      expect(posted).toEqual([{ type: 'CONNECTION_LOST' }]);
    });

    it('should keep a cast whose heartbeats are answered', async () => {
      for (let t = 0; t < 120_000; t += HEARTBEAT_INTERVAL_MS) {
        await clock.advance(HEARTBEAT_INTERVAL_MS);
        opened.receive({ type: 'HEARTBEAT_ACK' });
      }

      expect(posted).toEqual([]);
    });

    it('should count any message as an answer, and start over from it', async () => {
      await clock.advance(34_000);
      opened.receive({ category: 'sonos', type: 'transportState' });
      await clock.advance(30_000);
      expect(posted).toEqual([]);

      await clock.advance(5000);
      expect(posted).toHaveLength(1);
    });

    it('should say so at once when the companion closes it just after an answer', async () => {
      await clock.advance(HEARTBEAT_INTERVAL_MS);
      opened.receive({ type: 'HEARTBEAT_ACK' });
      opened.serverClose(1006);

      expect(posted).toEqual([{ type: 'CONNECTION_LOST' }]);
    });
  });
});

describe('START_PLAYBACK', () => {
  it('should send the start volume to the companion in the shape the protocol defines', () => {
    const sent: string[] = [];
    const state = createState('quality', socket);
    state.socket = {
      readyState: WebSocket.OPEN,
      send: (text: string) => sent.push(text),
    } as unknown as WebSocket;

    const handled = handleCommonMessage(
      state,
      {
        type: 'START_PLAYBACK',
        speakerIps: ['192.168.1.10'],
        videoSyncEnabled: false,
        startVolume: { limit: 30, rooms: { RINCON_KITCHEN: 45 } },
      },
      () => {},
    );

    expect(handled).toBe(true);
    const message = WsMessageSchema.parse(JSON.parse(sent[0]!));
    expect(message.type === 'START_PLAYBACK' && message.payload.startVolume).toEqual({
      limit: 30,
      rooms: { RINCON_KITCHEN: 45 },
    });
  });
});
