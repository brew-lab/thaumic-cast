use bytes::Bytes;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::state::StreamingConfig;
use crate::stream::{low_delay, AudioFormat, ConnectionTap, LoggingStreamGuard};

pub use super::codec::AudioCodec;

/// Metadata for the current track.
///
/// DIDL-Lite uses static branding based on `source` (not per-track album/artwork
/// from MediaSession, which can't be updated via ICY metadata).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    /// Source name derived from tab URL (e.g., "YouTube", "Spotify").
    /// Used to format album as "{source} • {APP_NAME}" in DIDL-Lite.
    pub source: Option<String>,
}

/// What a stream plays, for this computer's own window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// What its client says it plays.
    #[serde(flatten)]
    pub metadata: StreamMetadata,
    /// It is a whole browser, every tab of it, so `metadata` is at best one
    /// tab's.
    pub whole_browser: bool,
}

impl StreamMetadata {
    /// Returns which fields are set, for the log: it may say that a title
    /// arrived, but not what is cast.
    #[must_use]
    pub fn fields_for_log(&self) -> String {
        let set = |field: &Option<String>| if field.is_some() { "yes" } else { "no" };
        format!(
            "title={}, artist={}, source={}",
            set(&self.title),
            set(&self.artist),
            set(&self.source)
        )
    }
}

/// A playback epoch represents one Sonos streaming session per speaker.
///
/// Each time a Sonos speaker connects and starts consuming audio, a new epoch
/// begins. This maps to Sonos's RelTime=0 for that connection.
#[derive(Clone, Copy, Debug)]
pub struct PlaybackEpoch {
    /// Incrementing ID to detect epoch changes.
    pub id: u64,
    /// Capture time of the first audio frame served on this connection
    /// (content T0). This is what RelTime=0 corresponds to.
    pub audio_epoch: Instant,
}

/// Receive jitter statistics, accumulated per reporting window.
///
/// Tracks inter-frame arrival timing to detect WebSocket delivery
/// irregularities from the browser extension.
#[derive(Clone)]
pub struct ReceiveStats {
    /// Number of frames received in this window.
    pub frames_received: u64,
    /// Minimum inter-frame gap in milliseconds (u64::MAX if no gaps recorded).
    pub min_gap_ms: u64,
    /// Maximum inter-frame gap in milliseconds.
    pub max_gap_ms: u64,
    /// Number of gaps exceeding 2× frame_duration_ms.
    pub gaps_over_threshold: u64,
    /// When this measurement window started.
    pub window_start: Instant,
}

impl ReceiveStats {
    fn new() -> Self {
        Self {
            frames_received: 0,
            min_gap_ms: u64::MAX,
            max_gap_ms: 0,
            gaps_over_threshold: 0,
            window_start: Instant::now(),
        }
    }
}

/// A frame with its capture timestamp.
///
/// Cloning is cheap: the payload is a reference-counted [`Bytes`].
#[derive(Clone)]
pub struct TimestampedFrame {
    /// When the frame was received from the browser.
    pub captured_at: Instant,
    /// The audio data.
    pub data: Bytes,
}

/// Timing information for latency measurement.
///
/// Tracks when the first audio frame arrives and manages per-speaker playback
/// epochs for accurate latency calculation.
pub struct StreamTiming {
    /// When browser started sending (first frame received, pre-transcode).
    /// Used as the epoch fallback when a connection is served no prefill.
    first_frame_at: OnceLock<Instant>,

    /// Current playback epoch per remote IP, with the connection that started
    /// it when that connection is monitored.
    /// Each Sonos speaker gets its own epoch to prevent stray requests
    /// from clobbering the real speaker's timing. The connection is held
    /// weakly: it belongs to its response body.
    current_epoch_by_ip: parking_lot::Mutex<HashMap<IpAddr, (PlaybackEpoch, Weak<ConnectionTap>)>>,

    /// Monotonic epoch counter (shared across all IPs).
    epoch_counter: AtomicU64,
}

impl StreamTiming {
    /// Creates a new StreamTiming instance.
    pub fn new() -> Self {
        Self {
            first_frame_at: OnceLock::new(),
            current_epoch_by_ip: parking_lot::Mutex::new(HashMap::new()),
            epoch_counter: AtomicU64::new(0),
        }
    }

    /// Records when the first frame was received from browser.
    ///
    /// Returns `true` if this was the first call (timing just started),
    /// `false` if timing was already started.
    pub fn record_first_frame(&self) -> bool {
        self.first_frame_at.set(Instant::now()).is_ok()
    }

    /// Returns when first frame was received (used as fallback for epoch T0).
    pub fn first_frame_at(&self) -> Option<Instant> {
        self.first_frame_at.get().copied()
    }

    /// Maximum number of epochs to keep (prevents unbounded HashMap growth).
    const MAX_EPOCHS: usize = 20;

