//! Application bootstrap and dependency wiring.
//!
//! This module contains the composition root - the single place where all
//! services are instantiated and wired together. This pattern provides:
//!
//! - **Clarity**: All dependency relationships are visible in one place
//! - **Testability**: Easy to swap implementations for testing
//! - **Maintainability**: Service creation logic is isolated from usage

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::api::WsConnectionManager;
use crate::context::{LocalIpDetector, NetworkContext};
use crate::error::{ThaumicError, ThaumicResult};
use crate::events::{BroadcastEvent, BroadcastEventBridge, EventEmitter};
use crate::mdns_advertise::{advertiser_handle, MdnsAdvertiserHandle};
use crate::protocol_constants::{
    EVENT_CHANNEL_CAPACITY, SOAP_TIMEOUT_SECS, SPEAKER_CONNECT_TIMEOUT_SECS,
};
use crate::runtime::TokioSpawner;
use crate::services::speaker_monitor::GenaTransportView;
use crate::services::{DiscoveryService, SpeakerMonitor, StreamCoordinator};
use crate::sonos::gena::GenaSubscriptionManager;
use crate::sonos::lan::hub::CONNECT_TIMEOUT as LAN_CONNECT_TIMEOUT;
use crate::sonos::lan::queue::CloudQueues;
use crate::sonos::lan::{events as lan_events, LanClient, LanConnector, TlsConnector};
use crate::sonos::subscription_arbiter::SubscriptionArbiter;
use crate::sonos::traits::{SonosTopology, SonosVolumeControl};
use crate::sonos::utils::SONOS_PORT;
use crate::sonos::{
    HouseholdRoute, Route, RoutedClient, SonosClient, SonosClientImpl, SonosPlayback,
    SonosTopologyClient,
};
use crate::state::{Config, SonosState};
use crate::streaming_runtime::StreamingRuntime;
use crate::utils::{low_delay_enabled, LOW_DELAY_ENV};

/// Container for all bootstrapped services.
///
/// This struct holds all the wired services created during bootstrap.
/// It's consumed by `AppState` to build the final application state.
#[derive(Clone)]
pub struct BootstrappedServices {
    /// Sonos client for speaker operations.
    pub sonos: Arc<dyn SonosClient>,
    /// How the household is controlled: UPnP, or port 1443 with UPnP off.
    pub route: Arc<HouseholdRoute>,
    /// The cloud queues casts over port 1443 are loaded from.
    pub cloud_queues: Arc<CloudQueues>,
    /// Coordinates active audio streams.
    pub stream_coordinator: Arc<StreamCoordinator>,
    /// Manages Sonos device discovery and topology.
    pub discovery_service: Arc<DiscoveryService>,
    /// Runtime state for discovered Sonos groups.
    pub sonos_state: Arc<SonosState>,
    /// Broadcast channel sender for real-time events.
    pub broadcast_tx: broadcast::Sender<BroadcastEvent>,
    /// Event bridge for emitting events to WebSocket and optional external consumers.
    pub event_bridge: Arc<BroadcastEventBridge>,
    /// Network configuration (port, local IP).
    pub network: NetworkContext,
    /// Manages WebSocket connections.
    pub ws_manager: Arc<WsConnectionManager>,
    /// Speaker monitoring service.
    pub speaker_monitor: Arc<SpeakerMonitor>,
    /// Dedicated high-priority runtime for HTTP streaming.
    pub streaming_runtime: Arc<StreamingRuntime>,
    /// Shared HTTP client for connection pooling.
    http_client: Client,
    /// Task spawner for background operations.
    pub spawner: TokioSpawner,
    /// Cancellation token for graceful shutdown.
    pub cancel_token: CancellationToken,
    /// Shared mDNS advertisement slot (registered by the server, re-registered
    /// by the topology monitor when the advertised address changes).
    pub mdns_advertiser: MdnsAdvertiserHandle,
}

impl BootstrappedServices {
    /// Returns the shared HTTP client.
    pub fn http_client(&self) -> &Client {
        &self.http_client
    }

