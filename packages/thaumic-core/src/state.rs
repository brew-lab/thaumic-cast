//! Core application state types.
//!
//! Provides configuration ([`Config`], [`StreamingConfig`]), Sonos runtime
//! state ([`SonosState`]), and the speakers kept on disk: those added by hand
//! ([`ManualSpeakerConfig`]) and those of the last run ([`load_remembered_speakers`]).

use std::collections::HashSet;
use std::hash::Hash;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use dashmap::DashMap;
use parking_lot::{Mutex, RwLock};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;

use crate::model::DriftMode;
use crate::sonos::types::{HouseholdTopology, TransportState, ZoneGroup};

/// Configuration for audio streaming behavior.
///
/// Groups related streaming parameters that control concurrency,
/// buffering, and channel capacity.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StreamingConfig {
    /// Maximum number of concurrent audio streams.
    pub max_concurrent_streams: usize,

    /// Maximum frames to buffer for late-joining clients.
    /// Frames are 10 ms by default (the extension's default and every capture
    /// packet), so 50 frames ≈ 500 ms of audio. A compressed connection is
    /// served all of it. A PCM stream's ring is sized up from this to hold the
    /// largest connect burst plus the largest jitter buffer (see
    /// [`crate::protocol_constants::pcm_ring_frames`]), and a new PCM
    /// connection is served only its burst plus its `jitter_buffer_ms` of it.
    pub buffer_frames: usize,

    /// Capacity of the broadcast channel for audio frames.
    pub channel_capacity: usize,

    /// Whether 16-bit stereo PCM casts are played with as little delay as the
    /// speakers allow, with no smoothing and no head start.
    ///
    /// Never read from or written to a config file: only the environment
    /// turns it on (see [`crate::utils::LOW_DELAY_ENV`]). Whether a given
    /// cast is one of those is on its stream (see
    /// [`crate::stream::StreamState::low_delay`]).
    #[serde(skip)]
    pub low_delay: bool,
}

impl StreamingConfig {
    /// Creates a new `StreamingConfig` with validated values.
    ///
    /// # Errors
    ///
    /// Returns an error if any value would cause runtime issues.
    pub fn new(
        max_concurrent_streams: usize,
        buffer_frames: usize,
        channel_capacity: usize,
    ) -> Result<Self, String> {
        let config = Self {
            max_concurrent_streams,
            buffer_frames,
            channel_capacity,
            low_delay: false,
        };
        config.validate()?;
        Ok(config)
    }

    /// Validates the configuration values.
    pub fn validate(&self) -> Result<(), String> {
        if self.max_concurrent_streams == 0 {
            return Err("max_concurrent_streams must be >= 1".to_string());
        }
        if self.buffer_frames == 0 {
            return Err("buffer_frames must be >= 1".to_string());
        }
        if self.buffer_frames > crate::protocol_constants::MAX_RING_FRAMES {
            return Err(format!(
                "buffer_frames must be <= {}",
                crate::protocol_constants::MAX_RING_FRAMES
            ));
        }
        if self.channel_capacity == 0 {
            return Err(
                "channel_capacity must be >= 1 (broadcast::channel panics on 0)".to_string(),
            );
        }
        Ok(())
    }
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            max_concurrent_streams: 10,
            buffer_frames: 50,
            channel_capacity: 500,
            low_delay: false,
        }
    }
}

