//! HTTP/WebSocket API layer.
//!
//! This module contains thin handlers that delegate to services.
//! It provides the router construction and server startup functionality.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::RwLock;
use serde::Serialize;
use thiserror::Error;

use axum::serve::ListenerExt;

use crate::artwork::{ArtworkConfig, ArtworkSource};
use crate::capture::CaptureSourceFactory;
use crate::context::NetworkContext;
use crate::events::BroadcastEventBridge;
use crate::mdns_advertise::{self, MdnsAdvertiserHandle};
use crate::services::{DiscoveryService, SpeakerMonitor, StreamCoordinator};
use crate::sonos::SonosClient;
use crate::state::{Config, SonosState};

pub mod http;
pub mod response;
mod stream;
pub mod ws;
pub mod ws_connection;

/// The TCP link probe lives with the stream code that reads it; this keeps the
/// `api::link` path resolving.
pub use crate::stream::link;
pub use ws_connection::WsConnectionManager;

/// Identifies which companion process is serving the WebSocket API.
///
/// Reported to the extension in the handshake ACK so update-prompt copy
/// can be tailored ("update desktop app" vs. "update server").
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AppType {
    Desktop,
    Server,
}

/// Version metadata reported to the extension via the WebSocket handshake.
///
/// The desktop app and headless server each construct this from their own
/// `env!("CARGO_PKG_VERSION")` — a compile-time `&'static str` — and pass
/// it to [`AppState::new`], so we hold the version as `&'static str` rather
/// than `String` to avoid a per-handshake allocation.
#[derive(Debug, Clone, Copy)]
pub struct AppInfo {
    /// Semver of the companion app (`apps/desktop` or `apps/server`).
    pub app_version: &'static str,
    /// Which companion is running.
    pub app_type: AppType,
}

impl AppInfo {
    /// Builds the metadata block for a companion at `app_version` of type `app_type`.
    #[must_use]
    pub const fn new(app_version: &'static str, app_type: AppType) -> Self {
        Self {
            app_version,
            app_type,
        }
    }
}

/// Errors that can occur when starting or running the server.
#[derive(Debug, Error)]
pub enum ServerError {
    /// Failed to bind to a TCP port.
    #[error("Failed to bind to port: {0}")]
    Bind(#[from] std::io::Error),

    /// No available ports in the specified range.
    #[error("No available ports in range {start}-{end}")]
    NoAvailablePort { start: u16, end: u16 },
}

/// Shared application state for the API layer.
///
/// This is a thin wrapper that holds references to services.
/// All business logic lives in the services themselves.
#[derive(Clone)]
pub struct AppState {
    /// Sonos client for speaker operations.
    pub sonos: Arc<dyn SonosClient>,
    /// Coordinates active audio streams.
    pub stream_coordinator: Arc<StreamCoordinator>,
    /// Manages Sonos device discovery and topology.
    pub discovery_service: Arc<DiscoveryService>,
    /// Runtime state for discovered Sonos groups.
    pub sonos_state: Arc<SonosState>,
    /// Event bridge for emitting events to WebSocket and Tauri frontend.
    pub event_bridge: Arc<BroadcastEventBridge>,
    /// Network configuration (port, local IP).
    pub network: NetworkContext,
    /// Manages WebSocket connections.
    pub ws_manager: Arc<WsConnectionManager>,
    /// Speaker monitoring service.
    pub speaker_monitor: Arc<SpeakerMonitor>,
    /// Application configuration.
    pub config: Arc<RwLock<Config>>,
    /// Whether network services have been started.
    services_started: Arc<AtomicBool>,
    /// Artwork source for Sonos album art display.
    pub artwork: ArtworkSource,
    /// mDNS advertisement slot for network discovery (best-effort, may stay empty).
    /// Kept alive for its Drop impl to unregister the service on shutdown.
    /// Registered after the server binds (so the port is known) and re-registered
    /// by the topology monitor whenever the advertised address changes.
    mdns_advertiser: MdnsAdvertiserHandle,
    /// Optional factory for creating browser capture sources (Windows only).
    /// Set by the desktop app; `None` on the headless server.
    pub capture_factory: Option<Arc<dyn CaptureSourceFactory>>,
    /// Version metadata advertised to the extension on handshake.
    pub app_info: AppInfo,
    /// Sockets of accepted connections, so the stream handler can read TCP
    /// statistics for the connection a speaker fetches over.
    pub link_registry: Arc<crate::stream::link::TcpLinkRegistry>,
    /// Per-launch credential for an embedded host (the Android app). `None` on
    /// desktop and server, which keep today's rules. When set: a `/ws` upgrade
    /// must come from loopback with `Authorization: Bearer <token>`, `/api/*`
    /// is not served, stream access is strict, and this machine is trusted on
    /// the stream routes only when it presents the token.
    pub access_token: Option<Arc<str>>,
}

impl AppState {
    /// Creates a new `AppState` from bootstrapped services, config, and artwork settings.
    ///
    /// Resolves the artwork configuration using the precedence chain:
    /// 1. `url` (hosted) → `ArtworkSource::Url`
    /// 2. `data_dir/artwork.jpg` (local file) → `ArtworkSource::Bytes`
    /// 3. Embedded `DEFAULT_ARTWORK` → `ArtworkSource::Bytes`
    pub fn new(
        services: &crate::BootstrappedServices,
        config: Arc<RwLock<Config>>,
        artwork_config: ArtworkConfig,
        app_info: AppInfo,
    ) -> Self {
        Self {
            sonos: Arc::clone(&services.sonos),
            stream_coordinator: Arc::clone(&services.stream_coordinator),
            discovery_service: Arc::clone(&services.discovery_service),
            sonos_state: Arc::clone(&services.sonos_state),
            event_bridge: Arc::clone(&services.event_bridge),
            network: services.network.clone(),
            ws_manager: Arc::clone(&services.ws_manager),
            speaker_monitor: Arc::clone(&services.speaker_monitor),
            config,
            services_started: Arc::new(AtomicBool::new(false)),
            artwork: artwork_config.resolve(),
            mdns_advertiser: Arc::clone(&services.mdns_advertiser),
            capture_factory: None,
            app_info,
            link_registry: crate::stream::link::TcpLinkRegistry::new(),
            access_token: None,
        }
    }

