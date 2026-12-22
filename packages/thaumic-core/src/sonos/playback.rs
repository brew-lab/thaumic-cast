//! Playback control commands for Sonos speakers.
//!
//! Provides play, stop, and transport control via AVTransport SOAP actions,
//! including retry logic for transient SOAP errors.

use std::time::Duration;

use reqwest::Client;

use crate::error::SoapResult;
use crate::protocol_constants::POSITION_POLL_TIMEOUT_MS;
use crate::sonos::didl::{format_didl_lite, format_didl_lite_as};
use crate::sonos::retry::with_retry;
use crate::sonos::services::SonosService;
use crate::sonos::soap::{soap_request, soap_request_with, SoapError, SoapOptions};
use crate::sonos::traits::NextItem;
use crate::sonos::types::{PositionInfo, TransportState};
use crate::sonos::utils::{build_sonos_stream_uri, extract_xml_text};
use crate::stream::{AudioCodec, AudioFormat, StreamMetadata};

/// Commands a Sonos speaker to play a specific audio URI: [`set_uri`], then
/// [`play`].
///
/// # Arguments
/// See [`set_uri`].
#[allow(clippy::too_many_arguments)]
pub async fn play_uri(
    client: &Client,
    ip: &str,
    port: u16,
    uri: &str,
    codec: AudioCodec,
    audio_format: &AudioFormat,
    metadata: Option<&StreamMetadata>,
    artwork_url: &str,
) -> SoapResult<()> {
    set_uri(
        client,
        ip,
        port,
        uri,
        codec,
        audio_format,
        metadata,
        artwork_url,
    )
    .await?;
    play(client, ip, port).await
}

/// Sets the audio URI a Sonos speaker plays (`SetAVTransportURI`), without
/// a Play.
///
/// Optionally includes metadata for display on the Sonos UI.
/// Retries transient SOAP faults (701, 714, 716) with exponential backoff.
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
/// * `uri` - The audio stream URL to play
/// * `codec` - The audio codec for proper URI formatting and DIDL-Lite metadata
/// * `audio_format` - Audio format configuration (sample rate, channels, bit depth)
/// * `metadata` - Optional stream metadata for display (title, artist, source)
/// * `artwork_url` - URL to the static app icon for album art display
#[allow(clippy::too_many_arguments)]
pub async fn set_uri(
    client: &Client,
    ip: &str,
    port: u16,
    uri: &str,
    codec: AudioCodec,
    audio_format: &AudioFormat,
    metadata: Option<&StreamMetadata>,
    artwork_url: &str,
) -> SoapResult<()> {
    // Build Sonos-compatible URI with proper scheme and extension for codec
    let sonos_uri = build_sonos_stream_uri(uri, codec);
    let didl_metadata = format_didl_lite(uri, codec, audio_format, metadata, artwork_url);

    log::info!("[Sonos] SetAVTransportURI: ip={}, uri={}", ip, sonos_uri);

    let set_uri_args = [
        ("InstanceID", "0"),
        ("CurrentURI", sonos_uri.as_str()),
        ("CurrentURIMetaData", didl_metadata.as_str()),
    ];
    with_retry("SetAVTransportURI", || {
        soap_request(
            client,
            ip,
            port,
            SonosService::AVTransport,
            "SetAVTransportURI",
            &set_uri_args,
        )
    })
    .await?;

    log::info!("[Sonos] SetAVTransportURI succeeded: ip={}", ip);
    Ok(())
}

/// Queues an item as a Sonos speaker's next (`SetNextAVTransportURI`),
/// leaving what it plays now alone.
///
/// Retries transient SOAP faults (701, 714, 716) with exponential backoff.
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
/// * `item` - The item to queue
pub async fn set_next_uri(
    client: &Client,
    ip: &str,
    port: u16,
    item: &NextItem<'_>,
) -> SoapResult<()> {
    let sonos_uri = build_sonos_stream_uri(item.uri, item.codec);
    let didl_metadata = format_didl_lite_as(
        item.uri,
        item.codec,
        item.audio_format,
        item.metadata,
        item.artwork_url,
        item.declared_data_bytes,
    );

    log::info!(
        "[Sonos] SetNextAVTransportURI: ip={}, uri={}",
        ip,
        sonos_uri
    );

    let args = [
        ("InstanceID", "0"),
        ("NextURI", sonos_uri.as_str()),
        ("NextURIMetaData", didl_metadata.as_str()),
    ];
    with_retry("SetNextAVTransportURI", || {
        soap_request(
            client,
            ip,
            port,
            SonosService::AVTransport,
            "SetNextAVTransportURI",
            &args,
        )
    })
    .await?;
    Ok(())
}

/// Sends a Play command to resume playback on a Sonos speaker.
///
/// Unlike `play_uri`, this does NOT set the URI - it assumes the transport is
/// already configured. Use this to resume a paused stream.
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
pub async fn play(client: &Client, ip: &str, port: u16) -> SoapResult<()> {
    log::info!("[Sonos] Sending Play command to {}", ip);

    let play_args = [("InstanceID", "0"), ("Speed", "1")];
    with_retry("Play", || {
        soap_request(
            client,
            ip,
            port,
            SonosService::AVTransport,
            "Play",
            &play_args,
        )
    })
    .await?;

    log::info!("[Sonos] Play command succeeded for {}", ip);
    Ok(())
}

