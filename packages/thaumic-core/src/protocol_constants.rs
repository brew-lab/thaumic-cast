//! Fixed protocol constants that should NOT be changed.
//!
//! These values are defined by external specifications (UPnP, GENA, audio standards)
//! and changing them would break protocol compliance.

// ─────────────────────────────────────────────────────────────────────────────
// GENA (UPnP General Event Notification Architecture)
// ─────────────────────────────────────────────────────────────────────────────

/// GENA subscription timeout requested from speaker (seconds).
///
/// Short, because a speaker goes on reporting to a subscriber that is gone (an
/// app that was killed, a laptop asleep) until this runs out. Several that do
/// not answer hold up its reports to everyone else: by 13 to 83 s on Play:1s,
/// when this was an hour (2027-01-01).
pub const GENA_SUBSCRIPTION_TIMEOUT_SECS: u64 = 300;

/// Time before subscription expiry to trigger renewal (seconds).
///
/// Well past the time a speaker has to answer.
pub const GENA_RENEWAL_BUFFER_SECS: u64 = 60;

/// Interval between subscription renewal checks (seconds).
///
/// A check asks no speaker unless one is due. It is how long a computer that
/// slept until its subscriptions ran out goes on without events.
pub const GENA_RENEWAL_CHECK_SECS: u64 = 10;

// ─────────────────────────────────────────────────────────────────────────────
// Audio Standards
// ─────────────────────────────────────────────────────────────────────────────

/// Default audio sample rate (Hz).
///
/// 48kHz is the standard for digital audio (DVD, Blu-ray, professional audio).
pub const DEFAULT_SAMPLE_RATE: u32 = 48000;

/// Default number of audio channels (stereo).
pub const DEFAULT_CHANNELS: u16 = 2;

/// Sample rates (Hz) a stream may declare.
///
/// The same list as `SUPPORTED_SAMPLE_RATES` in the protocol package, which
/// pins it in `fixtures/sample-rates.json`; a test in `api::ws` holds the two
/// together. A handshake declaring any other rate is refused.
pub const SUPPORTED_SAMPLE_RATES: [u32; 8] =
    [48000, 44100, 32000, 24000, 22050, 16000, 11025, 8000];

/// Largest size a WAV header can declare (4,294,967,295 bytes, 4 GiB - 1).
///
/// Written into both WAV header size fields (RIFF size and data size) of a
/// PCM stream. It is often read as a marker for an unbounded stream, but a
/// Playbar (S2 86.10) takes it as a length: a chunked stream with this header,
/// declaring no `Content-Length`, played on past 2^31 bytes and then stopped
/// at exactly 2^32 bytes (6h12m50s at 48 kHz stereo), hanging up
/// (`ended_by=client`) and going to STOPPED with no reconnect and no `Range`
/// request. It obeys a smaller header size the same way, hanging up once that
/// much audio has arrived (and at once for a size of 0), so one connection
/// can never carry more than this. A cast goes on past it only by continuing
/// in a new segment connection, which the PCM segment continuation adds.
///
/// It is also the `Content-Length` declared by the experimental `length`
/// framing, which is not a real "infinite" length: hyper stops the body once
/// this many bytes are written, and a Playbar caps a declared length at 2^31
/// bytes, ending a cast after 3h06m at 48 kHz stereo. That is why PCM is
/// served chunked by default (see [`crate::stream::pcm_http`]).
pub const WAV_STREAM_SIZE_MAX: u32 = u32::MAX;

// ─────────────────────────────────────────────────────────────────────────────
// ICY Protocol (Shoutcast/Icecast metadata)
// ─────────────────────────────────────────────────────────────────────────────

/// ICY metadata interval (bytes between metadata blocks).
///
/// 8192 bytes is the interval we use for Sonos compatibility.
/// This is a protocol specification constant, not a tunable parameter.
pub const ICY_METAINT: usize = 8192;

// ─────────────────────────────────────────────────────────────────────────────
// HTTP/SOAP
// ─────────────────────────────────────────────────────────────────────────────

/// Timeout for SOAP HTTP requests (seconds).
///
/// 10 seconds is reasonable for LAN operations.
pub const SOAP_TIMEOUT_SECS: u64 = 10;

