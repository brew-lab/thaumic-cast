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
//!
//! A household off UPnP (on port 1443, or with no route) has no GENA: the
//! arbiter still keeps `sync_ips`, which says which volume source counts for
//! each speaker, and makes no subscription.

use std::sync::Arc;

use dashmap::DashSet;
use tokio::sync::mpsc;

use super::gena::{GenaResult, GenaSubscriptionManager, SonosEvent};
use super::routed::HouseholdRoute;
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
    /// How the household is controlled; off UPnP there is no GENA.
    route: Arc<HouseholdRoute>,
    /// Each speaker that left a sync session on port 1443, for
    /// [`Self::take_left`].
    left: mpsc::UnboundedSender<String>,
    left_rx: parking_lot::Mutex<Option<mpsc::UnboundedReceiver<String>>>,
}

impl SubscriptionArbiter {
    /// Creates a new SubscriptionArbiter for a household on UPnP.
    pub fn new(gena: Arc<GenaSubscriptionManager>) -> Self {
        Self::with_route(gena, Arc::default())
    }

    /// Creates a SubscriptionArbiter that follows the household's `route`.
    pub fn with_route(gena: Arc<GenaSubscriptionManager>, route: Arc<HouseholdRoute>) -> Self {
        let (left, left_rx) = mpsc::unbounded_channel();
        Self {
            gena,
            sync_ips: DashSet::new(),
            route,
            left,
            left_rx: parking_lot::Mutex::new(Some(left_rx)),
        }
    }

    /// Takes the speakers that leave a sync session on port 1443, whose
    /// group's level is to be read: no subscription is made that would bring
    /// it, as GroupRenderingControl's does on UPnP. `None` once taken.
    pub(crate) fn take_left(&self) -> Option<mpsc::UnboundedReceiver<String>> {
        self.left_rx.lock().take()
    }

    /// The household's route.
    #[must_use]
    pub fn route(&self) -> &Arc<HouseholdRoute> {
        &self.route
    }

    /// Hands on a state the companion read itself as if its speaker had
    /// reported it (see [`GenaSubscriptionManager::report`]).
    pub(crate) fn report(&self, event: SonosEvent) {
        self.gena.report(event);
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
        if !self.route.has_gena() {
            return;
        }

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
    /// subscription that has not been made yet. Either `sync_ips` holds `ip`
    /// once the reply is in, or the session marked it after this
    /// subscription was recorded and its unsubscribes find it.
    ///
    /// Returns whether the subscription was kept. A speaker already in a
    /// sync session is not subscribed at all.
    async fn subscribe_group_rendering(&self, ip: &str, callback_url: &str) -> GenaResult<bool> {
        if self.sync_ips.contains(ip) {
            return Ok(false);
        }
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
        let was_in = self.sync_ips.remove(ip).is_some();
        if !self.route.has_gena() {
            if was_in {
                // Fails only when nothing listens any more.
                let _ = self.left.send(ip.to_string());
            }
            return;
        }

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
        if !self.route.has_gena() {
            return;
        }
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

    const CALLBACK: &str = "http://127.0.0.1:1/notify";

    /// One fake room that holds its GroupRenderingControl SUBSCRIBE back
    /// until released, an arbiter subscribing on it, and the room's address.
    async fn slow_group_rendering_room() -> (
        Arc<crate::testing::fake_sonos::FakeSonosSystem>,
        SubscriptionArbiter,
        String,
    ) {
        let fake = crate::testing::fake_sonos::FakeSonosSystem::start(&["Kitchen"]).await;
        let room = fake.speaker_named("Kitchen").ip_string();
        fake.hold_subscribes(&room, SonosService::GroupRenderingControl);
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        let (gena, _rx) = GenaSubscriptionManager::with_speaker_port(client, fake.port());
        (fake, SubscriptionArbiter::new(Arc::new(gena)), room)
    }

    /// Joins `room` to a cast while its GroupRenderingControl SUBSCRIBE is
    /// on its way, then lets that SUBSCRIBE be answered.
    async fn join_while_subscribing(
        fake: &crate::testing::fake_sonos::FakeSonosSystem,
        arbiter: &SubscriptionArbiter,
        room: &str,
    ) {
        fake.wait_for_call(0, |call| {
            call.is(room, "SUBSCRIBE") && call.service == SonosService::GroupRenderingControl
        })
        .await;
        arbiter
            .enter_sync_session(&[room.to_string()], CALLBACK)
            .await;
        fake.release_subscribes();
    }

    /// Asserts `room` is left with its sync session's volume source alone,
    /// both as the arbiter records it and as the speaker holds it.
    fn assert_only_rendering_control(
        fake: &crate::testing::fake_sonos::FakeSonosSystem,
        arbiter: &SubscriptionArbiter,
        room: &str,
    ) {
        assert!(arbiter
            .gena
            .is_subscribed(room, SonosService::RenderingControl));
        assert!(
            !arbiter
                .gena
                .is_subscribed(room, SonosService::GroupRenderingControl),
            "GroupRenderingControl stands beside RenderingControl"
        );
        assert!(
            fake.subscription(room, SonosService::GroupRenderingControl)
                .is_none(),
            "the speaker still holds GroupRenderingControl"
        );
    }

    #[tokio::test]
    async fn a_room_that_rejoins_as_it_leaves_keeps_one_volume_source() {
        let (fake, arbiter, room) = slow_group_rendering_room().await;

        tokio::join!(
            arbiter.leave_sync_session(&room, CALLBACK),
            join_while_subscribing(&fake, &arbiter, &room),
        );

        assert_only_rendering_control(&fake, &arbiter, &room);
    }

    #[tokio::test]
    async fn a_room_that_joins_as_topology_subscribes_it_keeps_one_volume_source() {
        let (fake, arbiter, room) = slow_group_rendering_room().await;

        tokio::join!(
            arbiter.ensure_group_rendering(&room, CALLBACK),
            join_while_subscribing(&fake, &arbiter, &room),
        );

        assert_only_rendering_control(&fake, &arbiter, &room);
    }

    #[tokio::test]
    async fn over_port_1443_sync_sessions_are_kept_with_no_subscription() {
        // A listener stands in for the speaker: any GENA request reaches it.
        let speaker = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = speaker.local_addr().unwrap().port();
        let (gena, _rx) = GenaSubscriptionManager::with_speaker_port(
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_millis(200))
                .build()
                .unwrap(),
            port,
        );
        let arbiter = SubscriptionArbiter::with_route(Arc::new(gena), Arc::default());
        arbiter.route().set(crate::sonos::routed::Route::Lan);
        let ip = "127.0.0.1".to_string();
        let callback = "http://127.0.0.1:1/notify";

        arbiter
            .enter_sync_session(std::slice::from_ref(&ip), callback)
            .await;
        assert!(arbiter.is_in_sync_session(&ip));
        arbiter.ensure_group_rendering("127.0.0.1", callback).await;
        arbiter.leave_sync_session(&ip, callback).await;
        assert!(!arbiter.is_in_sync_session(&ip));

        let contacted =
            tokio::time::timeout(std::time::Duration::from_millis(300), speaker.accept()).await;
        assert!(contacted.is_err(), "the speaker was sent a GENA request");
    }
}