/// Stops playback on a Sonos speaker.
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
///
/// # Note
/// This function handles the "already stopped" case gracefully by ignoring
/// SOAP faults with error code 701.
///
/// Unlike `play_uri`/`play`, this intentionally skips `with_retry` — stop is
/// best-effort cleanup, and retrying would delay teardown for unresponsive speakers.
pub async fn stop(client: &Client, ip: &str, port: u16) -> SoapResult<()> {
    let result = soap_request(
        client,
        ip,
        port,
        SonosService::AVTransport,
        "Stop",
        &[("InstanceID", "0")],
    )
    .await;

    match result {
        Ok(_) => Ok(()),
        Err(SoapError::Fault {
            code: Some(701), ..
        }) => {
            // Error 701 means "transition not available" - speaker is already stopped
            log::debug!(
                "[Sonos] Stop: Speaker {} may already be stopped (ignoring 701)",
                ip
            );
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Switches a Sonos speaker's source to its queue.
///
/// This sets the AVTransport URI to the speaker's internal queue, effectively
/// clearing any external stream source. Used after stopping playback to ensure
/// the Sonos app doesn't show a stale stream.
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
/// * `coordinator_uuid` - The speaker's RINCON_xxx UUID for building the queue URI
///
/// # Note
/// Like `stop`, this intentionally skips `with_retry` — it's a post-stop cleanup
/// step and retrying would delay teardown for unresponsive speakers.
pub async fn switch_to_queue(
    client: &Client,
    ip: &str,
    port: u16,
    coordinator_uuid: &str,
) -> SoapResult<()> {
    let queue_uri = format!("x-rincon-queue:{}#0", coordinator_uuid);

    log::info!(
        "[Sonos] Switching {} to queue (uuid: {})",
        ip,
        coordinator_uuid
    );

    soap_request(
        client,
        ip,
        port,
        SonosService::AVTransport,
        "SetAVTransportURI",
        &[
            ("InstanceID", "0"),
            ("CurrentURI", &queue_uri),
            ("CurrentURIMetaData", ""),
        ],
    )
    .await?;

    log::debug!("[Sonos] Switched to queue successfully");

    Ok(())
}

/// Gets the current playback position from a Sonos speaker.
///
/// This queries the AVTransport service for position information, which is
/// used by the latency monitor to calculate the delay between audio source
/// and speaker playback.
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
///
/// # Returns
/// Position information including track number, duration, URI, and elapsed time.
///
/// # Note
/// The `RelTime` field is in "H:MM:SS" format with second precision. For streams,
/// this represents elapsed playback time since the stream started.
///
/// This is polled continuously for the length of a cast, so its per-call log
/// lines are at `debug` and it gives up after [`POSITION_POLL_TIMEOUT_MS`].
pub async fn get_position_info(client: &Client, ip: &str, port: u16) -> SoapResult<PositionInfo> {
    let response = soap_request_with(
        client,
        ip,
        port,
        SonosService::AVTransport,
        "GetPositionInfo",
        &[("InstanceID", "0")],
        SoapOptions::quiet(Duration::from_millis(POSITION_POLL_TIMEOUT_MS)),
    )
    .await?;

    // Extract fields from response
    let track_uri = extract_xml_text(&response, "TrackURI").unwrap_or_default();
    let rel_time = extract_xml_text(&response, "RelTime").unwrap_or_else(|| "0:00:00".to_string());
    let rel_time_ms = PositionInfo::parse_time_to_ms(&rel_time);

    Ok(PositionInfo {
        track_uri,
        rel_time_ms,
    })
}

/// Asks a speaker for its transport state (`GetTransportInfo`) only to see
/// whether it answers, as one request with the HTTP client's own timeouts.
///
/// Unlike [`get_transport_info`] it does not give up early, so a speaker
/// that cannot be reached fails with the client's connect timeout and the
/// error says so (see [`SoapError::never_connected`]).
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
pub async fn probe(client: &Client, ip: &str, port: u16) -> SoapResult<()> {
    soap_request(
        client,
        ip,
        port,
        SonosService::AVTransport,
        "GetTransportInfo",
        &[("InstanceID", "0")],
    )
    .await
    .map(drop)
}

/// Gets a speaker's current transport state.
///
/// Used by the speaker monitor as a fallback when the GENA-reported state
/// cannot be vouched for. Like [`get_position_info`] it may be called
/// throughout a cast, so its per-call log lines are at `debug` and it gives
/// up after [`POSITION_POLL_TIMEOUT_MS`].
///
/// # Arguments
/// * `client` - The HTTP client to use for the request
/// * `ip` - IP address of the Sonos speaker (coordinator for grouped speakers)
/// * `port` - TCP port the speaker's UPnP services listen on (1400 on real hardware)
pub async fn get_transport_info(
    client: &Client,
    ip: &str,
    port: u16,
) -> SoapResult<TransportState> {
    let response = soap_request_with(
        client,
        ip,
        port,
        SonosService::AVTransport,
        "GetTransportInfo",
        &[("InstanceID", "0")],
        SoapOptions::quiet(Duration::from_millis(POSITION_POLL_TIMEOUT_MS)),
    )
    .await?;

    let state = extract_xml_text(&response, "CurrentTransportState").unwrap_or_default();
    state.parse().map_err(|_| {
        log::debug!(
            "[Sonos] GetTransportInfo: unrecognised CurrentTransportState {:?} from {}",
            state,
            ip
        );
        SoapError::Parse
    })
}
