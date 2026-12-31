import { z } from 'zod';

import { WireEncoderConfigSchema } from './encoder.js';
import { SpeakerRemovalReasonSchema } from './events.js';
import { InitialStatePayloadSchema } from './sonos.js';
import { StartVolumeSchema, StreamMetadataSchema } from './stream.js';

/**
 * Wire-protocol version advertised by this package. The companion (desktop/server)
 * includes this in its handshake ACK so the extension can detect incompatible
 * versions.
 *
 * This value is kept in sync with `packages/protocol/package.json`'s `version`
 * by `scripts/sync-versions.ts` (invoked at release time via
 * `bun run changeset:version`). Do not edit by hand; see CONTRIBUTING.md →
 * Protocol versioning for the bump policy and the relationship with
 * `MIN_COMPATIBLE_PROTOCOL_VERSION`.
 */
export const PROTOCOL_VERSION = '0.7.0' as const;

/**
 * Which companion process advertised the connection.
 *
 * Reported in `INITIAL_STATE` (sent on every WS connect) so the extension can
 * tailor update-prompt copy to "desktop" vs. "server".
 */
export const AppTypeSchema = z.enum(['desktop', 'server']);
export type AppType = z.infer<typeof AppTypeSchema>;

/**
 * The body of the companion's `GET /health`, as far as the extension reads it.
 *
 * Every field but `service` is optional: older companions send fewer, and a
 * value this build does not recognise degrades to "not reported" instead of
 * failing discovery.
 */
export const HealthResponseSchema = z.object({
  /** Identifies the service that answered; `thaumic-cast` for a companion. */
  service: z.string(),
  /** Which companion answered. */
  appType: AppTypeSchema.optional().catch(undefined),
  /**
   * Whether the companion would capture the whole browser for the client that
   * asked: it can capture on its platform, and the client is on its machine.
   * Absent from companions that predate the field, which means "unknown".
   */
  browserCapture: z.boolean().optional().catch(undefined),
  /**
   * Whether the companion plays `START_PLAYBACK`'s `rooms` as one Sonos
   * group, puts moved rooms back afterwards, and echoes `callId`. Absent from
   * companions that predate it, which only know `speakerIps`.
   */
  regroup: z.boolean().optional().catch(undefined),
  /** The companion's limits. */
  limits: z
    .object({
      /** Maximum concurrent streams, every client's included. */
      maxStreams: z.number().int().positive().optional().catch(undefined),
    })
    .optional()
    .catch(undefined),
});
export type HealthResponse = z.infer<typeof HealthResponseSchema>;

/**
 * WebSocket Message Payloads
 */
export const WsHandshakePayloadSchema = z.object({
  encoderConfig: WireEncoderConfigSchema,
});
export type WsHandshakePayload = z.infer<typeof WsHandshakePayloadSchema>;

export const WsHandshakeAckPayloadSchema = z.object({
  streamId: z.string(),
});
export type WsHandshakeAckPayload = z.infer<typeof WsHandshakeAckPayloadSchema>;

/**
 * The `code` of the `ERROR` that refuses a browser capture because the browser
 * is not running. Kept in sync with `BROWSER_NOT_RUNNING` in the core's
 * `protocol_constants.rs`.
 */
export const BROWSER_NOT_RUNNING = 'browser_not_running';

/**
 * The `code` of the `ERROR` that refuses a browser capture because its cast was
 * stopped at the companion's end while the capture was starting. Kept in sync
 * with `CAST_STOPPED` in the core's `protocol_constants.rs`.
 */
export const CAST_STOPPED = 'cast_stopped';

export const WsErrorPayloadSchema = z.object({
  /** Why the companion refused, in words that can be shown. */
  message: z.string(),
  /** Which refusal it was, where a client has words of its own for it. */
  code: z.string().optional(),
});
export type WsErrorPayload = z.infer<typeof WsErrorPayloadSchema>;

/**
 * WebSocket Message Types
 */
export const WsMessageTypeSchema = z.enum([
  'HANDSHAKE',
  'HANDSHAKE_ACK',
  'HEARTBEAT',
  'HEARTBEAT_ACK',
  'STOP_STREAM',
  'METADATA_UPDATE',
  'ERROR',
  // Stream lifecycle messages
  'STREAM_READY',
  'START_PLAYBACK',
  'PLAYBACK_STARTED',
  'PLAYBACK_ERROR',
  'BROWSER_CAPTURE_ERROR',
]);
export type WsMessageType = z.infer<typeof WsMessageTypeSchema>;

/**
 * Individual WebSocket message schemas for discriminated union.
 */
export const WsHandshakeMessageSchema = z.object({
  type: z.literal('HANDSHAKE'),
  payload: WsHandshakePayloadSchema,
});
export type WsHandshakeMessage = z.infer<typeof WsHandshakeMessageSchema>;

export const WsHandshakeAckMessageSchema = z.object({
  type: z.literal('HANDSHAKE_ACK'),
  payload: WsHandshakeAckPayloadSchema,
});
export type WsHandshakeAckMessage = z.infer<typeof WsHandshakeAckMessageSchema>;

