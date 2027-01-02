//! Trait abstractions for Sonos operations.
//!
//! These traits enable dependency injection for testability and modularity.
//! Services depend on traits rather than concrete implementations.

use async_trait::async_trait;

use crate::error::{DiscoveryResult, SoapResult};
use crate::sonos::discovery::Speaker;
use crate::sonos::soap::SoapError;
use crate::sonos::types::{PositionInfo, TransportState, ZoneGroupSnapshot};
use crate::stream::{AudioCodec, AudioFormat, StreamMetadata};

/// An item to queue as a speaker's next with
/// [`SonosPlayback::set_next_uri`]: the next segment of a PCM cast.
#[derive(Debug, Clone, Copy)]
pub struct NextItem<'a> {
    /// The stream URL, as for [`SonosPlayback::play_uri`] (without the
    /// extension Sonos is given).
    pub uri: &'a str,
    /// The audio codec, for the URI Sonos is given and its DIDL-Lite.
    pub codec: AudioCodec,
    /// The audio format.
    pub audio_format: &'a AudioFormat,
    /// Stream metadata for display, as for the cast's first item.
    pub metadata: Option<&'a StreamMetadata>,
    /// The album art URL.
    pub artwork_url: &'a str,
    /// Describe the item as a track of this many data bytes rather than a
    /// broadcast with no length (see [`crate::stream::PcmSegmentDidl`]).
    pub declared_data_bytes: Option<u64>,
}