    /// Starts all background services.
    ///
    /// This includes:
    /// - GENA subscription renewal task
    /// - Sonos topology monitor
    /// - Latency monitor
    pub fn start_background_tasks(&self) {
        self.discovery_service.start_renewal_task();
        Arc::clone(&self.discovery_service).start_topology_monitor();
        self.speaker_monitor.start();
    }

    /// Initiates graceful shutdown of all services.
    pub async fn shutdown(&self) {
        log::info!("[Bootstrap] Beginning graceful shutdown...");

        // Signal cancellation to all background tasks
        self.cancel_token.cancel();

        // Clear all streams and stop playback
        let streams_cleared = self.stream_coordinator.clear_all().await;
        log::info!("[Bootstrap] Cleared {} stream(s)", streams_cleared);

        // Unsubscribe from all GENA events
        self.discovery_service.shutdown().await;

        log::info!("[Bootstrap] Shutdown complete");
    }

    /// Clears all active streams and closes all WebSocket connections.
    ///
    /// Use this when you need to stop all streaming activity but keep the app running.
    /// This will disconnect any connected extension clients.
    ///
    /// # Returns
    /// The number of streams that were cleared.
    pub async fn clear_all_streams(&self) -> usize {
        // Close all WebSocket connections first (disconnects extension clients)
        let connections_closed = self.ws_manager.close_all();
        if connections_closed > 0 {
            log::info!(
                "[Bootstrap] Closed {} WebSocket connection(s)",
                connections_closed
            );
        }

        // Then clear all streams and stop playback
        self.stream_coordinator.clear_all().await
    }

    /// "Stop all casts": clears every stream, as [`Self::clear_all_streams`]
    /// does, and reports how many casts it ended and how many of those were
    /// started on another machine (counted before the clear, as
    /// [`WsConnectionManager::remote_peers`] counts them).
    ///
    /// `host_ip` is this machine's advertised address, so a browser here
    /// pointed at the LAN address still counts as local.
    pub async fn stop_all_casts(&self, host_ip: Option<IpAddr>) -> StopAllOutcome {
        let remote = self.ws_manager.remote_peers(host_ip).streams;
        let stopped = self.clear_all_streams().await;
        StopAllOutcome {
            stopped,
            remote: remote.min(stopped),
        }
    }
}

impl BootstrappedServices {
    /// The level of the room at `speaker_ip`: its own while it plays in a cast
    /// of several rooms, else its Sonos group's.
    ///
    /// # Errors
    ///
    /// When the speaker does not answer.
    pub async fn room_volume(&self, speaker_ip: &str) -> ThaumicResult<RoomVolume> {
        let (casts, sonos) = (&self.stream_coordinator, &*self.sonos);
        let (volume, muted, fixed) = tokio::join!(
            casts.get_volume_routed(sonos, speaker_ip),
            casts.get_mute_routed(sonos, speaker_ip),
            sonos.get_speaker_output_fixed(speaker_ip),
        );
        Ok(RoomVolume {
            volume: volume?,
            muted: muted?,
            fixed: fixed
                .inspect_err(|e| {
                    log::warn!(
                        "[Volume] {speaker_ip} does not say whether its output is fixed: {e}"
                    );
                })
                .ok(),
        })
    }

    /// Sets the level of the room at `speaker_ip`, or with `group` that of the
    /// whole cast it plays in.
    ///
    /// # Errors
    ///
    /// When the speaker refuses or does not answer.
    pub async fn set_room_volume(
        &self,
        speaker_ip: &str,
        volume: u8,
        group: bool,
    ) -> ThaumicResult<()> {
        let casts = &self.stream_coordinator;
        Ok(casts
            .set_room_volume(&*self.sonos, speaker_ip, volume, group)
            .await?)
    }