    /// Returns the artwork URL to use in Sonos DIDL-Lite metadata.
    ///
    /// For external URLs, returns that URL directly.
    /// For local bytes, returns the local `/artwork.jpg` endpoint URL.
    #[must_use]
    pub fn artwork_metadata_url(&self) -> String {
        let local_url = self.network.url_builder().artwork_url();
        self.artwork.metadata_url(&local_url)
    }

    /// Marks services as started.
    ///
    /// Returns `true` if this was the first call to mark started,
    /// `false` if already started.
    pub fn mark_services_started(&self) -> bool {
        self.services_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// Returns whether services have been started.
    pub fn services_started(&self) -> bool {
        self.services_started.load(Ordering::SeqCst)
    }
}

async fn find_available_port(
    start: u16,
    end: u16,
) -> Result<(u16, tokio::net::TcpListener), ServerError> {
    for port in start..=end {
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(listener) => return Ok((port, listener)),
            Err(_) => continue,
        }
    }
    Err(ServerError::NoAvailablePort { start, end })
}

/// The line logged once the HTTP server is bound.
///
/// A server's extensions are on other machines and have to be given its
/// address, so the server's line carries the address to enter: the one the
/// speakers fetch audio from, which is the one the machine answers on. The
/// desktop app's extension finds it on this computer without being told, so
/// its line gives the port alone, as does a server whose address is not known.
fn listening_line(app_type: AppType, advertise_ip: &str, port: u16) -> String {
    if matches!(app_type, AppType::Server) && !advertise_ip.is_empty() {
        format!("Listening on port {port}. The extension wants http://{advertise_ip}:{port}")
    } else {
        format!("Listening on port {port}")
    }
}

/// Starts the HTTP server on the configured or auto-discovered port.
pub async fn start_server(state: AppState) -> Result<(), ServerError> {
    let preferred_port = state.config.read().preferred_port;
    let (port, listener) = if preferred_port > 0 {
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], preferred_port));
        (preferred_port, tokio::net::TcpListener::bind(&addr).await?)
    } else {
        find_available_port(49400, 49410).await?
    };

    // Set port and signal waiters
    state.network.set_port(port);

    // Start mDNS advertisement now that we know the actual port (best-effort, non-fatal).
    // The topology monitor calls the same helper when the local address changes.
    mdns_advertise::advertise(&state.mdns_advertiser, &state.network.get_local_ip(), port);

    log::info!(
        "{}",
        listening_line(state.app_info.app_type, &state.network.get_local_ip(), port)
    );
    let link_registry = Arc::clone(&state.link_registry);
    serve(listener, http::create_router(state), link_registry).await?;
    Ok(())
}

