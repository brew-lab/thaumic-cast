//! GENA (UPnP General Event Notification Architecture) subscription management.
//!
//! This module provides the main coordinator for GENA subscriptions,
//! composing the subscription store and HTTP client.

use std::sync::Arc;
use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::protocol_constants::{
    GENA_EVENT_CHANNEL_CAPACITY, GENA_RENEWAL_BUFFER_SECS, GENA_RENEWAL_CHECK_SECS,
};
use crate::runtime::TokioSpawner;
use crate::sonos::utils::SONOS_PORT;

use super::gena_client::GenaClient;
use super::gena_store::GenaSubscriptionStore;
use super::services::SonosService;
use super::types::{TransportState, ZoneGroup};

/// How long shutdown waits for the speakers to answer its unsubscribes.
const SHUTDOWN_UNSUBSCRIBE_LIMIT: Duration = Duration::from_secs(2);

/// Errors that can occur during GENA subscription operations.
#[derive(Debug, Error)]
pub enum GenaError {
    /// HTTP request to the speaker failed.
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    /// Subscription request returned a non-success status code.
    #[error("Subscription failed with status {0}")]
    SubscriptionFailed(u16),

    /// Renewal request returned a non-success status code.
    #[error("Renewal failed with status {0}")]
    RenewalFailed(u16),

    /// The speaker's response was missing the required SID header.
    #[error("Missing SID in subscription response")]
    MissingSid,

    /// The speaker refused with a bare 403: the household has Sonos UPnP
    /// switched off (see [`super::soap::SoapError::UpnpDisabled`]).
    #[error("speaker refused control (HTTP 403): Sonos UPnP is switched off")]
    UpnpDisabled,
}

/// Convenient Result alias for GENA subscription operations.
pub type GenaResult<T> = Result<T, GenaError>;

/// Events received from Sonos speakers via GENA notifications.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SonosEvent {
    /// Transport state changed (play/pause/stop).
    TransportState {
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        state: TransportState,
        #[serde(rename = "currentUri", skip_serializing_if = "Option::is_none")]
        current_uri: Option<String>,
        /// The `NextAVTransportURI` the event carried: `Some("")` when it said
        /// nothing is queued, `None` when it did not mention it. For the
        /// server only (a queued PCM segment); never sent to clients.
        #[serde(skip)]
        next_uri: Option<String>,
        timestamp: u64,
    },
    /// A volume changed: a Sonos group's (GroupRenderingControl, from its
    /// coordinator) or, with `own`, one room's (RenderingControl).
    GroupVolume {
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        volume: u8,
        /// Whether the output is fixed (line-level, cannot be adjusted).
        #[serde(skip_serializing_if = "Option::is_none")]
        fixed: Option<bool>,
        /// The level is the room's own (RenderingControl, followed for a
        /// room in a cast played as one Sonos group), not a group's: it
        /// stays the room's level when the room stops leading a group, as a
        /// room that joins a cast does. Sent only when true.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        own: bool,
        timestamp: u64,
    },
    /// A mute changed: a Sonos group's or, with `own`, one room's (as for
    /// [`SonosEvent::GroupVolume`]).
    GroupMute {
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        muted: bool,
        /// The mute is the room's own, not a group's. Sent only when true.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        own: bool,
        timestamp: u64,
    },
    /// Source changed (current URI doesn't match expected stream).
    SourceChanged {
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        #[serde(rename = "currentUri")]
        current_uri: String,
        #[serde(rename = "expectedUri", skip_serializing_if = "Option::is_none")]
        expected_uri: Option<String>,
        timestamp: u64,
    },
    /// Zone group topology changed. Asks for a refresh; not sent to clients,
    /// which get [`TopologyEvent::GroupsDiscovered`](crate::events::TopologyEvent)
    /// from that.
    ZoneGroupsUpdated {
        groups: Vec<ZoneGroup>,
        timestamp: u64,
    },
    /// GENA subscription was lost and could not be recovered.
    SubscriptionLost {
        #[serde(rename = "speakerIp")]
        speaker_ip: String,
        service: SonosService,
        reason: String,
    },
}

impl SonosEvent {
    /// The transport state a speaker gave when asked, as the event it would
    /// have sent. It names no track.
    pub fn transport_read(speaker_ip: String, state: TransportState) -> Self {
        Self::TransportState {
            speaker_ip,
            state,
            current_uri: None,
            next_uri: None,
            timestamp: crate::utils::now_millis(),
        }
    }
}