/// Trait for Sonos playback control operations.
///
/// Used by `StreamCoordinator` to command speakers to play or stop.
#[async_trait]
pub trait SonosPlayback: Send + Sync {
    /// Commands a Sonos speaker to play a specific audio URI.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
    /// * `uri` - The audio stream URL to play
    /// * `codec` - The audio codec for proper URI formatting and DIDL-Lite metadata
    /// * `audio_format` - Audio format configuration (sample rate, channels, bit depth)
    /// * `metadata` - Optional stream metadata for display (title, artist, source)
    /// * `artwork_url` - URL to the static app icon for album art display
    async fn play_uri(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()>;

    /// Sets the audio URI a speaker plays (`SetAVTransportURI`), without the
    /// Play that [`SonosPlayback::play_uri`] follows it with.
    ///
    /// # Arguments
    /// As for [`SonosPlayback::play_uri`].
    async fn set_uri(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()>;

    /// Queues an item to play when the current one ends
    /// (`SetNextAVTransportURI`), without touching what plays now.
    ///
    /// A Sonos speaker fetches the queued item the moment the current one's
    /// body ends and switches to it once it has played out what it holds,
    /// with no gap. `SetAVTransportURI` clears it.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (the coordinator of a group)
    /// * `item` - The item to queue
    async fn set_next_uri(&self, ip: &str, item: &NextItem<'_>) -> SoapResult<()>;

    /// Sends a Play command to resume playback on a Sonos speaker.
    ///
    /// Unlike `play_uri`, this does NOT set the URI - it assumes the transport is
    /// already configured. Use this to resume a paused stream.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
    async fn play(&self, ip: &str) -> SoapResult<()>;

    /// Stops playback on a Sonos speaker.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
    async fn stop(&self, ip: &str) -> SoapResult<()>;

    /// Whether the cast of `stream_id` is on the group `group_id`, whichever
    /// room leads that now. Known over port 1443 alone: there a group keeps its
    /// id when its leader leaves it.
    fn casts_on_group(&self, _stream_id: &str, _group_id: &str) -> bool {
        false
    }

    /// Forgets what is kept here about a cast on a speaker that no longer
    /// answers, without sending it anything. Nothing is kept by default.
    ///
    /// # Arguments
    /// * `ip` - IP address of the lost speaker
    fn forget(&self, _ip: &str) {}

    /// Switches a speaker's source to its queue.
    ///
    /// Used after stopping a stream to clean up the transport URI so the user
    /// doesn't see a stale stream source in the Sonos app.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
    /// * `coordinator_uuid` - The speaker's RINCON_xxx UUID for building the queue URI
    async fn switch_to_queue(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()>;

    /// Gets the current playback position from a Sonos speaker.
    ///
    /// Used by `SpeakerMonitor` to measure the delay between stream source
    /// and speaker playback. Returns position info including RelTime which
    /// indicates current playback position within the track.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
    ///
    /// # Returns
    /// Position information including track number, duration, URI, and elapsed time.
    async fn get_position_info(&self, ip: &str) -> SoapResult<PositionInfo>;

    /// Gets a speaker's current transport state (`GetTransportInfo`).
    ///
    /// Used by the speaker monitor when the state GENA reported cannot be
    /// vouched for, so it can tell a paused speaker from a playing one.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
    async fn get_transport_info(&self, ip: &str) -> SoapResult<TransportState>;

    /// Sends a speaker one request only to see whether it answers, with the
    /// HTTP client's own timeouts: a speaker that cannot be reached fails
    /// with an error for which [`crate::sonos::soap::SoapError::never_connected`]
    /// holds.
    ///
    /// # Arguments
    /// * `ip` - IP address of the Sonos speaker
    async fn probe(&self, ip: &str) -> SoapResult<()>;

    /// Joins a speaker to a coordinator for synchronized playback.
    ///
    /// This sets the speaker's AVTransport URI to point to the coordinator using
    /// the x-rincon protocol. The speaker becomes a "slave" that syncs its playback
    /// timing to the coordinator, enabling synchronized multi-room audio.
    ///
    /// # Arguments
    /// * `ip` - IP address of the speaker to join (will become a slave)
    /// * `coordinator_uuid` - UUID of the coordinator speaker (RINCON_xxx format)
    async fn join_group(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()>;

    /// Makes a speaker leave its current group and become standalone.
    ///
    /// Uses the BecomeCoordinatorOfStandaloneGroup action to cleanly unjoin
    /// the speaker from any group it's currently part of.
    ///
    /// # Arguments
    /// * `ip` - IP address of the speaker to unjoin
    async fn leave_group(&self, ip: &str) -> SoapResult<()>;

    /// Makes a group's coordinator leave it, handing what it plays to one of
    /// its members without a stop; the other members follow that one.
    ///
    /// # Arguments
    /// * `ip` - IP address of the group's coordinator
    /// * `new_coordinator_uuid` - UUID of the member that takes over
    ///
    /// # Returns
    /// The address of the member that took over, where Sonos picks it (port
    /// 1443); `None` when it is the one named.
    async fn hand_over_group(
        &self,
        ip: &str,
        new_coordinator_uuid: &str,
    ) -> SoapResult<Option<String>>;

    /// Puts a speaker back into a group, with no Play: it plays what the
    /// group plays on its own, and a group the household paused stays paused.
    ///
    /// # Arguments
    /// * `ip` - IP address of the speaker to put back (it must stand alone)
    /// * `coordinator_uuid` - UUID of the group's current coordinator
    async fn rejoin_group(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()>;
}

/// Trait for Sonos topology operations.
///
/// Used by `TopologyMonitor` to fetch zone group information.
#[async_trait]
pub trait SonosTopology: Send + Sync {
    /// Fetches the current zone group state from a Sonos speaker: the zone
    /// groups, and the household structure they were read from.
    ///
    /// # Arguments
    /// * `ip` - IP address of any Sonos speaker on the network
    async fn get_zone_group_state(&self, ip: &str) -> SoapResult<ZoneGroupSnapshot>;

    /// Fetches the zone group state for the topology refresh, the one
    /// caller that decides how the household is controlled (UPnP, or the
    /// local Control API when UPnP is off). Every other caller uses
    /// [`Self::get_zone_group_state`], which follows that decision.
    ///
    /// # Arguments
    /// * `ip` - IP address of a Sonos speaker
    /// * `uuid` - The speaker's RINCON uuid, as discovery or the last
    ///   topology named it
    async fn refresh_zone_groups(&self, ip: &str, _uuid: &str) -> SoapResult<ZoneGroupSnapshot> {
        self.get_zone_group_state(ip).await
    }

    /// [`Self::refresh_zone_groups`] for speakers that have all just refused
    /// because UPnP is off, and of which only the addresses are known.
    ///
    /// # Arguments
    /// * `ips` - IP addresses of the speakers
    async fn refresh_refused(&self, _ips: &[String]) -> SoapResult<ZoneGroupSnapshot> {
        Err(SoapError::UpnpDisabled)
    }

    /// Reads a speaker's transport state, for a speaker just subscribed to
    /// whose first event may be lost, or one on port 1443 that nothing
    /// reports. `None` when it cannot be read, when a cast there reports it,
    /// or by a client that does not read it.
    ///
    /// # Arguments
    /// * `ip` - IP address of the speaker
    async fn read_transport_state(&self, _ip: &str) -> Option<TransportState> {
        None
    }
}

/// Trait for Sonos speaker discovery operations.
///
/// Used by `TopologyMonitor` and Tauri commands to discover speakers on the network.
#[async_trait]
pub trait SonosDiscovery: Send + Sync {
    /// Discovers Sonos speakers on the local network using SSDP.
    async fn discover_speakers(&self) -> DiscoveryResult<Vec<Speaker>>;

    /// Asks the device at `ip` which speaker it is. One answers this with
    /// UPnP switched off too.
    ///
    /// # Arguments
    /// * `ip` - IP address of the speaker
    async fn identify_speaker(&self, ip: &str) -> DiscoveryResult<Speaker>;
}

/// Trait for Sonos volume and mute control operations.
///
/// Used by API handlers to control speaker group volume and mute state.
#[async_trait]
pub trait SonosVolumeControl: Send + Sync {
    /// Gets the current group volume from the coordinator (0-100).
    ///
    /// # Arguments
    /// * `coordinator_ip` - IP address of the group coordinator
    async fn get_group_volume(&self, coordinator_ip: &str) -> SoapResult<u8>;

    /// Sets the group volume on the coordinator (0-100).
    ///
    /// # Arguments
    /// * `coordinator_ip` - IP address of the group coordinator
    /// * `volume` - Desired volume level (0-100, values > 100 are clamped)
    async fn set_group_volume(&self, coordinator_ip: &str, volume: u8) -> SoapResult<()>;

    /// Gets the current group mute state from the coordinator.
    ///
    /// # Arguments
    /// * `coordinator_ip` - IP address of the group coordinator
    async fn get_group_mute(&self, coordinator_ip: &str) -> SoapResult<bool>;

    /// Sets the group mute state on the coordinator.
    ///
    /// # Arguments
    /// * `coordinator_ip` - IP address of the group coordinator
    /// * `mute` - `true` to mute, `false` to unmute
    async fn set_group_mute(&self, coordinator_ip: &str, mute: bool) -> SoapResult<()>;

    /// Gets volume from an individual speaker (0-100).
    ///
    /// Uses the RenderingControl service to query a single speaker's volume,
    /// independent of its group membership.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker
    async fn get_speaker_volume(&self, speaker_ip: &str) -> SoapResult<u8>;

    /// Sets volume on an individual speaker (0-100).
    ///
    /// Uses the RenderingControl service to control a single speaker's volume,
    /// independent of its group membership. This enables per-room volume control
    /// during synchronized multi-room playback where multiple rooms are x-rincon
    /// joined but should maintain independent volume levels.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker
    /// * `volume` - Desired volume level (0-100, values > 100 are clamped)
    async fn set_speaker_volume(&self, speaker_ip: &str, volume: u8) -> SoapResult<()>;

    /// Whether an individual speaker's output is fixed (line level), so its
    /// volume cannot be set.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker
    async fn get_speaker_output_fixed(&self, speaker_ip: &str) -> SoapResult<bool>;

    /// Gets mute state from an individual speaker.
    ///
    /// Uses the RenderingControl service to query a single speaker's mute state,
    /// independent of its group membership.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker
    async fn get_speaker_mute(&self, speaker_ip: &str) -> SoapResult<bool>;

    /// Sets mute state on an individual speaker.
    ///
    /// Uses the RenderingControl service to control a single speaker's mute state,
    /// independent of its group membership. This enables per-room mute control
    /// during synchronized multi-room playback.
    ///
    /// # Arguments
    /// * `speaker_ip` - IP address of the speaker
    /// * `mute` - `true` to mute, `false` to unmute
    async fn set_speaker_mute(&self, speaker_ip: &str, mute: bool) -> SoapResult<()>;
}

// ─────────────────────────────────────────────────────────────────────────────
// Combined Traits (for trait objects)
// ─────────────────────────────────────────────────────────────────────────────

/// Combined trait for topology monitoring operations.
///
/// Used by `TopologyMonitor` which needs both discovery and topology operations.
#[async_trait]
pub trait SonosTopologyClient: SonosDiscovery + SonosTopology {}

/// Blanket implementation for any type implementing both traits.
impl<T: SonosDiscovery + SonosTopology> SonosTopologyClient for T {}

/// Combined trait for all Sonos operations.
///
/// Used by `AppState` to provide a unified client for all Sonos operations.
#[async_trait]
pub trait SonosClient: SonosDiscovery + SonosPlayback + SonosTopology + SonosVolumeControl {}

/// Blanket implementation for any type implementing all traits.
impl<T: SonosDiscovery + SonosPlayback + SonosTopology + SonosVolumeControl> SonosClient for T {}
