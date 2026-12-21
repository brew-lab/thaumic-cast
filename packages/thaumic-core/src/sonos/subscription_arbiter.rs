//! GENA subscription arbitration for RenderingControl vs GroupRenderingControl.
//!
//! Sonos speakers can only have one volume event source at a time:
//! - **GroupRenderingControl (GRC)**: Used by TopologyMonitor for group-level volume/mute.
//! - **RenderingControl (RC)**: Used during sync sessions for per-speaker volume/mute.
//!
//! Having both active causes event race conditions (both emit GroupVolume/GroupMute).
//! This module centralizes the conflict resolution that was previously scattered across
//! TopologyMonitor and StreamCoordinator with 6 defensive mechanisms.
//!
//! The arbiter maintains a `sync_ips` set that is updated BEFORE GENA operations,
//! closing TOCTOU race windows that existed when using `gena.is_subscribed()` queries.

use std::sync::Arc;

use dashmap::DashSet;

use super::gena::{GenaResult, GenaSubscriptionManager};
use super::services::SonosService;

/// Arbitrates between RenderingControl and GroupRenderingControl subscriptions.
///
/// Ensures only one volume event source is active per speaker IP at any time.
/// Updated atomically before GENA operations to prevent race conditions.
pub struct SubscriptionArbiter {
    /// GENA subscription manager for subscribe/unsubscribe operations.
    gena: Arc<GenaSubscriptionManager>,
    /// Speaker IPs currently in active sync sessions (using RenderingControl).
    /// Updated BEFORE GENA operations to close TOCTOU race windows.
    sync_ips: DashSet<String>,
}

impl SubscriptionArbiter {
    /// Creates a new SubscriptionArbiter.
    pub fn new(gena: Arc<GenaSubscriptionManager>) -> Self {
        Self {
            gena,
            sync_ips: DashSet::new(),
        }
    }

    /// Returns whether a speaker IP is in an active sync session.
    ///
    /// Used by TopologyMonitor to decide whether to subscribe GroupRenderingControl.
    /// Reads from the `sync_ips` set (not GENA state) for consistency.
    #[must_use]
    pub fn is_in_sync_session(&self, ip: &str) -> bool {
        self.sync_ips.contains(ip)
    }

    /// Enters a sync session for the given speaker IPs.
    ///
    /// For each IP:
    /// 1. Marks as sync-active in `sync_ips` (before GENA ops)
    /// 2. Unsubscribes GroupRenderingControl
    /// 3. Subscribes RenderingControl
    /// 4. Unsubscribes GroupRenderingControl again (closes race window with TopologyMonitor)
    ///
    /// Called by StreamCoordinator when a slave joins a coordinator.
    pub async fn enter_sync_session(&self, ips: &[String], callback_url: &str) {
        log::info!(
            "[SubscriptionArbiter] Entering sync session for {} speaker(s)",
            ips.len()
        );

        // Update sync_ips BEFORE GENA operations to close race windows.
        // Any concurrent ensure_group_rendering() call will see this immediately.
        for ip in ips {
            self.sync_ips.insert(ip.clone());
        }
        self.subscribe_rendering(ips, callback_url).await;
    }

