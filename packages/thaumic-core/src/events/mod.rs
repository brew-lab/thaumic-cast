//! Event system for real-time client communication.
//!
//! This module provides:
//! - [`EventEmitter`] trait for domain services to emit events
//! - [`BroadcastEventBridge`] for WebSocket transport
//! - Event types for various domains (streams, network, etc.)
//!
//! The `SonosEvent` type is defined in [`crate::sonos::gena`] and re-exported here.

mod bridge;
mod emitter;
pub mod frontend;

pub use bridge::BroadcastEventBridge;
pub use emitter::EventEmitter;
pub use frontend::frontend_event;

// Re-export SonosEvent from sonos::gena for convenience
pub use crate::sonos::gena::SonosEvent;

use serde::{Deserialize, Serialize};

/// Reasons for removing a speaker from an active cast session.
///
/// - `SourceChanged`: User switched Sonos to another source (Spotify, AirPlay, etc.)
/// - `PlaybackStopped`: Playback stopped on the speaker (system/network issue)
/// - `SpeakerStopped`: Speaker stopped unexpectedly (e.g., stream killed due to underflow)
/// - `UserRemoved`: User explicitly removed the speaker via UI
/// - `SpeakerTakenOver`: Another cast client started its own stream on this speaker
/// - `ContinuationFailed`: A long PCM cast could not be moved on to its next
///   segment (the speaker would not start it), so it ended there
/// - `SpeakerLost`: The cast's leading speaker stopped answering while other
///   speakers did: another room took the cast on, or, with no room of the
///   cast left to take it, the cast ended
/// - `NetworkLost`: The companion lost its network, and the cast's leading
///   speaker, which starved meanwhile, could not be started again: the whole
///   cast ended
/// - `NeverFetched`: The speaker was told to play and never requested the
///   stream, which a firewall or VPN on the companion's computer usually causes
/// - `MoveFailed`: Sonos UPnP was switched off mid-cast and the cast could
///   not be moved to the speakers' local connection (a FLAC cast cannot), so
///   it ended there
///
/// Wire strings are snake_case and are part of the client protocol: never
/// rename an existing variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakerRemovalReason {
    SourceChanged,
    PlaybackStopped,
    SpeakerStopped,
    UserRemoved,
    SpeakerTakenOver,
    ContinuationFailed,
    SpeakerLost,
    NetworkLost,
    NeverFetched,
    MoveFailed,
}

/// Events broadcast to clients.
///
/// This enum categorizes all real-time events that can be sent to connected
/// clients. Each category has its own inner event type with specific variants.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "category", rename_all = "camelCase")]
pub enum BroadcastEvent {
    /// Events from Sonos speakers (GENA notifications).
    Sonos(SonosEvent),

    /// Events related to audio streaming.
    Stream(StreamEvent),

    /// Events related to network health and connectivity.
    Network(NetworkEvent),

    /// Events from topology discovery.
    Topology(TopologyEvent),

    /// Events related to latency measurement.
    Latency(LatencyEvent),
}

