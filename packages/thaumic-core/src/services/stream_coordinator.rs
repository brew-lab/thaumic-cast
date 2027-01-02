//! Stream lifecycle and playback orchestration service.
//!
//! Responsibilities:
//! - Create/remove audio streams (wraps StreamRegistry)
//! - Start/stop playback on Sonos speakers (supports multi-group)
//! - Track which streams are playing on which speakers
//! - Track expected stream URLs for source change detection
//! - Broadcast stream lifecycle events to WebSocket clients

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bytes::Bytes;
use dashmap::DashMap;
use parking_lot::Mutex;
use tokio::sync::{watch, Notify};

use crate::capture::diagnostics::{tap_dir_from_env, ContentStats, WavTap};
use crate::capture::{AudioSink, AudioSource, BufferFlags, CaptureError, CaptureHandle};

use crate::context::NetworkContext;
use crate::error::ThaumicResult;
use crate::events::{CompanionAudio, EventEmitter, SpeakerRemovalReason, StreamEvent};
use crate::protocol_constants::{
    HANDOVER_SETTLE_MS, SPEAKERS_UPNP_DISABLED, SPEAKER_NEVER_FETCHED, SPEAKER_NOT_ANSWERING,
};
use crate::sonos::retry::abandoned;
use crate::sonos::soap::SoapError;
use crate::sonos::subscription_arbiter::SubscriptionArbiter;
use crate::sonos::types::{TransportState, ZoneGroup};
use crate::sonos::SonosPlayback;
use crate::state::{Config, SonosState};
use crate::stream::live_edge::STOPPED_AFTER_MS;
use crate::stream::{
    apply_fade_in, create_fade_out_frame, crossfade_samples, extract_last_sample_pair, same_stream,
    AudioCodec, AudioFormat, HeldAtStart, LowDelay, NowPlaying, StreamMetadata, StreamRegistry,
    StreamState, TooManyStreams,
};
use crate::utils::now_millis;

use super::playback_session_store::{
    GroupRole, PlaybackResult, PlaybackSession, PlaybackSessionStore,
};
use super::regroup::{as_rooms_say, plan_regroup, OldGroup, RoomRef};
use super::sync_group_manager::{
    is_rincon, GroupsUnread, JoinRoomRequest, JoinedRoom, SyncGroupManager,
    FRESH_TOPOLOGY_HEAD_START,
};
use super::topology_monitor::OwnMoves;
use super::volume_router::VolumeRouter;

mod continuation;
mod cut_off;
mod first_fetch;
mod leader_loss;

pub(crate) use continuation::MEMBER_GRACE;

// ─────────────────────────────────────────────────────────────────────────────
// StreamSinkBridge — Float32 → PCM16 conversion for capture sources
// ─────────────────────────────────────────────────────────────────────────────

/// Bridges an [`AudioSource`] into the streaming pipeline by converting
/// Float32 audio to PCM16 and pushing frames via [`StreamCoordinator::push_frame`].
///
/// The conversion buffer is pre-allocated and reused across callbacks to avoid
/// allocation jitter on the MMCSS-elevated capture thread. Only
/// `Bytes::copy_from_slice` allocates (~1920 bytes per 10ms callback), which is
/// unavoidable since the data must be owned for the broadcast channel.
struct StreamSinkBridge {
    stream_id: String,
    coordinator: Arc<StreamCoordinator>,
    /// Reusable PCM16 conversion buffer — avoids allocation on capture thread.
    buf: Mutex<Vec<u8>>,
    /// Ensures STREAM_READY notification is sent exactly once.
    ready_notified: AtomicBool,
    /// Notify handle to wake the WebSocket handler when first frame arrives.
    ready_notify: Arc<Notify>,
    /// Fade length applied to the first packet after a discontinuity.
    fade_samples: usize,
    /// Most silence (in audio frames) backfilled for one loss.
    backfill_cap_frames: u64,
    /// Rate limit for backfill logging (once per second).
    last_backfill_log: Mutex<Option<std::time::Instant>>,
    /// Last converted sample pair, so backfilled silence can start with a
    /// fade-out instead of a hard cut from the last real packet.
    last_sample_pair: Mutex<Option<(i16, i16)>>,
    /// Lost frames below one packet carried to the next loss, so repeated
    /// small losses are backfilled in total rather than rounded away.
    backfill_residual: Mutex<u64>,
    /// Set by any packet that is not silence. Whoever wants to know since when
    /// clears it as it reads it.
    sounded: Arc<AtomicBool>,
    /// Whether the log has said that the stream is gone while the capture runs.
    stream_gone_logged: AtomicBool,
    /// Sample rate of the source, for content statistics.
    sample_rate: u32,
    /// What the captured samples contain, summarised to the log periodically.
    content: Mutex<ContentStats>,
    /// Copy of everything pushed into the pipeline, when a tap directory is set.
    tap: Mutex<Option<WavTap>>,
}

impl StreamSinkBridge {
    fn new(
        stream_id: String,
        coordinator: Arc<StreamCoordinator>,
        ready_notify: Arc<Notify>,
        audio_format: &AudioFormat,
        backfill_cap_ms: u64,
    ) -> Self {
        let tap =
            tap_dir_from_env().and_then(|dir| match WavTap::open(&dir, &stream_id, audio_format) {
                Ok(tap) => {
                    log::info!(
                        "[Capture] Writing captured audio for stream {} to {}",
                        stream_id,
                        tap.path().display()
                    );
                    Some(tap)
                }
                Err(e) => {
                    log::warn!(
                        "[Capture] Could not open capture tap in {}: {}",
                        dir.display(),
                        e
                    );
                    None
                }
            });
        Self {
            stream_id,
            coordinator,
            // Pre-allocate for typical 10ms buffer: 480 frames × 2ch × 2 bytes = 1920
            buf: Mutex::new(Vec::with_capacity(1920)),
            ready_notified: AtomicBool::new(false),
            ready_notify,
            fade_samples: crossfade_samples(audio_format.sample_rate),
            backfill_cap_frames: backfill_cap_ms * audio_format.sample_rate as u64 / 1000,
            last_backfill_log: Mutex::new(None),
            last_sample_pair: Mutex::new(None),
            backfill_residual: Mutex::new(0),
            sounded: Arc::new(AtomicBool::new(false)),
            stream_gone_logged: AtomicBool::new(false),
            sample_rate: audio_format.sample_rate,
            content: Mutex::new(ContentStats::new()),
            tap: Mutex::new(tap),
        }
    }

    /// Pushes one frame, returning whether it was the stream's first.
    fn push(&self, frame: Bytes) -> bool {
        {
            let mut tap = self.tap.lock();
            if let Some(writer) = tap.as_mut() {
                if let Err(e) = writer.write(&frame) {
                    log::warn!(
                        "[Capture] Capture tap {} failed, stopping it: {}",
                        writer.path().display(),
                        e
                    );
                    *tap = None;
                }
            }
        }
        match self.coordinator.push_frame(&self.stream_id, frame) {
            Some(first) => first,
            None => {
                // A capture outlives its stream until its owner stops it.
                if !self.stream_gone_logged.swap(true, Ordering::Relaxed) {
                    log::warn!(
                        "[Capture] Stream {} is gone; dropping its audio",
                        self.stream_id
                    );
                }
                false
            }
        }
    }

    /// Replaces audio the platform discarded with the same duration of
    /// silence, in packet-sized frames, so the cadence consumer's timeline
    /// (and its jitter-buffer depth) is not shortened by the loss.
    /// Returns whether one of the pushed frames was the stream's first.
    fn backfill_lost(&self, lost_frames: u32, packet_frames: u32, channels: u16) -> bool {
        let packet = packet_frames as u64;
        let mut residual = self.backfill_residual.lock();
        let total = *residual + lost_frames as u64;
        let capped = total > self.backfill_cap_frames;
        let fill = total.min(self.backfill_cap_frames);
        let chunks = fill / packet;
        // Whole packets are pushed now; the remainder waits for the next loss
        // (dropped when the cap applies, so it cannot grow without bound).
        *residual = if capped { 0 } else { total - chunks * packet };
        drop(residual);
        if chunks == 0 {
            return false;
        }

        let silence = Bytes::from(vec![0u8; packet as usize * channels as usize * 2]);
        // First chunk fades out from the last real sample so the loss point
        // is not a hard edge; the rest is plain silence.
        let first = match self.last_sample_pair.lock().take() {
            Some((left, right)) => {
                create_fade_out_frame(left, right, channels, self.fade_samples, packet as usize)
            }
            None => silence.clone(),
        };
        let mut is_first = self.push(first);
        for _ in 1..chunks {
            is_first |= self.push(silence.clone());
        }

        let mut last_log = self.last_backfill_log.lock();
        let now = std::time::Instant::now();
        let due = match *last_log {
            None => true,
            Some(t) => now.duration_since(t).as_secs() >= 1,
        };
        if due {
            *last_log = Some(now);
            log::info!(
                "[Capture] Backfilled {} silence frames for {} lost audio frames{} on stream {}",
                chunks,
                total,
                if capped { " (capped)" } else { "" },
                self.stream_id
            );
        }
        is_first
    }
}

impl AudioSink for StreamSinkBridge {
    fn push_audio(&self, data: &[f32], frames: u32, channels: u16, flags: BufferFlags) {
        let mut is_first = false;
        if flags.lost_frames > 0 && frames > 0 && channels > 0 {
            is_first |= self.backfill_lost(flags.lost_frames, frames, channels);
        }

        // What the samples contain. The timing counters downstream cannot
        // tell a healthy stream from a punctual stream of broken audio.
        if !flags.silent {
            if let Some(summary) = self
                .content
                .lock()
                .observe(data, channels, self.sample_rate)
            {
                if summary.has_dropouts() {
                    log::warn!(
                        "[Capture] Captured audio has holes in it on stream {}: {}. The source \
                         is delivering gaps (a starved renderer?); the pipeline is passing them on faithfully",
                        self.stream_id,
                        summary
                    );
                } else {
                    log::info!(
                        "[Capture] Content on stream {}: {}",
                        self.stream_id,
                        summary
                    );
                }
            }
        }

        let mut buf = self.buf.lock(); // uncontended — single capture thread, ~25ns
        buf.clear();
        if flags.silent {
            // The platform declares the buffer silent; its bytes may be stale.
            buf.resize(data.len() * 2, 0);
        } else {
            // Convert Float32 [-1.0, 1.0] → PCM16 [-32768, 32767]
            buf.reserve(data.len() * 2);
            let mut any = 0;
            for &sample in data {
                // Clamp first to avoid i16 overflow, then scale by 32767 (i16::MAX)
                let clamped = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
                any |= clamped;
                buf.extend_from_slice(&clamped.to_le_bytes());
            }
            if any != 0 {
                self.sounded.store(true, Ordering::Relaxed);
            }
            if flags.discontinuity && channels > 0 {
                // The previous packet ended wherever the loss cut it; soften
                // the resume so the seam is not a hard edge.
                apply_fade_in(&mut buf, channels, self.fade_samples);
            }
        }
        if channels > 0 {
            *self.last_sample_pair.lock() = extract_last_sample_pair(&buf, channels);
        }

        is_first |= self.push(Bytes::copy_from_slice(&buf));

        if is_first && !self.ready_notified.swap(true, Ordering::SeqCst) {
            self.ready_notify.notify_one();
        }
    }
}

/// Sink that forwards audio to an inner sink once one is bound and drops it
/// until then. Lets a source start (and negotiate its format with the
/// platform) before the stream that will receive its audio exists.
#[derive(Default)]
struct LateBoundSink {
    inner: OnceLock<Arc<dyn AudioSink>>,
}

impl LateBoundSink {
    /// Binds the sink that receives all further audio. Only the first bind takes effect.
    fn bind(&self, sink: Arc<dyn AudioSink>) {
        let _ = self.inner.set(sink);
    }
}

impl AudioSink for LateBoundSink {
    fn push_audio(&self, data: &[f32], frames: u32, channels: u16, flags: BufferFlags) {
        if let Some(sink) = self.inner.get() {
            sink.push_audio(data, frames, channels, flags);
        }
    }
}

/// Packet duration delivered by capture sources, in milliseconds.
///
/// WASAPI shared-mode loopback delivers one engine period (10 ms) per packet
/// regardless of the client's preset, so a capture stream's cadence must run
/// at this rate or the jitter buffer fills faster than it drains.
pub const CAPTURE_PACKET_DURATION_MS: u32 = 10;

/// How long after a list first shows a room to have joined or left a cast's
/// group the room itself is asked where it is (see
/// [`SyncGroupManager::follow_household`]). By then a room taken out has
/// reported that it stopped, and one that Sonos has handed the stream leads.
const HOUSEHOLD_CONFIRM: std::time::Duration = std::time::Duration::from_secs(1);

/// How often, and how many times, a cast that port 1443 moved to a room no
/// session followed it to is looked at (see
/// [`StreamCoordinator::settle_moved_cast`]), once no stop is under way.
const MOVED_CAST_CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(1);
const MOVED_CAST_CHECKS: u32 = 15;

/// How long [`StreamCoordinator::clear_all`] spends on speaker calls in all:
/// reading the grouping, stopping every speaker and putting rooms back.
const CLEAR_ALL_BUDGET: std::time::Duration = std::time::Duration::from_secs(4);

/// How long a room added to a cast waits for the household to list the
/// cast's leader again after it restarted. A leader that restarted answered
/// listing itself as a group of its own while the room to join it listed it
/// nowhere for 13 s (Kitchen and Office, 2026-12-22; issue 376).
const LEADER_RESTART_WAIT: Duration = Duration::from_secs(20);

/// How often the room that does not list a restarted leader is asked again.
const LEADER_RESTART_POLL: Duration = Duration::from_secs(1);

/// Why a running cast's leader leads no group in the grouping read for a
/// start (see [`StreamCoordinator::as_the_leader_sees_it`]).
enum LeaderUnplaced {
    /// The leader answers, but the speaker at this IP, the room asked first
    /// (normally one joining the cast), lists it in no group, whatever the
    /// leader says of itself: it has just restarted and that room has not
    /// heard of it yet, and would refuse to join it. It has not been moved,
    /// so the start can wait for that room to list it.
    Restarting(String),
    /// The cast's group is taken to have changed, and why.
    Changed(String),
}

/// Whether the room `uuid` at `ip` is the one `session` plays on: by its
/// recorded UUID, else by its IP.
fn is_session_room(session: &PlaybackSession, uuid: &str, ip: &str) -> bool {
    match &session.coordinator_uuid {
        Some(own) => own == uuid,
        None => session.speaker_ip == ip,
    }
}

/// Whether `groups` lists the room `session` plays on in any group.
fn lists_room(groups: &[ZoneGroup], session: &PlaybackSession) -> bool {
    groups
        .iter()
        .flat_map(|g| &g.members)
        .any(|m| is_session_room(session, &m.uuid, &m.ip))
}

/// Why a capture could not become a stream.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CaptureStreamError {
    /// The server has as many streams as it takes.
    #[error(transparent)]
    TooManyStreams(#[from] TooManyStreams),
    /// The source did not start.
    #[error("Failed to start capture: {0}")]
    Capture(#[from] CaptureError),
    /// The source delivers neither mono nor stereo.
    #[error("Unsupported capture channel count: {0}")]
    UnsupportedChannels(u16),
}

/// Active browser capture session returned by [`StreamCoordinator::start_capture_stream`].
pub struct CaptureStreamSession {
    /// The stream ID in the registry.
    pub stream_id: String,
    /// Handle to the capture thread — call `stop_and_wait()` for graceful shutdown.
    pub handle: CaptureHandle,
    /// Notified when the first audio frame arrives (for STREAM_READY signal).
    pub ready_notify: Arc<Notify>,
    /// Set by any captured packet that is not silence, and cleared by whoever
    /// reads it.
    pub(crate) sounded: Arc<AtomicBool>,
}

/// Moves a URL we serve from `old_base` onto `new_base`, leaving any other URL
/// (a hosted artwork image, say) untouched.
fn rebase_local_url(url: &str, old_base: &str, new_base: &str) -> String {
    match url.strip_prefix(old_base) {
        Some(path) if path.is_empty() || path.starts_with('/') => format!("{new_base}{path}"),
        _ => url.to_string(),
    }
}

/// Parameters for starting playback on a single speaker.
struct SinglePlaybackParams<'a> {
    speaker_ip: &'a str,
    /// The speaker's UUID when the caller has it from a fresh grouping read;
    /// otherwise the cached grouping's, which can have lost the speaker.
    speaker_uuid: Option<&'a str>,
    stream_id: &'a str,
    stream_url: &'a str,
    codec: AudioCodec,
    audio_format: &'a AudioFormat,
    artwork_url: &'a str,
    metadata: Option<&'a StreamMetadata>,
    /// Make the speaker leave its Sonos group before it is given the stream.
    leave_first: bool,
    /// The cast's rooms, of a start that names them.
    rooms: &'a [&'a RoomRef],
    /// Start levels to set, after leaving and before the stream is given.
    start_levels: Option<StartLevels<'a>>,
    /// The rooms `start_levels` applies to, as `(uuid, ip)`: the speaker's
    /// own and those of its group's rooms that stay in the cast.
    level_rooms: Vec<(String, String)>,
    /// The group the room was in, recorded on its session.
    old_group: Option<OldGroup>,
}

impl<'a> SinglePlaybackParams<'a> {
    /// A plain start: no regrouping and no start levels.
    fn plain(
        speaker_ip: &'a str,
        stream_id: &'a str,
        stream_url: &'a str,
        stream: (AudioCodec, &'a AudioFormat),
        artwork_url: &'a str,
        metadata: Option<&'a StreamMetadata>,
    ) -> Self {
        Self {
            speaker_ip,
            speaker_uuid: None,
            stream_id,
            stream_url,
            codec: stream.0,
            audio_format: stream.1,
            artwork_url,
            metadata,
            leave_first: false,
            rooms: &[],
            start_levels: None,
            level_rooms: Vec::new(),
            old_group: None,
        }
    }
}

/// Start levels to set for some rooms just before they play or join.
#[derive(Clone, Copy)]
pub(crate) struct StartLevels<'a> {
    /// Volume control for the speakers.
    pub volume: &'a dyn crate::sonos::traits::SonosVolumeControl,
    /// The limit and hand-set levels the client sent.
    pub request: &'a super::start_volume::StartVolumeRequest,
}

impl StartLevels<'_> {
    /// Sets the start level of each of `rooms` (`(uuid, ip)`).
    pub(crate) async fn apply(&self, rooms: &[(String, String)]) {
        super::start_volume::apply_start_volume_to_rooms(self.volume, rooms, self.request).await;
    }
}

