//! High-level Sonos client implementation.
//!
//! This module provides `SonosClientImpl`, the concrete implementation of
//! Sonos trait abstractions. The actual command logic is split across
//! focused submodules:
//!
//! - `zone_groups` - Zone group topology parsing and retrieval
//! - `didl` - DIDL-Lite metadata formatting
//! - `playback` - Play, stop, and transport control
//! - `volume` - Group and per-speaker volume/mute control
//! - `grouping` - Group join/leave coordination

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use parking_lot::Mutex;
use reqwest::Client;

use crate::error::{DiscoveryResult, SoapResult};
use crate::sonos::discovery::{probe_ports, DiscoveryConfig, DiscoveryCoordinator, Speaker};
use crate::sonos::grouping;
use crate::sonos::playback;
use crate::sonos::traits::{
    NextItem, SonosDiscovery, SonosPlayback, SonosTopology, SonosVolumeControl,
};
use crate::sonos::types::{PositionInfo, TransportState, ZoneGroupSnapshot};
use crate::sonos::utils::SONOS_PORT;
use crate::sonos::volume;
use crate::sonos::zone_groups;
use crate::stream::{AudioCodec, AudioFormat, StreamMetadata};

/// Concrete implementation of Sonos client traits.
///
/// This struct wraps the free functions in submodules to provide
/// a testable, injectable interface for Sonos operations.
pub struct SonosClientImpl {
    /// HTTP client for Sonos communication.
    client: Client,
    /// TCP port the speakers' UPnP services listen on.
    speaker_port: u16,
    /// Discovery coordinator (lazily initialized).
    discovery_coordinator: OnceLock<Arc<DiscoveryCoordinator>>,
    /// Discovery configuration.
    discovery_config: DiscoveryConfig,
    /// The level each group was last set to, by its coordinator's IP, while
    /// nothing else of ours has moved its rooms. See
    /// [`Self::record_levels_if_moved`].
    group_levels: Arc<Mutex<HashMap<String, u8>>>,
}

impl std::fmt::Debug for SonosClientImpl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SonosClientImpl")
            .field("client", &"Client")
            .field("speaker_port", &self.speaker_port)
            .field("discovery_config", &self.discovery_config)
            .finish()
    }
}

impl Clone for SonosClientImpl {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            speaker_port: self.speaker_port,
            discovery_coordinator: OnceLock::new(),
            discovery_config: self.discovery_config.clone(),
            group_levels: Arc::clone(&self.group_levels),
        }
    }
}

impl SonosClientImpl {
    /// Creates a new SonosClientImpl with the given HTTP client.
    ///
    /// Speakers are addressed on the standard port, [`SONOS_PORT`].
    ///
    /// # Arguments
    /// * `client` - The HTTP client to use for all Sonos communication
    #[must_use]
    pub fn new(client: Client) -> Self {
        Self::with_speaker_port(client, SONOS_PORT)
    }

    /// Creates a new SonosClientImpl that addresses speakers on `speaker_port`.
    ///
    /// Real speakers listen on [`SONOS_PORT`]; this exists so a test double
    /// bound to an ephemeral port can stand in for one.
    ///
    /// # Arguments
    /// * `client` - The HTTP client to use for all Sonos communication
    /// * `speaker_port` - TCP port the speakers' UPnP services listen on
    #[must_use]
    pub fn with_speaker_port(client: Client, speaker_port: u16) -> Self {
        Self {
            client,
            speaker_port,
            discovery_coordinator: OnceLock::new(),
            discovery_config: DiscoveryConfig::default(),
            group_levels: Arc::default(),
        }
    }

    /// Gets or creates the discovery coordinator.
    fn get_discovery_coordinator(&self) -> &Arc<DiscoveryCoordinator> {
        self.discovery_coordinator
            .get_or_init(|| Arc::new(DiscoveryCoordinator::new(self.discovery_config.clone())))
    }

    /// Has Sonos record the rooms' levels anew before a group change, if
    /// anything but a group change of ours moved them since the last one: the
    /// change is shared out from the recorded levels, and from old ones it can
    /// turn a room down that should go up (issue #346).
    ///
    /// Not before every change, nor at 0: levels of 0 say nothing of the rooms'
    /// balance, which the record from before still holds. A move made elsewhere
    /// shows in the group's own level. One of ours is known at once, where that
    /// level takes a moment to follow. The record itself takes in a room's new
    /// level within about 0.15 s, sooner than anyone moves two controls
    /// (measured 2026-12-23).
    async fn record_levels_if_moved(&self, coordinator_ip: &str) -> SoapResult<()> {
        let set_to = self.group_levels.lock().remove(coordinator_ip);
        let level = self.get_group_volume(coordinator_ip).await?;
        if level == 0 || set_to == Some(level) {
            return Ok(());
        }
        match volume::snapshot_group_volume(&self.client, coordinator_ip, self.speaker_port).await {
            Err(e) if !e.unreachable() => {
                log::warn!("[Sonos] {coordinator_ip} did not record its rooms' levels: {e}");
                Ok(())
            }
            done => done,
        }
    }

    /// Notes that something other than a group change moves rooms' levels, or
    /// which rooms are together.
    fn rooms_moved(&self) {
        self.group_levels.lock().clear();
    }
}

