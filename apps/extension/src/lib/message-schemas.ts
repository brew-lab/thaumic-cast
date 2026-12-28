/**
 * Message Validation Schemas
 *
 * Zod schemas for all extension messages. This is the SINGLE SOURCE OF TRUTH.
 * All message types are derived from these schemas using z.infer<>.
 */

import { z } from 'zod';
import {
  MediaActionSchema,
  EncoderConfigSchema,
  PlaybackStateSchema,
  SonosStateSnapshotSchema,
  BroadcastEventSchema,
  StreamMetadataSchema,
  TabMediaStateSchema,
  ActiveCastSchema,
  TransportStateSchema,
  PlaybackResultSchema,
  SpeakerRemovalReasonSchema,
  NetworkEventSchema,
  SpeakerHealthStateSchema,
  SpeakerNoticeSchema,
  CompanionAudioSchema,
  VideoSyncStatusSchema,
  StartVolumeSchema,
} from '@thaumic-cast/protocol';
import { VideoSyncTrimSchema } from './video-sync-trim';
import {
  HOOK_REASONS,
  HOOK_STATES,
  HOOK_STATUS_MESSAGE_TYPE,
  LEAD_MESSAGE_TYPE,
  MAX_LEAD_MS,
} from '../video-sync-hook/protocol';

// Re-export SpeakerRemovalReason from protocol for convenience
export { SpeakerRemovalReasonSchema };
export type { SpeakerRemovalReason } from '@thaumic-cast/protocol';

// ─────────────────────────────────────────────────────────────────────────────
// Primitive Schemas
// ─────────────────────────────────────────────────────────────────────────────

/** IPv4 address pattern — intentionally permissive (accepts e.g. 999.x.x.x).
 *  Acceptable because these are server-discovered Sonos speaker IPs, not user input. */
const IPv4Pattern = /^\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}$/;

/** Valid speaker IP address (IPv4 format) */
export const SpeakerIpSchema = z.string().regex(IPv4Pattern, 'Invalid IPv4 address');

/** A room id: the room primary's player UUID (`RINCON_…`). */
export const RoomIdSchema = z.string().min(1, 'Empty room id');

/** Valid tab ID (positive integer) */
export const TabIdSchema = z.number().int().positive();

/** Volume level (0-100) */
export const VolumeSchema = z.number().int().min(0).max(100);

/** Whether the companion reaches the speakers as it should. */
export const NetworkHealthStatusSchema = z.enum(['ok', 'degraded']);
/** Whether the companion reaches the speakers as it should. */
export type NetworkHealthStatus = z.infer<typeof NetworkHealthStatusSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Raw Media State (content script → background)
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Raw media state from content script.
 * Includes supportedActions and playbackState that StreamMetadata doesn't have.
 */
export const RawMediaStateSchema = z.object({
  title: z.string().optional(),
  artist: z.string().optional(),
  album: z.string().optional(),
  artwork: z.string().optional(),
  supportedActions: z.array(MediaActionSchema).default([]),
  playbackState: PlaybackStateSchema.default('none'),
});
export type RawMediaState = z.infer<typeof RawMediaStateSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Cast Message Schemas
// ─────────────────────────────────────────────────────────────────────────────

export const StartCastMessageSchema = z.object({
  type: z.literal('START_CAST'),
  payload: z.object({
    /**
     * The chosen rooms (player UUIDs), in order. The background plans the
     * speakers from them (`planCast`), from its own Sonos state.
     */
    roomIds: z.array(RoomIdSchema),
    /**
     * Encoder configuration. If omitted, background will auto-select
     * based on device capabilities and past session history.
     */
    encoderConfig: EncoderConfigSchema.optional(),
    /**
     * Start levels set by hand in the popup before Cast, keyed by room id.
     * Nothing is sent to a speaker until Cast; the background adds the start
     * limit from the settings.
     */
    startLevels: z.record(RoomIdSchema, VolumeSchema).optional(),
  }),
});
export type StartCastMessage = z.infer<typeof StartCastMessageSchema>;

export const StopCastMessageSchema = z.object({
  type: z.literal('STOP_CAST'),
  payload: z
    .object({
      tabId: TabIdSchema.optional(),
    })
    .optional(),
});
export type StopCastMessage = z.infer<typeof StopCastMessageSchema>;

/**
 * Adds rooms to a running cast. Until a room can join the cast's Sonos group,
 * each new target plays the cast's stream on its own, as a cast to several
 * rooms does with "Play speakers as one group" off.
 */
export const AddRoomsMessageSchema = z.object({
  type: z.literal('ADD_ROOMS'),
  payload: z.object({
    /** The cast's tab. */
    tabId: TabIdSchema,
    /** The rooms to add (player UUIDs), in order. */
    roomIds: z.array(RoomIdSchema).min(1, 'At least one room required'),
    /** Levels set by hand before adding, keyed by room id (Undo uses the room's old level). */
    startLevels: z.record(RoomIdSchema, VolumeSchema).optional(),
  }),
});
export type AddRoomsMessage = z.infer<typeof AddRoomsMessageSchema>;

