//! HTTP route handlers.
//!
//! All handlers are thin - they delegate to services for business logic.
//! The latency-critical streaming handler lives in [`super::stream`].

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use axum::{
    body::Body,
    extract::{connect_info::ConnectInfo, Path, State},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    middleware::map_response,
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;

use super::stream::{listen_audio, stream_audio, stream_audio_segment};
use crate::api::response::{api_error, api_ok, api_success};
use crate::api::ws::{is_companion_host, ws_handler};
use crate::api::{AppState, AppType};
use crate::capture::CaptureSourceFactory;
use crate::error::{ErrorCode, ThaumicError, ThaumicResult};
use crate::protocol_constants::{MAX_GENA_BODY_SIZE, SERVICE_ID};
use crate::sonos::discovery::probe_speaker_by_ip;
use crate::state::ManualSpeakerConfig;
use crate::utils::validate_speaker_ip;

// ─────────────────────────────────────────────────────────────────────────────
// GENA Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Validates required GENA headers and extracts SID and SEQ values.
fn validate_gena_headers(headers: &HeaderMap) -> ThaumicResult<(String, String)> {
    // NT header should be "upnp:event"
    let nt = headers.get("NT").and_then(|v| v.to_str().ok());
    if nt != Some("upnp:event") {
        log::warn!("[GENA] NOTIFY missing or invalid NT header: {:?}", nt);
        return Err(ThaumicError::InvalidRequest(
            "Missing or invalid NT header".into(),
        ));
    }

    // NTS header should be "upnp:propchange"
    let nts = headers.get("NTS").and_then(|v| v.to_str().ok());
    if nts != Some("upnp:propchange") {
        log::warn!("[GENA] NOTIFY missing or invalid NTS header: {:?}", nts);
        return Err(ThaumicError::InvalidRequest(
            "Missing or invalid NTS header".into(),
        ));
    }

    // SID is required
    let sid = match headers.get("SID").and_then(|v| v.to_str().ok()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => {
            log::warn!("[GENA] NOTIFY missing SID header");
            return Err(ThaumicError::InvalidRequest("Missing SID header".into()));
        }
    };

    // SEQ header for event ordering (log but don't enforce for now)
    let seq = headers
        .get("SEQ")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("?")
        .to_string();

    Ok((sid, seq))
}

// ─────────────────────────────────────────────────────────────────────────────
// Request Types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct PlaybackRequest {
    ip: String,
    #[serde(rename = "streamId")]
    stream_id: String,
}

#[derive(Deserialize)]
struct VolumeRequest {
    volume: u8,
}

#[derive(Deserialize)]
struct MuteRequest {
    mute: bool,
}

#[derive(Deserialize)]
struct ManualSpeakerRequest {
    ip: String,
}

// ─────────────────────────────────────────────────────────────────────────────
// Router
// ─────────────────────────────────────────────────────────────────────────────

/// The routes a stream is served under from its live edge: `live` (MP3 and
/// AAC), `live.wav` (PCM, and segment 0 of a segmented PCM cast) and
/// `live.flac` (FLAC). See [`crate::stream::uri`].
const STREAM_ROUTES: [&str; 3] = [
    "/stream/{id}/live",
    "/stream/{id}/live.wav",
    "/stream/{id}/live.flac",
];

/// The routes a player that only listens is served a stream under (see
/// [`listen_audio`]): never a speaker, never booked as one. The same three
/// spellings as [`STREAM_ROUTES`], for the same reason: a player may pick its
/// demuxer by the extension. The handler, as there, ignores the extension and
/// sends the codec's own `Content-Type`.
const LISTEN_ROUTES: [&str; 3] = [
    "/stream/{id}/listen",
    "/stream/{id}/listen.wav",
    "/stream/{id}/listen.flac",
];

/// The route of PCM segment `n` (n ≥ 1), `/stream/{id}/live/{n}.wav`.
///
/// The whole file name is captured and parsed by the handler
/// ([`crate::stream::parse_segment_file`]), which answers 404 for anything but
/// a canonical `{n}.wav`.
const STREAM_SEGMENT_ROUTE: &str = "/stream/{id}/live/{file}";

