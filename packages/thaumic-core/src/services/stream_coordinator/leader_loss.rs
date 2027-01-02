//! Acting on a cast whose leading speaker stops answering.
//!
//! The rooms of a cast to several rooms follow its leading speaker: only the
//! leader fetches the stream, and the others play what it plays. A leader
//! that is unplugged or loses power silences every room, and Sonos itself
//! goes on listing the others as following it, so nothing changes unless
//! the companion acts. A cast to one room whose speaker is lost plays
//! nowhere at all.
//!
//! The speaker monitor reports a leader at each failed position poll (see
//! [`LeaderLossSignal`]). It polls only one that has fetched the stream;
//! until then the first-fetch watch has it checked (see
//! [`super::first_fetch`]), and so does a Play that fails on it, as nothing
//! polls the leader of a paused cast once its connection has closed (see
//! [`StreamCoordinator::start_rooms`]). A failed poll alone proves little: the
//! companion's own network may be down. So the leader, the cast's other rooms
//! and, to make up [`WITNESSES`], other speakers of the household are asked
//! at once. The leader is lost only when it never took the connection while
//! another of them answered. Then, under the regroup lock (see
//! [`SyncGroupManager::hand_on_lost_cast`]), the rooms that did not answer
//! leave the cast, and the cast is handed on to one that did, as when the
//! user removes the leader, with [`SpeakerRemovalReason::SpeakerLost`].
//!
//! When no room of the cast answered (a cast to one room, or one whose
//! other rooms are lost too), the cast would end, which cannot be undone:
//! so they are all asked again [`CONFIRM_AFTER`] later, and the cast ends,
//! with the leader's last word `speaker_lost`, only if the leader is still
//! lost and no room answers then either.
//!
//! With speaker monitoring turned off (and no video sync) nothing polls a
//! leader that has fetched, and one lost from then on is acted on only once a
//! Play fails on it.
//!
//! [`SyncGroupManager::hand_on_lost_cast`]: crate::services::sync_group_manager::SyncGroupManager::hand_on_lost_cast
//! [`SpeakerRemovalReason::SpeakerLost`]: crate::events::SpeakerRemovalReason::SpeakerLost

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::error::SoapResult;
use crate::events::SpeakerRemovalReason;
use crate::services::playback_session_store::GroupRole;
use crate::services::speaker_monitor::monitor::LeaderLossSignal;
use crate::services::sync_group_manager::PlayAsked;
use crate::services::SpeakerMonitor;
use crate::sonos::retry::abandoned_with_this;

use super::StreamCoordinator;

/// How many speakers are asked alongside a leader that may be lost, to
/// tell a lost leader from a companion off its network: the cast's other
/// rooms, then other speakers of the household. A cast with more rooms
/// than this asks them all, and no others.
const WITNESSES: usize = 3;

/// How long after finding a leader lost, with no room of its cast to take
/// the cast on, everyone is asked again before the cast is ended: a
/// speaker off its Wi-Fi for a few seconds is not ended for it.
const CONFIRM_AFTER: Duration = Duration::from_secs(3);

/// Why a leader that was checked is not taken for lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotLost {
    /// It took the connection, or it leads no cast that is handed on.
    Reached,
    /// It did not, and nobody asked with it answered either.
    OutOfReach,
}

impl StreamCoordinator {
    /// Spawns the task that checks each speaker `signals` reports (see
    /// [`LeaderLossSignal`]) and acts on its cast if it is a lost leader.
    /// The rooms that leave the cast stop being polled by `monitor`, as
    /// rooms a client removes do.
    ///
    /// Runs on the control runtime (see [`Self::set_control_runtime`]).
    /// A report for a speaker still being checked is dropped; the monitor
    /// reports it again at its next failed poll. The task ends when every
    /// sender is gone.
    pub fn spawn_leader_watch(
        self: &Arc<Self>,
        mut signals: mpsc::Receiver<LeaderLossSignal>,
        monitor: Arc<SpeakerMonitor>,
    ) {
        let runtime = self
            .control_runtime
            .clone()
            .unwrap_or_else(tokio::runtime::Handle::current);
        let coordinator = Arc::clone(self);
        runtime.spawn(async move {
            let mut checks = JoinSet::new();
            let mut checking: HashMap<tokio::task::Id, LeaderLossSignal> = HashMap::new();
            loop {
                tokio::select! {
                    signal = signals.recv() => {
                        let Some(signal) = signal else { break };
                        if checking.values().any(|key| *key == signal) {
                            continue;
                        }
                        let coordinator = Arc::clone(&coordinator);
                        let monitor = Arc::clone(&monitor);
                        let (stream_id, ip) = signal.clone();
                        let check = checks.spawn(async move {
                            let ended = coordinator.check_leader(&stream_id, &ip.to_string()).await;
                            for ip in ended.unwrap_or_default() {
                                monitor.stop_speaker(&stream_id, &ip).await;
                            }
                        });
                        checking.insert(check.id(), signal);
                    }
                    Some(done) = checks.join_next_with_id() => {
                        let id = match done {
                            Ok((id, ())) => id,
                            Err(e) => e.id(),
                        };
                        checking.remove(&id);
                    }
                }
            }
            // A hand-on under way is finished, not torn apart.
            checks.detach_all();
        });
    }

    /// Checks the speaker at `leader_ip`, reported as failing its polls for
    /// `stream_id`, and if it leads the cast and is lost (see
    /// [`leader_lost`]), hands the cast on to a room of it that answered, or
    /// ends it when none did (or it has none) and none does when asked again
    /// [`CONFIRM_AFTER`] later.
    ///
    /// # Returns
    /// The speakers whose sessions ended, if it was lost.
    pub(super) async fn check_leader(
        &self,
        stream_id: &str,
        leader_ip: &str,
    ) -> Result<Vec<String>, NotLost> {
        self.check_leader_among(stream_id, leader_ip, &self.household())
            .await
    }

    /// [`Self::check_leader`], with the others to ask taken from `household`:
    /// as read while the network is down it can be empty.
    pub(super) async fn check_leader_among(
        &self,
        stream_id: &str,
        leader_ip: &str,
        household: &[String],
    ) -> Result<Vec<String>, NotLost> {
        let rooms = self
            .leader_followers(stream_id, leader_ip)
            .ok_or(NotLost::Reached)?;
        let witnesses = pick_witnesses(leader_ip, &rooms, household);
        let mut lost_rooms = self.lost_rooms(leader_ip, &rooms, &witnesses).await?;
        let may_have_left = self.sync_group.may_have_left(stream_id, leader_ip);
        if rooms
            .iter()
            .all(|ip| lost_rooms.contains(ip) || Some(ip) == may_have_left.as_ref())
        {
            tokio::time::sleep(CONFIRM_AFTER).await;
            lost_rooms = self.lost_rooms(leader_ip, &rooms, &witnesses).await?;
        }
        log::info!(
            "[StreamCoordinator] leader {leader_ip} of cast {stream_id} lost; \
             {} of its {} other rooms answered",
            rooms.len() - lost_rooms.len(),
            rooms.len()
        );
        let ended = self
            .sync_group
            .hand_on_lost_cast(
                stream_id,
                leader_ip,
                &lost_rooms,
                SpeakerRemovalReason::SpeakerLost,
            )
            .await;
        Ok(ended)
    }