/// Timeout for a speaker to accept a connection (seconds).
///
/// A speaker that is there accepts in milliseconds; one that is switched off
/// never does. A lost attempt is sent again after about 1 s and 3 s, so this
/// leaves both time to be answered.
pub const SPEAKER_CONNECT_TIMEOUT_SECS: u64 = 4;

/// Timeout for a background position poll (milliseconds).
///
/// A healthy speaker answers `GetPositionInfo` in tens of milliseconds. A
/// poll still outstanding after a second and a half is abandoned, so a
/// speaker that has stopped answering costs its poller at most this long
/// per attempt instead of the full [`SOAP_TIMEOUT_SECS`].
pub const POSITION_POLL_TIMEOUT_MS: u64 = 1500;

/// Maximum size of GENA notification body (bytes).
pub const MAX_GENA_BODY_SIZE: usize = 64 * 1024;

/// Largest HTTP reply read from a speaker (bytes). The largest real one, the
/// household's zone groups, is under [`MAX_GENA_BODY_SIZE`].
pub const MAX_SPEAKER_REPLY_SIZE: usize = 1024 * 1024;

// ─────────────────────────────────────────────────────────────────────────────
// Application Identity
// ─────────────────────────────────────────────────────────────────────────────

/// Application name used in protocol data (DIDL-Lite metadata, ICY headers).
///
/// This is intentionally NOT localized since it appears in network protocols
/// where consistency matters more than translation.
pub const APP_NAME: &str = "Thaumic Cast";

/// Wire-protocol semver advertised to extension clients in the handshake ACK.
///
/// Kept in sync with `@thaumic-cast/protocol`'s exported `PROTOCOL_VERSION`
/// (`packages/protocol/src/websocket.ts`) by `scripts/sync-versions.ts`,
/// invoked at release time via `bun run changeset:version`. Do not edit by
/// hand; see `CONTRIBUTING.md` → Protocol versioning for the bump policy and
/// its relationship with `MIN_COMPATIBLE_PROTOCOL_VERSION`.
pub const PROTOCOL_VERSION: &str = "0.7.0";

/// Service identifier used for discovery (health endpoint).
///
/// The extension probes /health and expects this exact string to identify
/// a valid Thaumic Cast server. Generic name since the core runs in both
/// desktop app and standalone server.
pub const SERVICE_ID: &str = "thaumic-cast";

/// The network health reason while the HTTP server has no port, so nothing can
/// connect and no speaker has been looked for. Only the desktop app's own window
/// can be told. Kept in sync with `SERVER_NO_PORT` in `@thaumic-cast/protocol`.
pub const SERVER_NO_PORT: &str = "server_no_port";

/// The network health reason when speakers were found, but a question to them
/// failed, or none of the events we subscribed to arrive.
pub const SPEAKERS_NOT_RESPONDING: &str = "speakers_not_responding";

/// The network health reason while no speaker answers.
pub const SPEAKERS_UNREACHABLE: &str = "speakers_unreachable";

/// The `error` of a room's `PlaybackResult` when the speakers refused control
/// because the household has Sonos UPnP switched off. The same word is the
/// network health reason, so clients name the setting either way. Kept in
/// sync with `SPEAKERS_UPNP_DISABLED` in `@thaumic-cast/protocol`.
pub const SPEAKERS_UPNP_DISABLED: &str = "speakers_upnp_disabled";

/// The `error` of a room's `PlaybackResult` when its speaker did not answer
/// Play in time and never requested the stream. The same word is the removal
/// reason `SpeakerRemovalReason::NeverFetched`. Kept in sync with
/// `SPEAKER_NEVER_FETCHED` in `@thaumic-cast/protocol`.
pub const SPEAKER_NEVER_FETCHED: &str = "never_fetched";

/// The `error` of a room's `PlaybackResult` when it was to be given the
/// stream and its speaker did not answer: it is off, or still starting up, which look the same from here (a Play:1
/// answers nothing for about a minute after it is plugged in, 2026-12-22).
/// Kept in sync with `SPEAKER_NOT_ANSWERING` in `@thaumic-cast/protocol`.
pub const SPEAKER_NOT_ANSWERING: &str = "not_answering";

/// The `error` of a room's `PlaybackResult` when a FLAC cast was asked of a
/// household with Sonos UPnP switched off: there FLAC never plays, so the
/// user casts PCM or AAC, or switches UPnP on. Kept in sync with
/// `FLAC_NEEDS_UPNP` in `@thaumic-cast/protocol`.
pub const FLAC_NEEDS_UPNP: &str = "flac_needs_upnp";