/// The `X-Clacks-Overhead` header's value, after the clacks towers of Terry
/// Pratchett's *Going Postal*: G sends the message on, N doesn't log it, U
/// turns it around at the end of the line. A man is not dead while his name
/// is still spoken.
const CLACKS_OVERHEAD: HeaderValue = HeaderValue::from_static("GNU Terry Pratchett");

/// Adds the `X-Clacks-Overhead` header to a response.
async fn add_clacks_overhead(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert("x-clacks-overhead", CLACKS_OVERHEAD);
    response
}

/// Creates the Axum router with all routes.
///
/// An embedded host (one with [`AppState::access_token`] set) is not given the
/// `/api/*` routes: nothing on the phone uses them, and
/// `/api/playback/start` could point a stream at any address.
pub fn create_router(state: AppState) -> Router {
    let router = Router::new()
        .route("/health", get(health_check))
        .route("/ready", get(readiness_check))
        .route("/sonos/gena", any(handle_gena_notify))
        .route(STREAM_ROUTES[0], get(stream_audio))
        .route(STREAM_ROUTES[1], get(stream_audio))
        .route(STREAM_ROUTES[2], get(stream_audio))
        .route(STREAM_SEGMENT_ROUTE, get(stream_audio_segment))
        .route(LISTEN_ROUTES[0], get(listen_audio))
        .route(LISTEN_ROUTES[1], get(listen_audio))
        .route(LISTEN_ROUTES[2], get(listen_audio))
        .route("/artwork.jpg", get(serve_artwork))
        .route("/ws", get(ws_handler));
    let router = if state.access_token.is_none() {
        router.merge(api_routes())
    } else {
        router
    };
    router
        .layer(map_response(add_clacks_overhead))
        .with_state(state)
}

/// The `/api/*` routes: speakers, groups, state, playback and volume.
fn api_routes() -> Router<AppState> {
    Router::new()
        .route("/api/speakers", get(list_speakers))
        .route("/api/groups", get(list_groups))
        .route("/api/state", get(get_current_state))
        .route("/api/refresh", post(handle_refresh))
        .route("/api/playback/start", post(handle_start_playback))
        .route(
            "/api/speakers/{ip}/volume",
            get(get_volume).post(set_volume),
        )
        .route("/api/speakers/{ip}/mute", get(get_mute).post(set_mute))
        .route("/api/speakers/manual/probe", post(probe_manual_speaker))
        .route(
            "/api/speakers/manual",
            get(list_manual_speakers).post(add_manual_speaker),
        )
        .route(
            "/api/speakers/manual/{ip}",
            axum::routing::delete(remove_manual_speaker),
        )
}

// ─────────────────────────────────────────────────────────────────────────────
// Handlers
// ─────────────────────────────────────────────────────────────────────────────

/// Liveness probe: "Is the process running?"
///
/// Always returns 200 OK if the server is responding. Use `/ready` for
/// readiness checks that verify the service can handle requests.
///
/// `appType` lets the extension tailor update-prompt copy ("Update Desktop
/// App" vs. "Update Server") immediately at discovery time, without waiting
/// for the WebSocket `INITIAL_STATE` to arrive.
///
/// `browserCapture` says whether a `START_BROWSER_CAPTURE` from this caller
/// would be accepted, so the extension can say so before a cast is tried.
///
/// `regroup` says that `START_PLAYBACK`'s `rooms` are played as one Sonos
/// group, moved rooms are put back afterwards, and `callId` is echoed. An
/// older companion leaves it out.
async fn health_check(
    State(state): State<AppState>,
    ConnectInfo(remote_addr): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let max_streams = state.config.read().streaming.max_concurrent_streams;
    let browser_capture = can_capture_browser(
        state.capture_factory.as_deref(),
        &state.network.get_local_ip(),
        remote_addr.ip(),
    );
    api_success(health_body(
        state.app_info.app_type,
        max_streams,
        browser_capture,
    ))
}