/// What starting one speaker did.
struct SingleOutcome {
    result: PlaybackResult,
    /// Whether the speaker left a Sonos group on the way, so a failure has a
    /// room to put back.
    left_group: bool,
    /// Whether the speaker was told to play, and so is to fetch the stream. A
    /// start repeated to one that plays it already sends it nothing.
    told: bool,
}

/// A cast to rooms, as `START_PLAYBACK` carries it with `rooms`.
pub(crate) struct RoomsRequest<'a> {
    /// The stream to play.
    pub stream_id: &'a str,
    /// Player UUIDs of the rooms, in the order chosen.
    pub rooms: &'a [String],
    /// Each room's IP as the client knows it, in the same order: used only to
    /// name a room the household no longer has in its result.
    pub room_ips: &'a [String],
    /// Initial metadata to show on the speakers.
    pub metadata: Option<&'a StreamMetadata>,
    /// URL for album artwork in Sonos DIDL-Lite metadata.
    pub artwork_url: &'a str,
}

/// The rooms an older client's synced start means (see
/// [`StreamCoordinator::legacy_rooms`]).
#[derive(Default)]
struct LegacyRooms {
    /// Room UUIDs, in order.
    rooms: Vec<String>,
    /// Each room's IP, in the same order.
    room_ips: Vec<String>,
    /// Each named speaker and the other rooms of its group it stands for.
    stands_for: Vec<(String, Vec<String>)>,
}

/// A failed [`PlaybackResult`] for `speaker_ip`.
fn failed(speaker_ip: &str, error: impl Into<String>) -> PlaybackResult {
    PlaybackResult {
        speaker_ip: speaker_ip.to_string(),
        success: false,
        stream_url: None,
        error: Some(error.into()),
    }
}

/// The `error` of a room that could not be started: a word clients know where
/// `e` has one, else its own text.
fn start_error(e: &SoapError) -> String {
    match e.user_reason() {
        Some(reason) => reason.to_string(),
        // No answer came, however the request failed and over either route.
        None if e.unreachable() || e.unanswered() => SPEAKER_NOT_ANSWERING.to_string(),
        None => e.to_string(),
    }
}

/// Service responsible for stream lifecycle and playback orchestration.
pub struct StreamCoordinator {
    /// Sonos client for playback control.
    sonos: Arc<dyn SonosPlayback>,
    /// Sonos state for UUID lookups.
    sonos_state: Arc<SonosState>,
    stream_registry: Arc<StreamRegistry>,
    /// Network configuration (port, local IP).
    network: NetworkContext,
    /// Active playback sessions with indexed lookups.
    sessions: Arc<PlaybackSessionStore>,
    /// Event emitter for stream lifecycle events.
    emitter: Arc<dyn EventEmitter>,
    /// Sync group lifecycle manager.
    sync_group: SyncGroupManager,
    /// Speakers being moved on from one PCM segment to the next.
    continuations: Arc<continuation::Continuations>,
    /// Cast leaders whose fetch closed part way, watched in case the
    /// companion was cut off from them.
    cut_offs: Arc<cut_off::CutOffs>,
    /// Where a PCM handoff's watch runs, off the streaming runtime (see
    /// [`Self::set_control_runtime`]); the current runtime when unset.
    control_runtime: Option<tokio::runtime::Handle>,
    /// The streams cast by an older client, which names speakers and not
    /// rooms. For its synced cast, each speaker it named and the other rooms
    /// of its group that the cast plays too, which that client has no row for
    /// (see [`Self::start_playback_multi`]); empty for any other.
    legacy_extras: Mutex<HashMap<String, HashMap<String, Vec<String>>>>,
    /// The look at the casts' groups under way, and whether the grouping was
    /// read again during it (see [`Self::follow_household`]).
    household_look: Mutex<Option<bool>>,
    /// Marked when what a stream plays changed (see [`Self::now_playing`]).
    now_playing: watch::Sender<()>,
    /// What speakers were measured to hold as they start to play a low-delay
    /// stream.
    held_at_start: Arc<HeldAtStart>,
    /// Speakers given a low-delay stream to play, mapped to that stream's id
    /// and the name of the way they start, until they first fetch it (see
    /// [`Self::take_low_delay_start`]).
    low_delay_starts: DashMap<String, (String, String)>,
    /// How often all streams were cleared (see [`Self::clears`]).
    clears: AtomicU64,
}

impl StreamCoordinator {
    /// Creates a new StreamCoordinator.
    ///
    /// # Arguments
    /// * `sonos` - Sonos client for playback control
    /// * `sonos_state` - Sonos state for UUID lookups
    /// * `network` - Network configuration (port, local IP)
    /// * `emitter` - Event emitter for broadcasting stream events
    /// * `stream_registry` - The streams it creates and removes, shared with the Sonos client
    /// * `arbiter` - Subscription arbiter for RenderingControl/GroupRenderingControl conflict resolution
    pub fn new(
        sonos: Arc<dyn SonosPlayback>,
        sonos_state: Arc<SonosState>,
        network: NetworkContext,
        emitter: Arc<dyn EventEmitter>,
        stream_registry: Arc<StreamRegistry>,
        arbiter: Arc<SubscriptionArbiter>,
    ) -> Self {
        let sessions = Arc::new(PlaybackSessionStore::new());
        let sync_group = SyncGroupManager::new(
            Arc::clone(&sessions),
            Arc::clone(&sonos),
            Arc::clone(&sonos_state),
            Arc::clone(&emitter),
            arbiter,
            Arc::clone(&stream_registry),
            network.clone(),
        );
        let continuations = Arc::new(continuation::Continuations::default());
        let cut_offs = Arc::new(cut_off::CutOffs::default());
        sync_group.set_held_elsewhere({
            let continuations = Arc::clone(&continuations);
            let cut_offs = Arc::clone(&cut_offs);
            Arc::new(move |ip: &str| continuations.holds(ip) || cut_offs.holds(ip))
        });
        Self {
            sonos,
            sonos_state,
            stream_registry,
            network,
            sessions,
            emitter,
            sync_group,
            continuations,
            cut_offs,
            control_runtime: None,
            legacy_extras: Mutex::new(HashMap::new()),
            household_look: Mutex::new(None),
            now_playing: watch::Sender::new(()),
            held_at_start: Arc::default(),
            low_delay_starts: DashMap::new(),
            clears: AtomicU64::new(0),
        }
    }

    /// Sets the runtime that moves speakers on from one PCM segment to the
    /// next. A playout reports its segment's end from the streaming runtime;
    /// the watch that then polls and restarts the speaker runs here instead,
    /// keeping control traffic off that latency-sensitive runtime.
    pub fn set_control_runtime(&mut self, handle: tokio::runtime::Handle) {
        self.control_runtime = Some(handle);
    }

    /// Sets the topology refresh notifier.
    pub fn set_topology_refresh(&mut self, notify: Arc<Notify>) {
        self.sync_group.set_topology_refresh(notify);
    }

    /// Emits a stream event to all listeners.
    fn emit_event(&self, event: StreamEvent) {
        self.emitter.emit_stream(event);
    }

    /// Gets the expected stream URL for a speaker (normalized for Sonos comparison).
    ///
    /// Returns the stream URL in the format Sonos will report:
    /// - WAV/FLAC: `http://.../.wav` or `http://.../.flac`
    /// - MP3/AAC: `x-rincon-mp3radio://...`
    /// - Slaves: `x-rincon:{uuid}` (already in final form)
    ///
    /// For PCM this is always segment 0's URL. A speaker reporting a later
    /// segment of the same stream is compared by stream id, not by this exact
    /// string (see `stream::same_stream`), so it is still the same source.
    ///
    /// Note: A speaker can only play one stream at a time, so we find the first
    /// session matching the speaker IP.
    ///
    /// `None` while a stop or promotion is moving the speaker off the stream
    /// (see `PlaybackSessionStore::release`): the track it reports then is
    /// the companion's own doing, not a source change.
    #[must_use]
    pub fn get_expected_stream(&self, speaker_ip: &str) -> Option<String> {
        if self.sessions.is_releasing(speaker_ip) {
            return None;
        }
        self.sessions
            .get_by_speaker_ip(speaker_ip)
            .map(|session| session.sonos_uri())
    }

    /// Whether an AVTransport NOTIFY from `speaker_ip` naming `current_uri` is
    /// the speaker reporting, late, the stream the companion itself just
    /// switched it away from (see `PlaybackSessionStore::supersede`).
    ///
    /// Sonos queues its events, so the NOTIFY for the `Stop` sent to the old
    /// stream can arrive after the new stream's `Play` has been answered. It
    /// describes the speaker before the switch, so it is no source change.
    pub fn is_superseded_echo(&self, speaker_ip: &str, current_uri: &str) -> bool {
        let echo = self.sessions.is_superseded_echo(speaker_ip, current_uri);
        if echo {
            log::info!(
                "[GENA] Late NOTIFY of the stream {} was switched from ({}); not a source change",
                speaker_ip,
                current_uri
            );
        }
        echo
    }

    /// What a transport state `speaker_ip` reported says of the cast it leads
    /// (see `SyncGroupManager::cast_reads`), unless the companion is stopping
    /// it.
    pub(crate) fn cast_reads(
        &self,
        speaker_ip: &str,
        state: TransportState,
        track: Option<&str>,
    ) -> TransportState {
        if self.sessions.is_releasing(speaker_ip)
            && !self.sync_group.is_taking_over_paused(speaker_ip)
        {
            return state;
        }
        self.sync_group.cast_reads(speaker_ip, state, track)
    }

    /// Asks the speaker at `speaker_ip` for its transport state, if it leads a
    /// cast. `None` if it does not, does not answer within a couple of
    /// seconds, or is on something other than the cast: PLAYING says nothing
    /// of what plays. `None` too while a handoff or a cut-off holds it, as
    /// those ask for themselves; a promotion only waits for events.
    pub async fn read_leader_transport(&self, speaker_ip: &str) -> Option<TransportState> {
        self.sessions
            .get_by_speaker_ip(speaker_ip)
            .filter(|session| session.role == GroupRole::Coordinator)?;
        let held = || self.continuations.holds(speaker_ip) || self.cut_offs.holds(speaker_ip);
        if held() {
            return None;
        }
        let (state, position) = tokio::join!(
            cut_off::ask(self.sonos.get_transport_info(speaker_ip)),
            cut_off::ask(self.sonos.get_position_info(speaker_ip)),
        );
        let (state, position) = (state?.ok()?, position?.ok()?);
        let expected = self.get_expected_stream(speaker_ip)?;
        (!held() && same_stream(&position.track_uri, &expected))
            .then(|| self.sync_group.cast_reads(speaker_ip, state, None))
    }

    /// Notes the track `speaker_ip` reports playing. Once it reports the
    /// stream it is now expected to play, it has caught up with a switch, and
    /// a later NOTIFY naming the stream it was switched from is a real source
    /// change again (see [`Self::is_superseded_echo`]).
    pub fn note_reported_track(&self, speaker_ip: &str, current_uri: &str) {
        if self
            .get_expected_stream(speaker_ip)
            .is_some_and(|expected| same_stream(current_uri, &expected))
        {
            self.sessions.clear_superseded(speaker_ip);
        }
    }

    /// Checks if a speaker IP is part of a synchronized multi-room playback session.
    ///
    /// A session is considered "synced" if multiple speakers are playing the same
    /// stream with x-rincon joining (at least one speaker has `GroupRole::Slave`).
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker to check
    ///
    /// # Returns
    /// - `Some(true)` if speaker is in a sync session
    /// - `Some(false)` if speaker is in a non-sync session
    /// - `None` if speaker is not in any active session
    #[must_use]
    pub fn is_speaker_in_sync_session(&self, speaker_ip: &str) -> Option<bool> {
        self.sessions.is_in_sync_session(speaker_ip)
    }

    /// Sends a Play command if the speaker isn't already in the Playing state.
    ///
    /// Returns `Ok(true)` if Play was sent, `Ok(false)` if already playing.
    async fn ensure_playing(&self, speaker_ip: &str) -> crate::error::SoapResult<bool> {
        let transport_state = self
            .sonos_state
            .transport_states
            .get(speaker_ip)
            .map(|s| *s);

        if transport_state == Some(TransportState::Playing) {
            return Ok(false);
        }

        log::info!(
            "Speaker {} transport_state={:?}, sending Play command",
            speaker_ip,
            transport_state
        );
        self.sonos.play(speaker_ip).await?;
        Ok(true)
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Volume/Mute Routing (delegated to VolumeRouter)
    // ─────────────────────────────────────────────────────────────────────────────

    /// Creates a VolumeRouter scoped to this coordinator's sessions.
    fn volume_router(&self) -> VolumeRouter<'_> {
        VolumeRouter::new(&self.sessions)
    }

    /// Gets volume with automatic routing based on sync session state.
    pub async fn get_volume_routed(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
    ) -> crate::error::SoapResult<u8> {
        self.volume_router()
            .get_volume_routed(sonos, speaker_ip)
            .await
    }

    /// Sets volume with automatic routing based on sync session state.
    pub async fn set_volume_routed(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
        volume: u8,
    ) -> crate::error::SoapResult<()> {
        self.volume_router()
            .set_volume_routed(sonos, speaker_ip, volume)
            .await
    }

    /// Gets mute state with automatic routing based on sync session state.
    pub async fn get_mute_routed(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
    ) -> crate::error::SoapResult<bool> {
        self.volume_router()
            .get_mute_routed(sonos, speaker_ip)
            .await
    }

    /// Sets mute state with automatic routing based on sync session state.
    pub async fn set_mute_routed(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
        mute: bool,
    ) -> crate::error::SoapResult<()> {
        self.volume_router()
            .set_mute_routed(sonos, speaker_ip, mute)
            .await
    }

    /// Resolves the sync session coordinator IP for a given speaker.
    pub fn resolve_sync_coordinator_ip(&self, speaker_ip: &str) -> Option<String> {
        self.volume_router().resolve_sync_coordinator_ip(speaker_ip)
    }

    /// Sets group volume for the entire sync session containing `speaker_ip`.
    pub async fn set_sync_group_volume(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
        volume: u8,
    ) -> crate::error::SoapResult<()> {
        self.volume_router()
            .set_sync_group_volume(sonos, speaker_ip, volume)
            .await
    }

    /// Sets group mute for the entire sync session containing `speaker_ip`.
    pub async fn set_sync_group_mute(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
        mute: bool,
    ) -> crate::error::SoapResult<()> {
        self.volume_router()
            .set_sync_group_mute(sonos, speaker_ip, mute)
            .await
    }

    /// Sets the volume of the room at `speaker_ip`, or with `group` that of the
    /// whole cast it plays in.
    pub async fn set_room_volume(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
        volume: u8,
        group: bool,
    ) -> crate::error::SoapResult<()> {
        if group {
            self.set_sync_group_volume(sonos, speaker_ip, volume).await
        } else {
            self.set_volume_routed(sonos, speaker_ip, volume).await
        }
    }

    /// Mutes or unmutes the room at `speaker_ip`, or with `group` the whole
    /// cast it plays in.
    pub async fn set_room_mute(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        speaker_ip: &str,
        mute: bool,
        group: bool,
    ) -> crate::error::SoapResult<()> {
        if group {
            self.set_sync_group_mute(sonos, speaker_ip, mute).await
        } else {
            self.set_mute_routed(sonos, speaker_ip, mute).await
        }
    }

    /// Inserts a playback session for testing purposes.
    ///
    /// This allows tests to set up coordinator state without going through
    /// the full playback start flow, enabling isolated testing of routing logic.
    #[cfg(test)]
    pub(crate) fn insert_test_session(&self, session: PlaybackSession) {
        self.sessions.insert(session);
    }

    /// Ends the session of `speaker_ip` in `stream_id` with nothing sent to
    /// the speaker, as a removal that holds no lock the caller holds would.
    #[cfg(test)]
    pub(crate) fn remove_test_session(&self, stream_id: &str, speaker_ip: &str) {
        self.sessions.remove(stream_id, speaker_ip);
    }

    /// The playback session store, for a test to hold a speaker's start lock.
    #[cfg(test)]
    pub(crate) fn session_store(&self) -> &Arc<PlaybackSessionStore> {
        &self.sessions
    }

    /// Creates a new audio stream with the specified output codec.
    ///
    /// # Arguments
    /// * `codec` - Output codec for HTTP Content-Type (what Sonos receives)
    /// * `audio_format` - Audio format configuration (sample rate, channels, bit depth)
    /// * `jitter_buffer_ms` - Jitter buffer size in milliseconds (0-1000, 0 is smoothing off)
    /// * `frame_duration_ms` - Frame duration in milliseconds for cadence timing
    /// * `low_delay` - Whether to play it with low delay, if its audio can be (see
    ///   [`StreamRegistry::create_stream`])
    ///
    /// Returns the stream ID on success. Broadcasts a `StreamEvent::Created` event.
    pub fn create_stream(
        &self,
        codec: AudioCodec,
        audio_format: AudioFormat,
        jitter_buffer_ms: u64,
        frame_duration_ms: u32,
        low_delay: bool,
    ) -> Result<String, TooManyStreams> {
        let stream_id = self.stream_registry.create_stream(
            codec,
            audio_format,
            jitter_buffer_ms,
            frame_duration_ms,
            low_delay,
        )?;

        // Broadcast stream created event
        self.emit_event(StreamEvent::Created {
            stream_id: stream_id.clone(),
            timestamp: now_millis(),
        });

        Ok(stream_id)
    }