/// Manages GENA (Universal Plug and Play event) subscriptions for Sonos speakers.
///
/// This is a thin coordinator that composes:
/// - `GenaSubscriptionStore` for state management
/// - `GenaClient` for HTTP operations
pub struct GenaSubscriptionManager {
    /// Pure state management for subscriptions.
    store: GenaSubscriptionStore,
    /// HTTP client for GENA operations.
    client: GenaClient,
    /// Event sender for emitting SonosEvents (bounded to prevent unbounded memory growth).
    event_tx: mpsc::Sender<SonosEvent>,
    /// Token to signal background tasks to stop.
    cancel_token: CancellationToken,
}

impl GenaSubscriptionManager {
    /// Creates a new GenaSubscriptionManager instance along with an event receiver.
    ///
    /// The returned receiver will receive internal GENA events (subscription lost, etc.).
    /// The channel is bounded to prevent unbounded memory growth; events are dropped
    /// if the channel fills (with a warning log).
    ///
    /// # Arguments
    /// * `http_client` - The HTTP client to use for GENA requests
    pub fn new(http_client: Client) -> (Self, mpsc::Receiver<SonosEvent>) {
        Self::with_speaker_port(http_client, SONOS_PORT)
    }

    /// Like [`Self::new`], but addresses speakers on `speaker_port` instead of
    /// the standard 1400, so a test double on an ephemeral port can stand in
    /// for a speaker.
    pub fn with_speaker_port(
        http_client: Client,
        speaker_port: u16,
    ) -> (Self, mpsc::Receiver<SonosEvent>) {
        let (event_tx, event_rx) = mpsc::channel(GENA_EVENT_CHANNEL_CAPACITY);
        let manager = Self {
            store: GenaSubscriptionStore::new(),
            client: GenaClient::with_speaker_port(http_client, speaker_port),
            event_tx,
            cancel_token: CancellationToken::new(),
        };
        (manager, event_rx)
    }

    /// Checks if a subscription exists for the given IP and service.
    #[must_use]
    pub fn is_subscribed(&self, ip: &str, service: SonosService) -> bool {
        self.store.is_subscribed(ip, service)
    }

    /// Records a subscription no speaker was asked for.
    #[cfg(test)]
    pub(crate) fn insert_for_test(&self, ip: &str, service: SonosService, callback_url: &str) {
        self.store.insert(
            format!("uuid:{ip}-{service:?}"),
            ip.to_string(),
            service,
            callback_url.to_string(),
            crate::protocol_constants::GENA_SUBSCRIPTION_TIMEOUT_SECS,
        );
    }

    /// Gets all IPs that have an active subscription for the given service.
    #[must_use]
    pub fn get_subscribed_ips(&self, service: SonosService) -> Vec<String> {
        self.store.get_subscribed_ips(service)
    }

    /// Hands `event` to the event processor as if a NOTIFY had carried it:
    /// it is recorded, acted on and broadcast the same way. For a state the
    /// companion read itself because the event that should have carried it
    /// was lost. Dropped with a warning if the channel is full.
    pub(crate) fn report(&self, event: SonosEvent) {
        if let Err(e) = self.event_tx.try_send(event) {
            log::warn!("[GENA] Could not hand a read state to the event processor: {e}");
        }
    }

    /// Emits a SubscriptionLost event to the event channel.
    ///
    /// Uses `try_send` to avoid blocking. If the channel is full, the event is
    /// dropped with a warning (acceptable since all SubscriptionLost events
    /// trigger the same recovery action - a topology refresh).
    fn emit_subscription_lost(&self, speaker_ip: String, service: SonosService, reason: String) {
        let event = SonosEvent::SubscriptionLost {
            speaker_ip,
            service,
            reason,
        };
        if let Err(e) = self.event_tx.try_send(event) {
            match e {
                mpsc::error::TrySendError::Full(_) => {
                    log::warn!(
                        "[GENA] Event channel full, dropping SubscriptionLost event (recovery already pending)"
                    );
                }
                mpsc::error::TrySendError::Closed(_) => {
                    log::error!("[GENA] Event channel closed, cannot emit SubscriptionLost");
                }
            }
        }
    }