/// Whether this companion can capture the whole browser for the client at
/// `peer`: it has a capture factory that works on this platform, and the
/// client is on the companion's own machine. These are the two conditions
/// `handle_start_browser_capture` refuses on.
fn can_capture_browser(
    factory: Option<&dyn CaptureSourceFactory>,
    local_ip: &str,
    peer: IpAddr,
) -> bool {
    factory.is_some_and(CaptureSourceFactory::available) && is_companion_host(local_ip, peer)
}

/// Builds the `/health` body. Fields are only ever added: an older extension
/// ignores the ones it does not know.
fn health_body(app_type: AppType, max_streams: usize, browser_capture: bool) -> serde_json::Value {
    json!({
        "status": "ok",
        "service": SERVICE_ID,
        "appType": app_type,
        "browserCapture": browser_capture,
        "regroup": true,
        "limits": {
            "maxStreams": max_streams
        }
    })
}

/// Serves the static artwork for Sonos album art display.
///
/// Returns a JPEG image if artwork bytes are available, or 404 if artwork
/// is configured as an external URL (in which case Sonos fetches directly).
async fn serve_artwork(
    State(state): State<AppState>,
    ConnectInfo(remote_addr): ConnectInfo<SocketAddr>,
) -> Response {
    match state.artwork.as_bytes() {
        Some(bytes) => {
            log::info!(
                "[Artwork] Album art requested by {} ({} bytes)",
                remote_addr.ip(),
                bytes.len()
            );
            ([(header::CONTENT_TYPE, "image/jpeg")], bytes.clone()).into_response()
        }
        None => {
            // Artwork is configured as external URL; Sonos fetches directly
            log::debug!("[Artwork] Album art requested but using external URL");
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

/// Readiness probe: "Can the service handle requests?"
///
/// Returns 200 OK only when:
/// - Server port has been assigned (listening)
/// - Local IP has been detected (can build stream URLs)
///
/// Returns 503 Service Unavailable with details when not ready.
async fn readiness_check(State(state): State<AppState>) -> Response {
    let port = state.network.get_port();
    let local_ip = state.network.local_ip.read().clone();
    let has_groups = !state.sonos_state.groups.read().is_empty();

    let port_ready = port > 0;
    let ip_ready = !local_ip.is_empty();
    let ready = port_ready && ip_ready;

    let status = if ready { "ready" } else { "not_ready" };
    let checks = json!({
        "port": { "ready": port_ready, "value": port },
        "localIp": { "ready": ip_ready, "value": if ip_ready { &local_ip } else { "(not detected)" } },
        "discovery": { "ready": has_groups, "info": "optional - speakers discovered" }
    });

    let body = json!({
        "status": status,
        "ready": ready,
        "checks": checks
    });

    if ready {
        api_success(body).into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, Json(body)).into_response()
    }
}

async fn list_speakers(State(state): State<AppState>) -> Response {
    match state.sonos.discover_speakers().await {
        Ok(speakers) => api_success(json!({ "speakers": speakers })).into_response(),
        Err(e) => {
            api_error(StatusCode::INTERNAL_SERVER_ERROR, "discovery_failed", e).into_response()
        }
    }
}

async fn list_groups(State(state): State<AppState>) -> impl IntoResponse {
    let groups = state.sonos_state.groups.read().clone();
    api_success(json!({ "groups": groups }))
}

/// Returns current system state (groups, transport states, volumes, mute states).
async fn get_current_state(State(state): State<AppState>) -> impl IntoResponse {
    api_success(state.sonos_state.to_json())
}

/// Triggers a manual topology refresh.
async fn handle_refresh(State(state): State<AppState>) -> impl IntoResponse {
    state.discovery_service.trigger_refresh();
    api_ok()
}

async fn handle_start_playback(
    State(state): State<AppState>,
    Json(payload): Json<PlaybackRequest>,
) -> ThaumicResult<impl IntoResponse> {
    let artwork_url = state.artwork_metadata_url();
    state
        .stream_coordinator
        .start_playback(&payload.ip, &payload.stream_id, None, &artwork_url)
        .await?;

    Ok(api_ok())
}

// ─────────────────────────────────────────────────────────────────────────────
// Manual Speaker Handlers
// ─────────────────────────────────────────────────────────────────────────────

/// Returns the app data directory or an error response if not configured.
fn require_data_dir(state: &AppState) -> ThaumicResult<PathBuf> {
    state.discovery_service.get_app_data_dir().ok_or_else(|| {
        ThaumicError::DataDirNotConfigured(
            "Manual speaker persistence requires --data-dir or THAUMIC_DATA_DIR to be set".into(),
        )
    })
}

/// Parses and validates an IP address for use as a Sonos speaker.
///
/// Returns the canonical IPv4 string representation on success.
fn parse_and_validate_ip(ip: &str) -> ThaumicResult<String> {
    let parsed: IpAddr = ip
        .parse()
        .map_err(|_| ThaumicError::InvalidIp("Invalid IP address format".into()))?;

    let ipv4 =
        validate_speaker_ip(&parsed).map_err(|e| ThaumicError::InvalidIp(e.message().into()))?;

    Ok(ipv4.to_string())
}

/// POST /api/speakers/manual/probe
///
/// Validates an IP address and probes it to confirm it's a Sonos speaker.
/// Does not persist the IP - use POST /api/speakers/manual to add after probing.
async fn probe_manual_speaker(
    State(state): State<AppState>,
    Json(payload): Json<ManualSpeakerRequest>,
) -> Response {
    let canonical_ip = match parse_and_validate_ip(&payload.ip) {
        Ok(ip) => ip,
        Err(e) => return e.into_response(),
    };

    match probe_speaker_by_ip(state.discovery_service.http_client(), &canonical_ip).await {
        Ok(speaker) => api_success(json!({ "speaker": speaker })).into_response(),
        Err(e) => {
            // DiscoveryError implements ErrorCode trait with specific codes
            // like "ip_unreachable" and "not_sonos_device"
            api_error(StatusCode::BAD_REQUEST, e.code(), e).into_response()
        }
    }
}

/// POST /api/speakers/manual
///
/// Adds a manually configured speaker IP address.
/// Probes the IP first to verify it's a Sonos speaker before persisting.
/// Triggers a topology refresh after adding.
async fn add_manual_speaker(
    State(state): State<AppState>,
    Json(payload): Json<ManualSpeakerRequest>,
) -> Response {
    let data_dir = match require_data_dir(&state) {
        Ok(dir) => dir,
        Err(e) => return e.into_response(),
    };

    let canonical_ip = match parse_and_validate_ip(&payload.ip) {
        Ok(ip) => ip,
        Err(e) => return e.into_response(),
    };

    // Probe to verify it's actually a Sonos speaker before persisting
    if let Err(e) = probe_speaker_by_ip(state.discovery_service.http_client(), &canonical_ip).await
    {
        return api_error(StatusCode::BAD_REQUEST, e.code(), e).into_response();
    }

    if let Err(e) = ManualSpeakerConfig::add_ip_atomic(&data_dir, canonical_ip) {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "save_failed", e).into_response();
    }

    state.discovery_service.trigger_refresh();
    api_ok().into_response()
}

/// DELETE /api/speakers/manual/:ip
///
/// Removes a manually configured speaker IP address.
/// Triggers a topology refresh after removing.
///
/// If the IP can be parsed and validated, uses canonical form for storage matching.
/// If parsing fails (e.g., IPv6, malformed input), falls back to exact string
/// matching to allow removal of legacy/invalid entries from the config file.
async fn remove_manual_speaker(Path(ip): Path<String>, State(state): State<AppState>) -> Response {
    let data_dir = match require_data_dir(&state) {
        Ok(dir) => dir,
        Err(e) => return e.into_response(),
    };

    // Try canonical matching first, fall back to exact string for invalid/legacy entries
    let ip_to_remove = parse_and_validate_ip(&ip).unwrap_or_else(|_| ip.clone());

    if let Err(e) = ManualSpeakerConfig::remove_ip_atomic(&data_dir, &ip_to_remove) {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "save_failed", e).into_response();
    }

    state.discovery_service.trigger_refresh();
    api_ok().into_response()
}