/** How each room of an ADD_ROOMS went. */
export const AddRoomsResponseSchema = z.object({
  /** True when at least one room is now in the cast. */
  success: z.boolean(),
  /** A general failure (no such cast, nothing to add), as an i18n key or text. */
  error: z.string().optional(),
  /** One entry per room asked for that is present. */
  rooms: z.array(
    z.object({
      roomId: z.string(),
      /** Whether the room now plays the cast. */
      joined: z.boolean(),
      /** Why it did not, when it did not. */
      error: z.string().optional(),
    }),
  ),
});
export type AddRoomsResponse = z.infer<typeof AddRoomsResponseSchema>;

/**
 * The browser's theme, for the toolbar badge's colours. The popup and the
 * offscreen document report it: the service worker cannot read it.
 */
export const SetToolbarThemeMessageSchema = z.object({
  type: z.literal('SET_TOOLBAR_THEME'),
  payload: z.object({
    /** Whether the browser (and so its toolbar) is dark. */
    dark: z.boolean(),
  }),
});
export type SetToolbarThemeMessage = z.infer<typeof SetToolbarThemeMessageSchema>;

/** The popup drew these away events (or the user dismissed the line). */
export const MarkAwaySeenMessageSchema = z.object({
  type: z.literal('MARK_AWAY_SEEN'),
  payload: z.object({
    /** The events' ids. */
    ids: z.array(z.string()),
  }),
});
export type MarkAwaySeenMessage = z.infer<typeof MarkAwaySeenMessageSchema>;

export const RemoveSpeakerMessageSchema = z.object({
  type: z.literal('REMOVE_SPEAKER'),
  payload: z.object({
    tabId: TabIdSchema,
    speakerIp: SpeakerIpSchema,
  }),
});
export type RemoveSpeakerMessage = z.infer<typeof RemoveSpeakerMessageSchema>;

export const StartCaptureMessageSchema = z.object({
  type: z.literal('START_CAPTURE'),
  payload: z.object({
    tabId: TabIdSchema,
    mediaStreamId: z.string(),
    encoderConfig: EncoderConfigSchema,
    baseUrl: z.string().url(),
    /** Play audio at very low volume to prevent Chrome throttling */
    keepTabAudible: z.boolean().optional(),
  }),
});
export type StartCaptureMessage = z.infer<typeof StartCaptureMessageSchema>;

export const StopSessionMessageSchema = z.object({
  type: z.literal('STOP_SESSION'),
  payload: z.object({
    tabId: TabIdSchema,
  }),
});
export type StopSessionMessage = z.infer<typeof StopSessionMessageSchema>;

export const StartBrowserCaptureMessageSchema = z.object({
  type: z.literal('START_BROWSER_CAPTURE'),
  payload: z.object({
    tabId: TabIdSchema,
    baseUrl: z.string().url(),
    browserName: z.string().optional(),
    encoderConfig: EncoderConfigSchema,
  }),
});
export type StartBrowserCaptureMessage = z.infer<typeof StartBrowserCaptureMessageSchema>;

export const StartPlaybackMessageSchema = z.object({
  type: z.literal('START_PLAYBACK'),
  payload: z.object({
    tabId: TabIdSchema,
    /**
     * Target speaker IP addresses: with `rooms`, each room's own IP in the same order;
     * otherwise Sonos group coordinators.
     */
    speakerIps: z.array(SpeakerIpSchema),
    /**
     * The rooms to play as one Sonos group (player UUIDs), sent only to a companion that
     * regroups. Sent for a running cast, they join its group.
     */
    rooms: z.array(RoomIdSchema).optional(),
    /** Optional initial metadata to display on Sonos. */
    metadata: StreamMetadataSchema.optional(),
    /** Whether to join the speakers into one Sonos group (older companions; ignored with `rooms`). */
    syncSpeakers: z.boolean().default(false),
    /** Whether the client has video sync enabled (gates server-side latency monitoring). */
    videoSyncEnabled: z.boolean().default(false),
    /** The level each room starts at; absent on a resume, which touches no volume. */
    startVolume: StartVolumeSchema.optional(),
  }),
});
export type StartPlaybackMessage = z.infer<typeof StartPlaybackMessageSchema>;

/** What one START_PLAYBACK asks of a cast's stream: its payload without the tab. */
export type PlaybackRequest = Omit<z.input<typeof StartPlaybackMessageSchema>['payload'], 'tabId'>;

/** How long a plain START_PLAYBACK may take before it counts as failed (ms). */
export const PLAYBACK_TIMEOUT_MS = 15_000;

/**
 * How long a START_PLAYBACK that regroups rooms may take (ms). The companion queues it behind
 * any other regroup or Stop, reads the grouping fresh, and makes rooms leave their groups before
 * they join, each step with its own speaker timeout, so it can take far longer than a plain start.
 */
export const REGROUP_PLAYBACK_TIMEOUT_MS = 60_000;

/**
 * The time a START_PLAYBACK may take before it counts as failed.
 * @param request - The request; one that carries rooms regroups them
 * @returns The timeout in milliseconds
 */
export function playbackTimeoutMs(request: Pick<PlaybackRequest, 'rooms'>): number {
  return request.rooms ? REGROUP_PLAYBACK_TIMEOUT_MS : PLAYBACK_TIMEOUT_MS;
}