    /// Has the leader of `stream_id` at `leader_ip` checked, as it failed a Play
    /// (`asked`): see [`Self::check_leader`]. On a task of its own, as it takes
    /// longer than a client should wait to stop a cast or set a level; a Stop
    /// still keeps the cast from being given to another room.
    pub(super) fn check_leader_that_failed(
        self: &Arc<Self>,
        stream_id: &str,
        leader_ip: &str,
        asked: PlayAsked,
    ) {
        let coordinator = Arc::clone(self);
        let (stream_id, leader_ip) = (stream_id.to_string(), leader_ip.to_string());
        self.spawn_control(abandoned_with_this(async move {
            let _asked = asked;
            // One that answers, or that nobody can reach, is left as it is.
            let _ = coordinator.check_leader(&stream_id, &leader_ip).await;
        }));
    }

    /// Ends the cast of a leader that stayed [`NotLost::OutOfReach`] when asked
    /// with `household`, sending nobody anything. With nobody to ask, a lost
    /// speaker cannot be told from a lost network.
    pub(super) async fn end_out_of_reach(
        &self,
        stream_id: &str,
        leader_ip: &str,
        household: &[String],
    ) {
        let Some(rooms) = self.leader_followers(stream_id, leader_ip) else {
            return;
        };
        let reason = if pick_witnesses(leader_ip, &rooms, household).is_empty() {
            SpeakerRemovalReason::SpeakerLost
        } else {
            SpeakerRemovalReason::NetworkLost
        };
        log::warn!(
            "[StreamCoordinator] leader {leader_ip} of cast {stream_id} never requested the \
             stream, and nobody answers; ending the cast ({reason:?})"
        );
        self.sync_group
            .hand_on_lost_cast(stream_id, leader_ip, &rooms, reason)
            .await;
    }

    /// Asks `leader_ip` and the `witnesses` (its cast's `rooms` first) at
    /// once. When the leader is lost (see [`leader_lost`]), the rooms that
    /// did not answer.
    async fn lost_rooms(
        &self,
        leader_ip: &str,
        rooms: &[String],
        witnesses: &[String],
    ) -> Result<Vec<String>, NotLost> {
        let (leader, answers) = tokio::join!(
            self.sonos.probe(leader_ip),
            futures::future::join_all(witnesses.iter().map(|ip| self.sonos.probe(ip))),
        );
        if let Err(why) = leader_lost(&leader, &answers) {
            log::debug!(
                "[StreamCoordinator] {leader_ip} is failing its polls, but is not lost \
                 (leader: {:?}; {} of {} others answered)",
                leader.as_ref().err().map(ToString::to_string),
                answers.iter().filter(|a| a.is_ok()).count(),
                answers.len()
            );
            return Err(why);
        }
        Ok(rooms
            .iter()
            .zip(&answers)
            .filter(|(_, answer)| answer.is_err())
            .map(|(ip, _)| ip.clone())
            .collect())
    }

    /// The other rooms of `stream_id` that follow `leader_ip`, when it leads
    /// the cast's group: none for a cast to one room. `None` for a cast by
    /// an older client, which names a speaker for its whole Sonos group and
    /// has no row for a room the cast could be handed to.
    fn leader_followers(&self, stream_id: &str, leader_ip: &str) -> Option<Vec<String>> {
        if self.get_stream(stream_id).is_none() || self.legacy_extras.lock().contains_key(stream_id)
        {
            return None;
        }
        self.sessions
            .get(stream_id, leader_ip)
            .filter(|session| session.role == GroupRole::Coordinator)?;
        Some(
            self.sessions
                .get_slaves_for_coordinator(stream_id, leader_ip)
                .into_iter()
                .map(|(key, _)| key.speaker_ip)
                .collect(),
        )
    }

    /// The speakers of the household, in its order.
    pub(super) fn household(&self) -> Vec<String> {
        let groups = self.sonos_state.groups.read();
        groups
            .iter()
            .flat_map(|g| &g.members)
            .map(|m| m.ip.clone())
            .collect()
    }
}

/// The speakers to ask alongside `leader_ip`: `rooms` first, then the
/// other speakers of `household`, in its order, up to [`WITNESSES`] in all.
pub(super) fn pick_witnesses(
    leader_ip: &str,
    rooms: &[String],
    household: &[String],
) -> Vec<String> {
    let mut witnesses = rooms.to_vec();
    for ip in household {
        if witnesses.len() >= WITNESSES {
            break;
        }
        if ip != leader_ip && !witnesses.contains(ip) {
            witnesses.push(ip.clone());
        }
    }
    witnesses
}