/// Events related to audio stream state changes.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StreamEvent {
    /// A new stream was created.
    Created {
        /// The unique identifier for the stream.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// A stream was removed/ended.
    Ended {
        /// The unique identifier for the stream.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// Playback started on a speaker.
    PlaybackStarted {
        /// The stream ID being played.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// The speaker IP address receiving the stream.
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        /// The full URL the speaker is fetching audio from.
        #[serde(rename = "streamUrl")]
        stream_url: String,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// Playback stopped on a speaker.
    PlaybackStopped {
        /// The stream ID that was stopped.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// The speaker IP address that stopped playback.
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        /// Reason for stopping (optional for backward compat).
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<SpeakerRemovalReason>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// Failed to stop playback on a speaker.
    PlaybackStopFailed {
        /// The stream ID that failed to stop.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// The speaker IP address that failed to stop.
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        /// Error message describing the failure.
        error: String,
        /// Reason for the attempted stop (optional for backward compat).
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<SpeakerRemovalReason>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// Audio from the casting browser reached this machine late often
    /// enough that every speaker on the stream had gaps: the smoothing
    /// (jitter buffer) ran dry at least twice in a minute.
    ///
    /// Emitted from a PCM connection's cadence, at most once every ten
    /// minutes per stream (see [`crate::stream::ingest_gaps`]). Names its
    /// stream, so it only reaches the client that owns it while it is live.
    IngestGaps {
        /// The stream whose audio arrived late.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// Gaps counted in the last minute.
        #[serde(rename = "gapsLastMinute")]
        gaps_last_minute: u32,
        /// The longest of those gaps in the audio's arrival, in ms,
        /// estimated as the smoothing plus the silence played after it ran
        /// dry. That assumes the smoothing was full when audio stopped, so
        /// after a partial refill it overstates the gap (and the
        /// suggestion).
        #[serde(rename = "worstGapMs")]
        worst_gap_ms: u32,
        /// The smoothing the stream runs with, in ms.
        #[serde(rename = "smoothingMs")]
        smoothing_ms: u32,
        /// The smallest smoothing step that would have covered the worst gap
        /// with 50 ms to spare. Absent when no step offered does: the gap is
        /// more than smoothing can cover.
        #[serde(
            rename = "suggestedSmoothingMs",
            skip_serializing_if = "Option::is_none"
        )]
        suggested_smoothing_ms: Option<u32>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// The household's Sonos UPnP was switched off while this stream played,
    /// so the cast was moved to the speakers' local Control API (port 1443)
    /// and started again there at the live edge: listeners may have heard a
    /// short skip. Sent once per stream and move, to the client that owns it.
    CastMoved {
        /// The stream that was moved.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// The companion's speaker-side audio settings changed. Sent to every
    /// client, so what they show about the speaker head start and the
    /// wording of their speaker notices never goes stale. Each setting
    /// applies from a speaker's next connection.
    CompanionAudioChanged {
        /// The settings as they now stand.
        #[serde(flatten)]
        audio: CompanionAudio,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
}

/// The companion's speaker-side audio settings, as clients show them and
/// word their speaker notices by. Owned by the companion: clients only
/// display them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionAudio {
    /// The speaker head start (PCM connect burst) each speaker is sent when
    /// it connects, in ms, as resolved at start-up. `0` is off.
    pub head_start_ms: u32,
    /// Whether an environment variable fixes the head start, so it can only
    /// be changed there.
    pub head_start_fixed: bool,
    /// Whether the speaker monitor, and with it the speaker notices, is on
    /// for new connections.
    pub speaker_monitor: bool,
    /// The clock drift correction mode new connections run under: `off`
    /// whenever the speaker monitor is.
    pub drift_compensation: crate::model::DriftMode,
    /// Whether a cast that asks for low delay gets it (see
    /// [`crate::state::Config::gives_low_delay`]).
    pub low_delay: bool,
}

impl CompanionAudio {
    /// The settings new connections get under `config`. The environment is
    /// not read here: `config` holds what was resolved at start-up, and
    /// where each value came from.
    pub fn from_config(config: &crate::state::Config) -> Self {
        use crate::companion_settings::SettingOrigin;
        use crate::model::drift_compensation_mode;
        use crate::model::pcm_connect_burst_ms;
        let speaker_monitor = config.speaker_monitor;
        Self {
            head_start_ms: u32::try_from(pcm_connect_burst_ms(config.pcm_connect_burst_ms))
                .unwrap_or(u32::MAX),
            head_start_fixed: config.setting_origins.pcm_connect_burst_ms == SettingOrigin::Env,
            speaker_monitor,
            drift_compensation: drift_compensation_mode(config.drift_compensation, speaker_monitor),
            low_delay: config.gives_low_delay(),
        }
    }
}

/// Network health status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NetworkHealth {
    /// All systems operational.
    #[default]
    Ok,
    /// Speakers discovered but communication is failing.
    Degraded,
}

/// Quality of the network path between this machine and one speaker, judged
/// from the TCP counters of the connection the speaker fetches audio over
/// (see [`crate::stream::link::LinkJudge`]).
///
/// For the log and as one input to the speaker notices: trouble on the link
/// alone is never a notice, since the speaker head start usually rides it
/// out. The jitter buffer (smoothing) does not help here at all: it only
/// evens out how audio reaches this machine, not how it leaves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkQuality {
    /// No retransmissions, timeouts or round-trip spikes in the last minute.
    Good,
    /// A few troubled samples in the last minute.
    Degraded,
    /// Repeated trouble or a retransmission timeout in the last minute: the
    /// link stalled for longer than one resend.
    Poor,
}

/// The speaker monitor's verdict on one speaker's buffer.
///
/// Wire strings are part of the client protocol: never rename a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeakerHealthState {
    /// Measuring, but the estimate is not yet precise or settled.
    Locking,
    /// The stream's codec gives no reserve to measure (any compressed
    /// codec): the speaker is polled and nothing is known to be wrong, but
    /// no reserve figures will come.
    Unmeasured,
    /// The reserve is measured and healthy.
    Ok,
    /// The speaker plays faster than the audio arrives and its reserve is
    /// projected to reach the low floor within thirty minutes.
    Draining,
    /// The reserve has fallen below the absolute floor sized from the
    /// speaker head start its connection was sent.
    Low,
    /// The speaker is known not to be playing.
    Paused,
    /// The speaker has stopped answering position polls.
    Stale,
    /// The speaker is playing something else.
    Dormant,
}

/// Events related to network health and speaker reachability.
///
/// The speaker health report dwarfs the other variants, but one goes out per
/// speaker every 30 s at most, so boxing it would buy nothing.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum NetworkEvent {
    /// Network health status changed.
    HealthChanged {
        /// Current health status.
        health: NetworkHealth,
        /// Human-readable reason for the status (if degraded).
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// How much audio a speaker fetching one of our streams holds ahead of
    /// its playhead (its reserve), and how fast that is changing.
    ///
    /// Measured by the speaker monitor from the speaker's reported position
    /// against the audio delivered and acknowledged on its connection. Sent
    /// with each rolled-up report (every 30 s) and whenever the state
    /// changes, while the speaker is monitored. Names its stream, so it only
    /// reaches the client that owns it while the stream is live.
    ///
    /// The low state is judged against `floor_ms`, an absolute floor sized
    /// from the speaker head start the connection was sent; `target_ms` is
    /// the level the reserve settled at once that head start had gone out.
    SpeakerHealth {
        /// The stream the speaker is fetching.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// The speaker fetching it.
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        /// The playback epoch of the speaker's current connection.
        #[serde(rename = "epochId")]
        epoch_id: u64,
        /// The monitor's verdict.
        state: SpeakerHealthState,
        /// Best estimate of the reserve, in milliseconds of audio delivered.
        #[serde(rename = "reserveMs", skip_serializing_if = "Option::is_none")]
        reserve_ms: Option<i32>,
        /// Half the width of the interval the reserve is known to lie in.
        #[serde(rename = "reservePrecisionMs", skip_serializing_if = "Option::is_none")]
        reserve_precision_ms: Option<u32>,
        /// The lowest the reserve fell to over the last report's window, on
        /// audio the speaker acknowledged where that is measured.
        #[serde(rename = "reserveMinMs", skip_serializing_if = "Option::is_none")]
        reserve_min_ms: Option<i32>,
        /// The level the reserve stayed above nine tenths of the last
        /// report's window, on the same basis as `reserve_min_ms`. The low
        /// state is judged on this, against `floor_ms`.
        #[serde(rename = "reserveP10Ms", skip_serializing_if = "Option::is_none")]
        reserve_p10_ms: Option<i32>,
        /// Whether `reserve_min_ms` and `reserve_p10_ms` are on acknowledged
        /// audio. Where the platform does not report acknowledgements they
        /// are the delivered-count estimate.
        #[serde(rename = "reserveAcked")]
        reserve_acked: bool,
        /// The reserve the speaker settled at on this connection once its
        /// head start had gone out, once learned.
        #[serde(rename = "targetMs", skip_serializing_if = "Option::is_none")]
        target_ms: Option<i32>,
        /// The speaker head start the connection was actually sent, in ms
        /// (PCM only): less than configured when the stream held too little
        /// audio when the speaker connected.
        #[serde(rename = "headStartMs", skip_serializing_if = "Option::is_none")]
        head_start_ms: Option<u32>,
        /// The speaker head start configured when the connection was made,
        /// in ms (PCM only).
        #[serde(
            rename = "headStartConfiguredMs",
            skip_serializing_if = "Option::is_none"
        )]
        head_start_configured_ms: Option<u32>,
        /// The acknowledged reserve below which the speaker is low, in ms,
        /// sized from `head_start_ms` (PCM only).
        #[serde(rename = "floorMs", skip_serializing_if = "Option::is_none")]
        floor_ms: Option<u32>,
        /// How far the worst acknowledgement lag of the last report's window
        /// stood above its median, in ms: the audio a Wi-Fi stall held back,
        /// less what is steadily in flight. Where acknowledgements are
        /// measured.
        #[serde(rename = "stallMs", skip_serializing_if = "Option::is_none")]
        stall_ms: Option<u32>,
        /// How much faster the speaker plays than audio arrives, in parts
        /// per million. Positive drains the reserve.
        #[serde(rename = "clockPpm", skip_serializing_if = "Option::is_none")]
        clock_ppm: Option<f32>,
        /// Standard error of `clock_ppm`.
        #[serde(rename = "clockSePpm", skip_serializing_if = "Option::is_none")]
        clock_se_ppm: Option<f32>,
        /// Seconds until the reserve reaches `floor_ms` at the net rate the
        /// speaker drains it (its clock less any drift correction applied),
        /// when it is measurably draining it.
        #[serde(rename = "timeToFloorS", skip_serializing_if = "Option::is_none")]
        time_to_floor_s: Option<u32>,
        /// The clock drift correction mode the connection was made under
        /// (PCM only).
        #[serde(rename = "driftMode", skip_serializing_if = "Option::is_none")]
        drift_mode: Option<crate::model::DriftMode>,
        /// The drift correction command, in ppm (positive inserts audio):
        /// applied with `on`, what it would be with `observe`. Absent with
        /// `off`.
        #[serde(rename = "commandPpm", skip_serializing_if = "Option::is_none")]
        command_ppm: Option<f32>,
        /// Audio drift correction has inserted into (positive) or removed
        /// from the connection so far, in ms. Only while it corrects the
        /// connection.
        #[serde(rename = "netInsertedMs", skip_serializing_if = "Option::is_none")]
        net_inserted_ms: Option<i32>,
        /// What the user should be told about this speaker, decided here so
        /// every client says the same thing (see
        /// [`crate::services::speaker_monitor::notice`]). Repeated in every
        /// report while it stands, under the same `noticeId`.
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<crate::model::SpeakerNotice>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
}