export const StartPlaybackResponseSchema = z.object({
  /** Overall success (at least one speaker started). */
  success: z.boolean(),
  /** Per-speaker playback results. */
  results: z.array(PlaybackResultSchema),
  /** Overall error (if all speakers failed). */
  error: z.string().optional(),
  /** Interpolation values, when `error` is a message key that prints some. */
  errorParams: z.record(z.string(), z.union([z.string(), z.number()])).optional(),
  /** The cast itself ended meanwhile, so no speaker is to blame. */
  ended: z.boolean().optional(),
});
export type StartPlaybackResponse = z.infer<typeof StartPlaybackResponseSchema>;

export const OffscreenMetadataMessageSchema = z.object({
  type: z.literal('OFFSCREEN_METADATA_UPDATE'),
  payload: z.object({
    tabId: TabIdSchema,
    metadata: StreamMetadataSchema,
  }),
});
export type OffscreenMetadataMessage = z.infer<typeof OffscreenMetadataMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Tab Metadata Messages (content → background)
// ─────────────────────────────────────────────────────────────────────────────

export const TabMetadataUpdateMessageSchema = z.object({
  type: z.literal('TAB_METADATA_UPDATE'),
  payload: RawMediaStateSchema.nullable(),
});
export type TabMetadataUpdateMessage = z.infer<typeof TabMetadataUpdateMessageSchema>;

export const RequestMetadataMessageSchema = z.object({
  type: z.literal('REQUEST_METADATA'),
});
export type RequestMetadataMessage = z.infer<typeof RequestMetadataMessageSchema>;

export const TabOgImageMessageSchema = z.object({
  type: z.literal('TAB_OG_IMAGE'),
  payload: z.object({
    ogImage: z.string(),
  }),
});
export type TabOgImageMessage = z.infer<typeof TabOgImageMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Connection Status Messages (popup → background)
// ─────────────────────────────────────────────────────────────────────────────

export const GetCurrentTabStateMessageSchema = z.object({
  type: z.literal('GET_CURRENT_TAB_STATE'),
});
export type GetCurrentTabStateMessage = z.infer<typeof GetCurrentTabStateMessageSchema>;

export const CurrentTabStateResponseSchema = z.object({
  state: TabMediaStateSchema.nullable(),
  isCasting: z.boolean(),
});
export type CurrentTabStateResponse = z.infer<typeof CurrentTabStateResponseSchema>;

export const GetActiveCastsMessageSchema = z.object({
  type: z.literal('GET_ACTIVE_CASTS'),
});
export type GetActiveCastsMessage = z.infer<typeof GetActiveCastsMessageSchema>;

export const ActiveCastsResponseSchema = z.object({
  casts: z.array(ActiveCastSchema),
});
export type ActiveCastsResponse = z.infer<typeof ActiveCastsResponseSchema>;

export const EnsureConnectionMessageSchema = z.object({
  type: z.literal('ENSURE_CONNECTION'),
});
export type EnsureConnectionMessage = z.infer<typeof EnsureConnectionMessageSchema>;

export const EnsureConnectionResponseSchema = z.object({
  /** Whether connection is now established */
  connected: z.boolean(),
  /** Desktop app URL if discovered */
  desktopAppUrl: z.string().nullable(),
  /** Maximum concurrent streams allowed */
  maxStreams: z.number().nullable(),
  /** Error message if connection failed */
  error: z.string().nullable(),
});
export type EnsureConnectionResponse = z.infer<typeof EnsureConnectionResponseSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Popup Notification Messages (background → popup)
// ─────────────────────────────────────────────────────────────────────────────

export const TabStateChangedMessageSchema = z.object({
  type: z.literal('TAB_STATE_CHANGED'),
  tabId: TabIdSchema,
  state: TabMediaStateSchema,
});
export type TabStateChangedMessage = z.infer<typeof TabStateChangedMessageSchema>;

export const ActiveCastsChangedMessageSchema = z.object({
  type: z.literal('ACTIVE_CASTS_CHANGED'),
  casts: z.array(ActiveCastSchema),
});
export type ActiveCastsChangedMessage = z.infer<typeof ActiveCastsChangedMessageSchema>;

export const ExtensionResponseSchema = z.object({
  success: z.boolean(),
  streamId: z.string().optional(),
  /** START_CAST: the tab the cast was registered for. */
  tabId: TabIdSchema.optional(),
  /** START_CAST: the chosen rooms that did not start, in a cast that started elsewhere. */
  notJoined: z.array(RoomIdSchema).optional(),
  error: z.string().optional(),
  /** Values for the placeholders in `error`'s text, when `error` is an i18n key. */
  errorParams: z.record(z.string(), z.union([z.string(), z.number()])).optional(),
  isActive: z.boolean().optional(),
});
export type ExtensionResponse = z.infer<typeof ExtensionResponseSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// WebSocket Control Messages (background ↔ offscreen)
// ─────────────────────────────────────────────────────────────────────────────

export const WsConnectMessageSchema = z.object({
  type: z.literal('WS_CONNECT'),
  url: z.string().url(),
  maxStreams: z.number().int().positive().optional(),
});
export type WsConnectMessage = z.infer<typeof WsConnectMessageSchema>;

export const WsDisconnectMessageSchema = z.object({
  type: z.literal('WS_DISCONNECT'),
});
export type WsDisconnectMessage = z.infer<typeof WsDisconnectMessageSchema>;

export const GetWsStatusMessageSchema = z.object({
  type: z.literal('GET_WS_STATUS'),
});
export type GetWsStatusMessage = z.infer<typeof GetWsStatusMessageSchema>;