/// Serves `app` on `listener`, with every accepted connection set up for
/// streaming to a speaker and registered in `link_registry`: its socket for
/// TCP statistics (see [`link`]), and the switch that closes it (see
/// [`crate::stream::cut`]).
pub async fn serve(
    listener: tokio::net::TcpListener,
    app: axum::Router,
    link_registry: Arc<link::TcpLinkRegistry>,
) -> std::io::Result<()> {
    // TCP_NODELAY: Disable Nagle's algorithm on every accepted connection.
    // Without this, TCP buffers small writes (1920-byte PCM frames) and sends them
    // in batches, causing uneven delivery timing to Sonos speakers.
    //
    // TCP keepalive: Detect dead connections within ~25s (10s idle + 3 × 5s probes)
    // instead of the default ~2 hours, for a connection with nothing in flight.
    // One with unacknowledged data waits on retransmissions instead, which is
    // why a stream to a vanished speaker is closed by core (see `cut`).
    let listener = CuttableListener(listener).tap_io(move |conn| {
        let tcp_stream = conn.get_ref();
        if let Err(err) = tcp_stream.set_nodelay(true) {
            log::warn!("Failed to set TCP_NODELAY on incoming connection: {err:#}");
        }

        let sock_ref = socket2::SockRef::from(tcp_stream);
        let keepalive = socket2::TcpKeepalive::new()
            .with_time(Duration::from_secs(10))
            .with_interval(Duration::from_secs(5));
        #[cfg(target_os = "linux")]
        let keepalive = keepalive.with_retries(3);
        if let Err(err) = sock_ref.set_tcp_keepalive(&keepalive) {
            log::warn!("Failed to set TCP keepalive: {err:#}");
        }

        // Remember the socket so the stream handler can read the connection's
        // TCP statistics and close it; see `link`.
        if let Ok(peer) = tcp_stream.peer_addr() {
            link_registry.register(peer, raw_socket(tcp_stream), Some(conn.cut_handle()));
        }
    });

    // Use into_make_service_with_connect_info to enable ConnectInfo<SocketAddr> extraction
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
}

/// A TCP listener whose connections core can close (see
/// [`crate::stream::cut`]).
struct CuttableListener(tokio::net::TcpListener);

impl axum::serve::Listener for CuttableListener {
    type Io = crate::stream::cut::Cuttable<tokio::net::TcpStream>;
    type Addr = std::net::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (io, addr) = axum::serve::Listener::accept(&mut self.0).await;
        (crate::stream::cut::Cuttable::new(io), addr)
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}

/// The OS handle of an accepted connection, as the statistics queries want it.
#[cfg(unix)]
fn raw_socket(stream: &tokio::net::TcpStream) -> u64 {
    use std::os::fd::AsRawFd;
    stream.as_raw_fd() as u64
}

/// The OS handle of an accepted connection, as the statistics queries want it.
#[cfg(windows)]
fn raw_socket(stream: &tokio::net::TcpStream) -> u64 {
    use std::os::windows::io::AsRawSocket;
    stream.as_raw_socket() as u64
}

#[cfg(test)]
mod listening_line_tests {
    use super::{listening_line, AppType};

    #[test]
    fn server_line_gives_the_address_the_extension_is_set_to() {
        assert_eq!(
            listening_line(AppType::Server, "192.168.1.20", 49400),
            "Listening on port 49400. The extension wants http://192.168.1.20:49400"
        );
    }

    #[test]
    fn desktop_line_gives_the_port_alone() {
        assert_eq!(
            listening_line(AppType::Desktop, "192.168.1.20", 49401),
            "Listening on port 49401"
        );
    }

    #[test]
    fn server_line_claims_no_address_when_none_is_known() {
        assert_eq!(
            listening_line(AppType::Server, "", 49400),
            "Listening on port 49400"
        );
    }
}