    /// Moves each of `ips`, already marked as in a sync session, from
    /// GroupRenderingControl to RenderingControl.
    async fn subscribe_rendering(&self, ips: &[String], callback_url: &str) {
        // Parallelize per-IP GENA operations (per-IP sequence is preserved within each future)
        let futures: Vec<_> = ips
            .iter()
            .map(|ip| async move {
                // Unsubscribe from GRC to avoid dual subscriptions
                self.gena
                    .unsubscribe_by_ip_and_service(ip, SonosService::GroupRenderingControl)
                    .await;

                // Subscribe to RC for per-speaker volume/mute events
                if let Err(e) = self
                    .gena
                    .subscribe(
                        ip.clone(),
                        SonosService::RenderingControl,
                        callback_url.to_string(),
                    )
                    .await
                {
                    log::warn!(
                        "[SubscriptionArbiter] Failed to subscribe RenderingControl for {}: {}",
                        ip,
                        e
                    );
                    // Continue - degraded experience but functional
                } else {
                    log::info!(
                        "[SubscriptionArbiter] Subscribed to RenderingControl for {} (sync session)",
                        ip
                    );

                    // It left the session while this was on its way.
                    if !self.sync_ips.contains(ip) {
                        self.gena
                            .unsubscribe_by_ip_and_service(ip, SonosService::RenderingControl)
                            .await;
                        return;
                    }

                    // Unsubscribe from GRC again to close race window.
                    // TopologyMonitor may have re-subscribed between our initial
                    // unsubscribe and the RC subscribe completing.
                    self.gena
                        .unsubscribe_by_ip_and_service(ip, SonosService::GroupRenderingControl)
                        .await;
                }
            })
            .collect();

        futures::future::join_all(futures).await;
    }

    /// Subscribes GroupRenderingControl on `ip`, then drops it again if the
    /// speaker entered a sync session while it was on its way.
    ///
    /// The session's own GroupRenderingControl unsubscribes cannot see a
    /// subscription that has not been made yet. Either `sync_ips` already
    /// holds `ip` here, or the session marked it after this subscription was
    /// recorded and its unsubscribes find it.
    ///
    /// Returns whether the subscription was kept.
    async fn subscribe_group_rendering(&self, ip: &str, callback_url: &str) -> GenaResult<bool> {
        self.gena
            .subscribe(
                ip.to_string(),
                SonosService::GroupRenderingControl,
                callback_url.to_string(),
            )
            .await?;
        if self.sync_ips.contains(ip) {
            log::debug!(
                "[SubscriptionArbiter] {} entered a sync session; dropping GroupRenderingControl",
                ip
            );
            self.gena
                .unsubscribe_by_ip_and_service(ip, SonosService::GroupRenderingControl)
                .await;
            return Ok(false);
        }
        Ok(true)
    }

    /// Subscribes RenderingControl again for each speaker in a sync session
    /// that has lost it, or that it could not be made for.
    ///
    /// Called by TopologyMonitor during subscription sync.
    pub async fn ensure_sync_sessions(&self, callback_url: &str) {
        let lacking: Vec<String> = self
            .sync_ips
            .iter()
            .map(|ip| ip.clone())
            .filter(|ip| !self.gena.is_subscribed(ip, SonosService::RenderingControl))
            .collect();
        if !lacking.is_empty() {
            self.subscribe_rendering(&lacking, callback_url).await;
        }
    }

    /// Leaves a sync session for a single speaker IP.
    ///
    /// Unsubscribes RenderingControl and immediately restores GroupRenderingControl.
    /// This eliminates the gap where neither event source is active (previously waited
    /// for TopologyMonitor's next cycle).
    ///
    /// Called by StreamCoordinator when a speaker leaves a sync group.
    pub async fn leave_sync_session(&self, ip: &str, callback_url: &str) {
        self.sync_ips.remove(ip);

        // Unsubscribe from RenderingControl
        self.gena
            .unsubscribe_by_ip_and_service(ip, SonosService::RenderingControl)
            .await;

        // Immediately restore GroupRenderingControl (speaker becomes its own coordinator
        // after leaving the sync group). This eliminates the gap where neither RC nor GRC
        // is active that existed when waiting for TopologyMonitor's next cycle.
        match self.subscribe_group_rendering(ip, callback_url).await {
            Ok(true) => log::info!(
                "[SubscriptionArbiter] Restored GroupRenderingControl for {} (left sync session)",
                ip
            ),
            Ok(false) => {}
            Err(e) => log::warn!(
                "[SubscriptionArbiter] Failed to restore GroupRenderingControl for {}: {}",
                ip,
                e
            ),
        }
    }