    /// Start a capture-sourced stream. The source pushes frames directly
    /// via the [`StreamSinkBridge`], which converts Float32 → PCM16 and
    /// calls [`push_frame`].
    ///
    /// The wire format is dictated by the source, not the client: the codec
    /// is always PCM and the sample rate and channel count come from the
    /// format the source negotiated (so the source is started first, before
    /// the stream exists). Only `jitter_buffer_ms` and `low_delay` come from
    /// the client; `frame_duration_ms` must match the source's packet duration
    /// and is overridden with a warning when it does not.
    ///
    /// Returns a [`CaptureStreamSession`] with the stream ID, capture handle,
    /// and a `Notify` that fires when the first audio frame arrives.
    pub fn start_capture_stream(
        self: &Arc<Self>,
        source: Arc<dyn AudioSource>,
        jitter_buffer_ms: u64,
        frame_duration_ms: u32,
        low_delay: bool,
        metadata: Option<StreamMetadata>,
    ) -> Result<CaptureStreamSession, CaptureStreamError> {
        // The source negotiates its format on start, so start it against a
        // sink that drops audio until the stream is created and bound below.
        let sink = Arc::new(LateBoundSink::default());
        let handle = source.start(Arc::clone(&sink) as Arc<dyn AudioSink>)?;

        let source_format = source.format();
        if !matches!(source_format.channels, 1 | 2) {
            handle.stop_and_wait();
            return Err(CaptureStreamError::UnsupportedChannels(
                source_format.channels,
            ));
        }
        // The bridge converts whatever the source delivers to PCM16.
        let audio_format = AudioFormat::new(source_format.sample_rate, source_format.channels, 16);

        if frame_duration_ms != CAPTURE_PACKET_DURATION_MS {
            log::warn!(
                "[Capture] Client frame duration {}ms does not match the {}ms capture packet; using {}ms",
                frame_duration_ms,
                CAPTURE_PACKET_DURATION_MS,
                CAPTURE_PACKET_DURATION_MS
            );
        }
        let frame_duration_ms = CAPTURE_PACKET_DURATION_MS;

        let stream_id = match self.create_stream(
            AudioCodec::Pcm,
            audio_format,
            jitter_buffer_ms,
            frame_duration_ms,
            low_delay,
        ) {
            Ok(id) => id,
            Err(e) => {
                handle.stop_and_wait();
                return Err(e.into());
            }
        };

        if let Some(meta) = metadata {
            self.update_metadata(&stream_id, meta);
        }

        let backfill_cap_ms = if self.is_low_delay(&stream_id) {
            // From there on the live edge sends silence itself. Left to it, a
            // shorter loss would take about a second to make good, and the
            // speaker has no reserve for that.
            STOPPED_AFTER_MS as u64
        } else {
            // A long source pause then costs at most one jitter buffer of
            // extra latency.
            jitter_buffer_ms
        };
        let ready_notify = Arc::new(Notify::new());
        let bridge = Arc::new(StreamSinkBridge::new(
            stream_id.clone(),
            Arc::clone(self),
            Arc::clone(&ready_notify),
            &audio_format,
            backfill_cap_ms,
        ));
        let sounded = Arc::clone(&bridge.sounded);
        sink.bind(bridge);

        log::info!(
            "[Capture] Started {} for stream {} (source {:?}, wire {:?})",
            source.name(),
            stream_id,
            source_format,
            audio_format,
        );

        Ok(CaptureStreamSession {
            stream_id,
            handle,
            ready_notify,
            sounded,
        })
    }

    /// Removes a stream and cleans up all associated playback sessions.
    ///
    /// Returns the speaker IPs that were playing this stream (for caller to send
    /// SOAP commands if needed).
    ///
    /// Broadcasts a `StreamEvent::Ended` event.
    ///
    /// Note: This is the sync version used by `StreamGuard::drop()`. For graceful
    /// cleanup that also stops the speakers, use `remove_stream_async()`.
    pub fn remove_stream(&self, stream_id: &str) -> Vec<String> {
        self.legacy_extras.lock().remove(stream_id);
        // Find and remove ALL playback sessions for this stream (multi-group support)
        let speaker_ips = self.sync_group.end_all_sessions(stream_id);

        self.stream_registry.remove_stream(stream_id);

        self.emit_ended(stream_id);

        speaker_ips
    }

    /// Removes a stream with graceful speaker cleanup.
    ///
    /// This is the preferred method for stream removal. Runs under the
    /// regroup lock (see [`SyncGroupManager::stop_streams`]), so a cast start
    /// still joining rooms finishes first and its rooms are stopped too.
    ///
    /// Speaker stop/switch failures are logged but don't prevent cleanup.
    pub async fn remove_stream_async(&self, stream_id: &str) {
        self.remove_streams(&[stream_id.to_string()], None).await;
    }

    /// Starts every cast this companion leads again on the route the
    /// household is on now, and tells each stream's client its cast moved.
    ///
    /// For a household whose Sonos UPnP was switched off mid-cast: the audio
    /// plays on, but port 1400 refuses every command, so the cast could not
    /// be stopped, continued or kept in sync. Each coordinator's stream is
    /// loaded again over port 1443, from the live edge (a skip of about the
    /// head start); its rooms follow it as a group does. A cast that cannot
    /// move (FLAC, or a speaker that refuses or never asks for it) is ended with
    /// [`SpeakerRemovalReason::MoveFailed`], so its client says why. So is a
    /// paused one: a load always plays, and one left as it is could not be
    /// resumed.
    pub async fn rehome_casts(&self) {
        let coordinators: Vec<PlaybackSession> = self
            .sessions
            .all_sessions()
            .into_iter()
            .filter(|s| s.role == GroupRole::Coordinator)
            .collect();
        let mut moved: Vec<(PlaybackSession, Instant)> = Vec::new();
        let mut failed: Vec<(String, String)> = Vec::new();
        for session in coordinators {
            // As every start does: under the speaker's start lock, for the
            // session as it stands once the lock is held.
            let _start = self
                .sessions
                .lock_speaker_start(&session.stream_id, &session.speaker_ip)
                .await;
            let Some(session) = self
                .sessions
                .get(&session.stream_id, &session.speaker_ip)
                .filter(|s| s.role == GroupRole::Coordinator)
            else {
                continue;
            };
            let Some(stream) = self.stream_registry.get_stream(&session.stream_id) else {
                continue;
            };
            if self.is_paused(&session.speaker_ip).await {
                log::info!(
                    "[Stream] Ending stream={} speaker={}: paused, so not moved to port 1443",
                    session.stream_id,
                    session.speaker_ip
                );
                failed.push((session.stream_id.clone(), session.speaker_ip.clone()));
                continue;
            }
            let metadata = stream.metadata.read().clone();
            let artwork_url = self.network.url_builder().artwork_url();
            let since = Instant::now();
            self.sessions
                .note_starting(&session.speaker_ip, &session.stream_url);
            match self
                .sonos
                .play_uri(
                    &session.speaker_ip,
                    &session.stream_url,
                    session.codec,
                    &stream.audio_format,
                    Some(&metadata),
                    &artwork_url,
                )
                .await
            {
                Ok(())
                    if self
                        .sessions
                        .get(&session.stream_id, &session.speaker_ip)
                        .is_none() =>
                {
                    // Stopped while it moved: end what the move started.
                    let _ = self.sonos.stop(&session.speaker_ip).await;
                }
                Ok(()) => {
                    log::info!(
                        "[Stream] Moved stream={} speaker={} to port 1443",
                        session.stream_id,
                        session.speaker_ip
                    );
                    moved.push((session, since));
                }
                Err(e) => {
                    log::warn!(
                        "[Stream] Could not move stream={} speaker={} to port 1443: {}",
                        session.stream_id,
                        session.speaker_ip,
                        e
                    );
                    failed.push((session.stream_id.clone(), session.speaker_ip.clone()));
                }
            }
        }
        let streams: HashSet<&String> = moved.iter().map(|(s, _)| &s.stream_id).collect();
        for stream_id in streams {
            self.emit_event(StreamEvent::CastMoved {
                stream_id: stream_id.clone(),
                timestamp: now_millis(),
            });
        }
        // Only now: a client told a cast ended before it hears it moved would
        // take it to play on.
        for (session, since) in moved {
            self.sync_group
                .note_leader_moved(&session.stream_id, &session.speaker_ip, since);
        }
        // A cast that could not move would play on with nothing able to
        // stop, continue or sync it: it is ended, and its client told why.
        // Out of the loop, so no start lock is held while it stops.
        for (stream_id, speaker_ip) in failed {
            self.sync_group
                .end_cast(&stream_id, &speaker_ip, SpeakerRemovalReason::MoveFailed)
                .await;
            self.forget_legacy_if_ended(&stream_id);
        }
    }

    /// Whether the speaker is paused: as it says now, or as last recorded
    /// if it does not say.
    async fn is_paused(&self, speaker_ip: &str) -> bool {
        let state = match cut_off::ask(self.sonos.get_transport_info(speaker_ip)).await {
            Some(Ok(state)) => Some(self.sync_group.cast_reads(speaker_ip, state, None)),
            _ => self
                .sonos_state
                .transport_states
                .get(speaker_ip)
                .map(|s| *s),
        };
        state == Some(TransportState::Paused)
    }

    /// Ends `stream_ids` with graceful speaker cleanup, in one pass under the
    /// regroup lock; with `budget`, the speaker calls are cut off that long
    /// after the lock is held.
    async fn remove_streams(&self, stream_ids: &[String], budget: Option<std::time::Duration>) {
        self.sync_group.stop_streams(stream_ids, budget).await;
        for stream_id in stream_ids {
            self.legacy_extras.lock().remove(stream_id);
            self.emit_ended(stream_id);
        }
    }

    /// Tells everyone that a stream has ended.
    fn emit_ended(&self, stream_id: &str) {
        self.emit_event(StreamEvent::Ended {
            stream_id: stream_id.to_string(),
            timestamp: now_millis(),
        });
    }

    /// Gets a stream by ID.
    pub fn get_stream(&self, id: &str) -> Option<Arc<StreamState>> {
        self.stream_registry.get_stream(id)
    }

    /// Pushes an audio frame to a stream.
    ///
    /// Returns `Some(true)` if this was the first frame (stream just became ready),
    /// `Some(false)` if the stream exists but this wasn't the first frame,
    /// `None` if the stream was not found.
    pub fn push_frame(&self, stream_id: &str, data: Bytes) -> Option<bool> {
        self.stream_registry
            .get_stream(stream_id)
            .map(|stream| stream.push_frame(data))
    }

    /// Updates metadata for a stream.
    pub fn update_metadata(&self, stream_id: &str, metadata: StreamMetadata) {
        log::debug!("[Stream] Metadata of stream {stream_id}: {metadata:?}");
        if let Some(stream) = self.stream_registry.get_stream(stream_id) {
            if stream.update_metadata(metadata) {
                self.now_playing.send_replace(());
            }
        }
    }

    /// Returns what each stream plays, by stream id. It names what people
    /// listen to, so it is for this computer's own window: no client of the
    /// API is sent another's.
    #[must_use]
    pub fn now_playing(&self) -> HashMap<String, NowPlaying> {
        self.stream_registry
            .list_stream_ids()
            .into_iter()
            .filter_map(|id| {
                let playing = self.stream_registry.get_stream(&id)?.now_playing();
                Some((id, playing))
            })
            .collect()
    }

    /// Follows [`Self::now_playing`]: marked at every change of a title. A
    /// stream's end is told by its own events.
    #[must_use]
    pub fn watch_now_playing(&self) -> watch::Receiver<()> {
        self.now_playing.subscribe()
    }

    /// Sets each room's start level before a cast starts on `speaker_ips`
    /// (see [`super::start_volume`]).
    ///
    /// Call it before [`Self::start_playback_multi`], so the level is in place
    /// before any group is joined or anything plays. A speaker already playing
    /// `stream_id` is skipped: a repeated `START_PLAYBACK` is a resume, and a
    /// resume never changes the volume. Nothing is set for a stream that no
    /// longer exists: the start that follows refuses it, and a room's volume
    /// is not changed for a cast that will not play there.
    pub(crate) async fn apply_start_volume(
        &self,
        sonos: &dyn crate::sonos::traits::SonosVolumeControl,
        stream_id: &str,
        speaker_ips: &[String],
        request: &super::start_volume::StartVolumeRequest,
    ) {
        if request.is_noop() {
            return;
        }
        if self.get_stream(stream_id).is_none() {
            log::info!("[Volume] Stream {stream_id} not found; no start level set");
            return;
        }
        let starting: Vec<String> = speaker_ips
            .iter()
            .filter(|ip| self.sessions.get(stream_id, ip).is_none())
            .cloned()
            .collect();
        super::start_volume::apply_start_volume(sonos, &self.sonos_state, &starting, request).await;
    }

    /// The stream URL and artwork URL to hand `speaker_ips` for `stream_id`.
    ///
    /// Never hands a speaker a URL on an address it cannot reach when one it
    /// can is available. The artwork URL was built by the caller from the
    /// same address, so it follows the stream URL across the switch.
    fn speaker_urls(
        &self,
        stream_id: &str,
        speaker_ips: &[String],
        artwork_url: &str,
    ) -> (String, String) {
        let old_base = self.network.url_builder().base_url();
        let target_ips: Vec<Ipv4Addr> = speaker_ips
            .iter()
            .filter_map(|ip| ip.parse().ok())
            .collect();
        let artwork_url = match self.network.prefer_address_reachable_from(&target_ips) {
            Some(_) => rebase_local_url(
                artwork_url,
                &old_base,
                &self.network.url_builder().base_url(),
            ),
            None => artwork_url.to_string(),
        };
        (
            self.network.url_builder().stream_url(stream_id),
            artwork_url,
        )
    }

    /// The UUID of the room leading `stream_id`'s running cast in `groups`
    /// (the grouping just read fresh): `Ok(None)` when the stream has no
    /// coordinator session. A session's room is found by its recorded UUID,
    /// else by its IP, never from the cache, which can have dropped a
    /// speaker that just rebooted.
    ///
    /// # Errors
    /// When the stream has coordinator sessions but none of their rooms
    /// leads a group in `groups`: the cast was regrouped by someone else, or
    /// its leader cannot be found, and a second leader must not be made.
    fn cast_coordinator_uuid(
        &self,
        stream_id: &str,
        groups: &[ZoneGroup],
    ) -> Result<Option<String>, ()> {
        let leaders: Vec<_> = self
            .sessions
            .all_sessions()
            .into_iter()
            .filter(|s| s.stream_id == stream_id && s.role == GroupRole::Coordinator)
            .collect();
        if leaders.is_empty() {
            return Ok(None);
        }
        leaders
            .iter()
            .find_map(|s| {
                groups
                    .iter()
                    .find(|g| is_session_room(s, &g.coordinator_uuid, &g.coordinator_ip))
            })
            .map(|g| Some(g.coordinator_uuid.clone()))
            .ok_or(())
    }

    /// Places the rooms once more for `stream_id`, whose leader leads no group
    /// with the rooms where they say they are (`said`). This time the leader too
    /// is where it says it is. Returns the groups and the leader's UUID. `groups`
    /// was read from the speaker at `answered` (`None` for the cache).
    ///
    /// A room the leader has just left can list it in its group for many
    /// seconds (20 s, 2026-12-19), while the leader knows it leads its own. The
    /// leader is asked now if `said` has no answer from it: it was not asked
    /// before, as it is neither chosen nor listed with a chosen room, or it was
    /// too slow, and is given longer here.
    ///
    /// # Errors
    /// [`LeaderUnplaced::Restarting`] when the leader answers but `groups` has
    /// it nowhere, as just after it restarted. Otherwise
    /// [`LeaderUnplaced::Changed`], which names the speaker that has the leader
    /// leading no group: the leader itself, or the one at `answered` when the
    /// leader does not answer.
    async fn as_the_leader_sees_it(
        &self,
        stream_id: &str,
        groups: &[ZoneGroup],
        answered: Option<String>,
        mut said: HashMap<String, ZoneGroup>,
    ) -> Result<(Vec<ZoneGroup>, Option<String>), LeaderUnplaced> {
        let first = answered.as_deref().unwrap_or("the cached grouping");
        let leads_none =
            |by: &str| LeaderUnplaced::Changed(format!("it leads no group, as {by} reports it"));
        let Some(leader) = self.cast_leader(stream_id) else {
            return Err(leads_none(first));
        };
        let leader_ip = &leader.speaker_ip;
        let own = match said.remove(leader_ip) {
            Some(own) => Some(vec![own]),
            None => self.sync_group.read_groups_from(leader_ip).await,
        };
        let own = own.ok_or_else(|| leads_none(first))?;
        // It has just restarted, even when it lists itself leading its own group.
        if answered.is_some() && !lists_room(groups, &leader) {
            return Err(LeaderUnplaced::Restarting(first.to_string()));
        }
        let led = own
            .into_iter()
            .find(|g| is_session_room(&leader, &g.coordinator_uuid, &g.coordinator_ip))
            .ok_or_else(|| leads_none(leader_ip))?;
        said.insert(led.coordinator_ip.clone(), led);
        let placed = as_rooms_say(groups, &said);
        let cast = self
            .cast_coordinator_uuid(stream_id, &placed)
            .map_err(|()| leads_none(first))?;
        log::info!(
            "[Regroup] {first} has the leader of stream {stream_id} in another group; \
             {leader_ip} reports it leads its own, so the cast goes by that"
        );
        Ok((placed, cast))
    }

    /// Whether `stream_id` is a low-delay stream.
    fn is_low_delay(&self, stream_id: &str) -> bool {
        self.stream_registry.is_low_delay(stream_id)
    }

    /// The name of the way `leader` starts to play a cast to `rooms` now: what
    /// it holds when it plays differs with the route it is told over, the
    /// speakers bonded to it, the rooms in its group by then, and the audio's
    /// `sample_rate`, as it waits for a number of bytes.
    ///
    /// Each room is asked itself (see [`SyncGroupManager::own_groups`]). `None`
    /// unless all of them answer and agree with the leader: a speaker taken for
    /// one that holds more than it does would fall silent.
    async fn start_name(
        &self,
        leader: &RoomRef,
        rooms: &[&RoomRef],
        sample_rate: u32,
    ) -> Option<String> {
        let members = self
            .sync_group
            .read_groups_from(&leader.ip)
            .await?
            .into_iter()
            .find(|group| group.coordinator_uuid == leader.uuid)?
            .members;
        let listed = |uuid: &str| members.iter().any(|member| member.uuid == uuid);
        if !listed(&leader.uuid) {
            return None;
        }
        // The speakers bonded to a room answer for themselves no more than for
        // it.
        let others: BTreeMap<&str, &str> = members
            .iter()
            .filter(|member| !member.invisible)
            .map(|member| (member.uuid.as_str(), member.ip.as_str()))
            .chain(
                rooms
                    .iter()
                    .map(|room| (room.uuid.as_str(), room.ip.as_str())),
            )
            .filter(|(uuid, _)| *uuid != leader.uuid)
            .collect();
        let ips: Vec<String> = others.values().map(|ip| (*ip).to_string()).collect();
        let own = self.sync_group.own_groups(&ips).await;
        let agree = others.iter().all(|(uuid, ip)| {
            own.get(*ip)
                .is_some_and(|g| (g.coordinator_uuid == leader.uuid) == listed(uuid))
        });
        if !agree {
            return None;
        }

        let sorted = |mut uuids: Vec<&str>| {
            uuids.sort_unstable();
            uuids.join("+")
        };
        Some(format!(
            "{} at {sample_rate} Hz over {}, with {}, for {}",
            leader.uuid,
            if self.sync_group.is_lan() {
                "LAN"
            } else {
                "UPnP"
            },
            sorted(members.iter().map(|member| member.uuid.as_str()).collect()),
            sorted(rooms.iter().map(|room| room.uuid.as_str()).collect()),
        ))
    }

    /// The session of the room leading `stream_id`'s cast, if it has one.
    fn cast_leader(&self, stream_id: &str) -> Option<PlaybackSession> {
        self.sessions
            .all_sessions()
            .into_iter()
            .find(|s| s.stream_id == stream_id && s.role == GroupRole::Coordinator)
    }

