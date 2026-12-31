//! WebSocket handler for real-time client communication.

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{connect_info::ConnectInfo, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures::sink::SinkExt;
use futures::stream::{SplitSink, StreamExt};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::api::ws_connection::{is_loopback_ip, ConnectionGuard, WsConnectionManager};
use crate::api::AppState;
use crate::capture::{capturable_browser, AudioSource, CaptureError, CaptureSourceFactory};
use crate::events::{
    BroadcastEvent, LatencyEvent, NetworkEvent, SonosEvent, SpeakerRemovalReason, StreamEvent,
};
use crate::protocol_constants::{
    BROWSER_NOT_RUNNING, CAST_STOPPED, DEFAULT_JITTER_BUFFER_MS, DEFAULT_SAMPLE_RATE,
    MAX_FRAME_DURATION_MS, MAX_JITTER_BUFFER_MS, MIN_FRAME_DURATION_MS, MIN_JITTER_BUFFER_MS,
    SILENCE_FRAME_DURATION_MS, SOAP_TIMEOUT_SECS, SUPPORTED_SAMPLE_RATES,
    WS_HEARTBEAT_CHECK_INTERVAL_SECS, WS_HEARTBEAT_TIMEOUT_SECS, WS_MAX_MESSAGE_BYTES,
};
use crate::services::start_volume::StartVolumeRequest;
use crate::services::stream_coordinator::{RoomsRequest, StartLevels};
use crate::services::{PlaybackSession, StreamCoordinator};
use crate::sonos::retry::run_abandonable;
use crate::stream::{AudioCodec, AudioFormat, StreamMetadata};

// ─────────────────────────────────────────────────────────────────────────────
// Stream Guard (RAII cleanup)
// ─────────────────────────────────────────────────────────────────────────────

/// RAII guard that ensures stream cleanup on drop.
///
/// This prevents stream leaks if the WebSocket handler panics or exits
/// unexpectedly after a stream has been created.
struct StreamGuard {
    stream_id: String,
    stream_coordinator: Arc<StreamCoordinator>,
    /// Holds the ownership record claimed for this stream, so it is released
    /// whenever the stream goes away — not only when the connection ends.
    ws_manager: Arc<WsConnectionManager>,
    /// Cleared by `disarm()` once the stream has been removed gracefully.
    armed: bool,
}

impl StreamGuard {
    /// Creates the guard and records `conn` as the owner of `stream_id`.
    ///
    /// Ownership is what `INITIAL_STATE` uses to decide whose sessions a
    /// client may see in full (see [`build_initial_state`]).
    fn new(state: &AppState, conn: &ConnectionGuard, stream_id: String) -> Self {
        conn.claim_stream(&stream_id);
        Self {
            stream_id,
            stream_coordinator: Arc::clone(&state.stream_coordinator),
            ws_manager: conn.manager(),
            armed: true,
        }
    }

    /// Returns a reference to the stream ID.
    fn id(&self) -> &str {
        &self.stream_id
    }

    /// Consumes the guard after the stream was already removed gracefully,
    /// so dropping it does not remove the stream (and emit `Ended`) again.
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        // Removal first, release second: removal broadcasts `Ended`, and while
        // the ownership record still stands that event reaches the owner with
        // the real id and everyone else with the alias they know the stream by
        // (see `redact_foreign_streams`). Released even when disarmed: the
        // stream is gone either way, so the record must not outlive it.
        if self.armed {
            self.stream_coordinator.remove_stream(&self.stream_id);
            log::info!("[WS] Stream cleanup: {}", self.stream_id);
        }
        self.ws_manager.release_stream(&self.stream_id);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// WebSocket Message Types
// ─────────────────────────────────────────────────────────────────────────────

/// Incoming WebSocket message envelope.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
enum WsIncoming {
    Handshake { payload: HandshakeRequest },
    Heartbeat,
    MetadataUpdate { payload: StreamMetadata },
    SetVolume { payload: WsVolumeRequest },
    SetMute { payload: WsMuteRequest },
    GetVolume { payload: WsSpeakerRequest },
    GetMute { payload: WsSpeakerRequest },
    StartPlayback { payload: StartPlaybackRequest },
    StopPlaybackSpeaker { payload: StopPlaybackSpeakerPayload },
    StartBrowserCapture { payload: StartBrowserCaptureRequest },
    StopBrowserCapture,
}

/// Request payload for starting playback via WebSocket.
/// Supports both single speaker (legacy) and multi-speaker (new).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartPlaybackRequest {
    /// Multiple speaker IPs (multi-group support).
    #[serde(default)]
    speaker_ips: Option<Vec<String>>,
    /// Legacy single speaker IP (backward compatibility).
    #[serde(default)]
    speaker_ip: Option<String>,
    /// The rooms to play as one Sonos group, as player UUIDs of room
    /// primaries in the order chosen; `speaker_ips` then holds each room's own
    /// IP in the same order. Absent from older clients, which take the
    /// speaker paths.
    #[serde(default)]
    rooms: Option<Vec<String>>,
    /// Names this request; echoed on its `PLAYBACK_RESULTS` or
    /// `PLAYBACK_ERROR` so the client can tell it from a late reply to an
    /// earlier one.
    #[serde(default)]
    call_id: Option<String>,
    /// Optional initial metadata to display on Sonos.
    /// If not provided, Sonos will show default "Browser Audio".
    #[serde(default)]
    metadata: Option<StreamMetadata>,
    /// Whether to use synchronized group playback (default: false).
    /// When true, uses x-rincon protocol to sync multiple speakers. Read only
    /// when `rooms` is absent.
    #[serde(default)]
    sync_speakers: bool,
    /// Whether the client has video sync enabled (gates latency monitoring).
    #[serde(default)]
    video_sync_enabled: bool,
    /// The start-level limit and any levels set by hand before Cast. Absent
    /// from older clients and from a resume, and then no volume is touched.
    #[serde(default)]
    start_volume: Option<StartVolumeRequest>,
}

impl StartPlaybackRequest {
    /// Gets the speaker IPs, preferring the array field over the legacy single field.
    fn get_speaker_ips(&self) -> Vec<String> {
        if let Some(ips) = &self.speaker_ips {
            ips.clone()
        } else if let Some(ip) = &self.speaker_ip {
            vec![ip.clone()]
        } else {
            vec![]
        }
    }

    /// Whether the request named its speaker in the legacy `speakerIp` field,
    /// which is read only when `speakerIps` is absent.
    fn uses_legacy_speaker_ip(&self) -> bool {
        self.speaker_ips.is_none() && self.speaker_ip.is_some()
    }
}

/// Request payload for starting browser-wide WASAPI capture.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartBrowserCaptureRequest {
    /// Browser executable name (e.g., "chrome.exe"). Refused if omitted.
    browser_name: Option<String>,
    /// Encoder config from extension (sample rate, channels, bit depth, etc.).
    encoder_config: Option<EncoderConfig>,
}

/// Request payload for volume control via WebSocket.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WsVolumeRequest {
    ip: String,
    volume: u8,
    /// When true, sets volume for the entire sync group via GroupRenderingControl
    /// on the coordinator. When false (default), uses sync-aware per-speaker routing.
    #[serde(default)]
    group: bool,
}

/// Request payload for mute control via WebSocket.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WsMuteRequest {
    ip: String,
    mute: bool,
    /// When true, sets mute for the entire sync group via GroupRenderingControl
    /// on the coordinator. When false (default), uses sync-aware per-speaker routing.
    #[serde(default)]
    group: bool,
}

/// Request payload for speaker queries via WebSocket.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WsSpeakerRequest {
    ip: String,
}

/// Request payload for stopping playback on a single speaker.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopPlaybackSpeakerPayload {
    stream_id: String,
    ip: String,
    /// Reason for stopping (optional for backward compat).
    #[serde(default)]
    reason: Option<SpeakerRemovalReason>,
}

/// Encoder configuration from extension.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncoderConfig {
    codec: String,
    /// Bitrate the client encodes at, in kbps (0 for lossless). Core encodes
    /// nothing, so this is logged when the stream is created and used for
    /// nothing else.
    bitrate: Option<u32>,
    sample_rate: Option<u32>,
    channels: Option<u8>,
    /// Bit depth for audio encoding (16 or 24). Only 24-bit is supported for FLAC.
    bits_per_sample: Option<u16>,
    /// Jitter buffer size in milliseconds (0-1000, 0 is smoothing off). Only affects PCM codec.
    jitter_buffer_ms: Option<u64>,
    /// Frame size in samples per channel.
    /// Server derives exact duration: duration_ms = samples * 1000 / sample_rate
    frame_size_samples: Option<u32>,
    /// Whether the client asks for low delay. Absent from clients that do not.
    #[serde(default)]
    low_delay: bool,
}

/// Handshake request payload from client.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HandshakeRequest {
    /// Legacy codec field (deprecated).
    #[serde(default)]
    codec: Option<String>,
    /// New encoder config from extension.
    #[serde(default)]
    encoder_config: Option<EncoderConfig>,
}

impl HandshakeRequest {
    /// Whether the handshake named its codec in the legacy top-level `codec`
    /// field, which is read only when `encoderConfig` is absent.
    fn uses_legacy_codec(&self) -> bool {
        self.encoder_config.is_none() && self.codec.is_some()
    }
}

/// Outgoing WebSocket messages.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
enum WsOutgoing {
    HandshakeAck {
        payload: HandshakePayload,
    },
    HeartbeatAck,
    /// A request was refused. The text travels in `payload.message`, the
    /// shape the protocol package's `WsErrorMessageSchema` requires.
    Error {
        payload: ErrorPayload,
    },
    InitialState {
        payload: serde_json::Value,
    },
    VolumeState {
        payload: WsVolumePayload,
    },
    MuteState {
        payload: WsMutePayload,
    },
    StreamReady {
        payload: StreamReadyPayload,
    },
    PlaybackError {
        payload: PlaybackErrorPayload,
    },
    /// Multi-group playback results (per-speaker success/failure).
    PlaybackResults {
        payload: PlaybackResultsPayload,
    },
    /// Browser capture error (process exit, device change, etc.).
    BrowserCaptureError {
        payload: BrowserCaptureErrorPayload,
    },
}

/// Payload for browser capture error notification.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BrowserCaptureErrorPayload {
    stream_id: String,
    error: String,
    /// Structured error code for extension dispatch (avoids string matching).
    reason: CaptureErrorReason,
}

/// Structured error reason sent to the extension for dispatch.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum CaptureErrorReason {
    ProcessExited,
    DeviceDisconnected,
    CaptureError,
}

/// Payload for stream ready notification.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamReadyPayload {
    buffer_size: usize,
}

/// Payload of an `ERROR` message.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorPayload {
    /// Why the request was refused, in words the client can show.
    message: String,
    /// Which refusal it was, for a client with words of its own for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'static str>,
}

/// Payload for playback error notification.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackErrorPayload {
    message: String,
    /// The `callId` of the `START_PLAYBACK` this answers, when it had one.
    #[serde(skip_serializing_if = "Option::is_none")]
    call_id: Option<String>,
}

/// Payload for multi-group playback results.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackResultsPayload {
    /// The `callId` of the `START_PLAYBACK` this answers, when it had one.
    #[serde(skip_serializing_if = "Option::is_none")]
    call_id: Option<String>,
    /// Per-speaker results (success/failure for each).
    results: Vec<crate::services::PlaybackResult>,
}

/// Payload for volume state responses.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WsVolumePayload {
    ip: String,
    volume: u8,
}

/// Payload for mute state responses.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WsMutePayload {
    ip: String,
    mute: bool,
}

impl WsOutgoing {
    /// Builds an `ERROR` message carrying `message` for the client to show.
    fn error(message: impl Into<String>) -> Self {
        Self::Error {
            payload: ErrorPayload {
                message: message.into(),
                code: None,
            },
        }
    }

    /// The refusal of a browser capture that could not start.
    fn capture_refused(error: &CaptureError) -> Self {
        Self::Error {
            payload: ErrorPayload {
                message: error.to_string(),
                code: matches!(error, CaptureError::BrowserNotRunning(_))
                    .then_some(BROWSER_NOT_RUNNING),
            },
        }
    }

    /// The refusal of a browser capture whose cast was stopped as it started.
    fn capture_stopped() -> Self {
        Self::Error {
            payload: ErrorPayload {
                message: "The cast was stopped before it began".into(),
                code: Some(CAST_STOPPED),
            },
        }
    }

    /// Serializes the message to a WebSocket text message.
    fn to_message(&self) -> Option<Message> {
        serde_json::to_string(self)
            .ok()
            .map(|s| Message::Text(s.into()))
    }
}

/// Handshake acknowledgment payload.
///
/// Carries the assigned `stream_id` only. Companion version metadata
/// (`protocolVersion`, `appVersion`, `appType`) is reported via
/// `INITIAL_STATE`, which fires on every WS connect — so the extension's
/// always-on control connection sees it without waiting for a stream.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HandshakePayload {
    stream_id: String,
}

