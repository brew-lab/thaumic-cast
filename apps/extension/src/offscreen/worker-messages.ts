/**
 * Message types for communication between StreamSession and AudioConsumerWorker.
 *
 * All types are prefixed with "Worker" to avoid naming collisions with
 * Chrome extension messages in lib/message-schemas.ts.
 *
 * Inbound messages flow from StreamSession to Worker.
 * Outbound messages flow from Worker to StreamSession.
 */

import type { EncoderConfig, StartVolume, StreamMetadata } from '@thaumic-cast/protocol';
import type { ErrorParams } from '../lib/keyed-error';
import type { PcmRateStopReason } from './pcm-rate';

// ─────────────────────────────────────────────────────────────────────────────
// Inbound Messages (StreamSession → Worker)
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Initializes the worker with buffer and encoder configuration.
 *
 * Two pipeline modes:
 * - **SAB path** (compressed codecs): `sab` is provided. Worker reads from SharedArrayBuffer.
 * - **MSTP path** (PCM codec): `readable` is provided. Worker reads AudioData from
 *   a transferred ReadableStream, performs Float32→Int16 conversion, sends via WebSocket.
 *   It declares the rate of the first AudioData and ignores `sampleRate` here; when no
 *   AudioData arrives in time it declares `trackSampleRate`.
 */
export interface WorkerInitMessage {
  type: 'INIT';
  /** SharedArrayBuffer for ring buffer (SAB path only). */
  sab?: SharedArrayBuffer;
  /** Ring buffer capacity in samples (SAB path only). */
  bufferSize?: number;
  /** Ring buffer index mask (SAB path only). */
  bufferMask?: number;
  /** Ring buffer header size in Int32 elements (SAB path only). */
  headerSize?: number;
  sampleRate: number;
  encoderConfig: EncoderConfig;
  wsUrl: string;
  /** Pipeline mode. Defaults to 'passthrough' for backward compatibility. */
  mode?: 'encode' | 'passthrough';
  /** Transferred ReadableStream from MediaStreamTrackProcessor (MSTP path only). */
  readable?: ReadableStream<AudioData>;
  /** Number of audio channels (MSTP path only, default 2). */
  channels?: number;
  /**
   * The rate the captured track's settings report, in Hz (MSTP path only).
   * Declared only when no AudioData arrives in time to state the real rate.
   */
  trackSampleRate?: number;
}

/** Stops the worker and cleans up resources. */
export interface WorkerStopMessage {
  type: 'STOP';
}

/** Starts playback on the specified speakers. */
export interface WorkerStartPlaybackMessage {
  type: 'START_PLAYBACK';
  speakerIps: string[];
  /** The rooms to play as one Sonos group, for a companion that regroups. */
  rooms?: string[];
  metadata?: StreamMetadata;
  /** Whether to synchronize multi-speaker playback (default: false). */
  syncSpeakers?: boolean;
  /** Whether the client has video sync enabled (gates server-side latency monitoring). */
  videoSyncEnabled: boolean;
  /** The level each room starts at; absent on a resume, which touches no volume. */
  startVolume?: StartVolume;
  /** Names the call, so its reply can be told from a late reply to an earlier one. */
  callId?: string;
}

/** Updates stream metadata on all connected speakers. */
export interface WorkerMetadataUpdateMessage {
  type: 'METADATA_UPDATE';
  metadata: StreamMetadata;
}

/** Initializes the worker in browser capture mode (no local audio pipeline). */
export interface WorkerInitBrowserCaptureMessage {
  type: 'INIT_BROWSER_CAPTURE';
  wsUrl: string;
  encoderConfig: EncoderConfig;
  browserName?: string;
}

/** Union of all messages that can be sent to the worker. */
export type WorkerInboundMessage =
  | WorkerInitMessage
  | WorkerInitBrowserCaptureMessage
  | WorkerStopMessage
  | WorkerStartPlaybackMessage
  | WorkerMetadataUpdateMessage;

// ─────────────────────────────────────────────────────────────────────────────
// Outbound Messages (Worker → StreamSession)
// ─────────────────────────────────────────────────────────────────────────────

/** WebSocket connected to desktop app. */
export interface WorkerConnectedMessage {
  type: 'CONNECTED';
  streamId: string;
}

/** WebSocket disconnected from desktop app. */
export interface WorkerDisconnectedMessage {
  type: 'DISCONNECTED';
  reason: string;
}

/**
 * The companion has stopped answering, whether or not the connection has closed since. The
 * session stops the cast.
 */
export interface WorkerCompanionSilentMessage {
  type: 'COMPANION_SILENT';
}

/** Error occurred in the worker. */
export interface WorkerErrorMessage {
  type: 'ERROR';
  /** The error text, or an i18n key when `params` is present. */
  message: string;
  /** Interpolation values, when `message` is an i18n key that takes them. */
  params?: ErrorParams;
}