    /// Starts a new playback epoch for a specific remote IP, and returns it.
    ///
    /// Called on first audio chunk polled from the stream body.
    /// Creates a new epoch with incremented ID, which signals the latency
    /// monitor to reset its session state for this speaker.
    ///
    /// `audio_epoch` is the capture time of the first frame this connection
    /// serves: the first prefill frame that survives trimming, which is what
    /// the speaker plays at RelTime 0. It is `None` only when the connection
    /// was served no prefill; its first frame then arrives live, and on a
    /// stream with an empty ring that is the stream's first frame.
    ///
    /// `tap` is the connection's monitoring state, when it has any; it
    /// replaces whatever the address's previous connection left, and is
    /// found again through [`Self::current_tap_for`].
    pub fn start_new_epoch(
        &self,
        audio_epoch: Option<Instant>,
        connected_at: Instant,
        remote_ip: IpAddr,
        tap: Option<Weak<ConnectionTap>>,
    ) -> PlaybackEpoch {
        let now = Instant::now();

        // Fallback: if no prefill timestamp, use first_frame_at or connected_at
        let audio_epoch = audio_epoch
            .or_else(|| self.first_frame_at())
            .unwrap_or(connected_at);

        let id = self.epoch_counter.fetch_add(1, Ordering::Relaxed) + 1;

        let epoch = PlaybackEpoch { id, audio_epoch };

        // Calculate timing gaps for debugging
        let buffer_age = connected_at.duration_since(audio_epoch);
        let poll_delay = now.duration_since(connected_at);
        let audio_age_at_poll = now.duration_since(audio_epoch);

        let mut epochs = self.current_epoch_by_ip.lock();

        // TTL cleanup: remove stale epochs if we have too many
        if epochs.len() >= Self::MAX_EPOCHS {
            // Evict the epoch serving the oldest content
            if let Some(oldest_ip) = epochs
                .iter()
                .min_by_key(|(_, (e, _))| e.audio_epoch)
                .map(|(ip, _)| *ip)
            {
                epochs.remove(&oldest_ip);
                log::debug!("[StreamTiming] Removed stale epoch for IP {}", oldest_ip);
            }
        }

        epochs.insert(remote_ip, (epoch, tap.unwrap_or_default()));

        log::info!(
            "[StreamTiming] Epoch #{} started: remote={}, buffer_age={:?}, poll_delay={:?}, audio_age_at_poll={:?}",
            id,
            remote_ip,
            buffer_age,
            poll_delay,
            audio_age_at_poll,
        );

        epoch
    }

    /// Returns the current epoch for a specific IP if one exists.
    pub fn current_epoch_for(&self, ip: IpAddr) -> Option<PlaybackEpoch> {
        self.current_epoch_by_ip.lock().get(&ip).map(|(e, _)| *e)
    }

    /// Returns the connection that started the current epoch for `ip`, while
    /// that connection is still open and was given monitoring state.
    pub fn current_tap_for(&self, ip: IpAddr) -> Option<Arc<ConnectionTap>> {
        self.current_epoch_by_ip
            .lock()
            .get(&ip)
            .and_then(|(_, tap)| tap.upgrade())
    }
}

impl Default for StreamTiming {
    fn default() -> Self {
        Self::new()
    }
}

/// Upper bound on simultaneous HTTP readers of one stream that the stream is
/// not being played on.
///
/// Readers are not streams: `StreamingConfig::max_concurrent_streams` caps how
/// many casts exist, and nothing caps how many connections pull a single cast.
/// Each reader spawns its own cadence pipeline and its own broadcast receiver,
/// so a stream id — which Sonos republishes to any LAN device that asks a
/// speaker for its `CurrentTrackURI` — would otherwise be an unbounded
/// fan-out.
///
/// **Only readers that are not on the stream's allowlist draw on this budget.**
/// A speaker the stream is actually playing on is never refused for being one
/// reader too many: a refusal there is silent dead air with nothing in the UI
/// to explain it, the count is bounded by the household's hardware anyway, and
/// the routine reconnects (Range GET on resume or seek, the re-request after a
/// pause, the roughly-300s re-request) each double-count for as long as the
/// replaced connection takes to be reaped — which, for a half-open socket left
/// by a Wi-Fi drop, is however long the kernel retransmits for.
///
/// 32 is the number of players Sonos supports in one system. Even a household
/// whose entire topology renumbered at once — every speaker fetching from an
/// address its session does not know yet, and so every speaker unlisted —
/// stays under it, while a harvested stream id still buys a fixed fan-out
/// rather than an unbounded one.
pub const MAX_UNLISTED_STREAM_READERS: usize = 32;

/// Holds one of a stream's unlisted-reader slots, releasing it when the
/// response body is dropped.
///
/// Holds the counter alone and never the [`StreamState`]: the body outlives the
/// handler, so a strong `Arc<StreamState>` here would keep a removed stream's
/// broadcast sender alive — the same hazard the epoch hook avoids.
pub struct StreamReaderSlot {
    readers: Arc<AtomicUsize>,
}

impl Drop for StreamReaderSlot {
    fn drop(&mut self) {
        self.readers.fetch_sub(1, Ordering::AcqRel);
    }
}