/// Builds the reply for a command result.
///
/// On success, builds the reply with `response_fn`. On error, builds an
/// `ERROR` message carrying the error text.
fn reply_from_result<T, E, R>(result: Result<T, E>, response_fn: R) -> WsOutgoing
where
    E: std::fmt::Display,
    R: FnOnce(T) -> WsOutgoing,
{
    match result {
        Ok(value) => response_fn(value),
        Err(e) => WsOutgoing::error(e.to_string()),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Control Command Worker
// ─────────────────────────────────────────────────────────────────────────────

/// Maximum number of control commands (and replies) queued per connection.
///
/// Commands are dispatched with `try_send`, so a stuck worker (e.g. a speaker
/// that is not answering SOAP calls) never blocks the audio ingest loop; once
/// the queue is full the client gets an `ERROR` reply instead. Replies share the
/// capacity, and both the teardown drain ([`drain_control_worker`]) and the
/// inline barrier ([`quiesce_control_worker`]) keep reading them, so the worker
/// can never park on `reply_tx.send` while it finishes its queue.
const CONTROL_COMMAND_QUEUE_CAPACITY: usize = 32;

/// Worst case for a single retried SOAP action.
///
/// `sonos::retry::with_retry` makes four attempts, each bounded by
/// `SOAP_TIMEOUT_SECS`, with 200 + 500 + 1000 ms of backoff in between (rounded
/// up to 2 s here). Mirrors `RETRY_DELAYS_MS`, which is private to
/// `sonos::retry`.
const SOAP_ACTION_WORST_CASE_SECS: u64 = 4 * SOAP_TIMEOUT_SECS + 2;

/// Worst case for a single best-effort SOAP action.
///
/// `leave_group` and `stop` deliberately skip `with_retry` (retrying would delay
/// teardown for unresponsive speakers), so each costs one request bounded by the
/// shared SOAP timeout.
const BEST_EFFORT_SOAP_ACTION_WORST_CASE_SECS: u64 = SOAP_TIMEOUT_SECS;

/// How long the connection waits for the control worker to reach a point in its
/// queue: a queued barrier, or the end of the queue once the connection is
/// finished.
///
/// A control command is *not* one SOAP call. This is sized for the worst case of
/// `START_PLAYBACK` against a single wedged speaker, which is a best-effort
/// prefix plus a retried pair:
///
/// - coordinator/standalone speaker (`start_single`): up to two
///   best-effort actions first — `leave_group` when promoting a slave, `stop`
///   when the speaker is switching away from another stream — then `play_uri`,
///   which is two retried actions (`SetAVTransportURI` + `Play`);
/// - room joining a cast's group (`join_room`): `leave_group` when the room
///   leaves a group first, its start level, then `join_group`, also two
///   retried actions.
///
/// Speakers within a phase run concurrently (`join_all`), so the bound covers a
/// whole slave phase as well. A synchronized multi-speaker start still runs the
/// coordinator phase before the slave phase (and then GENA subscription work),
/// so one command can exceed this. Overrunning only costs the ordering guarantee
/// — the command itself is never aborted (see [`await_control_worker`]). The
/// bound is the worst case: on a stream-owning teardown the command in flight
/// is abandoned first and stops at its next safe point (see
/// [`run_control_worker`]).
const CONTROL_WORKER_GRACE: Duration = Duration::from_secs(
    2 * BEST_EFFORT_SOAP_ACTION_WORST_CASE_SECS + 2 * SOAP_ACTION_WORST_CASE_SECS,
);

/// A command taken off the WebSocket ingest path.
///
/// The speaker variants perform SOAP calls (which can take up to the SOAP
/// timeout, multiplied by retries), so they run on the per-connection control
/// worker rather than inline in the `select!` loop that ingests audio frames.
enum ControlCommand {
    SetVolume(WsVolumeRequest),
    SetMute(WsMuteRequest),
    GetVolume(WsSpeakerRequest),
    GetMute(WsSpeakerRequest),
    StartPlayback {
        /// Stream bound to the connection when the command arrived, if any.
        stream_id: Option<String>,
        /// Whether latency monitoring is enabled for the connection.
        latency_monitoring: bool,
        payload: StartPlaybackRequest,
    },
    StopPlaybackSpeaker(StopPlaybackSpeakerPayload),
    /// Stream metadata update. Does no SOAP work, but still runs on the worker
    /// so it stays ordered against the metadata write `START_PLAYBACK` performs
    /// there; applied inline it could be clobbered by the older metadata
    /// snapshot of a `START_PLAYBACK` that is still queued.
    MetadataUpdate {
        stream_id: String,
        metadata: StreamMetadata,
    },
    /// Ordering barrier: the ack fires once every command queued ahead of it
    /// has finished. Used by the inline stream-teardown paths so they never
    /// remove a stream out from under a queued `START_PLAYBACK`.
    Barrier(oneshot::Sender<()>),
}

/// Executes one control command.
///
/// Returns the reply to send to the client, or `None` for commands that have
/// no reply (`STOP_PLAYBACK_SPEAKER`, `METADATA_UPDATE`).
async fn execute_control_command(state: &AppState, command: ControlCommand) -> Option<WsOutgoing> {
    let sc = &state.stream_coordinator;
    match command {
        ControlCommand::SetVolume(payload) => {
            let ip = payload.ip.clone();
            let volume = payload.volume;
            let result = sc
                .set_room_volume(&*state.sonos, &ip, volume, payload.group)
                .await;
            Some(reply_from_result(result, |()| WsOutgoing::VolumeState {
                payload: WsVolumePayload { ip, volume },
            }))
        }
        ControlCommand::SetMute(payload) => {
            let ip = payload.ip.clone();
            let mute = payload.mute;
            let result = sc
                .set_room_mute(&*state.sonos, &ip, mute, payload.group)
                .await;
            Some(reply_from_result(result, |()| WsOutgoing::MuteState {
                payload: WsMutePayload { ip, mute },
            }))
        }
        ControlCommand::GetVolume(payload) => {
            let result = sc.get_volume_routed(&*state.sonos, &payload.ip).await;
            Some(reply_from_result(result, |volume| {
                WsOutgoing::VolumeState {
                    payload: WsVolumePayload {
                        ip: payload.ip,
                        volume,
                    },
                }
            }))
        }
        ControlCommand::GetMute(payload) => {
            let result = sc.get_mute_routed(&*state.sonos, &payload.ip).await;
            Some(reply_from_result(result, |mute| WsOutgoing::MuteState {
                payload: WsMutePayload {
                    ip: payload.ip,
                    mute,
                },
            }))
        }
        ControlCommand::StartPlayback {
            stream_id,
            latency_monitoring,
            payload,
        } => Some(handle_start_playback(state, stream_id, latency_monitoring, payload).await),
        ControlCommand::StopPlaybackSpeaker(payload) => {
            // Stop playback; stop latency monitoring for all stopped speakers
            // (when stopping a coordinator, this includes all its slaves)
            let stopped_ips = sc
                .stop_playback_speaker(&payload.stream_id, &payload.ip, payload.reason)
                .await;
            for ip in stopped_ips {
                state
                    .speaker_monitor
                    .stop_speaker(&payload.stream_id, &ip)
                    .await;
            }
            None
        }
        ControlCommand::MetadataUpdate {
            stream_id,
            metadata,
        } => {
            handle_metadata_update(state, &stream_id, metadata);
            None
        }
        // Normally intercepted by the worker loop; acked here too so a barrier
        // can never be silently swallowed.
        ControlCommand::Barrier(ack) => {
            let _ = ack.send(());
            None
        }
    }
}

/// Runs the per-connection control worker.
///
/// Commands are executed one at a time in arrival order, so replies reach the
/// client in the same order the commands were sent (the extension correlates
/// replies by message type, not by request id). Each reply is forwarded through
/// `reply_tx`. Dropping the reply receiver says the connection is gone *and*
/// its queue must be abandoned: the worker stops picking up work and exits, so
/// nothing queued runs against a stream that teardown is about to remove. A
/// clean close with no stream to protect instead keeps the receiver alive and
/// drops the command sender, so the worker runs the queue out before exiting
/// (see [`drain_control_worker`]). Cancelling `cancel` likewise stops the worker
/// from starting further commands.
///
/// A command that is already running is never aborted: aborting it mid-SOAP
/// could leave a speaker joined and playing with no `PlaybackSession` recorded,
/// which no cleanup path could then stop. It runs inside a
/// [`run_abandonable`] scope on `cancel` instead, so once `cancel` fires it
/// stops at its next safe point (no retry of a failed SOAP call, no new
/// speaker given the stream) rather than running out every retry for a client
/// that has gone. Callers still bound the wait (see `CONTROL_WORKER_GRACE`).
async fn run_control_worker<F, Fut>(
    cancel: CancellationToken,
    mut cmd_rx: mpsc::Receiver<ControlCommand>,
    reply_tx: mpsc::Sender<WsOutgoing>,
    mut execute: F,
) where
    F: FnMut(ControlCommand) -> Fut,
    Fut: Future<Output = Option<WsOutgoing>>,
{
    loop {
        // Connection gone or force-closed: never start another queued command.
        // Checked before the `select!` below because that picks randomly among
        // ready branches, which would otherwise let a queued command start even
        // though the token is already cancelled.
        if reply_tx.is_closed() || cancel.is_cancelled() {
            break;
        }
        let command = tokio::select! {
            _ = cancel.cancelled() => break,
            _ = reply_tx.closed() => break,
            command = cmd_rx.recv() => match command {
                Some(command) => command,
                None => break,
            },
        };
        // Barriers are pure ordering markers: acking here (rather than in
        // `execute`) guarantees every command queued ahead of them has finished.
        if let ControlCommand::Barrier(ack) = command {
            let _ = ack.send(());
            continue;
        }
        if let Some(reply) = run_abandonable(cancel.clone(), execute(command)).await {
            if reply_tx.send(reply).await.is_err() {
                // Connection closed while the command was running: drop the reply.
                break;
            }
        }
    }
}

/// Waits until the control worker has finished everything queued so far.
///
/// Used by the inline handlers that tear down or replace the connection's
/// stream, so an already-queued `START_PLAYBACK` completes (and registers its
/// `PlaybackSession`) before the stream is removed — otherwise the speaker
/// would be left playing a dead stream with no session for cleanup to find.
///
/// Bounded by `CONTROL_WORKER_GRACE` so a command that runs even longer than one
/// wedged speaker cannot stall teardown indefinitely; the wait is no worse than
/// the inline handling this replaced, which blocked the whole connection for the
/// same SOAP calls. If the barrier does time out, teardown proceeds unordered
/// and the in-flight command can register a session for an already-removed
/// stream — recoverable (the session stays visible to `STOP_PLAYBACK_SPEAKER`
/// and `INITIAL_STATE`), unlike cancelling the command mid-SOAP.
///
/// A full command queue is handled inside that same bound rather than waved
/// through: the barrier waits for a slot, because a backed-up worker is exactly
/// the situation where an unordered teardown does damage.
///
/// Replies keep flowing while this waits. The worker parks on `reply_tx.send`
/// once the reply channel is full, and the `select!` arm that normally drains
/// it is the one parked here — so without forwarding replies in this loop a
/// worker with more than a channel's worth of replies queued could never reach
/// the barrier, and the ingest loop would sit out the whole grace period.
async fn quiesce_control_worker<S>(
    cmd_tx: &mpsc::Sender<ControlCommand>,
    reply_rx: &mut mpsc::Receiver<WsOutgoing>,
    sender: &mut S,
) where
    S: futures::Sink<Message> + Unpin,
{
    let (ack_tx, mut ack_rx) = oneshot::channel();
    let barrier = async {
        match cmd_tx.try_send(ControlCommand::Barrier(ack_tx)) {
            Ok(()) => {}
            // The worker is gone, so there is nothing left to order against.
            Err(mpsc::error::TrySendError::Closed(_)) => return,
            Err(mpsc::error::TrySendError::Full(command)) => {
                // A full queue is exactly when ordering matters most, so wait for
                // a slot instead of tearing down unordered. Awaiting here is no
                // worse than the barrier wait itself, and the whole thing is
                // bounded by the timeout below. Replies are forwarded meanwhile
                // for the same reason as below: the worker cannot free a slot
                // while it is parked on a full reply channel.
                let mut pending = Some(command);
                loop {
                    let command = pending.take().expect("command is pending");
                    tokio::select! {
                        sent = cmd_tx.send(command) => {
                            if sent.is_err() {
                                return;
                            }
                            break;
                        }
                        Some(reply) = reply_rx.recv() => {
                            // `send` took the command by value; it is only lost
                            // if the future completed, which is the arm above.
                            if let Some(msg) = reply.to_message() {
                                let _ = sender.send(msg).await;
                            }
                        }
                    }
                }
            }
        }
        loop {
            tokio::select! {
                _ = &mut ack_rx => break,
                Some(reply) = reply_rx.recv() => {
                    if let Some(msg) = reply.to_message() {
                        let _ = sender.send(msg).await;
                    }
                }
            }
        }
    };
    if tokio::time::timeout(CONTROL_WORKER_GRACE, barrier)
        .await
        .is_err()
    {
        log::warn!("[WS] Control worker did not drain in time; proceeding");
    }
}

/// Abandons the control worker (cancels `closing`, its token), waits for it
/// to finish, then lets go of it.
///
/// The token is cancelled here, before the wait, so a command in flight stops
/// at its next safe point (see [`run_control_worker`]) and this wait is
/// usually one SOAP call, not a speaker's whole retry budget.
///
/// The worker is never aborted. A SOAP call torn apart mid-flight can leave a
/// speaker joined or playing while `PlaybackSession` registration (which happens
/// only after the call returns) never runs, so no cleanup path can stop or
/// un-group it afterwards — `with_retry` also retries transient SOAP *faults*,
/// where an individual call returns quickly and a later attempt can land right
/// as the abort would. If the worker is still busy after `CONTROL_WORKER_GRACE`
/// the handle is simply dropped: the command runs to completion detached (its
/// task owns a clone of `AppState`), the worker then sees the closed reply
/// channel and exits without touching the rest of its queue, and the reply is
/// discarded because the connection is gone.
async fn await_control_worker(closing: &CancellationToken, worker: tokio::task::JoinHandle<()>) {
    closing.cancel();
    if tokio::time::timeout(CONTROL_WORKER_GRACE, worker)
        .await
        .is_err()
    {
        log::warn!(
            "[WS] Control worker still busy after {}s; leaving it to finish detached",
            CONTROL_WORKER_GRACE.as_secs()
        );
    }
}

/// Lets the control worker finish the commands still queued for it.
///
/// The caller must have dropped the command sender first: that is what makes
/// `cmd_rx` return `None` once the queue is empty, so the worker exits on its
/// own. `reply_rx` is kept until then — not because anything still reads the
/// replies (the socket is gone, so they are discarded) but because dropping it
/// is the signal to abandon the queue, and because reading keeps the worker from
/// parking on a full reply channel.
///
/// Used for a clean close of a connection that owns no stream: nothing in that
/// teardown removes a stream a queued command could race, and a discarded
/// command is a lost user action — `STOP_PLAYBACK_SPEAKER` has no ack and is
/// never retried, so dropping it leaves a speaker playing.
///
/// Bounded by `CONTROL_WORKER_GRACE`, which covers one wedged speaker; a longer
/// queue than that is abandoned when `reply_rx` drops on timeout, and whatever
/// is in flight then finishes detached (never cancelled mid-SOAP).
async fn drain_control_worker(mut reply_rx: mpsc::Receiver<WsOutgoing>) {
    // `recv` yields the worker's replies and returns `None` once the worker has
    // dropped `reply_tx`, which it does only as it exits.
    let drained = tokio::time::timeout(CONTROL_WORKER_GRACE, async {
        while reply_rx.recv().await.is_some() {}
    })
    .await;
    if drained.is_err() {
        log::warn!(
            "[WS] Control worker still draining after {}s; abandoning the rest of its queue",
            CONTROL_WORKER_GRACE.as_secs()
        );
    }
}

/// Queues a control command for the connection's worker without blocking.
///
/// Returns the `ERROR` reply to send when the command could not be queued
/// (queue full, or the worker is gone).
fn dispatch_control_command(
    cmd_tx: &mpsc::Sender<ControlCommand>,
    command: ControlCommand,
) -> Result<(), WsOutgoing> {
    cmd_tx.try_send(command).map_err(|e| {
        let message = match e {
            mpsc::error::TrySendError::Full(_) => {
                "Too many pending control commands; try again shortly".to_string()
            }
            mpsc::error::TrySendError::Closed(_) => {
                "Control command worker is not available".to_string()
            }
        };
        log::warn!("[WS] Control command dropped: {}", message);
        WsOutgoing::error(message)
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// WebSocket Message Handlers
// ─────────────────────────────────────────────────────────────────────────────

/// Returns a stable, opaque stand-in for a stream id.
///
/// Derived from a per-process random salt, so it is stable for the life of the
/// companion (a client can correlate the same speaker across snapshots) while
/// revealing nothing about the real id: `/stream/{id}` rejects it, and it
/// cannot be worked back to the UUID without the salt, which never leaves the
/// process.
fn opaque_stream_alias(stream_id: &str) -> String {
    use std::hash::{Hash, Hasher};

    static SALT: OnceLock<u128> = OnceLock::new();
    let salt = *SALT.get_or_init(|| uuid::Uuid::new_v4().as_u128());

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    salt.hash(&mut hasher);
    stream_id.hash(&mut hasher);
    format!("redacted-{:016x}", hasher.finish())
}

/// Builds the `sessions` entry another client is allowed to see.
///
/// Carries the speaker (so the UI can show it as in use by someone else) and
/// nothing that could be replayed against the audio endpoints: no stream id and
/// no stream URL. `/stream/{id}/live.wav` serves anyone who knows the id, so
/// handing out other clients' ids here is handing out their tab audio.
///
/// The shape still satisfies the extension's `PlaybackSessionSchema`
/// (`streamId`, `speakerIp`, `streamUrl`, all required strings), so the
/// placeholder id and empty URL are deliberate: omitting the fields would make
/// the whole `INITIAL_STATE` payload fail validation on shipped extensions.
fn redacted_session(session: &PlaybackSession) -> serde_json::Value {
    serde_json::json!({
        "streamId": opaque_stream_alias(&session.stream_id),
        "speakerIp": session.speaker_ip,
        "streamUrl": "",
        "redacted": true,
    })
}

/// Serializes one playback session for `conn`.
///
/// Sessions this client created — any socket from the same machine, so the
/// extension's control socket sees what its streaming socket started — are sent
/// in full; everyone else's are reduced to [`redacted_session`].
fn session_for_connection(conn: &ConnectionGuard, session: &PlaybackSession) -> serde_json::Value {
    if conn.owns_stream(&session.stream_id) {
        match serde_json::to_value(session) {
            Ok(value) => return value,
            Err(e) => log::warn!("[WS] Failed to serialize session: {}", e),
        }
    }
    redacted_session(session)
}

/// Whether `conn` may be told which app `stream_id` casts.
///
/// Only of this app's own casts, and only on this computer: whoever sits at it
/// sees the desktop app too. Everyone else on the network learns that the
/// speaker is taken, and not by what. A browser's cast is never named.
fn may_name_app(conn: &ConnectionGuard, local_ip: &str, stream_id: &str) -> bool {
    conn.stream_is_this_apps(stream_id) && is_companion_host(local_ip, conn.remote_addr().ip())
}

/// The app `stream_id` casts, for a client that may be told (see
/// [`may_name_app`]).
fn app_named_to(state: &AppState, conn: &ConnectionGuard, stream_id: &str) -> Option<String> {
    if !may_name_app(conn, &state.network.get_local_ip(), stream_id) {
        return None;
    }
    let stream = state.stream_coordinator.get_stream(stream_id)?;
    let app = stream.metadata.read().source.clone();
    app
}

/// Returns `true` if `event` may be forwarded to `conn`.
///
/// `/stream/{id}/live.wav` serves whoever knows the id, so every event that
/// names a stream id is a disclosure: without this, staying connected while
/// somebody else casts would undo [`build_initial_state`]'s redaction one event
/// later. Each arm is therefore listed explicitly and the match is exhaustive,
/// so a new event variant carrying a stream id cannot silently inherit a
/// permissive default.
///
/// `Created` goes to the owner and nobody else. It is broadcast from inside
/// stream creation, a moment *before* the creating socket records its claim,
/// so a sibling socket could see it while the stream still looks unowned — it
/// must fail closed rather than ask about liveness. Nothing consumes it today,
/// so a non-owner loses nothing.
///
/// `PlaybackStarted`, `PlaybackStopped` and `Ended` go to everyone, because
/// they are how a client keeps its picture of *which speakers other clients
/// hold* current between snapshots — without them "in use by another client"
/// would only ever be true at connect time. They are not a disclosure: on the
/// way out [`redact_foreign_streams`] replaces another client's stream id with
/// the same opaque alias `INITIAL_STATE` used for it, and blanks the URL.
///
/// `PlaybackStopFailed`, `IngestGaps`, `CastMoved`, the two latency events and
/// `SpeakerHealth` are gated on the id still being *live and someone else's*.
/// Non-owners have no use for them (the extension resolves them through its
/// own session table and returns early for ids that are not its own), and the
/// latency pair and speaker health repeat for the whole cast.
/// Once the ownership record is released the stream is gone and its id buys
/// nothing, so they go to everyone, which keeps an owner's own cleanup working
/// on the paths where release precedes the event.
fn event_is_visible_to(conn: &ConnectionGuard, event: &BroadcastEvent) -> bool {
    match event {
        BroadcastEvent::Stream(StreamEvent::Created { stream_id, .. }) => {
            conn.owns_stream(stream_id)
        }
        BroadcastEvent::Stream(
            StreamEvent::PlaybackStarted { .. }
            | StreamEvent::PlaybackStopped { .. }
            | StreamEvent::Ended { .. },
        ) => true,
        // The companion's own settings name no stream and are the same for
        // every client.
        BroadcastEvent::Stream(StreamEvent::CompanionAudioChanged { .. }) => true,
        BroadcastEvent::Stream(
            StreamEvent::PlaybackStopFailed { stream_id, .. }
            | StreamEvent::IngestGaps { stream_id, .. }
            | StreamEvent::CastMoved { stream_id, .. },
        )
        | BroadcastEvent::Latency(
            LatencyEvent::Updated { stream_id, .. } | LatencyEvent::Stale { stream_id, .. },
        )
        | BroadcastEvent::Network(NetworkEvent::SpeakerHealth { stream_id, .. }) => {
            !conn.stream_is_owned_by_other(stream_id)
        }
        // Speaker, network and topology state is shared by everyone casting to
        // the same Sonos system. Sonos events name no stream id, but two of
        // them quote a URI that may *contain* one - see
        // [`redact_foreign_streams`], which runs on the way out.
        BroadcastEvent::Sonos(_)
        | BroadcastEvent::Network(NetworkEvent::HealthChanged { .. })
        | BroadcastEvent::Topology(_) => true,
    }
}

/// Placeholder left in a URI field whose value was another client's stream.
///
/// A string rather than an omission because `SourceChangedSchema` requires
/// `currentUri`; it also reads as deliberate in the extension's log line.
const REDACTED_URI: &str = "<redacted>";

/// Returns the stream id named by a companion stream URL, if it names one.
///
/// Stream URLs look like `http://<host>:<port>/stream/{id}/live.wav`, or
/// `…/stream/{id}/live/{n}.wav` for a later segment of a PCM cast, and Sonos
/// quotes them back verbatim in its GENA notifications. Any other URI (a radio
/// stream, a Spotify track, `x-rincon:` group membership) has no `/stream/`
/// segment and yields `None`.
///
/// Deliberately looser than [`crate::stream::parse_stream_uri`], which only
/// accepts the exact paths we serve: redaction has to fail closed, so any URI
/// with a `/stream/{id}` in it is treated as naming that stream.
fn stream_id_in_uri(uri: &str) -> Option<&str> {
    let after = uri.split("/stream/").nth(1)?;
    let id = after.split('/').next().unwrap_or(after);
    (!id.is_empty()).then_some(id)
}

/// Rewrites every reference to another client's live stream out of `event`.
///
/// Two kinds of reference exist. `StreamEvent::PlaybackStarted`,
/// `PlaybackStopped` and `Ended` name a stream id outright: for a stream
/// someone else owns the id becomes the [`opaque_stream_alias`] that
/// `INITIAL_STATE` already showed this client, so it can keep its list of
/// other clients' sessions current by the same key, and the URL on
/// `PlaybackStarted` is blanked because it embeds the id.
///
/// `SonosEvent::TransportState` and `SonosEvent::SourceChanged` carry the
/// speaker's `CurrentTrackURI` straight from the GENA notification, which for a
/// speaker someone else is casting to *is* that client's
/// `/stream/{id}/live.wav` URL. Forwarding it verbatim would hand out a
/// ready-made fetch URL for another client's tab audio the first time the
/// victim pauses or the track changes, bypassing every other check here. The
/// events themselves must still reach every client — the extension drops a
/// speaker from its own cast on `sourceChanged`, and both handlers act on
/// `speakerIp` alone — so the URI field is rewritten to [`REDACTED_URI`]
/// rather than the event withheld. No consumer reads these fields beyond one
/// log line.
fn redact_foreign_streams(conn: &ConnectionGuard, event: &mut BroadcastEvent) {
    let foreign =
        |uri: &str| stream_id_in_uri(uri).is_some_and(|id| conn.stream_is_owned_by_other(id));

    match event {
        BroadcastEvent::Stream(StreamEvent::PlaybackStarted {
            stream_id,
            stream_url,
            ..
        }) => {
            if conn.stream_is_owned_by_other(stream_id) {
                *stream_id = opaque_stream_alias(stream_id);
                stream_url.clear();
            }
        }
        BroadcastEvent::Stream(
            StreamEvent::PlaybackStopped { stream_id, .. } | StreamEvent::Ended { stream_id, .. },
        ) => {
            if conn.stream_is_owned_by_other(stream_id) {
                *stream_id = opaque_stream_alias(stream_id);
            }
        }
        BroadcastEvent::Sonos(SonosEvent::TransportState { current_uri, .. }) => {
            if current_uri.as_deref().is_some_and(foreign) {
                *current_uri = Some(REDACTED_URI.to_string());
            }
        }
        BroadcastEvent::Sonos(SonosEvent::SourceChanged {
            current_uri,
            expected_uri,
            ..
        }) => {
            if foreign(current_uri) {
                REDACTED_URI.clone_into(current_uri);
            }
            if expected_uri.as_deref().is_some_and(foreign) {
                *expected_uri = Some(REDACTED_URI.to_string());
            }
        }
        // Listed rather than wildcarded, so a new event that names a stream or
        // quotes a URI has to be classified here instead of shipping
        // unscrubbed. The remaining stream, latency and speaker health events
        // name streams too, but [`event_is_visible_to`] withholds them from
        // non-owners while the stream is live.
        BroadcastEvent::Sonos(
            SonosEvent::GroupVolume { .. }
            | SonosEvent::GroupMute { .. }
            | SonosEvent::ZoneGroupsUpdated { .. }
            | SonosEvent::SubscriptionLost { .. },
        )
        | BroadcastEvent::Stream(
            StreamEvent::Created { .. }
            | StreamEvent::PlaybackStopFailed { .. }
            | StreamEvent::IngestGaps { .. }
            | StreamEvent::CastMoved { .. }
            | StreamEvent::CompanionAudioChanged { .. },
        )
        | BroadcastEvent::Network(_)
        | BroadcastEvent::Topology(_)
        | BroadcastEvent::Latency(_) => {}
    }
}

/// `event` as `conn` may see it, or `None` if it may not see it at all: the
/// events' counterpart of [`session_for_connection`].
fn event_for_connection(
    state: &AppState,
    conn: &ConnectionGuard,
    mut event: BroadcastEvent,
) -> Option<serde_json::Value> {
    if !event_is_visible_to(conn, &event) {
        return None;
    }
    // Asked before the redaction, which replaces the stream's id.
    let app = match &event {
        BroadcastEvent::Stream(StreamEvent::PlaybackStarted { stream_id, .. }) => {
            app_named_to(state, conn, stream_id)
        }
        _ => None,
    };
    redact_foreign_streams(conn, &mut event);
    let mut seen = serde_json::to_value(&event).ok()?;
    if let Some(app) = app {
        seen["app"] = app.into();
    }
    Some(seen)
}

/// Builds the initial state message for WebSocket clients.
///
/// Includes Sonos state (groups, transport, volume, mute), active playback
/// sessions, current network health status, and the companion's version
/// metadata (`appVersion`, `protocolVersion`, `appType`).
///
/// `INITIAL_STATE` fires on every WebSocket connect — including the always-on
/// control connection the extension uses purely for state monitoring — so
/// putting the version fields here means the extension's mismatch warning
/// fires immediately, without waiting for the user to start a stream.
///
/// One companion serves several extensions at once, so sessions are filtered
/// per connection: `conn`'s own sessions in full, everyone else's redacted.
fn build_initial_state(state: &AppState, conn: &ConnectionGuard) -> Option<Message> {
    let mut payload = state.sonos_state.to_json();

    // Add sessions to the initial state
    if let serde_json::Value::Object(ref mut map) = payload {
        let sessions_json = serde_json::Value::Array(
            state
                .stream_coordinator
                .get_all_sessions()
                .iter()
                .map(|session| {
                    let mut seen = session_for_connection(conn, session);
                    if let Some(app) = app_named_to(state, conn, &session.stream_id) {
                        seen["app"] = app.into();
                    }
                    seen
                })
                .collect(),
        );
        map.insert("sessions".to_string(), sessions_json);

        // Add network health to the initial state
        let health_state = state
            .discovery_service
            .topology_monitor()
            .get_network_health();
        let health_json = match serde_json::to_value(health_state.health) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("[WS] Failed to serialize networkHealth: {}", e);
                serde_json::Value::Null
            }
        };
        map.insert("networkHealth".to_string(), health_json);
        if let Some(reason) = &health_state.reason {
            map.insert(
                "networkHealthReason".to_string(),
                serde_json::Value::String(reason.clone()),
            );
        }

        // Companion version metadata — same fields as HANDSHAKE_ACK so the
        // extension's control connection can drive the version-mismatch
        // warning without waiting for the user to start a stream.
        map.insert(
            "protocolVersion".to_string(),
            serde_json::Value::String(crate::protocol_constants::PROTOCOL_VERSION.to_string()),
        );
        map.insert(
            "appVersion".to_string(),
            serde_json::Value::String(state.app_info.app_version.to_string()),
        );
        if let Ok(app_type_json) = serde_json::to_value(state.app_info.app_type) {
            map.insert("appType".to_string(), app_type_json);
        }

        // The companion's speaker-side audio settings, so the extension can
        // show the head start and word speaker notices before any change
        // event arrives. `CompanionAudioChanged` keeps it current after.
        let audio = crate::events::CompanionAudio::from_config(&state.config.read());
        match serde_json::to_value(audio) {
            Ok(v) => {
                map.insert("companionAudio".to_string(), v);
            }
            Err(e) => log::warn!("[WS] Failed to serialize companionAudio: {}", e),
        }
    }

    WsOutgoing::InitialState { payload }.to_message()
}

/// Sends `conn`'s `INITIAL_STATE` snapshot down `sender`.
///
/// Used both on connect and to resynchronise a connection whose broadcast
/// receiver lagged, so the redaction in [`build_initial_state`] applies to
/// both and a resync can never hand this client another client's stream ids.
///
/// Returns `false` when the socket is gone and the connection should end. A
/// snapshot that fails to serialize is skipped, not fatal.
async fn send_initial_state(
    sender: &mut SplitSink<WebSocket, Message>,
    state: &AppState,
    conn: &ConnectionGuard,
) -> bool {
    match build_initial_state(state, conn) {
        Some(msg) => sender.send(msg).await.is_ok(),
        None => true,
    }
}

/// Logs a lagged connection and re-sends its `INITIAL_STATE` snapshot.
///
/// Returns `false` when the socket is gone and the connection should end.
async fn resync_after_lag(
    sender: &mut SplitSink<WebSocket, Message>,
    state: &AppState,
    conn: &ConnectionGuard,
    skipped: u64,
) -> bool {
    log::warn!(
        "[WS] Connection {} lagged, {} event(s) dropped; resending INITIAL_STATE",
        conn.id(),
        skipped
    );
    send_initial_state(sender, state, conn).await
}

/// Shortest gap between two lag-triggered `INITIAL_STATE` resyncs on one
/// connection.
const RESYNC_MIN_INTERVAL: Duration = Duration::from_secs(2);

/// Per-connection bookkeeping for recovering from a lagged event receiver.
///
/// The event channel holds `EVENT_CHANNEL_CAPACITY` events; a client that
/// stalls on TCP backpressure overruns it and tokio drops what it missed.
/// Those events are gone, so the only honest recovery is to re-send the
/// `INITIAL_STATE` snapshot. Rebuilding that snapshot is the expensive part,
/// though, and a continuously slow client would earn one per lagged `recv()`,
/// so lags are coalesced into at most one resync per [`RESYNC_MIN_INTERVAL`]:
/// a suppressed lag is remembered and released by the heartbeat tick, which
/// keeps the client eventually consistent without a rebuild loop.
#[derive(Default)]
struct LagResync {
    /// Events dropped since the last snapshot went out.
    skipped: u64,
    /// A lag arrived while a resync was still rate-limited.
    deferred: bool,
    /// When the last snapshot went out; `None` until the first lag.
    last_sent: Option<Instant>,
}

impl LagResync {
    /// Records `skipped` dropped events, returning the coalesced skip count
    /// when a snapshot should be sent now. `None` means the lag was deferred;
    /// [`Self::take_due`] releases it once the interval has passed.
    fn on_lag(&mut self, skipped: u64, now: Instant) -> Option<u64> {
        self.skipped = self.skipped.saturating_add(skipped);
        if self.is_due(now) {
            Some(self.take(now))
        } else {
            self.deferred = true;
            None
        }
    }

    /// Returns the coalesced skip count once a deferred resync comes due.
    fn take_due(&mut self, now: Instant) -> Option<u64> {
        if self.deferred && self.is_due(now) {
            Some(self.take(now))
        } else {
            None
        }
    }

    fn is_due(&self, now: Instant) -> bool {
        match self.last_sent {
            Some(sent) => now.duration_since(sent) >= RESYNC_MIN_INTERVAL,
            None => true,
        }
    }

    fn take(&mut self, now: Instant) -> u64 {
        self.deferred = false;
        self.last_sent = Some(now);
        std::mem::take(&mut self.skipped)
    }
}

/// Result of handling a handshake request.
enum HandshakeResult {
    /// Successfully created stream with this ID.
    Success(String),
    /// Failed to create stream, connection should close.
    Error(String),
}

/// Codec names a current client offers, in the order the error message lists
/// them. `packages/protocol/fixtures/codecs.json` pins the same set from the
/// protocol side.
const OFFERED_CODECS: &[&str] = &["pcm", "aac-lc", "flac"];

/// Resolves the codec a client states in its handshake to the codec served.
///
/// Maps extension codec names to the `AudioCodec` enum used for HTTP Content-Type
/// and Sonos transport configuration. A handshake that names no codec is a
/// legacy client and gets PCM; `aac`, `wav` and `mp3` are names older clients
/// sent and stay accepted.
///
/// So are `he-aac` and `he-aac-v2`. The extension offered them until it was
/// measured that the browser encodes plain AAC-LC whatever profile is asked
/// for, so both always arrived as AAC-LC in ADTS. An extension that has not
/// updated still sends them, and they are served as the AAC they are.
///
/// A name this server has no stream for is an error, never a guess: serving
/// PCM headers over another codec's frames plays as noise or not at all.
fn resolve_codec(codec_str: Option<&str>) -> Result<AudioCodec, String> {
    match codec_str {
        None => {
            log::info!("[WS] No codec in handshake, using PCM");
            Ok(AudioCodec::Pcm)
        }
        Some("pcm") => {
            log::info!("[WS] PCM codec selected");
            Ok(AudioCodec::Pcm)
        }
        // `he-aac` and `he-aac-v2` are no longer offered; see the doc comment.
        Some("aac" | "aac-lc" | "he-aac" | "he-aac-v2") => Ok(AudioCodec::Aac),
        Some("mp3") => Ok(AudioCodec::Mp3),
        Some("flac") => Ok(AudioCodec::Flac),
        Some("wav") => Ok(AudioCodec::Pcm), // Legacy alias
        Some(other) => {
            log::error!("[WS] Unsupported codec {:?}, refusing the stream", other);
            Err(format!(
                "Unsupported codec \"{}\". This companion can stream: {}.",
                other,
                OFFERED_CODECS.join(", ")
            ))
        }
    }
}

/// Parsed and validated stream configuration from a handshake request.
struct StreamConfig {
    codec: AudioCodec,
    audio_format: AudioFormat,
    jitter_buffer_ms: u64,
    frame_duration_ms: u32,
    /// Whether the client asks for low delay. It gets it only if
    /// [`Config::gives_low_delay`](crate::state::Config::gives_low_delay).
    low_delay: bool,
}

/// Parses and validates stream configuration from a handshake request.
///
/// Extracts codec, sample rate, channels, bit depth, buffer size, and frame duration
/// from the encoder config (or legacy fields), applying defaults and validation.
fn parse_stream_config(payload: &HandshakeRequest) -> Result<StreamConfig, String> {
    let codec_str = payload
        .encoder_config
        .as_ref()
        .map(|c| c.codec.as_str())
        .or(payload.codec.as_deref());

    let codec = resolve_codec(codec_str)?;

    let sample_rate = payload
        .encoder_config
        .as_ref()
        .and_then(|c| c.sample_rate)
        .unwrap_or(DEFAULT_SAMPLE_RATE);

    // A rate outside the list has no stream that can carry it, and zero would
    // divide the frame duration below.
    if !SUPPORTED_SAMPLE_RATES.contains(&sample_rate) {
        log::error!(
            "[WS] Invalid sample rate {}, must be one of {:?}",
            sample_rate,
            SUPPORTED_SAMPLE_RATES
        );
        return Err(format!(
            "Invalid sample rate: {}. Must be one of: {}.",
            sample_rate,
            SUPPORTED_SAMPLE_RATES
                .map(|rate| rate.to_string())
                .join(", ")
        ));
    }

    // Validate channels (1 or 2 only).
    // Multi-channel (>2) is not supported - crossfade utilities assume stereo or mono.
    let channels = match payload
        .encoder_config
        .as_ref()
        .and_then(|c| c.channels)
        .unwrap_or(2)
    {
        valid @ (1 | 2) => valid,
        other => {
            log::error!(
                "[WS] Invalid channels {}, must be 1 (mono) or 2 (stereo)",
                other
            );
            return Err(format!(
                "Invalid channels: {}. Must be 1 (mono) or 2 (stereo).",
                other
            ));
        }
    };

    let jitter_buffer_ms = payload
        .encoder_config
        .as_ref()
        .and_then(|c| c.jitter_buffer_ms)
        .unwrap_or(DEFAULT_JITTER_BUFFER_MS)
        .clamp(MIN_JITTER_BUFFER_MS, MAX_JITTER_BUFFER_MS);

    // Derive frame duration from frame_size_samples.
    // Using samples avoids floating-point rounding errors in the extension.
    // Formula: duration_ms = samples * 1000 / sample_rate
    let frame_duration_ms = payload
        .encoder_config
        .as_ref()
        .and_then(|c| c.frame_size_samples)
        .map(|samples| (samples as u64 * 1000 / sample_rate as u64) as u32)
        .unwrap_or(SILENCE_FRAME_DURATION_MS)
        .clamp(MIN_FRAME_DURATION_MS, MAX_FRAME_DURATION_MS);

    // Validate bit depth (16 or 24), defaulting to 16.
    // 24-bit is only supported for FLAC codec on Sonos S2 speakers.
    let bits_per_sample = match payload
        .encoder_config
        .as_ref()
        .and_then(|c| c.bits_per_sample)
        .unwrap_or(16)
    {
        24 if codec.facts().allows_24_bit => 24,
        24 => {
            log::warn!("{}", fallback_to_16_bit_warning(codec));
            16
        }
        16 => 16,
        other => {
            log::error!("[WS] Invalid bits_per_sample {}, must be 16 or 24", other);
            return Err(format!(
                "Invalid bits_per_sample: {}. Must be 16 or 24.",
                other
            ));
        }
    };

    Ok(StreamConfig {
        codec,
        audio_format: AudioFormat::new(sample_rate, channels as u16, bits_per_sample),
        jitter_buffer_ms,
        frame_duration_ms,
        low_delay: payload.encoder_config.as_ref().is_some_and(|c| c.low_delay),
    })
}

/// The warning logged when a handshake asks for 24-bit audio in a codec that
/// does not carry it ([`CodecFacts::allows_24_bit`] is false), and the stream
/// is made 16-bit instead.
///
/// [`CodecFacts::allows_24_bit`]: crate::stream::codec::CodecFacts::allows_24_bit
fn fallback_to_16_bit_warning(codec: AudioCodec) -> String {
    format!(
        "[WS] 24-bit audio requested with codec {:?}, but only FLAC carries 24-bit; \
         streaming 16-bit",
        codec
    )
}

/// Formats the bitrate a handshake declared for the stream-creation log line.
fn describe_bitrate(bitrate: Option<u32>) -> String {
    match bitrate {
        Some(0) => "lossless".to_string(),
        Some(kbps) => format!("{kbps}kbps"),
        None => "unstated".to_string(),
    }
}

/// Handles a HANDSHAKE message: creates a stream and returns ack or error.
fn handle_handshake(
    state: &AppState,
    conn: &ConnectionGuard,
    payload: HandshakeRequest,
) -> HandshakeResult {
    if payload.uses_legacy_codec() {
        log::warn!(
            "[WS] Handshake from {} ({}) used the legacy top-level `codec` field; \
             current clients send `encoderConfig`",
            conn.remote_addr(),
            conn.id()
        );
    }

    let config = match parse_stream_config(&payload) {
        Ok(c) => c,
        Err(e) => return HandshakeResult::Error(e),
    };

    let low_delay = config.low_delay && state.config.read().gives_low_delay();

    log::info!(
        "[WS] Creating stream: codec={:?}, format={:?}, bitrate={}, buffer={}ms, frame={}ms, \
         low delay asked={} given={}, conn={}, remote={}, clientId={}",
        config.codec,
        config.audio_format,
        describe_bitrate(payload.encoder_config.as_ref().and_then(|c| c.bitrate)),
        config.jitter_buffer_ms,
        config.frame_duration_ms,
        config.low_delay,
        low_delay,
        conn.id(),
        conn.remote_addr(),
        conn.state().client_id().unwrap_or("<none>")
    );

    match state.stream_coordinator.create_stream(
        config.codec,
        config.audio_format,
        config.jitter_buffer_ms,
        config.frame_duration_ms,
        low_delay,
    ) {
        Ok(id) => HandshakeResult::Success(id),
        Err(e) => HandshakeResult::Error(e.to_string()),
    }
}

/// Handles a METADATA_UPDATE message: updates stream metadata.
fn handle_metadata_update(state: &AppState, stream_id: &str, metadata: StreamMetadata) {
    log::info!(
        "[WS] METADATA_UPDATE for stream {stream_id}: {}",
        metadata.fields_for_log()
    );
    state
        .stream_coordinator
        .update_metadata(stream_id, metadata);
}

/// Handles binary audio data: pushes frame to stream buffer.
///
/// Returns `true` if this was the first frame (stream just became ready),
/// `false` otherwise.
fn handle_binary_data(state: &AppState, stream_id: &str, data: Bytes) -> bool {
    state
        .stream_coordinator
        .push_frame(stream_id, data)
        .unwrap_or(false)
}

/// Browser capture state grouped together — these always travel as a unit.
struct BrowserCaptureState {
    session: Option<crate::services::CaptureStreamSession>,
    error_rx: Option<tokio::sync::mpsc::Receiver<crate::capture::CaptureError>>,
}

impl BrowserCaptureState {
    fn new() -> Self {
        Self {
            session: None,
            error_rx: None,
        }
    }
}

/// Returns `true` if `peer` is the machine this companion runs on.
///
/// `local_ip` is the companion's own advertised address. Loopback is the
/// obvious case but not the only one: the companion binds `0.0.0.0` and the
/// desktop Server view prints `<local ip>:<port>` with a copy button, so a user
/// on that very machine may well have pasted the LAN address into the
/// extension. Treating that as remote would refuse browser capture to exactly
/// the desktop+Windows setup the feature exists for.
pub(super) fn is_companion_host(local_ip: &str, peer: IpAddr) -> bool {
    let peer = peer.to_canonical();
    is_loopback_ip(peer)
        || local_ip
            .parse::<IpAddr>()
            .is_ok_and(|local| local.to_canonical() == peer)
}

/// The source that records the browser the client named, and nothing else.
fn browser_source(
    factory: &dyn CaptureSourceFactory,
    browser_name: Option<&str>,
) -> Result<Arc<dyn AudioSource>, CaptureError> {
    factory.create_source(capturable_browser(browser_name)?)
}

/// Handles a START_BROWSER_CAPTURE message: starts capture and creates a stream.
///
/// Uses the `CaptureSourceFactory` from `AppState` to create a platform-specific
/// capture source. The capture thread pushes Float32 audio through the
/// `StreamSinkBridge`, which converts to PCM16 and calls `push_frame()`.
/// When the first frame arrives, `ready_notify` fires and we send `STREAM_READY`.
///
/// Restricted to clients on the companion's own machine (see
/// [`is_companion_host`]): the factory records the *companion host's* audio
/// output, so a client elsewhere asking for it would be recording someone
/// else's machine, not its own browser.
async fn handle_start_browser_capture(
    state: &AppState,
    conn: &ConnectionGuard,
    sender: &mut futures::stream::SplitSink<WebSocket, Message>,
    stream_guard: &mut Option<StreamGuard>,
    capture: &mut BrowserCaptureState,
    payload: StartBrowserCaptureRequest,
) {
    // Only a client running on this machine may capture this machine's audio.
    if !is_companion_host(&state.network.get_local_ip(), conn.remote_addr().ip()) {
        log::warn!(
            "[WS] Rejected START_BROWSER_CAPTURE from non-local client {} ({})",
            conn.remote_addr(),
            conn.id()
        );
        let msg = WsOutgoing::error(
            "Browser capture is only available to clients on the companion's machine",
        );
        if let Some(msg) = msg.to_message() {
            let _ = sender.send(msg).await;
        }
        return;
    }

    // Reject if already capturing
    if capture.session.is_some() {
        let msg = WsOutgoing::error("Browser capture already active on this connection");
        if let Some(msg) = msg.to_message() {
            let _ = sender.send(msg).await;
        }
        return;
    }

    // Check that a capture factory is available
    let factory = match &state.capture_factory {
        Some(f) if f.available() => f,
        _ => {
            let msg = WsOutgoing::error("Browser capture is not available on this platform");
            if let Some(msg) = msg.to_message() {
                let _ = sender.send(msg).await;
            }
            return;
        }
    };

    // From here on, a "Stop all casts" ends this cast too.
    let clears = state.stream_coordinator.clears();

    // Create capture source via factory
    let source = match browser_source(factory.as_ref(), payload.browser_name.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("[WS] Rejected START_BROWSER_CAPTURE: {e}");
            let msg = WsOutgoing::capture_refused(&e);
            if let Some(msg) = msg.to_message() {
                let _ = sender.send(msg).await;
            }
            return;
        }
    };

    // Parse stream config from encoder config (same validation as tab capture handshake)
    let stream_config = match parse_stream_config(&HandshakeRequest {
        codec: None,
        encoder_config: payload.encoder_config,
    }) {
        Ok(c) => c,
        Err(e) => {
            let msg = WsOutgoing::error(format!("Invalid encoder config: {}", e));
            if let Some(msg) = msg.to_message() {
                let _ = sender.send(msg).await;
            }
            return;
        }
    };

    let metadata = StreamMetadata {
        title: Some("Browser Audio".into()),
        source: payload.browser_name.clone(),
        ..Default::default()
    };

    // Only the buffering parameters and the low delay apply: the wire format
    // (PCM at the source's negotiated rate and channel count) is decided by
    // the source.
    //
    // Starting the source blocks until the platform has negotiated a format
    // (WASAPI activation and initialization can take seconds when an endpoint
    // misbehaves), so run it on the blocking pool rather than a runtime worker.
    let coordinator = Arc::clone(&state.stream_coordinator);
    let jitter_buffer_ms = stream_config.jitter_buffer_ms;
    let frame_duration_ms = stream_config.frame_duration_ms;
    let low_delay = stream_config.low_delay && state.config.read().gives_low_delay();
    let started = tokio::task::spawn_blocking(move || {
        coordinator
            .start_capture_stream(
                source,
                jitter_buffer_ms,
                frame_duration_ms,
                low_delay,
                Some(metadata),
            )
            .map_err(|e| e.to_string())
    })
    .await
    .unwrap_or_else(|e| Err(format!("Failed to start capture: {}", e)));

    match started {
        Ok(mut session) => {
            let stream_id = session.stream_id.clone();
            let ready = Arc::clone(&session.ready_notify);

            // Create stream guard for RAII cleanup
            let guard = StreamGuard::new(state, conn, stream_id.clone());

            // Checked only now that the stream is this connection's: a "Stop all
            // casts" that comes later finds the stream and closes the connection.
            if state.stream_coordinator.clears() != clears {
                log::info!("[WS] Browser capture stopped while it was starting");
                session.handle.stop_and_wait();
                drop(guard);
                if let Some(msg) = WsOutgoing::capture_stopped().to_message() {
                    let _ = sender.send(msg).await;
                }
                return;
            }

            // Before the client hears of the stream, and so before any speaker
            // plays it and the window shows it.
            if let Some(stream) = state.stream_coordinator.get_stream(&stream_id) {
                stream.mark_whole_browser();
            }

            // Send handshake ack with the stream ID
            let ack = WsOutgoing::HandshakeAck {
                payload: HandshakePayload {
                    stream_id: stream_id.clone(),
                },
            };
            if let Some(msg) = ack.to_message() {
                let _ = sender.send(msg).await;
            }

            *stream_guard = Some(guard);

            // Extract the error receiver for monitoring in the select loop
            capture.error_rx = session.handle.errors.take();
            capture.session = Some(session);

            // Wait for first audio frame (with timeout)
            let ready_result = tokio::time::timeout(Duration::from_secs(5), ready.notified()).await;

            if ready_result.is_ok() {
                if let Some(stream) = state.stream_coordinator.get_stream(&stream_id) {
                    let msg = WsOutgoing::StreamReady {
                        payload: StreamReadyPayload {
                            buffer_size: stream.buffer_len(),
                        },
                    };
                    if let Some(msg) = msg.to_message() {
                        let _ = sender.send(msg).await;
                    }
                }
            } else {
                log::warn!("[WS] Browser capture: timeout waiting for first audio frame");
                let msg =
                    WsOutgoing::error("Timeout waiting for audio from browser. Is audio playing?");
                if let Some(msg) = msg.to_message() {
                    let _ = sender.send(msg).await;
                }
            }
        }
        Err(e) => {
            let msg = WsOutgoing::error(e);
            if let Some(msg) = msg.to_message() {
                let _ = sender.send(msg).await;
            }
        }
    }
}

/// Handles a STOP_BROWSER_CAPTURE message: stops the capture, then removes
/// the stream with the same graceful speaker cleanup as a disconnect (SOAP
/// Stop, sync slave restoration, `PlaybackStopped`).
async fn handle_stop_browser_capture(
    state: &AppState,
    sender: &mut futures::stream::SplitSink<WebSocket, Message>,
    stream_guard: &mut Option<StreamGuard>,
    capture: &mut BrowserCaptureState,
) {
    if let Some(session) = capture.session.take() {
        log::info!(
            "[WS] Stopping browser capture for stream {}",
            session.stream_id
        );
        capture.error_rx = None;
        session.handle.stop_and_wait();
        if let Some(guard) = stream_guard.take() {
            state.speaker_monitor.stop_stream(guard.id()).await;
            state
                .stream_coordinator
                .remove_stream_async(guard.id())
                .await;
            guard.disarm();
        }
    } else {
        let msg = WsOutgoing::error("No active browser capture to stop");
        if let Some(msg) = msg.to_message() {
            let _ = sender.send(msg).await;
        }
    }
}

/// Handles a START_PLAYBACK message: starts playback on the requested speakers.
///
/// Runs on the control worker; returns the reply for the client.
async fn handle_start_playback(
    state: &AppState,
    stream_id: Option<String>,
    latency_monitoring: bool,
    payload: StartPlaybackRequest,
) -> WsOutgoing {
    log::info!(
        "[WS] START_PLAYBACK: metadata={:?}",
        payload
            .metadata
            .as_ref()
            .map(StreamMetadata::fields_for_log)
    );

    let Some(stream_id) = stream_id else {
        return WsOutgoing::PlaybackError {
            payload: PlaybackErrorPayload {
                message: "No active stream on this connection".into(),
                call_id: payload.call_id,
            },
        };
    };

    let speaker_ips = payload.get_speaker_ips();
    let names_rooms = payload
        .rooms
        .as_ref()
        .is_some_and(|rooms| !rooms.is_empty());

    if speaker_ips.is_empty() && !names_rooms {
        return WsOutgoing::PlaybackError {
            payload: PlaybackErrorPayload {
                message: "No speaker IPs provided".into(),
                call_id: payload.call_id,
            },
        };
    }

    // Update stream's stored metadata BEFORE starting playback
    // This ensures ICY metadata is available immediately,
    // not just when METADATA_UPDATE arrives later
    if let Some(ref metadata) = payload.metadata {
        state
            .stream_coordinator
            .update_metadata(&stream_id, metadata.clone());
    }

    let artwork_url = state.artwork_metadata_url();
    let rooms = payload.rooms.as_deref().filter(|rooms| !rooms.is_empty());
    let results = if let Some(rooms) = rooms {
        // One Sonos group of exactly these rooms; each room's start level is
        // set just before it plays or joins.
        let start_levels = payload.start_volume.as_ref().map(|request| StartLevels {
            volume: state.sonos.as_ref(),
            request,
        });
        state
            .stream_coordinator
            .start_rooms(
                RoomsRequest {
                    stream_id: &stream_id,
                    rooms,
                    room_ips: &speaker_ips,
                    metadata: payload.metadata.as_ref(),
                    artwork_url: &artwork_url,
                },
                start_levels,
            )
            .await
    } else {
        // Set each room's start level before anything is joined or played.
        if let Some(ref start_volume) = payload.start_volume {
            state
                .stream_coordinator
                .apply_start_volume(state.sonos.as_ref(), &stream_id, &speaker_ips, start_volume)
                .await;
        }

        // Start playback on all speakers (multi-group support)
        state
            .stream_coordinator
            .start_playback_multi(
                &speaker_ips,
                &stream_id,
                payload.metadata.as_ref(),
                &artwork_url,
                payload.sync_speakers,
            )
            .await
    };

    // Which speakers are polled is decided by who fetches the stream (see
    // `api/stream.rs`), and whether a plain cast is polled at all by the
    // speaker-monitor setting. Video sync needs the measurements sent to this
    // client at its own cadence whatever that setting says, so it asks for
    // them here; a speaker that never fetches (a grouped slave) is never
    // polled either way.
    if latency_monitoring {
        for result in &results {
            if result.success {
                state
                    .speaker_monitor
                    .start_video_sync(&stream_id, &result.speaker_ip)
                    .await;
            }
        }
    }

    // Reply with PLAYBACK_RESULTS carrying per-speaker outcomes
    WsOutgoing::PlaybackResults {
        payload: PlaybackResultsPayload {
            call_id: payload.call_id,
            results,
        },
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Upgrade Admission
// ─────────────────────────────────────────────────────────────────────────────

/// Origin schemes a browser gives an extension page, service worker or
/// offscreen document.
///
/// Chromium (Chrome, Edge, Brave, Opera) uses `chrome-extension`, Firefox
/// `moz-extension`, Safari `safari-web-extension`. Any id is accepted on
/// purpose: `apps/extension/manifest.json` carries no `key`, so every unpacked
/// developer build has a different id and pinning one would lock those users
/// out. Allowing the schemes still rejects every `http(s)://` page, which is
/// the attack this closes.
const EXTENSION_ORIGIN_SCHEMES: [&str; 3] =
    ["chrome-extension", "moz-extension", "safari-web-extension"];

/// Longest client id accepted from the query string.
const MAX_CLIENT_ID_LEN: usize = 64;

/// Decides whether a WebSocket upgrade may proceed.
///
/// WebSockets are exempt from the same-origin policy, so without this any page
/// the user visits could open `ws://127.0.0.1:<port>/ws` and drive their
/// speakers. The only legitimate client of `/ws` is the browser extension (the
/// desktop UI uses Tauri commands, Sonos uses the HTTP stream endpoints), so an
/// extension origin is required.
///
/// A missing `Origin` means a non-browser client (curl, native tooling, tests).
/// That is accepted only from loopback: a blanket bypass would hand the whole
/// endpoint to anything on the LAN, which is what the check exists to stop.
/// Extensions are unaffected by that rule even in the headless deployment,
/// where the extension reaches the companion across the LAN — the browser still
/// sends its `chrome-extension://…` origin on the upgrade.
///
/// This is worth exactly what the browser's word is worth: it stops web pages,
/// which cannot forge `Origin`. A native client can set any header it likes, so
/// this is not authentication — that needs the shared-secret work planned
/// separately.
fn check_upgrade_origin(origin: Option<&str>, peer: IpAddr) -> Result<(), &'static str> {
    match origin {
        Some(origin) => {
            let scheme = origin.split("://").next().unwrap_or_default();
            if EXTENSION_ORIGIN_SCHEMES
                .iter()
                .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
            {
                Ok(())
            } else {
                Err("origin is not a browser extension")
            }
        }
        None if is_loopback_ip(peer) => Ok(()),
        None => Err("no Origin header and the peer is not loopback"),
    }
}

/// Compares a presented token with the expected one in constant time.
///
/// A missing token, or one of another length, never matches. An empty
/// expected token matches nothing, so a host configured with one is closed
/// rather than open to a request that carries no secret. The length is not
/// secret (every launch's token has the same one), so only the bytes are
/// compared without an early exit.
pub(super) fn token_matches(expected: &str, presented: Option<&str>) -> bool {
    let Some(presented) = presented else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    let (expected, presented) = (expected.as_bytes(), presented.as_bytes());
    expected.len() == presented.len()
        && expected
            .iter()
            .zip(presented)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// The token of an `Authorization: Bearer <token>` header, if there is one.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

/// The token a request presents: its `Authorization: Bearer` header, or else
/// a `token=` pair in its query. The query is for the stream routes only,
/// where players such as VLC or curl cannot always set a header; `/ws` reads
/// the header alone, so its token stays out of logged URIs.
pub(super) fn presented_token<'a>(
    headers: &'a HeaderMap,
    query: Option<&'a str>,
) -> Option<&'a str> {
    bearer(headers).or_else(|| {
        query?
            .split('&')
            .find_map(|pair| pair.strip_prefix("token="))
    })
}

/// Admits a `/ws` upgrade on an embedded host, whose per-launch `token` is
/// set: the peer must be loopback (the app's own capture client) and present
/// the token as a bearer header. Any app on the phone can reach loopback, so
/// loopback alone proves nothing there.
fn admit_embedded_ws(
    token: &str,
    peer: IpAddr,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, &'static str)> {
    if !is_loopback_ip(peer) {
        return Err((StatusCode::FORBIDDEN, "not loopback"));
    }
    if !token_matches(token, bearer(headers)) {
        return Err((StatusCode::UNAUTHORIZED, "missing or wrong token"));
    }
    Ok(())
}

/// Trims an untrusted string to something safe to put in a log line.
///
/// Keeps printable ASCII only (no newlines to forge log records with) and caps
/// the length.
fn sanitize_label(value: &str, max_len: usize) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_graphic())
        .take(max_len)
        .collect()
}