/// Configuration for the Thaumic Cast application.
///
/// All fields have sensible defaults.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    // Server
    /// Preferred port for the HTTP/WS server (0 = auto-allocate).
    pub preferred_port: u16,

    // Discovery
    /// Interval for refreshing the Sonos topology (seconds).
    pub topology_refresh_interval: u64,

    // Streaming
    /// Streaming configuration.
    #[serde(default)]
    pub streaming: StreamingConfig,

    // Access control
    /// Whether `GET /stream/{id}/live` refuses addresses the stream is not for.
    ///
    /// A stream id is not a secret: the server hands the stream URL to a Sonos
    /// speaker, and the speaker republishes it as `CurrentTrackURI` to any
    /// unauthenticated device on the LAN that asks. Every fetch is therefore
    /// checked against the addresses the stream is actually playing on, plus
    /// this machine.
    ///
    /// Defaults to `false`, which **logs and serves**: a fetch from an
    /// unexpected address is reported at `warn` and still gets its audio. A
    /// wrongly refused fetch is dead air with nothing in the UI to explain it,
    /// so the first release observes real households before anyone enforces.
    /// Set to `true` once the logs show no unexpected addresses. Only the
    /// headless server exposes the option today (`strict_stream_access` in its
    /// config, or `THAUMIC_STRICT_STREAM_ACCESS`); the desktop app runs with
    /// the default.
    ///
    /// Known gap once enforced: sessions are keyed by the speaker's address,
    /// and nothing rewrites a live session when a speaker is renumbered
    /// mid-cast (DHCP renewal, reboot). That speaker's next fetch comes from
    /// an address the stream does not list and is refused until playback is
    /// restarted. With the flag off the fetch is served and logged, which is
    /// how often this happens gets measured.
    ///
    /// What it does not do: the allowlist is simply whatever the control API
    /// has been told to play on, and `POST /api/playback/start` is
    /// unauthenticated like the rest of the LAN API — it accepts any address as
    /// a speaker. A device that can reach that endpoint can therefore name
    /// itself and be admitted. This flag closes the passive hole, where a
    /// stream URL is readable off any speaker by anyone; it is not a defence
    /// against someone actively driving the control API, which needs
    /// authentication there instead.
    #[serde(default)]
    pub strict_stream_access: bool,

    // Diagnostics
    /// Whether the server keeps an eye on each speaker playing one of its
    /// streams by asking it for its playback position every few seconds.
    ///
    /// Defaults to `true`. A speaker that fetches a stream is polled with a
    /// quiet `GetPositionInfo` every two to three seconds (about 24 calls a
    /// minute, and never more than 120 a minute across the whole process), so
    /// a speaker that is about to run out of audio shows up in the log before
    /// it is heard. Speakers that never fetch the stream themselves, such as
    /// grouped speakers following a coordinator and home-theatre satellites,
    /// are never polled.
    ///
    /// `false` restores the earlier behaviour: a cast is only polled when its
    /// client asked for video sync, which needs the polls and keeps them
    /// whatever this says. The setting is read once per speaker connection,
    /// so a change applies from each speaker's next connection without a
    /// restart. The value here is the one in effect: the environment was
    /// settled at start-up (see [`crate::companion_settings`]).
    #[serde(default = "default_speaker_monitor")]
    pub speaker_monitor: bool,

    // Streaming
    /// Milliseconds of already-captured audio a PCM connection is sent as fast
    /// as TCP takes it when a speaker's GET starts, before real-time pacing
    /// takes over. `0` turns the burst off.
    ///
    /// Defaults to [`DEFAULT_PCM_CONNECT_BURST_MS`]. Paced from its first
    /// frame, a speaker never holds more than a few tens of milliseconds of
    /// audio ahead of its playhead, and a Wi-Fi retransmission burst outlasts
    /// that; the burst leaves it this much in hand, on every connection
    /// including a resume. End-to-end latency grows by the same amount, which
    /// video sync accounts for. The server's own jitter buffer is kept on top,
    /// so a stream whose ring does not yet hold both (a connection moments
    /// after the stream starts) bursts only what it has beyond the jitter
    /// buffer. Values above [`MAX_PCM_CONNECT_BURST_MS`] are clamped. Compressed
    /// codecs are unaffected. Read once per connection. The
    /// value here is the one in effect: the environment was settled at
    /// start-up (see [`crate::companion_settings`]).
    ///
    /// [`DEFAULT_PCM_CONNECT_BURST_MS`]: crate::protocol_constants::DEFAULT_PCM_CONNECT_BURST_MS
    /// [`MAX_PCM_CONNECT_BURST_MS`]: crate::protocol_constants::MAX_PCM_CONNECT_BURST_MS
    #[serde(default = "default_pcm_connect_burst_ms")]
    pub pcm_connect_burst_ms: u64,

    /// Clock drift correction for PCM streams: `on` stretches or squeezes
    /// each speaker's audio by at most 150 ppm to hold its head start level
    /// over long casts, `observe` works out and logs what it would do while
    /// leaving the audio byte for byte as captured, `off` does neither.
    ///
    /// Defaults to [`DriftMode::On`]. Correction steers by the speaker
    /// monitor, so with [`Self::speaker_monitor`] off it is off. Read once
    /// per connection, so a change applies from each speaker's next
    /// connection. The value here is the one asked for, the environment
    /// included, which was settled at start-up (see
    /// [`crate::companion_settings`]).
    #[serde(default)]
    pub drift_compensation: DriftMode,

    /// Where the three settings above came from, as recorded when they were
    /// resolved at start-up. Never read from or written to a file.
    #[serde(skip)]
    pub setting_origins: crate::companion_settings::SettingOrigins,
}