export const WsStatusResponseSchema = z.object({
  connected: z.boolean(),
});
export type WsStatusResponse = z.infer<typeof WsStatusResponseSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// WebSocket Status Messages (offscreen → background)
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Sent by the offscreen control connection on every WebSocket connect (after
 * `INITIAL_STATE` arrives). Carries Sonos state plus the companion's reported
 * version metadata so the background can update everything atomically — no
 * second message, no ordering races.
 *
 * `appType`/`appVersion`/`protocolVersion` are nullable: pre-0.4.0 companions
 * advertise none of them, but we still want to record "connected to a
 * companion that doesn't report its version" so the popup can drive the
 * out-of-date warning.
 */
export const WsConnectedMessageSchema = z.object({
  type: z.literal('WS_CONNECTED'),
  state: SonosStateSnapshotSchema,
  appType: z.enum(['desktop', 'server']).nullable().optional(),
  appVersion: z.string().nullable(),
  protocolVersion: z.string().nullable(),
  /** The companion's speaker-side audio settings; null from companions that predate them */
  companionAudio: CompanionAudioSchema.nullable().optional(),
  /** The speakers' health; `ok` when the companion says nothing this build knows */
  networkHealth: NetworkHealthStatusSchema.catch('ok'),
  /** Why the health is not `ok`; null when the companion gives no reason */
  networkHealthReason: z.string().nullable().catch(null),
});
export type WsConnectedMessage = z.infer<typeof WsConnectedMessageSchema>;

export const WsDisconnectedMessageSchema = z.object({
  type: z.literal('WS_DISCONNECTED'),
});
export type WsDisconnectedMessage = z.infer<typeof WsDisconnectedMessageSchema>;

/** Sent when the companion may have moved: its address is silent, or refused for too long. */
export const WsNotAnsweringMessageSchema = z.object({
  type: z.literal('WS_NOT_ANSWERING'),
});
export type WsNotAnsweringMessage = z.infer<typeof WsNotAnsweringMessageSchema>;

export const WsPermanentlyDisconnectedMessageSchema = z.object({
  type: z.literal('WS_PERMANENTLY_DISCONNECTED'),
});
export type WsPermanentlyDisconnectedMessage = z.infer<
  typeof WsPermanentlyDisconnectedMessageSchema
>;

export const SonosEventMessageSchema = z.object({
  type: z.literal('SONOS_EVENT'),
  payload: BroadcastEventSchema,
});
export type SonosEventMessage = z.infer<typeof SonosEventMessageSchema>;

export const OffscreenReadyMessageSchema = z.object({
  type: z.literal('OFFSCREEN_READY'),
});
export type OffscreenReadyMessage = z.infer<typeof OffscreenReadyMessageSchema>;

export const SessionDisconnectedMessageSchema = z.object({
  type: z.literal('SESSION_DISCONNECTED'),
  tabId: TabIdSchema,
});
export type SessionDisconnectedMessage = z.infer<typeof SessionDisconnectedMessageSchema>;

/**
 * Capture error reasons that are valid CastAutoStopReason values.
 * - `pcm_rate_changed`: a PCM tab cast's audio arrived at a rate other than the one declared
 * - `pcm_rate_unsupported`: it arrived at a rate no PCM cast can declare
 * - `companion_silent`: the companion stopped answering on the cast's connection
 */
const CaptureErrorReasons = [
  'capture_error',
  'process_exited',
  'device_disconnected',
  'pcm_rate_changed',
  'pcm_rate_unsupported',
  'companion_silent',
] as const;

/** Interpolation values that travel beside a reason whose message prints figures. */
const ReasonParamsSchema = z.record(z.string(), z.union([z.string(), z.number()]));

export const BrowserCaptureErrorMessageSchema = z.object({
  type: z.literal('BROWSER_CAPTURE_ERROR'),
  tabId: TabIdSchema,
  error: z.string(),
  /** Structured error reason from server (avoids string matching). */
  reason: z.enum(CaptureErrorReasons).optional(),
  /** Values the reason's message prints, such as the rates of a PCM rate stop. */
  params: ReasonParamsSchema.optional(),
});
export type BrowserCaptureErrorMessage = z.infer<typeof BrowserCaptureErrorMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// State Update Messages (background → popup)
// ─────────────────────────────────────────────────────────────────────────────

export const GetSonosStateMessageSchema = z.object({
  type: z.literal('GET_SONOS_STATE'),
});
export type GetSonosStateMessage = z.infer<typeof GetSonosStateMessageSchema>;

export const SonosStateResponseSchema = z.object({
  state: SonosStateSnapshotSchema.nullable(),
});
export type SonosStateResponse = z.infer<typeof SonosStateResponseSchema>;

export const WsStateChangedMessageSchema = z.object({
  type: z.literal('WS_STATE_CHANGED'),
  state: SonosStateSnapshotSchema,
});
export type WsStateChangedMessage = z.infer<typeof WsStateChangedMessageSchema>;

export const VolumeUpdateMessageSchema = z.object({
  type: z.literal('VOLUME_UPDATE'),
  speakerIp: SpeakerIpSchema,
  volume: VolumeSchema,
  fixed: z.boolean().optional(),
});
export type VolumeUpdateMessage = z.infer<typeof VolumeUpdateMessageSchema>;

