//! Notices a speaker that is told to play a stream and never comes for it.
//!
//! A speaker fetches the stream from the companion, so a firewall or VPN that
//! blocks incoming connections stops the cast although every command to the
//! speaker succeeds. Measured on a Play:1 given an address it could not
//! reach: Play is answered with success every time, and the speaker gives up
//! by going to STOPPED, after about 3 s when the connection is refused and 8
//! to 10 s when it is dropped. The same firewall blocks its GENA events, so
//! nobody hears of that stop, and the speaker is asked instead.
//!
//! A request counts as soon as it arrives, not once audio is served: a PCM
//! connection is held until the first audio. Only the cast's leader is
//! watched, as the rooms that follow it never fetch.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::continuation::HandoffKey;
use super::cut_off::ask;
use super::StreamCoordinator;
use crate::events::SpeakerRemovalReason;
use crate::services::sync_group_manager::LeaderTold;
use crate::sonos::types::TransportState;

/// How often a speaker that has not requested the stream is looked at.
const CHECK_EVERY: Duration = Duration::from_millis(500);

/// How long after Play a STOPPED speaker is not yet taken to have given up:
/// one can report it for up to half a second as a cast that works starts.
const STOPPED_COUNTS_AFTER: Duration = Duration::from_secs(2);

/// How long after Play a speaker still trying is taken to have failed: past
/// the 10 s in which a speaker gives up by itself.
const GIVE_UP_AFTER: Duration = Duration::from_secs(15);

impl StreamCoordinator {
    /// Spawns the task that watches each speaker told to lead a cast (see
    /// [`SyncGroupManager::note_leader_told`]) for its first request of the
    /// stream, and ends the cast as [`SpeakerRemovalReason::NeverFetched`] if
    /// none comes. Runs on the control runtime, until the coordinator goes.
    ///
    /// [`SyncGroupManager::note_leader_told`]: crate::services::sync_group_manager::SyncGroupManager::note_leader_told
    pub fn spawn_first_fetch_watch(self: &Arc<Self>) {
        let Some(mut told) = self.sync_group.take_leaders_told() else {
            return;
        };
        let coordinator = Arc::downgrade(self);
        self.spawn_control(async move {
            while let Some(told) = told.recv().await {
                let Some(coordinator) = coordinator.upgrade() else {
                    return;
                };
                tokio::spawn(async move {
                    if coordinator.gave_up_unfetched(&told).await {
                        let (stream_id, ip) = (&told.stream_id, &told.speaker_ip);
                        coordinator.report_never_fetched(stream_id, ip);
                        coordinator
                            .sync_group
                            .end_cast(stream_id, ip, SpeakerRemovalReason::NeverFetched)
                            .await;
                    }
                });
            }
        });
    }

    /// Waits until the speaker requests the stream, leaves the cast or does
    /// something else (`false`), or gives up without a request (`true`).
    pub(crate) async fn gave_up_unfetched(&self, told: &LeaderTold) -> bool {
        let key = HandoffKey {
            stream_id: told.stream_id.clone(),
            speaker_ip: told.speaker_ip.clone(),
        };
        let waiting = || {
            self.leads_cast(&key) && self.never_fetched(&key.stream_id, &key.speaker_ip, told.since)
        };
        let began = tokio::time::Instant::now();
        tokio::time::sleep(STOPPED_COUNTS_AFTER).await;
        while waiting() {
            // An AAC or MP3 cast paused meanwhile reports STOPPED, as radio does.
            let state = ask(self.sonos.get_transport_info(&key.speaker_ip))
                .await
                .map(|state| state.map(|state| self.cast_reads(&key.speaker_ip, state, None)));
            let out_of_time = began.elapsed() >= GIVE_UP_AFTER;
            // A stop of ours says nothing of the speaker. It may leave this
            // one leading, as when another room is taken out.
            if self.sessions.is_releasing(&key.speaker_ip) {
                tokio::time::sleep(CHECK_EVERY).await;
                continue;
            }
            match state {
                Some(Ok(TransportState::Stopped)) => return waiting(),
                Some(Ok(TransportState::Transitioning)) if out_of_time => return waiting(),
                // Without a request it is not playing this stream: someone
                // gave it another source, or paused it.
                Some(Ok(TransportState::Playing | TransportState::Paused)) => return false,
                // One that cannot be asked is not known to have given up.
                _ if out_of_time => return false,
                _ => tokio::time::sleep(CHECK_EVERY).await,
            }
        }
        false
    }

    /// Whether the live stream `stream_id` has had no request since `since`
    /// that could be from the speaker at `speaker_ip`.
    pub(super) fn never_fetched(&self, stream_id: &str, speaker_ip: &str, since: Instant) -> bool {
        let Ok(ip) = speaker_ip.parse::<IpAddr>() else {
            return false;
        };
        self.get_stream(stream_id)
            .is_some_and(|stream| !stream.may_have_been_requested(ip, since))
    }

    /// Logs what the speaker could not reach, for whoever runs the companion.
    pub(super) fn report_never_fetched(&self, stream_id: &str, speaker_ip: &str) {
        log::warn!(
            "[Stream] Speaker {speaker_ip} never requested stream {stream_id}. It must be able to \
             reach this computer at {} port {} (TCP); a firewall or VPN here is the usual cause",
            self.network.get_local_ip(),
            self.network.get_port()
        );
    }
}