/// `Ok` if a leader is lost, by its answer and the witnesses' answers to
/// one request each, sent together: it never took the connection, and at
/// least one witness answered, so the companion's own network is up.
/// A leader that took the connection but did not answer in time may only
/// be slow, and is not lost.
fn leader_lost(leader: &SoapResult<()>, witnesses: &[SoapResult<()>]) -> Result<(), NotLost> {
    if !leader.as_ref().is_err_and(|e| e.never_connected()) {
        return Err(NotLost::Reached);
    }
    if !witnesses.iter().any(Result::is_ok) {
        return Err(NotLost::OutOfReach);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use parking_lot::Mutex;
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::context::NetworkContext;
    use crate::events::{
        EventEmitter, LatencyEvent, NetworkEvent, SonosEvent, SpeakerRemovalReason, StreamEvent,
        TopologyEvent,
    };
    use crate::services::playback_session_store::PlaybackSession;
    use crate::services::regroup::OldGroup;
    use crate::services::stream_coordinator::first_fetch::GaveUp;
    use crate::services::stream_coordinator::RoomsRequest;
    use crate::services::sync_group_manager::NewLeader;
    use crate::sonos::gena::GenaSubscriptionManager;
    use crate::sonos::retry::run_abandonable;
    use crate::sonos::routed::Route;
    use crate::sonos::services::SonosService;
    use crate::sonos::soap::SoapError;
    use crate::sonos::subscription_arbiter::SubscriptionArbiter;
    use crate::sonos::traits::{NextItem, SonosPlayback};
    use crate::sonos::types::{PositionInfo, TransportState, ZoneGroup, ZoneGroupMember};
    use crate::state::SonosState;
    use crate::stream::{AudioCodec, AudioFormat, StreamMetadata};

    /// A real connection refused error: a connect to a loopback port that is
    /// bound but does not listen. It stays bound until the connect has failed,
    /// so no other test can be given the port and answer on it. Made on its own
    /// thread and runtime, so it works under a paused clock too.
    fn connect_error() -> SoapError {
        std::thread::spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(async {
                    let reserved = tokio::net::TcpSocket::new_v4().expect("a socket");
                    reserved
                        .bind(([127, 0, 0, 1], 0).into())
                        .expect("a free port");
                    let port = reserved.local_addr().expect("its address").port();
                    reqwest::Client::new()
                        .get(format!("http://127.0.0.1:{port}/"))
                        .send()
                        .await
                        .expect_err("nothing listens there")
                })
        })
        .join()
        .map(SoapError::Http)
        .expect("connect thread")
    }

    /// A real timeout of a request the speaker took and never answered: a
    /// listener that accepts and says nothing.
    fn timed_out() -> SoapError {
        std::thread::spawn(|| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
            let port = listener.local_addr().expect("its address").port();
            let error = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(async {
                    reqwest::Client::builder()
                        .timeout(std::time::Duration::from_millis(50))
                        .build()
                        .expect("client")
                        .get(format!("http://127.0.0.1:{port}/"))
                        .send()
                        .await
                })
                .expect_err("nothing answers");
            drop(listener);
            error
        })
        .join()
        .map(SoapError::Http)
        .expect("timeout thread")
    }

    #[test]
    fn a_leader_that_never_connects_while_another_room_answers_is_lost() {
        assert!(connect_error().never_connected());
        let answers = [Err(connect_error()), Ok(())];
        assert_eq!(leader_lost(&Err(connect_error()), &answers), Ok(()));
    }

    #[test]
    fn a_leader_that_connects_but_does_not_answer_is_not_lost() {
        assert!(!timed_out().never_connected());
        let reached = Err(NotLost::Reached);
        assert_eq!(leader_lost(&Err(timed_out()), &[Ok(())]), reached);
        assert_eq!(leader_lost(&Ok(()), &[Ok(())]), reached);
    }

    #[test]
    fn nothing_is_lost_when_no_other_room_answers() {
        let out_of_reach = Err(NotLost::OutOfReach);
        let answers = [Err(connect_error()), Err(timed_out())];
        assert_eq!(leader_lost(&Err(connect_error()), &answers), out_of_reach);
        assert_eq!(leader_lost(&Err(connect_error()), &[]), out_of_reach);
    }

    // ── A cast whose leader stops answering, against a mock household ──────

    /// What a watched leader that gives up without a request comes to.
    const NEVER_FETCHED: Option<GaveUp> =
        Some(GaveUp::NeverFetched(SpeakerRemovalReason::NeverFetched));

    /// The leader. On loopback, so the GENA requests sent to it can be
    /// counted (see [`GenaCounter`]).
    const LEADER: &str = "127.0.0.1";
    const LEADER_UUID: &str = "RINCON_LEADER";
    /// The room following it.
    const FOLLOWER: &str = "192.0.2.11";
    const FOLLOWER_UUID: &str = "RINCON_FOLLOWER";
    /// The leader's partner before the cast, which it goes back to.
    const PARTNER: &str = "192.0.2.12";
    const PARTNER_UUID: &str = "RINCON_PARTNER";

    /// Speakers that record every call, by action and address; those in
    /// `unreachable` fail each call with a connect error after `connect_wait`.
    #[derive(Default)]
    struct Household {
        calls: Mutex<Vec<(&'static str, String)>>,
        unreachable: Mutex<HashSet<String>>,
        connect_wait: Mutex<Duration>,
        /// Rooms whose calls time out after being taken.
        slow: Mutex<HashSet<String>>,
        /// What the rooms say they are doing: playing, unless set.
        transport: Mutex<Option<TransportState>>,
    }

    impl Household {
        fn unplug(&self, ip: &str) {
            self.unreachable.lock().insert(ip.to_string());
        }

        fn plug_in(&self, ip: &str) {
            self.unreachable.lock().remove(ip);
        }

        async fn call(&self, action: &'static str, ip: &str) -> SoapResult<()> {
            self.calls.lock().push((action, ip.to_string()));
            if self.unreachable.lock().contains(ip) {
                let wait = *self.connect_wait.lock();
                tokio::time::sleep(wait).await;
                return Err(connect_error());
            }
            if self.slow.lock().contains(ip) {
                return Err(timed_out());
            }
            Ok(())
        }

        /// The actions sent to `ip`, in order.
        fn sent_to(&self, ip: &str) -> Vec<&'static str> {
            self.calls
                .lock()
                .iter()
                .filter(|(_, to)| to == ip)
                .map(|(action, _)| *action)
                .collect()
        }
    }

    #[async_trait]
    impl SonosPlayback for Household {
        async fn play_uri(
            &self,
            ip: &str,
            _: &str,
            _: AudioCodec,
            _: &AudioFormat,
            _: Option<&StreamMetadata>,
            _: &str,
        ) -> SoapResult<()> {
            self.call("play_uri", ip).await
        }
        async fn set_uri(
            &self,
            ip: &str,
            _: &str,
            _: AudioCodec,
            _: &AudioFormat,
            _: Option<&StreamMetadata>,
            _: &str,
        ) -> SoapResult<()> {
            self.call("set_uri", ip).await
        }
        async fn set_next_uri(&self, ip: &str, _: &NextItem<'_>) -> SoapResult<()> {
            self.call("set_next_uri", ip).await
        }
        async fn play(&self, ip: &str) -> SoapResult<()> {
            self.call("play", ip).await
        }
        async fn stop(&self, ip: &str) -> SoapResult<()> {
            self.call("stop", ip).await
        }
        async fn switch_to_queue(&self, ip: &str, _: &str) -> SoapResult<()> {
            self.call("switch_to_queue", ip).await
        }
        async fn get_position_info(&self, ip: &str) -> SoapResult<PositionInfo> {
            self.call("get_position_info", ip).await?;
            Ok(PositionInfo {
                track_uri: String::new(),
                rel_time_ms: 0,
            })
        }
        async fn get_transport_info(&self, ip: &str) -> SoapResult<TransportState> {
            self.call("get_transport_info", ip).await?;
            Ok(self.transport.lock().unwrap_or(TransportState::Playing))
        }
        async fn probe(&self, ip: &str) -> SoapResult<()> {
            self.call("probe", ip).await
        }
        async fn join_group(&self, ip: &str, _: &str) -> SoapResult<()> {
            self.call("join_group", ip).await
        }
        async fn leave_group(&self, ip: &str) -> SoapResult<()> {
            self.call("leave_group", ip).await
        }
        async fn hand_over_group(&self, _: &str, _: &str) -> SoapResult<Option<String>> {
            unimplemented!()
        }
        async fn rejoin_group(&self, ip: &str, _: &str) -> SoapResult<()> {
            self.call("rejoin_group", ip).await
        }
    }

    /// Every `PlaybackStopped`, as (speaker, reason).
    #[derive(Default)]
    struct Stops(Mutex<Vec<(String, Option<SpeakerRemovalReason>)>>);

    impl EventEmitter for Stops {
        fn emit_stream(&self, event: StreamEvent) {
            if let StreamEvent::PlaybackStopped {
                speaker_ip, reason, ..
            } = event
            {
                self.0.lock().push((speaker_ip, reason));
            }
        }
        fn emit_sonos(&self, _: SonosEvent) {}
        fn emit_network(&self, _: NetworkEvent) {}
        fn emit_topology(&self, _: TopologyEvent) {}
        fn emit_latency(&self, _: LatencyEvent) {}
    }

    /// Counts the connections made to the leader's GENA port: any subscribe
    /// or unsubscribe sent to it.
    struct GenaCounter {
        port: u16,
        connections: Arc<AtomicUsize>,
    }

    impl GenaCounter {
        async fn start() -> Self {
            let listener = tokio::net::TcpListener::bind((LEADER, 0))
                .await
                .expect("a port for the leader's GENA");
            let port = listener.local_addr().expect("its address").port();
            let connections = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&connections);
            tokio::spawn(async move {
                while let Ok((socket, _)) = listener.accept().await {
                    counted.fetch_add(1, Ordering::SeqCst);
                    drop(socket);
                }
            });
            Self { port, connections }
        }
    }

    fn member(ip: &str, uuid: &str) -> ZoneGroupMember {
        ZoneGroupMember {
            uuid: uuid.to_string(),
            ip: ip.to_string(),
            zone_name: format!("Room {ip}"),
            model: "One".to_string(),
            invisible: false,
        }
    }

    /// A cast led by [`LEADER`], which left [`PARTNER`]'s group for it, with
    /// [`FOLLOWER`] following it. The leader holds a GENA subscription.
    struct Cast {
        coordinator: Arc<StreamCoordinator>,
        household: Arc<Household>,
        stops: Arc<Stops>,
        gena: Arc<GenaSubscriptionManager>,
        arbiter: Arc<SubscriptionArbiter>,
        gena_counter: GenaCounter,
        stream_id: String,
    }

    impl Cast {
        async fn start(follower: bool) -> Self {
            let household = Arc::new(Household::default());
            let stops = Arc::new(Stops::default());
            let sonos_state = Arc::new(SonosState::default());
            let mut members = vec![member(LEADER, LEADER_UUID)];
            if follower {
                members.push(member(FOLLOWER, FOLLOWER_UUID));
            }
            *sonos_state.groups.write() = vec![
                ZoneGroup {
                    id: LEADER_UUID.to_string(),
                    name: "Cast".to_string(),
                    coordinator_uuid: LEADER_UUID.to_string(),
                    coordinator_ip: LEADER.to_string(),
                    members,
                },
                ZoneGroup {
                    id: PARTNER_UUID.to_string(),
                    name: "Partner".to_string(),
                    coordinator_uuid: PARTNER_UUID.to_string(),
                    coordinator_ip: PARTNER.to_string(),
                    members: vec![member(PARTNER, PARTNER_UUID)],
                },
            ];
            let gena_counter = GenaCounter::start().await;
            let client = reqwest::Client::builder()
                .timeout(Duration::from_millis(50))
                .build()
                .expect("GENA client");
            let (gena, _events) =
                GenaSubscriptionManager::with_speaker_port(client, gena_counter.port);
            let gena = Arc::new(gena);
            let arbiter = Arc::new(SubscriptionArbiter::new(Arc::clone(&gena)));
            let coordinator = Arc::new(StreamCoordinator::new(
                Arc::clone(&household) as Arc<dyn SonosPlayback>,
                sonos_state,
                NetworkContext::for_test(),
                Arc::clone(&stops) as Arc<dyn EventEmitter>,
                Arc::default(),
                Arc::clone(&arbiter),
            ));
            let stream_id = coordinator
                .create_stream(AudioCodec::Aac, AudioFormat::default(), 200, 20, false)
                .expect("stream");
            coordinator.insert_test_session(PlaybackSession {
                stream_id: stream_id.clone(),
                speaker_ip: LEADER.to_string(),
                stream_url: "http://127.0.0.1:0/stream/test/live".to_string(),
                codec: AudioCodec::Aac,
                role: GroupRole::Coordinator,
                coordinator_ip: None,
                coordinator_uuid: Some(LEADER_UUID.to_string()),
                old_group: Some(OldGroup {
                    coordinator_uuid: PARTNER_UUID.to_string(),
                    partners: vec![PARTNER_UUID.to_string()],
                    kept: false,
                }),
            });
            if follower {
                coordinator.insert_test_session(PlaybackSession {
                    stream_id: stream_id.clone(),
                    speaker_ip: FOLLOWER.to_string(),
                    stream_url: format!("x-rincon:{LEADER_UUID}"),
                    codec: AudioCodec::Aac,
                    role: GroupRole::Slave,
                    coordinator_ip: Some(LEADER.to_string()),
                    coordinator_uuid: Some(LEADER_UUID.to_string()),
                    old_group: None,
                });
            }
            gena.insert_for_test(LEADER, SonosService::RenderingControl, "http://cb");
            Self {
                coordinator,
                household,
                stops,
                gena,
                arbiter,
                gena_counter,
                stream_id,
            }
        }

        async fn remove_leader(&self, reason: SpeakerRemovalReason) -> Vec<String> {
            self.coordinator
                .stop_playback_speaker(&self.stream_id, LEADER, Some(reason))
                .await
        }

        fn leads(&self) -> Option<String> {
            self.coordinator
                .get_all_sessions()
                .into_iter()
                .find(|s| s.role == GroupRole::Coordinator)
                .map(|s| s.speaker_ip)
        }

        /// Adds the room at `ip` to the cast, following the leader.
        fn follow(&self, ip: &str, uuid: &str) {
            self.coordinator.sonos_state.groups.write()[0]
                .members
                .push(member(ip, uuid));
            self.coordinator.insert_test_session(PlaybackSession {
                stream_id: self.stream_id.clone(),
                speaker_ip: ip.to_string(),
                stream_url: format!("x-rincon:{LEADER_UUID}"),
                codec: AudioCodec::Aac,
                role: GroupRole::Slave,
                coordinator_ip: Some(LEADER.to_string()),
                coordinator_uuid: Some(LEADER_UUID.to_string()),
                old_group: None,
            });
        }

        fn gena_sent_to_leader(&self) -> usize {
            self.gena_counter.connections.load(Ordering::SeqCst)
        }
    }

    /// Proves the setup: removing a leader that answers stops it, switches it
    /// to its queue, moves its subscriptions over GENA and puts it back in
    /// its old group, so the tests below would see each of those.
    #[tokio::test]
    async fn removing_a_leader_that_answers_sends_it_everything() {
        let cast = Cast::start(true).await;

        let stopped = cast.remove_leader(SpeakerRemovalReason::UserRemoved).await;

        assert_eq!(stopped, [LEADER]);
        assert_eq!(cast.leads().as_deref(), Some(FOLLOWER));
        assert_eq!(
            cast.household.sent_to(LEADER),
            [
                "get_transport_info",
                "stop",
                "switch_to_queue",
                "rejoin_group"
            ]
        );
        assert!(cast.gena_sent_to_leader() > 0, "GENA left alone");
    }

    /// Proves: a removal that finds the leader never takes the connection
    /// sends it nothing after that first question: no `Stop`, no queue switch, no GENA
    /// unsubscribe or GroupRenderingControl subscribe, no rejoin. Its
    /// subscriptions are forgotten here, and the follower takes the cast.
    #[tokio::test]
    async fn removing_a_leader_that_never_connects_asks_it_once() {
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);

        let stopped = cast.remove_leader(SpeakerRemovalReason::UserRemoved).await;

        assert_eq!(stopped, [LEADER]);
        assert_eq!(cast.leads().as_deref(), Some(FOLLOWER));
        assert_eq!(cast.household.sent_to(LEADER), ["get_transport_info"]);
        assert_eq!(
            cast.gena_sent_to_leader(),
            0,
            "GENA sent to the lost leader"
        );
        assert!(!cast
            .gena
            .is_subscribed(LEADER, SonosService::RenderingControl));
        assert!(!cast.arbiter.is_in_sync_session(LEADER));
        assert_eq!(
            *cast.stops.0.lock(),
            [(LEADER.to_string(), Some(SpeakerRemovalReason::UserRemoved))]
        );
    }

    /// Proves: a leader already known to be lost is sent nothing at all.
    #[tokio::test]
    async fn a_leader_known_lost_is_sent_nothing() {
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);

        let stopped = cast.remove_leader(SpeakerRemovalReason::SpeakerLost).await;

        assert_eq!(stopped, [LEADER]);
        assert_eq!(cast.leads().as_deref(), Some(FOLLOWER));
        assert!(cast.household.sent_to(LEADER).is_empty());
        assert_eq!(cast.gena_sent_to_leader(), 0);
        assert!(!cast
            .gena
            .is_subscribed(LEADER, SonosService::RenderingControl));
    }

    /// Proves: a lost leader whose follower answers is handed on, with
    /// `speaker_lost`, and is sent nothing beyond the probe.
    #[tokio::test]
    async fn a_lost_leader_is_handed_on() {
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);

        let ended = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;

        assert_eq!(ended, Ok(vec![LEADER.to_string()]));
        assert_eq!(cast.leads().as_deref(), Some(FOLLOWER));
        assert_eq!(cast.household.sent_to(LEADER), ["probe"]);
        assert_eq!(
            *cast.stops.0.lock(),
            [(LEADER.to_string(), Some(SpeakerRemovalReason::SpeakerLost))]
        );
    }

    /// Proves: a leader that takes the connection but does not answer is not
    /// acted on, whether its cast has another room or not.
    #[tokio::test]
    async fn a_slow_leader_is_left_alone() {
        for follower in [true, false] {
            let cast = Cast::start(follower).await;
            cast.household.slow.lock().insert(LEADER.to_string());

            let checked = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;

            assert_eq!(checked, Err(NotLost::Reached));
            assert_eq!(cast.leads().as_deref(), Some(LEADER));
            assert_eq!(cast.household.sent_to(LEADER), ["probe"]);
            assert!(cast.stops.0.lock().is_empty());
        }
    }

    /// Proves: when no speaker answers, as when the companion's own network
    /// is down, a cast is neither handed on nor ended, whether it has one
    /// room or two; and the household is asked too, not only the cast.
    #[tokio::test]
    async fn a_silent_household_is_left_alone() {
        for follower in [true, false] {
            let cast = Cast::start(follower).await;
            for ip in [LEADER, FOLLOWER, PARTNER] {
                cast.household.unplug(ip);
            }

            let checked = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;

            assert_eq!(checked, Err(NotLost::OutOfReach));
            assert_eq!(cast.leads().as_deref(), Some(LEADER));
            assert!(cast.coordinator.get_stream(&cast.stream_id).is_some());
            assert!(cast.stops.0.lock().is_empty());
            assert_eq!(cast.household.sent_to(PARTNER), ["probe"]);
            assert_eq!(cast.household.sent_to(LEADER), ["probe"]);
        }
    }

    /// Proves: a lost speaker casting to one room, while the household
    /// answers, ends its cast once asked again: the session ends with
    /// `speaker_lost`, the stream ends, and the speaker is sent nothing
    /// beyond the two probes.
    #[tokio::test(start_paused = true)]
    async fn a_lost_one_room_cast_is_ended() {
        let cast = Cast::start(false).await;
        cast.household.unplug(LEADER);

        let ended = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;

        assert_eq!(ended, Ok(vec![LEADER.to_string()]));
        assert_eq!(
            *cast.stops.0.lock(),
            [(LEADER.to_string(), Some(SpeakerRemovalReason::SpeakerLost))]
        );
        assert_eq!(cast.leads(), None);
        assert!(cast.coordinator.get_stream(&cast.stream_id).is_none());
        assert_eq!(cast.household.sent_to(LEADER), ["probe", "probe"]);
        assert_eq!(cast.household.sent_to(PARTNER), ["probe", "probe"]);
        assert_eq!(cast.gena_sent_to_leader(), 0);
        assert!(!cast
            .gena
            .is_subscribed(LEADER, SonosService::RenderingControl));
    }

    /// Proves: a cast whose leader and other room are both lost, while the
    /// household answers, ends rather than going to the lost room: that
    /// room ends as `playback_stopped`, then the leader as `speaker_lost`,
    /// and neither is sent anything beyond the two probes.
    #[tokio::test(start_paused = true)]
    async fn a_cast_whose_rooms_are_all_lost_is_ended() {
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);
        cast.household.unplug(FOLLOWER);

        let ended = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;

        assert_eq!(ended, Ok(vec![FOLLOWER.to_string(), LEADER.to_string()]));
        assert_eq!(
            *cast.stops.0.lock(),
            [
                (
                    FOLLOWER.to_string(),
                    Some(SpeakerRemovalReason::PlaybackStopped)
                ),
                (LEADER.to_string(), Some(SpeakerRemovalReason::SpeakerLost)),
            ]
        );
        assert!(cast.coordinator.get_all_sessions().is_empty());
        assert!(cast.coordinator.get_stream(&cast.stream_id).is_none());
        assert_eq!(cast.household.sent_to(LEADER), ["probe", "probe"]);
        assert_eq!(cast.household.sent_to(FOLLOWER), ["probe", "probe"]);
        assert_eq!(cast.gena_sent_to_leader(), 0);
    }

    /// Proves: a leader found lost with no room of its cast answering, that
    /// answers when asked again, keeps its cast, one room or two.
    #[tokio::test(start_paused = true)]
    async fn a_leader_back_when_asked_again_keeps_its_cast() {
        for follower in [true, false] {
            let cast = Cast::start(follower).await;
            cast.household.unplug(LEADER);
            cast.household.unplug(FOLLOWER);
            let check = {
                let coordinator = Arc::clone(&cast.coordinator);
                let stream_id = cast.stream_id.clone();
                tokio::spawn(async move { coordinator.check_leader(&stream_id, LEADER).await })
            };
            while cast.household.sent_to(LEADER).is_empty() {
                tokio::task::yield_now().await;
            }
            cast.household.plug_in(LEADER);

            let checked = check.await.expect("check");

            assert_eq!(checked, Err(NotLost::Reached));
            assert_eq!(cast.household.sent_to(LEADER), ["probe", "probe"]);
            assert_eq!(cast.leads().as_deref(), Some(LEADER));
            assert!(cast.coordinator.get_stream(&cast.stream_id).is_some());
            assert!(cast.stops.0.lock().is_empty());
        }
    }

    /// Proves: a lost leader is handed on to a room of its cast that
    /// answered, never to one that did not, which leaves the cast as
    /// `playback_stopped` and is sent nothing beyond the probe. The rooms
    /// come in no set order, so it is tried a few times.
    #[tokio::test]
    async fn a_lost_leader_is_handed_on_to_a_room_that_answered() {
        const SECOND: &str = "192.0.2.13";
        for _ in 0..8 {
            let cast = Cast::start(true).await;
            cast.follow(SECOND, "RINCON_SECOND");
            cast.household.unplug(LEADER);
            cast.household.unplug(FOLLOWER);

            let ended = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;

            assert_eq!(ended, Ok(vec![FOLLOWER.to_string(), LEADER.to_string()]));
            assert_eq!(cast.leads().as_deref(), Some(SECOND));
            assert_eq!(
                *cast.stops.0.lock(),
                [
                    (
                        FOLLOWER.to_string(),
                        Some(SpeakerRemovalReason::PlaybackStopped)
                    ),
                    (LEADER.to_string(), Some(SpeakerRemovalReason::SpeakerLost)),
                ]
            );
            assert_eq!(cast.household.sent_to(FOLLOWER), ["probe"]);
            assert_eq!(cast.household.sent_to(LEADER), ["probe"]);
        }
    }

    /// Proves: nothing is probed or acted on for a speaker that does not
    /// lead the cast, for a stream that does not exist, or for a cast
    /// already ended.
    #[tokio::test]
    async fn nothing_is_checked_without_a_cast_the_speaker_leads() {
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);
        let nothing = Err(NotLost::Reached);
        for (stream_id, ip) in [(&*cast.stream_id, FOLLOWER), ("no-such-stream", LEADER)] {
            assert_eq!(cast.coordinator.check_leader(stream_id, ip).await, nothing);
        }
        cast.coordinator.remove_stream(&cast.stream_id);
        let checked = cast.coordinator.check_leader(&cast.stream_id, LEADER).await;
        assert_eq!(checked, nothing);
        assert!(cast.household.calls.lock().is_empty());
        assert!(cast.stops.0.lock().is_empty());
    }

    // ── A leader that has yet to request the stream ────────────────────────

    impl Cast {
        /// Has the leader, told to play, go on trying to connect, and watches
        /// it until it is given up (see [`super::super::first_fetch`]).
        fn watch_leader(&self) -> tokio::task::JoinHandle<Option<GaveUp>> {
            *self.household.transport.lock() = Some(TransportState::Transitioning);
            let coordinator = Arc::clone(&self.coordinator);
            let leader = NewLeader {
                stream_id: self.stream_id.clone(),
                speaker_ip: LEADER.to_string(),
                since: std::time::Instant::now(),
                told: Some(SpeakerRemovalReason::NeverFetched),
            };
            tokio::spawn(async move {
                let household = coordinator.household();
                coordinator.gave_up_unfetched(&leader, &household).await
            })
        }
    }

    /// Proves: time a leader was out of reach, with others answering or not,
    /// does not count as time it had to connect: it has 15 s in which it
    /// answers, 2 s of them before it went.
    #[tokio::test(start_paused = true)]
    async fn a_leader_that_was_out_of_reach_has_its_time_to_connect() {
        for (away, back) in [(&[LEADER, PARTNER][..], 17), (&[LEADER], 4)] {
            let cast = Cast::start(false).await;
            let watch = cast.watch_leader();
            tokio::time::sleep(Duration::from_secs(1)).await;
            away.iter().for_each(|ip| cast.household.unplug(ip));
            tokio::time::sleep(Duration::from_secs(back - 1)).await;
            away.iter().for_each(|ip| cast.household.plug_in(ip));

            tokio::time::sleep(Duration::from_secs(12)).await;
            assert!(!watch.is_finished(), "given up too soon, back at {back} s");
            tokio::time::sleep(Duration::from_secs(4)).await;
            assert!(watch.is_finished(), "waited for without end");
            assert_eq!(watch.await.expect("watch"), NEVER_FETCHED);
        }
    }

    /// Proves: that time is added up: one that answers only now and then, and
    /// never connects, is not waited for without end.
    #[tokio::test(start_paused = true)]
    async fn a_leader_that_answers_now_and_then_is_given_up() {
        for slow in [true, false] {
            let cast = Cast::start(false).await;
            let watch = cast.watch_leader();
            for _ in 0..6 {
                tokio::time::sleep(Duration::from_secs(6)).await;
                if slow {
                    cast.household.slow.lock().insert(LEADER.to_string());
                } else {
                    [LEADER, PARTNER]
                        .iter()
                        .for_each(|ip| cast.household.unplug(ip));
                }
                tokio::time::sleep(Duration::from_secs(3)).await;
                cast.household.slow.lock().clear();
                [LEADER, PARTNER]
                    .iter()
                    .for_each(|ip| cast.household.plug_in(ip));
            }
            assert!(watch.is_finished(), "waited for without end, slow: {slow}");
            assert_eq!(watch.await.expect("watch"), NEVER_FETCHED);
        }
    }

    /// Proves: nor is one that answers again after one question it missed taken
    /// to be out of reach, however long the others take to be asked meanwhile.
    #[tokio::test(start_paused = true)]
    async fn a_leader_back_after_one_question_is_not_out_of_reach() {
        let cast = Cast::start(false).await;
        cast.household.unplug(LEADER);
        let watch = cast.watch_leader();
        // It is asked 2 s in, and everyone again 3 s later.
        tokio::time::sleep(Duration::from_millis(3500)).await;
        cast.household.plug_in(LEADER);
        cast.household.unplug(PARTNER);
        *cast.household.connect_wait.lock() = Duration::from_secs(13);
        assert_eq!(watch.await.expect("watch"), NEVER_FETCHED);
    }

    /// Proves: a leader that takes the connection and is only slow to answer is
    /// not given up, and one that nobody can reach is, after 15 s. A cast by an
    /// older client is left as it is.
    #[tokio::test(start_paused = true)]
    async fn a_slow_leader_is_not_out_of_reach() {
        let given_up = Some(GaveUp::OutOfReach);
        for (older, slow, outcome) in [
            (false, true, None),
            (false, false, given_up),
            (true, false, None),
        ] {
            let cast = Cast::start(false).await;
            if older {
                let mut extras = cast.coordinator.legacy_extras.lock();
                extras.insert(cast.stream_id.clone(), HashMap::new());
            }
            if slow {
                cast.household.slow.lock().insert(LEADER.to_string());
            } else {
                cast.household.unplug(LEADER);
                cast.household.unplug(PARTNER);
            }
            let began = tokio::time::Instant::now();
            assert_eq!(cast.watch_leader().await.expect("watch"), outcome);
            assert!(began.elapsed() >= Duration::from_secs(15));
            assert_eq!(cast.leads().as_deref(), Some(LEADER));
        }
    }

    /// Proves: once nobody has answered for 15 s the cast ends by that alone:
    /// no room is asked again without the leader, which would take a leader
    /// back at that moment for lost.
    #[tokio::test(start_paused = true)]
    async fn nobody_is_asked_again_as_a_leader_is_given_up() {
        let cast = Cast::start(true).await;
        for ip in [LEADER, FOLLOWER, PARTNER] {
            cast.household.unplug(ip);
        }
        cast.coordinator.spawn_first_fetch_watch();
        let now = std::time::Instant::now();
        let sync_group = &cast.coordinator.sync_group;
        sync_group.note_leader_told(&cast.stream_id, LEADER, now);
        tokio::time::sleep(Duration::from_secs(25)).await;

        let network_lost = Some(SpeakerRemovalReason::NetworkLost);
        let ended = cast.stops.0.lock().last().cloned();
        assert_eq!(ended, Some((LEADER.to_string(), network_lost)));
        let probes = |ip: &str| {
            let sent = cast.household.sent_to(ip);
            sent.iter().filter(|action| **action == "probe").count()
        };
        assert!(probes(LEADER) > 1);
        assert_eq!(probes(FOLLOWER), probes(LEADER));
        assert_eq!(probes(PARTNER), probes(LEADER));
    }

    /// Proves: a room the household has take the lead is watched for its first
    /// request, unless it was seen to ask since the old leader did: Sonos can
    /// hand it the stream before anything says so. Another listener's request
    /// is not taken for its own.
    #[tokio::test]
    async fn a_room_that_takes_the_lead_is_watched_unless_it_has_asked() {
        for (asker, watched) in [(Some(FOLLOWER), false), (None, true)] {
            let cast = Cast::start(true).await;
            let leaders = cast.coordinator.sync_group.take_new_leaders();
            let mut leaders = leaders.expect("nothing watches yet");
            let stream = cast.coordinator.get_stream(&cast.stream_id);
            let stream = stream.expect("the stream");
            let ip = |ip: &str| ip.parse().expect("an address");
            stream.note_request(Some(ip(LEADER)));
            stream.note_request(asker.map(ip));

            let session = cast.coordinator.sessions.get(&cast.stream_id, LEADER);
            let uri = session.expect("the leader").sonos_uri();
            assert!(cast.coordinator.follow_regroup(FOLLOWER, &uri, false));
            let session = cast.coordinator.sessions.get(&cast.stream_id, FOLLOWER);
            assert!(session.is_some_and(|s| s.role == GroupRole::Coordinator));
            assert_eq!(leaders.try_recv().is_ok(), watched);
        }
    }

    // ── A leader that took over from another over port 1443 ────────────────

    impl Cast {
        /// Has [`FOLLOWER`] take the lead from [`LEADER`] over port 1443, with
        /// the groups not read since.
        async fn swapped() -> Self {
            let cast = Self::start(true).await;
            cast.arbiter.route().set(Route::Lan);
            let now_leads = format!("x-rincon:{FOLLOWER_UUID}");
            assert!(cast.coordinator.follow_regroup(LEADER, &now_leads, false));
            assert_eq!(cast.leads().as_deref(), Some(FOLLOWER));
            cast
        }

        /// Has the groups read, as one led by `leader` with `others` in it.
        fn read_groups(&self, leader: (&str, &str), others: &[(&str, &str)]) {
            let members = std::iter::once(&leader).chain(others);
            *self.coordinator.sonos_state.groups.write() = vec![ZoneGroup {
                id: leader.1.to_string(),
                name: "Cast".to_string(),
                coordinator_uuid: leader.1.to_string(),
                coordinator_ip: leader.0.to_string(),
                members: members.map(|(ip, uuid)| member(ip, uuid)).collect(),
            }];
            self.coordinator.follow_household();
        }
    }

    /// Proves: a room that swapped the lead with another is a room of the cast
    /// for good once the groups have shown it: it is handed the cast when the
    /// new leader is lost, though the household lists it alone by then.
    #[tokio::test]
    async fn a_room_that_swapped_the_lead_can_take_the_cast_back() {
        let cast = Cast::swapped().await;
        let (old, new) = ((LEADER, LEADER_UUID), (FOLLOWER, FOLLOWER_UUID));
        cast.read_groups(new, &[old]);
        cast.read_groups(old, &[]);
        cast.household.unplug(FOLLOWER);

        let checked = cast
            .coordinator
            .check_leader(&cast.stream_id, FOLLOWER)
            .await;
        assert_eq!(checked, Ok(vec![FOLLOWER.to_string()]));
        assert_eq!(cast.leads().as_deref(), Some(LEADER));
    }

    /// Proves: before that it is asked with the others, and lost with the new
    /// leader it is not one the cast can go to.
    #[tokio::test]
    async fn a_room_that_led_before_can_be_lost_too() {
        const SECOND: &str = "192.0.2.13";
        let cast = Cast::swapped().await;
        cast.coordinator.insert_test_session(PlaybackSession {
            stream_id: cast.stream_id.clone(),
            speaker_ip: SECOND.to_string(),
            stream_url: format!("x-rincon:{FOLLOWER_UUID}"),
            codec: AudioCodec::Aac,
            role: GroupRole::Slave,
            coordinator_ip: Some(FOLLOWER.to_string()),
            coordinator_uuid: Some(FOLLOWER_UUID.to_string()),
            old_group: None,
        });
        cast.coordinator.sonos_state.groups.write()[0]
            .members
            .push(member(SECOND, "RINCON_SECOND"));
        cast.household.unplug(LEADER);
        cast.household.unplug(FOLLOWER);

        let checked = cast
            .coordinator
            .check_leader(&cast.stream_id, FOLLOWER)
            .await;
        assert_eq!(checked, Ok(vec![LEADER.to_string(), FOLLOWER.to_string()]));
        assert_eq!(cast.leads().as_deref(), Some(SECOND));
    }

    /// Proves: once the cast whose leader is being removed has ended (its
    /// client gone), a promotion stuck on a leader that never connects gives
    /// the stream to no one and frees the regroup lock after that one call,
    /// so a start queued behind it waits no longer.
    #[tokio::test(start_paused = true)]
    async fn a_start_behind_an_ended_promotion_waits_for_one_call() {
        const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);
        *cast.household.connect_wait.lock() = CONNECT_TIMEOUT;

        let token = CancellationToken::new();
        let removal = {
            let coordinator = Arc::clone(&cast.coordinator);
            let stream_id = cast.stream_id.clone();
            tokio::spawn(run_abandonable(token.clone(), async move {
                coordinator
                    .stop_playback_speaker(
                        &stream_id,
                        LEADER,
                        Some(SpeakerRemovalReason::UserRemoved),
                    )
                    .await
            }))
        };
        // The removal holds the regroup lock and waits on the leader.
        while cast.household.sent_to(LEADER).is_empty() {
            tokio::task::yield_now().await;
        }
        let started = tokio::time::Instant::now();
        token.cancel();

        let _start = cast.coordinator.sync_group.lock_regroup().await;

        // One call to the leader, plus the follower leaving the ended cast
        // (its GENA requests time out after 50 ms here).
        assert!(
            started.elapsed() <= CONNECT_TIMEOUT + Duration::from_secs(1),
            "the start waited {:?}",
            started.elapsed()
        );
        removal.await.expect("removal");
        assert_eq!(cast.household.sent_to(LEADER), ["get_transport_info"]);
        assert!(
            !cast.household.sent_to(FOLLOWER).contains(&"play_uri"),
            "the follower was given the ended cast: {:?}",
            cast.household.sent_to(FOLLOWER)
        );
    }

    /// Proves: a removal whose cast ends before the stream is handed on
    /// still puts back a leader that answers, as after any failed hand-on,
    /// and gives the follower nothing.
    #[tokio::test]
    async fn an_ended_hand_on_still_puts_the_leader_back() {
        let cast = Cast::start(true).await;
        let token = CancellationToken::new();
        token.cancel();

        let stopped =
            run_abandonable(token, cast.remove_leader(SpeakerRemovalReason::UserRemoved)).await;

        assert!(stopped.contains(&LEADER.to_string()), "{stopped:?}");
        assert_eq!(cast.household.sent_to(LEADER).last(), Some(&"rejoin_group"));
        assert!(!cast.household.sent_to(FOLLOWER).contains(&"play_uri"));
        assert_eq!(cast.leads(), None);
    }

    /// Proves: a Play pressed while the lost leader of a paused cast is being
    /// replaced counts: the next room plays the cast, which otherwise ends.
    #[tokio::test(start_paused = true)]
    async fn a_play_pressed_during_a_hand_on_counts() {
        for pressed in [true, false] {
            let cast = Cast::start(true).await;
            cast.coordinator
                .sonos_state
                .record_transport_state(LEADER, TransportState::Paused);
            cast.household.unplug(LEADER);
            let regroup = cast.coordinator.sync_group.lock_regroup().await;
            let (coordinator, stream_id) = (Arc::clone(&cast.coordinator), cast.stream_id.clone());
            let check =
                tokio::spawn(async move { coordinator.check_leader(&stream_id, LEADER).await });
            // It waits for the lock by then, and the Play behind it.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let (coordinator, stream_id) = (Arc::clone(&cast.coordinator), cast.stream_id.clone());
            let play = pressed.then(|| {
                tokio::spawn(async move {
                    let request = RoomsRequest {
                        stream_id: &stream_id,
                        rooms: &[LEADER_UUID, FOLLOWER_UUID].map(String::from),
                        room_ips: &[LEADER, FOLLOWER].map(String::from),
                        metadata: None,
                        artwork_url: "",
                    };
                    coordinator.start_rooms(request, None).await
                })
            });
            tokio::time::sleep(Duration::from_millis(200)).await;
            drop(regroup);

            check.await.expect("check").expect("a lost leader");

            assert_eq!(cast.leads().as_deref(), pressed.then_some(FOLLOWER));
            let played = cast.household.sent_to(FOLLOWER).contains(&"play_uri");
            assert_eq!(played, pressed);
            if let Some(play) = play {
                play.abort();
            }
        }
    }

    /// Proves: a hand-on for a lost leader that finds, under the regroup
    /// lock, that nothing follows it any more ends the cast, sending the
    /// leader nothing.
    #[tokio::test]
    async fn a_lost_leader_with_no_one_left_to_take_over_ends_the_cast() {
        let cast = Cast::start(false).await;
        cast.household.unplug(LEADER);

        let stopped = cast.remove_leader(SpeakerRemovalReason::SpeakerLost).await;

        assert_eq!(stopped, [LEADER]);
        assert_eq!(cast.leads(), None);
        assert!(cast.coordinator.get_stream(&cast.stream_id).is_none());
        assert!(cast.household.calls.lock().is_empty());
        assert_eq!(
            *cast.stops.0.lock(),
            [(LEADER.to_string(), Some(SpeakerRemovalReason::SpeakerLost))]
        );
    }

    /// Proves: when the hand-on for a lost leader fails, only the leader is
    /// reported lost; the room that followed it ends as `playback_stopped`.
    #[tokio::test]
    async fn a_failed_hand_on_reports_only_the_leader_lost() {
        let cast = Cast::start(true).await;
        cast.household.unplug(LEADER);
        cast.household.slow.lock().insert(FOLLOWER.to_string());

        cast.remove_leader(SpeakerRemovalReason::SpeakerLost).await;

        assert_eq!(
            *cast.stops.0.lock(),
            [
                (LEADER.to_string(), Some(SpeakerRemovalReason::SpeakerLost)),
                (
                    FOLLOWER.to_string(),
                    Some(SpeakerRemovalReason::PlaybackStopped)
                ),
            ]
        );
        assert!(cast.household.sent_to(LEADER).is_empty());
    }
}