/// State for a single active audio stream
pub struct StreamState {
    pub id: String,
    /// Output codec for HTTP Content-Type header.
    /// This is what Sonos receives, which may differ from input format.
    pub codec: AudioCodec,
    /// Audio format configuration (sample rate, channels, bit depth).
    /// Used for WAV header generation and silence frame creation.
    pub audio_format: AudioFormat,
    pub metadata: Arc<parking_lot::RwLock<StreamMetadata>>,
    /// It carries a whole browser: see [`NowPlaying::whole_browser`].
    whole_browser: AtomicBool,
    /// Broadcast channel for distributing audio frames to HTTP clients
    pub tx: broadcast::Sender<Bytes>,
    /// Recent frames buffer with timestamps for epoch calculation.
    buffer: Arc<parking_lot::RwLock<VecDeque<TimestampedFrame>>>,
    /// Maximum frames to keep in buffer (ring buffer limit).
    buffer_frames: usize,
    /// Whether the stream has received its first frame (for STREAM_READY signaling)
    has_frames: AtomicBool,
    /// Timing information for latency measurement.
    pub timing: StreamTiming,
    /// Jitter buffer size in milliseconds (100-1000, default 200).
    /// Used to calculate cadence queue size for PCM streams.
    pub jitter_buffer_ms: u64,
    /// Whether this cast is played with as little delay as the speakers
    /// allow, to those that connect while drift correction is in force.
    /// Decided in [`StreamRegistry::create_stream`]; port 1443's client goes by
    /// it for the lengths it declares.
    pub low_delay: bool,
    /// Frame duration in milliseconds for cadence timing.
    /// Determines silence frame duration and cadence tick interval.
    pub frame_duration_ms: u32,
    /// Timestamp of last push_frame call (for inter-frame jitter tracking).
    last_push_at: parking_lot::Mutex<Option<Instant>>,
    /// Receive jitter stats, reset periodically by the cadence pipeline.
    receive_stats: parking_lot::Mutex<ReceiveStats>,
    /// Live HTTP readers of this stream that are not on its allowlist, capped
    /// at [`MAX_UNLISTED_STREAM_READERS`].
    unlisted_readers: Arc<AtomicUsize>,
    /// Addresses that have already been reported for fetching this stream
    /// without being on its list, so each is logged at warn once.
    unlisted_reported: parking_lot::Mutex<std::collections::HashSet<std::net::IpAddr>>,
    /// When each speaker last requested this stream, by canonical address,
    /// and under `None` when any other address did.
    last_requests: parking_lot::Mutex<HashMap<Option<std::net::IpAddr>, Instant>>,
    /// Lets the stream's connections raise at most one ingest-gap notice
    /// between them every ten minutes.
    pub ingest_gap_notices: super::ingest_gaps::IngestGapLimiter,
    /// Each speaker's PCM playout, carried across its segment connections
    /// (see [`crate::stream::playout`]).
    pub playout: Arc<super::playout::PlayoutRegistry>,
    /// The connections speakers fetch this stream on, to be closed from this
    /// end (see [`crate::stream::cut`]), held weakly: each is its body's.
    deliveries: parking_lot::Mutex<Vec<Weak<LoggingStreamGuard>>>,
    /// The runtime serving those connections, where the stream's end waits
    /// out [`STREAM_END_GRACE`] before closing them: whatever thread drops
    /// the stream may have none.
    serving: OnceLock<tokio::runtime::Handle>,
}

/// How long after a stream ends the bodies still sending it are left to
/// finish before their connections are closed. A body that is polled ends
/// once it has played out its smoothing queue, at most a second; one still
/// open after this is blocked on a speaker that is not reading, which the
/// stream ending can never reach (see [`crate::stream::cut`]).
pub const STREAM_END_GRACE: Duration = Duration::from_secs(5);

impl StreamState {
    /// Creates a new StreamState instance.
    ///
    /// # Arguments
    /// * `id` - Unique stream identifier
    /// * `codec` - Output codec for HTTP Content-Type (what Sonos receives)
    /// * `audio_format` - Audio format configuration (sample rate, channels, bit depth)
    /// * `buffer_frames` - Maximum frames to buffer for late-joining clients
    /// * `channel_capacity` - Capacity of the broadcast channel for audio frames
    /// * `jitter_buffer_ms` - Jitter buffer size in milliseconds (0-1000, 0 is smoothing off)
    /// * `frame_duration_ms` - Frame duration in milliseconds for cadence timing
    pub fn new(
        id: String,
        codec: AudioCodec,
        audio_format: AudioFormat,
        buffer_frames: usize,
        channel_capacity: usize,
        jitter_buffer_ms: u64,
        frame_duration_ms: u32,
    ) -> Self {
        let (tx, _) = broadcast::channel(channel_capacity);
        log::debug!(
            "[Stream] Creating {} with codec {:?}, format {:?}, buffer: {}ms, frame: {}ms",
            id,
            codec,
            audio_format,
            jitter_buffer_ms,
            frame_duration_ms
        );
        Self {
            id,
            codec,
            audio_format,
            metadata: Arc::new(parking_lot::RwLock::new(StreamMetadata::default())),
            whole_browser: AtomicBool::new(false),
            tx,
            buffer: Arc::new(parking_lot::RwLock::new(VecDeque::with_capacity(
                buffer_frames,
            ))),
            buffer_frames,
            has_frames: AtomicBool::new(false),
            timing: StreamTiming::new(),
            jitter_buffer_ms,
            low_delay: false,
            frame_duration_ms,
            last_push_at: parking_lot::Mutex::new(None),
            receive_stats: parking_lot::Mutex::new(ReceiveStats::new()),
            unlisted_readers: Arc::new(AtomicUsize::new(0)),
            unlisted_reported: parking_lot::Mutex::new(std::collections::HashSet::new()),
            last_requests: parking_lot::Mutex::default(),
            ingest_gap_notices: super::ingest_gaps::IngestGapLimiter::default(),
            playout: Arc::default(),
            deliveries: parking_lot::Mutex::default(),
            serving: OnceLock::new(),
        }
    }