    /// Starts a background task to renew subscriptions before they expire.
    ///
    /// The task will stop gracefully when the cancellation token is triggered.
    ///
    /// # Arguments
    /// * `spawner` - The task spawner to use for running the background task
    pub fn start_renewal_task(self: Arc<Self>, spawner: &TokioSpawner) {
        let cancel_token = self.cancel_token.clone();
        spawner.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(GENA_RENEWAL_CHECK_SECS));
            loop {
                tokio::select! {
                    _ = cancel_token.cancelled() => {
                        log::info!("[GENA] Renewal task shutting down");
                        break;
                    }
                    _ = interval.tick() => {}
                }

                let to_renew = self.store.get_expiring(GENA_RENEWAL_BUFFER_SECS);

                // All at once, so that a speaker that does not answer does not
                // use up the time the others have left.
                let renewals = to_renew
                    .into_iter()
                    .map(|(sid, ip, service, _callback_url)| self.renew(sid, ip, service));
                futures::future::join_all(renewals).await;
            }
        });
    }

    /// Renews the subscription `sid` to `service` at `ip`.
    async fn renew(&self, sid: String, ip: String, service: SonosService) {
        match self.client.renew(&ip, service, &sid).await {
            Ok(timeout_secs) => {
                self.store.update_expiry(&sid, timeout_secs);
                log::debug!(
                    "[GENA] Renewed subscription {} for {} ({})",
                    sid,
                    ip,
                    service.name()
                );
            }
            Err(e) => {
                log::error!(
                    "[GENA] Failed to renew subscription {} for {}: {}",
                    sid,
                    ip,
                    e
                );

                // Drop it and let the topology monitor rebuild it.
                // Re-subscribing from here would reuse the callback URL the
                // subscription was made with, which after an address change is
                // exactly the stale URL the next refresh is about to drop - so
                // the monitor, which always subscribes with the current URL,
                // does it instead. SubscriptionLost triggers that refresh.
                self.store.remove(&sid);
                self.emit_subscription_lost(ip, service, e.to_string());
            }
        }
    }

    /// Subscribes to a service on a Sonos speaker.
    ///
    /// If a subscription already exists or is in-flight for the (IP, service) pair,
    /// this returns immediately without creating a duplicate subscription.
    pub async fn subscribe(
        &self,
        ip: String,
        service: SonosService,
        callback_url: String,
    ) -> GenaResult<()> {
        // Atomically check for existing/pending subscription and mark as pending.
        // This prevents TOCTOU races between concurrent subscribe() calls.
        if !self.store.try_mark_pending(&ip, service) {
            log::debug!(
                "[GENA] Subscription already exists or in-flight for {} on {}",
                service.name(),
                ip
            );
            return Ok(());
        }

        match self.client.subscribe(&ip, service, &callback_url).await {
            Ok(response) => {
                self.store.insert(
                    response.sid.clone(),
                    ip.clone(),
                    service,
                    callback_url,
                    response.timeout_secs,
                );
                log::info!(
                    "[GENA] Subscribed to {} on {} (SID: {})",
                    service.name(),
                    ip,
                    response.sid
                );
                Ok(())
            }
            Err(e) => {
                self.store.clear_pending(&ip, service);
                Err(e)
            }
        }
    }

    /// Unsubscribes from a specific subscription by SID.
    pub async fn unsubscribe(&self, sid: &str) -> GenaResult<()> {
        let Some((ip, service)) = self.store.get(sid) else {
            return Ok(()); // Already unsubscribed
        };

        let success = self.client.unsubscribe(&ip, service, sid).await;

        // Remove from tracking regardless of response (speaker may be unreachable)
        self.store.remove(sid);

        if success {
            log::info!(
                "[GENA] Unsubscribed {} from {} ({})",
                sid,
                ip,
                service.name()
            );
        } else {
            log::warn!("[GENA] Unsubscribe returned error, but removed locally");
        }

        Ok(())
    }

    /// Forgets every subscription on a speaker that has restarted. It is told
    /// nothing: it has forgotten them too, and numbers new ones afresh, so an
    /// old SID may be another subscription's by now.
    pub fn forget_by_ip(&self, ip: &str) {
        for sid in self.store.get_sids_by_ip(ip) {
            self.store.remove(&sid);
        }
    }

    /// Forgets every subscription, when the household's UPnP is off: the
    /// speakers have dropped them, and would refuse to be told anything.
    pub fn forget_all(&self) {
        for sid in self.store.get_all_sids() {
            self.store.remove(&sid);
        }
    }

    /// Unsubscribes from a specific service on a specific speaker IP.
    pub async fn unsubscribe_by_ip_and_service(&self, ip: &str, service: SonosService) {
        if let Some(sid) = self.store.get_sid_by_ip_and_service(ip, service) {
            if let Err(e) = self.unsubscribe(&sid).await {
                log::error!(
                    "[GENA] Failed to unsubscribe {} from {} on {}: {}",
                    sid,
                    service.name(),
                    ip,
                    e
                );
            }
        } else {
            // No subscription found - this can happen if:
            // 1. Speaker was never subscribed (normal for speakers not in sync sessions)
            // 2. Subscription was already removed (race condition or speaker reboot)
            // 3. State desync between store and actual subscriptions
            log::debug!(
                "[GENA] No {} subscription found for {} (may already be unsubscribed)",
                service.name(),
                ip
            );
        }
    }

    /// Unsubscribes from every subscription whose callback URL is not `callback_url`.
    ///
    /// A subscription is created with a callback URL and never re-sends it:
    /// [`Self::start_renewal_task`] renews by SID alone, which needs only
    /// outbound reachability. So one created while we advertised an address the
    /// speakers cannot reach (a VPN tunnel, a since-changed DHCP lease) renews
    /// successfully forever, delivers nothing, and — because [`Self::subscribe`]
    /// short-circuits on an existing (ip, service) pair — blocks its own
    /// replacement. The stored address differing from the current one is proof
    /// of that by construction, with no timing or counting involved.
    ///
    /// # Returns
    /// The speaker IPs affected, deduplicated, so callers can restore whatever
    /// they own on those speakers.
    pub async fn unsubscribe_stale_callbacks(&self, callback_url: &str) -> Vec<String> {
        let stale = self.store.get_stale_callbacks(callback_url);
        if stale.is_empty() {
            return Vec::new();
        }

        let mut ips: Vec<String> = Vec::with_capacity(stale.len());
        for (sid, ip) in &stale {
            log::warn!(
                "[GENA] Subscription {} on {} was built against another callback URL; dropping it so it is rebuilt for {}",
                sid,
                ip,
                callback_url
            );
            if !ips.contains(ip) {
                ips.push(ip.clone());
            }
        }

        let futures: Vec<_> = stale
            .iter()
            .map(|(sid, _)| async move {
                if let Err(e) = self.unsubscribe(sid).await {
                    log::error!("[GENA] Failed to unsubscribe stale {}: {}", sid, e);
                }
            })
            .collect();
        futures::future::join_all(futures).await;

        ips
    }

    /// Unsubscribes from all active subscriptions concurrently.
    pub async fn unsubscribe_all(&self) {
        let sids = self.store.get_all_sids();

        let futures: Vec<_> = sids
            .iter()
            .map(|sid| async move {
                if let Err(e) = self.unsubscribe(sid).await {
                    log::error!("[GENA] Failed to unsubscribe {}: {}", sid, e);
                }
            })
            .collect();

        futures::future::join_all(futures).await;
    }

    /// Stops background tasks and unsubscribes from all active subscriptions (for graceful shutdown).
    ///
    /// Waits at most [`SHUTDOWN_UNSUBSCRIBE_LIMIT`] for the speakers to answer. A speaker that
    /// cannot be reached (or a network the OS has cut off) would otherwise hold shutdown for as
    /// long as the HTTP client waits, and the speaker drops the subscription when it expires anyway.
    pub async fn shutdown(&self) {
        self.shutdown_within(SHUTDOWN_UNSUBSCRIBE_LIMIT).await;
    }

    async fn shutdown_within(&self, limit: Duration) {
        log::info!("[GENA] Initiating shutdown");
        self.cancel_token.cancel();
        if tokio::time::timeout(limit, self.unsubscribe_all())
            .await
            .is_err()
        {
            let left = self.store.get_all_sids();
            for sid in &left {
                self.store.remove(sid);
            }
            log::warn!(
                "[GENA] Gave up on {} unsubscribe(s) after {:?}; the speakers will expire them",
                left.len(),
                limit
            );
        }
    }

    /// Resolves a subscription ID to the speaker IP and service type.
    ///
    /// Returns `None` for unknown SIDs (e.g. race after unsubscribe, stale
    /// notifications, or potential replay attacks).
    #[must_use]
    pub fn resolve_sid(&self, sid: &str) -> Option<(String, SonosService)> {
        let result = self.store.get(sid);
        if result.is_none() {
            log::warn!("[GENA] Received NOTIFY for unknown SID: {}", sid,);
        }
        result
    }

    /// Returns the number of active subscriptions.
    #[must_use]
    pub fn subscription_count(&self) -> usize {
        self.store.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a manager whose HTTP calls fail immediately.
    ///
    /// Unsubscribe removes from the store regardless of the speaker's reply, so
    /// a 1ms timeout exercises the real path without needing a speaker.
    fn manager() -> Arc<GenaSubscriptionManager> {
        let http_client = Client::builder()
            .timeout(Duration::from_millis(1))
            .build()
            .unwrap();
        let (manager, _rx) = GenaSubscriptionManager::new(http_client);
        Arc::new(manager)
    }

    const CURRENT_CALLBACK: &str = "http://192.168.1.5:8080/gena";

    #[tokio::test]
    async fn a_subscription_built_against_another_address_is_dropped() {
        let manager = manager();
        // Built while a VPN tunnel address was advertised: renews forever,
        // delivers nothing, and blocks its own replacement.
        manager.store.insert(
            "uuid:stale".to_string(),
            "192.0.2.10".to_string(),
            SonosService::AVTransport,
            "http://10.8.0.2:8080/gena".to_string(),
            300,
        );
        // Built against the address we advertise now.
        manager.store.insert(
            "uuid:fresh".to_string(),
            "192.0.2.11".to_string(),
            SonosService::AVTransport,
            CURRENT_CALLBACK.to_string(),
            300,
        );

        let affected = manager.unsubscribe_stale_callbacks(CURRENT_CALLBACK).await;

        assert_eq!(affected, vec!["192.0.2.10".to_string()]);
        // The stale one is gone, so the next reconciliation can rebuild it...
        assert!(!manager.is_subscribed("192.0.2.10", SonosService::AVTransport));
        // ...and the matching one was left alone.
        assert!(manager.is_subscribed("192.0.2.11", SonosService::AVTransport));
    }

    #[tokio::test]
    async fn an_idle_healthy_system_rebuilds_nothing() {
        // Subscriptions exist and not one NOTIFY has arrived, because nothing is
        // playing. Silence is not a defect, and nothing here reacts to it.
        let manager = manager();
        for (sid, ip) in [("uuid:1", "192.0.2.10"), ("uuid:2", "192.0.2.11")] {
            manager.store.insert(
                sid.to_string(),
                ip.to_string(),
                SonosService::AVTransport,
                CURRENT_CALLBACK.to_string(),
                300,
            );
        }

        assert!(manager
            .unsubscribe_stale_callbacks(CURRENT_CALLBACK)
            .await
            .is_empty());
        assert_eq!(manager.subscription_count(), 2);
    }

    #[tokio::test]
    async fn shutdown_does_not_wait_for_a_speaker_that_never_answers() {
        // Accepts the connection and never replies, like a speaker the OS has cut off.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let held = tokio::spawn(async move {
            let mut open = Vec::new();
            while let Ok((sock, _)) = listener.accept().await {
                open.push(sock);
            }
        });
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap();
        let (manager, _rx) = GenaSubscriptionManager::with_speaker_port(client, port);
        manager.store.insert(
            "uuid:silent".to_string(),
            "127.0.0.1".to_string(),
            SonosService::AVTransport,
            CURRENT_CALLBACK.to_string(),
            300,
        );

        let began = std::time::Instant::now();
        manager.shutdown_within(Duration::from_millis(100)).await;

        assert!(began.elapsed() < Duration::from_secs(5));
        assert_eq!(manager.subscription_count(), 0);
        held.abort();
    }

    #[tokio::test]
    async fn every_service_on_a_speaker_is_reported_once() {
        let manager = manager();
        for (sid, service) in [
            ("uuid:av", SonosService::AVTransport),
            ("uuid:grc", SonosService::GroupRenderingControl),
        ] {
            manager.store.insert(
                sid.to_string(),
                "192.0.2.10".to_string(),
                service,
                "http://10.8.0.2:8080/gena".to_string(),
                300,
            );
        }

        let affected = manager.unsubscribe_stale_callbacks(CURRENT_CALLBACK).await;

        assert_eq!(affected, vec!["192.0.2.10".to_string()]);
        assert_eq!(manager.subscription_count(), 0);
    }
}