/// GET /api/speakers/manual
///
/// Lists manually configured speaker IP addresses.
async fn list_manual_speakers(State(state): State<AppState>) -> Response {
    let data_dir = match require_data_dir(&state) {
        Ok(dir) => dir,
        Err(e) => return e.into_response(),
    };

    let config = ManualSpeakerConfig::load(&data_dir);
    api_success(json!({ "ips": config.speaker_ips })).into_response()
}

// ─────────────────────────────────────────────────────────────────────────────
// Volume/Mute Handlers
// ─────────────────────────────────────────────────────────────────────────────

/// Gets the current volume for a speaker.
///
/// For speakers in sync sessions (x-rincon joined), returns per-speaker volume.
/// Otherwise returns group volume.
async fn get_volume(
    Path(ip): Path<String>,
    State(state): State<AppState>,
) -> ThaumicResult<impl IntoResponse> {
    let volume = state
        .stream_coordinator
        .get_volume_routed(&*state.sonos, &ip)
        .await?;
    Ok(api_success(json!({ "ip": ip, "volume": volume })))
}

/// Sets the volume for a speaker.
///
/// For speakers in sync sessions (x-rincon joined), uses per-speaker volume
/// to allow independent room control. Otherwise uses group volume which
/// preserves stereo pair/sub proportional behavior.
async fn set_volume(
    Path(ip): Path<String>,
    State(state): State<AppState>,
    Json(payload): Json<VolumeRequest>,
) -> ThaumicResult<impl IntoResponse> {
    state
        .stream_coordinator
        .set_volume_routed(&*state.sonos, &ip, payload.volume)
        .await?;
    Ok(api_success(json!({ "ip": ip, "volume": payload.volume })))
}