    /// Waits, with the regroup lock not held, for the speaker at `by` to
    /// list `stream_id`'s leader in a group again after a restart. Only `by`
    /// is asked, each [`LEADER_RESTART_POLL`], until its grouping lists the
    /// leader, it does not answer, the stream ends, the start is abandoned,
    /// or `deadline`.
    async fn await_leader_listed(&self, stream_id: &str, by: &str, deadline: tokio::time::Instant) {
        loop {
            tokio::time::sleep_until(
                deadline.min(tokio::time::Instant::now() + LEADER_RESTART_POLL),
            )
            .await;
            if tokio::time::Instant::now() >= deadline || abandoned() {
                return;
            }
            let Some(leader) = self.cast_leader(stream_id) else {
                return;
            };
            match self.sync_group.read_groups_from(by).await {
                Some(groups) if !lists_room(&groups, &leader) => {}
                _ => return,
            }
        }
    }

    /// Sets where the household's grouping is read fresh before a regroup.
    pub fn set_topology_source(&mut self, topology: Arc<dyn crate::sonos::traits::SonosTopology>) {
        self.sync_group.set_topology_source(topology);
    }

    /// Sets where a room's own level is read as it joins a cast (see
    /// [`SyncGroupManager::set_volume_source`]).
    pub fn set_volume_source(&mut self, volume: Arc<dyn crate::sonos::traits::SonosVolumeControl>) {
        self.sync_group.set_volume_source(volume);
    }

    /// [`Self::cast_rooms`]. If a Play for a running cast, a request that names
    /// the room leading it, fails on that room, the room is checked: often
    /// nothing else finds one that lost power while the cast was paused. If it
    /// is lost, another of the rooms plays the cast, or it ends (see
    /// [`Self::check_leader`]). The results do not wait for the check; clients
    /// hear of its outcome as of any lost leader.
    pub(crate) async fn start_rooms(
        self: &Arc<Self>,
        request: RoomsRequest<'_>,
        start_levels: Option<StartLevels<'_>>,
    ) -> Vec<PlaybackResult> {
        let stream_id = request.stream_id;
        // A request that leaves the leader out only adds rooms: a paused cast
        // stays paused.
        let play = self
            .cast_leader(stream_id)
            .filter(|leader| {
                let mut named = request.rooms.iter().zip(request.room_ips);
                named.any(|(uuid, ip)| is_session_room(leader, uuid, ip))
            })
            .map(|leader| (leader.speaker_ip, self.sync_group.play_asked(stream_id)));
        let mut leader_failed = false;
        let results = self
            .cast_rooms(request, start_levels, &mut leader_failed)
            .await;
        if let Some((leader_ip, asked)) = play.filter(|_| leader_failed && !abandoned()) {
            self.check_leader_that_failed(stream_id, &leader_ip, asked);
        }
        results
    }

    /// Plays a stream on exactly the rooms named, as one Sonos group (see
    /// [`super::regroup`] for how the group is chosen).
    ///
    /// Under the regroup lock, with the grouping read fresh and put right by
    /// what its rooms say of themselves:
    ///
    /// 1. The coordinator leaves a group of other rooms if it is in one, its
    ///    start level and those of the chosen rooms already in its group are
    ///    set, and it is given the stream. If that fails, nothing else has
    ///    been touched and every room is reported as failed.
    /// 2. Every other room, in parallel: it leaves its group if it is in
    ///    one, its start level is set, and it joins the coordinator. A room
    ///    that fails is reported on its own; the rest play on.
    ///
    /// No group volume is ever set and no satellite is ever named. Each room
    /// that left a group of other rooms records that group on its session.
    /// Results come back one per room, keyed by the room's own IP, the
    /// coordinator first. `leader_failed` is set if the room leading the running
    /// cast is what failed: it could not be found leading, or did not resume.
    async fn cast_rooms(
        &self,
        request: RoomsRequest<'_>,
        start_levels: Option<StartLevels<'_>>,
        leader_failed: &mut bool,
    ) -> Vec<PlaybackResult> {
        let RoomsRequest {
            stream_id,
            rooms,
            room_ips,
            metadata,
            artwork_url,
        } = request;
        let named = |uuid: &str| {
            rooms
                .iter()
                .position(|r| r == uuid)
                .and_then(|i| room_ips.get(i).cloned())
                .unwrap_or_else(|| uuid.to_string())
        };
        if rooms.is_empty() {
            return vec![];
        }
        let fail_all = |error: &str| -> Vec<PlaybackResult> {
            rooms
                .iter()
                .map(|uuid| failed(&named(uuid), error))
                .collect()
        };
        let not_found = format!("Stream not found: {stream_id}");
        let Some(stream_state) = self.get_stream(stream_id) else {
            log::warn!(
                "[Regroup] Stream {} not found, refusing playback on {} room(s)",
                stream_id,
                rooms.len()
            );
            return fail_all(&not_found);
        };
        let codec = stream_state.codec;
        let audio_format = stream_state.audio_format;

        // Counted from when a restart is first seen, not from the first try
        // for the lock, so time spent behind another regroup is not lost.
        let mut restart_deadline = None;
        let mut waited_for_route = false;
        let (_regroup, groups, cast) = loop {
            let regroup = self.sync_group.lock_regroup().await;
            // A Stop that held the lock ahead of this start has ended the stream.
            if self.get_stream(stream_id).is_none() {
                log::warn!("[Regroup] Stream {stream_id} ended before its rooms could be cast");
                return fail_all(&not_found);
            }
            // Stopped while it waited: it must not take a room from another cast.
            if abandoned() {
                return fail_all("The cast was stopped");
            }
            // A running cast led by a room this one takes plays on in its other
            // rooms; the grouping below is read once it has been handed on.
            self.sync_group.hand_on_taken(stream_id, room_ips).await;
            // A plan made from a stale cache could tell a room that now leads
            // others to join, so with no fresh grouping nothing moves.
            let (groups, answered) = match self.sync_group.read_groups_answered(room_ips).await {
                Ok(read) => read,
                Err(GroupsUnread::UpnpDisabled) if !waited_for_route => {
                    // UPnP may have been switched off since the last refresh:
                    // the start begins again once the household is found on
                    // port 1443. As below, a Stop is not held up meanwhile.
                    waited_for_route = true;
                    drop(regroup);
                    if self.sync_group.has_route_after_refusal().await && !abandoned() {
                        continue;
                    }
                    return fail_all(SPEAKERS_UPNP_DISABLED);
                }
                Err(unread) => {
                    log::warn!(
                        "[Regroup] No speaker reported the grouping; not casting {stream_id}"
                    );
                    return fail_all(match unread {
                        GroupsUnread::UpnpDisabled => SPEAKERS_UPNP_DISABLED,
                        GroupsUnread::NoAnswer => SPEAKER_NOT_ANSWERING,
                    });
                }
            };
            let said = self
                .sync_group
                .own_groups_for_start(&groups, answered.as_deref(), rooms)
                .await;
            let placed = as_rooms_say(&groups, &said);
            // A running cast whose coordinator no longer leads a group has
            // been regrouped by someone else: nothing joins it, and no second
            // coordinator is made for the stream. The coordinator's own word
            // decides that, and `said` may not have it: only the chosen rooms
            // and those listed with one were asked, and not for long.
            let unplaced = match self.cast_coordinator_uuid(stream_id, &placed) {
                Ok(cast) => break (regroup, placed, cast),
                Err(()) => match self
                    .as_the_leader_sees_it(stream_id, &groups, answered, said)
                    .await
                {
                    Ok((groups, cast)) => break (regroup, groups, cast),
                    Err(unplaced) => unplaced,
                },
            };
            let by = match unplaced {
                LeaderUnplaced::Changed(why) => {
                    log::warn!("[Regroup] The coordinator of stream {stream_id}: {why}");
                    *leader_failed = true;
                    return fail_all("The cast's group has changed");
                }
                LeaderUnplaced::Restarting(_) if abandoned() => {
                    log::info!(
                        "[Regroup] Not adding to stream {stream_id}: nobody is waiting for it"
                    );
                    return fail_all("The cast was stopped");
                }
                LeaderUnplaced::Restarting(by) => by,
            };
            let deadline = *restart_deadline
                .get_or_insert_with(|| tokio::time::Instant::now() + LEADER_RESTART_WAIT);
            if tokio::time::Instant::now() >= deadline {
                log::warn!(
                    "[Regroup] {by} lists the coordinator of stream {stream_id} in no group \
                     yet, as after a restart, and the wait is over"
                );
                return fail_all("The room leading the cast is still starting up");
            }
            // A leader that has just restarted is not listed by other rooms
            // until they take it back, though it may list itself already. The
            // wait is made with the lock let go, so a Stop is not held up
            // behind it, and the start begins again under the lock once `by`
            // lists the leader.
            log::info!(
                "[Regroup] The leader of stream {stream_id} answers but {by} lists it in no \
                 group, as just after a restart; waiting for it to be listed"
            );
            drop(regroup);
            self.await_leader_listed(stream_id, &by, deadline).await;
        };
        let plan = match plan_regroup(rooms, &groups, cast.as_deref()) {
            Ok(plan) => plan,
            Err(e) => {
                log::warn!("[Regroup] No room to play for stream {stream_id}: {e:?}");
                return fail_all("Room not found");
            }
        };
        log::info!(
            "[Regroup] Stream {}: coordinator {} (leaves its group: {}), stay {:?}, join {:?}",
            stream_id,
            plan.coordinator.ip,
            plan.coordinator_leaves,
            plan.stay.iter().map(|r| &r.ip).collect::<Vec<_>>(),
            plan.join.iter().map(|j| &j.room.ip).collect::<Vec<_>>()
        );

        let plan_rooms: Vec<&RoomRef> = std::iter::once(&plan.coordinator)
            .chain(plan.stay.iter())
            .chain(plan.join.iter().map(|j| &j.room))
            .collect();
        let all_ips: Vec<String> = plan_rooms.iter().map(|r| r.ip.clone()).collect();
        let (stream_url, artwork_url) = self.speaker_urls(stream_id, &all_ips, artwork_url);
        // Each room's old group, decided once before any call: a room taken
        // over from another stream records nothing, since that group was
        // another cast's (and a later failure must not put it back there).
        let snapshots: HashMap<String, OldGroup> = plan_rooms
            .iter()
            .filter(|room| {
                self.sessions
                    .find_other_stream(&room.ip, stream_id)
                    .is_none()
            })
            .filter_map(|room| {
                plan.snapshots
                    .get(&room.uuid)
                    .map(|old| (room.uuid.clone(), old.clone()))
            })
            .collect();
        let snapshot = |room: &RoomRef| snapshots.get(&room.uuid).cloned();
        let starting = |room: &RoomRef| self.sessions.get(stream_id, &room.ip).is_none();
        let coordinator = plan.coordinator.clone();

        // The rooms already in the coordinator's group play the moment it
        // does, so their levels go in with its own: after it leaves any
        // group and before it is given the stream.
        let stay_levels: Vec<(String, String)> = plan
            .stay
            .iter()
            .filter(|room| starting(room))
            .map(|room| (room.uuid.clone(), room.ip.clone()))
            .collect();

        let mut first: Vec<PlaybackResult> = Vec::new();
        if plan.coordinator_chosen {
            // A resume sets no level on the coordinator and returns before
            // any level is set, so its group's new rooms get theirs here.
            let resume = !starting(&coordinator);
            let level_rooms = if resume {
                if let Some(levels) = start_levels {
                    levels.apply(&stay_levels).await;
                }
                Vec::new()
            } else {
                std::iter::once((coordinator.uuid.clone(), coordinator.ip.clone()))
                    .chain(stay_levels)
                    .collect()
            };
            let since = Instant::now();
            let outcome = self
                .start_single(SinglePlaybackParams {
                    speaker_ip: &coordinator.ip,
                    speaker_uuid: Some(&coordinator.uuid),
                    stream_id,
                    stream_url: &stream_url,
                    codec,
                    audio_format: &audio_format,
                    artwork_url: &artwork_url,
                    metadata,
                    leave_first: plan.coordinator_leaves,
                    rooms: &plan_rooms,
                    start_levels,
                    level_rooms,
                    old_group: snapshot(&coordinator),
                })
                .await;
            let started = outcome.result.success;
            let left_group = outcome.left_group;
            let told = outcome.told;
            first.push(outcome.result);
            if !started {
                log::warn!(
                    "[Regroup] Coordinator {} failed to start; no other room touched",
                    coordinator.ip
                );
                if let (true, Some(old)) = (left_group, snapshot(&coordinator)) {
                    self.sync_group
                        .put_back_after_failed_start(
                            &[(coordinator.ip.clone(), old)],
                            &HashSet::new(),
                        )
                        .await;
                }
                let why = if resume {
                    "Coordinator failed to resume"
                } else {
                    "Coordinator failed to start"
                };
                let others = plan
                    .stay
                    .iter()
                    .chain(plan.join.iter().map(|j| &j.room))
                    .map(|room| failed(&room.ip, why));
                first.extend(others);
                first.extend(
                    plan.unknown
                        .iter()
                        .map(|uuid| failed(&named(uuid), "Room not found")),
                );
                *leader_failed = resume;
                return first;
            }
            if told {
                self.sync_group
                    .note_leader_told(stream_id, &coordinator.ip, since);
            }
        } else if let Some(levels) = start_levels {
            levels.apply(&stay_levels).await;
        }

        let mut by_room: Vec<(String, PlaybackResult)> = Vec::new();
        for room in &plan.stay {
            let result = self.sync_group.adopt_room(
                &room.ip,
                &coordinator.ip,
                &coordinator.uuid,
                stream_id,
                codec,
                snapshot(room),
            );
            by_room.push((room.uuid.clone(), result));
        }

        // A room this cast already plays in that is no longer in its group.
        // A resume names every room of the cast, its leader too: such a room
        // was regrouped by someone else, so it is not pulled back, and its
        // session ends. A request that leaves the leader out adds rooms, and
        // a room added is wanted in the cast whatever session it has left
        // over (one that lost power and came back standing alone before the
        // household's report of it settled, 2026-12-22): that session ends,
        // and the room joins as any room added does, at its start level.
        let (gone, joining): (Vec<_>, Vec<_>) = plan
            .join
            .iter()
            .partition(|join| plan.coordinator_chosen && !starting(&join.room));
        for join in joining.iter().filter(|join| !starting(&join.room)) {
            self.sync_group
                .end_leftover_session(stream_id, &join.room.ip)
                .await;
        }
        for join in gone {
            self.sync_group
                .drop_regrouped_room(
                    stream_id,
                    &join.room.ip,
                    SpeakerRemovalReason::SourceChanged,
                )
                .await;
            by_room.push((
                join.room.uuid.clone(),
                failed(&join.room.ip, "Regrouped outside the cast"),
            ));
        }

        let joins = joining.iter().map(|join| {
            self.sync_group.join_room(JoinRoomRequest {
                room_uuid: &join.room.uuid,
                room_ip: &join.room.ip,
                coordinator_ip: &coordinator.ip,
                coordinator_uuid: &coordinator.uuid,
                stream_id,
                codec,
                leave_first: join.leave_first,
                start_levels: start_levels.filter(|_| starting(&join.room)),
                old_group: snapshot(&join.room),
            })
        });
        let outcomes = futures::future::join_all(joins).await;
        let mut stranded: Vec<(String, OldGroup)> = Vec::new();
        let mut cast_rooms: HashSet<String> = HashSet::new();
        cast_rooms.insert(coordinator.uuid.clone());
        for (join, outcome) in joining.iter().zip(outcomes) {
            if outcome.result.success {
                cast_rooms.insert(join.room.uuid.clone());
            } else if outcome.left_group {
                log::warn!(
                    "[Regroup] {} left its group but could not join the cast; putting it back",
                    join.room.ip
                );
                if let Some(old) = snapshot(&join.room) {
                    stranded.push((join.room.ip.clone(), old));
                }
            }
            by_room.push((join.room.uuid.clone(), outcome.result));
        }
        cast_rooms.extend(plan.stay.iter().map(|room| room.uuid.clone()));
        self.sync_group
            .put_back_after_failed_start(&stranded, &cast_rooms)
            .await;
        for uuid in &plan.unknown {
            by_room.push((uuid.clone(), failed(&named(uuid), "Room not found")));
        }
        let position = |uuid: &str| rooms.iter().position(|r| r == uuid).unwrap_or(usize::MAX);
        by_room.sort_by_key(|(uuid, _)| position(uuid));

        let joined = by_room.iter().any(|(_, result)| result.success);
        // Every room of a cast played as one Sonos group has its own level
        // followed and read as it enters, the coordinator's too: a cast to one
        // room included. A room that left its group to play alone has no
        // level of its own on record, and one standing alone whose first
        // event was lost has none either; nothing else would ever send one.
        if joined || plan.coordinator_chosen {
            self.sync_group.enter_stream_sync_session(stream_id).await;
        }
        if joined || plan.coordinator_leaves {
            self.sync_group.schedule_topology_refresh();
        }

        first.extend(by_room.into_iter().map(|(_, result)| result));
        first
    }

