/**
 * Replaces the offscreen broker for every extension test.
 *
 * Loaded through `bunfig.toml` (`[test] preload`). `mock.module` in bun is
 * process-wide and survives across test files in whatever order bun runs
 * them, so a mock installed inside one test file would silently reach any
 * file that runs after it. Installing it here makes that global scope
 * deliberate: no unit test ever wants the real broker, which talks to an
 * offscreen document over `chrome.runtime.sendMessage`.
 *
 * Tests inspect and reset what the mock recorded through `brokerCalls`.
 */

import { mock } from 'bun:test';
import type { StartVolume } from '@thaumic-cast/protocol';
import type { PlaybackRequest, StartPlaybackResponse } from '../lib/messages';

/** The arguments of one `startPlayback` call. */
export interface StartPlaybackCall {
  tabId: number;
  speakerIps: string[];
  startVolume: StartVolume | undefined;
  /** The rooms, when the request names them (a companion that regroups). */
  rooms?: string[];
}

/** Calls the mocked broker received, oldest first. */
export const brokerCalls = {
  /** Tab ids passed to `stopSession`. */
  stoppedTabs: [] as number[],
  /** Calls to `startPlayback`. */
  startedPlayback: [] as StartPlaybackCall[],
  /** Tab ids passed to `startCapture`. */
  startedCapture: [] as number[],
  /** Browser names passed to `startBrowserCapture`. */
  capturedBrowsers: [] as string[],
  /** Addresses passed to `connectWebSocket`. */
  connectedUrls: [] as string[],
};

/** One speaker's answer to a `startPlayback` call. */
export interface PlaybackResult {
  speakerIp: string;
  success: boolean;
  error?: string;
}

/**
 * How the mocked `startPlayback` answers: by default it resolves with nothing,
 * as an offscreen document that did not answer. Set `playbackResult` to answer
 * each speaker, or `castEnded` to answer as a cast that ended meanwhile.
 */
export const brokerReplies = {
  playbackResult: undefined as ((speakerIp: string) => PlaybackResult) | undefined,
  /** Called before each answer. */
  beforeAnswer: undefined as (() => void) | undefined,
  castEnded: false,
  /** Set to make `stopSession` fail with it, as an offscreen document that could not stop. */
  stopError: undefined as Error | undefined,
};

/**
 * Makes the next starts answer that every speaker plays, but only once something has happened.
 * @param happens - It
 * @param refuses - The speaker that does not play, if any
 */
export function answerAfter(happens: () => void, refuses?: string): void {
  brokerReplies.beforeAnswer = happens;
  brokerReplies.playbackResult = (speakerIp) => ({ speakerIp, success: speakerIp !== refuses });
}

/**
 * Empties every recorded call and answer.
 */
export function resetBrokerCalls(): void {
  brokerCalls.stoppedTabs.length = 0;
  brokerCalls.startedPlayback.length = 0;
  brokerCalls.startedCapture.length = 0;
  brokerCalls.capturedBrowsers.length = 0;
  brokerCalls.connectedUrls.length = 0;
  brokerReplies.playbackResult = undefined;
  brokerReplies.beforeAnswer = undefined;
  brokerReplies.castEnded = false;
  brokerReplies.stopError = undefined;
}

mock.module('../background/offscreen-broker', () => ({
  offscreenBroker: {
    async disconnectWebSocket(): Promise<void> {},
    async stopPlaybackSpeaker(): Promise<boolean> {
      return true;
    },
    async connectWebSocket(url: string): Promise<void> {
      brokerCalls.connectedUrls.push(url);
    },
    async startCapture(tabId: number): Promise<{ success: boolean; streamId: string }> {
      brokerCalls.startedCapture.push(tabId);
      return { success: true, streamId: `stream-${tabId}` };
    },
    async startBrowserCapture(
      tabId: number,
      _baseUrl: string,
      _encoderConfig: unknown,
      browserName: string,
    ): Promise<{ success: boolean; streamId: string }> {
      brokerCalls.capturedBrowsers.push(browserName);
      return { success: true, streamId: `stream-${tabId}` };
    },
    async stopSession(tabId: number): Promise<void> {
      brokerCalls.stoppedTabs.push(tabId);
      if (brokerReplies.stopError) throw brokerReplies.stopError;
    },
    async startPlayback(
      tabId: number,
      request: PlaybackRequest,
    ): Promise<StartPlaybackResponse | undefined> {
      const { speakerIps, startVolume, rooms } = request;
      brokerCalls.startedPlayback.push({
        tabId,
        speakerIps,
        startVolume,
        ...(rooms ? { rooms } : {}),
      });
      if (brokerReplies.castEnded) {
        return { success: false, results: [], error: 'The session has stopped', ended: true };
      }
      const answer = brokerReplies.playbackResult;
      if (!answer) return undefined;
      brokerReplies.beforeAnswer?.();
      const results = speakerIps.map(answer);
      return { success: results.some((r) => r.success), results };
    },
  },
}));