/// Events from topology discovery operations.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TopologyEvent {
    /// Zone groups discovered or updated.
    GroupsDiscovered {
        /// The discovered zone groups.
        groups: Vec<crate::sonos::types::ZoneGroup>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// Something changed in the household between two topology refreshes:
    /// a home-theatre satellite dropped off or came back, a device rebooted,
    /// a radio changed, a device vanished, or a group's members changed.
    ///
    /// Compared between SOAP answers only, never GENA bodies (which can be
    /// stale). Names no stream, so it reaches every client; the household is
    /// shared by everyone casting to it.
    MemberChanged {
        /// What changed.
        change: crate::model::MemberChange,
        /// Address of the device the change is about, when it is still in
        /// the household.
        #[serde(rename = "speakerIp", skip_serializing_if = "Option::is_none")]
        speaker_ip: Option<String>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
}

/// Where a [`PlayoutLatency`] took the speaker's share of the delay from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayoutSource {
    /// Not measured yet (or measured afresh): the head start sent plus the
    /// speaker's calibration, as its past connections settled, or on a
    /// low-delay connection what the speaker will be left holding.
    Prior,
    /// The speaker's measured reserve, locked and not mid-switch, or on a
    /// low-delay connection measured outright.
    Reserve,
}

/// The companion's estimate of how long audio takes from reaching it to
/// being played by one speaker, for video sync.
///
/// It is the cadence queue the audio waits in here plus the speaker's
/// reserve (the audio delivered to it and not yet played). What the browser
/// adds before the audio arrives and what the speaker adds after its
/// playhead (its output delay) are not in it. Sent only for PCM casts,
/// whose reserve is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayoutLatency {
    /// The queue plus the reserve (or its prior), in ms.
    pub companion_ms: u32,
    /// How far `companion_ms` may be off, in ms: the reserve's half-width
    /// (a bound, never below the measurement jitter allowance) combined
    /// with the queue's spread. A rough margin, not a standard deviation.
    pub uncertainty_ms: u32,
    /// Where the reserve figure came from.
    pub source: PlayoutSource,
    /// Starts at 1 and steps whenever the estimate may have stepped: a new
    /// connection, a change of `source` or a break in the speaker's
    /// measurements. Never for routine wobble, nor where a low-delay speaker
    /// is corrected: the estimate is the level after that all along.
    pub epoch: u32,
    /// The cadence queue, median over the last few seconds, in ms.
    pub queue_ms: u32,
    /// The reserve, or the prior used for it, in ms.
    pub reserve_ms: u32,
    /// The head start the connection was actually sent, in ms.
    pub head_start_ms: u32,
    /// The calibration the prior adds to the head start, in ms (what it
    /// would add, when the source is the reserve).
    pub calib_ms: i32,
}