export const WsHeartbeatMessageSchema = z.object({
  type: z.literal('HEARTBEAT'),
});
export type WsHeartbeatMessage = z.infer<typeof WsHeartbeatMessageSchema>;

export const WsHeartbeatAckMessageSchema = z.object({
  type: z.literal('HEARTBEAT_ACK'),
});
export type WsHeartbeatAckMessage = z.infer<typeof WsHeartbeatAckMessageSchema>;

export const WsStopStreamMessageSchema = z.object({
  type: z.literal('STOP_STREAM'),
});
export type WsStopStreamMessage = z.infer<typeof WsStopStreamMessageSchema>;

export const WsMetadataUpdateMessageSchema = z.object({
  type: z.literal('METADATA_UPDATE'),
  payload: StreamMetadataSchema,
});
export type WsMetadataUpdateMessage = z.infer<typeof WsMetadataUpdateMessageSchema>;

export const WsErrorMessageSchema = z.object({
  type: z.literal('ERROR'),
  payload: WsErrorPayloadSchema,
});
export type WsErrorMessage = z.infer<typeof WsErrorMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Stream Lifecycle Messages
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Sent by server when the stream has received its first audio frame
 * and is ready for playback. Client should wait for this before
 * requesting playback to avoid race conditions.
 */
export const WsStreamReadyPayloadSchema = z.object({
  /** Number of frames currently buffered. */
  bufferSize: z.number().int().nonnegative(),
});
export type WsStreamReadyPayload = z.infer<typeof WsStreamReadyPayloadSchema>;

export const WsStreamReadyMessageSchema = z.object({
  type: z.literal('STREAM_READY'),
  payload: WsStreamReadyPayloadSchema,
});
export type WsStreamReadyMessage = z.infer<typeof WsStreamReadyMessageSchema>;

/**
 * Sent by client to request playback on a Sonos speaker.
 * Must be sent after receiving STREAM_READY.
 */
export const WsStartPlaybackPayloadSchema = z.object({
  /**
   * IP addresses of the speakers to play on. With `rooms`, each room's own
   * IP in the same order; a companion without `regroup` reads only these, as
   * group coordinators.
   */
  speakerIps: z.array(z.string()).optional(),
  /** Legacy single speaker, read by the companion only when `speakerIps` is absent. */
  speakerIp: z.string().optional(),
  /**
   * The rooms to play, as player UUIDs of room primaries, in the order chosen.
   * A companion with `regroup` plays exactly these rooms as one Sonos group:
   * rooms that are not named keep playing what they were. Sent to a running
   * cast, the rooms join its group. Ignored by an older companion.
   */
  rooms: z.array(z.string()).optional(),
  /**
   * Names this request, so its `PLAYBACK_RESULTS` or `PLAYBACK_ERROR` can be
   * told from a late reply to an earlier one. Echoed by a companion with
   * `regroup`; an older one leaves it out of the reply.
   */
  callId: z.string().optional(),
  /** Initial metadata to show on the speakers. */
  metadata: StreamMetadataSchema.optional(),
  /**
   * Whether to join the speakers into one Sonos group for the cast.
   * @deprecated Read only when `rooms` is absent; a cast with `rooms` is always one group.
   */
  syncSpeakers: z.boolean().default(false),
  /** Whether the client has video sync enabled (gates server-side latency monitoring). */
  videoSyncEnabled: z.boolean().default(false),
  /**
   * The level each room starts at. Sent with a new cast only: a repeated
   * START_PLAYBACK that resumes a cast leaves it out and touches no volume.
   */
  startVolume: StartVolumeSchema.optional(),
});
export type WsStartPlaybackPayload = z.infer<typeof WsStartPlaybackPayloadSchema>;

export const WsStartPlaybackMessageSchema = z.object({
  type: z.literal('START_PLAYBACK'),
  payload: WsStartPlaybackPayloadSchema,
});
export type WsStartPlaybackMessage = z.infer<typeof WsStartPlaybackMessageSchema>;

/**
 * Sent by server when playback has successfully started on the speaker.
 */
export const WsPlaybackStartedPayloadSchema = z.object({
  /** IP address of the speaker that started playback. */
  speakerIp: z.string(),
  /** The stream URL being played. */
  streamUrl: z.string(),
});
export type WsPlaybackStartedPayload = z.infer<typeof WsPlaybackStartedPayloadSchema>;

export const WsPlaybackStartedMessageSchema = z.object({
  type: z.literal('PLAYBACK_STARTED'),
  payload: WsPlaybackStartedPayloadSchema,
});
export type WsPlaybackStartedMessage = z.infer<typeof WsPlaybackStartedMessageSchema>;

/**
 * Sent by server when playback failed to start.
 */