    /// Records the speaker connection `guard` is the record of, so it is
    /// closed if core gives up on its speaker (see
    /// [`Self::end_deliveries_to`]) or the stream ends under it (see
    /// [`STREAM_END_GRACE`]).
    pub fn track_delivery(&self, guard: &Arc<LoggingStreamGuard>) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let _ = self.serving.set(runtime);
        }
        let mut deliveries = self.deliveries.lock();
        deliveries.retain(|delivery| delivery.strong_count() > 0);
        deliveries.push(Arc::downgrade(guard));
    }

    /// Ends what this stream still sends to the speaker at `ip`, which core
    /// found lost at `found_lost`: closes the connections it opened before
    /// then, which a speaker that has vanished never closes itself, and
    /// drops its playout, which would otherwise keep taking audio for it.
    /// A fetch since then is the speaker back already, playing on; its
    /// connection and playout are left alone.
    pub fn end_deliveries_to(&self, ip: IpAddr, found_lost: Instant) {
        let (before, since): (Vec<_>, Vec<_>) = self
            .deliveries_to(ip)
            .into_iter()
            .partition(|guard| guard.opened_at() < found_lost);
        for guard in before {
            guard.close_connection("its speaker is lost");
        }
        if since.iter().all(|guard| guard.body_closed()) {
            if let Some(chain) = self.playout.get(ip) {
                chain.retire("speaker_lost");
            }
        }
    }

    /// The records of the tracked connections to `ip` still alive.
    fn deliveries_to(&self, ip: IpAddr) -> Vec<Arc<LoggingStreamGuard>> {
        let ip = ip.to_canonical();
        self.deliveries
            .lock()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|guard| guard.client_ip.to_canonical() == ip)
            .collect()
    }

    /// The records of the connections to `ip` this stream's bodies are
    /// still open on.
    #[cfg(test)]
    pub(crate) fn open_deliveries_to(&self, ip: IpAddr) -> Vec<Arc<LoggingStreamGuard>> {
        let mut open = self.deliveries_to(ip);
        open.retain(|guard| !guard.body_closed());
        open
    }

    /// Claims one of this stream's unlisted-reader slots.
    ///
    /// Call this only for a peer the stream is *not* playing on; readers on the
    /// allowlist are deliberately uncapped, see [`MAX_UNLISTED_STREAM_READERS`].
    /// Returns `None` when that many unlisted readers are already connected.
    /// Hold the returned slot for the life of the response body; dropping it
    /// frees the slot.
    #[must_use]
    pub fn acquire_unlisted_reader(&self) -> Option<StreamReaderSlot> {
        let mut readers = self.unlisted_readers.load(Ordering::Acquire);
        loop {
            if readers >= MAX_UNLISTED_STREAM_READERS {
                return None;
            }
            match self.unlisted_readers.compare_exchange_weak(
                readers,
                readers + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(StreamReaderSlot {
                        readers: Arc::clone(&self.unlisted_readers),
                    })
                }
                Err(current) => readers = current,
            }
        }
    }

    /// Records that `peer` fetched this stream without being on its list.
    ///
    /// Returns `true` the first time an address is seen, so the caller can
    /// log it once at warn and quietly thereafter.
    pub fn note_unlisted_reader(&self, peer: std::net::IpAddr) -> bool {
        self.unlisted_reported.lock().insert(peer)
    }

    /// Records a request for this stream by the speaker at that address, or
    /// by an address it is not playing on (`None`), whatever becomes of it.
    pub fn note_request(&self, speaker: Option<std::net::IpAddr>) {
        let speaker = speaker.map(|ip| ip.to_canonical());
        self.last_requests.lock().insert(speaker, Instant::now());
    }

    /// When the speaker at `speaker` last requested this stream, if it was seen
    /// to: not from behind a NAT (see [`Self::may_have_been_requested`]).
    pub(crate) fn requested_at(&self, speaker: std::net::IpAddr) -> Option<Instant> {
        let last = self.last_requests.lock();
        last.get(&Some(speaker.to_canonical())).copied()
    }

    /// Whether the speaker at `speaker` may have requested this stream after
    /// `since`.
    ///
    /// A request from an address the stream is not playing on counts too:
    /// behind a NAT (a container's bridge, say) a speaker's own requests
    /// arrive from one.
    #[must_use]
    pub fn may_have_been_requested(&self, speaker: std::net::IpAddr, since: Instant) -> bool {
        let last = self.last_requests.lock();
        [Some(speaker.to_canonical()), None]
            .iter()
            .any(|from| last.get(from).is_some_and(|at| *at >= since))
    }

    /// Number of HTTP readers currently connected to this stream from an
    /// address it is not playing on.
    #[must_use]
    pub fn unlisted_reader_count(&self) -> usize {
        self.unlisted_readers.load(Ordering::Acquire)
    }

    /// Pushes a new audio frame into the stream.
    ///
    /// The frame is timestamped, added to the buffer, and broadcast to HTTP clients.
    ///
    /// Returns `true` if this was the first frame (stream just became ready),
    /// `false` otherwise.
    pub fn push_frame(&self, frame: Bytes) -> bool {
        let captured_at = Instant::now();

        // Track inter-frame arrival jitter
        {
            let mut stats = self.receive_stats.lock();
            stats.frames_received += 1;

            if let Some(prev) = self.last_push_at.lock().replace(captured_at) {
                let gap_ms = captured_at.duration_since(prev).as_millis() as u64;
                stats.min_gap_ms = stats.min_gap_ms.min(gap_ms);
                stats.max_gap_ms = stats.max_gap_ms.max(gap_ms);
                if gap_ms > (self.frame_duration_ms as u64) * 2 {
                    stats.gaps_over_threshold += 1;
                }
            }
        }

        // Buffer and broadcast under the same write lock. `subscribe()` copies the
        // buffer while holding the read lock, so a broadcast outside this lock would
        // let a subscriber copy the frame from the buffer *and* then receive it again
        // on the channel - a duplicated frame at the start of playback. Holding the
        // write lock across the send makes the pair atomic against `subscribe()`.
        //
        // `broadcast::Sender::send` never blocks: it overwrites the oldest slot and
        // lets lagging receivers observe `RecvError::Lagged` instead of waiting, so
        // holding a lock across it cannot stall the pusher.
        let is_first_frame = {
            let mut buffer = self.buffer.write();
            if buffer.len() >= self.buffer_frames {
                buffer.pop_front();
            }
            // Clone the Bytes (cheap - just Arc bump) for buffer storage
            buffer.push_back(TimestampedFrame {
                captured_at,
                data: frame.clone(),
            });

            // Signal ready on first frame (compare_exchange ensures only first frame triggers)
            let is_first = self
                .has_frames
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok();

            if is_first {
                self.timing.record_first_frame();
            }

            // Broadcast to all active HTTP listeners
            if let Err(e) = self.tx.send(frame) {
                log::trace!("Failed to broadcast frame for stream {}: {}", self.id, e);
            }

            is_first
        };

        if is_first_frame {
            log::debug!("[Stream] {} is now ready (first frame received)", self.id);
        }

        is_first_frame
    }

    /// Snapshots and resets receive jitter stats for the current window.
    ///
    /// Called periodically by the cadence pipeline to capture per-interval
    /// receive statistics without accumulating unbounded state.
    pub fn snapshot_and_reset_receive_stats(&self) -> ReceiveStats {
        let mut stats = self.receive_stats.lock();
        let snapshot = stats.clone();
        *stats = ReceiveStats::new();
        snapshot
    }

    /// Updates the metadata for the stream. Returns whether that changed it:
    /// clients send it again with every update of theirs.
    pub fn update_metadata(&self, metadata: StreamMetadata) -> bool {
        let mut now = self.metadata.write();
        let changed = *now != metadata;
        *now = metadata;
        changed
    }

    /// Marks the stream as a whole browser's.
    pub fn mark_whole_browser(&self) {
        self.whole_browser.store(true, Ordering::Relaxed);
    }

    /// Returns what the stream plays.
    #[must_use]
    pub fn now_playing(&self) -> NowPlaying {
        NowPlaying {
            metadata: self.metadata.read().clone(),
            whole_browser: self.whole_browser.load(Ordering::Relaxed),
        }
    }

    /// Returns the number of frames currently in the buffer.
    #[must_use]
    pub fn buffer_len(&self) -> usize {
        self.buffer.read().len()
    }

    /// Subscribes to the stream, returning the buffered frames and a live receiver.
    ///
    /// This method atomically captures the current buffer contents and creates
    /// a broadcast receiver, ensuring late-joining clients receive prefill data
    /// without duplicates or gaps.
    ///
    /// Each prefill frame keeps its capture time. The caller may serve only
    /// part of the prefill (the PCM cadence keeps just the newest frames), and
    /// the playback epoch must be the capture time of the first frame actually
    /// served, not of the oldest frame in the ring.
    ///
    /// # Returns
    /// A tuple of (prefill_frames, live_receiver) where:
    /// - `prefill_frames`: buffered frames, oldest first, with capture times
    /// - `live_receiver`: A `broadcast::Receiver<Bytes>` for subsequent live frames
    pub fn subscribe(&self) -> (Vec<TimestampedFrame>, broadcast::Receiver<Bytes>) {
        // Hold the buffer read lock while subscribing to ensure atomicity.
        // `push_frame()` buffers and broadcasts a frame under the matching write
        // lock, so the two cannot interleave and every frame lands on exactly one
        // side of this boundary:
        // - A push that completed before we lock is in `buffer` and was broadcast
        //   before `tx.subscribe()`, so it reaches the caller only via prefill.
        // - A push that starts after we lock waits for the write lock, so it is
        //   broadcast after `tx.subscribe()` and reaches the caller only via rx.
        let buffer = self.buffer.read();
        let rx = self.tx.subscribe();

        let prefill: Vec<TimestampedFrame> = buffer.iter().cloned().collect();

        (prefill, rx)
    }
}