    /// Starts playback of a stream on multiple Sonos speakers.
    ///
    /// When `sync_speakers` is true and multiple speakers are selected (an
    /// older client), every room of the named speakers' Sonos groups is cast
    /// as one Sonos group, exactly as [`Self::start_rooms`] does.
    ///
    /// When `sync_speakers` is false, each speaker receives independent streams
    /// (may have slight audio drift between speakers).
    ///
    /// For single speakers, plays directly without grouping regardless of sync setting.
    ///
    /// Returns results for each speaker (best-effort: continues on individual failures).
    /// Each successful speaker gets a `StreamEvent::PlaybackStarted` event.
    ///
    /// # Arguments
    /// * `speaker_ips` - IP addresses of the Sonos speakers
    /// * `stream_id` - The stream ID to play
    /// * `metadata` - Optional initial metadata to display on Sonos
    /// * `artwork_url` - URL for album artwork in Sonos DIDL-Lite metadata
    /// * `sync_speakers` - Whether to synchronize multi-speaker playback
    pub async fn start_playback_multi(
        &self,
        speaker_ips: &[String],
        stream_id: &str,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
        sync_speakers: bool,
    ) -> Vec<PlaybackResult> {
        // Handle empty case
        if speaker_ips.is_empty() {
            return vec![];
        }

        // The codec and format decide the URI and metadata a speaker is given,
        // so a stream that no longer exists is refused, not guessed at.
        let Some(stream_state) = self.get_stream(stream_id) else {
            log::warn!(
                "[Playback] Stream {} not found, refusing playback on {} speaker(s)",
                stream_id,
                speaker_ips.len()
            );
            return speaker_ips
                .iter()
                .map(|speaker_ip| PlaybackResult {
                    speaker_ip: speaker_ip.clone(),
                    success: false,
                    stream_url: None,
                    error: Some(format!("Stream not found: {stream_id}")),
                })
                .collect();
        };
        let codec = stream_state.codec;
        let audio_format = stream_state.audio_format;
        // A cast that plays already was classed when it started: its resume
        // may name no rooms.
        if !self.sessions.has_sessions_for_stream(stream_id) {
            self.legacy_extras
                .lock()
                .entry(stream_id.to_string())
                .or_default();
        }

        let (stream_url, artwork_url) = self.speaker_urls(stream_id, speaker_ips, artwork_url);
        let artwork_url = artwork_url.as_str();

        let since = Instant::now();

        // Single speaker: no grouping needed, use direct playback
        if speaker_ips.len() == 1 {
            let outcome = self
                .start_single(SinglePlaybackParams::plain(
                    &speaker_ips[0],
                    stream_id,
                    &stream_url,
                    (codec, &audio_format),
                    artwork_url,
                    metadata,
                ))
                .await;
            return self.told(stream_id, since, vec![outcome]);
        }

        // Several speakers as one group: an older client names group
        // coordinators. Their groups' rooms are cast as one Sonos group, the
        // same way a cast that names its rooms is, so a coordinator that still
        // has members is never told to join, and the rooms are put back after.
        if sync_speakers {
            match self.legacy_rooms(speaker_ips) {
                Some(legacy) => {
                    log::info!(
                        "[Regroup] Synced start from an older client: {} speaker(s) as {} room(s)",
                        speaker_ips.len(),
                        legacy.rooms.len()
                    );
                    let results = self
                        .cast_rooms(
                            RoomsRequest {
                                stream_id,
                                rooms: &legacy.rooms,
                                room_ips: &legacy.room_ips,
                                metadata,
                                artwork_url,
                            },
                            None,
                            &mut false,
                        )
                        .await;
                    // That client knows only the speakers it named: it hears
                    // of those alone, and the rest of each group goes with
                    // its speaker when that one is removed.
                    let extras: HashMap<String, Vec<String>> = legacy
                        .stands_for
                        .into_iter()
                        .filter(|(_, others)| !others.is_empty())
                        .collect();
                    if !extras.is_empty() {
                        self.legacy_extras
                            .lock()
                            .entry(stream_id.to_string())
                            .or_default()
                            .extend(extras);
                    }
                    return results
                        .into_iter()
                        .filter(|r| speaker_ips.contains(&r.speaker_ip))
                        .collect();
                }
                None => log::warn!(
                    "[GroupSync] Cannot find every speaker's room, using independent streams for {} speakers",
                    speaker_ips.len()
                ),
            }
        } else {
            log::info!(
                "[GroupSync] Sync disabled, using independent streams for {} speakers",
                speaker_ips.len()
            );
        }

        // Independent playback: each speaker gets its own stream
        let futures: Vec<_> = speaker_ips
            .iter()
            .map(|speaker_ip| {
                self.start_single(SinglePlaybackParams::plain(
                    speaker_ip,
                    stream_id,
                    &stream_url,
                    (codec, &audio_format),
                    artwork_url,
                    metadata,
                ))
            })
            .collect();

        let outcomes = futures::future::join_all(futures).await;
        self.told(stream_id, since, outcomes)
    }

    /// Reports each speaker that was told to play `stream_id` as a leader
    /// (see [`SyncGroupManager::note_leader_told`]). Only once every start is
    /// done: a client told a cast ended before it hears it began would not
    /// know what ended.
    fn told(
        &self,
        stream_id: &str,
        since: Instant,
        outcomes: Vec<SingleOutcome>,
    ) -> Vec<PlaybackResult> {
        for SingleOutcome { result, .. } in outcomes.iter().filter(|o| o.told) {
            self.sync_group
                .note_leader_told(stream_id, &result.speaker_ip, since);
        }
        outcomes.into_iter().map(|o| o.result).collect()
    }

    /// The rooms an older client's synced start means: every room of each
    /// named speaker's Sonos group (a named coordinator stands for its whole
    /// group, as it always played), as UUIDs with their IPs. `None` when a
    /// speaker is not in the topology.
    fn legacy_rooms(&self, speaker_ips: &[String]) -> Option<LegacyRooms> {
        let groups = self.sonos_state.groups.read().clone();
        let all = super::start_volume::rooms(&groups);
        let mut legacy = LegacyRooms::default();
        for speaker_ip in speaker_ips {
            let leads: Vec<_> = all
                .iter()
                .filter(|room| &room.coordinator_ip == speaker_ip)
                .collect();
            let named: Vec<_> = if leads.is_empty() {
                all.iter().filter(|room| &room.ip == speaker_ip).collect()
            } else {
                leads
            };
            if named.is_empty() {
                return None;
            }
            let mut others = Vec::new();
            for room in named {
                if !legacy.rooms.contains(&room.uuid) {
                    legacy.rooms.push(room.uuid.clone());
                    legacy.room_ips.push(room.ip.clone());
                    if &room.ip != speaker_ip && !speaker_ips.contains(&room.ip) {
                        others.push(room.ip.clone());
                    }
                }
            }
            legacy.stands_for.push((speaker_ip.clone(), others));
        }
        Some(legacy)
    }

    /// Starts playback on a single speaker.
    ///
    /// The whole sequence (detect an existing stream on this speaker, stop it,
    /// play the new one, record the session) runs under this speaker's start
    /// lock, which it shares with the sync-group slave path so a slave join and
    /// a coordinator start on the same speaker cannot interleave. Starts on
    /// *other* speakers are unaffected.
    ///
    /// With `leave_first`, the speaker leaves its group before it is given
    /// the stream; if it cannot, nothing else is sent. Start levels are set
    /// after that and before the stream is given. A resume (the speaker
    /// already leads this stream) does neither.
    async fn start_single(&self, params: SinglePlaybackParams<'_>) -> SingleOutcome {
        let SinglePlaybackParams {
            speaker_ip,
            speaker_uuid,
            stream_id,
            stream_url,
            codec,
            audio_format,
            artwork_url,
            metadata,
            leave_first,
            rooms,
            start_levels,
            level_rooms,
            old_group,
        } = params;
        let outcome = |result: PlaybackResult, left_group: bool| SingleOutcome {
            told: result.success,
            result,
            left_group,
        };

        // Held until this function returns, on every path.
        let _start = self
            .sessions
            .lock_speaker_start(stream_id, speaker_ip)
            .await;

        log::debug!(
            "[Playback] start_single called: speaker={}, stream={}",
            speaker_ip,
            stream_id
        );

        let mut left_group = false;
        // The speaker leads a group of its own from here.
        self.sync_group.forget_move(speaker_ip);

        // Check if this exact (stream, speaker) pair already exists
        if let Some(existing) = self.sessions.get(stream_id, speaker_ip) {
            // If this is a Slave session, we need to reconfigure the transport.
            // A Slave's stream_url is x-rincon:... pointing to the coordinator.
            // To make this speaker an independent coordinator, we must:
            // 1. Detach from the current group
            // 2. Set the transport URI to the actual stream
            if existing.role == GroupRole::Slave {
                log::info!(
                    "[GroupSync] Promoting slave {} to coordinator for stream {} (was following {})",
                    speaker_ip,
                    stream_id,
                    existing.coordinator_ip.as_deref().unwrap_or("unknown")
                );

                // Best-effort leave_group - detach from coordinator
                match self.sonos.leave_group(speaker_ip).await {
                    Ok(()) => left_group = true,
                    Err(e) => log::warn!(
                        "[GroupSync] Failed to detach slave {} from group: {}",
                        speaker_ip,
                        e
                    ),
                }

                // Remove old slave session - coordinator session created below
                self.sessions.remove(stream_id, speaker_ip);

                // Fall through to play_uri setup below
            } else {
                // Coordinator session exists - check if Sonos is paused and needs a Play command.
                // This enables bi-directional control: user can resume from extension
                // after pausing from Sonos app.
                let told = match self.ensure_playing(speaker_ip).await {
                    Ok(told) => told,
                    Err(e) => {
                        log::warn!("Failed to resume playback on {}: {}", speaker_ip, e);
                        return outcome(failed(speaker_ip, start_error(&e)), false);
                    }
                };

                return SingleOutcome {
                    result: PlaybackResult {
                        speaker_ip: speaker_ip.to_string(),
                        success: true,
                        stream_url: Some(stream_url.to_string()),
                        error: None,
                    },
                    left_group: false,
                    told,
                };
            }
        }

        // Check if this speaker is already playing a DIFFERENT stream.
        // If so, we must explicitly stop the old playback first to avoid race conditions.
        // Without an explicit stop, Sonos may not cleanly switch sources when receiving
        // a new SetAVTransportURI while still consuming an active HTTP stream.
        let existing_session = self.sessions.find_other_stream(speaker_ip, stream_id);

        if let Some((old_key, old_session)) = existing_session {
            let old_stream_id = old_session.stream_id.clone();
            let old_role = old_session.role;
            log::info!(
                "Speaker {} switching from stream {} to {} - stopping old playback first",
                speaker_ip,
                old_stream_id,
                stream_id
            );

            // Remove old session
            self.sessions
                .remove(&old_key.stream_id, &old_key.speaker_ip);
            // The speaker may report the stop for the old stream only after
            // the new one has started; that report is ours, not a takeover.
            self.sessions.supersede(&old_session);

            if old_role == GroupRole::Slave {
                // A room following another cast's coordinator leaves its
                // group; that cast plays on in its other rooms. Its
                // transport is its group's, so a Stop is not ours to send.
                match self.sonos.leave_group(speaker_ip).await {
                    Ok(()) => left_group = true,
                    Err(e) => log::warn!("Failed to unjoin {} from its cast: {}", speaker_ip, e),
                }
            } else if let Err(e) = self.sonos.stop(speaker_ip).await {
                // Best-effort stop - ignore errors (speaker might already be stopped)
                log::warn!("Failed to stop old playback on {}: {}", speaker_ip, e);
            }

            // Emit PlaybackStopped for the old stream so the displaced client
            // cleans up — and can tell the user the speaker was taken over
            // rather than showing a generic "playback stopped".
            self.emit_event(StreamEvent::PlaybackStopped {
                stream_id: old_stream_id,
                speaker_ip: speaker_ip.to_string(),
                reason: Some(SpeakerRemovalReason::SpeakerTakenOver),
                timestamp: now_millis(),
            });
        }

        // A room that shares a Sonos group with rooms not in the cast leaves
        // it first; if it cannot, it is left as it was.
        if leave_first && !left_group {
            if let Err(e) = self.sonos.leave_group(speaker_ip).await {
                log::warn!(
                    "[Regroup] {} could not leave its Sonos group: {}",
                    speaker_ip,
                    e
                );
                self.sessions.clear_superseded(speaker_ip);
                return outcome(failed(speaker_ip, start_error(&e)), false);
            }
            left_group = true;
        }

        // The start level goes in before the speaker is given the stream.
        if let Some(levels) = start_levels {
            levels.apply(&level_rooms).await;
        }

        // Asked only now, as the speaker may have left a group on the way here.
        // A room that is switched off would hold the start up for seconds.
        let start = match rooms.iter().find(|room| room.ip == speaker_ip) {
            Some(leader) if self.is_low_delay(stream_id) => {
                let name = self.start_name(leader, rooms, audio_format.sample_rate);
                tokio::time::timeout(FRESH_TOPOLOGY_HEAD_START, name).await
            }
            _ => Ok(None),
        };

        // The client that asked for this start has gone (see
        // `run_abandonable`): nothing has been given to the speaker yet, so
        // stopping here leaves it as a failed `play_uri` would.
        if abandoned() {
            log::info!(
                "[Playback] Not starting {} on {}: nobody is waiting for it",
                stream_id,
                speaker_ip
            );
            self.sessions.clear_superseded(speaker_ip);
            return outcome(failed(speaker_ip, "The cast was stopped"), left_group);
        }

        log::info!("Starting playback: {} -> {}", speaker_ip, stream_url);

        self.sessions.note_starting(speaker_ip, stream_url);
        // Before the speaker is asked: it can fetch the stream before it answers.
        self.low_delay_starts.remove(speaker_ip);
        if let Ok(Some(name)) = start {
            self.low_delay_starts
                .insert(speaker_ip.to_string(), (stream_id.to_string(), name));
        }
        let since = Instant::now();
        let given = self
            .sonos
            .set_uri(
                speaker_ip,
                stream_url,
                codec,
                audio_format,
                metadata,
                artwork_url,
            )
            .await;
        // Whether Play went unanswered with the stream never requested: a
        // speaker can hold its answer back while it tries to connect.
        let mut never_fetched = false;
        let played = match given {
            Ok(()) => self.sonos.play(speaker_ip).await.inspect_err(|e| {
                never_fetched = e.unanswered() && self.never_fetched(stream_id, speaker_ip, since);
            }),
            Err(e) => Err(e),
        };

        match played {
            Ok(()) => {
                // The speaker's UUID, for cleanup and for rooms added later.
                let coordinator_uuid = speaker_uuid
                    .map(str::to_string)
                    .or_else(|| self.sonos_state.get_member_uuid_by_ip(speaker_ip));

                // Record the playback session
                self.sessions.insert(PlaybackSession {
                    stream_id: stream_id.to_string(),
                    speaker_ip: speaker_ip.to_string(),
                    stream_url: stream_url.to_string(),
                    codec,
                    role: GroupRole::Coordinator,
                    coordinator_ip: None,
                    coordinator_uuid,
                    old_group,
                });

                // Broadcast playback started event
                self.emit_event(StreamEvent::PlaybackStarted {
                    stream_id: stream_id.to_string(),
                    speaker_ip: speaker_ip.to_string(),
                    stream_url: stream_url.to_string(),
                    timestamp: now_millis(),
                });

                outcome(
                    PlaybackResult {
                        speaker_ip: speaker_ip.to_string(),
                        success: true,
                        stream_url: Some(stream_url.to_string()),
                        error: None,
                    },
                    left_group,
                )
            }
            Err(e) => {
                log::warn!("Failed to start playback on {}: {}", speaker_ip, e);
                self.sessions.clear_superseded(speaker_ip);
                self.low_delay_starts.remove(speaker_ip);
                let error = if never_fetched {
                    self.report_never_fetched(stream_id, speaker_ip);
                    // The desktop app hears only events, not this result.
                    self.emit_event(StreamEvent::PlaybackStopped {
                        stream_id: stream_id.to_string(),
                        speaker_ip: speaker_ip.to_string(),
                        reason: Some(SpeakerRemovalReason::NeverFetched),
                        timestamp: now_millis(),
                    });
                    SPEAKER_NEVER_FETCHED.to_string()
                } else {
                    start_error(&e)
                };
                outcome(failed(speaker_ip, error), left_group)
            }
        }
    }