export const MuteUpdateMessageSchema = z.object({
  type: z.literal('MUTE_UPDATE'),
  speakerIp: SpeakerIpSchema,
  muted: z.boolean(),
});
export type MuteUpdateMessage = z.infer<typeof MuteUpdateMessageSchema>;

export const TransportStateUpdateMessageSchema = z.object({
  type: z.literal('TRANSPORT_STATE_UPDATE'),
  speakerIp: SpeakerIpSchema,
  state: TransportStateSchema,
});
export type TransportStateUpdateMessage = z.infer<typeof TransportStateUpdateMessageSchema>;

/**
 * Reasons for auto-stopping an entire cast session.
 * Includes all speaker removal reasons plus stream-level events.
 * - `stream_ended`: The stream ended on the server side
 * - `user_removed`: User removed the last speaker via UI
 * - `continuation_failed`: A long cast could not be moved on to its next part
 * - `speaker_lost`: The cast's leading speaker stopped answering; it ends the cast only
 *   when no other room of it is left
 * - `network_lost`: The companion lost its network, and the cast's leading speaker could
 *   not be started again
 * - `never_fetched`: The speaker was told to play and never requested the stream
 * - `move_failed`: Sonos UPnP was switched off and the cast could not move without it
 * - `offscreen_gone`: The browser closed the offscreen document that held the cast
 */
export const CastAutoStopReasonSchema = z.enum([
  'source_changed',
  'playback_stopped',
  'speaker_stopped',
  'speaker_taken_over',
  'continuation_failed',
  'speaker_lost',
  'network_lost',
  'never_fetched',
  'move_failed',
  'stream_ended',
  'offscreen_gone',
  'user_removed',
  ...CaptureErrorReasons,
]);
export type CastAutoStopReason = z.infer<typeof CastAutoStopReasonSchema>;

export const CastAutoStoppedMessageSchema = z.object({
  type: z.literal('CAST_AUTO_STOPPED'),
  tabId: TabIdSchema,
  speakerIp: SpeakerIpSchema,
  reason: CastAutoStopReasonSchema,
  /** Values the reason's message prints beside the speaker's name. */
  params: ReasonParamsSchema.optional(),
});
export type CastAutoStoppedMessage = z.infer<typeof CastAutoStoppedMessageSchema>;

export const SpeakerRemovedMessageSchema = z.object({
  type: z.literal('SPEAKER_REMOVED'),
  tabId: TabIdSchema,
  speakerIp: SpeakerIpSchema,
  reason: SpeakerRemovalReasonSchema,
});
export type SpeakerRemovedMessage = z.infer<typeof SpeakerRemovedMessageSchema>;

export const SpeakerStopFailedMessageSchema = z.object({
  type: z.literal('SPEAKER_STOP_FAILED'),
  tabId: TabIdSchema,
  speakerIp: SpeakerIpSchema,
  error: z.string(),
});
export type SpeakerStopFailedMessage = z.infer<typeof SpeakerStopFailedMessageSchema>;

export const WsConnectionLostMessageSchema = z.object({
  type: z.literal('WS_CONNECTION_LOST'),
  reason: z.string(),
});
export type WsConnectionLostMessage = z.infer<typeof WsConnectionLostMessageSchema>;

export const ConnectionAttemptFailedMessageSchema = z.object({
  type: z.literal('CONNECTION_ATTEMPT_FAILED'),
  /** The error key (for i18n lookup) or raw error message */
  error: z.string(),
  /** Whether manual retry is appropriate for this error type */
  canRetry: z.boolean(),
});
export type ConnectionAttemptFailedMessage = z.infer<typeof ConnectionAttemptFailedMessageSchema>;

/** Network event types this extension build knows how to handle. */
const KNOWN_NETWORK_EVENT_TYPES: ReadonlySet<string> = new Set(
  NetworkEventSchema.options.map((option) => option.shape.type.value),
);

/**
 * A network event whose `type` this build does not know. A newer companion
 * may add event types before the extension learns them; those must not fail
 * validation of the whole message (which would log an error and drop it),
 * so they are accepted and tagged for the handler to ignore. A known type
 * with a bad body is not caught here: the refine only admits unknown types,
 * so the message is rejected as a whole.
 */
const UnrecognizedNetworkEventSchema = z
  .object({ type: z.string() })
  .refine((event) => !KNOWN_NETWORK_EVENT_TYPES.has(event.type))
  .transform((event) => ({ type: 'unrecognized' as const, eventType: event.type }));

/**
 * Network event forwarded by the offscreen document (offscreen → background).
 * The payload is the companion's `NetworkEvent` as defined by the protocol
 * package, or an `unrecognized` marker for event types this build lacks.
 */
export const NetworkEventMessageSchema = z.object({
  type: z.literal('NETWORK_EVENT'),
  payload: z.union([NetworkEventSchema, UnrecognizedNetworkEventSchema]),
});
export type NetworkEventMessage = z.infer<typeof NetworkEventMessageSchema>;

export const NetworkHealthChangedMessageSchema = z.object({
  type: z.literal('NETWORK_HEALTH_CHANGED'),
  health: NetworkHealthStatusSchema,
  reason: z.string().nullable(),
});
export type NetworkHealthChangedMessage = z.infer<typeof NetworkHealthChangedMessageSchema>;