impl Drop for StreamState {
    fn drop(&mut self) {
        log::info!(
            "[Stream] {} broadcast sender dropped (channel closing)",
            self.id
        );
        let deliveries = std::mem::take(self.deliveries.get_mut());
        if deliveries.is_empty() {
            return;
        }
        let close_stuck = move || {
            for guard in deliveries.iter().filter_map(Weak::upgrade) {
                guard.close_connection("its stream ended and it did not finish");
            }
        };
        match self.serving.get() {
            Some(runtime) => {
                runtime.spawn(async move {
                    tokio::time::sleep(STREAM_END_GRACE).await;
                    close_stuck();
                });
            }
            // Never served under a runtime: no body is being polled.
            None => close_stuck(),
        }
    }
}

/// Ring buffer size for a new stream.
///
/// A PCM connection is served its connect burst plus its jitter buffer out of
/// the ring, so a PCM ring holds at least the largest of both
/// ([`pcm_ring_frames`]); a fixed 50-frame ring used to cap both, together, at
/// 500 ms of 10 ms frames. Compressed connections are served the whole ring as
/// prefill, so theirs stays at `configured` and their start is unchanged.
///
/// [`pcm_ring_frames`]: crate::protocol_constants::pcm_ring_frames
fn ring_frames(codec: AudioCodec, configured: usize, frame_duration_ms: u32) -> usize {
    let frames = if codec.facts().ring_floor {
        configured.max(crate::protocol_constants::pcm_ring_frames(
            frame_duration_ms,
        ))
    } else {
        configured
    };
    frames.min(crate::protocol_constants::MAX_RING_FRAMES)
}

/// There are as many streams as [`StreamingConfig::max_concurrent_streams`]
/// allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Maximum number of concurrent streams reached")]
pub struct TooManyStreams;