    /// Mutes or unmutes the room at `speaker_ip`, or with `group` the whole
    /// cast it plays in.
    ///
    /// # Errors
    ///
    /// When the speaker refuses or does not answer.
    pub async fn set_room_mute(
        &self,
        speaker_ip: &str,
        muted: bool,
        group: bool,
    ) -> ThaumicResult<()> {
        let casts = &self.stream_coordinator;
        Ok(casts
            .set_room_mute(&*self.sonos, speaker_ip, muted, group)
            .await?)
    }
}

/// A room's level, as the desktop window shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomVolume {
    /// 0 to 100.
    pub volume: u8,
    /// Whether it is muted.
    pub muted: bool,
    /// Its output is fixed (line level), so its volume cannot be set.
    /// Absent when the speaker did not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<bool>,
}

/// What "Stop all casts" ended, for the feedback after it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct StopAllOutcome {
    /// Casts it ended, on every machine.
    pub stopped: usize,
    /// How many of them were started on another machine.
    pub remote: usize,
}

/// How many reports of a speaker failing its polls may wait for the leader
/// watch; more are dropped, and the speaker's next failed poll reports again.
const LEADER_LOSS_QUEUE: usize = 16;

/// Creates the shared HTTP client for all Sonos communication.
///
/// Using a shared client enables connection pooling for better performance.
/// This is created once during bootstrap and injected into services that need it.
pub(crate) fn create_http_client(soap_timeout: Duration) -> Client {
    Client::builder()
        .timeout(soap_timeout)
        .connect_timeout(Duration::from_secs(SPEAKER_CONNECT_TIMEOUT_SECS))
        .build()
        .expect("Failed to create HTTP client")
}

/// Bootstraps all application services with auto-detected network configuration.
///
/// This variant automatically detects the local IP address and is suitable
/// for desktop applications where the network environment may change.
///
/// # Arguments
/// * `config` - Application configuration
/// * `runtime_handle` - Tokio runtime handle for spawning background tasks
///
/// # Returns
///
/// A `BootstrappedServices` container with all services ready to use.
///
/// # Errors
///
/// Returns an error if the streaming runtime fails to start or IP detection fails.
pub fn bootstrap_services(
    config: &Config,
    runtime_handle: tokio::runtime::Handle,
) -> ThaumicResult<BootstrappedServices> {
    let ip_detector = LocalIpDetector::arc();
    let network =
        NetworkContext::auto_detect_with_route_fallback(config.preferred_port, ip_detector)
            .map_err(|e| ThaumicError::Internal(format!("Failed to detect local IP: {}", e)))?;

    bootstrap_services_with_network(config, network, runtime_handle)
}

/// Bootstraps all application services with an explicit network configuration.
///
/// This variant is suitable for server deployments where the network
/// configuration (bind port, advertise IP) is known in advance.
///
/// # Arguments
/// * `config` - Application configuration
/// * `network` - Pre-configured network context
/// * `runtime_handle` - Tokio runtime handle for spawning background tasks
///
/// # Returns
///
/// A `BootstrappedServices` container with all services ready to use.
///
/// # Errors
///
/// Returns an error if the streaming runtime fails to start.
pub fn bootstrap_services_with_network(
    config: &Config,
    network: NetworkContext,
    runtime_handle: tokio::runtime::Handle,
) -> ThaumicResult<BootstrappedServices> {
    // Read here, above where the integration tests enter, so that they never
    // follow the environment they run in.
    let mut config = config.clone();
    config.streaming.low_delay = low_delay_enabled();
    if config.streaming.low_delay {
        log::info!(
            "[Bootstrap] Low-delay mode is on for 16-bit stereo PCM casts ({LOW_DELAY_ENV} is set)"
        );
    }
    bootstrap_services_with_speaker_port(
        &config,
        network,
        runtime_handle,
        SONOS_PORT,
        Duration::from_secs(SOAP_TIMEOUT_SECS),
        Arc::new(TlsConnector::new(LAN_CONNECT_TIMEOUT)),
    )
}