/// Events related to audio latency measurement.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LatencyEvent {
    /// Latency measurement updated for a speaker.
    Updated {
        /// The stream ID being measured.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// The speaker IP address where latency was measured.
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        /// The playback epoch ID.
        #[serde(rename = "epochId")]
        epoch_id: u64,
        /// Measured latency in milliseconds.
        #[serde(rename = "latencyMs")]
        latency_ms: u64,
        /// Measurement jitter in milliseconds.
        #[serde(rename = "jitterMs")]
        jitter_ms: u64,
        /// Confidence score (0.0 - 1.0).
        confidence: f32,
        /// The playout latency estimate, for a PCM connection whose head
        /// start and cadence queue are known; absent otherwise.
        #[serde(skip_serializing_if = "Option::is_none")]
        playout: Option<PlayoutLatency>,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
    /// Latency measurement has gone stale.
    Stale {
        /// The stream ID that went stale.
        #[serde(rename = "streamId")]
        stream_id: String,
        /// The speaker IP address that went stale.
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        /// The epoch ID that went stale.
        #[serde(rename = "epochId")]
        epoch_id: u64,
        /// Unix timestamp in milliseconds.
        timestamp: u64,
    },
}

// From implementations for converting inner events to BroadcastEvent
impl From<SonosEvent> for BroadcastEvent {
    fn from(event: SonosEvent) -> Self {
        BroadcastEvent::Sonos(event)
    }
}