/** Stream is ready for playback (buffer threshold reached). */
export interface WorkerStreamReadyMessage {
  type: 'STREAM_READY';
  bufferSize: number;
}

/** Playback started on a speaker. */
export interface WorkerPlaybackStartedMessage {
  type: 'PLAYBACK_STARTED';
  speakerIp: string;
  streamUrl: string;
}

/** Results of playback start attempts. */
export interface WorkerPlaybackResultsMessage {
  type: 'PLAYBACK_RESULTS';
  /** The call these answer, when the companion echoes it. */
  callId?: string;
  results: Array<{
    speakerIp: string;
    success: boolean;
    streamUrl?: string;
    error?: string;
  }>;
}

/** Playback error occurred. */
export interface WorkerPlaybackErrorMessage {
  type: 'PLAYBACK_ERROR';
  message: string;
  /** The call this answers, when the companion echoes it. */
  callId?: string;
}

/** Server-side browser capture error (process exit, device disconnect). */
export interface WorkerBrowserCaptureErrorMessage {
  type: 'BROWSER_CAPTURE_ERROR';
  error: string;
  reason: string;
}

/**
 * A PCM tab cast's audio arrived at a rate other than the one it declared
 * (MSTP path only). The worker has stopped sending; the session stops the cast.
 */
export interface WorkerCaptureRateErrorMessage {
  type: 'CAPTURE_RATE_ERROR';
  /** The auto-stop reason: `auto_stop_<reason>` is the message the popup shows. */
  reason: PcmRateStopReason;
  /** The values that message prints: `rate` and `declared`, in Hz. */
  params: ErrorParams;
}

/**
 * How long audio waits in the worker before the companion has it, in ms
 * (MSTP path only, once a second, only while playback has video sync on).
 */
export interface WorkerCaptureDelayMessage {
  type: 'CAPTURE_DELAY';
  ms: number;
}

/** Periodic statistics from the worker. */
export interface WorkerStatsMessage {
  type: 'STATS';
  /** Underflow events (buffer empty when reading). */
  underflows: number;
  /** Samples dropped by worklet (ring buffer full). */
  producerDroppedSamples: number;
  /** Frames dropped by worker (backpressure in realtime mode). */
  consumerDroppedFrames: number;
  /** Samples dropped by catch-up logic (bounded latency). */
  catchUpDroppedSamples: number;
  /** Cycles where drain was skipped due to backpressure. */
  backpressureCycles: number;
  /** Number of wakeups in this stats interval. */
  wakeups: number;
  /** Average samples read per wakeup. */
  avgSamplesPerWake: number;
  /** Current encoder queue depth. */
  encodeQueueSize: number;
  /** Current WebSocket buffered amount. */
  wsBufferedAmount: number;
  /** Number of encoded frames waiting to send (quality mode). */
  frameQueueSize: number;
  /** Total bytes in frame queue. */
  frameQueueBytes: number;
  /** Frames dropped due to queue overflow. */
  frameQueueOverflowDrops: number;
  /** AudioData timestamp gaps this interval (MSTP path only, undefined elsewhere). */
  gapCount?: number;
  /** Total gap duration (µs) this interval (MSTP path only, undefined elsewhere). */
  gapDurationUs?: number;
}

/** A single metrics snapshot captured during streaming. */
export interface MetricSnapshot {
  /** Timestamp relative to stream start (ms). */
  t: number;
  /** Ring buffer fill fraction (0–1). */
  fill: number;
  /** WebSocket buffered amount (bytes). */
  wsBuf: number;
  /** Underflow events in this interval. */
  uf: number;
  /** Producer dropped samples in this interval. */
  pDrop: number;
  /** Consumer dropped frames in this interval. */
  cDrop: number;
  /** Catch-up dropped samples in this interval. */
  cuDrop: number;
  /** Backpressure cycles in this interval. */
  bp: number;
  /** Frame queue size (frames). */
  fq: number;
  /** Frame queue bytes. */
  fqB: number;
  /** Frame queue overflow drops. */
  fqDrop: number;
}

/** Full pipeline metrics timeline, posted on stream teardown. */
export interface WorkerMetricsDumpMessage {
  type: 'METRICS_DUMP';
  timeline: MetricSnapshot[];
}

/** Union of all messages that can be sent from the worker. */
export type WorkerOutboundMessage =
  | WorkerConnectedMessage
  | WorkerDisconnectedMessage
  | WorkerCompanionSilentMessage
  | WorkerErrorMessage
  | WorkerStreamReadyMessage
  | WorkerPlaybackStartedMessage
  | WorkerPlaybackResultsMessage
  | WorkerPlaybackErrorMessage
  | WorkerBrowserCaptureErrorMessage
  | WorkerCaptureRateErrorMessage
  | WorkerStatsMessage
  | WorkerCaptureDelayMessage
  | WorkerMetricsDumpMessage;