export const WsPlaybackErrorPayloadSchema = z.object({
  /** Error message describing the failure. */
  message: z.string(),
  /** The `callId` of the `START_PLAYBACK` this answers, when it had one. */
  callId: z.string().optional(),
});
export type WsPlaybackErrorPayload = z.infer<typeof WsPlaybackErrorPayloadSchema>;

export const WsPlaybackErrorMessageSchema = z.object({
  type: z.literal('PLAYBACK_ERROR'),
  payload: WsPlaybackErrorPayloadSchema,
});
export type WsPlaybackErrorMessage = z.infer<typeof WsPlaybackErrorMessageSchema>;

/**
 * Sent by server when a browser capture error occurs (process exit, device disconnect).
 * Only relevant for browser-wide WASAPI capture sessions.
 */
export const WsBrowserCaptureErrorPayloadSchema = z.object({
  /** The stream ID associated with the failed capture. */
  streamId: z.string(),
  /** Human-readable error description. */
  error: z.string(),
  /** Structured error reason code (e.g., 'process_exited', 'device_disconnected'). */
  reason: z.string(),
});
export type WsBrowserCaptureErrorPayload = z.infer<typeof WsBrowserCaptureErrorPayloadSchema>;

export const WsBrowserCaptureErrorMessageSchema = z.object({
  type: z.literal('BROWSER_CAPTURE_ERROR'),
  payload: WsBrowserCaptureErrorPayloadSchema,
});
export type WsBrowserCaptureErrorMessage = z.infer<typeof WsBrowserCaptureErrorMessageSchema>;

/**
 * Payload for multi-group playback results message.
 * Contains per-speaker success/failure information.
 */
export const WsPlaybackResultsPayloadSchema = z.object({
  /** The `callId` of the `START_PLAYBACK` this answers, when it had one. */
  callId: z.string().optional(),
  /**
   * One result per speaker. For a request with `rooms`, one per room, keyed by
   * the room's own IP, the group's coordinator first.
   */
  results: z.array(
    z.object({
      speakerIp: z.string(),
      success: z.boolean(),
      streamUrl: z.string().optional(),
      error: z.string().optional(),
    }),
  ),
});
export type WsPlaybackResultsPayload = z.infer<typeof WsPlaybackResultsPayloadSchema>;

export const WsPlaybackResultsMessageSchema = z.object({
  type: z.literal('PLAYBACK_RESULTS'),
  payload: WsPlaybackResultsPayloadSchema,
});
export type WsPlaybackResultsMessage = z.infer<typeof WsPlaybackResultsMessageSchema>;

/**
 * Discriminated union for all WebSocket messages with typed payloads.
 */
export const WsMessageSchema = z.discriminatedUnion('type', [
  WsHandshakeMessageSchema,
  WsHandshakeAckMessageSchema,
  WsHeartbeatMessageSchema,
  WsHeartbeatAckMessageSchema,
  WsStopStreamMessageSchema,
  WsMetadataUpdateMessageSchema,
  WsErrorMessageSchema,
  // Stream lifecycle
  WsStreamReadyMessageSchema,
  WsStartPlaybackMessageSchema,
  WsPlaybackStartedMessageSchema,
  WsPlaybackResultsMessageSchema,
  WsPlaybackErrorMessageSchema,
  WsBrowserCaptureErrorMessageSchema,
]);
export type WsMessage = z.infer<typeof WsMessageSchema>;

/**
 * Initial state message sent by desktop on WebSocket connect.
 */
export const WsInitialStateMessageSchema = z.object({
  type: z.literal('INITIAL_STATE'),
  payload: InitialStatePayloadSchema,
});
export type WsInitialStateMessage = z.infer<typeof WsInitialStateMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// WebSocket Control Commands (extension → desktop)
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Control commands sent from extension to desktop app via WebSocket.
 * Must match the Rust `WsIncoming` enum format (SCREAMING_SNAKE_CASE type tag).
 */
export const WsControlCommandSchema = z.discriminatedUnion('type', [
  z.object({
    type: z.literal('SET_VOLUME'),
    payload: z.object({
      ip: z.string(),
      volume: z.number().int().min(0).max(100),
      /** When true, sets volume for the entire sync group via the coordinator. */
      group: z.boolean().optional(),
    }),
  }),
  z.object({
    type: z.literal('SET_MUTE'),
    payload: z.object({
      ip: z.string(),
      mute: z.boolean(),
      /** When true, sets mute for the entire sync group via the coordinator. */
      group: z.boolean().optional(),
    }),
  }),
  z.object({
    type: z.literal('GET_VOLUME'),
    payload: z.object({ ip: z.string() }),
  }),
  z.object({
    type: z.literal('GET_MUTE'),
    payload: z.object({ ip: z.string() }),
  }),
  z.object({
    type: z.literal('STOP_PLAYBACK_SPEAKER'),
    payload: z.object({
      streamId: z.string(),
      ip: z.string(),
      /** Reason for stopping (optional for backward compat) */
      reason: SpeakerRemovalReasonSchema.optional(),
    }),
  }),
]);
export type WsControlCommand = z.infer<typeof WsControlCommandSchema>;