impl From<StreamEvent> for BroadcastEvent {
    fn from(event: StreamEvent) -> Self {
        BroadcastEvent::Stream(event)
    }
}

impl From<NetworkEvent> for BroadcastEvent {
    fn from(event: NetworkEvent) -> Self {
        BroadcastEvent::Network(event)
    }
}

impl From<TopologyEvent> for BroadcastEvent {
    fn from(event: TopologyEvent) -> Self {
        BroadcastEvent::Topology(event)
    }
}

impl From<LatencyEvent> for BroadcastEvent {
    fn from(event: LatencyEvent) -> Self {
        BroadcastEvent::Latency(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wire strings are protocol, shared with the extension's event
    /// handling — a rename here silently breaks the client.
    #[test]
    fn speaker_removal_reason_wire_strings() {
        let wire = |r: SpeakerRemovalReason| serde_json::to_string(&r).unwrap();

        assert_eq!(
            wire(SpeakerRemovalReason::SourceChanged),
            "\"source_changed\""
        );
        assert_eq!(
            wire(SpeakerRemovalReason::PlaybackStopped),
            "\"playback_stopped\""
        );
        assert_eq!(
            wire(SpeakerRemovalReason::SpeakerStopped),
            "\"speaker_stopped\""
        );
        assert_eq!(wire(SpeakerRemovalReason::UserRemoved), "\"user_removed\"");
        assert_eq!(
            wire(SpeakerRemovalReason::SpeakerTakenOver),
            "\"speaker_taken_over\""
        );
        assert_eq!(
            wire(SpeakerRemovalReason::ContinuationFailed),
            "\"continuation_failed\""
        );
        assert_eq!(
            wire(SpeakerRemovalReason::NeverFetched),
            "\"never_fetched\""
        );
        assert_eq!(
            crate::protocol_constants::SPEAKER_NEVER_FETCHED,
            "never_fetched"
        );
        assert_eq!(wire(SpeakerRemovalReason::SpeakerLost), "\"speaker_lost\"");
        assert_eq!(wire(SpeakerRemovalReason::NetworkLost), "\"network_lost\"");
        assert_eq!(wire(SpeakerRemovalReason::MoveFailed), "\"move_failed\"");
    }

    /// The latency event's shape is protocol, shared with the extension's
    /// zod schema: the playout estimate is camelCase, and left out when
    /// there is none.
    #[test]
    fn latency_updated_wire_shape() {
        let updated = |playout| {
            BroadcastEvent::Latency(LatencyEvent::Updated {
                stream_id: "s".into(),
                speaker_ip: "192.168.1.31".into(),
                epoch_id: 2,
                latency_ms: 900,
                jitter_ms: 12,
                confidence: 0.5,
                playout,
                timestamp: 1,
            })
        };
        let with = updated(Some(PlayoutLatency {
            companion_ms: 710,
            uncertainty_ms: 61,
            source: PlayoutSource::Prior,
            epoch: 1,
            queue_ms: 190,
            reserve_ms: 520,
            head_start_ms: 500,
            calib_ms: 20,
        }));
        assert_eq!(
            serde_json::to_value(&with).unwrap(),
            serde_json::json!({
                "category": "latency",
                "type": "updated",
                "streamId": "s",
                "speakerIp": "192.168.1.31",
                "epochId": 2,
                "latencyMs": 900,
                "jitterMs": 12,
                "confidence": 0.5,
                "playout": {
                    "companionMs": 710,
                    "uncertaintyMs": 61,
                    "source": "prior",
                    "epoch": 1,
                    "queueMs": 190,
                    "reserveMs": 520,
                    "headStartMs": 500,
                    "calibMs": 20,
                },
                "timestamp": 1,
            })
        );
        let without = serde_json::to_value(updated(None)).unwrap();
        assert!(without.get("playout").is_none(), "{without}");
        assert_eq!(
            serde_json::to_value(PlayoutSource::Reserve).unwrap(),
            serde_json::json!("reserve")
        );
    }

    /// The speaker health event's shape is protocol, shared with the
    /// extension's zod schema: field names, state strings and which fields
    /// are left out when unknown.
    #[test]
    fn speaker_health_wire_shape() {
        let event = BroadcastEvent::Network(NetworkEvent::SpeakerHealth {
            stream_id: "s".into(),
            speaker_ip: "192.168.1.31".into(),
            epoch_id: 3,
            state: SpeakerHealthState::Draining,
            reserve_ms: Some(512),
            reserve_precision_ms: Some(34),
            reserve_min_ms: Some(431),
            reserve_p10_ms: Some(470),
            reserve_acked: true,
            target_ms: Some(540),
            head_start_ms: Some(500),
            head_start_configured_ms: Some(500),
            floor_ms: Some(150),
            stall_ms: Some(90),
            clock_ppm: Some(39.75),
            clock_se_ppm: Some(7.25),
            time_to_floor_s: Some(900),
            drift_mode: Some(crate::model::DriftMode::Observe),
            command_ppm: Some(38.5),
            net_inserted_ms: None,
            notice: Some(crate::model::SpeakerNotice {
                kind: crate::model::SpeakerNoticeKind::DriftUncorrected,
                notice_id: 2,
                stall_ms: None,
                left_ms: None,
                head_start_ms: Some(500),
                suggested_head_start_ms: None,
                minutes: Some(15),
                restart_helps: true,
                cause: None,
            }),
            timestamp: 1,
        });
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "category": "network",
                "type": "speakerHealth",
                "streamId": "s",
                "speakerIp": "192.168.1.31",
                "epochId": 3,
                "state": "draining",
                "reserveMs": 512,
                "reservePrecisionMs": 34,
                "reserveMinMs": 431,
                "reserveP10Ms": 470,
                "reserveAcked": true,
                "targetMs": 540,
                "headStartMs": 500,
                "headStartConfiguredMs": 500,
                "floorMs": 150,
                "stallMs": 90,
                "clockPpm": 39.75,
                "clockSePpm": 7.25,
                "timeToFloorS": 900,
                "driftMode": "observe",
                "commandPpm": 38.5,
                "notice": {
                    "kind": "drift_uncorrected",
                    "noticeId": 2,
                    "headStartMs": 500,
                    "minutes": 15,
                    "restartHelps": true,
                },
                "timestamp": 1,
            })
        );