/// Speaker monitoring is on unless switched off.
fn default_speaker_monitor() -> bool {
    true
}

/// The PCM connect burst is on unless switched off.
fn default_pcm_connect_burst_ms() -> u64 {
    crate::protocol_constants::DEFAULT_PCM_CONNECT_BURST_MS
}

impl Default for Config {
    fn default() -> Self {
        Self {
            preferred_port: 0,
            topology_refresh_interval: 30,
            streaming: StreamingConfig::default(),
            strict_stream_access: false,
            speaker_monitor: default_speaker_monitor(),
            pcm_connect_burst_ms: default_pcm_connect_burst_ms(),
            drift_compensation: DriftMode::default(),
            setting_origins: crate::companion_settings::SettingOrigins::default(),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Sonos Runtime State
// ─────────────────────────────────────────────────────────────────────────────

/// Runtime state for discovered Sonos groups and their statuses.
///
/// # Concurrency design
///
/// - `groups` uses `RwLock<Vec<_>>` because it's replaced atomically during
///   topology refreshes and always read as a whole collection.
/// - Other fields use `DashMap` for fine-grained concurrent access by coordinator IP,
///   supporting frequent per-group GENA event updates without blocking readers.
#[derive(Debug, Default)]
pub struct SonosState {
    /// Current zone groups in the system.
    ///
    /// Updated atomically during topology discovery; read as a complete list.
    pub groups: RwLock<Vec<ZoneGroup>>,
    /// Map of speaker IP to its UUID, for every speaker any read of the
    /// household has listed. A later read can leave a speaker that plays on
    /// out, a room new to us can be listed in a group without a leader, and
    /// `groups` is cleared when no speaker answers (issue #469).
    known_uuids: DashMap<String, String>,
    /// Map of coordinator IP to their current transport state (from GENA).
    pub transport_states: DashMap<String, TransportState>,
    /// When each entry of `transport_states` last arrived in a GENA NOTIFY.
    ///
    /// Sonos only notifies on change, and a subscription whose callback has
    /// become unreachable still renews, so an old entry may be right or may
    /// be stale; the age is what lets a reader tell a state heard since it
    /// started watching from one it cannot vouch for.
    pub transport_state_received: DashMap<String, Instant>,
    /// Map of coordinator IP to their current group volume level (0-100).
    pub group_volumes: DashMap<String, u8>,
    /// Map of coordinator IP to their group mute status.
    pub group_mutes: DashMap<String, bool>,
    /// Map of coordinator IP to their fixed volume status.
    /// True indicates volume cannot be adjusted (line-level output).
    pub group_volume_fixed: DashMap<String, bool>,
    /// Speakers moving from one PCM segment of a cast to the next, and the
    /// transport state shown for each meanwhile (see
    /// [`Self::hold_transport`]). `transport_states` keeps what GENA said.
    transport_holds: DashMap<String, TransportHold>,
}

/// A speaker whose transport is held (see [`SonosState::hold_transport`]).
#[derive(Debug)]
struct TransportHold {
    /// The state clients are shown.
    shown: TransportState,
    /// When the hold began.
    since: Instant,
}

impl SonosState {
    /// Serializes the current state to JSON.
    ///
    /// Returns a JSON object containing groups, transport states, volumes, and mute states.
    /// A speaker moving from one PCM segment to the next shows the state it
    /// was in before the switch (see [`Self::hold_transport`]).
    pub fn to_json(&self) -> serde_json::Value {
        let mut transport_states = dashmap_to_json(&self.transport_states);
        for hold in self.transport_holds.iter() {
            transport_states.insert(hold.key().clone(), json!(hold.shown));
        }
        json!({
            "groups": *self.groups.read(),
            "transportStates": transport_states,
            "groupVolumes": dashmap_to_json(&self.group_volumes),
            "groupMutes": dashmap_to_json(&self.group_mutes),
            "groupVolumeFixed": dashmap_to_json(&self.group_volume_fixed),
        })
    }

    /// Removes stale entries from state maps based on current topology.
    ///
    /// Called after topology changes to garbage-collect orphaned entries for
    /// speakers that have disappeared from the network entirely.
    ///
    /// # Arguments
    /// * `valid_speaker_ips` - Set of IPs for all currently discovered speakers
    pub fn cleanup_stale_entries(&self, valid_speaker_ips: &HashSet<String>) {
        self.transport_states
            .retain(|ip, _| valid_speaker_ips.contains(ip));
        self.transport_state_received
            .retain(|ip, _| valid_speaker_ips.contains(ip));
        self.transport_holds
            .retain(|ip, _| valid_speaker_ips.contains(ip));

        // Retain volume/mute data for any speaker still in the topology, not just
        // coordinators. During sync sessions, RenderingControl events populate
        // per-speaker entries for slaves. If we only kept coordinator entries,
        // periodic topology refreshes would discard slave volume data, creating a
        // gap when the sync session tears down (RC unsubscribed, GRC not yet
        // re-subscribed) that causes the UI to fall back to default values.
        self.group_volumes
            .retain(|ip, _| valid_speaker_ips.contains(ip));
        self.group_mutes
            .retain(|ip, _| valid_speaker_ips.contains(ip));
        self.group_volume_fixed
            .retain(|ip, _| valid_speaker_ips.contains(ip));
    }

    /// Records a transport state heard in a GENA NOTIFY, and when it arrived.
    pub fn record_transport_state(&self, speaker_ip: &str, state: TransportState) {
        self.transport_states.insert(speaker_ip.to_string(), state);
        self.transport_state_received
            .insert(speaker_ip.to_string(), Instant::now());
    }

    /// When `speaker_ip`'s transport state was last recorded, which tells
    /// whether an event came while the speaker was being asked.
    pub fn transport_heard_at(&self, speaker_ip: &str) -> Option<Instant> {
        self.transport_state_received.get(speaker_ip).map(|t| *t)
    }

    /// Starts showing clients `speaker_ip`'s transport as it is now while it
    /// moves from one PCM segment of a cast to the next: until
    /// [`Self::release_transport`], a STOPPED or TRANSITIONING that is only
    /// the switch is recorded but not shown (see [`Self::screen_transport`]).
    /// A speaker already in one of those states shows PLAYING, which it was
    /// in before the switch began. Holding a speaker already held keeps its
    /// state.
    pub fn hold_transport(&self, speaker_ip: &str) {
        let now = self.transport_states.get(speaker_ip).map(|s| *s);
        self.transport_holds
            .entry(speaker_ip.to_string())
            .or_insert_with(|| TransportHold {
                shown: match now {
                    Some(state @ (TransportState::Playing | TransportState::Paused)) => state,
                    _ => TransportState::Playing,
                },
                since: Instant::now(),
            });
    }

    /// Whether a transport state `speaker_ip` reported is shown to clients:
    /// not while the speaker is held (see [`Self::hold_transport`]) and the
    /// state is STOPPED or TRANSITIONING. A state that is shown while held
    /// becomes the one snapshots show.
    pub fn screen_transport(&self, speaker_ip: &str, state: TransportState) -> bool {
        let Some(mut hold) = self.transport_holds.get_mut(speaker_ip) else {
            return true;
        };
        match state {
            TransportState::Stopped | TransportState::Transitioning => false,
            TransportState::Playing | TransportState::Paused => {
                hold.shown = state;
                true
            }
        }
    }

    /// Stops holding `speaker_ip`'s transport. Returns the state GENA last
    /// reported for it if that differs from the one shown, so the caller
    /// can tell clients.
    pub fn release_transport(&self, speaker_ip: &str) -> Option<TransportState> {
        let (_, hold) = self.transport_holds.remove(speaker_ip)?;
        let recorded = self.transport_states.get(speaker_ip).map(|s| *s)?;
        (recorded != hold.shown).then_some(recorded)
    }

    /// [`Self::release_transport`] for a speaker that follows another: returns
    /// only a state heard since the hold began. A follower is usually not
    /// subscribed to, so an older one can be a STOPPED from before it joined
    /// the cast, while it plays (issue #472).
    pub fn release_follower_transport(&self, speaker_ip: &str) -> Option<TransportState> {
        let (_, hold) = self.transport_holds.remove(speaker_ip)?;
        // The time first: it is recorded last, so a new one has its state.
        let heard = self.transport_heard_at(speaker_ip)?;
        let recorded = self.transport_states.get(speaker_ip).map(|s| *s)?;
        (heard > hold.since && recorded != hold.shown).then_some(recorded)
    }

    /// Every speaker's transport state as clients are shown it: what GENA
    /// last reported, except for a speaker moving from one PCM segment to
    /// the next, which shows its state from before the switch (see
    /// [`Self::hold_transport`]).
    pub fn shown_transport_states(&self) -> std::collections::HashMap<String, TransportState> {
        let mut states: std::collections::HashMap<String, TransportState> = self
            .transport_states
            .iter()
            .map(|entry| (entry.key().clone(), *entry.value()))
            .collect();
        for hold in self.transport_holds.iter() {
            states.insert(hold.key().clone(), hold.shown);
        }
        states
    }

    /// Whether `speaker_ip`'s transport is held (see [`Self::hold_transport`]).
    pub fn is_transport_held(&self, speaker_ip: &str) -> bool {
        self.transport_holds.contains_key(speaker_ip)
    }

    /// Looks up a coordinator's UUID by their IP address.
    ///
    /// Returns the RINCON_xxx UUID if found, None if no matching coordinator.
    #[must_use]
    pub fn get_coordinator_uuid_by_ip(&self, ip: &str) -> Option<String> {
        self.groups
            .read()
            .iter()
            .find(|g| g.coordinator_ip == ip)
            .map(|g| g.coordinator_uuid.clone())
    }

    /// Looks up any speaker's UUID by their IP address.
    ///
    /// Searches all members across all groups, not just coordinators, then
    /// the speakers earlier reads listed (see [`Self::remember_uuids`]).
    /// Returns the RINCON_xxx UUID if found, None if no matching speaker.
    #[must_use]
    pub fn get_member_uuid_by_ip(&self, ip: &str) -> Option<String> {
        self.groups
            .read()
            .iter()
            .flat_map(|g| g.members.iter())
            .find(|m| m.ip == ip)
            .map(|m| m.uuid.clone())
            .or_else(|| self.known_uuids.get(ip).map(|uuid| uuid.clone()))
    }

    /// Remembers the UUID of every speaker in `household`, whichever group it
    /// is in, for [`Self::get_member_uuid_by_ip`].
    pub fn remember_uuids(&self, household: &HouseholdTopology) {
        for (ip, uuid) in household.uuid_by_ip() {
            self.known_uuids.insert(ip, uuid);
        }
    }

    /// [`Self::remember_uuids`] from [`Self::groups`], after a read that comes
    /// without a household (port 1443).
    pub fn remember_group_uuids(&self) {
        for member in self.groups.read().iter().flat_map(|g| &g.members) {
            self.known_uuids
                .insert(member.ip.clone(), member.uuid.clone());
        }
    }
}

/// Converts a DashMap to a JSON object map.
fn dashmap_to_json<K, V>(map: &DashMap<K, V>) -> serde_json::Map<String, serde_json::Value>
where
    K: Eq + Hash + Clone + ToString,
    V: Clone + Serialize,
{
    map.iter()
        .map(|r| (r.key().to_string(), json!(r.value().clone())))
        .collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// Manual Speaker Configuration (persisted)
// ─────────────────────────────────────────────────────────────────────────────

const MANUAL_SPEAKERS_FILE: &str = "manual_speakers.json";

/// Global mutex to serialize all manual speaker config file operations.
/// Prevents race conditions from concurrent add/remove operations.
static CONFIG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn config_lock() -> &'static Mutex<()> {
    CONFIG_LOCK.get_or_init(|| Mutex::new(()))
}

/// Persisted configuration for manually added speakers.
///
/// Used when auto-discovery fails due to network configuration (VPN, firewall, etc.).
/// These IPs are probed alongside auto-discovered speakers during topology refresh.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ManualSpeakerConfig {
    /// Manually configured speaker IP addresses.
    pub speaker_ips: Vec<String>,
}

impl ManualSpeakerConfig {
    /// Loads manual speaker configuration from the app data directory.
    ///
    /// Returns default (empty) config if file doesn't exist or is invalid.
    pub fn load(app_data_dir: &std::path::Path) -> Self {
        read_json(app_data_dir, MANUAL_SPEAKERS_FILE)
    }

    /// Saves manual speaker configuration to the app data directory.
    ///
    /// Uses atomic write (temp file + rename) to prevent corruption on crash.
    /// Creates the directory if it doesn't exist.
    pub fn save(&self, app_data_dir: &std::path::Path) -> std::io::Result<()> {
        write_json(app_data_dir, MANUAL_SPEAKERS_FILE, self)
    }

    /// Adds an IP address if not already present.
    ///
    /// Returns true if the IP was added, false if already present.
    fn add_ip(&mut self, ip: String) -> bool {
        if self.speaker_ips.contains(&ip) {
            false
        } else {
            self.speaker_ips.push(ip);
            true
        }
    }

    /// Removes an IP address if present.
    ///
    /// Returns true if the IP was removed, false if not found.
    fn remove_ip(&mut self, ip: &str) -> bool {
        let len_before = self.speaker_ips.len();
        self.speaker_ips.retain(|i| i != ip);
        self.speaker_ips.len() < len_before
    }

    /// Atomically adds an IP address to the config file.
    ///
    /// Acquires a lock, loads the config, adds the IP (if not present), and saves.
    /// Idempotent - adding an existing IP is a no-op (skips disk write).
    pub fn add_ip_atomic(app_data_dir: &std::path::Path, ip: String) -> std::io::Result<()> {
        let _guard = config_lock().lock();
        let mut config = Self::load(app_data_dir);
        if config.add_ip(ip) {
            config.save(app_data_dir)?;
        }
        Ok(())
    }

    /// Atomically removes an IP address from the config file.
    ///
    /// Acquires a lock, loads the config, removes the IP (if present), and saves.
    /// Idempotent - removing a non-existent IP is a no-op (skips disk write).
    pub fn remove_ip_atomic(app_data_dir: &std::path::Path, ip: &str) -> std::io::Result<()> {
        let _guard = config_lock().lock();
        let mut config = Self::load(app_data_dir);
        if config.remove_ip(ip) {
            config.save(app_data_dir)?;
        }
        Ok(())
    }
}

const REMEMBERED_SPEAKERS_FILE: &str = "remembered_speakers.json";

/// The addresses of the speakers in the last groups read, for a start that has
/// found none yet.
pub(crate) fn load_remembered_speakers(app_data_dir: &Path) -> Vec<Ipv4Addr> {
    read_json(app_data_dir, REMEMBERED_SPEAKERS_FILE)
}

/// Keeps `ips` for [`load_remembered_speakers`].
pub(crate) fn save_remembered_speakers(
    app_data_dir: &Path,
    ips: &[Ipv4Addr],
) -> std::io::Result<()> {
    write_json(app_data_dir, REMEMBERED_SPEAKERS_FILE, &ips)
}

/// Reads `file` in `dir`; the default if there is none, or not a valid one.
fn read_json<T: DeserializeOwned + Default>(dir: &Path, file: &str) -> T {
    std::fs::read_to_string(dir.join(file))
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

/// Writes `value` to `file` in `dir`, making `dir` if need be. A temporary
/// file is renamed into place, so a crash leaves no half-written one.
fn write_json(dir: &Path, file: &str, value: &impl Serialize) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let temp_path = dir.join(format!("{file}.tmp"));
    std::fs::write(&temp_path, serde_json::to_string_pretty(value)?)?;
    std::fs::rename(&temp_path, dir.join(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonos::types::{HouseholdDevice, HouseholdGroup, HouseholdMember};

    /// While a speaker moves from one PCM segment to the next, the STOPPED
    /// and TRANSITIONING of the switch are recorded but neither broadcast
    /// nor shown in snapshots; releasing it reports what GENA last said if
    /// that differs from what was shown.
    #[test]
    fn a_held_speaker_shows_its_state_from_before_the_switch() {
        let state = SonosState::default();
        let ip = "192.168.1.10";
        state.record_transport_state(ip, TransportState::Playing);
        state.hold_transport(ip);
        assert!(state.is_transport_held(ip));

        state.record_transport_state(ip, TransportState::Stopped);
        assert!(!state.screen_transport(ip, TransportState::Stopped));
        assert!(!state.screen_transport(ip, TransportState::Transitioning));
        assert_eq!(
            state.shown_transport_states().get(ip),
            Some(&TransportState::Playing)
        );
        assert_eq!(state.to_json()["transportStates"][ip], "Playing");
        assert_eq!(
            *state.transport_states.get(ip).unwrap(),
            TransportState::Stopped,
            "still recorded"
        );
        assert!(state.screen_transport("192.168.1.99", TransportState::Stopped));

        // A pause is shown, and becomes what snapshots show.
        assert!(state.screen_transport(ip, TransportState::Paused));
        assert_eq!(state.to_json()["transportStates"][ip], "PAUSED_PLAYBACK");

        assert_eq!(state.release_transport(ip), Some(TransportState::Stopped));
        assert!(!state.is_transport_held(ip));
        assert_eq!(state.to_json()["transportStates"][ip], "Stopped");
        assert!(state.screen_transport(ip, TransportState::Stopped));
        assert_eq!(state.release_transport(ip), None, "not held");

        // Released on the state it showed: nothing to report.
        state.record_transport_state(ip, TransportState::Playing);
        state.hold_transport(ip);
        state.record_transport_state(ip, TransportState::Playing);
        assert_eq!(state.release_transport(ip), None);

        // Held while already stopped shows playing.
        state.record_transport_state(ip, TransportState::Transitioning);
        state.hold_transport(ip);
        assert_eq!(state.to_json()["transportStates"][ip], "Playing");
        assert_eq!(
            state.release_follower_transport(ip),
            None,
            "heard before the hold"
        );
        state.hold_transport(ip);
        state.record_transport_state(ip, TransportState::Stopped);
        assert_eq!(
            state.release_follower_transport(ip),
            Some(TransportState::Stopped)
        );
    }

    #[test]
    fn streaming_config_default_is_valid() {
        let config = StreamingConfig::default();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn streaming_config_rejects_zero_values() {
        assert!(StreamingConfig::new(0, 50, 100).is_err());
        assert!(StreamingConfig::new(10, 0, 100).is_err());
        assert!(StreamingConfig::new(10, 50, 0).is_err());
    }

    #[test]
    fn streaming_config_rejects_a_ring_past_the_cap() {
        use crate::protocol_constants::MAX_RING_FRAMES;
        assert!(StreamingConfig::new(10, MAX_RING_FRAMES, 100).is_ok());
        assert!(StreamingConfig::new(10, MAX_RING_FRAMES + 1, 100).is_err());
    }

    /// The low-delay mode is hidden: a config file can neither switch it on
    /// nor learn of it.
    #[test]
    fn a_settings_file_cannot_turn_low_delay_on() {
        let config: StreamingConfig = serde_json::from_str(
            r#"{"max_concurrent_streams":10,"buffer_frames":50,"channel_capacity":500,"low_delay":true}"#,
        )
        .expect("parses");
        assert!(!config.low_delay);

        let on = StreamingConfig {
            low_delay: true,
            ..config
        };
        let saved = serde_json::to_string(&on).expect("serialises");
        assert!(!saved.contains("low_delay"), "{saved}");
    }

    #[test]
    fn config_default_is_sensible() {
        let config = Config::default();
        assert_eq!(config.preferred_port, 0);
        assert_eq!(config.topology_refresh_interval, 30);
        assert!(config.speaker_monitor, "speaker monitoring ships on");
    }

    /// A config written before the field existed keeps monitoring on.
    #[test]
    fn speaker_monitor_defaults_on_when_absent() {
        let config: Config =
            serde_json::from_str(r#"{"preferred_port":0,"topology_refresh_interval":30}"#)
                .expect("parses");
        assert!(config.speaker_monitor);
        let config: Config = serde_json::from_str(
            r#"{"preferred_port":0,"topology_refresh_interval":30,"speaker_monitor":false}"#,
        )
        .expect("parses");
        assert!(!config.speaker_monitor);
    }

    /// The connect burst ships on, including for a config written before the
    /// field existed, and a config can switch it off.
    #[test]
    fn pcm_connect_burst_defaults_on_when_absent() {
        assert_eq!(Config::default().pcm_connect_burst_ms, 500);
        let config: Config =
            serde_json::from_str(r#"{"preferred_port":0,"topology_refresh_interval":30}"#)
                .expect("parses");
        assert_eq!(config.pcm_connect_burst_ms, 500);
        let config: Config = serde_json::from_str(
            r#"{"preferred_port":0,"topology_refresh_interval":30,"pcm_connect_burst_ms":0}"#,
        )
        .expect("parses");
        assert_eq!(config.pcm_connect_burst_ms, 0);
    }

    /// Drift correction ships on, including for a config written before
    /// the field existed, and a config that sets it keeps its value.
    #[test]
    fn drift_compensation_defaults_to_on_when_absent() {
        assert_eq!(Config::default().drift_compensation, DriftMode::On);
        let config: Config =
            serde_json::from_str(r#"{"preferred_port":0,"topology_refresh_interval":30}"#)
                .expect("parses");
        assert_eq!(config.drift_compensation, DriftMode::On);
        for (saved, mode) in [("observe", DriftMode::Observe), ("off", DriftMode::Off)] {
            let config: Config = serde_json::from_str(&format!(
                r#"{{"preferred_port":0,"topology_refresh_interval":30,"drift_compensation":"{saved}"}}"#,
            ))
            .expect("parses");
            assert_eq!(config.drift_compensation, mode);
        }
    }

    /// Proves: a speaker's UUID is still known once the groups no longer list
    /// it (issue #469).
    #[test]
    fn a_uuid_is_remembered_when_the_groups_lose_the_speaker() {
        let state = SonosState::default();
        state.remember_uuids(&HouseholdTopology {
            groups: vec![HouseholdGroup {
                members: vec![HouseholdMember {
                    device: HouseholdDevice {
                        uuid: "RINCON_A".to_string(),
                        ip: "192.168.1.10".to_string(),
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });

        let known = state.get_member_uuid_by_ip("192.168.1.10");
        assert_eq!(known.as_deref(), Some("RINCON_A"));
    }
}