/** The `speakerHealth` variant of the companion's network event. */
export type SpeakerHealthEvent = Extract<
  z.infer<typeof NetworkEventSchema>,
  { type: 'speakerHealth' }
>;

/**
 * Latest speaker-health reading for one speaker, as kept by the background.
 * The figures are the companion's `speakerHealth` event carried through
 * unchanged, for logs and diagnostics, with the notice the companion decided
 * on. The companion repeats a standing notice in every report under the same
 * `noticeId`, which is what the popup dismisses by.
 */
export const SpeakerHealthEntrySchema = z.object({
  streamId: z.string(),
  epochId: z.number().int().nonnegative(),
  state: SpeakerHealthStateSchema,
  reserveMs: z.number().int().optional(),
  reservePrecisionMs: z.number().int().nonnegative().optional(),
  reserveMinMs: z.number().int().optional(),
  reserveP10Ms: z.number().int().optional(),
  reserveAcked: z.boolean(),
  targetMs: z.number().int().optional(),
  headStartMs: z.number().int().nonnegative().optional(),
  headStartConfiguredMs: z.number().int().nonnegative().optional(),
  floorMs: z.number().int().nonnegative().optional(),
  stallMs: z.number().int().nonnegative().optional(),
  clockPpm: z.number().optional(),
  clockSePpm: z.number().nonnegative().optional(),
  timeToFloorS: z.number().int().nonnegative().optional(),
  /** Clock drift correction mode the speaker's connection was made under */
  driftMode: z.enum(['on', 'observe', 'off']).optional(),
  /** Drift correction command in ppm: applied with `on`, what it would be with `observe` */
  commandPpm: z.number().optional(),
  /** Audio drift correction has inserted (positive) or removed so far, in ms */
  netInsertedMs: z.number().int().optional(),
  /** What the companion says the user should be told; absent while nothing stands */
  notice: SpeakerNoticeSchema.optional(),
  updatedAt: z.number(),
});
export type SpeakerHealthEntry = z.infer<typeof SpeakerHealthEntrySchema>;

/**
 * Speaker-health broadcast (background → popup). Carries the whole snapshot,
 * keyed by speaker IP, so a cleared speaker simply disappears from the map.
 */
export const SpeakerHealthChangedMessageSchema = z.object({
  type: z.literal('SPEAKER_HEALTH_CHANGED'),
  speakers: z.record(SpeakerIpSchema, SpeakerHealthEntrySchema),
});
export type SpeakerHealthChangedMessage = z.infer<typeof SpeakerHealthChangedMessageSchema>;

/** Popup → background query for the current speaker-health snapshot. */
export const GetSpeakerHealthMessageSchema = z.object({
  type: z.literal('GET_SPEAKER_HEALTH'),
});
export type GetSpeakerHealthMessage = z.infer<typeof GetSpeakerHealthMessageSchema>;

/**
 * The companion's latest `ingestGaps` report for one of this extension's
 * streams, as kept by the background: audio from the browser reached the
 * companion late often enough that every speaker had gaps. `receivedAt` is
 * this browser's clock when it arrived, which ages the notice out and keys
 * its dismissal.
 */
export const IngestGapsEntrySchema = z.object({
  gapsLastMinute: z.number().int().nonnegative(),
  worstGapMs: z.number().int().nonnegative(),
  smoothingMs: z.number().int().nonnegative(),
  /** The smoothing step that would have covered the worst gap; absent when none would */
  suggestedSmoothingMs: z.number().int().positive().optional(),
  receivedAt: z.number(),
});
export type IngestGapsEntry = z.infer<typeof IngestGapsEntrySchema>;

/**
 * Ingest-gaps broadcast (background → popup). Carries the whole snapshot,
 * keyed by stream ID.
 */
export const IngestGapsChangedMessageSchema = z.object({
  type: z.literal('INGEST_GAPS_CHANGED'),
  streams: z.record(z.string(), IngestGapsEntrySchema),
});
export type IngestGapsChangedMessage = z.infer<typeof IngestGapsChangedMessageSchema>;

/** Popup → background query for the current ingest-gaps snapshot. */
export const GetIngestGapsMessageSchema = z.object({
  type: z.literal('GET_INGEST_GAPS'),
});
export type GetIngestGapsMessage = z.infer<typeof GetIngestGapsMessageSchema>;

/**
 * When the companion last moved one of this extension's casts to the
 * speakers' local connection (Sonos UPnP switched off mid-cast), as kept by
 * the background. `receivedAt` is this browser's clock when it arrived, which
 * ages the notice out and keys its dismissal.
 */
export const CastMovedEntrySchema = z.object({
  receivedAt: z.number(),
});
export type CastMovedEntry = z.infer<typeof CastMovedEntrySchema>;

/** Cast-moved broadcast (background → popup), keyed by stream ID. */
export const CastMovedChangedMessageSchema = z.object({
  type: z.literal('CAST_MOVED_CHANGED'),
  streams: z.record(z.string(), CastMovedEntrySchema),
});
export type CastMovedChangedMessage = z.infer<typeof CastMovedChangedMessageSchema>;

/** Popup → background query for the current cast-moved snapshot. */
export const GetCastMovedMessageSchema = z.object({
  type: z.literal('GET_CAST_MOVED'),
});
export type GetCastMovedMessage = z.infer<typeof GetCastMovedMessageSchema>;

