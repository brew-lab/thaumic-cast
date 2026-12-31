import { afterEach, beforeEach, describe, expect, it } from 'bun:test';

import { KeyedError, errorParamsOf } from '../lib/keyed-error';
import { StreamSession } from './stream-session';
import type { WorkerOutboundMessage } from './worker-messages';

/**
 * Stand-in for the session's worker. It answers the init message with
 * CONNECTED, as a worker whose handshake succeeded does, and lets the test
 * post anything else the worker would.
 */
class FakeWorker {
  static last: FakeWorker | null = null;
  onmessage: ((event: MessageEvent<WorkerOutboundMessage>) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  posted: Array<{ type: string }> = [];

  /** Records the instance so the test can reach it. */
  constructor() {
    FakeWorker.last = this;
  }

  /**
   * Records a message from the session and answers an init with CONNECTED.
   * @param msg - The message the session posted
   * @param msg.type - Its type
   */
  postMessage(msg: { type: string }): void {
    this.posted.push(msg);
    if (msg.type.startsWith('INIT')) {
      queueMicrotask(() => this.emit({ type: 'CONNECTED', streamId: 'stream-1' }));
    }
  }

  /**
   * Delivers a worker message to the session.
   * @param msg - The message the worker would post
   */
  emit(msg: WorkerOutboundMessage): void {
    this.onmessage?.({ data: msg } as MessageEvent<WorkerOutboundMessage>);
  }

  /** Does nothing; the fake has no thread to end. */
  terminate(): void {}
}

const RATE_PARAMS = { rate: 44100, declared: 48000 };

describe('StreamSession: a session that ends', () => {
  const realWorker = globalThis.Worker;
  let errors: Array<{ error: string; reason?: string }>;
  let session: StreamSession;
  let worker: FakeWorker;

  beforeEach(async () => {
    globalThis.Worker = FakeWorker as unknown as typeof Worker;
    errors = [];
    // Browser capture has no audio pipeline to set up; the worker messages
    // under test are handled the same way for every session.
    session = StreamSession.forBrowserCapture(
      { codec: 'pcm', sampleRate: 48000, channels: 2 } as never,
      'http://127.0.0.1:1',
      (error, reason) => errors.push({ error, reason }),
    );
    await session.init();
    worker = FakeWorker.last!;
  });

  afterEach(() => {
    session.stop();
    globalThis.Worker = realWorker;
  });

  it('should reject waitForReady with the keyed error and its params, not time out', async () => {
    const ready = session.waitForReady(5000);
    worker.emit({ type: 'CAPTURE_RATE_ERROR', reason: 'pcm_rate_changed', params: RATE_PARAMS });

    const err = await ready.catch((e: unknown) => e);
    expect(err).toBeInstanceOf(KeyedError);
    expect((err as Error).message).toBe('auto_stop_pcm_rate_changed');
    expect(errorParamsOf(err)).toEqual(RATE_PARAMS);
    expect(errors).toEqual([{ error: 'auto_stop_pcm_rate_changed', reason: 'pcm_rate_changed' }]);
  });

  it('should fail a waitForReady that starts after the rate stop', async () => {
    worker.emit({
      type: 'CAPTURE_RATE_ERROR',
      reason: 'pcm_rate_unsupported',
      params: RATE_PARAMS,
    });

    const err = await session.waitForReady(5000).catch((e: unknown) => e);
    expect((err as Error).message).toBe('auto_stop_pcm_rate_unsupported');
    expect(errorParamsOf(err)).toEqual(RATE_PARAMS);
  });

  it('should fail startPlayback with the keyed error after the rate stop', async () => {
    worker.emit({ type: 'CAPTURE_RATE_ERROR', reason: 'pcm_rate_changed', params: RATE_PARAMS });

    const err = await session
      .startPlayback({ speakerIps: ['192.168.1.20'] })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(KeyedError);
    expect(errorParamsOf(err)).toEqual(RATE_PARAMS);
  });

  it('should still resolve waitForReady on STREAM_READY', async () => {
    const ready = session.waitForReady(5000);
    worker.emit({ type: 'STREAM_READY', bufferSize: 3 } as WorkerOutboundMessage);
    await ready;
  });

  /**
   * Starts playback on one room and waits until the worker has been asked.
   * @returns What the start fails with, once it does
   */
  async function waitingStart(): Promise<{ failure: Promise<unknown> }> {
    worker.emit({ type: 'STREAM_READY', bufferSize: 3 } as WorkerOutboundMessage);
    const failure = session
      .startPlayback({ speakerIps: ['192.168.1.20'] }, 1000)
      .catch((e: unknown) => e);
    await Promise.resolve();
    expect(worker.posted.at(-1)?.type).toBe('START_PLAYBACK');
    return { failure };
  }

  it('should stop the cast and say why when the connection is lost', () => {
    worker.emit({ type: 'CONNECTION_LOST' });

    expect(errors).toEqual([{ error: 'auto_stop_connection_lost', reason: 'connection_lost' }]);
    expect(worker.posted.at(-1)).toEqual({ type: 'STOP' });
  });

  it('should fail a waiting start with the reason when the connection is lost', async () => {
    const { failure } = await waitingStart();

    worker.emit({ type: 'CONNECTION_LOST' });

    const err = await failure;
    expect((err as Error).message).toBe('auto_stop_connection_lost');
    expect(errorParamsOf(err)).toEqual({});
  });

  it('should report its end once, for the first reason', () => {
    worker.emit({ type: 'CAPTURE_RATE_ERROR', reason: 'pcm_rate_changed', params: RATE_PARAMS });
    worker.emit({ type: 'CONNECTION_LOST' });

    expect(errors.map((e) => e.reason)).toEqual(['pcm_rate_changed']);
  });

  it('should report nothing once it was stopped', () => {
    session.stop();
    worker.emit({ type: 'CONNECTION_LOST' });
    worker.emit({ type: 'BROWSER_CAPTURE_ERROR', error: 'gone', reason: 'process_exited' });

    expect(errors).toEqual([]);
  });

  it.each([
    ['process_exited', 'process_exited'],
    ['solar_flare', 'capture_error'],
  ])('should end for a browser capture that failed with %s as %s', async (sent, reason) => {
    const { failure } = await waitingStart();

    worker.emit({ type: 'BROWSER_CAPTURE_ERROR', error: 'gone', reason: sent });

    expect(errors).toEqual([{ error: `auto_stop_${reason}`, reason }]);
    expect(((await failure) as Error).message).toBe(`auto_stop_${reason}`);
    expect(worker.posted.at(-1)).toEqual({ type: 'STOP' });
  });

  it('should fail a wait for the stream, and any later start, once stopped', async () => {
    const ready = session.waitForReady(1000).catch((e: unknown) => e);

    session.stop();

    expect(((await ready) as Error).message).toBe('The session has stopped');
    expect(session.startPlayback({ speakerIps: ['192.168.1.20'] }, 1000)).rejects.toThrow(
      'The session has stopped',
    );
  });
});

describe('StreamSession: overlapping playback starts', () => {
  const realWorker = globalThis.Worker;
  let session: StreamSession;
  let worker: FakeWorker;

  beforeEach(async () => {
    globalThis.Worker = FakeWorker as unknown as typeof Worker;
    session = StreamSession.forBrowserCapture(
      { codec: 'pcm', sampleRate: 48000, channels: 2 } as never,
      'http://127.0.0.1:1',
    );
    await session.init();
    worker = FakeWorker.last!;
    const ready = session.waitForReady(5000);
    worker.emit({ type: 'STREAM_READY', bufferSize: 3 } as WorkerOutboundMessage);
    await ready;
  });

  afterEach(() => {
    session.stop();
    globalThis.Worker = realWorker;
  });

  const starts = (): string[][] =>
    worker.posted
      .filter((msg) => msg.type === 'START_PLAYBACK')
      .map((msg) => (msg as unknown as { speakerIps: string[] }).speakerIps);

  const results = (ip: string, success: boolean, callId?: string): WorkerOutboundMessage =>
    ({
      type: 'PLAYBACK_RESULTS',
      callId,
      results: [{ speakerIp: ip, success }],
    }) as WorkerOutboundMessage;

  const callIds = (): (string | undefined)[] =>
    worker.posted
      .filter((msg) => msg.type === 'START_PLAYBACK')
      .map((msg) => (msg as unknown as { callId?: string }).callId);

  it('should send a second start only after the first has its results, and give each its own', async () => {
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] });
    const second = session.startPlayback({ speakerIps: ['10.0.0.2'] });
    await Promise.resolve();
    expect(starts()).toEqual([['10.0.0.1']]);

    worker.emit(results('10.0.0.1', true));
    expect(await first).toEqual([{ speakerIp: '10.0.0.1', success: true }]);
    await Promise.resolve();
    expect(starts()).toEqual([['10.0.0.1'], ['10.0.0.2']]);

    worker.emit(results('10.0.0.2', false));
    expect(await second).toEqual([{ speakerIp: '10.0.0.2', success: false }]);
  });

  it("should not let an earlier call's timer drop a later call's results", async () => {
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 20);
    await Promise.resolve();
    worker.emit(results('10.0.0.1', true));
    await first;

    // The first call's 20 ms timer would have run out by now; the add is still waiting.
    const add = session.startPlayback({ speakerIps: ['10.0.0.2'] }, 1000);
    await new Promise((resolve) => setTimeout(resolve, 40));
    worker.emit(results('10.0.0.2', true));
    expect(await add).toEqual([{ speakerIp: '10.0.0.2', success: true }]);
  });

  it('should start the next call after one times out', async () => {
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 10);
    const second = session.startPlayback({ speakerIps: ['10.0.0.2'] }, 1000);
    expect(await first.catch((e: Error) => e.message)).toBe(
      'Timeout waiting for playback to start',
    );
    await Promise.resolve();
    worker.emit(results('10.0.0.2', true));
    expect(await second).toEqual([{ speakerIp: '10.0.0.2', success: true }]);
  });

  it("should ignore a timed-out call's late results instead of handing them to the next", async () => {
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 10);
    const second = session.startPlayback({ speakerIps: ['10.0.0.2'] }, 1000);
    await first.catch(() => undefined);
    await Promise.resolve();
    worker.emit(results('10.0.0.1', true));
    worker.emit(results('10.0.0.2', false));
    expect(await second).toEqual([{ speakerIp: '10.0.0.2', success: false }]);
  });

  it('should name each call after its stream, counting up', async () => {
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] });
    await Promise.resolve();
    worker.emit(results('10.0.0.1', true, 'stream-1:1'));
    await first;
    const second = session.startPlayback({ speakerIps: ['10.0.0.1'] });
    await Promise.resolve();
    expect(callIds()).toEqual(['stream-1:1', 'stream-1:2']);
    worker.emit(results('10.0.0.1', true, 'stream-1:2'));
    await second;
  });

  it("should ignore a late reply for the same speaker that echoes an earlier call's id", async () => {
    // Try again on the same room: the speaker filter alone could not tell the replies apart.
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 10);
    const retry = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 1000);
    await first.catch(() => undefined);
    await Promise.resolve();
    worker.emit(results('10.0.0.1', false, 'stream-1:1'));
    worker.emit(results('10.0.0.1', true, 'stream-1:2'));
    expect(await retry).toEqual([{ speakerIp: '10.0.0.1', success: true }]);
  });

  it("should ignore a late error that echoes an earlier call's id", async () => {
    const first = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 10);
    const retry = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 1000);
    await first.catch(() => undefined);
    await Promise.resolve();
    worker.emit({ type: 'PLAYBACK_ERROR', message: 'late', callId: 'stream-1:1' });
    worker.emit(results('10.0.0.1', true, 'stream-1:2'));
    expect(await retry).toEqual([{ speakerIp: '10.0.0.1', success: true }]);
  });

  it("should take an error with no call id as the waiting call's, as from an older companion", async () => {
    const call = session.startPlayback({ speakerIps: ['10.0.0.1'] }, 1000);
    await Promise.resolve();
    worker.emit({ type: 'PLAYBACK_ERROR', message: 'Speaker refused' });
    expect(await call.catch((e: Error) => e.message)).toBe('Speaker refused');
  });
});