    /// Forgets a speaker that has stopped answering: it leaves any sync
    /// session, and every GENA subscription on it is dropped here without a
    /// word to it, since asking would only wait out a connect timeout.
    /// Nothing is restored; the topology monitor subscribes to it again once
    /// it is back.
    pub fn forget(&self, ip: &str) {
        self.sync_ips.remove(ip);
        self.gena.forget_by_ip(ip);
    }

    /// Ensures GroupRenderingControl is subscribed for a coordinator IP.
    ///
    /// Skips subscription if the speaker is in a sync session (RC is active).
    /// Proactively cleans up stale GRC subscriptions for sync-active speakers.
    ///
    /// Called by TopologyMonitor during subscription sync.
    pub async fn ensure_group_rendering(&self, ip: &str, callback_url: &str) {
        if self.sync_ips.contains(ip) {
            // Proactively clean up any stale GRC subscription
            self.gena
                .unsubscribe_by_ip_and_service(ip, SonosService::GroupRenderingControl)
                .await;
            log::debug!(
                "[SubscriptionArbiter] Skipping GroupRenderingControl for {} (sync session active)",
                ip
            );
            return;
        }

        if !self
            .gena
            .is_subscribed(ip, SonosService::GroupRenderingControl)
        {
            match self.subscribe_group_rendering(ip, callback_url).await {
                Ok(false) => {}
                Ok(true) => {
                    log::info!(
                        "[SubscriptionArbiter] Subscribed to GroupRenderingControl on {}",
                        ip
                    );
                }
                Err(e) => {
                    log::error!(
                        "[SubscriptionArbiter] Failed to subscribe to GroupRenderingControl on {}: {}",
                        ip,
                        e
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a test arbiter with a real (but unused) GenaSubscriptionManager.
    ///
    /// Uses a 1ms timeout so GENA subscribe attempts against nonexistent
    /// speakers fail immediately instead of blocking on TCP SYN retries (~30s).
    fn create_test_arbiter() -> SubscriptionArbiter {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(1))
            .build()
            .unwrap();
        let (gena_manager, _rx) = GenaSubscriptionManager::new(client);
        SubscriptionArbiter::new(Arc::new(gena_manager))
    }

    #[test]
    fn is_in_sync_session_returns_false_for_unknown() {
        let arbiter = create_test_arbiter();
        assert!(!arbiter.is_in_sync_session("192.168.1.100"));
    }

    #[tokio::test]
    async fn enter_marks_ips_as_sync() {
        let arbiter = create_test_arbiter();
        let ips = vec!["192.168.1.100".to_string(), "192.168.1.101".to_string()];

        // enter_sync_session will fail the actual GENA subscribe (no real speaker),
        // but sync_ips should still be updated
        arbiter
            .enter_sync_session(&ips, "http://localhost:1400/notify")
            .await;

        assert!(arbiter.is_in_sync_session("192.168.1.100"));
        assert!(arbiter.is_in_sync_session("192.168.1.101"));
        assert!(!arbiter.is_in_sync_session("192.168.1.102"));
    }

    #[tokio::test]
    async fn leave_removes_ip_from_sync() {
        let arbiter = create_test_arbiter();
        let ips = vec!["192.168.1.100".to_string()];
        arbiter
            .enter_sync_session(&ips, "http://localhost:1400/notify")
            .await;

        assert!(arbiter.is_in_sync_session("192.168.1.100"));

        arbiter
            .leave_sync_session("192.168.1.100", "http://localhost:1400/notify")
            .await;

        assert!(!arbiter.is_in_sync_session("192.168.1.100"));
    }

    #[tokio::test]
    async fn ensure_skips_when_sync_active() {
        let arbiter = create_test_arbiter();
        let ips = vec!["192.168.1.100".to_string()];
        arbiter
            .enter_sync_session(&ips, "http://localhost:1400/notify")
            .await;

        // ensure_group_rendering should skip because the IP is in sync
        // (no assertion on GRC state since we can't reach a real speaker,
        // but we verify it doesn't panic and sync state is preserved)
        arbiter
            .ensure_group_rendering("192.168.1.100", "http://localhost:1400/notify")
            .await;

        assert!(arbiter.is_in_sync_session("192.168.1.100"));
    }

    const ROOM: &str = "127.0.0.1";
    const CALLBACK: &str = "http://127.0.0.1:1/notify";

    /// A speaker that grants every subscription, but holds a
    /// GroupRenderingControl SUBSCRIBE back until the test lets it through.
    struct SlowGroupRendering {
        port: u16,
        /// Signalled when the held SUBSCRIBE arrives.
        arrived: Arc<tokio::sync::Notify>,
        /// Lets the held SUBSCRIBE be answered.
        release: Arc<tokio::sync::Notify>,
    }

    impl SlowGroupRendering {
        async fn start() -> Self {
            use axum::http::StatusCode;
            use axum::response::IntoResponse;

            let listener = tokio::net::TcpListener::bind((ROOM, 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let arrived = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            let sids = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let (held_arrived, held_release) = (Arc::clone(&arrived), Arc::clone(&release));
            let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
                let (arrived, release, sids) = (
                    Arc::clone(&held_arrived),
                    Arc::clone(&held_release),
                    Arc::clone(&sids),
                );
                async move {
                    if request.method().as_str() != "SUBSCRIBE" {
                        return StatusCode::OK.into_response();
                    }
                    let path = request.uri().path();
                    if path == SonosService::GroupRenderingControl.event_path() {
                        arrived.notify_one();
                        release.notified().await;
                    }
                    let sid = sids.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    (
                        [
                            ("SID", format!("uuid:{sid}")),
                            ("TIMEOUT", "Second-3600".into()),
                        ],
                        StatusCode::OK,
                    )
                        .into_response()
                }
            });
            tokio::spawn(async move { axum::serve(listener, app).await });
            Self {
                port,
                arrived,
                release,
            }
        }

        fn arbiter(&self) -> SubscriptionArbiter {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .build()
                .unwrap();
            let (gena, _rx) = GenaSubscriptionManager::with_speaker_port(client, self.port);
            SubscriptionArbiter::new(Arc::new(gena))
        }

        /// Joins `arbiter`'s room to a cast while its GroupRenderingControl
        /// SUBSCRIBE is on its way, then lets that SUBSCRIBE be answered.
        async fn join_while_subscribing(&self, arbiter: &SubscriptionArbiter) {
            self.arrived.notified().await;
            arbiter
                .enter_sync_session(&[ROOM.to_string()], CALLBACK)
                .await;
            self.release.notify_one();
        }
    }

    /// Asserts the room is left with its sync session's volume source alone.
    fn assert_only_rendering_control(arbiter: &SubscriptionArbiter) {
        assert!(arbiter
            .gena
            .is_subscribed(ROOM, SonosService::RenderingControl));
        assert!(
            !arbiter
                .gena
                .is_subscribed(ROOM, SonosService::GroupRenderingControl),
            "GroupRenderingControl stands beside RenderingControl"
        );
    }

    #[tokio::test]
    async fn a_room_that_rejoins_as_it_leaves_keeps_one_volume_source() {
        let speaker = SlowGroupRendering::start().await;
        let arbiter = speaker.arbiter();

        tokio::join!(
            arbiter.leave_sync_session(ROOM, CALLBACK),
            speaker.join_while_subscribing(&arbiter),
        );

        assert_only_rendering_control(&arbiter);
    }

    #[tokio::test]
    async fn a_room_that_joins_as_topology_subscribes_it_keeps_one_volume_source() {
        let speaker = SlowGroupRendering::start().await;
        let arbiter = speaker.arbiter();

        tokio::join!(
            arbiter.ensure_group_rendering(ROOM, CALLBACK),
            speaker.join_while_subscribing(&arbiter),
        );

        assert_only_rendering_control(&arbiter);
    }
}