    /// Starts playback of a stream on a single Sonos speaker.
    ///
    /// This is a convenience wrapper around `start_playback_multi` for single-speaker use.
    /// Maintains backward compatibility with existing code.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the Sonos speaker
    /// * `stream_id` - The stream ID to play
    /// * `metadata` - Optional initial metadata to display on Sonos
    /// * `artwork_url` - URL for album artwork in Sonos DIDL-Lite metadata
    pub async fn start_playback(
        &self,
        speaker_ip: &str,
        stream_id: &str,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> ThaumicResult<()> {
        let results = self
            .start_playback_multi(
                &[speaker_ip.to_string()],
                stream_id,
                metadata,
                artwork_url,
                false,
            )
            .await;

        if let Some(result) = results.first() {
            if result.success {
                Ok(())
            } else {
                Err(crate::error::ThaumicError::Soap(
                    result
                        .error
                        .clone()
                        .unwrap_or_else(|| "Unknown error".to_string()),
                ))
            }
        } else {
            Err(crate::error::ThaumicError::Soap(
                "No playback result".to_string(),
            ))
        }
    }

    /// Stops playback on a specific speaker for a specific stream.
    ///
    /// On success: removes the session(s), broadcasts `StreamEvent::PlaybackStopped` for each,
    /// returns the list of stopped speaker IPs.
    /// On failure (stop command fails or session not found): keeps session intact (if any),
    /// broadcasts `StreamEvent::PlaybackStopFailed`, returns empty list.
    /// Used for partial speaker removal in multi-group scenarios.
    ///
    /// # Arguments
    /// * `stream_id` - The stream ID
    /// * `speaker_ip` - IP address of the speaker to stop
    /// * `reason` - Optional reason for stopping (propagated to events)
    ///
    /// # Returns
    /// List of speaker IPs that were stopped. When stopping a coordinator, this includes
    /// all slaves that were also stopped. Empty if stop failed or session not found.
    pub async fn stop_playback_speaker(
        &self,
        stream_id: &str,
        speaker_ip: &str,
        reason: Option<SpeakerRemovalReason>,
    ) -> Vec<String> {
        // Guard: session must exist, otherwise emit failure so client can clear pending state
        if self.sessions.get(stream_id, speaker_ip).is_none() {
            log::warn!(
                "Stop requested for unknown session: stream={}, speaker={}",
                stream_id,
                speaker_ip
            );
            self.emit_event(StreamEvent::PlaybackStopFailed {
                stream_id: stream_id.to_string(),
                speaker_ip: speaker_ip.to_string(),
                error: "Session not found".to_string(),
                reason,
                timestamp: now_millis(),
            });
            return Vec::new();
        }

        // An older client's speaker takes the rest of its group with it.
        let extras = self
            .legacy_extras
            .lock()
            .get_mut(stream_id)
            .and_then(|named| named.remove(speaker_ip))
            .unwrap_or_default();
        for extra in extras {
            let Some(session) = self.sessions.get(stream_id, &extra) else {
                continue;
            };
            let follows_it = session.role == GroupRole::Slave
                && session.coordinator_ip.as_deref() == Some(speaker_ip)
                && session.old_group.as_ref().is_some_and(|g| g.kept);
            if follows_it {
                // Grouped with it before the cast: it stops with it, and
                // stays in its group.
                self.sync_group
                    .teardown_speaker(stream_id, &extra, reason)
                    .await;
            } else {
                self.sync_group
                    .stop_speaker_for_stream(stream_id, &extra, reason)
                    .await;
            }
        }

        let stopped = self
            .sync_group
            .stop_speaker_for_stream(stream_id, speaker_ip, reason)
            .await;
        self.forget_legacy_if_ended(stream_id);
        stopped
    }

    /// Drops what an older client's cast recorded once its stream has ended.
    fn forget_legacy_if_ended(&self, stream_id: &str) {
        if self.get_stream(stream_id).is_none() {
            self.legacy_extras.lock().remove(stream_id);
        }
    }

    /// Speaker addresses entitled to fetch `stream_id` over HTTP right now.
    ///
    /// See [`PlaybackSessionStore::allowed_reader_ips`]: live sessions in any
    /// role plus speakers whose start is still in flight.
    pub fn allowed_reader_ips(&self, stream_id: &str) -> Vec<String> {
        self.sessions.allowed_reader_ips(stream_id)
    }

    /// Gets the playback sessions of `stream_id`.
    pub(crate) fn sessions_for_stream(&self, stream_id: &str) -> Vec<PlaybackSession> {
        self.sessions.sessions_for_stream(stream_id)
    }

    /// Gets all active playback sessions.
    pub fn get_all_sessions(&self) -> Vec<PlaybackSession> {
        self.sessions.all_sessions()
    }

    /// How often [`Self::clear_all`] was called. It does not see a cast that has
    /// no stream yet, so a start that takes time before it has one notes this
    /// first, looks again once the stream has its owner, and gives up if a
    /// clear came between.
    pub(crate) fn clears(&self) -> u64 {
        self.clears.load(Ordering::SeqCst)
    }

    /// Whether a speaker that plays a cast still has other speaker settings
    /// than `config` gives a new connection: it takes them as it connects.
    pub fn speaker_settings_wait(&self, config: &Config) -> bool {
        let next = CompanionAudio::from_config(config);
        self.get_all_sessions()
            .into_iter()
            .filter_map(|session| {
                let stream = self.get_stream(&session.stream_id)?;
                let speaker = session.speaker_ip.parse().ok()?;
                stream.timing.current_tap_for(speaker)
            })
            .any(|tap| tap.keeps_other_settings_than(&next))
    }

    /// Stops all playback and clears all streams.
    ///
    /// Each stream's `Ended` goes out twice. The first is for its client, which
    /// still casts, and would take the speakers' own reports that they stopped
    /// for rooms that stopped by themselves. The second comes once the rooms
    /// are free, as after any other stop, for whoever lists them.
    ///
    /// `call_off` is given the streams between the two, to abandon their
    /// starts: one still under way holds the lock the stop waits for. A
    /// connection it closes tells its stream's `Ended` once more as it
    /// cleans up.
    ///
    /// Returns the number of streams that were cleared.
    pub async fn clear_all(&self, call_off: impl FnOnce(&[String])) -> usize {
        self.clears.fetch_add(1, Ordering::SeqCst);
        let stream_ids = self.stream_registry.list_stream_ids();
        for stream_id in &stream_ids {
            self.emit_ended(stream_id);
        }
        call_off(&stream_ids);

        // Stopping and putting rooms back is best effort at shutdown: every
        // stream goes in one pass, and the speaker calls get a few seconds
        // in all, counted from when the regroup lock is held.
        self.remove_streams(&stream_ids, Some(CLEAR_ALL_BUDGET))
            .await;

        log::info!(
            "[StreamCoordinator] Cleared all: {} stream(s) removed",
            stream_ids.len()
        );

        stream_ids.len()
    }

    /// Gives the speakers time to report on a cast that has just ended (see
    /// [`SyncGroupManager::last_reports`]).
    pub(crate) async fn last_reports(&self) {
        self.sync_group.last_reports().await;
    }

    /// Returns the number of active streams.
    #[must_use]
    pub fn stream_count(&self) -> usize {
        self.stream_registry.stream_count()
    }

    /// Whether any room holds a session for `stream_id` once whatever is
    /// regrouping rooms now is done: a cast being handed from one room to
    /// another has none for a moment.
    pub(crate) async fn has_rooms_settled(&self, stream_id: &str) -> bool {
        let _regroup = self.sync_group.lock_regroup().await;
        self.sessions.has_sessions_for_stream(stream_id)
    }

    /// Returns a reference to the stream registry.
    ///
    /// Used by services that need access to stream timing information
    /// (e.g., SpeakerMonitor).
    #[must_use]
    pub fn stream_registry(&self) -> Arc<StreamRegistry> {
        Arc::clone(&self.stream_registry)
    }

    /// Records that `speaker_ip` reported STOPPED with the PCM playout of the
    /// stream it plays: a playout parked between segments is kept at least
    /// [`crate::stream::playout::PARK_MAX`] from then, since a speaker may
    /// still fetch the next segment or be told to.
    pub fn note_speaker_stopped(&self, speaker_ip: &str) {
        let Ok(ip) = speaker_ip.parse::<std::net::IpAddr>() else {
            return;
        };
        let Some(session) = self.sessions.get_by_speaker_ip(speaker_ip) else {
            return;
        };
        if let Some(stream) = self.get_stream(&session.stream_id) {
            stream.playout.note_stopped(ip);
        }
    }

    /// What is known of the surplus `speaker_ip` starts to play the low-delay
    /// stream `stream_id` with. Told once, to its first fetch after the start:
    /// by a later one the speaker may start in another way.
    pub(crate) fn take_low_delay_start(&self, stream_id: &str, speaker_ip: &str) -> LowDelay {
        self.low_delay_starts
            .remove_if(speaker_ip, |_, (given, _)| given == stream_id)
            .map_or_else(LowDelay::default, |(_, (_, name))| {
                LowDelay::starting(&self.held_at_start, name)
            })
    }

    /// Has the household's grouping read again once Sonos has settled the
    /// handing of a cast's stream from one room to another.
    pub(crate) fn refresh_after_handover(&self) {
        self.sync_group
            .schedule_topology_refresh_in(Duration::from_millis(HANDOVER_SETTLE_MS));
    }

    /// The rooms a regroup of ours has just moved into another room's group
    /// (see [`SyncGroupManager::own_moves`]).
    pub(crate) fn own_moves(&self) -> OwnMoves {
        self.sync_group.own_moves()
    }

    /// Forgets the moves of ours that a stop still trusts over a read, as
    /// some seconds on (see [`SyncGroupManager::settle_moves`]).
    #[cfg(test)]
    pub(crate) fn settle_moves(&self) {
        self.sync_group.settle_moves();
    }

    /// The room `speaker_ip` follows in stream `stream_id`, by its session.
    /// A room that fetches the stream while it still follows another is
    /// taking that one's place: Sonos hands it the stream about a second
    /// before any event says so (see [`Self::follow_regroup`]).
    pub fn leader_followed_by(&self, stream_id: &str, speaker_ip: &str) -> Option<String> {
        self.sessions
            .get(stream_id, speaker_ip)
            .filter(|session| session.role == GroupRole::Slave)
            .and_then(|session| session.coordinator_ip)
            // Over port 1443 the event can come before the room asks.
            .or_else(|| self.sync_group.take_led_before(stream_id, speaker_ip))
    }

    /// Sees to a cast that port 1443 moved from `speaker_ip` to the room in
    /// `current_uri` (`x-rincon:`), when the sessions did not follow it there
    /// at once: the companion was taking rooms off the stream, or does not know
    /// that room yet. Once it is done, the move is tried again if the same
    /// stream still has `speaker_ip`, and a cast no session leads any more is
    /// stopped where it went, where nothing else would end it.
    pub(crate) fn settle_moved_cast(self: &Arc<Self>, speaker_ip: &str, current_uri: &str) {
        if !self.sync_group.is_lan() || !is_rincon(current_uri) {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (coordinator, from) = (Arc::clone(self), speaker_ip.to_string());
        let uri = current_uri.to_string();
        let stream_on = |c: &Self, ip: &str| {
            let key = c.sessions.get_key_by_speaker_ip(ip);
            key.map(|key| key.stream_id)
        };
        let stream_id = stream_on(self, speaker_ip);
        runtime.spawn(async move {
            for _ in 0..MOVED_CAST_CHECKS {
                tokio::time::sleep(MOVED_CAST_CHECK_EVERY).await;
                while coordinator.sessions.is_releasing(&from) {
                    tokio::time::sleep(MOVED_CAST_CHECK_EVERY).await;
                }
                // Cast to again since, it leads what it was cast.
                let same = stream_id.is_some() && stream_on(&coordinator, &from) == stream_id;
                if same && coordinator.follow_regroup(&from, &uri, false) {
                    return;
                }
                let Some(to) = coordinator.sync_group.room_in(&uri) else {
                    continue;
                };
                // No start is under way there while its lock is held.
                let _start = coordinator.sessions.lock_speaker_start("", &to).await;
                let session = coordinator.sessions.get_by_speaker_ip(&to);
                if !session.is_some_and(|s| s.role == GroupRole::Coordinator) {
                    log::info!("[Regroup] {to} was moved a cast that has ended; stopping it there");
                    if let Err(e) = coordinator.sonos.stop(&to).await {
                        log::warn!("[Regroup] Stopping the cast moved to {to}: {e}");
                    }
                }
                return;
            }
        });
    }

    /// Whether `speaker_ip` reporting `current_uri`, which is not the URI
    /// its session expects, is the household regrouping the cast's rooms
    /// while they keep playing it: the room, not `stopped`, leads its group
    /// with the cast's own stream now, or it follows another room of the
    /// same cast. The sessions are then rewritten to the new grouping (see
    /// `SyncGroupManager::follow_regroup`) and the cast plays on: this is
    /// no source change, and nothing is sent to any client. Any other URI
    /// is left to [`Self::handle_source_changed`].
    pub fn follow_regroup(
        self: &Arc<Self>,
        speaker_ip: &str,
        current_uri: &str,
        stopped: bool,
    ) -> bool {
        let Some(regrouped) = self
            .sync_group
            .follow_regroup(speaker_ip, current_uri, stopped)
        else {
            return false;
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            if self.sync_group.is_lan() {
                // Nothing there reports the old leader: the groups say
                // whether it follows the new one or has left.
                self.sync_group.schedule_topology_refresh();
            }
            let coordinator = Arc::clone(self);
            runtime.spawn(async move {
                coordinator.sync_group.settle_sync_session(&regrouped).await;
            });
        }
        true
    }

    /// Follows what someone did to the casts' groups in the Sonos app: a room
    /// added to one becomes a room of the cast, and one taken out leaves it
    /// (see `SyncGroupManager::follow_household`). Called each time the
    /// household's grouping has been read; the rooms found are asked where they
    /// are [`HOUSEHOLD_CONFIRM`] later, and that is acted on. One look
    /// runs at a time, so a room the companion has taken out since an earlier
    /// one is never brought back by it.
    ///
    /// A cast by an older client is left as it is: it names a speaker for its
    /// whole Sonos group, so removing the speaker has to stop the group, not
    /// hand the cast to a room that client does not know it has.
    pub fn follow_household(self: &Arc<Self>) {
        self.sync_group.settle_swaps();
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let mut look = self.household_look.lock();
        if let Some(again) = look.as_mut() {
            *again = true;
            return;
        }
        let Some((joined, departed)) = self.household_changes() else {
            return;
        };
        *look = Some(false);
        drop(look);
        let coordinator = Arc::clone(self);
        runtime.spawn(async move {
            tokio::time::sleep(HOUSEHOLD_CONFIRM).await;
            coordinator
                .sync_group
                .follow_household(&joined, &departed)
                .await;
            let again = coordinator.household_look.lock().take();
            if again == Some(true) {
                coordinator.follow_household();
            }
        });
    }

    /// The rooms that joined and that left a cast's group, by the grouping as
    /// last read; `None` when there are none.
    fn household_changes(&self) -> Option<(Vec<JoinedRoom>, Vec<PlaybackSession>)> {
        let groups = self.sonos_state.groups.read().clone();
        let mut joined = self.sync_group.joined_rooms(&groups);
        let mut departed = self.sync_group.departed_rooms(&groups);
        let older = self.legacy_extras.lock();
        joined.retain(|room| !older.contains_key(&room.stream_id));
        departed.retain(|room| !older.contains_key(&room.stream_id));
        (!joined.is_empty() || !departed.is_empty()).then_some((joined, departed))
    }

    /// Handles a source change event for a speaker.
    ///
    /// When a speaker switches to another source (Spotify, AirPlay, etc.),
    /// this ends its playback session and emits `PlaybackStopped`. When it
    /// led a cast's group, the rooms following it play the new source too,
    /// so their sessions end the same way. If no speaker is left on the
    /// stream, the stream is also ended. A room the household only
    /// regrouped within the cast is not a source change (see
    /// [`Self::follow_regroup`]).
    ///
    /// Unlike `stop_playback_speaker`, this sends no SOAP command and puts
    /// nothing back: the household has taken the rooms.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker that changed source
    /// * `current_uri` - The URI it reports now: a leader that joined
    ///   another group (`x-rincon:`) leaves the rooms it led the cast
    ///
    /// # Returns
    /// `true` if a session was found and removed, `false` otherwise.
    pub fn handle_source_changed(&self, speaker_ip: &str, current_uri: &str) -> bool {
        match self
            .sync_group
            .end_after_source_change(speaker_ip, current_uri)
        {
            Some(stream_id) => {
                self.forget_legacy_if_ended(&stream_id);
                true
            }
            None => {
                log::debug!(
                    "Source changed on {} but no active playback session found",
                    speaker_ip
                );
                false
            }
        }
    }

    /// Handles HTTP resume event from a speaker.
    ///
    /// Called by the HTTP layer when a speaker reconnects to an existing stream.
    /// This is the only place that sends Play commands on HTTP resume, maintaining
    /// separation of concerns (HTTP layer serves audio, coordinator controls playback).
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker that resumed HTTP connection
    ///
    /// # Returns
    /// `true` if a Play command was sent, `false` otherwise.
    pub async fn on_http_resume(&self, speaker_ip: &str) -> bool {
        // A room handed a paused cast requests the stream twice as it takes
        // it over, and stays paused (Play:1, 2026-12-23).
        if self.sync_group.is_taking_over_paused(speaker_ip) {
            return false;
        }
        match self.ensure_playing(speaker_ip).await {
            Ok(sent_play) => sent_play,
            Err(e) => {
                log::warn!(
                    "[Resume] Play command on HTTP resume failed for {}: {}",
                    speaker_ip,
                    e
                );
                true // Play was attempted even though it failed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonos::utils::build_sonos_stream_uri;

    // ─────────────────────────────────────────────────────────────────────────
    // x-rincon URI Handling Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn x_rincon_uri_detection() {
        assert!("x-rincon:RINCON_XXX".starts_with("x-rincon:"));
        assert!("x-rincon:RINCON_542A1BD0029202400".starts_with("x-rincon:"));
        assert!(!"http://server:8080/stream".starts_with("x-rincon:"));
        assert!(!"x-rincon-mp3radio://server:8080/stream".starts_with("x-rincon:"));
        assert!(!"x-rincon-queue:RINCON_XXX#0".starts_with("x-rincon:"));
    }

    #[test]
    fn x_rincon_uri_not_transformed_for_pcm() {
        // This tests the fix for the bug where x-rincon URIs were incorrectly
        // transformed by build_sonos_stream_uri for PCM/FLAC codecs
        let rincon_uri = "x-rincon:RINCON_542A1BD0029202400";

        // The x-rincon URI should NOT be passed to build_sonos_stream_uri
        // because it would produce incorrect results like "x-rincon:RINCON_XXX.wav"
        // Instead, get_expected_stream should return it unchanged

        // Simulate the correct logic from get_expected_stream
        let result = if rincon_uri.starts_with("x-rincon:") {
            rincon_uri.to_string()
        } else {
            build_sonos_stream_uri(rincon_uri, AudioCodec::Pcm)
        };

        assert_eq!(result, "x-rincon:RINCON_542A1BD0029202400");
        assert!(!result.ends_with(".wav")); // Should NOT have .wav extension
    }

    #[test]
    fn a_local_artwork_url_follows_the_advertised_address() {
        assert_eq!(
            rebase_local_url(
                "http://100.96.0.12:8080/artwork.jpg",
                "http://100.96.0.12:8080",
                "http://192.168.2.50:8080"
            ),
            "http://192.168.2.50:8080/artwork.jpg"
        );
        // A hosted image is not ours to move, and a longer port that merely
        // starts with the old one is a different server.
        assert_eq!(
            rebase_local_url(
                "https://example.com/art.jpg",
                "http://100.96.0.12:8080",
                "http://192.168.2.50:8080"
            ),
            "https://example.com/art.jpg"
        );
        assert_eq!(
            rebase_local_url(
                "http://100.96.0.12:80801/artwork.jpg",
                "http://100.96.0.12:8080",
                "http://192.168.2.50:8080"
            ),
            "http://100.96.0.12:80801/artwork.jpg"
        );
    }

    #[test]
    fn regular_stream_url_transformed_for_pcm() {
        let stream_url = "http://192.168.1.50:8080/stream/abc123";

        let result = if stream_url.starts_with("x-rincon:") {
            stream_url.to_string()
        } else {
            build_sonos_stream_uri(stream_url, AudioCodec::Pcm)
        };

        assert!(result.ends_with(".wav"));
        assert_eq!(result, "http://192.168.1.50:8080/stream/abc123.wav");
    }

    #[test]
    fn regular_stream_url_transformed_for_aac() {
        let stream_url = "http://192.168.1.50:8080/stream/abc123";

        let result = if stream_url.starts_with("x-rincon:") {
            stream_url.to_string()
        } else {
            build_sonos_stream_uri(stream_url, AudioCodec::Aac)
        };

        assert!(result.starts_with("x-rincon-mp3radio://"));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Coordinator Promotion Tests
    // ─────────────────────────────────────────────────────────────────────────

    mod coordinator_promotion {
        use super::*;
        use crate::context::NetworkContext;
        use crate::error::SoapResult;
        use crate::events::{EventEmitter, NetworkEvent, SonosEvent, StreamEvent, TopologyEvent};
        use crate::sonos::gena::GenaSubscriptionManager;
        use crate::sonos::subscription_arbiter::SubscriptionArbiter;
        use crate::sonos::traits::SonosPlayback;
        use crate::sonos::types::{PositionInfo, ZoneGroup, ZoneGroupMember};
        use crate::state::SonosState;
        use crate::stream::{AudioCodec, AudioFormat};
        use async_trait::async_trait;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        /// Event emitter that collects events for assertion.
        struct CollectingEventEmitter {
            events: Mutex<Vec<StreamEvent>>,
        }

        impl CollectingEventEmitter {
            fn new() -> Self {
                Self {
                    events: Mutex::new(Vec::new()),
                }
            }

            fn playback_stopped_ips(&self) -> Vec<String> {
                self.events
                    .lock()
                    .unwrap()
                    .iter()
                    .filter_map(|e| match e {
                        StreamEvent::PlaybackStopped { speaker_ip, .. } => Some(speaker_ip.clone()),
                        _ => None,
                    })
                    .collect()
            }

            /// (stream_id, reason) for every PlaybackStopped seen, in order.
            fn playback_stopped_reasons(
                &self,
            ) -> Vec<(String, Option<crate::events::SpeakerRemovalReason>)> {
                self.events
                    .lock()
                    .unwrap()
                    .iter()
                    .filter_map(|e| match e {
                        StreamEvent::PlaybackStopped {
                            stream_id, reason, ..
                        } => Some((stream_id.clone(), *reason)),
                        _ => None,
                    })
                    .collect()
            }
        }

        impl EventEmitter for CollectingEventEmitter {
            fn emit_stream(&self, event: StreamEvent) {
                self.events.lock().unwrap().push(event);
            }
            fn emit_sonos(&self, _: SonosEvent) {}
            fn emit_latency(&self, _: crate::events::LatencyEvent) {}
            fn emit_network(&self, _: NetworkEvent) {}
            fn emit_topology(&self, _: TopologyEvent) {}
        }

        /// Mock SonosPlayback that tracks call counts per method.
        struct TrackingSonosPlayback {
            play_uri_count: AtomicUsize,
            stop_count: AtomicUsize,
            leave_group_count: AtomicUsize,
            join_group_count: AtomicUsize,
            switch_to_queue_count: AtomicUsize,
            /// If set, play_uri returns this error.
            play_uri_fail: Mutex<Option<String>>,
            /// Yields inserted inside stop/play_uri so concurrent starts on one
            /// speaker actually interleave in a single-threaded test runtime.
            yields_per_call: AtomicUsize,
        }

        impl TrackingSonosPlayback {
            fn new() -> Self {
                Self {
                    play_uri_count: AtomicUsize::new(0),
                    stop_count: AtomicUsize::new(0),
                    leave_group_count: AtomicUsize::new(0),
                    join_group_count: AtomicUsize::new(0),
                    switch_to_queue_count: AtomicUsize::new(0),
                    play_uri_fail: Mutex::new(None),
                    yields_per_call: AtomicUsize::new(0),
                }
            }

            fn with_play_uri_fail(self, msg: &str) -> Self {
                *self.play_uri_fail.lock().unwrap() = Some(msg.to_string());
                self
            }

            fn with_yields(self, n: usize) -> Self {
                self.yields_per_call.store(n, Ordering::SeqCst);
                self
            }

            async fn interleave(&self) {
                for _ in 0..self.yields_per_call.load(Ordering::SeqCst) {
                    tokio::task::yield_now().await;
                }
            }
        }

        #[async_trait]
        impl SonosPlayback for TrackingSonosPlayback {
            async fn play_uri(
                &self,
                _: &str,
                _: &str,
                _: AudioCodec,
                _: &AudioFormat,
                _: Option<&StreamMetadata>,
                _: &str,
            ) -> SoapResult<()> {
                self.play_uri_count.fetch_add(1, Ordering::SeqCst);
                self.interleave().await;
                if let Some(msg) = self.play_uri_fail.lock().unwrap().as_ref() {
                    return Err(crate::sonos::soap::SoapError::Fault {
                        code: None,
                        message: msg.clone(),
                    });
                }
                Ok(())
            }
            async fn set_uri(
                &self,
                _: &str,
                _: &str,
                _: AudioCodec,
                _: &AudioFormat,
                _: Option<&StreamMetadata>,
                _: &str,
            ) -> SoapResult<()> {
                self.play_uri_count.fetch_add(1, Ordering::SeqCst);
                self.interleave().await;
                if let Some(msg) = self.play_uri_fail.lock().unwrap().as_ref() {
                    return Err(crate::sonos::soap::SoapError::Fault {
                        code: None,
                        message: msg.clone(),
                    });
                }
                Ok(())
            }
            async fn set_next_uri(
                &self,
                _: &str,
                _: &crate::sonos::traits::NextItem<'_>,
            ) -> SoapResult<()> {
                Ok(())
            }
            async fn play(&self, _: &str) -> SoapResult<()> {
                Ok(())
            }
            async fn stop(&self, _: &str) -> SoapResult<()> {
                self.stop_count.fetch_add(1, Ordering::SeqCst);
                self.interleave().await;
                Ok(())
            }
            async fn switch_to_queue(&self, _: &str, _: &str) -> SoapResult<()> {
                self.switch_to_queue_count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            async fn get_position_info(&self, _: &str) -> SoapResult<PositionInfo> {
                Ok(PositionInfo {
                    track_uri: String::new(),
                    rel_time_ms: 0,
                })
            }
            async fn get_transport_info(&self, _: &str) -> SoapResult<TransportState> {
                Ok(TransportState::Playing)
            }
            async fn probe(&self, _: &str) -> SoapResult<()> {
                Ok(())
            }
            async fn join_group(&self, _: &str, _: &str) -> SoapResult<()> {
                self.join_group_count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            async fn leave_group(&self, _: &str) -> SoapResult<()> {
                self.leave_group_count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }

            async fn hand_over_group(&self, _: &str, _: &str) -> SoapResult<Option<String>> {
                unimplemented!()
            }

            async fn rejoin_group(&self, _: &str, _: &str) -> SoapResult<()> {
                Ok(())
            }
        }

        /// Creates a SonosState with members for UUID lookup.
        fn create_sonos_state_with_members(members: &[(&str, &str)]) -> Arc<SonosState> {
            let state = Arc::new(SonosState::default());
            let groups = members
                .iter()
                .map(|(ip, uuid)| ZoneGroup {
                    id: uuid.to_string(),
                    name: format!("Room {}", ip),
                    coordinator_uuid: uuid.to_string(),
                    coordinator_ip: ip.to_string(),
                    members: vec![ZoneGroupMember {
                        uuid: uuid.to_string(),
                        ip: ip.to_string(),
                        zone_name: format!("Room {}", ip),
                        model: "One".to_string(),
                        invisible: false,
                    }],
                })
                .collect();
            *state.groups.write() = groups;
            state
        }

        /// Creates a StreamCoordinator with custom sonos mock and event emitter.
        ///
        /// Uses a 1ms timeout so GENA subscribe attempts against nonexistent
        /// speakers fail immediately instead of blocking on TCP SYN retries (~30s).
        fn create_coordinator_with(
            sonos: Arc<dyn SonosPlayback>,
            sonos_state: Arc<SonosState>,
            emitter: Arc<dyn EventEmitter>,
        ) -> StreamCoordinator {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_millis(1))
                .build()
                .unwrap();
            let (gena_manager, _rx) = GenaSubscriptionManager::new(client);
            let arbiter = Arc::new(SubscriptionArbiter::new(Arc::new(gena_manager)));
            StreamCoordinator::new(
                sonos,
                sonos_state,
                NetworkContext::for_test(),
                emitter,
                Arc::default(),
                arbiter,
            )
        }

        /// A client sends its metadata again with every update of its own, so
        /// only a change is told.
        #[tokio::test]
        async fn a_changed_title_is_told_once() {
            let coord = create_coordinator_with(
                Arc::new(TrackingSonosPlayback::new()),
                create_sonos_state_with_members(&[]),
                Arc::new(CollectingEventEmitter::new()),
            );
            let id = coord
                .stream_registry
                .create_stream(AudioCodec::Pcm, AudioFormat::default(), 200, 20, false)
                .expect("a free place");
            let mut changes = coord.watch_now_playing();
            let song = StreamMetadata {
                title: Some("Harvest Moon".into()),
                ..Default::default()
            };

            coord.update_metadata(&id, song.clone());
            assert!(changes.has_changed().unwrap());
            changes.mark_unchanged();
            assert_eq!(coord.now_playing()[&id].metadata, song);

            coord.update_metadata(&id, song);
            assert!(!changes.has_changed().unwrap(), "nothing changed");

            // As the window reads it, beside the title of a tab.
            coord.get_stream(&id).unwrap().mark_whole_browser();
            let told = serde_json::to_value(&coord.now_playing()[&id]).unwrap();
            assert_eq!(told["title"], "Harvest Moon");
            assert_eq!(told["wholeBrowser"], true);
        }

        #[tokio::test]
        async fn promote_slave_when_coordinator_removed_with_slaves() {
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let sonos_state = create_sonos_state_with_members(&[
                ("192.168.1.100", "RINCON_COORD"),
                ("192.168.1.101", "RINCON_SLAVE1"),
                ("192.168.1.102", "RINCON_SLAVE2"),
            ]);
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                Arc::clone(&sonos_state),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            // Create stream so get_stream() works
            let stream_id = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            // Set up sessions with matching stream_id
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.101".to_string(),
                stream_url: "x-rincon:RINCON_COORD".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some("192.168.1.100".to_string()),
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.102".to_string(),
                stream_url: "x-rincon:RINCON_COORD".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some("192.168.1.100".to_string()),
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });

            // Remove the coordinator
            let stopped = coord
                .stop_playback_speaker(&stream_id, "192.168.1.100", None)
                .await;

            // Only the old coordinator should be "stopped"
            assert_eq!(stopped, vec!["192.168.1.100"]);

            // Only one PlaybackStopped event (for the old coordinator)
            // (plus the StreamEvent::Created from create_stream)
            assert_eq!(emitter.playback_stopped_ips(), vec!["192.168.1.100"]);

            // One slave should be promoted to coordinator (DashMap order is nondeterministic)
            let sessions = coord.get_all_sessions();
            let promoted = sessions
                .iter()
                .find(|s| s.role == GroupRole::Coordinator)
                .expect("one session should be promoted to coordinator");
            assert!(promoted.coordinator_ip.is_none());
            assert!(!promoted.stream_url.starts_with("x-rincon:"));
            // Promoted speaker should have its own UUID as coordinator_uuid
            assert!(promoted.coordinator_uuid.is_some());

            // Remaining slave should be re-pointed to the promoted coordinator
            let remaining = sessions
                .iter()
                .find(|s| s.role == GroupRole::Slave)
                .expect("one session should remain as slave");
            assert_eq!(
                remaining.coordinator_ip.as_deref(),
                Some(promoted.speaker_ip.as_str())
            );
            assert_eq!(remaining.coordinator_uuid, promoted.coordinator_uuid);
            assert_eq!(
                remaining.stream_url,
                format!("x-rincon:{}", promoted.coordinator_uuid.as_ref().unwrap())
            );

            // Old coordinator session should be gone
            assert!(coord
                .get_all_sessions()
                .iter()
                .all(|s| s.speaker_ip != "192.168.1.100"));

            // Verify SOAP calls: stop(old), leave_group(promoted), play_uri(promoted),
            // leave_group(remaining), join_group(remaining)
            assert_eq!(sonos.stop_count.load(Ordering::SeqCst), 1);
            assert_eq!(sonos.play_uri_count.load(Ordering::SeqCst), 1);
            assert_eq!(sonos.leave_group_count.load(Ordering::SeqCst), 2);
            assert_eq!(sonos.join_group_count.load(Ordering::SeqCst), 1);
        }

        /// A segmented PCM cast is one session whichever segment the speaker
        /// is on, and a promotion hands the new coordinator the base URL, so
        /// it starts on segment 0 and its later segments match too.
        #[tokio::test]
        async fn a_promoted_pcm_coordinator_keeps_the_base_url_and_its_segments() {
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let sonos_state = create_sonos_state_with_members(&[
                ("192.168.1.100", "RINCON_COORD"),
                ("192.168.1.101", "RINCON_SLAVE1"),
                ("192.168.1.102", "RINCON_SLAVE2"),
            ]);
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                Arc::clone(&sonos_state),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );
            let stream_id = coord
                .create_stream(AudioCodec::Pcm, AudioFormat::default(), 200, 20, false)
                .unwrap();
            let base = format!("http://192.168.1.2:49400/stream/{stream_id}/live");
            let segment = |n| crate::stream::pcm_segment_uri(&base, n);

            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: base.clone(),
                codec: AudioCodec::Pcm,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });
            for ip in ["192.168.1.101", "192.168.1.102"] {
                coord.insert_test_session(PlaybackSession {
                    stream_id: stream_id.clone(),
                    speaker_ip: ip.to_string(),
                    stream_url: "x-rincon:RINCON_COORD".to_string(),
                    codec: AudioCodec::Pcm,
                    role: GroupRole::Slave,
                    coordinator_ip: Some("192.168.1.100".to_string()),
                    coordinator_uuid: Some("RINCON_COORD".to_string()),
                    old_group: None,
                });
            }

            // Before: the coordinator is expected on segment 0, and any later
            // segment of the same stream is still that source.
            let expected = coord.get_expected_stream("192.168.1.100").unwrap();
            assert_eq!(expected, segment(0));
            for n in [1, 2, 9] {
                assert!(crate::stream::same_stream(&segment(n), &expected));
            }

            coord
                .stop_playback_speaker(&stream_id, "192.168.1.100", None)
                .await;

            let sessions = coord.get_all_sessions();
            let promoted = sessions
                .iter()
                .find(|s| s.role == GroupRole::Coordinator)
                .expect("one session should be promoted to coordinator");
            // The base URL, never a segment's.
            assert_eq!(promoted.stream_url, base);

            let expected = coord.get_expected_stream(&promoted.speaker_ip).unwrap();
            assert_eq!(expected, segment(0));
            for n in [0, 1, 2, 9] {
                assert!(crate::stream::same_stream(&segment(n), &expected));
            }
            // Another stream, or the TV input, is still a source change.
            assert!(!crate::stream::same_stream(
                "http://192.168.1.2:49400/stream/other/live/1.wav",
                &expected
            ));
            assert!(!crate::stream::same_stream(
                "x-sonos-htastream:RINCON_SLAVE1:spdif",
                &expected
            ));

            // The remaining slave follows the promoted coordinator.
            let remaining = sessions
                .iter()
                .find(|s| s.role == GroupRole::Slave)
                .expect("one session should remain as slave");
            assert_eq!(
                coord.get_expected_stream(&remaining.speaker_ip),
                Some(format!(
                    "x-rincon:{}",
                    promoted.coordinator_uuid.as_ref().unwrap()
                ))
            );
        }

        #[tokio::test]
        async fn promote_with_single_slave_becomes_standalone() {
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let sonos_state = create_sonos_state_with_members(&[
                ("192.168.1.100", "RINCON_COORD"),
                ("192.168.1.101", "RINCON_SLAVE1"),
            ]);
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                Arc::clone(&sonos_state),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let stream_id = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.101".to_string(),
                stream_url: "x-rincon:RINCON_COORD".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some("192.168.1.100".to_string()),
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });

            let stopped = coord
                .stop_playback_speaker(&stream_id, "192.168.1.100", None)
                .await;

            assert_eq!(stopped, vec!["192.168.1.100"]);

            // Only 1 session remaining: the promoted slave
            let sessions = coord.get_all_sessions();
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].speaker_ip, "192.168.1.101");
            assert_eq!(sessions[0].role, GroupRole::Coordinator);

            // No join_group calls since there are no remaining slaves to re-point
            assert_eq!(sonos.join_group_count.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn promotion_falls_back_to_teardown_on_play_uri_failure() {
            let sonos = Arc::new(TrackingSonosPlayback::new().with_play_uri_fail("SOAP fault"));
            let sonos_state = create_sonos_state_with_members(&[
                ("192.168.1.100", "RINCON_COORD"),
                ("192.168.1.101", "RINCON_SLAVE1"),
            ]);
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                Arc::clone(&sonos_state),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let stream_id = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.101".to_string(),
                stream_url: "x-rincon:RINCON_COORD".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some("192.168.1.100".to_string()),
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });

            let stopped = coord
                .stop_playback_speaker(&stream_id, "192.168.1.100", None)
                .await;

            // Fallback teardown: both speakers should be stopped
            assert!(stopped.contains(&"192.168.1.100".to_string()));
            assert!(stopped.contains(&"192.168.1.101".to_string()));

            // All sessions should be cleaned up
            assert!(coord.get_all_sessions().is_empty());
        }

        #[tokio::test]
        async fn no_promotion_when_coordinator_has_no_slaves() {
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let sonos_state = create_sonos_state_with_members(&[("192.168.1.100", "RINCON_COORD")]);
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                Arc::clone(&sonos_state),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            coord.insert_test_session(PlaybackSession {
                stream_id: "stream1".to_string(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });

            let stopped = coord
                .stop_playback_speaker("stream1", "192.168.1.100", None)
                .await;

            // Direct teardown, no promotion attempted
            assert_eq!(stopped, vec!["192.168.1.100"]);
            assert!(coord.get_all_sessions().is_empty());

            // No play_uri called (no promotion)
            assert_eq!(sonos.play_uri_count.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn promotion_falls_back_when_uuid_lookup_fails() {
            // SonosState has no members → UUID lookup fails → promotion fails → teardown
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let sonos_state = Arc::new(SonosState::default()); // Empty - no UUID lookups work
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                sonos_state,
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            coord.insert_test_session(PlaybackSession {
                stream_id: "stream1".to_string(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });
            coord.insert_test_session(PlaybackSession {
                stream_id: "stream1".to_string(),
                speaker_ip: "192.168.1.101".to_string(),
                stream_url: "x-rincon:RINCON_COORD".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some("192.168.1.100".to_string()),
                coordinator_uuid: Some("RINCON_COORD".to_string()),
                old_group: None,
            });

            let stopped = coord
                .stop_playback_speaker("stream1", "192.168.1.100", None)
                .await;

            // Fallback teardown: both should be stopped
            assert!(stopped.contains(&"192.168.1.100".to_string()));
            assert!(stopped.contains(&"192.168.1.101".to_string()));
            assert!(coord.get_all_sessions().is_empty());
        }

        #[tokio::test]
        async fn promoted_session_preserves_original_group_from_slave_session() {
            // Regression: promoted session must use the slave's stored
            // old group, NOT re-query the Sonos topology.
            // The topology reflects the *streaming* group (slave of Kitchen),
            // but the slave session correctly stored None (was standalone before).
            // Re-querying would return Kitchen's UUID, causing recombination on stop.

            let sonos = Arc::new(TrackingSonosPlayback::new());
            // Topology shows Office as slave of Kitchen (the streaming group)
            let sonos_state = Arc::new(SonosState::default());
            {
                let mut groups = sonos_state.groups.write();
                *groups = vec![ZoneGroup {
                    id: "streaming_group".to_string(),
                    name: "Kitchen".to_string(),
                    coordinator_uuid: "RINCON_KITCHEN".to_string(),
                    coordinator_ip: "192.168.1.100".to_string(),
                    members: vec![
                        ZoneGroupMember {
                            uuid: "RINCON_KITCHEN".to_string(),
                            ip: "192.168.1.100".to_string(),
                            zone_name: "Kitchen".to_string(),
                            model: "One".to_string(),
                            invisible: false,
                        },
                        ZoneGroupMember {
                            uuid: "RINCON_OFFICE".to_string(),
                            ip: "192.168.1.101".to_string(),
                            zone_name: "Office".to_string(),
                            model: "One".to_string(),
                            invisible: false,
                        },
                    ],
                }];
            }

            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                Arc::clone(&sonos_state),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let stream_id = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            // Slave session has old_group: None (was standalone before streaming)
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.100".to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some("RINCON_KITCHEN".to_string()),
                old_group: None,
            });
            coord.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: "192.168.1.101".to_string(),
                stream_url: "x-rincon:RINCON_KITCHEN".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some("192.168.1.100".to_string()),
                coordinator_uuid: Some("RINCON_KITCHEN".to_string()),
                // Key: Office was standalone before streaming, so no original group
                old_group: None,
            });

            // Remove Kitchen (coordinator) → Office promoted
            coord
                .stop_playback_speaker(&stream_id, "192.168.1.100", None)
                .await;

            // The promoted session must have old_group: None
            // (from the slave session), NOT Some("RINCON_KITCHEN") (from topology)
            let promoted = coord
                .get_all_sessions()
                .into_iter()
                .find(|s| s.speaker_ip == "192.168.1.101")
                .expect("promoted session should exist");
            assert_eq!(promoted.role, GroupRole::Coordinator);
            assert_eq!(
                promoted.old_group, None,
                "Promoted session should keep the slave's old group (None), \
                 not re-query topology which would return Kitchen's group"
            );
        }

        // ─────────────────────────────────────────────────────────────────
        // Speaker contention between clients
        // ─────────────────────────────────────────────────────────────────

        #[tokio::test]
        async fn concurrent_starts_on_one_speaker_leave_one_reachable_session() {
            // Two clients cast different tabs to the same speaker at the same
            // instant. Contention is allowed — both starts must be accepted —
            // but the store must not be left with a session that no lookup by
            // speaker IP can reach.
            let sonos = Arc::new(TrackingSonosPlayback::new().with_yields(4));
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                create_sonos_state_with_members(&[("192.168.1.100", "RINCON_A")]),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let stream_a = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();
            let stream_b = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            let (a, b) = tokio::join!(
                coord.start_playback("192.168.1.100", &stream_a, None, ""),
                coord.start_playback("192.168.1.100", &stream_b, None, ""),
            );
            assert!(a.is_ok(), "first client must not be rejected: {a:?}");
            assert!(b.is_ok(), "second client must not be rejected: {b:?}");

            let sessions = coord.get_all_sessions();
            assert_eq!(
                sessions.len(),
                1,
                "concurrent starts left an orphaned session: {sessions:?}"
            );

            let reachable = coord
                .sessions
                .get_by_speaker_ip("192.168.1.100")
                .expect("surviving session must be reachable by speaker IP");
            assert_eq!(reachable.stream_id, sessions[0].stream_id);
            assert!(reachable.stream_id == stream_a || reachable.stream_id == stream_b);
            assert_eq!(
                coord
                    .sessions
                    .get_key_by_speaker_ip("192.168.1.100")
                    .unwrap()
                    .stream_id,
                reachable.stream_id,
                "ip_index must agree with the primary map"
            );

            // Serialised, so the loser's playback was stopped exactly once
            // rather than both starts racing straight to play_uri.
            assert_eq!(sonos.play_uri_count.load(Ordering::SeqCst), 2);
            assert_eq!(sonos.stop_count.load(Ordering::SeqCst), 1);
        }

        #[tokio::test]
        async fn takeover_reports_speaker_taken_over() {
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                create_sonos_state_with_members(&[("192.168.1.100", "RINCON_A")]),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let displaced = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();
            let taker = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            coord
                .start_playback("192.168.1.100", &displaced, None, "")
                .await
                .unwrap();
            coord
                .start_playback("192.168.1.100", &taker, None, "")
                .await
                .unwrap();

            // The displaced client learns *why* its cast ended.
            assert_eq!(
                emitter.playback_stopped_reasons(),
                vec![(
                    displaced.clone(),
                    Some(SpeakerRemovalReason::SpeakerTakenOver)
                )]
            );

            // ...and the second client keeps the speaker.
            assert_eq!(
                coord
                    .sessions
                    .get_by_speaker_ip("192.168.1.100")
                    .unwrap()
                    .stream_id,
                taker
            );
        }

        #[tokio::test]
        async fn playback_of_a_stream_that_does_not_exist_is_refused_per_speaker() {
            // The codec decides the URI a speaker is handed. With no stream to
            // read it from, nothing may be sent to a speaker on a guess.
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                create_sonos_state_with_members(&[
                    ("192.168.1.100", "RINCON_A"),
                    ("192.168.1.101", "RINCON_B"),
                ]),
                Arc::new(CollectingEventEmitter::new()) as Arc<dyn EventEmitter>,
            );

            for speakers in [
                vec!["192.168.1.100".to_string()],
                vec!["192.168.1.100".to_string(), "192.168.1.101".to_string()],
            ] {
                let results = coord
                    .start_playback_multi(&speakers, "no-such-stream", None, "", true)
                    .await;

                assert_eq!(results.len(), speakers.len());
                for (result, speaker) in results.iter().zip(&speakers) {
                    assert_eq!(&result.speaker_ip, speaker);
                    assert!(!result.success);
                    assert_eq!(result.stream_url, None);
                    assert_eq!(
                        result.error.as_deref(),
                        Some("Stream not found: no-such-stream")
                    );
                }
            }

            assert_eq!(sonos.play_uri_count.load(Ordering::SeqCst), 0);
            assert_eq!(sonos.stop_count.load(Ordering::SeqCst), 0);
            assert_eq!(sonos.join_group_count.load(Ordering::SeqCst), 0);
        }

        #[tokio::test]
        async fn slave_takeover_reports_speaker_taken_over() {
            // A second client casts a sync group whose *slave* happens to be
            // the speaker a first client is already using. The slave path takes
            // the speaker just like the coordinator path, so it has to say so.
            let sonos = Arc::new(TrackingSonosPlayback::new());
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                create_sonos_state_with_members(&[
                    ("192.168.1.100", "RINCON_A"),
                    ("192.168.1.101", "RINCON_B"),
                ]),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let displaced = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();
            let group = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            coord
                .start_playback("192.168.1.100", &displaced, None, "")
                .await
                .unwrap();

            // .101 coordinates the group; .100 is pulled in as its slave.
            let results = coord
                .start_playback_multi(
                    &["192.168.1.101".to_string(), "192.168.1.100".to_string()],
                    &group,
                    None,
                    "",
                    true,
                )
                .await;
            assert!(
                results.iter().all(|r| r.success),
                "group start must not be rejected: {results:?}"
            );

            // The displaced client learns *why* its cast ended.
            assert_eq!(
                emitter.playback_stopped_reasons(),
                vec![(
                    displaced.clone(),
                    Some(SpeakerRemovalReason::SpeakerTakenOver)
                )]
            );

            let taken = coord
                .sessions
                .get_by_speaker_ip("192.168.1.100")
                .expect("taken speaker must be reachable by IP");
            assert_eq!(taken.stream_id, group);
            assert_eq!(taken.role, GroupRole::Slave);
        }

        #[tokio::test]
        async fn slave_join_and_coordinator_start_cannot_interleave_on_one_speaker() {
            // Kitchen (.100) is already carrying a third client's cast when two
            // more clients grab it at the same instant: one as a standalone
            // coordinator, one as the slave of a sync group. Contention is
            // allowed, but the two find/stop/play/insert sequences must not
            // interleave — if both read the store before either writes it, one
            // client's stop lands after the other's play and the second
            // takeover is never announced to the client that lost the speaker.
            let sonos = Arc::new(TrackingSonosPlayback::new().with_yields(4));
            let emitter = Arc::new(CollectingEventEmitter::new());
            let coord = create_coordinator_with(
                Arc::clone(&sonos) as Arc<dyn SonosPlayback>,
                create_sonos_state_with_members(&[
                    ("192.168.1.100", "RINCON_A"),
                    ("192.168.1.101", "RINCON_B"),
                ]),
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            );

            let incumbent = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();
            let solo = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();
            let group = coord
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .unwrap();

            coord
                .start_playback("192.168.1.100", &incumbent, None, "")
                .await
                .unwrap();

            let group_ips = ["192.168.1.101".to_string(), "192.168.1.100".to_string()];
            let (solo_result, group_results) = tokio::join!(
                coord.start_playback("192.168.1.100", &solo, None, ""),
                coord.start_playback_multi(&group_ips, &group, None, "", true),
            );
            assert!(solo_result.is_ok(), "solo client rejected: {solo_result:?}");
            assert!(
                group_results.iter().all(|r| r.success),
                "group client rejected: {group_results:?}"
            );

            // The contended speaker ends up on exactly one stream, reachable
            // by IP — no orphan behind it.
            let winner = coord
                .sessions
                .get_by_speaker_ip("192.168.1.100")
                .expect("contended speaker must be reachable by IP");
            let on_speaker: Vec<_> = coord
                .get_all_sessions()
                .into_iter()
                .filter(|s| s.speaker_ip == "192.168.1.100")
                .collect();
            assert_eq!(
                on_speaker.len(),
                1,
                "contended speaker left with more than one session: {on_speaker:?}"
            );
            assert_eq!(on_speaker[0].stream_id, winner.stream_id);

            // Every cast displaced from that speaker was announced exactly
            // once, with the takeover reason. Interleaved sequences lose one of
            // these announcements.
            let mut announced: Vec<String> = emitter
                .playback_stopped_reasons()
                .into_iter()
                .map(|(stream_id, reason)| {
                    assert_eq!(
                        reason,
                        Some(SpeakerRemovalReason::SpeakerTakenOver),
                        "displaced cast {stream_id} was not told it was taken over"
                    );
                    stream_id
                })
                .collect();
            let mut expected: Vec<String> = vec![incumbent, solo, group]
                .into_iter()
                .filter(|id| *id != winner.stream_id)
                .collect();
            announced.sort();
            expected.sort();
            assert_eq!(
                announced, expected,
                "each client displaced from the speaker must be told exactly once"
            );
        }

        // ─────────────────────────────────────────────────────────────────
        // Capture bridge: lost-frame backfill, silent packets, seam fade
        // ─────────────────────────────────────────────────────────────────

        /// Builds a PCM stream with a bridge attached and a subscriber on
        /// its broadcast channel.
        fn capture_bridge(
            jitter_buffer_ms: u64,
        ) -> (
            Arc<StreamSinkBridge>,
            tokio::sync::broadcast::Receiver<Bytes>,
        ) {
            let coord = Arc::new(create_coordinator_with(
                Arc::new(TrackingSonosPlayback::new()) as Arc<dyn SonosPlayback>,
                create_sonos_state_with_members(&[("192.168.1.100", "RINCON_A")]),
                Arc::new(CollectingEventEmitter::new()) as Arc<dyn EventEmitter>,
            ));
            let format = AudioFormat::new(48000, 2, 16);
            let stream_id = coord
                .create_stream(AudioCodec::Pcm, format, jitter_buffer_ms, 10, false)
                .unwrap();
            let (_, rx) = coord.get_stream(&stream_id).unwrap().subscribe();
            let bridge = Arc::new(StreamSinkBridge::new(
                stream_id,
                Arc::clone(&coord),
                Arc::new(Notify::new()),
                &format,
                jitter_buffer_ms,
            ));
            // Keep the coordinator alive for the bridge's lifetime.
            std::mem::forget(coord);
            (bridge, rx)
        }

        fn drain(rx: &mut tokio::sync::broadcast::Receiver<Bytes>) -> Vec<Bytes> {
            let mut out = Vec::new();
            while let Ok(frame) = rx.try_recv() {
                out.push(frame);
            }
            out
        }

        fn is_zero(frame: &Bytes) -> bool {
            frame.iter().all(|&b| b == 0)
        }

        /// 480-frame stereo packet at a constant level (0.5 → 0x3FFF).
        fn packet() -> Vec<f32> {
            vec![0.5f32; 480 * 2]
        }

        #[tokio::test]
        async fn capture_bridge_backfills_lost_frames_with_silence() {
            let (bridge, mut rx) = capture_bridge(200);

            bridge.push_audio(&packet(), 480, 2, BufferFlags::default());
            // 50ms of audio lost between packets → five 10ms silence frames
            bridge.push_audio(
                &packet(),
                480,
                2,
                BufferFlags {
                    discontinuity: true,
                    silent: false,
                    lost_frames: 2400,
                },
            );

            let frames = drain(&mut rx);
            assert_eq!(frames.len(), 7, "audio + 5 silence + audio");
            assert!(!is_zero(&frames[0]));
            let fade_out = &frames[1];
            assert_eq!(fade_out.len(), 1920);
            assert!(
                !is_zero(fade_out),
                "first backfill chunk fades out from the last sample"
            );
            assert_eq!(&fade_out[1918..], &[0, 0], "fade-out ends in silence");
            assert!(
                frames[2..6].iter().all(is_zero),
                "remaining backfill is silence"
            );
            let resumed = &frames[6];
            assert_eq!(resumed.len(), 1920);
            assert_ne!(&resumed[..2], &[0xFF, 0x3F], "first sample is faded in");
            assert_eq!(&resumed[1918..], &[0xFF, 0x3F], "last sample is untouched");
        }

        #[tokio::test]
        async fn capture_bridge_caps_backfill_at_one_jitter_buffer() {
            let (bridge, mut rx) = capture_bridge(200);

            bridge.push_audio(&packet(), 480, 2, BufferFlags::default());
            drain(&mut rx);
            // A whole second lost is backfilled with at most 200ms (20 packets)
            bridge.push_audio(
                &packet(),
                480,
                2,
                BufferFlags {
                    discontinuity: true,
                    silent: false,
                    lost_frames: 48_000,
                },
            );

            let frames = drain(&mut rx);
            assert_eq!(frames.len(), 21, "20 silence frames + audio");
            let ends_silent = |f: &Bytes| f[f.len() - 2..] == [0, 0];
            assert_eq!(frames.iter().filter(|f| ends_silent(f)).count(), 20);
        }

        #[tokio::test]
        async fn capture_bridge_carries_sub_packet_losses_forward() {
            let (bridge, mut rx) = capture_bridge(200);
            let lost = |n: u32| BufferFlags {
                discontinuity: true,
                silent: false,
                lost_frames: n,
            };

            bridge.push_audio(&packet(), 480, 2, BufferFlags::default());
            // 300 lost frames: under one packet, nothing yet
            bridge.push_audio(&packet(), 480, 2, lost(300));
            assert_eq!(drain(&mut rx).len(), 2, "no backfill below one packet");
            // Another 300: 600 total → one packet backfilled, 120 carried
            bridge.push_audio(&packet(), 480, 2, lost(300));
            let frames = drain(&mut rx);
            assert_eq!(frames.len(), 2, "one backfill packet + audio");
            assert_eq!(&frames[0][1918..], &[0, 0]);
        }

        /// A capture whose audio the test pushes itself.
        #[derive(Default)]
        struct HandFed(Mutex<Option<Arc<dyn AudioSink>>>);

        impl AudioSource for HandFed {
            fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError> {
                *self.0.lock().unwrap() = Some(sink);
                let (_, errors) = tokio::sync::mpsc::channel(1);
                let thread = std::thread::spawn(|| {});
                Ok(CaptureHandle::new(errors, Default::default(), thread))
            }

            fn name(&self) -> &str {
                "Hand-fed capture"
            }

            fn format(&self) -> AudioFormat {
                AudioFormat::new(48_000, 2, 32)
            }
        }

        /// Proves: what a low-delay capture loses is backfilled whatever
        /// smoothing its client asks for, up to where the live edge sends
        /// silence itself. Any other is backfilled up to its smoothing.
        #[tokio::test]
        async fn a_low_delay_capture_is_backfilled_whatever_its_smoothing() {
            let coord = Arc::new(create_coordinator_with(
                Arc::new(TrackingSonosPlayback::new()),
                create_sonos_state_with_members(&[]),
                Arc::new(CollectingEventEmitter::new()),
            ));
            for (low_delay, smoothing_ms, lost_ms, backfilled_ms) in [
                (true, 0, 100, 100),
                (true, 0, 1_000, 250),
                (true, 500, 1_000, 250),
                (false, 0, 100, 0),
                (false, 500, 1_000, 500),
            ] {
                let source = Arc::new(HandFed::default());
                let session = coord
                    .start_capture_stream(source.clone(), smoothing_ms, 10, low_delay, None)
                    .unwrap();
                let stream = coord.get_stream(&session.stream_id).unwrap();
                let (_, mut rx) = stream.subscribe();
                let flags = BufferFlags {
                    lost_frames: lost_ms * 48,
                    ..BufferFlags::default()
                };
                let sink = source.0.lock().unwrap().take().unwrap();
                sink.push_audio(&packet(), 480, 2, flags);
                assert_eq!(
                    drain(&mut rx).len() as u32,
                    backfilled_ms / 10 + 1,
                    "low delay {low_delay}, smoothing {smoothing_ms}, lost {lost_ms}"
                );
            }
        }

        /// The extension shows these words.
        #[test]
        fn a_capture_that_cannot_be_streamed_says_why() {
            let words = |error: CaptureStreamError| error.to_string();
            assert_eq!(
                words(TooManyStreams.into()),
                "Maximum number of concurrent streams reached"
            );
            assert_eq!(
                words(CaptureError::AppGone.into()),
                "Failed to start capture: The app has closed"
            );
            assert_eq!(
                words(CaptureStreamError::UnsupportedChannels(6)),
                "Unsupported capture channel count: 6"
            );
        }

        /// Whether anything can be heard: a packet flagged silent and one of
        /// zeros are both silence, whatever stale bytes the first carries.
        #[tokio::test]
        async fn capture_bridge_tells_sound_from_silence() {
            let (bridge, _rx) = capture_bridge(200);
            let silent = BufferFlags {
                silent: true,
                ..BufferFlags::default()
            };
            bridge.push_audio(&packet(), 480, 2, silent);
            bridge.push_audio(&[0.0; 960], 480, 2, BufferFlags::default());
            assert!(!bridge.sounded.load(Ordering::Relaxed));

            bridge.push_audio(&packet(), 480, 2, BufferFlags::default());
            assert!(bridge.sounded.swap(false, Ordering::Relaxed));

            bridge.push_audio(&[0.0; 960], 480, 2, BufferFlags::default());
            assert!(!bridge.sounded.load(Ordering::Relaxed));
        }

        #[tokio::test]
        async fn capture_bridge_zero_fills_silent_packets() {
            let (bridge, mut rx) = capture_bridge(200);

            bridge.push_audio(
                &packet(),
                480,
                2,
                BufferFlags {
                    discontinuity: false,
                    silent: true,
                    lost_frames: 0,
                },
            );

            let frames = drain(&mut rx);
            assert_eq!(frames.len(), 1);
            assert_eq!(frames[0].len(), 1920);
            assert!(is_zero(&frames[0]), "silent flag overrides buffer contents");
        }
    }
}