/// Thread-safe registry of active audio streams.
///
/// Provides keyed storage and concurrency-limited creation of [`StreamState`]
/// instances. This is a low-level data structure — high-level orchestration
/// (playback, speaker control, events) lives in [`StreamCoordinator`].
#[derive(Default)]
pub struct StreamRegistry {
    streams: DashMap<String, Arc<StreamState>>,
    /// Held while a stream is created, so that two at once cannot both take
    /// the last place.
    creating: parking_lot::Mutex<()>,
    /// Streaming configuration (concurrency, buffering, channel capacity).
    config: StreamingConfig,
}

impl StreamRegistry {
    /// Creates a new StreamRegistry instance.
    ///
    /// # Arguments
    /// * `config` - Streaming configuration (concurrency, buffering, channel capacity)
    pub fn new(config: StreamingConfig) -> Self {
        Self {
            streams: DashMap::new(),
            creating: parking_lot::Mutex::default(),
            config,
        }
    }

    /// Creates a new stream and returns its ID.
    ///
    /// # Arguments
    /// * `codec` - Output codec for HTTP Content-Type (what Sonos receives)
    /// * `audio_format` - Audio format configuration (sample rate, channels, bit depth)
    /// * `jitter_buffer_ms` - Jitter buffer size in milliseconds (0-1000, 0 is smoothing off)
    /// * `frame_duration_ms` - Frame duration in milliseconds for cadence timing
    /// * `low_delay` - Whether to play it with as little delay as the speakers allow, if its
    ///   audio is of a kind that can be (see [`low_delay::applies_to`])
    pub fn create_stream(
        &self,
        codec: AudioCodec,
        audio_format: AudioFormat,
        jitter_buffer_ms: u64,
        frame_duration_ms: u32,
        low_delay: bool,
    ) -> Result<String, TooManyStreams> {
        let _creating = self.creating.lock();
        if self.streams.len() >= self.config.max_concurrent_streams {
            return Err(TooManyStreams);
        }

        let id = Uuid::new_v4().to_string();
        let buffer_frames = ring_frames(codec, self.config.buffer_frames, frame_duration_ms);
        let low_delay = low_delay && low_delay::applies_to(codec, &audio_format);
        let mut state = StreamState::new(
            id.clone(),
            codec,
            audio_format,
            buffer_frames,
            self.config.channel_capacity,
            jitter_buffer_ms,
            frame_duration_ms,
        );
        state.low_delay = low_delay;
        self.streams.insert(id.clone(), Arc::new(state));
        Ok(id)
    }

    /// Retrieves an active stream by its ID.
    pub fn get_stream(&self, id: &str) -> Option<Arc<StreamState>> {
        self.streams.get(id).map(|r| Arc::clone(r.value()))
    }

    /// Whether `id` is a low-delay stream.
    #[must_use]
    pub fn is_low_delay(&self, id: &str) -> bool {
        self.streams.get(id).is_some_and(|stream| stream.low_delay)
    }

    /// Removes a stream from the manager.
    pub fn remove_stream(&self, id: &str) {
        self.streams.remove(id);
    }

    /// Returns the number of active streams.
    #[must_use]
    pub fn stream_count(&self) -> usize {
        self.streams.len()
    }

    /// Returns a list of all active stream IDs.
    #[must_use]
    pub fn list_stream_ids(&self) -> Vec<String> {
        self.streams.iter().map(|r| r.key().clone()).collect()
    }