/// Like [`bootstrap_services_with_network`], but addresses speakers on
/// `speaker_port` instead of the standard 1400, gives every SOAP call
/// `soap_timeout` instead of the standard [`SOAP_TIMEOUT_SECS`], and reaches
/// their local Control API through `lan` instead of TLS to port 1443.
///
/// Crate-internal: production always uses the standard values; the
/// integration tests point the real clients at fake speakers bound to an
/// ephemeral port, and shorten the timeout so a speaker that never answers
/// costs a test milliseconds rather than the real budget.
pub(crate) fn bootstrap_services_with_speaker_port(
    config: &Config,
    network: NetworkContext,
    runtime_handle: tokio::runtime::Handle,
    speaker_port: u16,
    soap_timeout: Duration,
    lan: Arc<dyn LanConnector>,
) -> ThaumicResult<BootstrappedServices> {
    // Create dedicated streaming runtime first (high-priority threads)
    let streaming_runtime = Arc::new(StreamingRuntime::new().map_err(|e| {
        ThaumicError::Internal(format!("Failed to create streaming runtime: {}", e))
    })?);

    // Create task spawner with explicit handle
    let spawner = TokioSpawner::new(runtime_handle.clone());

    // Create shared HTTP client for connection pooling
    let http_client = create_http_client(soap_timeout);

    // Create broadcast channel for real-time events to WebSocket clients
    let (broadcast_tx, _) = broadcast::channel::<BroadcastEvent>(EVENT_CHANNEL_CAPACITY);

    // Create the event bridge that maps domain events to broadcast transport
    let event_bridge = Arc::new(BroadcastEventBridge::with_sender(broadcast_tx.clone()));

    // Create cancellation token for graceful shutdown
    let cancel_token = CancellationToken::new();

    // Shared mutable state
    let sonos_state = Arc::new(SonosState::default());
    let ws_manager = Arc::new(WsConnectionManager::new());

    // The Sonos client (implements multiple traits): each call goes to UPnP,
    // or to the local Control API on port 1443 while the household has UPnP
    // off. The route is shared with everything that must know it.
    // Topology refresh notifier — shared between StreamCoordinator, GenaEventProcessor,
    // TopologyMonitor and the Sonos client. Any party can signal it to trigger an
    // immediate topology fetch.
    let refresh_notify = Arc::new(tokio::sync::Notify::new());

    let route = Arc::new(HouseholdRoute::default());
    let cloud_queues = Arc::new(CloudQueues::default());
    let lan_client = Arc::new(LanClient::with_casting(
        lan,
        Arc::clone(&cloud_queues),
        Arc::clone(&route),
        config.streaming.low_delay,
    ));
    let sonos_impl = Arc::new(
        RoutedClient::new(
            Arc::new(SonosClientImpl::with_speaker_port(
                http_client.clone(),
                speaker_port,
            )),
            Arc::clone(&lan_client),
            Arc::clone(&route),
        )
        .with_refresh(Arc::clone(&refresh_notify)),
    );

    // mDNS advertisement slot, shared with the API layer and the topology monitor
    let mdns_advertiser = advertiser_handle();

    // Validate streaming config (panics early if invalid)
    config
        .streaming
        .validate()
        .expect("Invalid streaming configuration");

    // Create gena_manager first (shared between StreamCoordinator and DiscoveryService)
    let (gena_manager, gena_event_rx) =
        GenaSubscriptionManager::with_speaker_port(http_client.clone(), speaker_port);
    let gena_manager = Arc::new(gena_manager);

    // Create subscription arbiter (shared between StreamCoordinator and TopologyMonitor)
    let arbiter = Arc::new(SubscriptionArbiter::with_route(
        Arc::clone(&gena_manager),
        Arc::clone(&route),
    ));

    // Events from port 1443 go into GENA's channel, as if GENA had sent them.
    lan_events::start(
        lan_client,
        Arc::clone(&arbiter),
        lan_events::gena_sink(Arc::clone(&gena_manager)),
        &spawner,
        cancel_token.clone(),
    );

    // Wire up stream coordinator with its dependencies
    let mut stream_coordinator = StreamCoordinator::new(
        Arc::clone(&sonos_impl) as Arc<dyn SonosPlayback>,
        Arc::clone(&sonos_state),
        network.clone(),
        Arc::clone(&event_bridge) as Arc<dyn EventEmitter>,
        config.streaming.clone(),
        Arc::clone(&arbiter),
    );
    stream_coordinator.set_topology_refresh(Arc::clone(&refresh_notify));
    stream_coordinator.set_topology_source(Arc::clone(&sonos_impl) as Arc<dyn SonosTopology>);
    stream_coordinator.set_volume_source(Arc::clone(&sonos_impl) as Arc<dyn SonosVolumeControl>);
    stream_coordinator.set_control_runtime(runtime_handle);
    let stream_coordinator = Arc::new(stream_coordinator);

    // A household whose UPnP is switched off mid-cast moves to port 1443 at
    // the next refresh; its casts are started again there.
    {
        let mut changes = route.watch();
        let coordinator = Arc::clone(&stream_coordinator);
        let cancel = cancel_token.clone();
        spawner.spawn(async move {
            // The last route that worked: a household can pass through None
            // (port 1443 not answering at first) on its way from UPnP to it.
            let mut was = *changes.borrow_and_update();
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    changed = changes.changed() => if changed.is_err() { break },
                }
                let now = *changes.borrow_and_update();
                if was == Route::Upnp && now == Route::Lan {
                    coordinator.rehome_casts().await;
                }
                if now != Route::None {
                    was = now;
                }
            }
        });
    }

    // A cast whose leading speaker keeps failing its polls is checked, and
    // handed on to another of its rooms if the leader is gone.
    let (leader_loss_tx, leader_loss_rx) = tokio::sync::mpsc::channel(LEADER_LOSS_QUEUE);

    // Wire up latency monitor with its dependencies
    let speaker_monitor = Arc::new(SpeakerMonitor::new(
        Arc::clone(&sonos_impl) as Arc<dyn SonosPlayback>,
        stream_coordinator.stream_registry(),
        Arc::clone(&event_bridge) as Arc<dyn EventEmitter>,
        Arc::new(GenaTransportView::new(
            Arc::clone(&sonos_state),
            Arc::clone(&gena_manager),
            Arc::clone(&route),
        )),
        cancel_token.clone(),
        spawner.clone(),
        Some(leader_loss_tx),
    ));
    stream_coordinator.spawn_leader_watch(leader_loss_rx, Arc::clone(&speaker_monitor));
    stream_coordinator.spawn_first_fetch_watch();

    // Wire up discovery service with its dependencies (gena_manager is passed in, not created internally)
    let discovery_service = Arc::new(DiscoveryService::new(
        Arc::clone(&sonos_impl) as Arc<dyn SonosTopologyClient>,
        Arc::clone(&stream_coordinator),
        Arc::clone(&sonos_state),
        Arc::clone(&event_bridge) as Arc<dyn EventEmitter>,
        network.clone(),
        http_client.clone(),
        config.topology_refresh_interval,
        spawner.clone(),
        gena_manager,
        gena_event_rx,
        refresh_notify,
        arbiter,
        Arc::clone(&mdns_advertiser),
        Some(speaker_monitor.member_change_sink()),
    ));

    // Coerce to the general SonosClient trait for storage
    let sonos: Arc<dyn SonosClient> = sonos_impl;

    Ok(BootstrappedServices {
        sonos,
        route,
        cloud_queues,
        stream_coordinator,
        discovery_service,
        sonos_state,
        broadcast_tx,
        event_bridge,
        network,
        ws_manager,
        speaker_monitor,
        streaming_runtime,
        http_client,
        spawner,
        cancel_token,
        mdns_advertiser,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_client_has_timeout() {
        let client = create_http_client(Duration::from_secs(SOAP_TIMEOUT_SECS));
        // We can't directly test timeout, but verify client is created
        assert!(client.get("https://example.com").build().is_ok());
    }
}