/// Gets the current mute state for a speaker.
///
/// For speakers in sync sessions (x-rincon joined), returns per-speaker mute state.
/// Otherwise returns group mute state.
async fn get_mute(
    Path(ip): Path<String>,
    State(state): State<AppState>,
) -> ThaumicResult<impl IntoResponse> {
    let mute = state
        .stream_coordinator
        .get_mute_routed(&*state.sonos, &ip)
        .await?;
    Ok(api_success(json!({ "ip": ip, "mute": mute })))
}

/// Sets the mute state for a speaker.
///
/// For speakers in sync sessions (x-rincon joined), uses per-speaker mute
/// to allow independent room control. Otherwise uses group mute.
async fn set_mute(
    Path(ip): Path<String>,
    State(state): State<AppState>,
    Json(payload): Json<MuteRequest>,
) -> ThaumicResult<impl IntoResponse> {
    state
        .stream_coordinator
        .set_mute_routed(&*state.sonos, &ip, payload.mute)
        .await?;
    Ok(api_success(json!({ "ip": ip, "mute": payload.mute })))
}

async fn handle_gena_notify(
    State(state): State<AppState>,
    req: Request<Body>,
) -> ThaumicResult<impl IntoResponse> {
    let (parts, body) = req.into_parts();

    // Only accept NOTIFY method (used by UPnP/GENA)
    if parts.method.as_str() != "NOTIFY" {
        return Err(ThaumicError::InvalidRequest(format!(
            "Expected NOTIFY method, got {}",
            parts.method
        )));
    }

    let (sid, seq) = validate_gena_headers(&parts.headers)?;

    let body_bytes = axum::body::to_bytes(body, MAX_GENA_BODY_SIZE)
        .await
        .map_err(|e| {
            log::warn!("[GENA] Failed to read NOTIFY body: {}", e);
            ThaumicError::InvalidRequest("Failed to read body".into())
        })?;

    let events = state
        .discovery_service
        .handle_gena_notify(&sid, &String::from_utf8_lossy(&body_bytes));

    if events.is_empty() {
        log::trace!(
            "[GENA] NOTIFY from {} (SEQ: {}) - no parseable events",
            sid,
            seq
        );
    } else {
        log::debug!(
            "[GENA] NOTIFY from {} (SEQ: {}) - {} events",
            sid,
            seq,
            events.len()
        );
    }

    Ok(StatusCode::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    mod health {
        use std::sync::Arc;

        use super::*;
        use crate::capture::{AudioSource, CaptureError};

        /// A capture factory that only answers whether capture is available.
        struct FakeFactory(bool);

        impl CaptureSourceFactory for FakeFactory {
            fn available(&self) -> bool {
                self.0
            }

            fn create_source(
                &self,
                _browser_name: Option<&str>,
            ) -> Result<Arc<dyn AudioSource>, CaptureError> {
                Err(CaptureError::Platform("not used".into()))
            }
        }

        const LOCAL_IP: &str = "192.168.1.5";

        fn ip(s: &str) -> IpAddr {
            s.parse().expect("ip")
        }

        #[test]
        fn body_carries_every_field_the_extension_reads() {
            assert_eq!(
                health_body(AppType::Desktop, 10, true),
                json!({
                    "status": "ok",
                    "service": SERVICE_ID,
                    "appType": "desktop",
                    "browserCapture": true,
                    "regroup": true,
                    "limits": { "maxStreams": 10 }
                })
            );
            assert_eq!(
                health_body(AppType::Server, 4, false),
                json!({
                    "status": "ok",
                    "service": SERVICE_ID,
                    "appType": "server",
                    "browserCapture": false,
                    "regroup": true,
                    "limits": { "maxStreams": 4 }
                })
            );
        }

        #[test]
        fn capture_is_offered_to_a_client_on_the_companion_machine() {
            let factory = FakeFactory(true);
            assert!(can_capture_browser(
                Some(&factory),
                LOCAL_IP,
                ip("127.0.0.1")
            ));
            assert!(can_capture_browser(Some(&factory), LOCAL_IP, ip(LOCAL_IP)));
        }

        #[test]
        fn capture_is_not_offered_to_a_client_on_another_machine() {
            let factory = FakeFactory(true);
            assert!(!can_capture_browser(
                Some(&factory),
                LOCAL_IP,
                ip("192.168.1.50")
            ));
        }

        #[test]
        fn capture_is_not_offered_without_a_working_factory() {
            assert!(!can_capture_browser(None, LOCAL_IP, ip("127.0.0.1")));
            assert!(!can_capture_browser(
                Some(&FakeFactory(false)),
                LOCAL_IP,
                ip("127.0.0.1")
            ));
        }
    }

    #[tokio::test]
    async fn responses_carry_the_clacks_overhead() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let app = Router::new()
            .route("/", get(|| async { "ok" }))
            .layer(map_response(add_clacks_overhead));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("address");
        tokio::spawn(async move { axum::serve(listener, app).await });

        let mut conn = tokio::net::TcpStream::connect(addr).await.expect("connect");
        conn.write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .await
            .expect("send");
        let mut response = String::new();
        conn.read_to_string(&mut response).await.expect("read");
        assert!(
            response.contains("x-clacks-overhead: GNU Terry Pratchett\r\n"),
            "{response}"
        );
    }

    mod stream_routes {
        use super::*;
        use crate::stream::{parse_segment_file, pcm_segment_uri};

        /// Serves the stream route table with handlers that answer which route
        /// matched and what it captured, and returns its address.
        async fn serve_route_table() -> SocketAddr {
            let mut app = Router::new();
            for route in STREAM_ROUTES.into_iter().chain(LISTEN_ROUTES) {
                app = app.route(
                    route,
                    get(move |Path(id): Path<String>| async move { format!("{route} id={id}") }),
                );
            }
            let app = app.route(
                STREAM_SEGMENT_ROUTE,
                get(|Path((id, file)): Path<(String, String)>| async move {
                    match parse_segment_file(&file) {
                        Some(n) => (StatusCode::OK, format!("segment id={id} n={n}")),
                        None => (StatusCode::NOT_FOUND, String::new()),
                    }
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind loopback");
            let addr = listener.local_addr().expect("address");
            tokio::spawn(async move { axum::serve(listener, app).await });
            addr
        }

        /// Fetches `path` and returns the status code and body.
        async fn fetch(addr: SocketAddr, path: &str) -> (u16, String) {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut conn = tokio::net::TcpStream::connect(addr).await.expect("connect");
            let request = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
            conn.write_all(request.as_bytes()).await.expect("send");
            let mut response = String::new();
            conn.read_to_string(&mut response).await.expect("read");
            let status = response[9..12].parse().expect("status code");
            let body = response
                .split_once("\r\n\r\n")
                .map(|(_, body)| body.to_string())
                .unwrap_or_default();
            (status, body)
        }

        #[tokio::test]
        async fn the_old_stream_urls_still_resolve() {
            let addr = serve_route_table().await;
            for (path, route) in [
                ("/stream/abc-123/live", "/stream/{id}/live"),
                ("/stream/abc-123/live.wav", "/stream/{id}/live.wav"),
                ("/stream/abc-123/live.flac", "/stream/{id}/live.flac"),
            ] {
                assert_eq!(
                    fetch(addr, path).await,
                    (200, format!("{route} id=abc-123")),
                    "{path}"
                );
            }
        }

        #[tokio::test]
        async fn every_listen_url_resolves_to_a_listen_route() {
            let addr = serve_route_table().await;
            for (path, route) in [
                ("/stream/abc-123/listen", "/stream/{id}/listen"),
                ("/stream/abc-123/listen.wav", "/stream/{id}/listen.wav"),
                ("/stream/abc-123/listen.flac", "/stream/{id}/listen.flac"),
            ] {
                assert_eq!(
                    fetch(addr, path).await,
                    (200, format!("{route} id=abc-123")),
                    "{path}"
                );
            }
            for path in ["/stream/abc-123/listen.aac", "/stream/abc-123/listen/1.wav"] {
                assert_eq!(fetch(addr, path).await.0, 404, "{path}");
            }
        }

        #[tokio::test]
        async fn every_segment_url_resolves_to_its_segment() {
            let addr = serve_route_table().await;
            let base = format!("http://{addr}/stream/abc-123/live");
            for n in [1, 2, 10, 4_096] {
                let uri = pcm_segment_uri(&base, n);
                let path = uri
                    .strip_prefix(&format!("http://{addr}"))
                    .expect("our host");
                assert_eq!(
                    fetch(addr, path).await,
                    (200, format!("segment id=abc-123 n={n}")),
                    "{path}"
                );
            }
        }

        #[tokio::test]
        async fn a_segment_url_no_server_hands_out_is_not_found() {
            let addr = serve_route_table().await;
            for path in [
                "/stream/abc-123/live/0.wav",
                "/stream/abc-123/live/01.wav",
                "/stream/abc-123/live/1.flac",
                "/stream/abc-123/live/x.wav",
                "/stream/abc-123/live/1.wav/2.wav",
            ] {
                assert_eq!(fetch(addr, path).await.0, 404, "{path}");
            }
        }
    }

    mod manual_speaker_handlers {
        use super::*;

        #[test]
        fn parse_and_validate_ip_valid_ipv4() {
            let result = parse_and_validate_ip("192.168.1.100");
            assert!(result.is_ok());
            assert_eq!(result.unwrap(), "192.168.1.100");
        }

        #[test]
        fn parse_and_validate_ip_leading_zeros_rejected() {
            // Rust's IpAddr parser rejects leading zeros (ambiguous - could be octal)
            let result = parse_and_validate_ip("192.168.001.100");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_invalid_format() {
            let result = parse_and_validate_ip("not-an-ip");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_empty_string() {
            let result = parse_and_validate_ip("");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_ipv6_rejected() {
            let result = parse_and_validate_ip("::1");
            assert!(result.is_err());

            let result = parse_and_validate_ip("2001:db8::1");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_loopback_rejected() {
            let result = parse_and_validate_ip("127.0.0.1");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_broadcast_rejected() {
            let result = parse_and_validate_ip("255.255.255.255");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_multicast_rejected() {
            let result = parse_and_validate_ip("224.0.0.1");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_link_local_rejected() {
            let result = parse_and_validate_ip("169.254.1.1");
            assert!(result.is_err());
        }

        #[test]
        fn parse_and_validate_ip_unspecified_rejected() {
            let result = parse_and_validate_ip("0.0.0.0");
            assert!(result.is_err());
        }
    }

    /// The router an embedded host serves, with and without its token, over a
    /// real loopback listener. Requests are raw HTTP: core has no WebSocket
    /// client, and only the status line matters here.
    mod embedded {
        use super::*;
        use crate::testing::harness::{within, TestSystem};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        const TOKEN: &str = "f00dfeedf00dfeedf00dfeedf00dfeed";

        /// Serves the harness's real state, with `token` as its access token.
        async fn serve(sys: &TestSystem, token: Option<&str>) -> SocketAddr {
            let mut state = sys.app_state.clone();
            state.access_token = token.map(Into::into);
            let app = create_router(state);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind loopback");
            let addr = listener.local_addr().expect("address");
            tokio::spawn(async move {
                axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await
            });
            addr
        }

        /// Sends `GET path` with `extra` header lines and returns the status
        /// line. Reads only the head: a stream or an upgraded socket stays open.
        async fn status(addr: SocketAddr, path: &str, extra: &str) -> String {
            let mut conn = tokio::net::TcpStream::connect(addr).await.expect("connect");
            let request = format!("GET {path} HTTP/1.1\r\nHost: x\r\n{extra}\r\n");
            conn.write_all(request.as_bytes()).await.expect("send");
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n") {
                if conn.read(&mut byte).await.expect("read") == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            String::from_utf8_lossy(&head).trim_end().to_string()
        }

        const UPGRADE: &str = "Connection: Upgrade\r\nUpgrade: websocket\r\n\
            Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

        #[tokio::test]
        async fn with_a_token_api_is_gone_and_ws_needs_the_bearer_token() {
            within("embedded router", async {
                let sys = TestSystem::builder().build().await;
                let addr = serve(&sys, Some(TOKEN)).await;

                assert!(status(addr, "/health", "").await.contains(" 200 "));
                assert!(status(addr, "/api/speakers", "").await.contains(" 404 "));
                assert!(status(addr, "/ws", UPGRADE).await.contains(" 401 "));
                let wrong = format!("{UPGRADE}Authorization: Bearer nope\r\n");
                assert!(status(addr, "/ws", &wrong).await.contains(" 401 "));
                let right = format!("{UPGRADE}Authorization: Bearer {TOKEN}\r\n");
                assert!(status(addr, "/ws", &right).await.contains(" 101 "));
            })
            .await;
        }

        #[tokio::test]
        async fn with_a_token_this_machine_listens_only_with_the_token() {
            within("embedded listen", async {
                let sys = TestSystem::builder().build().await;
                let stream = sys.new_stream();
                let addr = serve(&sys, Some(TOKEN)).await;
                let path = format!("/stream/{stream}/listen");

                assert!(status(addr, &path, "").await.contains(" 404 "));
                let wrong = format!("{path}?token=nope");
                assert!(status(addr, &wrong, "").await.contains(" 404 "));
                let query = format!("{path}?token={TOKEN}");
                assert!(status(addr, &query, "").await.contains(" 200 "));
                let bearer = format!("Authorization: Bearer {TOKEN}\r\n");
                assert!(status(addr, &path, &bearer).await.contains(" 200 "));
                let live = format!("/stream/{stream}/live");
                assert!(status(addr, &live, "").await.contains(" 404 "));
            })
            .await;
        }

        #[tokio::test]
        async fn without_a_token_api_and_an_origin_less_loopback_ws_are_served() {
            within("default router", async {
                let sys = TestSystem::builder().build().await;
                let stream = sys.new_stream();
                let addr = serve(&sys, None).await;

                assert!(status(addr, "/api/speakers", "").await.contains(" 200 "));
                assert!(status(addr, "/ws", UPGRADE).await.contains(" 101 "));
                let path = format!("/stream/{stream}/listen");
                assert!(status(addr, &path, "").await.contains(" 200 "));
            })
            .await;
        }
    }
}