/// Reads the optional `clientId` query parameter of the upgrade request.
///
/// A browser cannot set request headers on a WebSocket handshake, so the query
/// string is the only channel a client id can arrive on.
///
/// The value is a label, never a credential and never an ownership key: nothing
/// verifies it, so any client can present any value. It exists so a human
/// reading the logs of a companion serving several browsers can tell them
/// apart and follow one across its reconnects. Stream ownership is keyed on the
/// peer address instead — see [`crate::api::ws_connection::ConnectionState::owner_ip`].
fn client_id_from_query(query: Option<&str>) -> Option<String> {
    let raw = query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "clientId").then_some(value)
    })?;
    let sanitized = sanitize_label(raw, MAX_CLIENT_ID_LEN);
    (!sanitized.is_empty()).then_some(sanitized)
}

/// WebSocket upgrade handler.
///
/// Admits the upgrade (see [`admit_embedded_ws`] on an embedded host, then
/// [`check_upgrade_origin`]) before handing the socket
/// to [`handle_ws`], and logs the observed `Origin` on every accepted upgrade
/// so the real extension id can be read out of the logs later.
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    ConnectInfo(remote_addr): ConnectInfo<SocketAddr>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    // A present-but-unreadable Origin is a present Origin: it must fail the
    // check below, not fall through to the "no Origin" rule.
    let origin = headers
        .get(header::ORIGIN)
        .map(|value| value.to_str().unwrap_or("<invalid>"));

    if let Some(token) = &state.access_token {
        if let Err((status, reason)) = admit_embedded_ws(token, remote_addr.ip(), &headers) {
            log::warn!("[WS] Rejected upgrade from {remote_addr}: {reason}");
            return (status, reason).into_response();
        }
    }

    if let Err(reason) = check_upgrade_origin(origin, remote_addr.ip()) {
        log::warn!(
            "[WS] Rejected upgrade from {}: {} (origin: {})",
            remote_addr,
            reason,
            origin.map_or_else(|| "<none>".to_string(), |o| sanitize_label(o, 128))
        );
        return (
            StatusCode::FORBIDDEN,
            "WebSocket upgrades are limited to the browser extension",
        )
            .into_response();
    }

    let client_id = client_id_from_query(uri.query());
    log::info!(
        "[WS] Accepted upgrade from {} (origin: {}, clientId: {})",
        remote_addr,
        origin.map_or_else(|| "<none>".to_string(), |o| sanitize_label(o, 128)),
        client_id.as_deref().unwrap_or("<none>")
    );

    // Both limits: a frame is read whole before the message it belongs to is
    // measured.
    ws.max_message_size(WS_MAX_MESSAGE_BYTES)
        .max_frame_size(WS_MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| handle_ws(socket, state, remote_addr, client_id))
}