    /// Returns the IDs of the streams the speaker at `ip` is fetching for
    /// playback right now: those whose current epoch for `ip` belongs to a
    /// connection that is still open.
    ///
    /// Epochs are keyed by the peer address as accepted, so an IPv4 speaker
    /// reached through a dual-stack listener is also looked up in its
    /// IPv4-mapped form.
    #[must_use]
    pub fn streams_fetched_by(&self, ip: IpAddr) -> Vec<String> {
        let ip = ip.to_canonical();
        let mapped = match ip {
            IpAddr::V4(v4) => Some(IpAddr::V6(v4.to_ipv6_mapped())),
            IpAddr::V6(_) => None,
        };
        self.streams
            .iter()
            .filter(|r| {
                let timing = &r.value().timing;
                timing.current_tap_for(ip).is_some()
                    || mapped.is_some_and(|m| timing.current_tap_for(m).is_some())
            })
            .map(|r| r.key().clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use tokio::sync::broadcast::error::TryRecvError;

    fn test_state(buffer_frames: usize, channel_capacity: usize) -> StreamState {
        StreamState::new(
            "test-stream".to_string(),
            AudioCodec::Pcm,
            AudioFormat::new(48_000, 2, 16),
            buffer_frames,
            channel_capacity,
            200,
            20,
        )
    }

    fn frame(id: u32) -> Bytes {
        Bytes::copy_from_slice(&id.to_le_bytes())
    }

    fn payloads(prefill: &[TimestampedFrame]) -> Vec<Bytes> {
        prefill.iter().map(|f| f.data.clone()).collect()
    }

    /// Two casts started at once cannot both take the last place.
    #[test]
    fn the_limit_holds_for_streams_created_at_once() {
        for _ in 0..200 {
            let registry = StreamRegistry::new(StreamingConfig {
                max_concurrent_streams: 1,
                ..StreamingConfig::default()
            });
            let ready = std::sync::Barrier::new(8);
            let created = std::thread::scope(|scope| {
                let tries: Vec<_> = (0..8)
                    .map(|_| {
                        scope.spawn(|| {
                            ready.wait();
                            registry.create_stream(
                                AudioCodec::Pcm,
                                AudioFormat::default(),
                                200,
                                10,
                                false,
                            )
                        })
                    })
                    .collect();
                tries
                    .into_iter()
                    .map(|t| t.join().expect("no panic"))
                    .filter(Result::is_ok)
                    .count()
            });
            assert_eq!(created, 1);
        }
    }

    #[test]
    fn only_16_bit_stereo_pcm_that_asks_has_low_delay() {
        let registry = StreamRegistry::default();
        for (codec, channels, bits, asked, given) in [
            (AudioCodec::Pcm, 2, 16, true, true),
            (AudioCodec::Pcm, 2, 16, false, false),
            (AudioCodec::Pcm, 2, 24, true, false),
            (AudioCodec::Pcm, 1, 16, true, false),
            (AudioCodec::Aac, 2, 16, true, false),
            (AudioCodec::Mp3, 2, 16, true, false),
            (AudioCodec::Flac, 2, 16, true, false),
        ] {
            let format = AudioFormat::new(48_000, channels, bits);
            let id = registry
                .create_stream(codec, format, 200, 10, asked)
                .expect("create stream");
            assert_eq!(
                registry.is_low_delay(&id),
                given,
                "{codec:?} {format:?}, asked {asked}"
            );
        }
    }

    /// Video sync will read a connection's inserted audio through the epoch
    /// map, so the map must name the connection that started each epoch and
    /// forget it once a newer, unmonitored connection replaces it.
    #[test]
    fn the_current_tap_follows_the_newest_connection_from_an_address() {
        use crate::stream::tap::test_support::started_tap;
        let timing = StreamTiming::new();
        let ip: IpAddr = "192.168.1.50".parse().unwrap();
        let tap = started_tap("s", "192.168.1.50", true);

        let epoch = timing.start_new_epoch(None, Instant::now(), ip, Some(Arc::downgrade(&tap)));
        assert_eq!(timing.current_epoch_for(ip).map(|e| e.id), Some(epoch.id));
        assert!(timing
            .current_tap_for(ip)
            .is_some_and(|t| Arc::ptr_eq(&t, &tap)));

        timing.start_new_epoch(None, Instant::now(), ip, None);
        assert!(timing.current_tap_for(ip).is_none());

        let tap = started_tap("s", "192.168.1.50", true);
        timing.start_new_epoch(None, Instant::now(), ip, Some(Arc::downgrade(&tap)));
        drop(tap);
        assert!(
            timing.current_tap_for(ip).is_none(),
            "a closed connection's tap must not be kept alive by the map"
        );
    }

    /// The topology monitor names the streams a speaker is fetching in its
    /// change lines, whichever form of the address the listener accepted.
    #[test]
    fn streams_fetched_by_names_only_open_connections_from_the_address() {
        use crate::stream::tap::test_support::started_tap;
        let registry = StreamRegistry::new(StreamingConfig::default());
        let fetched = registry
            .create_stream(AudioCodec::Pcm, AudioFormat::default(), 200, 10, false)
            .unwrap();
        let other = registry
            .create_stream(AudioCodec::Pcm, AudioFormat::default(), 200, 10, false)
            .unwrap();
        let speaker: IpAddr = "192.168.2.204".parse().unwrap();
        let mapped: IpAddr = "::ffff:192.168.2.204".parse().unwrap();

        let tap = started_tap(&fetched, "192.168.2.204", true);
        registry
            .get_stream(&fetched)
            .unwrap()
            .timing
            .start_new_epoch(None, Instant::now(), mapped, Some(Arc::downgrade(&tap)));
        let closed = started_tap(&other, "192.168.2.204", true);
        registry.get_stream(&other).unwrap().timing.start_new_epoch(
            None,
            Instant::now(),
            speaker,
            Some(Arc::downgrade(&closed)),
        );
        drop(closed);

        assert_eq!(registry.streams_fetched_by(speaker), vec![fetched]);
        assert!(registry
            .streams_fetched_by("192.168.2.205".parse().unwrap())
            .is_empty());
    }

    #[test]
    fn subscribe_returns_buffered_frames_without_replaying_them_live() {
        let state = test_state(8, 16);
        // Keep a receiver alive so broadcasts are not dropped for want of listeners.
        let _keepalive = state.tx.subscribe();

        assert!(state.push_frame(frame(1)), "first frame marks stream ready");
        assert!(!state.push_frame(frame(2)));

        let (prefill, mut rx) = state.subscribe();

        assert_eq!(payloads(&prefill), vec![frame(1), frame(2)]);
        // Already-buffered frames were broadcast before we subscribed.
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));

        state.push_frame(frame(3));
        assert_eq!(rx.try_recv(), Ok(frame(3)));
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn buffer_trims_to_the_newest_frames() {
        let state = test_state(2, 16);
        let _keepalive = state.tx.subscribe();

        for id in 1..=4 {
            state.push_frame(frame(id));
        }

        let (prefill, _rx) = state.subscribe();
        assert_eq!(state.buffer_len(), 2);
        assert_eq!(payloads(&prefill), vec![frame(3), frame(4)]);
    }

    /// The epoch is anchored to whichever prefill frame a connection serves
    /// first, so `subscribe` must hand back every frame's own capture time, not
    /// one timestamp for the whole ring.
    #[test]
    fn subscribe_returns_each_frames_capture_time() {
        let state = test_state(4, 16);
        let _keepalive = state.tx.subscribe();

        let mut pushed_after = Vec::new();
        for id in 1..=6 {
            // Space the pushes so every frame has a distinct capture time.
            std::thread::sleep(std::time::Duration::from_millis(2));
            state.push_frame(frame(id));
            pushed_after.push(Instant::now());
        }

        let (prefill, _rx) = state.subscribe();
        assert_eq!(
            payloads(&prefill),
            vec![frame(3), frame(4), frame(5), frame(6)],
            "a full ring holds only the newest frames"
        );
        for (i, f) in prefill.iter().enumerate() {
            // Frame `i` of the prefill is pushed frame `i + 3`, captured after
            // the previous push returned and before its own push returned.
            assert!(f.captured_at > pushed_after[i + 1], "frame {i} too early");
            assert!(f.captured_at <= pushed_after[i + 2], "frame {i} too late");
        }
    }

    /// Regression test: `push_frame` must buffer and broadcast a frame under one
    /// write lock. With the broadcast outside the lock, a `subscribe()` landing in
    /// between copies the frame out of the prefill buffer *and* then receives it on
    /// the channel, so the newest prefill frame is played twice at stream start.
    #[test]
    fn concurrent_subscribe_never_sees_a_frame_twice() {
        let state = Arc::new(test_state(8, 64));
        let _keepalive = state.tx.subscribe();
        let stop = Arc::new(AtomicBool::new(false));

        let pusher = {
            let state = Arc::clone(&state);
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let mut id: u32 = 0;
                while !stop.load(Ordering::Relaxed) {
                    id += 1;
                    state.push_frame(frame(id));
                    std::thread::yield_now();
                }
            })
        };