#[async_trait]
impl SonosPlayback for SonosClientImpl {
    async fn play_uri(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()> {
        playback::play_uri(
            &self.client,
            ip,
            self.speaker_port,
            uri,
            codec,
            audio_format,
            metadata,
            artwork_url,
        )
        .await
    }

    async fn set_uri(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()> {
        playback::set_uri(
            &self.client,
            ip,
            self.speaker_port,
            uri,
            codec,
            audio_format,
            metadata,
            artwork_url,
        )
        .await
    }

    async fn set_next_uri(&self, ip: &str, item: &NextItem<'_>) -> SoapResult<()> {
        playback::set_next_uri(&self.client, ip, self.speaker_port, item).await
    }

    async fn play(&self, ip: &str) -> SoapResult<()> {
        playback::play(&self.client, ip, self.speaker_port).await
    }

    async fn stop(&self, ip: &str) -> SoapResult<()> {
        playback::stop(&self.client, ip, self.speaker_port).await
    }

    async fn switch_to_queue(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()> {
        playback::switch_to_queue(&self.client, ip, self.speaker_port, coordinator_uuid).await
    }

    async fn get_position_info(&self, ip: &str) -> SoapResult<PositionInfo> {
        playback::get_position_info(&self.client, ip, self.speaker_port).await
    }

    async fn get_transport_info(&self, ip: &str) -> SoapResult<TransportState> {
        playback::get_transport_info(&self.client, ip, self.speaker_port).await
    }

    async fn probe(&self, ip: &str) -> SoapResult<()> {
        playback::probe(&self.client, ip, self.speaker_port).await
    }

    async fn join_group(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()> {
        self.rooms_moved();
        grouping::join_group(&self.client, ip, self.speaker_port, coordinator_uuid).await
    }

    async fn leave_group(&self, ip: &str) -> SoapResult<()> {
        self.rooms_moved();
        grouping::leave_group(&self.client, ip, self.speaker_port).await
    }

    async fn hand_over_group(
        &self,
        ip: &str,
        new_coordinator_uuid: &str,
    ) -> SoapResult<Option<String>> {
        self.rooms_moved();
        grouping::hand_over_group(&self.client, ip, self.speaker_port, new_coordinator_uuid)
            .await?;
        Ok(None)
    }

    async fn rejoin_group(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()> {
        self.rooms_moved();
        grouping::rejoin_group(&self.client, ip, self.speaker_port, coordinator_uuid).await
    }
}

#[async_trait]
impl SonosTopology for SonosClientImpl {
    async fn get_zone_group_state(&self, ip: &str) -> SoapResult<ZoneGroupSnapshot> {
        zone_groups::get_zone_group_state(&self.client, ip, self.speaker_port).await
    }

    async fn read_transport_state(&self, ip: &str) -> Option<TransportState> {
        playback::get_transport_info(&self.client, ip, self.speaker_port)
            .await
            .ok()
    }
}

#[async_trait]
impl SonosVolumeControl for SonosClientImpl {
    async fn get_group_volume(&self, coordinator_ip: &str) -> SoapResult<u8> {
        volume::get_group_volume(&self.client, coordinator_ip, self.speaker_port).await
    }

    async fn set_group_volume(&self, coordinator_ip: &str, volume: u8) -> SoapResult<()> {
        self.record_levels_if_moved(coordinator_ip).await?;
        volume::set_group_volume(&self.client, coordinator_ip, self.speaker_port, volume).await?;
        self.group_levels
            .lock()
            .insert(coordinator_ip.to_string(), volume.min(100));
        Ok(())
    }

    async fn get_group_mute(&self, coordinator_ip: &str) -> SoapResult<bool> {
        volume::get_group_mute(&self.client, coordinator_ip, self.speaker_port).await
    }

    async fn set_group_mute(&self, coordinator_ip: &str, mute: bool) -> SoapResult<()> {
        volume::set_group_mute(&self.client, coordinator_ip, self.speaker_port, mute).await
    }

    async fn get_speaker_volume(&self, speaker_ip: &str) -> SoapResult<u8> {
        volume::get_speaker_volume(&self.client, speaker_ip, self.speaker_port).await
    }

    async fn set_speaker_volume(&self, speaker_ip: &str, volume: u8) -> SoapResult<()> {
        self.rooms_moved();
        volume::set_speaker_volume(&self.client, speaker_ip, self.speaker_port, volume).await
    }

    async fn get_speaker_output_fixed(&self, speaker_ip: &str) -> SoapResult<bool> {
        volume::get_speaker_output_fixed(&self.client, speaker_ip, self.speaker_port).await
    }

    async fn get_speaker_mute(&self, speaker_ip: &str) -> SoapResult<bool> {
        volume::get_speaker_mute(&self.client, speaker_ip, self.speaker_port).await
    }

    async fn set_speaker_mute(&self, speaker_ip: &str, mute: bool) -> SoapResult<()> {
        volume::set_speaker_mute(&self.client, speaker_ip, self.speaker_port, mute).await
    }
}

#[async_trait]
impl SonosDiscovery for SonosClientImpl {
    async fn discover_speakers(&self) -> DiscoveryResult<Vec<Speaker>> {
        self.get_discovery_coordinator().discover_speakers().await
    }

    async fn identify_speaker(&self, ip: &str) -> DiscoveryResult<Speaker> {
        probe_ports(&self.client, ip, [self.speaker_port, 1410]).await
    }
}