/// The `code` of the `ERROR` that refuses a browser capture because the browser
/// is not running. Kept in sync with `BROWSER_NOT_RUNNING` in
/// `@thaumic-cast/protocol`.
pub const BROWSER_NOT_RUNNING: &str = "browser_not_running";

/// The `code` of the `ERROR` that refuses a browser capture because its cast
/// was stopped at the companion's end while the capture was starting. Kept in
/// sync with `CAST_STOPPED` in `@thaumic-cast/protocol`.
pub const CAST_STOPPED: &str = "cast_stopped";

// ─────────────────────────────────────────────────────────────────────────────
// Streaming Configuration Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Capacity of the event broadcast channel for WebSocket clients.
pub const EVENT_CHANNEL_CAPACITY: usize = 100;

/// Capacity of the internal GENA event channel (SubscriptionLost events).
pub const GENA_EVENT_CHANNEL_CAPACITY: usize = 64;

/// WebSocket heartbeat timeout (seconds).
pub const WS_HEARTBEAT_TIMEOUT_SECS: u64 = 30;

/// Interval between WebSocket heartbeat checks (seconds).
pub const WS_HEARTBEAT_CHECK_INTERVAL_SECS: u64 = 1;

/// Largest WebSocket message taken from a client (bytes); a larger one closes
/// the connection. Audio frames, the largest a client sends, stay under 64 KB.
/// The cap bounds memory: parsed JSON takes many times its own size.
pub const WS_MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Default frame duration for injected silence (ms).
/// Used as fallback when client doesn't specify frame_size_samples.
/// At 48kHz this corresponds to 480 samples.
pub const SILENCE_FRAME_DURATION_MS: u32 = 10;

/// Minimum frame duration (ms).
/// 5ms is reasonable for low-latency PCM streaming.
pub const MIN_FRAME_DURATION_MS: u32 = 5;

/// Maximum frame duration (ms).
/// Must accommodate codec requirements at all supported sample rates:
/// - AAC: 1024 samples at 8kHz = 128ms (spec-mandated frame size)
/// - FLAC: 4096 samples at 48kHz = 85ms (larger frames improve compression)
///
/// 150ms provides margin for all cases.
pub const MAX_FRAME_DURATION_MS: u32 = 150;

/// Minimum jitter buffer size (ms). `0` is smoothing off: the cadence keeps
/// no target depth, plays each frame on the first tick after it arrives,
/// and plays silence when one is late (see
/// [`crate::stream::CadenceConfig::buffer_depth`]).
pub const MIN_JITTER_BUFFER_MS: u64 = 0;

/// Maximum jitter buffer size (ms).
pub const MAX_JITTER_BUFFER_MS: u64 = 1000;

/// Default jitter buffer size (ms).
pub const DEFAULT_JITTER_BUFFER_MS: u64 = 200;

/// Overflow cap multiplier: `overflow_cap = buffer_depth × this factor`.
/// Allows short producer bursts past the intended buffer depth without
/// immediately dropping frames, while still bounding memory on pathological
/// input (slow HTTP consumer with fast WebSocket producer).
pub const JITTER_OVERFLOW_MULTIPLIER: usize = 3;

/// Least audio the cadence queue holds before it drops the oldest frame, in
/// ms, whatever the smoothing. The queue also carries the backlog a speaker
/// connection builds while it stalls, which the missed ticks replay; with a
/// cap of one frame, smoothing 0 would drop every frame that arrived next to
/// another and replay a stall as silence. Three times the 100 ms that was
/// once the least smoothing, so every smoothing from 100 ms up keeps the cap
/// it had.
pub const MIN_OVERFLOW_CAP_MS: u64 = 300;

/// The smoothing (jitter buffer) steps the extension offers for PCM, in ms.
/// The ingest-gap notice only ever suggests one of these; the wire still
/// accepts anything from [`MIN_JITTER_BUFFER_MS`] to [`MAX_JITTER_BUFFER_MS`].
pub const PCM_SMOOTHING_OPTIONS_MS: [u32; 5] = [0, 100, 200, 300, 500];