/**
 * The companion's speaker-side audio settings changed (background → popup),
 * from a `companionAudioChanged` event or a fresh `INITIAL_STATE`. Null when
 * the companion does not report them.
 */
export const CompanionAudioChangedMessageSchema = z.object({
  type: z.literal('COMPANION_AUDIO_CHANGED'),
  audio: CompanionAudioSchema.nullable(),
});
export type CompanionAudioChangedMessage = z.infer<typeof CompanionAudioChangedMessageSchema>;

/**
 * Capture-health event (offscreen → background). Fired when `StreamSession`
 * detects a transition between healthy and degraded tab-capture, where
 * degraded = Chrome's LoopbackStream is dropping AudioData frames on a
 * low-core Windows device. Only emitted on tab-capture + PCM sessions.
 */
export const CaptureHealthEventMessageSchema = z.object({
  type: z.literal('CAPTURE_HEALTH_EVENT'),
  tabId: TabIdSchema,
  degraded: z.boolean(),
  /** `Date.now()` timestamp at which the edge was observed. */
  detectedAt: z.number(),
});
export type CaptureHealthEventMessage = z.infer<typeof CaptureHealthEventMessageSchema>;

/**
 * Capture-health broadcast (background → popup). Mirrors
 * NETWORK_HEALTH_CHANGED. `detectedAt` lets the popup treat each rising edge
 * as a fresh event for dismissal purposes.
 */
export const CaptureHealthChangedMessageSchema = z.object({
  type: z.literal('CAPTURE_HEALTH_CHANGED'),
  degraded: z.boolean(),
  tabId: TabIdSchema.nullable(),
  detectedAt: z.number().nullable(),
});
export type CaptureHealthChangedMessage = z.infer<typeof CaptureHealthChangedMessageSchema>;

/**
 * How long a tab's captured audio waits in the extension before the companion
 * has it (offscreen → background), once a second while a PCM tab cast has
 * video sync on. Video sync adds it to the audio lead.
 */
export const CaptureDelayMessageSchema = z.object({
  type: z.literal('CAPTURE_DELAY'),
  tabId: TabIdSchema,
  /** The delay in ms. */
  ms: z.number().nonnegative().max(60_000),
});
/** A capture-delay report (see {@link CaptureDelayMessageSchema}). */
export type CaptureDelayMessage = z.infer<typeof CaptureDelayMessageSchema>;

/** Popup → background query for current capture-health snapshot. */
export const GetCaptureHealthMessageSchema = z.object({
  type: z.literal('GET_CAPTURE_HEALTH'),
});
export type GetCaptureHealthMessage = z.infer<typeof GetCaptureHealthMessageSchema>;

/** The companion's zone groups, discovered or refreshed. */
const GroupsDiscoveredEventSchema = z.object({
  type: z.literal('groupsDiscovered'),
  groups: SonosStateSnapshotSchema.shape.groups,
  timestamp: z.number(),
});

/**
 * A topology event this build does not use, such as `memberChanged` (a
 * home-theatre satellite dropping off, a device rebooting). Accepted and
 * tagged for the handler to ignore, as with network events, so an event type
 * added by a newer companion does not fail validation and log an error.
 */
const UnrecognizedTopologyEventSchema = z
  .object({ type: z.string() })
  .refine((event) => event.type !== 'groupsDiscovered')
  .transform((event) => ({ type: 'unrecognized' as const, eventType: event.type }));

/**
 * Topology event forwarded by the offscreen document (offscreen → background):
 * group discovery results, or an `unrecognized` marker for event types this
 * build does not use.
 */
export const TopologyEventMessageSchema = z.object({
  type: z.literal('TOPOLOGY_EVENT'),
  payload: z.union([GroupsDiscoveredEventSchema, UnrecognizedTopologyEventSchema]),
});
export type TopologyEventMessage = z.infer<typeof TopologyEventMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Control Commands (popup → background → offscreen → desktop)
// ─────────────────────────────────────────────────────────────────────────────

export const SetVolumeMessageSchema = z.object({
  type: z.literal('SET_VOLUME'),
  speakerIp: SpeakerIpSchema,
  volume: VolumeSchema,
  /** When true, sets volume for the entire sync group via the coordinator. */
  group: z.boolean().optional(),
});
export type SetVolumeMessage = z.infer<typeof SetVolumeMessageSchema>;

export const SetMuteMessageSchema = z.object({
  type: z.literal('SET_MUTE'),
  speakerIp: SpeakerIpSchema,
  muted: z.boolean(),
  /** When true, sets mute for the entire sync group via the coordinator. */
  group: z.boolean().optional(),
});
export type SetMuteMessage = z.infer<typeof SetMuteMessageSchema>;

export const StopPlaybackSpeakerMessageSchema = z.object({
  type: z.literal('STOP_PLAYBACK_SPEAKER'),
  streamId: z.string(),
  speakerIp: SpeakerIpSchema,
  /** Reason for stopping (optional for backward compat). */
  reason: SpeakerRemovalReasonSchema.optional(),
});
export type StopPlaybackSpeakerMessage = z.infer<typeof StopPlaybackSpeakerMessageSchema>;