/// Main WebSocket connection handler.
async fn handle_ws(
    socket: WebSocket,
    state: AppState,
    remote_addr: SocketAddr,
    client_id: Option<String>,
) {
    let (mut sender, mut receiver) = socket.split();
    let mut stream_guard: Option<StreamGuard> = None;
    let mut capture = BrowserCaptureState::new();
    let mut broadcast_rx = state.event_bridge.subscribe();
    let mut last_activity = tokio::time::Instant::now();
    let mut latency_monitoring = false;
    let mut lag_resync = LagResync::default();

    // Register connection for tracking, identity and force-close capability
    let conn_guard = state.ws_manager.register(remote_addr, client_id);
    let cancel_token = conn_guard.cancel_token().clone();

    log::info!("[WS] New connection established: {}", conn_guard.id());

    // Speaker control commands run on a per-connection worker so that a slow
    // or unresponsive speaker (SOAP timeout x retries) never stalls audio
    // frame ingestion in the select loop below. Replies come back through
    // `reply_rx` and are forwarded to the client in command order.
    let (cmd_tx, cmd_rx) = mpsc::channel::<ControlCommand>(CONTROL_COMMAND_QUEUE_CAPACITY);
    let (reply_tx, mut reply_rx) = mpsc::channel::<WsOutgoing>(CONTROL_COMMAND_QUEUE_CAPACITY);
    // Cancelled when the connection goes away while it owns a stream (and by
    // a force-close, through the parent token): the worker then starts nothing
    // more, and the command in flight stops at its next safe point.
    let closing = cancel_token.child_token();
    let control_worker = tokio::spawn({
        let state = state.clone();
        let cancel = closing.clone();
        run_control_worker(cancel, cmd_rx, reply_tx, move |command| {
            let state = state.clone();
            async move { execute_control_command(&state, command).await }
        })
    });

    // Send initial state immediately on connect (before any handshake)
    // This allows clients to monitor speaker state without creating a stream
    if !send_initial_state(&mut sender, &state, &conn_guard).await {
        log::warn!("[WS] Failed to send initial state, client disconnected");
        return;
    }

    // Use interval instead of sleep to reduce timer allocations and prevent drift.
    // Delay mode skips missed ticks rather than bursting to catch up.
    let mut heartbeat_interval =
        tokio::time::interval(Duration::from_secs(WS_HEARTBEAT_CHECK_INTERVAL_SECS));
    heartbeat_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            // Handle force-close request
            _ = cancel_token.cancelled() => {
                log::info!("[WS] Connection force-closed: {}", conn_guard.id());
                break;
            }
            // Handle incoming messages from the client
            msg = receiver.next() => {
                last_activity = tokio::time::Instant::now();
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        let parsed = serde_json::from_str::<WsIncoming>(&text);
                        match parsed {
                            Ok(WsIncoming::Handshake { payload }) => {
                                match handle_handshake(&state, &conn_guard, payload) {
                                    HandshakeResult::Success(id) => {
                                        // Replacing a live stream drops its guard
                                        // (sync removal), so let any queued command
                                        // for that stream finish first.
                                        if stream_guard.is_some() {
                                            quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut sender).await;
                                            last_activity = tokio::time::Instant::now();
                                        }
                                        // Create guard immediately - cleanup happens on drop
                                        let guard =
                                            StreamGuard::new(&state, &conn_guard, id.clone());
                                        let ack = WsOutgoing::HandshakeAck {
                                            payload: HandshakePayload { stream_id: id },
                                        };
                                        stream_guard = Some(guard);
                                        if let Some(msg) = ack.to_message() {
                                            let _ = sender.send(msg).await;
                                        }
                                    }
                                    HandshakeResult::Error(e) => {
                                        let err = WsOutgoing::error(e);
                                        if let Some(msg) = err.to_message() {
                                            let _ = sender.send(msg).await;
                                        }
                                        break;
                                    }
                                }
                            }
                            Ok(WsIncoming::Heartbeat) => {
                                if let Some(msg) = WsOutgoing::HeartbeatAck.to_message() {
                                    let _ = sender.send(msg).await;
                                }
                            }
                            Ok(WsIncoming::MetadataUpdate { payload }) => {
                                if let Some(ref guard) = stream_guard {
                                    // Queued (not applied inline) so it stays ordered
                                    // against the metadata a queued START_PLAYBACK
                                    // carries. Dropping it on a full queue is silent:
                                    // the extension treats ERROR as a playback failure
                                    // and metadata updates are re-sent on every change.
                                    let _ = dispatch_control_command(
                                        &cmd_tx,
                                        ControlCommand::MetadataUpdate {
                                            stream_id: guard.id().to_string(),
                                            metadata: payload,
                                        },
                                    );
                                }
                            }
                            // Speaker control commands are queued for the control
                            // worker so SOAP latency never blocks frame ingestion.
                            Ok(WsIncoming::SetVolume { payload }) => {
                                if let Err(err) = dispatch_control_command(
                                    &cmd_tx,
                                    ControlCommand::SetVolume(payload),
                                ) {
                                    if let Some(msg) = err.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                            Ok(WsIncoming::SetMute { payload }) => {
                                if let Err(err) = dispatch_control_command(
                                    &cmd_tx,
                                    ControlCommand::SetMute(payload),
                                ) {
                                    if let Some(msg) = err.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                            Ok(WsIncoming::GetVolume { payload }) => {
                                if let Err(err) = dispatch_control_command(
                                    &cmd_tx,
                                    ControlCommand::GetVolume(payload),
                                ) {
                                    if let Some(msg) = err.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                            Ok(WsIncoming::GetMute { payload }) => {
                                if let Err(err) = dispatch_control_command(
                                    &cmd_tx,
                                    ControlCommand::GetMute(payload),
                                ) {
                                    if let Some(msg) = err.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                            Ok(WsIncoming::StartPlayback { payload }) => {
                                // Sticky: once enabled, stays for the connection lifetime
                                if payload.video_sync_enabled {
                                    latency_monitoring = true;
                                }
                                let stream_id = stream_guard.as_ref().map(|g| g.id().to_string());
                                if payload.uses_legacy_speaker_ip() {
                                    log::warn!(
                                        "[WS] START_PLAYBACK from {} ({}) for stream {} used the \
                                         legacy `speakerIp` field; current clients send `speakerIps`",
                                        conn_guard.remote_addr(),
                                        conn_guard.id(),
                                        stream_id.as_deref().unwrap_or("<none>")
                                    );
                                }
                                let command = ControlCommand::StartPlayback {
                                    stream_id,
                                    latency_monitoring,
                                    payload,
                                };
                                if let Err(err) = dispatch_control_command(&cmd_tx, command) {
                                    if let Some(msg) = err.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                            Ok(WsIncoming::StopPlaybackSpeaker { payload }) => {
                                if let Err(err) = dispatch_control_command(
                                    &cmd_tx,
                                    ControlCommand::StopPlaybackSpeaker(payload),
                                ) {
                                    if let Some(msg) = err.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                            Ok(WsIncoming::StartBrowserCapture { payload }) => {
                                // Replacing a live stream drops its guard, so drain
                                // any command still queued for that stream first.
                                // A duplicate request is rejected by the handler
                                // without touching the stream, so it skips the wait.
                                if stream_guard.is_some() && capture.session.is_none() {
                                    quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut sender).await;
                                    last_activity = tokio::time::Instant::now();
                                }
                                handle_start_browser_capture(
                                    &state,
                                    &conn_guard,
                                    &mut sender,
                                    &mut stream_guard,
                                    &mut capture,
                                    payload,
                                ).await;
                            }
                            Ok(WsIncoming::StopBrowserCapture) => {
                                // The handler removes the stream inline; a queued
                                // START_PLAYBACK must finish first so its speaker is
                                // registered and gets stopped by the removal.
                                if capture.session.is_some() {
                                    quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut sender).await;
                                    last_activity = tokio::time::Instant::now();
                                }
                                handle_stop_browser_capture(
                                    &state,
                                    &mut sender,
                                    &mut stream_guard,
                                    &mut capture,
                                ).await;
                            }
                            Err(_) => {} // Unknown message type, ignore
                        }
                    }
                    Some(Ok(Message::Binary(data))) => {
                        if let Some(ref guard) = stream_guard {
                            let is_first_frame = handle_binary_data(&state, guard.id(), data);

                            // Send STREAM_READY on first frame
                            if is_first_frame {
                                if let Some(stream) = state.stream_coordinator.get_stream(guard.id()) {
                                    let msg = WsOutgoing::StreamReady {
                                        payload: StreamReadyPayload {
                                            buffer_size: stream.buffer_len(),
                                        },
                                    };
                                    if let Some(msg) = msg.to_message() {
                                        let _ = sender.send(msg).await;
                                    }
                                }
                            }
                        }
                    }
                    Some(Err(e)) => {
                        log::info!("[WS] Connection {} failed: {e}", conn_guard.id());
                        break;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
            // Forward control command replies produced by the worker
            Some(reply) = reply_rx.recv() => {
                if let Some(msg) = reply.to_message() {
                    let _ = sender.send(msg).await;
                }
            }
            // Handle broadcasted events (GENA, etc.)
            received = broadcast_rx.recv() => {
                match received {
                    Ok(event) => {
                        // Each connection owns its copy of the event, so filtering and
                        // redaction here are per-client and cannot affect anyone else.
                        if let Some(seen) = event_for_connection(&state, &conn_guard, event) {
                            if sender.send(Message::Text(seen.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                    }
                    // This client fell behind and tokio dropped the events it
                    // missed. Swallowing that would leave its speaker list,
                    // group volumes and session view permanently wrong until it
                    // reconnected, so re-send the snapshot instead.
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        // A streaming socket discards INITIAL_STATE and every
                        // broadcast (the offscreen worker only reads replies), and
                        // it is the one most likely to be behind on TCP, so a
                        // snapshot there is bytes added to the backlog for nothing.
                        // The extension's control socket is the one that keeps
                        // state, and it gets the resync.
                        if stream_guard.is_some() {
                            continue;
                        }
                        if let Some(total) = lag_resync.on_lag(skipped, Instant::now()) {
                            if !resync_after_lag(&mut sender, &state, &conn_guard, total).await {
                                break;
                            }
                        }
                    }
                    // The bridge is gone (shutdown): no more events will ever
                    // arrive, so this connection has nothing left to serve.
                    Err(broadcast::error::RecvError::Closed) => {
                        log::info!(
                            "[WS] Event channel closed, ending connection {}",
                            conn_guard.id()
                        );
                        break;
                    }
                }
            }
            // Monitor browser capture errors (process exit, device disconnected, etc.)
            capture_err = async {
                match capture.error_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some(err) = capture_err {
                    log::warn!("[WS] Browser capture error: {}", err);
                    let reason = match &err {
                        crate::capture::CaptureError::ProcessExited => CaptureErrorReason::ProcessExited,
                        crate::capture::CaptureError::DeviceDisconnected => CaptureErrorReason::DeviceDisconnected,
                        _ => CaptureErrorReason::CaptureError,
                    };
                    if let Some(ref guard) = stream_guard {
                        let msg = WsOutgoing::BrowserCaptureError {
                            payload: BrowserCaptureErrorPayload {
                                stream_id: guard.id().to_string(),
                                error: err.to_string(),
                                reason,
                            },
                        };
                        if let Some(msg) = msg.to_message() {
                            let _ = sender.send(msg).await;
                        }
                    }
                    // Break to post-loop code for graceful async cleanup
                    // (speaker_monitor.stop_stream + remove_stream_async)
                    capture.error_rx = None;
                    if let Some(session) = capture.session.take() {
                        session.handle.stop_and_wait();
                    }
                    break;
                }
            }
            // Heartbeat timeout check
            _ = heartbeat_interval.tick() => {
                if last_activity.elapsed() > Duration::from_secs(WS_HEARTBEAT_TIMEOUT_SECS) {
                    log::warn!("[WS] Heartbeat timeout");
                    break;
                }
                // Release a resync that was rate-limited while the client was
                // lagging, so a continuously slow client still converges.
                if let Some(total) = lag_resync.take_due(Instant::now()) {
                    if !resync_after_lag(&mut sender, &state, &conn_guard, total).await {
                        break;
                    }
                }
            }
        }
    }

    // Stop accepting control commands.
    drop(cmd_tx);
    if cancel_token.is_cancelled() || stream_guard.is_some() || capture.session.is_some() {
        // Abandon whatever is still queued. Dropping `reply_rx` tells the worker
        // to stop picking up work, so a queued `START_PLAYBACK` cannot race the
        // stream removal below (it would leave a speaker playing a stream that
        // is already gone), and a force-close means stop, not finish the queue.
        // A command already in flight is never torn apart mid-SOAP, so the
        // stream cleanup below sees any speaker it just started; but nobody
        // waits for it any more, so it stops at its next safe point instead of
        // running out its retries (see `run_abandonable`): `closing` is
        // cancelled by the force-close or by `await_control_worker`. Its reply
        // is dropped because nobody is reading `reply_rx`.
        drop(reply_rx);
        if stream_guard.is_some() || capture.session.is_some() {
            // Only a stream removal needs the worker's speaker registrations to
            // be in place first. A force-closed control-only connection has
            // nothing to order against, so it drops the handle straight away
            // (detaching, not cancelling) instead of holding the task open.
            await_control_worker(&closing, control_worker).await;
        }
    } else {
        // Clean close of a connection that owns no stream: nothing below removes
        // a stream, so there is nothing for a queued command to race. Run the
        // queue out rather than discarding it — a queued `STOP_PLAYBACK_SPEAKER`
        // is a user action with no ack and no retry, and dropping it would leave
        // a speaker playing.
        drain_control_worker(reply_rx).await;
    }

    // Stop capture source if active (before stream removal)
    if let Some(session) = capture.session.take() {
        session.handle.stop_and_wait();
    }

    // Graceful cleanup: close the stream, then stop its speakers, then disarm the
    // guard so its drop does not remove the stream (and emit `Ended`) again.
    if let Some(guard) = stream_guard.take() {
        // Stop latency monitoring for this stream
        state.speaker_monitor.stop_stream(guard.id()).await;

        state
            .stream_coordinator
            .remove_stream_async(guard.id())
            .await;
        guard.disarm();
    }

    // StreamGuard and ConnectionGuard Drop impls handle any remaining cleanup
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::GroupRole;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn json(msg: &WsOutgoing) -> String {
        serde_json::to_string(msg).expect("serializable")
    }

    fn addr(value: &str) -> SocketAddr {
        value.parse().expect("valid socket address")
    }

    fn ip(value: &str) -> IpAddr {
        value.parse().expect("valid IP address")
    }

    fn session(stream_id: &str, speaker_ip: &str) -> PlaybackSession {
        PlaybackSession {
            stream_id: stream_id.to_string(),
            speaker_ip: speaker_ip.to_string(),
            stream_url: format!("http://192.168.1.2:49400/stream/{stream_id}/live.wav"),
            codec: AudioCodec::Pcm,
            role: GroupRole::Coordinator,
            coordinator_ip: None,
            coordinator_uuid: None,
            old_group: None,
        }
    }

    // ─────────────────────────────────────────────────────────────────────
    // Codec contract with the protocol package
    // ─────────────────────────────────────────────────────────────────────

    /// The codecs the extension can offer, written by the protocol package's
    /// tests from `IMPLEMENTED_CODECS`.
    const PROTOCOL_CODECS: &str = include_str!("../../../protocol/fixtures/codecs.json");

    /// The `ERROR` message as the protocol package's schema accepts it.
    const PROTOCOL_WS_ERROR: &str = include_str!("../../../protocol/fixtures/ws-error.json");

    fn handshake_for(codec: &str) -> HandshakeRequest {
        serde_json::from_value(serde_json::json!({ "encoderConfig": { "codec": codec } }))
            .expect("valid handshake")
    }

    #[test]
    fn resolve_codec_maps_every_accepted_name() {
        for (name, codec) in [
            (Some("pcm"), AudioCodec::Pcm),
            (Some("aac-lc"), AudioCodec::Aac),
            (Some("flac"), AudioCodec::Flac),
            // Names older clients sent.
            (Some("aac"), AudioCodec::Aac),
            (Some("wav"), AudioCodec::Pcm),
            (Some("mp3"), AudioCodec::Mp3),
            // A handshake with no codec at all is a legacy client.
            (None, AudioCodec::Pcm),
        ] {
            assert_eq!(resolve_codec(name), Ok(codec), "{name:?}");
        }
    }

    #[test]
    fn retired_he_aac_names_are_still_served_as_aac() {
        // The extension stopped offering both (the browser encodes AAC-LC for
        // every AAC profile), but one that has not updated still sends them.
        for name in ["he-aac", "he-aac-v2"] {
            assert_eq!(resolve_codec(Some(name)), Ok(AudioCodec::Aac), "{name}");
            assert!(
                !OFFERED_CODECS.contains(&name),
                "{name} is accepted but must not be listed as offered"
            );
            let config = match parse_stream_config(&handshake_for(name)) {
                Ok(config) => config,
                Err(error) => panic!("{name} must still start a stream: {error}"),
            };
            assert_eq!(config.codec, AudioCodec::Aac, "{name}");
        }
    }

    #[test]
    fn resolve_codec_refuses_a_name_it_has_no_stream_for() {
        for name in ["vorbis", "opus", "", "PCM", "aac-lc "] {
            let error = resolve_codec(Some(name)).expect_err(name);
            assert!(
                error.contains(&format!("\"{name}\"")),
                "the error must name the codec: {error}"
            );
        }
    }

    #[test]
    fn every_codec_the_protocol_offers_is_one_core_serves() {
        let offered: Vec<String> =
            serde_json::from_str(PROTOCOL_CODECS).expect("codecs.json is a list of names");
        assert!(!offered.is_empty());

        for name in &offered {
            assert!(
                resolve_codec(Some(name)).is_ok(),
                "the extension offers {name:?} but core has no stream for it"
            );
        }
        // The list core names in its refusal is the same list.
        assert_eq!(offered, OFFERED_CODECS);
    }

    #[test]
    fn a_handshake_naming_an_unknown_codec_is_refused_with_its_name() {
        let error = match parse_stream_config(&handshake_for("vorbis")) {
            Ok(_) => panic!("vorbis must not be served as another codec"),
            Err(error) => error,
        };
        assert!(error.contains("\"vorbis\""), "{error}");

        // The legacy top-level field is held to the same rule.
        let legacy: HandshakeRequest =
            serde_json::from_value(serde_json::json!({ "codec": "opus" })).unwrap();
        assert!(parse_stream_config(&legacy).is_err());
    }

    #[test]
    fn a_handshake_naming_no_codec_is_still_pcm() {
        let legacy: HandshakeRequest = serde_json::from_value(serde_json::json!({})).unwrap();
        let config =
            parse_stream_config(&legacy).expect("a handshake without a codec is a legacy client");
        assert_eq!(config.codec, AudioCodec::Pcm);
    }

    // ─────────────────────────────────────────────────────────────────────
    // Sample rate contract with the protocol package
    // ─────────────────────────────────────────────────────────────────────

    /// The rates the extension can declare, written by the protocol package's
    /// tests from `SUPPORTED_SAMPLE_RATES`.
    const PROTOCOL_SAMPLE_RATES: &str =
        include_str!("../../../protocol/fixtures/sample-rates.json");

    fn handshake_at(sample_rate: u32) -> HandshakeRequest {
        serde_json::from_value(serde_json::json!({
            "encoderConfig": { "codec": "pcm", "sampleRate": sample_rate, "frameSizeSamples": 960 }
        }))
        .expect("valid handshake")
    }

    fn refusal(request: &HandshakeRequest) -> String {
        match parse_stream_config(request) {
            Ok(_) => panic!("the handshake must be refused"),
            Err(error) => error,
        }
    }

    #[test]
    fn core_serves_exactly_the_sample_rates_the_protocol_declares() {
        let declared: Vec<u32> =
            serde_json::from_str(PROTOCOL_SAMPLE_RATES).expect("sample-rates.json is a list");
        assert!(!declared.is_empty());
        assert_eq!(declared, SUPPORTED_SAMPLE_RATES);
    }

    #[test]
    fn a_handshake_at_each_supported_sample_rate_is_accepted() {
        for rate in SUPPORTED_SAMPLE_RATES {
            let config = match parse_stream_config(&handshake_at(rate)) {
                Ok(config) => config,
                Err(error) => panic!("{rate} Hz must be accepted: {error}"),
            };
            assert_eq!(config.audio_format.sample_rate, rate);
        }
    }

    #[test]
    fn a_handshake_at_a_sample_rate_of_zero_is_refused_not_divided_by() {
        let error = refusal(&handshake_at(0));
        assert!(error.contains("Invalid sample rate: 0."), "{error}");
    }

    #[test]
    fn a_handshake_at_a_sample_rate_outside_the_list_is_refused() {
        let error = refusal(&handshake_at(12345));
        assert!(error.contains("Invalid sample rate: 12345."), "{error}");
        assert!(error.contains("48000, 44100"), "{error}");
    }

    #[test]
    fn a_handshake_stating_no_sample_rate_gets_the_default() {
        let config = match parse_stream_config(&handshake_for("pcm")) {
            Ok(config) => config,
            Err(error) => panic!("a handshake with no rate uses the default: {error}"),
        };
        assert_eq!(config.audio_format.sample_rate, DEFAULT_SAMPLE_RATE);
    }

    #[test]
    fn the_browser_capture_request_shape_parses_at_the_default_rate() {
        // START_BROWSER_CAPTURE wraps its encoder config in a handshake with no
        // top-level codec before parsing it.
        let request: StartBrowserCaptureRequest = serde_json::from_value(serde_json::json!({
            "browserName": "chrome.exe",
            "encoderConfig": { "codec": "aac-lc", "bitrate": 192, "sampleRate": 48000, "channels": 2 }
        }))
        .expect("valid capture request");
        let handshake = HandshakeRequest {
            codec: None,
            encoder_config: request.encoder_config,
        };
        assert!(!handshake.uses_legacy_codec());
        assert!(parse_stream_config(&handshake).is_ok());
    }

    // ─────────────────────────────────────────────────────────────────────
    // Cast limits and the handshake, as the protocol package states them
    // ─────────────────────────────────────────────────────────────────────

    /// The limits and defaults the extension works to, written by the protocol
    /// package's tests from the constants in `src/audio.ts`.
    const PROTOCOL_CAST_LIMITS: &str = include_str!("../../../protocol/fixtures/cast-limits.json");

    /// The handshake the extension sends, written by the protocol package's
    /// tests from `toWireEncoderConfig`.
    const PROTOCOL_HANDSHAKE: &str = include_str!("../../../protocol/fixtures/handshake.json");

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct CastLimits {
        smoothing_ms: Limit,
        frame_duration_ms: Limit,
        head_start_ms: Limit,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Limit {
        min: Option<u64>,
        max: u64,
        default: Option<u64>,
    }

    fn cast_limits() -> CastLimits {
        serde_json::from_str(PROTOCOL_CAST_LIMITS).expect("cast-limits.json has the three limits")
    }

    fn handshake_with_smoothing(jitter_buffer_ms: u64) -> HandshakeRequest {
        serde_json::from_value(serde_json::json!({
            "encoderConfig": { "codec": "pcm", "jitterBufferMs": jitter_buffer_ms }
        }))
        .expect("valid handshake")
    }

    fn stream_config(request: &HandshakeRequest) -> StreamConfig {
        match parse_stream_config(request) {
            Ok(config) => config,
            Err(error) => panic!("the handshake must be accepted: {error}"),
        }
    }

    #[test]
    fn core_enforces_the_smoothing_limits_the_protocol_declares() {
        let smoothing = cast_limits().smoothing_ms;
        assert_eq!(smoothing.min, Some(MIN_JITTER_BUFFER_MS));
        assert_eq!(smoothing.max, MAX_JITTER_BUFFER_MS);
        assert_eq!(smoothing.default, Some(DEFAULT_JITTER_BUFFER_MS));

        // And the handshake applies them: the default when none is stated,
        // either end unchanged, anything past an end brought back to it.
        // (The least is 0, smoothing off, so nothing can be stated below it.)
        let (min, max) = (MIN_JITTER_BUFFER_MS, MAX_JITTER_BUFFER_MS);
        assert_eq!(
            stream_config(&handshake_for("pcm")).jitter_buffer_ms,
            DEFAULT_JITTER_BUFFER_MS
        );
        for (stated, used) in [(min, min), (max, max), (max + 1, max)] {
            assert_eq!(
                stream_config(&handshake_with_smoothing(stated)).jitter_buffer_ms,
                used
            );
        }
    }

    #[test]
    fn core_takes_every_frame_duration_the_protocol_declares() {
        let frame = cast_limits().frame_duration_ms;
        let min = frame.min.expect("frameDurationMs has a min");
        // Core's bounds are wider, for the fixed frames of AAC and FLAC; the
        // extension's range for PCM must sit inside them or it would be clamped.
        assert!(u64::from(MIN_FRAME_DURATION_MS) <= min);
        assert!(frame.max <= u64::from(MAX_FRAME_DURATION_MS));
        assert_eq!(frame.default, Some(u64::from(SILENCE_FRAME_DURATION_MS)));

        // A handshake with no frame size gets the default, and each end of the
        // range, stated in samples at 48 kHz, comes through as it was sent.
        assert_eq!(
            stream_config(&handshake_for("pcm")).frame_duration_ms,
            SILENCE_FRAME_DURATION_MS
        );
        for duration_ms in [min, frame.max] {
            let request: HandshakeRequest = serde_json::from_value(serde_json::json!({
                "encoderConfig": { "codec": "pcm", "frameSizeSamples": duration_ms * 48 }
            }))
            .expect("valid handshake");
            assert_eq!(
                u64::from(stream_config(&request).frame_duration_ms),
                duration_ms
            );
        }
    }

    #[test]
    fn core_caps_the_head_start_where_the_protocol_declares() {
        let head_start = cast_limits().head_start_ms;
        assert_eq!(
            head_start.max,
            crate::protocol_constants::MAX_PCM_CONNECT_BURST_MS
        );
    }

    #[test]
    fn the_handshake_the_extension_sends_parses() {
        let message: serde_json::Value =
            serde_json::from_str(PROTOCOL_HANDSHAKE).expect("handshake.json is a message");
        assert_eq!(message["type"], "HANDSHAKE");
        let request: HandshakeRequest =
            serde_json::from_value(message["payload"].clone()).expect("valid handshake");

        assert!(!request.uses_legacy_codec());
        let config = stream_config(&request);
        assert_eq!(config.codec, AudioCodec::Pcm);
        assert_eq!(config.audio_format.sample_rate, 48000);
        assert_eq!(config.jitter_buffer_ms, 300);
        assert_eq!(config.frame_duration_ms, 20);
        assert!(config.low_delay);
        // A client that does not ask leaves the field out.
        assert!(!stream_config(&handshake_for("pcm")).low_delay);
    }

    #[test]
    fn a_handshake_from_an_older_extension_parses_to_the_same_stream() {
        // Extensions before the wire config sent `frameDurationMs` and
        // `latencyMode` as well. Core reads neither, whatever they say.
        let mut message: serde_json::Value =
            serde_json::from_str(PROTOCOL_HANDSHAKE).expect("handshake.json is a message");
        let current: HandshakeRequest =
            serde_json::from_value(message["payload"].clone()).expect("valid handshake");
        let encoder_config = message["payload"]["encoderConfig"]
            .as_object_mut()
            .expect("encoderConfig is an object");
        encoder_config.insert("frameDurationMs".into(), 40.into());
        encoder_config.insert("latencyMode".into(), "realtime".into());
        let older: HandshakeRequest =
            serde_json::from_value(message["payload"].clone()).expect("extra fields are ignored");

        let (current, older) = (stream_config(&current), stream_config(&older));
        assert_eq!(older.codec, current.codec);
        assert_eq!(
            older.audio_format.sample_rate,
            current.audio_format.sample_rate
        );
        assert_eq!(older.audio_format.channels, current.audio_format.channels);
        assert_eq!(
            older.audio_format.bits_per_sample,
            current.audio_format.bits_per_sample
        );
        assert_eq!(older.jitter_buffer_ms, current.jitter_buffer_ms);
        assert_eq!(older.frame_duration_ms, current.frame_duration_ms);
    }

    // ─────────────────────────────────────────────────────────────────────
    // Legacy fields: still read, and reported when they are
    // ─────────────────────────────────────────────────────────────────────

    #[test]
    fn a_legacy_top_level_codec_still_parses_and_is_reported() {
        let legacy: HandshakeRequest =
            serde_json::from_value(serde_json::json!({ "codec": "aac" })).unwrap();
        assert!(legacy.uses_legacy_codec());
        let config = match parse_stream_config(&legacy) {
            Ok(config) => config,
            Err(error) => panic!("the legacy codec field must still parse: {error}"),
        };
        assert_eq!(config.codec, AudioCodec::Aac);
        assert_eq!(config.audio_format.sample_rate, DEFAULT_SAMPLE_RATE);
    }

    #[test]
    fn a_handshake_with_an_encoder_config_is_not_reported_as_legacy() {
        assert!(!handshake_for("pcm").uses_legacy_codec());
        // The encoder config wins, so a stray top-level codec is never read.
        let both: HandshakeRequest = serde_json::from_value(serde_json::json!({
            "codec": "aac",
            "encoderConfig": { "codec": "flac" }
        }))
        .unwrap();
        assert!(!both.uses_legacy_codec());
        // Nor is a handshake that names no codec at all.
        let bare: HandshakeRequest = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(!bare.uses_legacy_codec());
    }

    #[test]
    fn a_legacy_single_speaker_ip_still_resolves_and_is_reported() {
        let legacy: StartPlaybackRequest =
            serde_json::from_value(serde_json::json!({ "speakerIp": "192.168.1.31" })).unwrap();
        assert!(legacy.uses_legacy_speaker_ip());
        assert_eq!(legacy.get_speaker_ips(), ["192.168.1.31"]);

        let current: StartPlaybackRequest = serde_json::from_value(serde_json::json!({
            "speakerIps": ["192.168.1.31", "192.168.1.32"],
            "speakerIp": "192.168.1.99"
        }))
        .unwrap();
        assert!(!current.uses_legacy_speaker_ip());
        assert_eq!(current.get_speaker_ips(), ["192.168.1.31", "192.168.1.32"]);
    }

    /// Records what it is asked to capture, and finds no browser running.
    #[derive(Default)]
    struct NoneRunning(parking_lot::Mutex<Vec<&'static str>>);

    impl CaptureSourceFactory for NoneRunning {
        fn available(&self) -> bool {
            true
        }

        fn create_source(
            &self,
            browser: &'static str,
        ) -> Result<Arc<dyn AudioSource>, CaptureError> {
            self.0.lock().push(browser);
            Err(CaptureError::BrowserNotRunning(browser))
        }
    }

    /// The code of the refusal of a capture of `name`, and what the factory was asked for.
    fn capture_refusal(name: Option<&str>) -> (serde_json::Value, Vec<&'static str>) {
        let factory = NoneRunning::default();
        let error = browser_source(&factory, name).err().expect("a refusal");
        let sent = serde_json::to_value(WsOutgoing::capture_refused(&error)).expect("json");
        assert_eq!(sent["type"], "ERROR");
        assert_eq!(sent["payload"]["message"], error.to_string());
        let asked = factory.0.lock().clone();
        (sent["payload"]["code"].clone(), asked)
    }

    #[test]
    fn a_capture_of_anything_but_a_supported_browser_is_refused_unasked() {
        for name in [Some("spotify.exe"), None] {
            assert_eq!(capture_refusal(name), (serde_json::Value::Null, vec![]));
        }
    }

    #[test]
    fn a_browser_that_is_not_running_is_refused_and_no_other_is_tried() {
        assert_eq!(
            capture_refusal(Some("Brave.exe")),
            (BROWSER_NOT_RUNNING.into(), vec!["brave.exe"])
        );
    }

    #[test]
    fn the_protocol_start_playback_fixture_carries_its_start_volume() {
        // packages/protocol parses the same file, so the two sides agree on
        // the start-volume field.
        const PROTOCOL_START_PLAYBACK: &str =
            include_str!("../../../protocol/fixtures/start-playback.json");
        let message: serde_json::Value =
            serde_json::from_str(PROTOCOL_START_PLAYBACK).expect("start-playback.json is JSON");
        assert_eq!(message["type"], "START_PLAYBACK");
        let request: StartPlaybackRequest =
            serde_json::from_value(message["payload"].clone()).expect("valid START_PLAYBACK");

        assert_eq!(request.get_speaker_ips(), ["192.168.1.10", "192.168.1.11"]);
        assert_eq!(
            request.rooms.as_deref(),
            Some(
                &[
                    "RINCON_000E58A0B1C2D01400".to_string(),
                    "RINCON_000E58A0B1C3D01400".to_string()
                ][..]
            )
        );
        assert_eq!(request.call_id.as_deref(), Some("4f1c2a:2"));
        let start = request.start_volume.expect("a start volume");
        assert_eq!(start.limit, Some(30));
        assert_eq!(start.rooms.get("RINCON_000E58A0B1C2D01400"), Some(&45));
    }

    #[test]
    fn the_protocol_legacy_start_playback_fixture_still_parses() {
        // packages/protocol parses the same file: the request an older
        // extension sends, with no rooms and the sync flag on.
        const LEGACY: &str = include_str!("../../../protocol/fixtures/start-playback-legacy.json");
        let message: serde_json::Value =
            serde_json::from_str(LEGACY).expect("start-playback-legacy.json is JSON");
        let request: StartPlaybackRequest =
            serde_json::from_value(message["payload"].clone()).expect("valid START_PLAYBACK");

        assert_eq!(request.get_speaker_ips(), ["192.168.1.10", "192.168.1.11"]);
        assert!(request.sync_speakers);
        assert!(request.rooms.is_none());
        assert!(request.call_id.is_none());
        assert!(request.start_volume.is_none());
    }

    #[test]
    fn a_start_playback_without_a_start_volume_touches_no_volume() {
        // Older extensions and the resume path send none.
        let request: StartPlaybackRequest =
            serde_json::from_value(serde_json::json!({ "speakerIps": ["192.168.1.10"] })).unwrap();
        assert!(request.start_volume.is_none());
    }

    #[test]
    fn the_16_bit_fallback_warning_names_flac_as_the_only_24_bit_codec() {
        // The warning says only FLAC carries 24-bit. If another codec ever
        // accepts 24-bit samples, this fails so the wording is changed with it.
        for codec in [
            AudioCodec::Pcm,
            AudioCodec::Aac,
            AudioCodec::Mp3,
            AudioCodec::Flac,
        ] {
            assert_eq!(
                codec.facts().allows_24_bit,
                codec == AudioCodec::Flac,
                "{codec:?}: the 16-bit fallback warning says only FLAC carries 24-bit"
            );
        }
        let warning = fallback_to_16_bit_warning(AudioCodec::Pcm);
        assert_eq!(
            warning,
            "[WS] 24-bit audio requested with codec Pcm, but only FLAC carries 24-bit; \
             streaming 16-bit"
        );
    }

    #[test]
    fn the_declared_bitrate_is_described_for_the_log() {
        assert_eq!(describe_bitrate(Some(192)), "192kbps");
        assert_eq!(describe_bitrate(Some(0)), "lossless");
        assert_eq!(describe_bitrate(None), "unstated");
    }

    /// The `PLAYBACK_RESULTS` message as the protocol package's schema accepts it.
    const PROTOCOL_PLAYBACK_RESULTS: &str =
        include_str!("../../../protocol/fixtures/playback-results.json");

    #[test]
    fn playback_results_echo_the_call_id_as_the_protocol_reads_it() {
        let expected: serde_json::Value =
            serde_json::from_str(PROTOCOL_PLAYBACK_RESULTS).expect("playback-results.json is JSON");
        let results = vec![
            crate::services::PlaybackResult {
                speaker_ip: "192.168.1.10".to_string(),
                success: true,
                stream_url: Some("http://192.168.1.2:49400/stream/4f1c2a/live".to_string()),
                error: None,
            },
            crate::services::PlaybackResult {
                speaker_ip: "192.168.1.11".to_string(),
                success: false,
                stream_url: None,
                error: Some("Failed to join group: timed out".to_string()),
            },
        ];
        let reply = WsOutgoing::PlaybackResults {
            payload: PlaybackResultsPayload {
                call_id: Some("4f1c2a:2".to_string()),
                results,
            },
        };

        let sent: serde_json::Value = serde_json::from_str(&json(&reply)).unwrap();

        assert_eq!(sent, expected);
    }

    /// Proves: a START_PLAYBACK with `rooms` and a `callId`, handled as the
    /// control worker does against the fake household, casts the rooms as
    /// one Sonos group and echoes the call id; a refused one echoes it too.
    #[tokio::test]
    async fn start_playback_with_rooms_regroups_and_echoes_the_call_id() {
        use crate::testing::harness::{within, TestSystem};

        within("ws start playback", async {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Patio", "Office"])
                .groups(&[&["Kitchen", "Patio"]])
                .build()
                .await;
            let stream = sys.new_stream();
            let payload: StartPlaybackRequest = serde_json::from_value(serde_json::json!({
                "speakerIps": [sys.ip("Office"), sys.ip("Patio")],
                "rooms": [sys.uuid("Office"), sys.uuid("Patio")],
                "callId": format!("{stream}:1"),
                "startVolume": { "limit": 30 }
            }))
            .unwrap();

            let reply =
                handle_start_playback(&sys.app_state, Some(stream.clone()), false, payload).await;

            let WsOutgoing::PlaybackResults { payload } = reply else {
                panic!("expected PLAYBACK_RESULTS");
            };
            assert_eq!(payload.call_id, Some(format!("{stream}:1")));
            assert!(
                payload.results.iter().all(|r| r.success),
                "{:?}",
                payload.results
            );
            assert_eq!(sys.fake.coordinator_name_of("Patio"), "Office");
            assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Kitchen");

            let refused: StartPlaybackRequest =
                serde_json::from_value(serde_json::json!({ "callId": "x:2" })).unwrap();
            let reply = handle_start_playback(&sys.app_state, Some(stream), false, refused).await;
            let WsOutgoing::PlaybackError { payload } = reply else {
                panic!("expected PLAYBACK_ERROR");
            };
            assert_eq!(payload.call_id.as_deref(), Some("x:2"));
        })
        .await;
    }

    /// Proves: a released build's log says that a title, an artist and a site
    /// came with a cast and with its next track, and that another source took
    /// the room over, and names none of them.
    #[tokio::test]
    async fn the_released_log_does_not_name_what_is_cast() {
        use crate::sonos::types::TransportState;
        use crate::testing::harness::{within, TestSystem};
        use crate::testing::released_log::ReleasedLog;

        let log = ReleasedLog::record();
        within("a cast, its next track and a takeover", async {
            let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
            let kitchen = sys.ip("Kitchen");
            let stream = sys.new_stream();
            let payload: StartPlaybackRequest = serde_json::from_value(serde_json::json!({
                "speakerIps": [kitchen],
                "metadata": {
                    "title": "Quillfeather One",
                    "artist": "Quillfeather Band",
                    "source": "Quillfeather FM"
                }
            }))
            .unwrap();
            let reply =
                handle_start_playback(&sys.app_state, Some(stream.clone()), false, payload).await;
            assert!(matches!(reply, WsOutgoing::PlaybackResults { .. }));

            let next = serde_json::json!({ "title": "Quillfeather Two" });
            handle_metadata_update(
                &sys.app_state,
                &stream,
                serde_json::from_value(next).unwrap(),
            );

            sys.fake
                .notify_av_transport(
                    &kitchen,
                    TransportState::Playing,
                    "x-sonosapi-stream:quillfeather?sid=254",
                )
                .await;
            sys.events
                .wait_for_sonos(|event| matches!(event, SonosEvent::SourceChanged { .. }))
                .await;

            let named = log.lines_with("quillfeather");
            assert!(named.is_empty(), "{named:#?}");
            let update = format!("{stream}: title=yes, artist=no, source=no");
            for said in [
                "metadata=Some(\"title=yes, artist=yes, source=yes\")",
                update.as_str(),
                "current=x-sonosapi-stream:…",
            ] {
                assert!(!log.lines_with(said).is_empty(), "nothing says {said:?}");
            }
        })
        .await;
    }

    /// Proves: an older extension's synced START_PLAYBACK, which names group
    /// coordinators and no rooms, regroups their whole groups through the
    /// handler but answers only for the speakers it named; removing the named
    /// coordinator leaves the room grouped with it in its group.
    #[tokio::test]
    async fn an_older_synced_start_answers_only_for_the_speakers_it_named() {
        use crate::testing::harness::{within, TestSystem};

        within("ws legacy start", async {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office", "Den"])
                .groups(&[&["Office", "Den"]])
                .build()
                .await;
            let stream = sys.new_stream();
            let payload: StartPlaybackRequest = serde_json::from_value(serde_json::json!({
                "speakerIps": [sys.ip("Kitchen"), sys.ip("Office")],
                "syncSpeakers": true
            }))
            .unwrap();

            let reply =
                handle_start_playback(&sys.app_state, Some(stream.clone()), false, payload).await;

            let WsOutgoing::PlaybackResults { payload } = reply else {
                panic!("expected PLAYBACK_RESULTS");
            };
            assert_eq!(payload.call_id, None);
            let mut answered: Vec<String> = payload
                .results
                .iter()
                .map(|r| r.speaker_ip.clone())
                .collect();
            answered.sort();
            let mut named = vec![sys.ip("Kitchen"), sys.ip("Office")];
            named.sort();
            assert_eq!(answered, named);
            assert!(payload.results.iter().all(|r| r.success));
            assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Office");
            assert_eq!(sys.fake.coordinator_name_of("Den"), "Office");

            sys.coordinator()
                .stop_playback_speaker(&stream, &sys.ip("Office"), None)
                .await;
            assert_eq!(sys.fake.coordinator_name_of("Den"), "Office");
            assert!(sys.session(&stream, "Den").is_none());
            assert!(sys.session(&stream, "Kitchen").is_some());
        })
        .await;
    }

    #[test]
    fn replies_to_a_request_without_a_call_id_carry_none() {
        let reply = WsOutgoing::PlaybackResults {
            payload: PlaybackResultsPayload {
                call_id: None,
                results: Vec::new(),
            },
        };
        let sent: serde_json::Value = serde_json::from_str(&json(&reply)).unwrap();
        assert!(sent["payload"].get("callId").is_none(), "{sent}");

        let error = WsOutgoing::PlaybackError {
            payload: PlaybackErrorPayload {
                message: "No speaker IPs provided".into(),
                call_id: Some("abc:1".into()),
            },
        };
        let sent: serde_json::Value = serde_json::from_str(&json(&error)).unwrap();
        assert_eq!(sent["type"], "PLAYBACK_ERROR");
        assert_eq!(sent["payload"]["callId"], "abc:1");
    }

    #[test]
    fn error_messages_carry_their_text_in_the_payload() {
        let expected: serde_json::Value =
            serde_json::from_str(PROTOCOL_WS_ERROR).expect("ws-error.json is JSON");
        let message = expected["payload"]["message"]
            .as_str()
            .expect("the fixture has payload.message");

        let sent: serde_json::Value =
            serde_json::from_str(&json(&WsOutgoing::error(message))).unwrap();

        assert_eq!(sent, expected);
    }

    // ─────────────────────────────────────────────────────────────────────
    // Upgrade admission
    // ─────────────────────────────────────────────────────────────────────

    #[test]
    fn extension_origins_are_accepted_from_any_peer() {
        // The headless deployment has the extension connecting across the LAN;
        // the browser still stamps the extension origin on the upgrade.
        for origin in [
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop",
            "moz-extension://9f0c1b7e-0000-4000-8000-000000000000",
            "safari-web-extension://ABCDEF01-2345-6789-ABCD-EF0123456789",
            "Chrome-Extension://abcdefghijklmnopabcdefghijklmnop",
        ] {
            assert!(
                check_upgrade_origin(Some(origin), ip("192.168.1.50")).is_ok(),
                "{origin} must be allowed"
            );
        }
    }

    #[test]
    fn web_page_origins_are_rejected_even_from_loopback() {
        // This is the whole attack: a page the user visits opening
        // ws://127.0.0.1:<port>/ws and driving their speakers.
        for origin in [
            "https://evil.example",
            "http://localhost:3000",
            "file://",
            "null",
            "",
        ] {
            assert!(
                check_upgrade_origin(Some(origin), ip("127.0.0.1")).is_err(),
                "{origin} must be rejected"
            );
        }
    }

    #[test]
    fn a_missing_origin_is_accepted_only_from_loopback() {
        // Non-browser clients (curl, native tooling, tests) send no Origin.
        assert!(check_upgrade_origin(None, ip("127.0.0.1")).is_ok());
        assert!(check_upgrade_origin(None, ip("::1")).is_ok());
        assert!(check_upgrade_origin(None, ip("::ffff:127.0.0.1")).is_ok());
        // ...but a missing Origin must never be a bypass from the network.
        assert!(check_upgrade_origin(None, ip("192.168.1.50")).is_err());
        assert!(check_upgrade_origin(None, ip("fe80::1")).is_err());
    }

    mod embedded_access {
        use super::*;
        use axum::http::HeaderValue;

        const TOKEN: &str = "0123456789abcdef";

        fn with_auth(value: &str) -> HeaderMap {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::AUTHORIZATION,
                HeaderValue::from_str(value).expect("header value"),
            );
            headers
        }

        #[test]
        fn only_the_exact_token_matches() {
            assert!(token_matches(TOKEN, Some(TOKEN)));
            assert!(!token_matches(TOKEN, Some("0123456789abcdeF")), "wrong");
            assert!(!token_matches(TOKEN, None), "missing");
            assert!(!token_matches(TOKEN, Some("0123456789abcde")), "shorter");
            assert!(!token_matches(TOKEN, Some("0123456789abcdef0")), "longer");
            assert!(!token_matches(TOKEN, Some("")), "empty");
            assert!(!token_matches("", Some("")), "an empty expected token");
            assert!(
                !token_matches("", None),
                "an empty expected token, none presented"
            );
        }

        #[test]
        fn the_token_is_read_from_the_bearer_header_then_the_query() {
            let empty = HeaderMap::new();
            let bearer = with_auth("Bearer abc");
            assert_eq!(presented_token(&bearer, None), Some("abc"));
            assert_eq!(presented_token(&bearer, Some("token=xyz")), Some("abc"));
            assert_eq!(presented_token(&empty, Some("token=xyz")), Some("xyz"));
            assert_eq!(presented_token(&empty, Some("a=1&token=xyz")), Some("xyz"));
            assert_eq!(presented_token(&empty, Some("tokenx=xyz")), None);
            assert_eq!(presented_token(&empty, Some("xtoken=xyz")), None);
            assert_eq!(presented_token(&empty, None), None);
            assert_eq!(presented_token(&with_auth("Basic abc"), None), None);
        }

        #[test]
        fn an_embedded_upgrade_needs_loopback_and_the_bearer_token() {
            let good = with_auth(&format!("Bearer {TOKEN}"));
            assert!(admit_embedded_ws(TOKEN, ip("127.0.0.1"), &good).is_ok());
            assert!(admit_embedded_ws(TOKEN, ip("::ffff:127.0.0.1"), &good).is_ok());
            assert_eq!(
                admit_embedded_ws(TOKEN, ip("127.0.0.1"), &HeaderMap::new()),
                Err((StatusCode::UNAUTHORIZED, "missing or wrong token"))
            );
            assert_eq!(
                admit_embedded_ws(TOKEN, ip("127.0.0.1"), &with_auth("Bearer nope")),
                Err((StatusCode::UNAUTHORIZED, "missing or wrong token"))
            );
            assert_eq!(
                admit_embedded_ws(TOKEN, ip("192.168.1.5"), &good),
                Err((StatusCode::FORBIDDEN, "not loopback"))
            );
        }
    }

    #[test]
    fn client_id_is_read_from_the_query_string_and_sanitized() {
        assert_eq!(
            client_id_from_query(Some("clientId=ext-abc123")),
            Some("ext-abc123".to_string())
        );
        assert_eq!(
            client_id_from_query(Some("other=1&clientId=ext-abc&x=2")),
            Some("ext-abc".to_string())
        );
        assert_eq!(client_id_from_query(None), None);
        assert_eq!(client_id_from_query(Some("clientid=ext-abc")), None);
        assert_eq!(client_id_from_query(Some("clientId=")), None);

        // Log-injection and unbounded values are trimmed away.
        assert_eq!(
            client_id_from_query(Some("clientId=ext\n[WS] forged line")),
            Some("ext[WS]forgedline".to_string())
        );
        assert_eq!(
            client_id_from_query(Some(&format!("clientId={}", "a".repeat(200))))
                .expect("id")
                .len(),
            MAX_CLIENT_ID_LEN
        );
    }

    // ─────────────────────────────────────────────────────────────────────
    // INITIAL_STATE session disclosure
    // ─────────────────────────────────────────────────────────────────────

    #[test]
    fn another_clients_session_never_carries_its_stream_id_or_url() {
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);

        let live = session("11111111-2222-4333-8444-555555555555", "192.168.1.31");
        owner.claim_stream(&live.stream_id);

        let seen = session_for_connection(&stranger, &live);
        let text = seen.to_string();
        assert!(
            !text.contains(&live.stream_id),
            "redacted session leaked the stream id: {text}"
        );
        assert!(
            !text.contains("live.wav"),
            "redacted session leaked the stream URL: {text}"
        );

        // Still enough to render "this speaker is in use by another client",
        // and still parseable by the extension's PlaybackSessionSchema.
        assert_eq!(seen["speakerIp"], "192.168.1.31");
        assert_eq!(seen["redacted"], true);
        assert!(seen["streamId"].as_str().is_some_and(|id| !id.is_empty()));
        assert_eq!(seen["streamUrl"], "");
    }

    /// The name of an app says what someone listens to.
    #[test]
    fn an_app_is_named_only_on_its_own_computer() {
        const HOST: &str = "192.168.1.5";
        let manager = Arc::new(WsConnectionManager::new());
        let here = manager.register(addr("127.0.0.1:5001"), None);
        let here_by_lan = manager.register(addr("192.168.1.5:5002"), None);
        let elsewhere = manager.register(addr("192.168.1.20:5003"), None);

        manager.claim_for_this_app("app-cast");
        assert!(may_name_app(&here, HOST, "app-cast"));
        assert!(may_name_app(&here_by_lan, HOST, "app-cast"));
        assert!(!may_name_app(&elsewhere, HOST, "app-cast"));

        // Another browser's cast is not an app's, wherever it is asked from.
        elsewhere.claim_stream("tab-cast");
        assert!(!may_name_app(&here, HOST, "tab-cast"));
        assert!(!may_name_app(&here, HOST, "no such stream"));
    }

    #[tokio::test]
    async fn an_app_cast_tells_its_name_only_to_this_computer() {
        use crate::app_cast::{AppCastRequest, CastRoom};
        use crate::testing::fake_desk::FakeDesk;
        use crate::testing::harness::TestSystem;

        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let state = &sys.app_state;
        let here = state.ws_manager.register(addr("127.0.0.1:5001"), None);
        let elsewhere = state.ws_manager.register(addr("192.0.2.20:5002"), None);
        let mut events = sys.services.broadcast_tx.subscribe();

        let casts = FakeDesk::new(&sys.fake, &["Spotify"]).app_casts(&sys);
        casts.list().await.expect("a list");
        let request = AppCastRequest {
            app_id: "Spotify:1".into(),
            rooms: vec![CastRoom {
                uuid: sys.uuid("Kitchen"),
                ip: sys.ip("Kitchen"),
            }],
            start_volume: None,
            artwork_url: sys.artwork_url(),
            low_delay: false,
        };
        casts.start(request).await.expect("a cast");

        let started = loop {
            let event = events.recv().await.expect("the start");
            if let BroadcastEvent::Stream(StreamEvent::PlaybackStarted { stream_id, .. }) = &event {
                break (stream_id.clone(), event);
            }
        };
        let seen = |conn: &ConnectionGuard| {
            let event = event_for_connection(state, conn, started.1.clone()).expect("visible");
            let Some(Message::Text(snapshot)) = build_initial_state(state, conn) else {
                panic!("no snapshot");
            };
            // Neither gets the id that plays the stream.
            assert!(!event.to_string().contains(&started.0));
            assert!(!snapshot.contains(&started.0));
            (event, snapshot.to_string())
        };
        let (event, snapshot) = seen(&here);
        assert_eq!(event["app"], "Spotify");
        assert!(snapshot.contains(r#""app":"Spotify""#), "{snapshot}");
        let (event, snapshot) = seen(&elsewhere);
        assert!(!event.to_string().contains("Spotify"), "{event}");
        assert!(!snapshot.contains("Spotify"), "{snapshot}");
    }

    #[test]
    fn a_client_still_sees_its_own_session_in_full() {
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);

        let live = session("11111111-2222-4333-8444-555555555555", "192.168.1.31");
        owner.claim_stream(&live.stream_id);

        let seen = session_for_connection(&owner, &live);
        assert_eq!(seen["streamId"], live.stream_id);
        assert_eq!(seen["streamUrl"], live.stream_url);
        assert!(seen.get("redacted").is_none());
    }

    #[test]
    fn a_clients_second_connection_sees_its_own_session() {
        let manager = Arc::new(WsConnectionManager::new());
        // The extension's streaming socket and its always-on control socket,
        // both from the same browser, and a second browser elsewhere.
        let streaming = manager.register(addr("192.168.1.9:5001"), None);
        let control = manager.register(addr("192.168.1.9:5002"), None);
        let other_browser = manager.register(addr("192.168.1.20:5003"), None);

        let live = session("11111111-2222-4333-8444-555555555555", "192.168.1.31");
        streaming.claim_stream(&live.stream_id);

        assert_eq!(
            session_for_connection(&control, &live)["streamId"],
            live.stream_id
        );
        assert_ne!(
            session_for_connection(&other_browser, &live)["streamId"],
            live.stream_id
        );
    }

    #[test]
    fn asserting_someone_elses_client_id_does_not_unredact_their_session() {
        let manager = Arc::new(WsConnectionManager::new());
        let victim = manager.register(addr("192.168.1.9:5001"), None);
        let live = session("11111111-2222-4333-8444-555555555555", "192.168.1.31");
        victim.claim_stream(&live.stream_id);

        // The client id is a label, not a key: asserting the victim's
        // connection id — or anything else — buys nothing.
        let attacker = manager.register(addr("192.168.1.20:5002"), Some(victim.id().to_string()));
        let seen = session_for_connection(&attacker, &live);
        assert_ne!(seen["streamId"], live.stream_id);
        assert_eq!(seen["redacted"], true);
    }

    #[test]
    fn the_placeholder_id_is_stable_per_stream_and_distinct_between_streams() {
        let first = "11111111-2222-4333-8444-555555555555";
        let second = "66666666-7777-4888-8999-aaaaaaaaaaaa";

        assert_eq!(opaque_stream_alias(first), opaque_stream_alias(first));
        assert_ne!(opaque_stream_alias(first), opaque_stream_alias(second));
        assert!(!opaque_stream_alias(first).contains(first));
    }

    // ─────────────────────────────────────────────────────────────────────
    // Browser capture admission
    // ─────────────────────────────────────────────────────────────────────

    #[test]
    fn browser_capture_is_restricted_to_clients_on_this_machine() {
        // The factory records the companion host's own output, so only a
        // client on that host may ask for it.
        assert!(is_companion_host("192.168.1.5", ip("127.0.0.1")));
        assert!(is_companion_host("192.168.1.5", ip("::1")));
        assert!(is_companion_host("192.168.1.5", ip("::ffff:127.0.0.1")));
        // The desktop Server view offers the LAN address with a copy button, so
        // the local user's browser may well arrive on it.
        assert!(is_companion_host("192.168.1.5", ip("192.168.1.5")));
        assert!(is_companion_host("192.168.1.5", ip("::ffff:192.168.1.5")));
        // Anyone else on the LAN is still refused.
        assert!(!is_companion_host("192.168.1.5", ip("192.168.1.50")));
        // A companion that has not resolved its address yet falls back to
        // loopback-only rather than accepting everyone.
        assert!(is_companion_host("", ip("127.0.0.1")));
        assert!(!is_companion_host("", ip("192.168.1.5")));
    }

    // ─────────────────────────────────────────────────────────────────────
    // Broadcast event disclosure
    // ─────────────────────────────────────────────────────────────────────

    #[test]
    fn live_stream_events_go_only_to_the_client_that_owns_the_stream() {
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555".to_string();
        owner.claim_stream(&stream_id);

        // Staying connected while someone else starts a cast must not hand out
        // the id — or the ready-made URL — that /stream/{id}/live.wav answers.
        let created = BroadcastEvent::Stream(StreamEvent::Created {
            stream_id: stream_id.clone(),
            timestamp: 0,
        });
        let started = BroadcastEvent::Stream(StreamEvent::PlaybackStarted {
            stream_id: stream_id.clone(),
            speaker_ip: "192.168.1.31".into(),
            stream_url: format!("http://192.168.1.5:49400/stream/{stream_id}/live.wav"),
            timestamp: 0,
        });

        assert!(event_is_visible_to(&owner, &created));
        assert!(!event_is_visible_to(&stranger, &created));

        // PlaybackStarted is how the stranger learns the speaker is now held
        // by someone else, so it goes through - under the alias, URL blanked.
        assert!(event_is_visible_to(&owner, &started));
        assert!(event_is_visible_to(&stranger, &started));

        let mut for_owner = started.clone();
        redact_foreign_streams(&owner, &mut for_owner);
        assert_eq!(
            serde_json::to_string(&for_owner).unwrap(),
            serde_json::to_string(&started).unwrap(),
            "the owner sees its own event untouched"
        );

        let mut for_stranger = started;
        redact_foreign_streams(&stranger, &mut for_stranger);
        match for_stranger {
            BroadcastEvent::Stream(StreamEvent::PlaybackStarted {
                stream_id: seen,
                stream_url,
                speaker_ip,
                ..
            }) => {
                assert_eq!(seen, opaque_stream_alias(&stream_id));
                assert_eq!(stream_url, "");
                assert_eq!(speaker_ip, "192.168.1.31");
            }
            other => panic!("unexpected event {other:?}"),
        }
    }

    fn teardown_events(stream_id: &str) -> Vec<BroadcastEvent> {
        vec![
            BroadcastEvent::Stream(StreamEvent::Ended {
                stream_id: stream_id.to_string(),
                timestamp: 0,
            }),
            BroadcastEvent::Stream(StreamEvent::PlaybackStopped {
                stream_id: stream_id.to_string(),
                speaker_ip: "192.168.1.31".into(),
                reason: None,
                timestamp: 0,
            }),
            BroadcastEvent::Stream(StreamEvent::PlaybackStopFailed {
                stream_id: stream_id.to_string(),
                speaker_ip: "192.168.1.31".into(),
                error: "boom".into(),
                reason: None,
                timestamp: 0,
            }),
        ]
    }

    #[test]
    fn teardown_events_for_a_still_live_stream_reach_others_only_under_the_alias() {
        // Removing one speaker from a two-speaker cast stops playback there
        // while the stream keeps playing on the other, so the id in the event
        // is still fetchable from /stream/{id}/live.wav. The stranger still
        // needs to hear that the speaker is free, so Ended and PlaybackStopped
        // go through aliased; PlaybackStopFailed is the owner's business.
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555";
        owner.claim_stream(stream_id);

        for event in teardown_events(stream_id) {
            assert!(event_is_visible_to(&owner, &event));
            let failed = matches!(
                event,
                BroadcastEvent::Stream(StreamEvent::PlaybackStopFailed { .. })
            );
            assert_eq!(event_is_visible_to(&stranger, &event), !failed);

            let mut for_owner = event.clone();
            redact_foreign_streams(&owner, &mut for_owner);
            assert_eq!(
                serde_json::to_string(&for_owner).unwrap(),
                serde_json::to_string(&event).unwrap()
            );

            let mut for_stranger = event;
            redact_foreign_streams(&stranger, &mut for_stranger);
            match for_stranger {
                BroadcastEvent::Stream(
                    StreamEvent::Ended {
                        stream_id: seen, ..
                    }
                    | StreamEvent::PlaybackStopped {
                        stream_id: seen, ..
                    },
                ) => assert_eq!(seen, opaque_stream_alias(stream_id)),
                BroadcastEvent::Stream(StreamEvent::PlaybackStopFailed { .. }) => {}
                other => panic!("unexpected event {other:?}"),
            }
        }
    }

    #[test]
    fn teardown_events_for_a_released_stream_reach_every_client() {
        // Once the stream is gone its id buys nothing, so every extension gets
        // the event it cleans its own session up from.
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555";
        owner.claim_stream(stream_id);
        owner.manager().release_stream(stream_id);

        for event in teardown_events(stream_id) {
            assert!(event_is_visible_to(&owner, &event));
            assert!(event_is_visible_to(&stranger, &event));
        }
    }

    #[test]
    fn latency_events_do_not_hand_another_clients_stream_id_around() {
        // These repeat for the whole cast when video sync is on, so leaving
        // them unfiltered would be a continuous disclosure.
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555".to_string();
        owner.claim_stream(&stream_id);

        let events = [
            BroadcastEvent::Latency(LatencyEvent::Updated {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.31".into(),
                epoch_id: 1,
                latency_ms: 40,
                jitter_ms: 2,
                confidence: 0.9,
                playout: None,
                timestamp: 0,
            }),
            BroadcastEvent::Latency(LatencyEvent::Stale {
                stream_id,
                speaker_ip: "192.168.1.31".into(),
                epoch_id: 1,
                timestamp: 0,
            }),
        ];

        for event in &events {
            assert!(event_is_visible_to(&owner, event));
            assert!(!event_is_visible_to(&stranger, event));
        }
    }

    #[test]
    fn speaker_health_goes_only_to_the_streams_owner_while_it_is_live() {
        // Sent every 30 s for every monitored speaker, and it names the stream.
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555";
        owner.claim_stream(stream_id);

        let event = BroadcastEvent::Network(NetworkEvent::SpeakerHealth {
            stream_id: stream_id.to_string(),
            speaker_ip: "192.168.1.31".into(),
            epoch_id: 1,
            state: crate::events::SpeakerHealthState::Low,
            reserve_ms: Some(300),
            reserve_precision_ms: Some(40),
            reserve_min_ms: Some(120),
            reserve_p10_ms: Some(180),
            reserve_acked: true,
            target_ms: Some(520),
            head_start_ms: Some(500),
            head_start_configured_ms: Some(500),
            floor_ms: Some(150),
            stall_ms: None,
            clock_ppm: Some(40.0),
            clock_se_ppm: Some(6.0),
            time_to_floor_s: Some(4_500),
            drift_mode: Some(crate::services::speaker_monitor::DriftMode::On),
            command_ppm: Some(20.0),
            net_inserted_ms: Some(54),
            notice: None,
            timestamp: 0,
        });

        assert!(event_is_visible_to(&owner, &event));
        assert!(!event_is_visible_to(&stranger, &event));

        owner.manager().release_stream(stream_id);
        assert!(event_is_visible_to(&stranger, &event));
    }

    #[test]
    fn ingest_gaps_go_only_to_the_streams_owner_while_it_is_live() {
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555";
        owner.claim_stream(stream_id);

        let event = BroadcastEvent::Stream(StreamEvent::IngestGaps {
            stream_id: stream_id.to_string(),
            gaps_last_minute: 2,
            worst_gap_ms: 280,
            smoothing_ms: 200,
            suggested_smoothing_ms: Some(500),
            timestamp: 0,
        });
        assert!(event_is_visible_to(&owner, &event));
        assert!(!event_is_visible_to(&stranger, &event));
    }

    #[test]
    fn companion_audio_changes_reach_every_client() {
        let manager = Arc::new(WsConnectionManager::new());
        let anyone = manager.register(addr("192.168.1.20:5002"), None);
        let event = BroadcastEvent::Stream(StreamEvent::CompanionAudioChanged {
            audio: crate::events::CompanionAudio {
                head_start_ms: 500,
                head_start_fixed: false,
                speaker_monitor: true,
                drift_compensation: crate::services::speaker_monitor::DriftMode::Observe,
                low_delay: false,
            },
            timestamp: 0,
        });
        assert!(event_is_visible_to(&anyone, &event));
    }

    #[test]
    fn non_stream_events_are_not_filtered() {
        let manager = Arc::new(WsConnectionManager::new());
        let conn = manager.register(addr("192.168.1.20:5002"), None);

        // Speaker state is shared by everyone casting to the same system.
        let event = BroadcastEvent::Network(crate::events::NetworkEvent::HealthChanged {
            health: crate::events::NetworkHealth::Ok,
            reason: None,
            timestamp: 0,
        });
        assert!(event_is_visible_to(&conn, &event));
    }

    // ─────────────────────────────────────────────────────────────────────
    // Stream URLs quoted inside Sonos events
    // ─────────────────────────────────────────────────────────────────────

    fn transport_state(current_uri: Option<&str>) -> BroadcastEvent {
        BroadcastEvent::Sonos(SonosEvent::TransportState {
            speaker_ip: "192.168.1.31".into(),
            state: crate::sonos::types::TransportState::Paused,
            current_uri: current_uri.map(str::to_string),
            next_uri: None,
            timestamp: 0,
        })
    }

    fn source_changed(current_uri: &str, expected_uri: Option<&str>) -> BroadcastEvent {
        BroadcastEvent::Sonos(SonosEvent::SourceChanged {
            speaker_ip: "192.168.1.31".into(),
            current_uri: current_uri.to_string(),
            expected_uri: expected_uri.map(str::to_string),
            timestamp: 0,
        })
    }

    #[test]
    fn a_stream_id_is_recognised_inside_a_quoted_uri() {
        assert_eq!(
            stream_id_in_uri("http://192.168.1.5:49400/stream/abc-123/live.wav"),
            Some("abc-123")
        );
        // A later segment of a PCM cast names the same stream.
        assert_eq!(
            stream_id_in_uri("http://192.168.1.5:49400/stream/abc-123/live/7.wav"),
            Some("abc-123")
        );
        assert_eq!(
            stream_id_in_uri("x-rincon-mp3radio://192.168.1.5:49400/stream/abc-123/live"),
            Some("abc-123")
        );
        // Anything that is not one of our stream URLs names no stream.
        assert_eq!(stream_id_in_uri("x-sonos-spotify:track%3a4uLU6"), None);
        assert_eq!(stream_id_in_uri("x-rincon:RINCON_0000"), None);
        assert_eq!(stream_id_in_uri("http://192.168.1.5:49400/stream/"), None);
    }

    #[test]
    fn sonos_events_do_not_quote_another_clients_stream_url() {
        // The speaker echoes the victim's stream URL back in its GENA
        // notifications, so a bystander could read it out of a pause or a
        // source change without ever seeing a stream event.
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stranger = manager.register(addr("192.168.1.20:5002"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555";
        owner.claim_stream(stream_id);
        let url = format!("http://192.168.1.5:49400/stream/{stream_id}/live.wav");
        // A later segment's URL is just as much a fetch URL for the stream.
        let segment_url = format!("http://192.168.1.5:49400/stream/{stream_id}/live/3.wav");

        for mut event in [
            transport_state(Some(&url)),
            source_changed(&url, Some(&url)),
            transport_state(Some(&segment_url)),
            source_changed("x-sonos-htastream:RINCON_0000:spdif", Some(&segment_url)),
            source_changed(&segment_url, Some(&url)),
        ] {
            redact_foreign_streams(&stranger, &mut event);
            let json = serde_json::to_string(&event).expect("serializable");
            assert!(!json.contains(stream_id), "leaked stream id: {json}");
            // The event itself still arrives: the extension acts on speakerIp.
            assert!(json.contains("192.168.1.31"));
        }
    }

    #[test]
    fn a_client_still_sees_its_own_stream_url_quoted_back() {
        let manager = Arc::new(WsConnectionManager::new());
        let owner = manager.register(addr("192.168.1.9:5001"), None);
        let stream_id = "11111111-2222-4333-8444-555555555555";
        owner.claim_stream(stream_id);
        let url = format!("http://192.168.1.5:49400/stream/{stream_id}/live.wav");

        let mut event = source_changed(&url, Some(&url));
        redact_foreign_streams(&owner, &mut event);
        let json = serde_json::to_string(&event).expect("serializable");
        assert!(json.contains(&url), "owner lost its own URI: {json}");

        let segment_url = format!("http://192.168.1.5:49400/stream/{stream_id}/live/3.wav");
        let mut event = transport_state(Some(&segment_url));
        redact_foreign_streams(&owner, &mut event);
        let json = serde_json::to_string(&event).expect("serializable");
        assert!(
            json.contains(&segment_url),
            "owner lost its own segment URI: {json}"
        );
    }

    #[test]
    fn uris_that_name_no_stream_are_left_alone() {
        // Everything a speaker plays that is not a cast - radio, Spotify,
        // group membership - must survive untouched, for every client.
        let manager = Arc::new(WsConnectionManager::new());
        let stranger = manager.register(addr("192.168.1.20:5002"), None);

        let mut event = transport_state(Some("x-sonosapi-stream:s24939?sid=254"));
        redact_foreign_streams(&stranger, &mut event);
        let json = serde_json::to_string(&event).expect("serializable");
        assert!(json.contains("x-sonosapi-stream:s24939?sid=254"));

        // A released stream's id buys nothing, so it is not redacted either.
        let mut event = transport_state(Some(
            "http://192.168.1.5:49400/stream/already-ended/live.wav",
        ));
        redact_foreign_streams(&stranger, &mut event);
        let json = serde_json::to_string(&event).expect("serializable");
        assert!(json.contains("already-ended"));
    }

    fn set_volume(volume: u8) -> ControlCommand {
        ControlCommand::SetVolume(WsVolumeRequest {
            ip: "192.168.1.10".into(),
            volume,
            group: false,
        })
    }

    fn volume_state(volume: u8) -> WsOutgoing {
        WsOutgoing::VolumeState {
            payload: WsVolumePayload {
                ip: "192.168.1.10".into(),
                volume,
            },
        }
    }

    #[track_caller]
    fn assert_error_contains(reply: &WsOutgoing, needle: &str) {
        match reply {
            WsOutgoing::Error { payload } => assert!(
                payload.message.contains(needle),
                "expected ERROR containing {needle:?}, got {:?}",
                payload.message
            ),
            other => panic!("expected an ERROR reply, got {other:?}"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn worker_forwards_replies_in_command_order() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, mut reply_rx) = mpsc::channel(4);
        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            |command| async move {
                match command {
                    ControlCommand::SetVolume(req) => {
                        // The first command is slow; the second must still reply after it.
                        if req.volume == 10 {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                        Some(volume_state(req.volume))
                    }
                    ControlCommand::StopPlaybackSpeaker(_) => None,
                    _ => Some(WsOutgoing::HeartbeatAck),
                }
            },
        ));

        dispatch_control_command(&cmd_tx, set_volume(10)).unwrap();
        dispatch_control_command(&cmd_tx, set_volume(20)).unwrap();

        let first = reply_rx.recv().await.expect("first reply");
        let second = reply_rx.recv().await.expect("second reply");
        assert_eq!(json(&first), json(&volume_state(10)));
        assert_eq!(json(&second), json(&volume_state(20)));

        drop(cmd_tx);
        worker
            .await
            .expect("worker exits when the command channel closes");
    }

    #[tokio::test]
    async fn worker_drops_replies_after_connection_closes() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, reply_rx) = mpsc::channel(4);
        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            |_| async { Some(WsOutgoing::HeartbeatAck) },
        ));

        // Connection gone before the reply is produced.
        drop(reply_rx);
        dispatch_control_command(&cmd_tx, set_volume(5)).unwrap();

        worker
            .await
            .expect("worker exits quietly when nobody reads replies");
    }

    /// The command in flight sees its connection's token through
    /// `run_abandonable`, so speaker work stops at its next safe point once the
    /// connection is gone; a force-close (the parent token) reaches it too.
    #[tokio::test]
    async fn the_command_in_flight_sees_the_worker_token_as_abandonment() {
        for force_close in [false, true] {
            let (cmd_tx, cmd_rx) = mpsc::channel(4);
            let (reply_tx, _reply_rx) = mpsc::channel(4);
            let connection = CancellationToken::new();
            let closing = connection.child_token();
            let started = Arc::new(tokio::sync::Notify::new());
            let worker = tokio::spawn(run_control_worker(closing.clone(), cmd_rx, reply_tx, {
                let started = Arc::clone(&started);
                move |_command| {
                    let started = Arc::clone(&started);
                    async move {
                        assert!(!crate::sonos::retry::abandoned());
                        started.notify_one();
                        while !crate::sonos::retry::abandoned() {
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                        None
                    }
                }
            }));

            dispatch_control_command(&cmd_tx, set_volume(5)).unwrap();
            started.notified().await;
            if force_close {
                connection.cancel();
            } else {
                closing.cancel();
            }

            tokio::time::timeout(Duration::from_secs(1), worker)
                .await
                .expect("the command in flight sees the abandonment and returns")
                .expect("worker did not panic");
        }
    }

    /// The teardown's wait abandons the worker before waiting for it: a
    /// command that would only end once abandoned (a start retrying a room
    /// that never answers) lets the teardown go on well inside the grace.
    #[tokio::test]
    async fn the_teardown_wait_abandons_the_command_in_flight_first() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, reply_rx) = mpsc::channel(4);
        let closing = CancellationToken::new();
        let started = Arc::new(tokio::sync::Notify::new());
        let worker = tokio::spawn(run_control_worker(closing.clone(), cmd_rx, reply_tx, {
            let started = Arc::clone(&started);
            move |_command| {
                let started = Arc::clone(&started);
                async move {
                    started.notify_one();
                    while !crate::sonos::retry::abandoned() {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    None
                }
            }
        }));

        dispatch_control_command(&cmd_tx, set_volume(5)).unwrap();
        started.notified().await;
        drop(cmd_tx);
        drop(reply_rx);

        let waited = std::time::Instant::now();
        await_control_worker(&closing, worker).await;
        assert!(closing.is_cancelled());
        assert!(
            waited.elapsed() < Duration::from_secs(1),
            "waited {:?}: the command was not abandoned first",
            waited.elapsed()
        );
    }

    #[tokio::test]
    async fn cancellation_stops_the_worker_without_tearing_the_in_flight_command() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, mut reply_rx) = mpsc::channel(4);
        let cancel = CancellationToken::new();
        let started = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let executed = Arc::new(AtomicUsize::new(0));
        let worker = tokio::spawn(run_control_worker(cancel.clone(), cmd_rx, reply_tx, {
            let started = Arc::clone(&started);
            let release = Arc::clone(&release);
            let executed = Arc::clone(&executed);
            move |command| {
                let started = Arc::clone(&started);
                let release = Arc::clone(&release);
                let executed = Arc::clone(&executed);
                async move {
                    executed.fetch_add(1, Ordering::SeqCst);
                    started.notify_one();
                    release.notified().await;
                    match command {
                        ControlCommand::SetVolume(req) => Some(volume_state(req.volume)),
                        _ => None,
                    }
                }
            }
        }));

        dispatch_control_command(&cmd_tx, set_volume(5)).unwrap();
        started.notified().await;
        dispatch_control_command(&cmd_tx, set_volume(6)).unwrap();

        // Force-close while the first command is mid-flight.
        cancel.cancel();
        release.notify_waiters();

        let reply = tokio::time::timeout(Duration::from_secs(1), reply_rx.recv())
            .await
            .expect("in-flight command still replies")
            .expect("reply delivered");
        assert_eq!(json(&reply), json(&volume_state(5)));

        tokio::time::timeout(Duration::from_secs(1), worker)
            .await
            .expect("worker stops on cancellation")
            .expect("worker did not panic");
        assert_eq!(
            executed.load(Ordering::SeqCst),
            1,
            "cancellation must not start the queued command"
        );
    }

    #[tokio::test]
    async fn queued_commands_are_not_executed_after_the_connection_closes() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, reply_rx) = mpsc::channel(4);
        let executed = Arc::new(AtomicUsize::new(0));

        // Queue work, then lose the connection before the worker ever runs.
        dispatch_control_command(&cmd_tx, set_volume(1)).unwrap();
        dispatch_control_command(&cmd_tx, set_volume(2)).unwrap();
        drop(reply_rx);

        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            {
                let executed = Arc::clone(&executed);
                move |_| {
                    executed.fetch_add(1, Ordering::SeqCst);
                    async { Some(WsOutgoing::HeartbeatAck) }
                }
            },
        ));

        tokio::time::timeout(Duration::from_secs(1), worker)
            .await
            .expect("worker exits instead of draining the queue")
            .expect("worker did not panic");
        assert_eq!(executed.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn barrier_waits_for_queued_commands_before_teardown() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, mut reply_rx) = mpsc::channel(4);
        let finished = Arc::new(AtomicBool::new(false));
        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            {
                let finished = Arc::clone(&finished);
                move |command| {
                    let finished = Arc::clone(&finished);
                    async move {
                        // A slow speaker: well past the default jitter buffer.
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        finished.store(true, Ordering::SeqCst);
                        match command {
                            ControlCommand::SetVolume(req) => Some(volume_state(req.volume)),
                            _ => None,
                        }
                    }
                }
            },
        ));

        dispatch_control_command(&cmd_tx, set_volume(9)).unwrap();
        let mut forwarded = Vec::new();
        quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut forwarded).await;
        assert!(
            finished.load(Ordering::SeqCst),
            "barrier must not resolve before the queued command completes"
        );
        assert_eq!(
            take_reply(&mut forwarded, &mut reply_rx).await,
            json(&volume_state(9))
        );

        drop(cmd_tx);
        worker.await.expect("worker exits");
    }

    #[tokio::test(start_paused = true)]
    async fn a_worker_that_overruns_the_grace_is_detached_not_cancelled() {
        let finished = Arc::new(AtomicBool::new(false));
        let worker = tokio::spawn({
            let finished = Arc::clone(&finished);
            async move {
                // A command that outlives the grace (e.g. a synchronized start
                // against several unresponsive speakers).
                tokio::time::sleep(CONTROL_WORKER_GRACE * 2).await;
                finished.store(true, Ordering::SeqCst);
            }
        });

        await_control_worker(&CancellationToken::new(), worker).await;
        assert!(
            !finished.load(Ordering::SeqCst),
            "the wait must be bounded by CONTROL_WORKER_GRACE"
        );

        // Dropping the handle must not cancel the command: it still completes,
        // so whatever it started stays recorded for cleanup to find.
        tokio::time::sleep(CONTROL_WORKER_GRACE * 2).await;
        assert!(
            finished.load(Ordering::SeqCst),
            "an overrunning command must run to completion, never be aborted"
        );
    }

    #[test]
    fn control_worker_grace_covers_a_single_speaker_playback_command() {
        // A retried SOAP action: four attempts of SOAP_TIMEOUT_SECS with
        // 200 + 500 + 1000 ms of backoff in between.
        let retried_action =
            Duration::from_secs(4 * SOAP_TIMEOUT_SECS) + Duration::from_millis(1700);
        // leave_group/stop skip the retry wrapper: one request each.
        let best_effort_action = Duration::from_secs(SOAP_TIMEOUT_SECS);

        // Coordinator/standalone speaker: leave_group (slave promotion) and stop
        // (switching streams) can both precede play_uri (two retried actions).
        assert!(
            CONTROL_WORKER_GRACE >= best_effort_action * 2 + retried_action * 2,
            "grace {:?} must cover leave_group + stop + play_uri on a wedged speaker",
            CONTROL_WORKER_GRACE
        );
        // Slave phase of a group start (slaves run concurrently): a re-routed
        // slave does leave_group before join_group (two retried actions).
        assert!(
            CONTROL_WORKER_GRACE >= best_effort_action + retried_action * 2,
            "grace {:?} must cover leave_group + join_group on a wedged slave",
            CONTROL_WORKER_GRACE
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_clean_close_drains_queued_commands_instead_of_dropping_them() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let (reply_tx, reply_rx) = mpsc::channel(4);
        let executed = Arc::new(AtomicUsize::new(0));

        // Commands the client sent just before the socket went away, e.g. a
        // STOP_PLAYBACK_SPEAKER that nothing will ever re-send.
        dispatch_control_command(&cmd_tx, set_volume(1)).unwrap();
        dispatch_control_command(&cmd_tx, set_volume(2)).unwrap();

        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            {
                let executed = Arc::clone(&executed);
                move |command| {
                    let executed = Arc::clone(&executed);
                    async move {
                        // A slow speaker must not be skipped either.
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        executed.fetch_add(1, Ordering::SeqCst);
                        match command {
                            ControlCommand::SetVolume(req) => Some(volume_state(req.volume)),
                            _ => None,
                        }
                    }
                }
            },
        ));

        drop(cmd_tx);
        drain_control_worker(reply_rx).await;

        assert_eq!(
            executed.load(Ordering::SeqCst),
            2,
            "a clean close must run the queue out instead of discarding it"
        );
        worker.await.expect("worker exits once its queue is empty");
    }

    #[tokio::test(start_paused = true)]
    async fn draining_reads_replies_so_a_full_reply_channel_cannot_park_the_worker() {
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        // Fewer reply slots than queued commands: the worker parks on
        // `reply_tx.send` unless the drain keeps reading.
        let (reply_tx, reply_rx) = mpsc::channel(1);
        let executed = Arc::new(AtomicUsize::new(0));

        for volume in 1..=3 {
            dispatch_control_command(&cmd_tx, set_volume(volume)).unwrap();
        }

        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            {
                let executed = Arc::clone(&executed);
                move |command| {
                    let executed = Arc::clone(&executed);
                    async move {
                        executed.fetch_add(1, Ordering::SeqCst);
                        match command {
                            ControlCommand::SetVolume(req) => Some(volume_state(req.volume)),
                            _ => None,
                        }
                    }
                }
            },
        ));

        drop(cmd_tx);
        drain_control_worker(reply_rx).await;

        assert_eq!(executed.load(Ordering::SeqCst), 3);
        worker
            .await
            .expect("worker is never wedged by unread replies");
    }

    #[tokio::test(start_paused = true)]
    async fn barrier_waits_for_a_slot_when_the_command_queue_is_full() {
        let (cmd_tx, cmd_rx) = mpsc::channel(1);
        let (reply_tx, mut reply_rx) = mpsc::channel(4);
        let executed = Arc::new(AtomicUsize::new(0));

        // Fill the queue before the worker exists, so the barrier cannot be
        // queued without waiting for a slot.
        dispatch_control_command(&cmd_tx, set_volume(4)).unwrap();
        assert_error_contains(
            &dispatch_control_command(&cmd_tx, set_volume(5)).unwrap_err(),
            "Too many pending control commands",
        );

        let worker = tokio::spawn(run_control_worker(
            CancellationToken::new(),
            cmd_rx,
            reply_tx,
            {
                let executed = Arc::clone(&executed);
                move |command| {
                    let executed = Arc::clone(&executed);
                    async move {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        executed.fetch_add(1, Ordering::SeqCst);
                        match command {
                            ControlCommand::SetVolume(req) => Some(volume_state(req.volume)),
                            _ => None,
                        }
                    }
                }
            },
        ));

        let mut forwarded = Vec::new();
        quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut forwarded).await;
        assert_eq!(
            executed.load(Ordering::SeqCst),
            1,
            "a full queue must delay teardown, not wave it through unordered"
        );
        assert_eq!(
            take_reply(&mut forwarded, &mut reply_rx).await,
            json(&volume_state(4))
        );

        drop(cmd_tx);
        worker.await.expect("worker exits");
    }

    #[tokio::test(start_paused = true)]
    async fn barrier_gives_up_immediately_when_the_worker_is_gone() {
        let (cmd_tx, cmd_rx) = mpsc::channel::<ControlCommand>(1);
        drop(cmd_rx);

        // Nothing is left to order against, so this must not burn the grace.
        let (_reply_tx, mut reply_rx) = mpsc::channel::<WsOutgoing>(1);
        let mut forwarded = Vec::new();
        tokio::time::timeout(
            CONTROL_WORKER_GRACE,
            quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut forwarded),
        )
        .await
        .expect("barrier returns as soon as the worker is gone");
    }

    #[tokio::test(start_paused = true)]
    async fn barrier_forwards_replies_so_a_full_reply_channel_cannot_stall_it() {
        // Reply channel of one, three reply-producing commands queued: the
        // worker parks on its second reply unless the barrier keeps draining.
        let (cmd_tx, cmd_rx) = mpsc::channel::<ControlCommand>(4);
        let (reply_tx, mut reply_rx) = mpsc::channel::<WsOutgoing>(1);
        let cancel = CancellationToken::new();
        let worker = tokio::spawn(run_control_worker(
            cancel.clone(),
            cmd_rx,
            reply_tx,
            |command| async move {
                match command {
                    ControlCommand::SetVolume(req) => Some(volume_state(req.volume)),
                    _ => None,
                }
            },
        ));
        for volume in 1..=3 {
            dispatch_control_command(&cmd_tx, set_volume(volume)).unwrap();
        }

        let mut forwarded = Vec::new();
        let started = tokio::time::Instant::now();
        quiesce_control_worker(&cmd_tx, &mut reply_rx, &mut forwarded).await;
        assert!(
            started.elapsed() < CONTROL_WORKER_GRACE,
            "the barrier must be acked, not time out"
        );

        let mut replies: Vec<String> = forwarded
            .iter()
            .map(|m| match m {
                Message::Text(t) => t.to_string(),
                other => panic!("unexpected frame {other:?}"),
            })
            .collect();
        while let Ok(reply) = reply_rx.try_recv() {
            replies.push(json(&reply));
        }
        assert_eq!(
            replies,
            (1..=3).map(|v| json(&volume_state(v))).collect::<Vec<_>>(),
            "every reply reaches the client, in command order"
        );

        drop(cmd_tx);
        worker.await.expect("worker exits");
    }

    /// The reply the barrier saw: forwarded into the sink if it arrived while
    /// the barrier waited, otherwise still queued behind it.
    async fn take_reply(
        forwarded: &mut [Message],
        reply_rx: &mut mpsc::Receiver<WsOutgoing>,
    ) -> String {
        if let Some(Message::Text(text)) = forwarded.first() {
            return text.to_string();
        }
        json(&reply_rx.recv().await.expect("reply"))
    }

    #[test]
    fn dispatch_reports_full_queue_and_missing_worker() {
        let (cmd_tx, cmd_rx) = mpsc::channel(1);
        dispatch_control_command(&cmd_tx, set_volume(1)).expect("first command is queued");

        let err = dispatch_control_command(&cmd_tx, set_volume(2)).unwrap_err();
        assert_error_contains(&err, "Too many pending control commands");

        drop(cmd_rx);
        let err = dispatch_control_command(&cmd_tx, set_volume(3)).unwrap_err();
        assert_error_contains(&err, "not available");
    }

    #[test]
    fn failed_commands_still_reply_with_error() {
        let ok: Result<u8, String> = Ok(7);
        assert_eq!(
            json(&reply_from_result(ok, volume_state)),
            json(&volume_state(7))
        );

        let failed: Result<u8, String> = Err("speaker unreachable".into());
        assert_error_contains(
            &reply_from_result(failed, volume_state),
            "speaker unreachable",
        );
    }

    // ─────────────────────────────────────────────────────────────────────
    // Lagged event receiver
    // ─────────────────────────────────────────────────────────────────────

    #[test]
    fn the_first_lag_resyncs_straight_away() {
        let mut resync = LagResync::default();
        let now = Instant::now();

        assert_eq!(resync.on_lag(7, now), Some(7));
        // Nothing is left over once the snapshot has gone out.
        assert_eq!(resync.take_due(now + RESYNC_MIN_INTERVAL * 2), None);
    }

    #[test]
    fn lags_inside_the_interval_are_coalesced_into_one_later_resync() {
        let mut resync = LagResync::default();
        let now = Instant::now();
        assert_eq!(resync.on_lag(3, now), Some(3));

        // A client that keeps falling behind must not earn a snapshot rebuild
        // per lagged recv() — that is the work it is already too slow for.
        assert_eq!(resync.on_lag(5, now + Duration::from_millis(10)), None);
        assert_eq!(resync.on_lag(4, now + Duration::from_millis(20)), None);
        assert_eq!(resync.take_due(now + Duration::from_millis(30)), None);

        // ...but once the interval passes, the skipped counts arrive together.
        assert_eq!(resync.take_due(now + RESYNC_MIN_INTERVAL), Some(9));
        // And only once: a released resync is not replayed on the next tick.
        assert_eq!(resync.take_due(now + RESYNC_MIN_INTERVAL * 2), None);
    }

    #[test]
    fn a_connection_that_never_lagged_is_never_resynced() {
        let mut resync = LagResync::default();
        let now = Instant::now();
        assert_eq!(resync.take_due(now), None);
        assert_eq!(resync.take_due(now + RESYNC_MIN_INTERVAL * 10), None);
    }

    #[test]
    fn a_lag_after_a_quiet_period_resyncs_immediately_again() {
        let mut resync = LagResync::default();
        let now = Instant::now();
        assert_eq!(resync.on_lag(2, now), Some(2));

        let later = now + RESYNC_MIN_INTERVAL * 3;
        assert_eq!(resync.on_lag(6, later), Some(6));
    }

    /// Proves: a message of the largest size allowed is answered; one a byte
    /// larger, sent in fragments, ends the connection; and one frame that large
    /// ends it by its header alone, before the server holds any of it.
    #[tokio::test]
    async fn a_message_over_the_size_limit_ends_the_connection() {
        use crate::testing::harness::{within, TestSystem};
        use futures::{SinkExt, StreamExt};
        use tokio::io::AsyncWriteExt;
        use tokio_tungstenite::connect_async;
        use tokio_tungstenite::tungstenite::protocol::frame::{
            coding::{Data, OpCode},
            Frame,
        };
        use tokio_tungstenite::tungstenite::Message;

        /// A heartbeat, padded with spaces to `len` bytes.
        fn heartbeat(len: usize) -> String {
            let message = r#"{"type":"HEARTBEAT"}"#;
            message.to_string() + &" ".repeat(len - message.len())
        }

        /// Whether a heartbeat sent as `messages` on a new connection is
        /// answered before the connection ends.
        async fn answered(url: &str, messages: Vec<Message>) -> bool {
            let (mut ws, _) = connect_async(url).await.unwrap();
            for message in messages {
                // The server may hang up before it has read it all.
                let _ = ws.send(message).await;
            }
            while let Some(Ok(answer)) = ws.next().await {
                if answer.to_string().contains("HEARTBEAT_ACK") {
                    return true;
                }
            }
            false
        }

        within("size limit", async {
            let sys = TestSystem::builder().build().await;
            let url = format!("ws://127.0.0.1:{}/ws", sys.services.network.get_port());

            let largest = heartbeat(WS_MAX_MESSAGE_BYTES);
            assert!(answered(&url, vec![Message::text(largest)]).await);

            let mut start = heartbeat(WS_MAX_MESSAGE_BYTES + 1);
            let end = start.split_off(WS_MAX_MESSAGE_BYTES / 2);
            let fragment = |text: String, code, last| {
                Message::Frame(Frame::message(text, OpCode::Data(code), last))
            };
            let fragments = vec![
                fragment(start, Data::Text, false),
                fragment(end, Data::Continue, true),
            ];
            assert!(!answered(&url, fragments).await);

            // The header of a whole, masked text frame with a 64-bit length.
            let (mut ws, _) = connect_async(&url).await.unwrap();
            let mut frame_header = vec![0x81, 0xFF];
            frame_header.extend((WS_MAX_MESSAGE_BYTES as u64 + 1).to_be_bytes());
            frame_header.extend([0; 4]);
            ws.get_mut().write_all(&frame_header).await.unwrap();
            while let Some(Ok(_)) = ws.next().await {}
        })
        .await;
    }
}