/// Maximum cadence queue size (frames).
/// Upper bound on the overflow cap. Calculated using `MIN_FRAME_DURATION_MS`
/// to ensure the cap can accommodate the configured capacity at the smallest
/// possible frame duration.
pub const MAX_CADENCE_QUEUE_SIZE: usize =
    (MAX_JITTER_BUFFER_MS / MIN_FRAME_DURATION_MS as u64) as usize * JITTER_OVERFLOW_MULTIPLIER;

/// Default PCM connect burst (ms): audio handed to a speaker as fast as TCP
/// takes it when its GET starts, ahead of real-time pacing.
///
/// A Sonos speaker playing a live WAV (no HTTP length; the WAV header caps it
/// at 4 GiB) holds only the audio that reached
/// it ahead of its playhead. Paced from the first frame, that is a few tens
/// of milliseconds, which a Wi-Fi retransmission burst outlasts. HTTP
/// renderers expect a large first portion on GET and regulate the rest with
/// TCP flow control, so the speaker keeps this much in hand.
pub const DEFAULT_PCM_CONNECT_BURST_MS: u64 = 500;

/// Maximum PCM connect burst (ms). End-to-end latency grows by the burst, and
/// the stream's ring must hold this much on top of [`MAX_JITTER_BUFFER_MS`].
pub const MAX_PCM_CONNECT_BURST_MS: u64 = 2000;

/// How far behind its old leader a room taking over its group's stream is
/// taken to be beyond the head start, when that cannot be measured (ms).
///
/// The room plays on at the group's pace, so it needs all the audio the old
/// leader had been sent beyond the point it asks from; sent less, it runs dry
/// and never catches up. At a head start of 500 ms, Play:1 and Playbar rooms
/// asked from 1.0 to 1.5 s behind a leader with a full reserve (2026-12-17).
pub const HANDOVER_LAG_MS: u64 = 1000;

/// How long after a room takes over its group's stream the grouping is read
/// again (ms), in case no event tells of it. Sonos hands the stream over
/// first: its topology events came 0.7 to 1.9 s later (2026-12-18).
pub const HANDOVER_SETTLE_MS: u64 = 3000;

/// The furthest behind its old leader a room taking over is believed to be
/// (ms). A group whose reserve has grown, as it does over a pause, hands over
/// further back than the ring holds (2.9 s seen at a 500 ms head start,
/// 2026-12-17); a figure beyond this one compares two clocks a pause has set
/// apart (47.8 s seen) and says nothing.
pub const MAX_HANDOVER_LAG_MS: u64 = 5000;

/// The most audio a PCM connection can be sent at once (ms): what the ring
/// ([`pcm_ring_frames`]) holds beyond a jitter buffer of `jitter_buffer_ms`.
pub const fn max_catch_up_ms(jitter_buffer_ms: u64) -> u64 {
    (MAX_PCM_CONNECT_BURST_MS + MAX_JITTER_BUFFER_MS).saturating_sub(jitter_buffer_ms)
}

/// The speaker head start (PCM connect burst) steps a speaker notice may
/// suggest, in ms, ending at [`MAX_PCM_CONNECT_BURST_MS`]. A speaker that
/// would need more than the last step gets the no-remedy notice instead.
pub const HEAD_START_LADDER_MS: [u32; 6] = [250, 500, 750, 1000, 1500, 2000];

/// Ring buffer frames a PCM stream keeps for late-joining connections, at
/// `frame_duration_ms`: enough for the largest connect burst plus the largest
/// jitter buffer, each rounded up to whole frames the way the cadence rounds
/// them, so neither setting is silently capped by the ring.
pub const fn pcm_ring_frames(frame_duration_ms: u32) -> usize {
    let frame_ms = if frame_duration_ms == 0 {
        1
    } else {
        frame_duration_ms as u64
    };
    (MAX_PCM_CONNECT_BURST_MS.div_ceil(frame_ms) + MAX_JITTER_BUFFER_MS.div_ceil(frame_ms)) as usize
}

/// Most frames any stream's ring may hold: the PCM ring at the shortest frame
/// a client can ask for. The ring is allocated up front, so this bounds the
/// memory one stream can reserve whatever a client sends or the server is
/// configured with.
pub const MAX_RING_FRAMES: usize = pcm_ring_frames(MIN_FRAME_DURATION_MS);