        for _ in 0..5_000 {
            let (prefill, mut rx) = state.subscribe();
            let buffered: HashSet<Bytes> = prefill.into_iter().map(|f| f.data).collect();

            // Anything arriving live must be a frame pushed after we subscribed.
            for _ in 0..4 {
                match rx.try_recv() {
                    Ok(live) => assert!(
                        !buffered.contains(&live),
                        "frame delivered twice: once as prefill, once live"
                    ),
                    Err(TryRecvError::Empty) => std::thread::yield_now(),
                    Err(_) => break,
                }
            }
        }

        stop.store(true, Ordering::Relaxed);
        pusher.join().expect("pusher thread panicked");
    }

    /// No stream's ring is allocated past [`MAX_RING_FRAMES`], whatever frame
    /// length a client asks for or the server is configured with; the
    /// shortest frame a client can ask for still gets its whole PCM ring.
    #[test]
    fn a_stream_ring_never_passes_the_cap() {
        use crate::protocol_constants::{pcm_ring_frames, MAX_RING_FRAMES, MIN_FRAME_DURATION_MS};

        assert_eq!(
            ring_frames(AudioCodec::Pcm, 50, MIN_FRAME_DURATION_MS),
            pcm_ring_frames(MIN_FRAME_DURATION_MS)
        );
        assert_eq!(ring_frames(AudioCodec::Pcm, 50, 0), MAX_RING_FRAMES);
        assert_eq!(
            ring_frames(AudioCodec::Aac, usize::MAX, 10),
            MAX_RING_FRAMES
        );
        assert_eq!(
            ring_frames(AudioCodec::Pcm, usize::MAX, 10),
            MAX_RING_FRAMES
        );
    }

    /// A PCM stream's ring holds the largest connect burst plus the largest
    /// jitter buffer, so a 1000 ms jitter buffer is honoured in full with a
    /// 2000 ms burst on top. It used to be capped, silently, at the 50-frame
    /// ring's 500 ms. A compressed stream's ring, all of which a new
    /// connection is served, is unchanged.
    #[test]
    fn pcm_ring_holds_the_largest_burst_and_jitter_buffer() {
        use crate::protocol_constants::{MAX_JITTER_BUFFER_MS, MAX_PCM_CONNECT_BURST_MS};
        use crate::stream::CadenceConfig;

        let registry = StreamRegistry::new(StreamingConfig::default());
        let format = AudioFormat::new(48_000, 2, 16);
        let pcm = registry
            .create_stream(AudioCodec::Pcm, format, MAX_JITTER_BUFFER_MS, 10, false)
            .expect("created");
        let aac = registry
            .create_stream(AudioCodec::Aac, format, MAX_JITTER_BUFFER_MS, 10, false)
            .expect("created");
        let pcm = registry.get_stream(&pcm).expect("pcm");
        let aac = registry.get_stream(&aac).expect("aac");
        assert_eq!(pcm.buffer_frames, 300);
        assert_eq!(aac.buffer_frames, StreamingConfig::default().buffer_frames);

        let _keepalive = pcm.tx.subscribe();
        for i in 0..400 {
            pcm.push_frame(frame(i));
        }
        let (prefill, _rx) = pcm.subscribe();
        let cfg = CadenceConfig::new(
            Bytes::new(),
            MAX_JITTER_BUFFER_MS,
            MAX_PCM_CONNECT_BURST_MS,
            10,
            format,
            prefill,
        );
        assert_eq!(
            cfg.prefill_frames.len(),
            100,
            "the full 1000 ms stays queued"
        );
        assert_eq!(
            cfg.burst_ms(),
            MAX_PCM_CONNECT_BURST_MS,
            "the full burst is sent"
        );
        assert_eq!(
            cfg.burst_frames[0],
            frame(100),
            "the newest 300 frames are served"
        );
    }

    /// Frame durations that do not divide the maxima round up, as the cadence
    /// does, so neither is short by a frame.
    #[test]
    fn pcm_ring_rounds_up_to_whole_frames() {
        use crate::protocol_constants::pcm_ring_frames;
        assert_eq!(pcm_ring_frames(10), 300);
        assert_eq!(pcm_ring_frames(5), 600);
        // 2000/150 → 14, 1000/150 → 7.
        assert_eq!(pcm_ring_frames(150), 21);
        assert_eq!(
            ring_frames(AudioCodec::Pcm, 500, 10),
            500,
            "never shrinks below the configured ring"
        );
        assert_eq!(ring_frames(AudioCodec::Flac, 50, 10), 50);
    }
}
