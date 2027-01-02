//! Watches a cast's new leader until it requests the stream: nothing else
//! polls it before then.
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
//!
//! A leader can also lose power before it asks, most likely one the household
//! has just had take the lead. One that cannot be reached is checked at once
//! as a leader that fails its polls is (see [`super::leader_loss`]). If nobody
//! else can be reached either, for [`GIVE_UP_AFTER`], the cast ends.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::continuation::HandoffKey;
use super::cut_off::ask;
use super::leader_loss::NotLost;
use super::StreamCoordinator;
use crate::events::SpeakerRemovalReason;
use crate::services::sync_group_manager::NewLeader;
use crate::sonos::types::TransportState;

/// How often a speaker that has not requested the stream is looked at.
const CHECK_EVERY: Duration = Duration::from_millis(500);

/// How long after Play a STOPPED speaker is not yet taken to have given up:
/// one can report it for up to half a second as a cast that works starts.
const STOPPED_COUNTS_AFTER: Duration = Duration::from_secs(2);

/// How long after Play a speaker still trying is taken to have failed: past
/// the 10 s in which a speaker gives up by itself.
const GIVE_UP_AFTER: Duration = Duration::from_secs(15);

/// Why a speaker that leads a cast is no longer waited for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GaveUp {
    /// It was told to play, and stopped trying, or tries in vain: why its cast
    /// ends.
    NeverFetched(SpeakerRemovalReason),
    /// Neither it nor any other speaker could be reached for
    /// [`GIVE_UP_AFTER`].
    OutOfReach,
}

impl NewLeader {
    fn key(&self) -> HandoffKey {
        HandoffKey {
            stream_id: self.stream_id.clone(),
            speaker_ip: self.speaker_ip.clone(),
        }
    }
}

impl StreamCoordinator {
    /// Spawns the task that watches each speaker that comes to lead a cast
    /// (see `NewLeader`) for its first request of the stream. If none comes,
    /// though the speaker can be reached, the cast ends for the reason noted
    /// with the speaker. Runs on the control runtime, until the coordinator
    /// goes.
    pub fn spawn_first_fetch_watch(self: &Arc<Self>) {
        let Some(mut leaders) = self.sync_group.take_new_leaders() else {
            return;
        };
        let coordinator = Arc::downgrade(self);
        self.spawn_control(async move {
            while let Some(leader) = leaders.recv().await {
                let Some(coordinator) = coordinator.upgrade() else {
                    return;
                };
                tokio::spawn(async move {
                    // As it is now: one read while the network is down is empty.
                    let household = coordinator.household();
                    let (stream_id, ip) = (&leader.stream_id, &leader.speaker_ip);
                    match coordinator.gave_up_unfetched(&leader, &household).await {
                        Some(GaveUp::NeverFetched(why)) => {
                            if why == SpeakerRemovalReason::NeverFetched {
                                coordinator.report_never_fetched(stream_id, ip);
                            } else {
                                log::warn!(
                                    "[Stream] Speaker {ip} did not request stream {stream_id} \
                                     again; ending the cast ({why:?})"
                                );
                            }
                            coordinator.sync_group.end_cast(stream_id, ip, why).await;
                            coordinator.forget_legacy_if_ended(stream_id);
                        }
                        Some(GaveUp::OutOfReach) => {
                            coordinator
                                .end_out_of_reach(stream_id, ip, &household)
                                .await;
                        }
                        None => {}
                    }
                });
            }
        });
    }

    /// Waits until the speaker requests the stream, leaves the cast or does
    /// something else (`None`), or there is no more waiting for it. One that
    /// cannot be reached is checked meanwhile, and leaves the cast if lost
    /// (see [`Self::check_leader`]), with the others to ask from `household`.
    pub(crate) async fn gave_up_unfetched(
        &self,
        leader: &NewLeader,
        household: &[String],
    ) -> Option<GaveUp> {
        let key = leader.key();
        let waiting = || {
            self.leads_cast(&key)
                && self.never_fetched(&key.stream_id, &key.speaker_ip, leader.since)
        };
        // One the household had take the lead was asked for nothing.
        let never_fetched = || leader.told.filter(|_| waiting()).map(GaveUp::NeverFetched);
        // Why it did not answer when last asked (`None`: it did), and since when
        // that has been so.
        let (mut missed, mut since) = (None, tokio::time::Instant::now());
        // Only time in which it answers is time to connect. It is added up, so
        // that one answering now and then is not waited for without end.
        let (mut connecting, mut last) = (Duration::ZERO, since);
        tokio::time::sleep(STOPPED_COUNTS_AFTER).await;
        while waiting() {
            let asked = tokio::time::Instant::now();
            let state = ask(self.sonos.get_transport_info(&key.speaker_ip)).await;
            // A stop of ours says nothing of the speaker. It may leave this
            // one leading, as when another room is taken out.
            let stopping = self.sessions.is_releasing(&key.speaker_ip);
            let why = match state {
                None if !stopping => {
                    let (stream_id, ip) = (&key.stream_id, &key.speaker_ip);
                    let checked = self.check_leader_among(stream_id, ip, household).await;
                    checked.err()
                }
                _ => None,
            };
            if missed.is_none() {
                connecting += asked - last;
            }
            last = asked;
            if why != missed {
                (missed, since) = (why, asked);
            }
            let state = state.filter(|_| !stopping).and_then(Result::ok);
            // An AAC or MP3 cast paused meanwhile reports STOPPED, as radio does.
            match state.map(|state| self.cast_reads(&key.speaker_ip, state, None)) {
                Some(TransportState::Stopped) => return never_fetched(),
                Some(TransportState::Transitioning) if connecting >= GIVE_UP_AFTER => {
                    return never_fetched();
                }
                // Without a request it is not playing this stream: someone
                // gave it another source, or paused it.
                Some(TransportState::Playing | TransportState::Paused) => return None,
                _ if stopping || asked - since < GIVE_UP_AFTER => {}
                _ if missed == Some(NotLost::OutOfReach) => {
                    return waiting().then_some(GaveUp::OutOfReach);
                }
                // One that is only slow to answer is not known to have given up.
                _ => return None,
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
        None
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