        let locking = BroadcastEvent::Network(NetworkEvent::SpeakerHealth {
            stream_id: "s".into(),
            speaker_ip: "192.168.1.31".into(),
            epoch_id: 3,
            state: SpeakerHealthState::Locking,
            reserve_ms: None,
            reserve_precision_ms: None,
            reserve_min_ms: None,
            reserve_p10_ms: None,
            reserve_acked: false,
            target_ms: None,
            head_start_ms: None,
            head_start_configured_ms: None,
            floor_ms: None,
            stall_ms: None,
            clock_ppm: None,
            clock_se_ppm: None,
            time_to_floor_s: None,
            drift_mode: None,
            command_ppm: None,
            net_inserted_ms: None,
            notice: None,
            timestamp: 1,
        });
        assert_eq!(
            serde_json::to_value(&locking).unwrap(),
            serde_json::json!({
                "category": "network",
                "type": "speakerHealth",
                "streamId": "s",
                "speakerIp": "192.168.1.31",
                "epochId": 3,
                "state": "locking",
                "reserveAcked": false,
                "timestamp": 1,
            })
        );
    }

    #[test]
    fn speaker_health_state_wire_strings() {
        let wire = |s: SpeakerHealthState| serde_json::to_string(&s).unwrap();
        assert_eq!(wire(SpeakerHealthState::Locking), "\"locking\"");
        assert_eq!(wire(SpeakerHealthState::Unmeasured), "\"unmeasured\"");
        assert_eq!(wire(SpeakerHealthState::Ok), "\"ok\"");
        assert_eq!(wire(SpeakerHealthState::Draining), "\"draining\"");
        assert_eq!(wire(SpeakerHealthState::Low), "\"low\"");
        assert_eq!(wire(SpeakerHealthState::Paused), "\"paused\"");
        assert_eq!(wire(SpeakerHealthState::Stale), "\"stale\"");
        assert_eq!(wire(SpeakerHealthState::Dormant), "\"dormant\"");
    }

    /// A moved cast rides the stream category; its shape is protocol, shared
    /// with the extension.
    #[test]
    fn cast_moved_wire_shape() {
        let moved = BroadcastEvent::Stream(StreamEvent::CastMoved {
            stream_id: "s".into(),
            timestamp: 1,
        });
        assert_eq!(
            serde_json::to_value(&moved).unwrap(),
            serde_json::json!({ "category": "stream", "type": "castMoved", "streamId": "s", "timestamp": 1 })
        );
    }

    /// The ingest-gap and companion-audio events ride the stream category;
    /// their shapes are protocol, shared with the extension.
    #[test]
    fn ingest_gaps_and_companion_audio_wire_shapes() {
        let gaps = BroadcastEvent::Stream(StreamEvent::IngestGaps {
            stream_id: "s".into(),
            gaps_last_minute: 3,
            worst_gap_ms: 620,
            smoothing_ms: 200,
            suggested_smoothing_ms: None,
            timestamp: 1,
        });
        assert_eq!(
            serde_json::to_value(&gaps).unwrap(),
            serde_json::json!({
                "category": "stream",
                "type": "ingestGaps",
                "streamId": "s",
                "gapsLastMinute": 3,
                "worstGapMs": 620,
                "smoothingMs": 200,
                "timestamp": 1,
            })
        );

        let audio = BroadcastEvent::Stream(StreamEvent::CompanionAudioChanged {
            audio: CompanionAudio {
                head_start_ms: 750,
                head_start_fixed: true,
                speaker_monitor: false,
                drift_compensation: crate::model::DriftMode::Off,
                low_delay: false,
            },
            timestamp: 2,
        });
        assert_eq!(
            serde_json::to_value(&audio).unwrap(),
            serde_json::json!({
                "category": "stream",
                "type": "companionAudioChanged",
                "headStartMs": 750,
                "headStartFixed": true,
                "speakerMonitor": false,
                "driftCompensation": "off",
                "lowDelay": false,
                "timestamp": 2,
            })
        );
    }

    /// The member change event rides the topology category with its change
    /// nested under `change`, tagged by `kind`.
    #[test]
    fn member_changed_wire_shape() {
        let event = BroadcastEvent::Topology(TopologyEvent::MemberChanged {
            change: crate::model::MemberChange::DeviceRebooted {
                uuid: "RINCON_B".into(),
                from: 31,
                to: 32,
            },
            speaker_ip: Some("192.168.2.205".into()),
            timestamp: 7,
        });

        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::json!({
                "category": "topology",
                "type": "memberChanged",
                "change": { "kind": "deviceRebooted", "uuid": "RINCON_B", "from": 31, "to": 32 },
                "speakerIp": "192.168.2.205",
                "timestamp": 7,
            })
        );
    }
}