export const ControlMediaMessageSchema = z.object({
  type: z.literal('CONTROL_MEDIA'),
  payload: z.object({
    tabId: TabIdSchema,
    action: MediaActionSchema,
  }),
});
export type ControlMediaMessage = z.infer<typeof ControlMediaMessageSchema>;

/**
 * Control media message sent to content script (background → content).
 * Note: Different shape from ControlMediaMessage - no payload wrapper.
 */
export const ContentControlMediaMessageSchema = z.object({
  type: z.literal('CONTROL_MEDIA'),
  action: MediaActionSchema,
});
export type ContentControlMediaMessage = z.infer<typeof ContentControlMediaMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Codec Detection Messages (background → offscreen)
// ─────────────────────────────────────────────────────────────────────────────

export const DetectCodecsMessageSchema = z.object({
  type: z.literal('DETECT_CODECS'),
});
export type DetectCodecsMessage = z.infer<typeof DetectCodecsMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Video Sync Messages (popup ↔ background, background ↔ page relays)
// ─────────────────────────────────────────────────────────────────────────────

/** Switches video sync on or off for one cast (popup → background). */
export const SetVideoSyncEnabledMessageSchema = z.object({
  type: z.literal('SET_VIDEO_SYNC_ENABLED'),
  payload: z.object({
    tabId: TabIdSchema,
    enabled: z.boolean(),
  }),
});
export type SetVideoSyncEnabledMessage = z.infer<typeof SetVideoSyncEnabledMessageSchema>;

/**
 * Sets the trim for the speaker a cast's video sync follows (popup →
 * background). Stored per speaker.
 */
export const SetVideoSyncTrimMessageSchema = z.object({
  type: z.literal('SET_VIDEO_SYNC_TRIM'),
  payload: z.object({
    tabId: TabIdSchema,
    trimMs: VideoSyncTrimSchema,
  }),
});
export type SetVideoSyncTrimMessage = z.infer<typeof SetVideoSyncTrimMessageSchema>;

/**
 * Asks the page's hooks to try the lead again after they turned it off
 * (popup → background).
 */
export const VideoSyncRearmMessageSchema = z.object({
  type: z.literal('VIDEO_SYNC_REARM'),
  payload: z.object({
    tabId: TabIdSchema,
  }),
});
export type VideoSyncRearmMessage = z.infer<typeof VideoSyncRearmMessageSchema>;

/**
 * Asks for a cast's video sync status (popup → background). The answer is the
 * status, or null for a cast without video sync.
 */
export const GetVideoSyncStateMessageSchema = z.object({
  type: z.literal('GET_VIDEO_SYNC_STATE'),
  payload: z.object({
    tabId: TabIdSchema,
  }),
});
export type GetVideoSyncStateMessage = z.infer<typeof GetVideoSyncStateMessageSchema>;

/** A cast's video sync status changed (background → popup). */
export const VideoSyncStateChangedMessageSchema = z.object({
  type: z.literal('VIDEO_SYNC_STATE_CHANGED'),
  tabId: TabIdSchema,
  status: VideoSyncStatusSchema,
});
export type VideoSyncStateChangedMessage = z.infer<typeof VideoSyncStateChangedMessageSchema>;

/**
 * The audio lead the background wants in a tab (background → every frame's
 * video sync relay). The relay checks it again without zod; see
 * `video-sync-hook/protocol.ts`.
 */
export const VideoSyncLeadMessageSchema = z
  .object({
    type: z.literal(LEAD_MESSAGE_TYPE),
    enabled: z.boolean(),
    /** Lead in ms of wall time; the hook scales it by each element's playback rate. */
    leadMs: z.number().min(0).max(MAX_LEAD_MS),
    /** Also clear the hook's "turned off" latch. */
    rearm: z.boolean().optional(),
  })
  .strict();
export type VideoSyncLeadMessage = z.infer<typeof VideoSyncLeadMessageSchema>;

/** What a frame's audio-lead hook says about itself. */
export const VideoSyncHookStatusSchema = z
  .object({
    state: z.enum(HOOK_STATES),
    reason: z.enum(HOOK_REASONS).optional(),
    /** The lead in force, in ms of wall time, after whole-frame rounding. */
    appliedLeadMs: z.number().min(0).max(MAX_LEAD_MS),
    /** The frame's chosen media element is playing. */
    playing: z.boolean(),
  })
  .strict();
export type VideoSyncHookStatus = z.infer<typeof VideoSyncHookStatusSchema>;

/**
 * A frame's hook status (video sync relay → background). The tab and frame
 * come from the sender.
 */
export const VideoSyncHookStatusMessageSchema = z.object({
  type: z.literal(HOOK_STATUS_MESSAGE_TYPE),
  status: VideoSyncHookStatusSchema,
});
export type VideoSyncHookStatusMessage = z.infer<typeof VideoSyncHookStatusMessageSchema>;

// ─────────────────────────────────────────────────────────────────────────────
// Simple Query Messages (no payload)
// ─────────────────────────────────────────────────────────────────────────────

export const GetCastStatusMessageSchema = z.object({
  type: z.literal('GET_CAST_STATUS'),
});
export type GetCastStatusMessage = z.infer<typeof GetCastStatusMessageSchema>;

export const GetConnectionStatusMessageSchema = z.object({
  type: z.literal('GET_CONNECTION_STATUS'),
});
export type GetConnectionStatusMessage = z.infer<typeof GetConnectionStatusMessageSchema>;
