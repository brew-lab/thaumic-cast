//! Sync group lifecycle management for multi-room Sonos playback.
//!
//! Responsibilities:
//! - Joining rooms to a cast's group via x-rincon, each standing alone first
//! - Stop orchestration (ordered slave unjoin → coordinator stop)
//! - Coordinator promotion (slave takeover when coordinator removed)
//! - Putting rooms back into the groups they left, when nothing else has
//!   regrouped them since

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use futures::stream::{FuturesUnordered, StreamExt};
use tokio::sync::{mpsc, Mutex as AsyncMutex, MutexGuard as AsyncMutexGuard, Notify};

use crate::context::NetworkContext;
use crate::events::{EventEmitter, SonosEvent, SpeakerRemovalReason, StreamEvent};
use crate::sonos::retry::abandoned;
use crate::sonos::soap::SoapError;
use crate::sonos::subscription_arbiter::SubscriptionArbiter;
use crate::sonos::traits::{SonosTopology, SonosVolumeControl};
use crate::sonos::types::{
    HouseholdDevice, HouseholdGroup, TransportState, ZoneGroup, ZoneGroupSnapshot,
};
use crate::sonos::utils::build_sonos_stream_uri;
use crate::sonos::{Route, SonosPlayback};
use crate::state::SonosState;
use crate::stream::{same_stream, AudioCodec, StreamRegistry, StreamState};
use crate::utils::now_millis;

use super::playback_session_store::{
    GroupRole, PlaybackResult, PlaybackSession, PlaybackSessionKey, PlaybackSessionStore,
};
use super::regroup::{
    as_rooms_say, coordinators, group_of, group_rooms, has_speaker, plan_restore, Coordinators,
    Leaving, OldGroup, RoomRef,
};
use super::start_volume::rooms;
use super::stream_coordinator::StartLevels;
use super::topology_monitor::{read_unheard_transport, OwnMove, OwnMoves};

/// Why [`SyncGroupManager::read_groups_answered`] has no fresh grouping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupsUnread {
    /// No speaker asked reported the groups.
    NoAnswer,
    /// A speaker refused control: the household has Sonos UPnP switched off.
    UpnpDisabled,
}

/// A failed [`PlaybackResult`] for `speaker_ip`.
fn failed(speaker_ip: &str, error: String) -> PlaybackResult {
    PlaybackResult {
        speaker_ip: speaker_ip.to_string(),
        success: false,
        stream_url: None,
        error: Some(error),
    }
}

/// Manages sync group lifecycle for multi-room Sonos playback.
///
/// Handles the x-rincon protocol coordination: joining rooms to a cast's
/// group, unjoining them, promoting a slave when the coordinator is removed,
/// and putting rooms back into the groups they left.
pub(crate) struct SyncGroupManager {
    sessions: Arc<PlaybackSessionStore>,
    sonos: Arc<dyn SonosPlayback>,
    sonos_state: Arc<SonosState>,
    emitter: Arc<dyn EventEmitter>,
    arbiter: Arc<SubscriptionArbiter>,
    stream_registry: Arc<StreamRegistry>,
    network: NetworkContext,
    topology_refresh: Option<Arc<Notify>>,
    /// Where the household's grouping is read fresh before a regroup.
    topology: Option<Arc<dyn SonosTopology>>,
    /// Where a room's own level is read as it enters a sync session (see
    /// [`Self::announce_own_levels`]).
    volume: Option<Arc<dyn SonosVolumeControl>>,
    /// One regroup at a time (see [`Self::lock_regroup`]).
    regroup_lock: AsyncMutex<()>,
    /// Each room that took a cast's lead over port 1443: the stream, the room
    /// that led it before, and when (see [`Self::take_led_before`]).
    led_before: parking_lot::Mutex<HashMap<String, (String, String, tokio::time::Instant)>>,
    /// The same rooms, until the groups show the one that led before with the
    /// one that took over (see [`Self::may_have_left`]).
    unplaced: parking_lot::Mutex<HashMap<String, (String, String)>>,
    /// The coordinator each room was last moved to by a join of ours, and
    /// when (see [`Household::moved`]).
    moves: parking_lot::Mutex<OwnMoves>,
    /// When each room came into its cast, by a join of ours or by being in the
    /// group already, kept as long as its session (see
    /// [`Self::stopped_since_moved`]).
    joined: parking_lot::Mutex<HashMap<String, Instant>>,
    /// One sync-session settle at a time (see [`Self::settle_sync_session`]).
    settle_lock: AsyncMutex<()>,
    /// Rooms whose transport is held while they are promoted to lead a cast.
    promotions: Arc<PromotionHolds>,
    /// When a cast last left a room, or its rooms were last put back (see
    /// [`Self::last_reports`]).
    last_left: parking_lot::Mutex<Option<tokio::time::Instant>>,
    /// The rooms one of which is being handed a paused cast (see
    /// [`Self::hand_over_paused`]).
    paused_hand_overs: parking_lot::Mutex<HashSet<String>>,
    /// How many Plays are being seen to for each cast (see [`PlayAsked`]).
    plays_asked: Arc<parking_lot::Mutex<HashMap<String, usize>>>,
    /// Each speaker that comes to lead a cast, for the watch on its first
    /// request of the stream (see [`NewLeader`]).
    new_leaders: mpsc::UnboundedSender<NewLeader>,
    /// The watch's end, until it is taken.
    new_leaders_rx: parking_lot::Mutex<Option<mpsc::UnboundedReceiver<NewLeader>>>,
}

/// A speaker that has come to lead a cast, and has yet to request its stream.
#[derive(Debug)]
pub(crate) struct NewLeader {
    pub stream_id: String,
    pub speaker_ip: String,
    /// From before it was told to play: a request of its for the stream from
    /// then on answers this.
    pub since: Instant,
    /// Why its cast ends if it never does, for one the companion told to play.
    /// One the household had take the lead was not told, and being stopped is no
    /// failure of its: the cast may have run out of audio.
    pub told: Option<SpeakerRemovalReason>,
}

/// A Play asked for a cast, until it has been seen to. Meanwhile a cast whose
/// leader is lost is not taken to be paused (see
/// [`SyncGroupManager::cast_state`]), so another of its rooms plays it.
pub(crate) struct PlayAsked {
    asked: Arc<parking_lot::Mutex<HashMap<String, usize>>>,
    stream_id: String,
}

impl Drop for PlayAsked {
    fn drop(&mut self) {
        let mut asked = self.asked.lock();
        if let Some(plays) = asked.get_mut(&self.stream_id) {
            *plays -= 1;
            if *plays == 0 {
                asked.remove(&self.stream_id);
            }
        }
    }
}

/// How long a room handed a cast by its old leader has to be playing it (see
/// [`SyncGroupManager::hand_over`]): 0.5 s after the speaker answered, on
/// Play:1s (2026-12-22).
const HAND_OVER_WAIT: Duration = Duration::from_secs(2);
/// How often it is asked meanwhile.
const HAND_OVER_POLL: Duration = Duration::from_millis(100);

/// How long to wait before each time a room that a cast has left is asked what
/// it is doing (see [`SyncGroupManager::read_once_left`]). Clients act on what
/// was last heard of a room once that has held for 500 ms, so the first answer
/// has to be there by then; the others are for a speaker slow to stop.
const LEFT_ROOM_READS: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_secs(1),
    Duration::from_secs(2),
];

/// How long a speaker may go on reporting what became of a cast after it was
/// told to stop: 0.4 s on Play:1s (2027-01-01).
const LAST_REPORTS: Duration = Duration::from_secs(1);

/// How long a promoted room's transport stays held after it is told to
/// play, if it does not report PLAYING or PAUSED first: as long as a member
/// is held after a PCM handoff (see
/// [`super::stream_coordinator::MEMBER_GRACE`]). A promoted room reported
/// PLAYING 0.6–2.4 s after `Play` (2026-12-19).
const PROMOTION_GRACE: Duration = super::stream_coordinator::MEMBER_GRACE;

/// Whether a speaker's transport is held by something other than a
/// promotion: a PCM handoff or a cut-off watch. A hold is one entry per
/// speaker, so it is released only once none of them holds it.
pub(crate) type HeldElsewhere = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// How long the household's grouping may still show a room where it was
/// before a join of ours moved it. A read 0.4 s after one still did
/// (2026-12-18). It can take longer (13 s, 2026-12-30), so a room is asked
/// itself before it is dropped, twice within this time (see
/// [`SyncGroupManager::follow_household`]).
const OWN_MOVE_SETTLE: Duration = Duration::from_secs(5);

/// How long after a room took a cast's lead over port 1443 its request for the
/// stream still takes over from the room before. One came in the same second
/// (2026-12-22).
const LED_BEFORE_FOR: Duration = Duration::from_secs(3);

/// How long one fresh read of the household's grouping may take.
const FRESH_TOPOLOGY_TIMEOUT: Duration = Duration::from_secs(3);

/// How long a cast start refused because UPnP is off waits for the household
/// to be found on port 1443: a quick refresh is given 3 s.
const ROUTE_MOVE_WAIT: Duration = Duration::from_secs(5);

/// How long each speaker asked for the grouping has before the next is asked
/// too. One that is there answers in well under this; one that is switched off
/// would otherwise hold up the start for the whole timeout.
pub(super) const FRESH_TOPOLOGY_HEAD_START: Duration = Duration::from_millis(500);

/// How long one read of a room's own level or mute may take.
const OWN_LEVEL_TIMEOUT: Duration = Duration::from_secs(1);

/// How many times a room's own level or mute is asked for as it enters a
/// sync session, and how long apart.
const OWN_LEVEL_ATTEMPTS: usize = 2;
const OWN_LEVEL_RETRY_DELAY: Duration = Duration::from_millis(300);

/// Reads a room's own level or mute with `read`, asking once more after a
/// short wait if the first answer is a fault or does not come within
/// [`OWN_LEVEL_TIMEOUT`]: a speaker that has just joined a group can fault a
/// request while it settles, and nothing else would ever send the level.
async fn read_own<T, F, Fut>(read: F) -> Option<T>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = crate::error::SoapResult<T>>,
{
    for attempt in 0..OWN_LEVEL_ATTEMPTS {
        if attempt > 0 {
            tokio::time::sleep(OWN_LEVEL_RETRY_DELAY).await;
        }
        if let Ok(Ok(value)) = tokio::time::timeout(OWN_LEVEL_TIMEOUT, read()).await {
            return Some(value);
        }
    }
    None
}

/// How long the other speakers asked have to name every group's leader, once
/// one has answered without. Each is asked within this time.
const COMPLETE_TOPOLOGY_WAIT: Duration = Duration::from_millis(1500);

/// How many speakers are asked for the grouping before the cache is used.
const FRESH_TOPOLOGY_ATTEMPTS: usize = 3;

/// The UPnP fault code a room has answered a join with while its leader was
/// still starting (issue 371). Every room refused with it joined on a later
/// try, so a join refused with it is tried once more (see
/// [`SyncGroupManager::join_group_once_more`]). It is not a transient code
/// for every call: each refusal takes about 2 s to arrive.
const JOIN_REFUSED_FAULT: u16 = 1001;

/// The UPnP fault code a room has answered a join with while the leader it
/// was told to join had just restarted and the household was still taking it
/// back (issue 376): the same join went through 2.5 s later. A join refused
/// with it is tried again once the room lists the leader leading a group (see
/// [`SyncGroupManager::join_once_listed`]).
const JOIN_UNKNOWN_LEADER_FAULT: u16 = 800;

/// How long a join refused with [`JOIN_UNKNOWN_LEADER_FAULT`] goes on being
/// tried again.
const JOIN_UNKNOWN_LEADER_WAIT: Duration = Duration::from_secs(8);

/// How long a room that refused a join with [`JOIN_UNKNOWN_LEADER_FAULT`]
/// though it listed the leader is given before it is told once more. The
/// refusal seen in issue 376 went through 2.5 s later.
const JOIN_UNKNOWN_LEADER_SETTLE: Duration = Duration::from_secs(3);

/// How long a refused join waits for its leader to report PLAYING before it
/// is tried again. Leaders seen refusing reported it about 3 s after `Play`.
const JOIN_RETRY_LEADER_WAIT: Duration = Duration::from_secs(3);

/// How long a refused join waits before it is tried again when its leader
/// already reports PLAYING.
const JOIN_RETRY_SETTLE: Duration = Duration::from_secs(1);

/// How often the leader's transport state is looked at while waiting.
const JOIN_RETRY_POLL: Duration = Duration::from_millis(100);

/// How long after asking a lost speaker whether it is back it is asked again
/// (see [`SyncGroupManager::stop_if_it_comes_back`]). One still away takes
/// its connect timeout to fail each time, so it is asked about every 9 s.
const COME_BACK_CHECK: Duration = Duration::from_secs(5);

/// A room joining a cast's Sonos group (see
/// [`SyncGroupManager::join_room`]).
pub(crate) struct JoinRoomRequest<'a> {
    /// The room's primary: its player UUID and IP.
    pub room_uuid: &'a str,
    pub room_ip: &'a str,
    /// The room leading the cast's group.
    pub coordinator_ip: &'a str,
    pub coordinator_uuid: &'a str,
    pub stream_id: &'a str,
    pub codec: AudioCodec,
    /// Whether the room shares a group with other rooms it must leave first.
    pub leave_first: bool,
    /// Start levels to set after leaving and before joining.
    pub start_levels: Option<StartLevels<'a>>,
    /// The group the room was in, recorded on its session.
    pub old_group: Option<OldGroup>,
}

/// What a room's join did.
pub(crate) struct JoinOutcome {
    pub result: PlaybackResult,
    /// Whether the room left a group on the way, so a failed join has a
    /// room to put back.
    pub left_group: bool,
}

impl SyncGroupManager {
    /// Creates a new SyncGroupManager.
    pub fn new(
        sessions: Arc<PlaybackSessionStore>,
        sonos: Arc<dyn SonosPlayback>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
        arbiter: Arc<SubscriptionArbiter>,
        stream_registry: Arc<StreamRegistry>,
        network: NetworkContext,
    ) -> Self {
        let (new_leaders, new_leaders_rx) = mpsc::unbounded_channel();
        Self {
            new_leaders,
            new_leaders_rx: parking_lot::Mutex::new(Some(new_leaders_rx)),
            sessions,
            sonos,
            arbiter,
            stream_registry,
            network,
            topology_refresh: None,
            topology: None,
            volume: None,
            regroup_lock: AsyncMutex::new(()),
            led_before: parking_lot::Mutex::default(),
            unplaced: parking_lot::Mutex::default(),
            moves: parking_lot::Mutex::new(HashMap::new()),
            joined: parking_lot::Mutex::new(HashMap::new()),
            settle_lock: AsyncMutex::new(()),
            paused_hand_overs: parking_lot::Mutex::new(HashSet::new()),
            plays_asked: Arc::default(),
            last_left: parking_lot::Mutex::new(None),
            promotions: Arc::new(PromotionHolds {
                sonos_state: Arc::clone(&sonos_state),
                emitter: Arc::clone(&emitter),
                held_elsewhere: OnceLock::new(),
                held: parking_lot::Mutex::new(HashMap::new()),
                next_token: AtomicU64::new(0),
            }),
            sonos_state,
            emitter,
        }
    }

    /// Notes that `speaker_ip` was told, after `since`, to play `stream_id` as
    /// its cast's leader, once its session says so.
    pub(crate) fn note_leader_told(&self, stream_id: &str, speaker_ip: &str, since: Instant) {
        let never_fetched = Some(SpeakerRemovalReason::NeverFetched);
        self.note_new_leader(stream_id, speaker_ip, since, never_fetched);
    }

    /// [`Self::note_leader_told`], for a leader given its cast's stream again
    /// on another route. It reached the companion before, so a request that
    /// never comes is the move's failure, not a firewall's.
    pub(crate) fn note_leader_moved(&self, stream_id: &str, speaker_ip: &str, since: Instant) {
        let move_failed = Some(SpeakerRemovalReason::MoveFailed);
        self.note_new_leader(stream_id, speaker_ip, since, move_failed);
    }

    /// Notes that the cast `stream_id` was asked to play, until the returned
    /// guard is dropped.
    pub(crate) fn play_asked(&self, stream_id: &str) -> PlayAsked {
        *self
            .plays_asked
            .lock()
            .entry(stream_id.to_string())
            .or_default() += 1;
        PlayAsked {
            asked: Arc::clone(&self.plays_asked),
            stream_id: stream_id.to_string(),
        }
    }

    /// Has `speaker_ip` watched until it requests `stream_id` (see
    /// [`NewLeader`]).
    fn note_new_leader(
        &self,
        stream_id: &str,
        speaker_ip: &str,
        since: Instant,
        told: Option<SpeakerRemovalReason>,
    ) {
        // Fails only when nothing watches any more.
        let _ = self.new_leaders.send(NewLeader {
            stream_id: stream_id.to_string(),
            speaker_ip: speaker_ip.to_string(),
            since,
            told,
        });
    }

    /// Takes the reports of [`NewLeader`]s. `None` once taken.
    pub(crate) fn take_new_leaders(&self) -> Option<mpsc::UnboundedReceiver<NewLeader>> {
        self.new_leaders_rx.lock().take()
    }

    /// Sets what tells whether another owner holds a speaker's transport
    /// too, so a promotion's hold ends without ending theirs. Unset, none
    /// does.
    pub fn set_held_elsewhere(&self, held_elsewhere: HeldElsewhere) {
        let _ = self.promotions.held_elsewhere.set(held_elsewhere);
    }

    /// The speakers a promotion holds (see
    /// [`Self::promote_slave_to_coordinator`]).
    pub(crate) fn promotion_holds(&self) -> Vec<String> {
        self.promotions.held.lock().keys().cloned().collect()
    }

    /// Ends the hold on a promoted room once it reports PLAYING or PAUSED
    /// after it was told to play: the state it reports is shown as usual, so
    /// nothing more is told.
    pub(crate) fn promotion_reported(&self, speaker_ip: &str) {
        let promotions = &self.promotions;
        let token = match promotions.held.lock().get(speaker_ip) {
            Some(hold) if hold.told_to_play => hold.token,
            _ => return,
        };
        promotions.release(speaker_ip, token, false);
    }

    /// Ends every session of `stream_id`, sending the speakers nothing, and
    /// returns the rooms that had one.
    pub(crate) fn end_all_sessions(&self, stream_id: &str) -> Vec<String> {
        let ended = self.sessions.remove_all_for_stream(stream_id);
        let rooms: Vec<String> = ended.into_iter().map(|s| s.speaker_ip).collect();
        for ip in &rooms {
            self.room_left(stream_id, ip);
        }
        rooms
    }

    /// For each room whose session in `stream_id` has ended (the room removed
    /// or regrouped away, or the cast stopped). Ends a promotion's hold on
    /// `speaker_ip`, so the grace that would end it later finds nothing, and
    /// has the room asked what it is doing now.
    fn room_left(&self, stream_id: &str, speaker_ip: &str) {
        self.promotions.end(stream_id, speaker_ip);
        *self.last_left.lock() = Some(tokio::time::Instant::now());
        self.read_once_left(speaker_ip);
    }

    /// Gives the speakers [`LAST_REPORTS`] to report on a cast that has just
    /// ended; returns at once if none has. For a shutdown: once a speaker's
    /// report finds nobody there, those to everyone else come 15 to 44 s late
    /// (2027-01-01).
    pub(crate) async fn last_reports(&self) {
        let left = *self.last_left.lock();
        if let Some(left) = left {
            tokio::time::sleep_until(left + LAST_REPORTS).await;
        }
    }

    /// Asks a room that a cast has just left what it is doing, and reports it
    /// as GENA would if that is not what was last heard of it.
    ///
    /// Last heard is the cast's own PLAYING, which shows the room as in use,
    /// and the speaker's own report can come late or never (see
    /// [`crate::protocol_constants::GENA_SUBSCRIPTION_TIMEOUT_SECS`]). A refresh
    /// of the groups does not ask a room that is subscribed already. Ends once
    /// another cast has the room.
    fn read_once_left(&self, speaker_ip: &str) {
        let Some(topology) = self.topology.clone() else {
            return;
        };
        let sessions = Arc::clone(&self.sessions);
        let sonos_state = Arc::clone(&self.sonos_state);
        let arbiter = Arc::clone(&self.arbiter);
        let ip = speaker_ip.to_string();
        tokio::spawn(async move {
            let taken = || sessions.get_by_speaker_ip(&ip).is_some();
            for wait in LEFT_ROOM_READS {
                tokio::time::sleep(wait).await;
                if taken() {
                    return;
                }
                // Settled already, or never heard of. That stays so: with
                // nothing recorded at all, a refresh can tell that no event
                // reaches us.
                let recorded = sonos_state.transport_states.get(&ip).map(|s| *s);
                if !matches!(
                    recorded,
                    Some(TransportState::Playing | TransportState::Transitioning)
                ) {
                    continue;
                }
                let read = read_unheard_transport(topology.as_ref(), &sonos_state, &ip).await;
                if taken() {
                    return;
                }
                if let Some(state) = read {
                    arbiter.report(SonosEvent::transport_read(ip.clone(), state));
                }
            }
        });
    }

    /// Sets where the household's grouping is read fresh before a regroup.
    /// Unset, the cached topology is used.
    pub fn set_topology_source(&mut self, topology: Arc<dyn SonosTopology>) {
        self.topology = Some(topology);
    }

    /// Sets where a room's own level is read as it enters a sync session.
    /// Unset, the level comes only from the room's RenderingControl events.
    pub fn set_volume_source(&mut self, volume: Arc<dyn SonosVolumeControl>) {
        self.volume = Some(volume);
    }

    /// Takes the regroup lock: one regroup at a time on this companion.
    ///
    /// `ZoneGroupState` carries no household id, so this covers the whole
    /// household; a second household on one companion only queues behind
    /// the first. Taken before any speaker's start lock, and never while
    /// holding one.
    pub(crate) async fn lock_regroup(&self) -> AsyncMutexGuard<'_, ()> {
        self.regroup_lock.lock().await
    }

    /// The household's grouping, read from a speaker now rather than from
    /// the GENA cache, which can trail a change made a moment ago. Asks the
    /// rooms in `ask_first` (the rooms at hand), then the cached
    /// coordinators, a few at most, each a little after the one before, and
    /// takes the first answer that names every group's leader, or else the
    /// first with any groups; an error when none of them answers, or
    /// at once when one refuses control (UPnP off is per household). With
    /// no topology source set, the cache. The cache itself is left to the
    /// topology monitor, so clients still hear of every change.
    ///
    /// Comes with the speaker that answered: `None` for the cache.
    pub(crate) async fn read_groups_answered(
        &self,
        ask_first: &[String],
    ) -> Result<(Vec<ZoneGroup>, Option<String>), GroupsUnread> {
        let (snapshot, answered) = self.read_household(ask_first).await?;
        // Every group was listed without a leader.
        if snapshot.groups.is_empty() && answered.is_some() {
            return Err(GroupsUnread::NoAnswer);
        }
        Ok((snapshot.groups, answered))
    }

    /// [`Self::read_groups_answered`], with the household's structure, which
    /// has the groups listed without a leader too. The cache has none.
    async fn read_household(
        &self,
        ask_first: &[String],
    ) -> Result<(ZoneGroupSnapshot, Option<String>), GroupsUnread> {
        let cached = self.sonos_state.groups.read().clone();
        let Some(topology) = &self.topology else {
            return Ok((cached.into(), None));
        };
        let mut ips: Vec<String> = Vec::new();
        for ip in ask_first
            .iter()
            .cloned()
            .chain(cached.iter().map(|g| g.coordinator_ip.clone()))
        {
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
        let mut answers: FuturesUnordered<_> = (0..)
            .zip(ips.iter().take(FRESH_TOPOLOGY_ATTEMPTS))
            .map(|(earlier, ip)| async move {
                tokio::time::sleep(FRESH_TOPOLOGY_HEAD_START * earlier).await;
                let read = topology.get_zone_group_state(ip);
                (ip, tokio::time::timeout(FRESH_TOPOLOGY_TIMEOUT, read).await)
            })
            .collect();
        let mut incomplete = None;
        // Past every speaker's own timeout, until one has answered.
        let mut until = tokio::time::Instant::now() + FRESH_TOPOLOGY_TIMEOUT * 2;
        while let Ok(Some((ip, answer))) = tokio::time::timeout_at(until, answers.next()).await {
            match answer {
                Ok(Ok(snapshot)) if !snapshot.is_complete() => {
                    log::debug!("[Regroup] {ip} reported a group without a leader");
                    // One with no other group at all is kept only until a
                    // better one, and no reason to stop waiting for that.
                    let kept: Option<&(ZoneGroupSnapshot, _)> = incomplete.as_ref();
                    if kept.map_or(true, |(kept, _)| kept.groups.is_empty()) {
                        if !snapshot.groups.is_empty() {
                            until = tokio::time::Instant::now() + COMPLETE_TOPOLOGY_WAIT;
                        }
                        incomplete = Some((snapshot, Some(ip.clone())));
                    }
                }
                Ok(Ok(snapshot)) if snapshot.groups.is_empty() => {
                    log::debug!("[Regroup] {ip} reported no groups")
                }
                Ok(Ok(snapshot)) => return Ok((snapshot, Some(ip.clone()))),
                Ok(Err(SoapError::UpnpDisabled)) => {
                    log::warn!("[Regroup] {ip} refused control: Sonos UPnP is switched off");
                    return Err(GroupsUnread::UpnpDisabled);
                }
                Ok(Err(e)) => log::debug!("[Regroup] {ip} could not report the groups: {e}"),
                Err(_) => log::debug!("[Regroup] {ip} did not report the groups in time"),
            }
        }
        incomplete.ok_or(GroupsUnread::NoAnswer)
    }

    /// Whether the household can be controlled, once a speaker has refused
    /// because UPnP is off. If nothing has moved it off UPnP yet, the topology
    /// refresh that does is asked for, and waited for up to
    /// [`ROUTE_MOVE_WAIT`]. One that is on UPnP even then was refused by that
    /// speaker alone, so it is worth asking again.
    pub(crate) async fn has_route_after_refusal(&self) -> bool {
        let mut route = self.arbiter.route().watch();
        if *route.borrow() == Route::Upnp {
            self.schedule_topology_refresh_in(Duration::ZERO);
        }
        let off_upnp = route.wait_for(|route| *route != Route::Upnp);
        let _ = tokio::time::timeout(ROUTE_MOVE_WAIT, off_upnp).await;
        self.arbiter.route().get() != Route::None
    }

    /// The household's grouping as the speaker at `ip` itself reports it
    /// now, if it answers within [`FRESH_TOPOLOGY_TIMEOUT`]; no one else is
    /// asked. With no topology source set, nothing.
    pub(crate) async fn read_groups_from(&self, ip: &str) -> Option<Vec<ZoneGroup>> {
        let topology = self.topology.as_ref()?;
        match tokio::time::timeout(FRESH_TOPOLOGY_TIMEOUT, topology.get_zone_group_state(ip)).await
        {
            Ok(Ok(snapshot)) if !snapshot.groups.is_empty() => Some(snapshot.groups),
            Ok(Ok(_)) => None,
            Ok(Err(e)) => {
                log::debug!("[Regroup] {ip} could not report the groups: {e}");
                None
            }
            Err(_) => {
                log::debug!("[Regroup] {ip} did not report the groups in time");
                None
            }
        }
    }

    /// The group each room at `ips` says it is in now, by the room's IP. A room
    /// knows of its own move at once, while any other speaker can list it where
    /// it was for many seconds (13 s, 2026-12-30). All are asked at once; one
    /// that does not answer within [`FRESH_TOPOLOGY_HEAD_START`] is left out.
    pub(crate) async fn own_groups(&self, ips: &[String]) -> HashMap<String, ZoneGroup> {
        let asked = ips.iter().map(|ip| async move {
            let read = self.read_groups_from(ip);
            let read = tokio::time::timeout(FRESH_TOPOLOGY_HEAD_START, read).await;
            let own = group_of(&read.ok()??, ip)?.clone();
            Some((ip.clone(), own))
        });
        let said = futures::future::join_all(asked).await;
        said.into_iter().flatten().collect()
    }

    /// The groups of `own` (see [`Self::own_groups`]) to go by: a room is where
    /// it says it is.
    ///
    /// Over port 1443 only if the leader it names does not deny it, which is
    /// asked if `own` has no answer from it: there a room can say it is in a
    /// group whose leader does not have it, and then plays nothing
    /// (2026-12-22). Over UPnP a leader that does not list a room only trails
    /// the room's move.
    pub(crate) async fn believed(
        &self,
        mut own: HashMap<String, ZoneGroup>,
    ) -> HashMap<String, ZoneGroup> {
        if !self.is_lan() {
            return own;
        }
        let named = own.values().map(|g| g.coordinator_ip.clone());
        let unasked: HashSet<String> = named.filter(|ip| !own.contains_key(ip)).collect();
        own.extend(self.own_groups(&Vec::from_iter(unasked)).await);
        let denied = |ip: &str, group: &ZoneGroup| {
            own.get(&group.coordinator_ip)
                .is_some_and(|led| !has_speaker(led, ip))
        };
        own.iter()
            .filter(|(ip, group)| !denied(ip, group))
            .map(|(ip, group)| (ip.clone(), group.clone()))
            .collect()
    }

    /// What the `chosen` rooms of a cast, and the rooms listed with one, say of
    /// themselves, as far as it counts (see [`Self::believed`]). `groups` was
    /// read from the speaker at `answered` (`None` for the cache).
    pub(crate) async fn own_groups_for_start(
        &self,
        groups: &[ZoneGroup],
        answered: Option<&str>,
        chosen: &[String],
    ) -> HashMap<String, ZoneGroup> {
        let ask: Vec<String> = groups
            .iter()
            .filter(|group| group.members.iter().any(|m| chosen.contains(&m.uuid)))
            .flat_map(|group| rooms(std::slice::from_ref(group)))
            .map(|room| room.ip)
            .filter(|ip| Some(ip.as_str()) != answered)
            .collect();
        let mut own = self.own_groups(&ask).await;
        // The list is that speaker's own word already.
        own.extend(answered.and_then(|ip| Some((ip.to_string(), group_of(groups, ip)?.clone()))));
        self.believed(own).await
    }

    /// The household read fresh, or as the cache has it when no speaker
    /// answers. Only for a stop or a restore, which must go ahead: a cast
    /// start refuses instead, since a plan made from a stale cache could
    /// tell a room that now leads others to join.
    async fn fresh_household(&self, ask_first: &[String]) -> Household {
        match self.read_household(ask_first).await {
            Ok((snapshot, _)) => self.household(snapshot),
            Err(_) => {
                log::warn!("[Regroup] No speaker reported the grouping; using the cached one");
                self.cached_household()
            }
        }
    }

    /// The household as the cache has it.
    fn cached_household(&self) -> Household {
        self.household(self.sonos_state.groups.read().clone().into())
    }

    /// The household as read, with the moves of ours it may not show yet, and
    /// the rooms that lead our casts.
    fn household(&self, read: ZoneGroupSnapshot) -> Household {
        let leading = self
            .sessions
            .all_sessions()
            .into_iter()
            .filter(|s| s.role == GroupRole::Coordinator)
            .map(|s| s.speaker_ip)
            .collect();
        let moved = self.own_moves().into_iter();
        let moved = moved.map(|(ip, to)| (ip, to.coordinator_uuid)).collect();
        Household::new(read, moved, &leading)
    }

    /// Joins one room to a cast's Sonos group: it leaves a group of other
    /// rooms first if it is in one, its start level is set, then it is told
    /// to join (`x-rincon:`). A room is never told to join while other
    /// rooms follow it.
    ///
    /// Runs under the room's start lock, like every start on a speaker. A
    /// room that cannot leave its group is left as it was; a room that left
    /// and then could not join says so, so the caller can put it back.
    pub(crate) async fn join_room(&self, request: JoinRoomRequest<'_>) -> JoinOutcome {
        let JoinRoomRequest {
            room_uuid,
            room_ip,
            coordinator_ip,
            coordinator_uuid,
            stream_id,
            codec,
            leave_first,
            start_levels,
            old_group,
        } = request;
        let _start = self.sessions.lock_speaker_start(stream_id, room_ip).await;
        let mut left_group = false;

        // A room already in this cast never gets here: the caller ends the
        // session of one that was regrouped away instead of pulling it back.
        if let Some((old_key, old_session)) = self.sessions.find_other_stream(room_ip, stream_id) {
            log::info!(
                "[Regroup] {} switching from stream {} to {}",
                room_ip,
                old_session.stream_id,
                stream_id
            );
            self.sessions
                .remove(&old_key.stream_id, &old_key.speaker_ip);
            // A late NOTIFY naming the old stream is this switch, not a takeover.
            self.sessions.supersede(&old_session);
            match self.sonos.leave_group(room_ip).await {
                Ok(()) => left_group = true,
                Err(e) => log::warn!("[Regroup] Failed to unjoin {room_ip}: {e}"),
            }
            self.emit_event(StreamEvent::PlaybackStopped {
                stream_id: old_session.stream_id,
                speaker_ip: room_ip.to_string(),
                reason: Some(SpeakerRemovalReason::SpeakerTakenOver),
                timestamp: now_millis(),
            });
        }

        if leave_first && !left_group {
            if let Err(e) = self.sonos.leave_group(room_ip).await {
                log::warn!("[Regroup] {room_ip} could not leave its Sonos group: {e}");
                self.sessions.clear_superseded(room_ip);
                return JoinOutcome {
                    result: failed(room_ip, format!("Could not leave its Sonos group: {e}")),
                    left_group: false,
                };
            }
            left_group = true;
        }

        // A Sonos member keeps its own volume when it joins, so the level
        // goes in first.
        if let Some(levels) = start_levels {
            levels
                .apply(&[(room_uuid.to_string(), room_ip.to_string())])
                .await;
        }

        // Nobody waits for this start any more (see `run_abandonable`): the
        // room has not been told to join, so it is left as a failed join would.
        if abandoned() {
            log::info!(
                "[Regroup] Not joining {room_ip} to {coordinator_ip}: nobody is waiting for it"
            );
            self.sessions.clear_superseded(room_ip);
            return JoinOutcome {
                result: failed(room_ip, "The cast was stopped".to_string()),
                left_group,
            };
        }

        match self
            .join_group_once_more(room_ip, coordinator_ip, coordinator_uuid, || true)
            .await
        {
            Ok(()) => {
                self.note_move(room_ip, coordinator_uuid);
                let rincon_uri = format!("x-rincon:{coordinator_uuid}");
                self.sessions.insert(PlaybackSession {
                    stream_id: stream_id.to_string(),
                    speaker_ip: room_ip.to_string(),
                    stream_url: rincon_uri.clone(),
                    codec,
                    role: GroupRole::Slave,
                    coordinator_ip: Some(coordinator_ip.to_string()),
                    coordinator_uuid: Some(coordinator_uuid.to_string()),
                    old_group,
                });
                self.emit_event(StreamEvent::PlaybackStarted {
                    stream_id: stream_id.to_string(),
                    speaker_ip: room_ip.to_string(),
                    stream_url: rincon_uri.clone(),
                    timestamp: now_millis(),
                });
                log::info!("[Regroup] {room_ip} joined {coordinator_ip}");
                JoinOutcome {
                    result: PlaybackResult {
                        speaker_ip: room_ip.to_string(),
                        success: true,
                        stream_url: Some(rincon_uri),
                        error: None,
                    },
                    left_group,
                }
            }
            Err(e) => {
                log::warn!("[Regroup] {room_ip} could not join {coordinator_ip}: {e}");
                self.sessions.clear_superseded(room_ip);
                JoinOutcome {
                    result: failed(room_ip, format!("Failed to join group: {e}")),
                    left_group,
                }
            }
        }
    }

    /// Tells `room_ip` to join `coordinator_uuid`'s group, and tells it again
    /// if it refuses with a fault seen from a leader not ready yet.
    ///
    /// - [`JOIN_REFUSED_FAULT`]: once more, first waiting for the leader to
    ///   report PLAYING (at most [`JOIN_RETRY_LEADER_WAIT`]), or
    ///   [`JOIN_RETRY_SETTLE`] if it already has. Only a PLAYING heard since
    ///   the join was asked counts: an older one may be other music the
    ///   leader was playing, or stale behind a dead callback.
    /// - [`JOIN_UNKNOWN_LEADER_FAULT`]: as soon as the room lists a leader
    ///   it had not heard of, or once more if it had, for at most
    ///   [`JOIN_UNKNOWN_LEADER_WAIT`] (see [`Self::join_once_listed`]).
    ///
    /// A start abandoned meanwhile is not tried again, and keeps the
    /// refusal; so is one `wanted` says is no longer wanted. A start waits
    /// here with the regroup lock held, so a Stop waits behind it.
    async fn join_group_once_more(
        &self,
        room_ip: &str,
        coordinator_ip: &str,
        coordinator_uuid: &str,
        wanted: impl Fn() -> bool,
    ) -> crate::error::SoapResult<()> {
        let asked = Instant::now();
        let until = tokio::time::Instant::now() + JOIN_UNKNOWN_LEADER_WAIT;
        let refused = match self.sonos.join_group(room_ip, coordinator_uuid).await {
            Err(e) if e.fault_code() == Some(JOIN_REFUSED_FAULT) => e,
            Err(e) if e.fault_code() == Some(JOIN_UNKNOWN_LEADER_FAULT) => {
                log::info!(
                    "[Regroup] {room_ip} refused to join {coordinator_ip} ({e}); \
                     trying again when it lists the leader"
                );
                return self
                    .join_once_listed(room_ip, coordinator_uuid, e, until, wanted)
                    .await;
            }
            other => return other,
        };
        let gone = || abandoned() || !wanted();
        log::info!(
            "[Regroup] {room_ip} refused to join {coordinator_ip} ({refused}); \
             trying once more when the leader plays"
        );
        let playing = || {
            let state = &self.sonos_state;
            state
                .transport_state_received
                .get(coordinator_ip)
                .is_some_and(|at| *at >= asked)
                && state
                    .transport_states
                    .get(coordinator_ip)
                    .is_some_and(|s| *s == TransportState::Playing)
        };
        if playing() {
            tokio::time::sleep(JOIN_RETRY_SETTLE).await;
        } else {
            let deadline = tokio::time::Instant::now() + JOIN_RETRY_LEADER_WAIT;
            while !playing() && !gone() && tokio::time::Instant::now() < deadline {
                tokio::time::sleep(JOIN_RETRY_POLL).await;
            }
        }
        if gone() {
            log::info!("[Regroup] Not asking {room_ip} again: nobody is waiting for it");
            return Err(refused);
        }
        self.sonos.join_group(room_ip, coordinator_uuid).await
    }

    /// Tells `room_ip`, which refused a join as `refused`
    /// ([`JOIN_UNKNOWN_LEADER_FAULT`]), to join again, going by where the
    /// room's own grouping puts `coordinator_uuid` after each refusal:
    ///
    /// - nowhere, or the room does not answer: the leader has just restarted
    ///   and the room has not heard of it yet, so the room is asked every
    ///   [`JOIN_RETRY_SETTLE`] and told again as soon as it lists the leader.
    ///   A start waits for the room it read the grouping from to list the
    ///   leader before any join; this covers the other rooms of the start;
    /// - leading a group, the room having heard of it before it refused:
    ///   once more, after [`JOIN_UNKNOWN_LEADER_SETTLE`], as a refusal can
    ///   outlast the leader being listed by a moment. Nothing tells that from
    ///   a refusal that lasts, so a second refusal so is kept;
    /// - in a group someone else leads: not again, as the leader was moved.
    ///
    /// Nothing is read or slept on past `until`, so the wait is at most
    /// [`JOIN_UNKNOWN_LEADER_WAIT`] and one join call. A start abandoned
    /// meanwhile, or one `wanted` says is no longer wanted, keeps the refusal.
    async fn join_once_listed(
        &self,
        room_ip: &str,
        coordinator_uuid: &str,
        mut refused: SoapError,
        until: tokio::time::Instant,
        wanted: impl Fn() -> bool,
    ) -> crate::error::SoapResult<()> {
        // Whether the room listed no leader since it last refused.
        let mut unheard = false;
        let mut settled_once = false;
        loop {
            let groups = tokio::time::timeout_at(until, self.read_groups_from(room_ip))
                .await
                .ok()
                .flatten();
            let leads = groups.as_deref().and_then(|groups| {
                groups.iter().find_map(|g| {
                    if g.coordinator_uuid == coordinator_uuid {
                        Some(true)
                    } else {
                        g.members
                            .iter()
                            .any(|m| m.uuid == coordinator_uuid)
                            .then_some(false)
                    }
                })
            });
            let wait = match leads {
                Some(false) => {
                    log::info!(
                        "[Regroup] Not asking {room_ip} again: it lists the leader in \
                         another group"
                    );
                    return Err(refused);
                }
                None => {
                    unheard = true;
                    JOIN_RETRY_SETTLE
                }
                Some(true) if std::mem::take(&mut unheard) => Duration::ZERO,
                Some(true) if settled_once => return Err(refused),
                Some(true) => {
                    settled_once = true;
                    JOIN_UNKNOWN_LEADER_SETTLE
                }
            };
            let at = tokio::time::Instant::now() + wait;
            if at >= until {
                return Err(refused);
            }
            tokio::time::sleep_until(at).await;
            if abandoned() || !wanted() {
                log::info!("[Regroup] Not asking {room_ip} again: nobody is waiting for it");
                return Err(refused);
            }
            if unheard {
                continue;
            }
            match self.sonos.join_group(room_ip, coordinator_uuid).await {
                Err(e) if e.fault_code() == Some(JOIN_UNKNOWN_LEADER_FAULT) => refused = e,
                other => return other,
            }
        }
    }

    /// Records `room_ip` as a member of the cast's group it is already in:
    /// nothing is sent to the speaker. A room recorded already keeps its
    /// session; one playing another stream is taken over from it.
    pub(crate) fn adopt_room(
        &self,
        room_ip: &str,
        coordinator_ip: &str,
        coordinator_uuid: &str,
        stream_id: &str,
        codec: AudioCodec,
        old_group: Option<OldGroup>,
    ) -> PlaybackResult {
        let rincon_uri = format!("x-rincon:{coordinator_uuid}");
        if self.sessions.get(stream_id, room_ip).is_none() {
            if let Some((old_key, old_session)) =
                self.sessions.find_other_stream(room_ip, stream_id)
            {
                self.sessions
                    .remove(&old_key.stream_id, &old_key.speaker_ip);
                self.emit_event(StreamEvent::PlaybackStopped {
                    stream_id: old_session.stream_id,
                    speaker_ip: room_ip.to_string(),
                    reason: Some(SpeakerRemovalReason::SpeakerTakenOver),
                    timestamp: now_millis(),
                });
            }
            self.sessions.insert(PlaybackSession {
                stream_id: stream_id.to_string(),
                speaker_ip: room_ip.to_string(),
                stream_url: rincon_uri.clone(),
                codec,
                role: GroupRole::Slave,
                coordinator_ip: Some(coordinator_ip.to_string()),
                coordinator_uuid: Some(coordinator_uuid.to_string()),
                old_group,
            });
            // Not a move of ours: only a STOPPED from before is ruled out.
            self.joined
                .lock()
                .insert(room_ip.to_string(), Instant::now());
            self.emit_event(StreamEvent::PlaybackStarted {
                stream_id: stream_id.to_string(),
                speaker_ip: room_ip.to_string(),
                stream_url: rincon_uri.clone(),
                timestamp: now_millis(),
            });
        }
        PlaybackResult {
            speaker_ip: room_ip.to_string(),
            success: true,
            stream_url: Some(rincon_uri),
            error: None,
        }
    }

    /// The rooms `groups` has in a group that a room leading a cast leads,
    /// which that cast has no session for: someone added them in the Sonos
    /// app, and they play the cast.
    pub(crate) fn joined_rooms(&self, groups: &[ZoneGroup]) -> Vec<JoinedRoom> {
        let mut joined = Vec::new();
        for group in group_rooms(groups) {
            let Some(leader) = group
                .rooms
                .iter()
                .find(|room| room.uuid == group.coordinator_uuid)
                .and_then(|room| self.sessions.get_by_speaker_ip(&room.ip))
                .filter(|session| session.role == GroupRole::Coordinator)
            else {
                continue;
            };
            joined.extend(
                group
                    .rooms
                    .into_iter()
                    .filter(|room| room.uuid != group.coordinator_uuid)
                    .filter(|room| self.sessions.get(&leader.stream_id, &room.ip).is_none())
                    .map(|room| JoinedRoom {
                        stream_id: leader.stream_id.clone(),
                        room,
                        coordinator_ip: leader.speaker_ip.clone(),
                        coordinator_uuid: group.coordinator_uuid.clone(),
                        codec: leader.codec,
                    }),
            );
        }
        joined
    }

    /// The rooms `groups` has outside the group of the cast room their
    /// session follows: someone took them out in the Sonos app, Sonos has
    /// handed them the cast's stream and their report of it is on its way, or
    /// `groups` trails a move of ours (see [`Self::follow_household`]).
    pub(crate) fn departed_rooms(&self, groups: &[ZoneGroup]) -> Vec<PlaybackSession> {
        self.sessions
            .all_sessions()
            .into_iter()
            .filter(|s| s.role == GroupRole::Slave)
            .filter(|s| {
                s.coordinator_ip.as_deref().is_some_and(|leader| {
                    matches!(placed(groups, &s.speaker_ip, leader), Placed::Elsewhere)
                })
            })
            .collect()
    }

    /// Brings the casts' rooms in line with what someone did in the Sonos
    /// app, some time after a list has shown it. A list can trail a move, so
    /// each room is asked, under the regroup lock, and is where it says it is
    /// (see [`Self::believed`]), also while the list lacks the leader it names,
    /// as after a restart. One that does not answer is left for the next
    /// refresh. One whose word does not count does not become a room of a cast,
    /// and leaves the one it is in if the list has it elsewhere.
    ///
    /// Each room of `joined` (see [`Self::joined_rooms`]) that is in its cast's
    /// group becomes a room of the cast, and the clients hear that it started
    /// playing; nothing is sent to it, as it plays already, at the level it
    /// has. One that still has a session with another stream waits until its
    /// own report has ended that session.
    ///
    /// Each room of `departed` (see [`Self::departed_rooms`]) that is elsewhere
    /// leaves the cast if it follows a room outside it (see
    /// [`Self::moved_to_a_stranger`]), or leads itself and has reported STOPPED
    /// since it came into the cast (see [`Self::stopped_since_moved`]): its own
    /// report may name no track, or never come, and a session left behind would
    /// keep the room from being added again. On port 1443 no report is waited for, as
    /// nothing there reports a room that follows another: a room still in the
    /// cast's group stays, though the cast may not have been found under its new
    /// leader yet, and any other was taken out.
    ///
    /// A room whose word is against a move of ours within [`OWN_MOVE_SETTLE`]
    /// only ends our trust in that move, and the next read judges it: its
    /// STOPPED may be from the switch, and its new leader may not list it yet.
    ///
    /// The joined rooms keep the group when the cast stops, as the household
    /// made it; no partners are recorded, so a room is never put back with
    /// one.
    pub(crate) async fn follow_household(
        &self,
        joined: &[JoinedRoom],
        departed: &[PlaybackSession],
    ) {
        let mut settle: Vec<Regrouped> = Vec::new();
        {
            let _regroup = self.lock_regroup().await;
            let ask = joined.iter().map(|j| &j.room.ip);
            let ask: Vec<String> = ask
                .chain(departed.iter().map(|d| &d.speaker_ip))
                .cloned()
                .collect();
            let own = self.own_groups(&ask).await;
            let said = self.believed(own.clone()).await;
            let groups = as_rooms_say(&self.sonos_state.groups.read(), &said);
            let departed = self.departed_rooms(&groups).into_iter();
            let mut departed: Vec<_> = departed
                .filter_map(|room| Some((own.get(&room.speaker_ip)?, room)))
                .collect();
            // A room that follows another goes by whether that one has left.
            departed.sort_by_key(|(own, room)| own.coordinator_ip != room.speaker_ip);
            for (own, room) in departed {
                let ip = &room.speaker_ip;
                // `groups` has the room alone if the list lacks the leader.
                let stays = said.contains_key(ip)
                    && (Some(&own.coordinator_uuid) == room.coordinator_uuid.as_ref()
                        || self.sonos.casts_on_group(&room.stream_id, &own.id));
                if stays || self.sessions.is_releasing(ip) {
                    continue;
                }
                if self.forget_move(ip) {
                    self.schedule_topology_refresh_in(Duration::ZERO);
                    continue;
                }
                let leads_itself = own.coordinator_ip == *ip;
                let reason = if self.moved_to_a_stranger(&groups, &room) {
                    SpeakerRemovalReason::SourceChanged
                } else if self.is_lan() || leads_itself && self.stopped_since_moved(ip) {
                    SpeakerRemovalReason::SpeakerStopped
                } else {
                    continue;
                };
                self.drop_regrouped_room(&room.stream_id, ip, reason).await;
                self.cleanup_stream_if_no_sessions(&room.stream_id);
                settle.push(Regrouped {
                    stream_id: room.stream_id,
                    left: None,
                });
            }
            for found in self.joined_rooms(&groups) {
                let ip = &found.room.ip;
                let seen_before = joined
                    .iter()
                    .any(|j| j.stream_id == found.stream_id && j.room.uuid == found.room.uuid);
                if !seen_before || !said.contains_key(ip) {
                    continue;
                }
                // An older client's start takes no regroup lock.
                let _start = self.sessions.lock_speaker_start(&found.stream_id, ip).await;
                if self.sessions.get_by_speaker_ip(ip).is_some()
                    || self.sessions.is_releasing(ip)
                    || !self.sessions.has_sessions_for_stream(&found.stream_id)
                {
                    continue;
                }
                log::info!(
                    "[Regroup] {ip} was added to the group of {} in the Sonos app; it is a room \
                     of the cast now (stream {})",
                    found.coordinator_ip,
                    found.stream_id
                );
                self.adopt_room(
                    ip,
                    &found.coordinator_ip,
                    &found.coordinator_uuid,
                    &found.stream_id,
                    found.codec,
                    Some(OldGroup {
                        coordinator_uuid: found.coordinator_uuid.clone(),
                        partners: Vec::new(),
                        kept: true,
                    }),
                );
                settle.push(Regrouped {
                    stream_id: found.stream_id.clone(),
                    left: None,
                });
            }
        }
        settle.dedup();
        for regrouped in settle {
            self.settle_sync_session(&regrouped).await;
        }
    }

    /// Ends the session of a room someone regrouped out of the cast, without
    /// sending it anything: the household has taken it. The clients are given
    /// `reason`.
    pub(crate) async fn drop_regrouped_room(
        &self,
        stream_id: &str,
        room_ip: &str,
        reason: SpeakerRemovalReason,
    ) {
        log::info!("[Regroup] {room_ip} was regrouped outside the cast; ending its session");
        self.end_room_session(stream_id, room_ip).await;
        self.emit_event(StreamEvent::PlaybackStopped {
            stream_id: stream_id.to_string(),
            speaker_ip: room_ip.to_string(),
            reason: Some(reason),
            timestamp: now_millis(),
        });
    }

    /// Ends the session `room_ip` has left over in `stream_id` from before
    /// it left the cast's group, as the room is added to the cast again:
    /// the clients hear only that it starts, once it has joined.
    pub(crate) async fn end_leftover_session(&self, stream_id: &str, room_ip: &str) {
        log::info!(
            "[Regroup] {room_ip} is added to stream {stream_id} again; ending the session it had \
             left over"
        );
        self.end_room_session(stream_id, room_ip).await;
    }

    /// Ends `room_ip`'s session in `stream_id`, its sync session and any
    /// promotion's hold on it, sending the speaker nothing.
    async fn end_room_session(&self, stream_id: &str, room_ip: &str) {
        self.sessions.remove(stream_id, room_ip);
        self.leave_sync_session(room_ip).await;
        self.room_left(stream_id, room_ip);
    }

    /// Ends the session of a speaker that switched to another source
    /// (`current_uri`), and, when it led the cast's group, the sessions of
    /// the rooms that follow it: they play the new source with it now.
    /// Nothing is sent to any speaker and nothing is put back: the
    /// household took the rooms.
    ///
    /// A leader that joined another group (`x-rincon:` naming a room outside
    /// the cast) left its followers behind instead: Sonos hands the cast's
    /// stream to one of them, which reports it once the topology names it a
    /// coordinator (see [`Self::follow_regroup`]), so their sessions are
    /// kept for that report to settle.
    ///
    /// A speaker the companion is moving off the stream itself (see
    /// [`PlaybackSessionStore::release`]) is left alone: that stop or
    /// promotion owns its session.
    ///
    /// Returns the stream the speaker played, if it had a session.
    pub(crate) fn end_after_source_change(
        &self,
        speaker_ip: &str,
        current_uri: &str,
    ) -> Option<String> {
        if self.sessions.is_releasing(speaker_ip) {
            log::debug!(
                "Source change on {speaker_ip} ignored: the companion is moving it off the stream"
            );
            return None;
        }
        let key = self.sessions.get_key_by_speaker_ip(speaker_ip)?;
        let stream_id = key.stream_id;
        let session = self.sessions.remove(&stream_id, speaker_ip)?;
        let left_its_group = is_rincon(current_uri);
        let followers: Vec<String> = if session.role == GroupRole::Coordinator && !left_its_group {
            self.sessions
                .get_slaves_for_coordinator(&stream_id, speaker_ip)
                .into_iter()
                .map(|(key, _)| key.speaker_ip)
                .collect()
        } else {
            Vec::new()
        };
        log::info!(
            "Removed playback session for {} due to source change (stream: {}, {} following){}",
            speaker_ip,
            stream_id,
            followers.len(),
            if left_its_group && session.role == GroupRole::Coordinator {
                "; it joined another group, so the rooms it led keep the cast"
            } else {
                ""
            }
        );
        let mut ended = vec![speaker_ip.to_string()];
        ended.extend(followers);
        for ip in &ended {
            self.end_session(&stream_id, ip, Some(SpeakerRemovalReason::SourceChanged));
        }
        // Release their sync sessions, as a stop does, a lone room's too: left
        // in it, its group's level would never be followed again, and the
        // next cast to take it would not read its own.
        ended.retain(|ip| self.arbiter.is_in_sync_session(ip));
        if !ended.is_empty() {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                let arbiter = Arc::clone(&self.arbiter);
                let callback_url = self.network.gena_callback_url();
                runtime.spawn(async move {
                    for ip in ended {
                        arbiter.leave_sync_session(&ip, &callback_url).await;
                    }
                });
            }
        }
        self.cleanup_stream_if_no_sessions(&stream_id);
        Some(stream_id)
    }

    /// Follows a regroup the household made within a cast: `speaker_ip`
    /// reports `current_uri` where its session expects another URI, and
    /// that URI still plays the cast. Either it is the cast's own stream
    /// and the room is not `stopped` (the room leads its group now: the
    /// leader left the group, or the two swapped), or it is `x-rincon:`
    /// naming another room of the same cast (the room follows that one
    /// now). Sonos keeps a group together when its leader changes, so the
    /// rooms that followed the old leader follow the new one, and so do the
    /// rooms that followed `speaker_ip`.
    ///
    /// Only the sessions are rewritten: nothing is sent to any speaker and
    /// no event is emitted, since every room still playing the cast keeps
    /// it. When a room takes the stream from the leader it followed, the
    /// topology says what became of that old leader: in the new leader's
    /// group it follows it now (a swap); outside it, it left the group, so
    /// its session ends here, with no event (Sonos stopped it, and its own
    /// Stopped report has told the clients); with the topology not caught
    /// up yet, its own report settles it.
    ///
    /// Anything else (another stream, a room outside the cast, another app,
    /// or a room left standing, stopped, on the cast's stream after it left
    /// the group) is a source change, and `None` is returned, as it is for
    /// a speaker the companion is moving off the stream itself (see
    /// [`PlaybackSessionStore::release`]).
    ///
    /// Returns what changed when the sessions were rewritten; then
    /// [`Self::settle_sync_session`] should follow.
    pub(crate) fn follow_regroup(
        &self,
        speaker_ip: &str,
        current_uri: &str,
        stopped: bool,
    ) -> Option<Regrouped> {
        if self.sessions.is_releasing(speaker_ip) {
            return None;
        }
        let session = self.sessions.get_by_speaker_ip(speaker_ip)?;
        let stream_id = session.stream_id.clone();
        let cast = self.sessions.sessions_for_stream(&stream_id);
        // The cast's own stream, as a room leading one of its groups has it,
        // or as the companion serves it when no such room is left (the
        // leader joined another group, leaving its followers the stream).
        let stream_url = cast
            .iter()
            .find(|s| s.role == GroupRole::Coordinator && !is_rincon(&s.stream_url))
            .map(|s| s.stream_url.clone())
            .unwrap_or_else(|| self.network.stream_url(&stream_id));

        let leader_ip = if same_stream(
            current_uri,
            &build_sonos_stream_uri(&stream_url, session.codec),
        ) {
            if stopped {
                log::debug!(
                    "[Regroup] {speaker_ip} reports the cast's stream, stopped: it left the                      cast's group"
                );
                return None;
            }
            speaker_ip.to_string()
        } else {
            let uuid = rincon_uuid(current_uri)?;
            cast.iter()
                .filter(|s| s.speaker_ip != speaker_ip)
                .find(|s| {
                    self.cast_room_uuid(s)
                        .is_some_and(|room| room.eq_ignore_ascii_case(uuid))
                })?
                .speaker_ip
                .clone()
        };

        let mut regrouped = Regrouped {
            stream_id: stream_id.clone(),
            left: None,
        };
        let leader_uuid = self.take_lead(
            &stream_id,
            &leader_ip,
            &stream_url,
            speaker_ip,
            &mut regrouped,
        )?;
        if leader_ip != speaker_ip {
            log::info!(
                "[Regroup] {speaker_ip} follows {leader_ip} now: the household regrouped the \
                 cast's rooms; the cast plays on (stream {stream_id})"
            );
            self.sessions.insert(PlaybackSession {
                role: GroupRole::Slave,
                stream_url: format!("x-rincon:{leader_uuid}"),
                coordinator_ip: Some(leader_ip.clone()),
                coordinator_uuid: Some(leader_uuid.clone()),
                old_group: moved(session.old_group),
                ..session
            });
            self.repoint_followers(&stream_id, speaker_ip, &leader_ip, &leader_uuid);
        }
        Some(regrouped)
    }

    /// The room `leader_ip` took the lead of `stream_id` from over port 1443,
    /// while the groups have not shown the two together since. By its session
    /// it follows `leader_ip`, as after a swap, but it may have been taken out.
    pub(crate) fn may_have_left(&self, stream_id: &str, leader_ip: &str) -> Option<String> {
        let (stream, before) = self.unplaced.lock().get(leader_ip)?.clone();
        (stream == stream_id).then_some(before)
    }

    /// Settles, by the groups as just read, which rooms that led a cast before
    /// only swapped with its new leader (see [`Self::may_have_left`]).
    pub(crate) fn settle_swaps(&self) {
        self.unplaced.lock().retain(|leader_ip, (_, before)| {
            !matches!(self.placed(before, leader_ip), Placed::InGroupOf)
        });
    }

    /// Whether `leader_ip` was seen to request `stream_id` since the room at
    /// `old_ip`, which led the cast before it, last did.
    fn asked_after(&self, stream_id: &str, leader_ip: &str, old_ip: &str) -> bool {
        let asked = |ip: &str| {
            let stream = self.stream_registry.get_stream(stream_id)?;
            stream.requested_at(ip.parse().ok()?)
        };
        asked(old_ip).is_some_and(|old| asked(leader_ip).is_some_and(|new| new >= old))
    }

    /// Makes `leader_ip` lead the cast's group in its session, playing the
    /// cast's `stream_url`, and moves the rooms that followed its old leader
    /// onto it. The old leader itself, unless it is `reporter` (whose own
    /// report places it), follows `leader_ip` when the topology puts it in
    /// its group, and leaves the cast when the topology has it elsewhere
    /// (recorded in `regrouped`). Returns the new leader's UUID, for its
    /// followers' URI; a room whose UUID is unknown cannot be followed, and
    /// gives `None`.
    fn take_lead(
        &self,
        stream_id: &str,
        leader_ip: &str,
        stream_url: &str,
        reporter: &str,
        regrouped: &mut Regrouped,
    ) -> Option<String> {
        let leader = self.sessions.get(stream_id, leader_ip)?;
        if leader.role == GroupRole::Coordinator {
            return self.cast_room_uuid(&leader);
        }
        let uuid = self.sonos_state.get_member_uuid_by_ip(leader_ip)?;
        self.forget_move(leader_ip);
        log::info!(
            "[Regroup] {leader_ip} leads the cast's group now: the household regrouped the \
             cast's rooms; the cast plays on (stream {stream_id})"
        );
        self.sessions.insert(PlaybackSession {
            stream_id: stream_id.to_string(),
            speaker_ip: leader_ip.to_string(),
            stream_url: stream_url.to_string(),
            codec: leader.codec,
            role: GroupRole::Coordinator,
            coordinator_ip: None,
            coordinator_uuid: Some(uuid.clone()),
            old_group: moved(leader.old_group),
        });
        let Some(old_ip) = leader.coordinator_ip else {
            return Some(uuid);
        };
        // Sonos can have handed it the stream before anything said so.
        if !self.asked_after(stream_id, leader_ip, &old_ip) {
            self.note_new_leader(stream_id, leader_ip, Instant::now(), None);
        }
        self.repoint_followers(stream_id, &old_ip, leader_ip, &uuid);
        if self.is_lan() {
            let unplaced = (stream_id.to_string(), old_ip.clone());
            self.unplaced.lock().insert(leader_ip.to_string(), unplaced);
            let led = (
                stream_id.to_string(),
                old_ip.clone(),
                tokio::time::Instant::now(),
            );
            self.led_before.lock().insert(leader_ip.to_string(), led);
        }
        if old_ip == reporter {
            return Some(uuid);
        }
        let Some(old) = self
            .sessions
            .get(stream_id, &old_ip)
            .filter(|old| old.role == GroupRole::Coordinator)
        else {
            return Some(uuid);
        };
        match self.placed(&old_ip, leader_ip) {
            Placed::InGroupOf => {
                log::info!("[Regroup] {old_ip} follows {leader_ip} now: the two swapped");
                self.sessions.insert(PlaybackSession {
                    role: GroupRole::Slave,
                    stream_url: format!("x-rincon:{uuid}"),
                    coordinator_ip: Some(leader_ip.to_string()),
                    coordinator_uuid: Some(uuid.clone()),
                    old_group: moved(old.old_group),
                    ..old
                });
            }
            Placed::Elsewhere => {
                log::info!(
                    "[Regroup] {old_ip} left the cast's group, handing it the stream; its \
                     session ends (stream {stream_id})"
                );
                self.sessions.remove(stream_id, &old_ip);
                self.room_left(stream_id, &old_ip);
                regrouped.left = Some(old_ip);
            }
            Placed::Unknown => {}
        }
        Some(uuid)
    }

    /// Whether the household is controlled over port 1443.
    pub(crate) fn is_lan(&self) -> bool {
        self.arbiter.route().is_lan()
    }

    /// The room that led `stream_id` until `speaker_ip` took its lead over
    /// port 1443 a moment ago. Given once: only the room's first request for
    /// the stream after that takes over from it.
    pub(crate) fn take_led_before(&self, stream_id: &str, speaker_ip: &str) -> Option<String> {
        let (stream, leader, at) = self.led_before.lock().remove(speaker_ip)?;
        (stream == stream_id && at.elapsed() < LED_BEFORE_FOR).then_some(leader)
    }

    /// The address of the room an `x-rincon:` URI names, from the topology.
    pub(crate) fn room_in(&self, uri: &str) -> Option<String> {
        let uuid = rincon_uuid(uri)?;
        let groups = self.sonos_state.groups.read();
        let mut members = groups.iter().flat_map(|g| &g.members);
        members
            .find(|m| m.uuid.eq_ignore_ascii_case(uuid))
            .map(|m| m.ip.clone())
    }

    /// Where the topology has `ip` against the group `leader_ip` leads.
    fn placed(&self, ip: &str, leader_ip: &str) -> Placed {
        placed(&self.sonos_state.groups.read(), ip, leader_ip)
    }

    /// Records every room of `stream_id` following `from_ip` as following
    /// `to_ip` instead (`to_ip` itself aside).
    fn repoint_followers(&self, stream_id: &str, from_ip: &str, to_ip: &str, to_uuid: &str) {
        for (key, follower) in self.sessions.get_slaves_for_coordinator(stream_id, from_ip) {
            if key.speaker_ip == to_ip {
                continue;
            }
            log::info!(
                "[Regroup] {} follows {to_ip} now, with its group",
                key.speaker_ip
            );
            self.sessions.insert(PlaybackSession {
                stream_url: format!("x-rincon:{to_uuid}"),
                coordinator_ip: Some(to_ip.to_string()),
                coordinator_uuid: Some(to_uuid.to_string()),
                old_group: moved(follower.old_group),
                ..follower
            });
        }
    }

    /// The room UUID of a cast session's speaker: a leader records its own,
    /// a follower's is read from the topology.
    fn cast_room_uuid(&self, session: &PlaybackSession) -> Option<String> {
        match session.role {
            GroupRole::Coordinator => session
                .coordinator_uuid
                .clone()
                .or_else(|| self.sonos_state.get_member_uuid_by_ip(&session.speaker_ip)),
            GroupRole::Slave => self.sonos_state.get_member_uuid_by_ip(&session.speaker_ip),
        }
    }

    /// Brings the sync sessions of a regrouped cast's rooms in line with
    /// its groups after [`Self::follow_regroup`], as a start or a stop
    /// would: while any room follows another, each room's own level is
    /// followed; once none does, each room's group level is followed again,
    /// and so is that of a room that left the cast.
    ///
    /// One settle runs at a time, each reading the sessions as they stand
    /// when it starts: two run side by side could each undo what the other
    /// just did.
    pub(crate) async fn settle_sync_session(&self, regrouped: &Regrouped) {
        let _settling = self.settle_lock.lock().await;
        if let Some(ip) = &regrouped.left {
            if self.sessions.get_by_speaker_ip(ip).is_none() && self.arbiter.is_in_sync_session(ip)
            {
                self.leave_sync_session(ip).await;
            }
        }
        let stream_id = &regrouped.stream_id;
        let ips = self.sessions.get_ips_for_stream(stream_id);
        if self.sessions.has_slaves_for_stream(stream_id) {
            let entering: Vec<String> = ips
                .into_iter()
                .filter(|ip| !self.arbiter.is_in_sync_session(ip))
                .collect();
            if !entering.is_empty() {
                let callback_url = self.network.gena_callback_url();
                self.arbiter
                    .enter_sync_session(&entering, &callback_url)
                    .await;
                self.announce_own_levels(entering).await;
            }
        } else {
            for ip in ips {
                if self.arbiter.is_in_sync_session(&ip) {
                    self.leave_sync_session(&ip).await;
                }
            }
        }
    }

    /// Enters the sync session for every speaker of `stream_id`.
    pub(crate) async fn enter_stream_sync_session(&self, stream_id: &str) {
        self.enter_sync_session(stream_id).await;
    }

    /// Sets the topology refresh notifier.
    pub fn set_topology_refresh(&mut self, notify: Arc<Notify>) {
        self.topology_refresh = Some(notify);
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Private helpers
    // ─────────────────────────────────────────────────────────────────────────────

    /// Emits a stream event to all listeners.
    fn emit_event(&self, event: StreamEvent) {
        self.emitter.emit_stream(event);
    }

    /// Schedules a delayed topology refresh.
    ///
    /// Sonos needs time to propagate zone group changes internally after
    /// accepting a join/unjoin command. A direct SOAP query immediately after
    /// would return stale data.
    pub(crate) fn schedule_topology_refresh(&self) {
        self.schedule_topology_refresh_in(Duration::from_millis(500));
    }

    /// Schedules a topology refresh `delay` from now.
    pub(crate) fn schedule_topology_refresh_in(&self, delay: Duration) {
        if let Some(ref notify) = self.topology_refresh {
            let notify = Arc::clone(notify);
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                notify.notify_one();
            });
        }
    }

    /// Enters a sync session for all speakers in the given stream.
    async fn enter_sync_session(&self, stream_id: &str) {
        let callback_url = self.network.gena_callback_url();
        let speaker_ips = self.sessions.get_ips_for_stream(stream_id);
        let entering: Vec<String> = speaker_ips
            .iter()
            .filter(|ip| !self.arbiter.is_in_sync_session(ip))
            .cloned()
            .collect();
        self.arbiter
            .enter_sync_session(&speaker_ips, &callback_url)
            .await;
        self.announce_own_levels(entering).await;
    }

    /// Reads the own level and mute of each room that has just entered the
    /// sync session, once they are followed, and records and broadcasts them
    /// as its `own` events.
    ///
    /// A room's own level otherwise comes only from the first
    /// RenderingControl event after subscribing, and Sonos sends nothing
    /// more until the level changes. That first event is lost when it
    /// reaches the callback before the subscribe reply is handled (its SID
    /// is not known yet), so a room that joins a cast without a level change
    /// would show no level for as long as it plays. The reads are made in
    /// parallel and each is short, so the start waits little for them; an
    /// event handled after them is newer and replaces what they recorded.
    async fn announce_own_levels(&self, ips: Vec<String>) {
        let Some(volume) = self.volume.as_deref() else {
            return;
        };
        let reads = ips.iter().map(|ip| async move {
            let (level, muted) = futures::future::join(
                read_own(|| volume.get_speaker_volume(ip)),
                read_own(|| volume.get_speaker_mute(ip)),
            )
            .await;
            (ip, level, muted)
        });
        for (ip, level, muted) in futures::future::join_all(reads).await {
            if let Some(level) = level {
                self.sonos_state.group_volumes.insert(ip.clone(), level);
            } else {
                log::debug!("[SyncGroupManager] {ip}: could not read its own level");
            }
            if let Some(muted) = muted {
                self.sonos_state.group_mutes.insert(ip.clone(), muted);
            }
            self.emit_own_level(ip, level, muted);
        }
    }

    /// Broadcasts what is known of the own level and mute of the room at `ip`.
    fn emit_own_level(&self, ip: &str, level: Option<u8>, muted: Option<bool>) {
        if let Some(volume) = level {
            self.emitter.emit_sonos(SonosEvent::GroupVolume {
                speaker_ip: ip.to_string(),
                volume,
                fixed: None,
                own: true,
                timestamp: now_millis(),
            });
        }
        if let Some(muted) = muted {
            self.emitter.emit_sonos(SonosEvent::GroupMute {
                speaker_ip: ip.to_string(),
                muted,
                own: true,
                timestamp: now_millis(),
            });
        }
    }

    /// Broadcasts that the room at `ip` could not be stopped, then its own
    /// level and mute as last heard.
    ///
    /// A client may have dropped them as it asked for the stop, and Sonos
    /// sends them again only when they change. The speaker is not asked, as
    /// it may not be answering.
    fn emit_stop_failed(
        &self,
        stream_id: &str,
        ip: &str,
        error: &SoapError,
        reason: Option<SpeakerRemovalReason>,
    ) {
        self.emit_event(StreamEvent::PlaybackStopFailed {
            stream_id: stream_id.to_string(),
            speaker_ip: ip.to_string(),
            error: error.to_string(),
            reason,
            timestamp: now_millis(),
        });
        // Outside a sync session what was heard is its group's level.
        if self.arbiter.is_in_sync_session(ip) {
            let level = self.sonos_state.group_volumes.get(ip).map(|v| *v);
            let muted = self.sonos_state.group_mutes.get(ip).map(|m| *m);
            self.emit_own_level(ip, level, muted);
        }
    }

    /// Leaves a sync session for a single speaker.
    async fn leave_sync_session(&self, speaker_ip: &str) {
        let callback_url = self.network.gena_callback_url();
        self.arbiter
            .leave_sync_session(speaker_ip, &callback_url)
            .await;
    }

    /// Cleans up a stream if no playback sessions remain.
    pub(crate) fn cleanup_stream_if_no_sessions(&self, stream_id: &str) {
        let has_remaining_sessions = self.sessions.has_sessions_for_stream(stream_id);

        if !has_remaining_sessions {
            log::info!(
                "[SyncGroupManager] Last speaker removed from stream {}, ending stream",
                stream_id
            );
            self.stream_registry.remove_stream(stream_id);
            self.emit_event(StreamEvent::Ended {
                stream_id: stream_id.to_string(),
                timestamp: now_millis(),
            });
        }
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Stop orchestration
    // ─────────────────────────────────────────────────────────────────────────────

    /// Room UUIDs of the speakers of `sessions`, as `seen` names them.
    fn room_uuids(&self, seen: &Household, sessions: &[PlaybackSession]) -> HashSet<String> {
        sessions
            .iter()
            .filter_map(|s| self.room_uuid(seen, &s.speaker_ip))
            .collect()
    }

    /// The room UUID of the speaker at `ip`: from `seen`, else the cache.
    fn room_uuid(&self, seen: &Household, ip: &str) -> Option<String> {
        seen.uuid_of(ip)
            .or_else(|| self.sonos_state.get_member_uuid_by_ip(ip))
    }

    /// The household as a stop sees it: read fresh when anything may need
    /// putting back or checking, else the cache. A room of the cast that the
    /// read has elsewhere is asked itself (see [`Self::ask_rooms`]), also soon
    /// after a move of ours: the read can trail that, or the room has been
    /// moved on since.
    async fn household_for_stop(&self, sessions: &[PlaybackSession]) -> Household {
        let needs_fresh = sessions
            .iter()
            .any(|s| s.role == GroupRole::Slave || s.old_group.is_some());
        if !needs_fresh {
            return self.cached_household();
        }
        let ips: Vec<String> = sessions.iter().map(|s| s.speaker_ip.clone()).collect();
        let mut seen = self.fresh_household(&ips).await;
        let elsewhere: Vec<String> = sessions
            .iter()
            .filter(|s| !seen.lists_under(&s.speaker_ip, s.coordinator_uuid.as_deref()))
            .map(|s| s.speaker_ip.clone())
            .collect();
        let leaving: Vec<Leaving> = sessions
            .iter()
            .filter_map(|s| self.leaving(&seen, s))
            .collect();
        self.ask_rooms(&mut seen, elsewhere, &leaving).await;
        seen
    }

    /// Asks the rooms at `ask` where they are, and those whose place in the
    /// list decides where `leaving` go back to, if it is in doubt (see
    /// [`Household::unplace`]). Their word counts over the list (see
    /// [`Self::believed`]). With no answer, the leader of an old partner stays
    /// unknown, and any other room stays where `seen` has it. So does one whose
    /// word says nothing of a room that was moved on: Sonos has just moved it
    /// along with its cast (see [`OwnMove::carried`]), or it still has its cast
    /// with it (see [`Self::has_its_cast_still`]).
    async fn ask_rooms(&self, seen: &mut Household, mut ask: Vec<String>, leaving: &[Leaving]) {
        let sessions = self.sessions.all_sessions().into_iter();
        let casts = sessions
            .filter_map(|s| Some((self.room_uuid(seen, &s.speaker_ip)?, s.coordinator_uuid)))
            .collect();
        ask.extend(seen.unplace(leaving, &casts));
        let moves = self.own_moves();
        let mut said = self.believed(self.own_groups(&ask).await).await;
        said.retain(|ip, group| {
            let carried = moves.get(ip).is_some_and(|moved| moved.carried);
            !carried && !self.has_its_cast_still(ip, group)
        });
        seen.trust(said.into_iter().map(|(ip, g)| (ip, g.coordinator_uuid)));
    }

    /// The rooms a join of ours moved within [`OWN_MOVE_SETTLE`], to the
    /// coordinator's UUID and when: the topology monitor does not take them
    /// for coordinators from a read that trails the move.
    pub(crate) fn own_moves(&self) -> OwnMoves {
        let mut moves = self.moves.lock();
        moves.retain(|_, moved| moved.at.elapsed() < OWN_MOVE_SETTLE);
        moves.clone()
    }

    /// Whether the room at `ip` last reported STOPPED, and reported it after
    /// it came into the cast. An older one says nothing of where it is now: a
    /// room that follows another is often not subscribed to, and a joined
    /// room's next report, like the grouping read, can be seconds behind the
    /// join (8 s, 2026-12-19). A room the household really takes out stands
    /// alone, and its own subscription's first report is a fresh STOPPED.
    fn stopped_since_moved(&self, ip: &str) -> bool {
        let state = &self.sonos_state;
        let stopped = state
            .transport_states
            .get(ip)
            .is_some_and(|s| *s == TransportState::Stopped);
        let since_move = match self.joined.lock().get(ip) {
            Some(joined) => state
                .transport_state_received
                .get(ip)
                .is_some_and(|heard| *heard > *joined),
            None => true,
        };
        stopped && since_move
    }

    /// Whether `groups` has `room`, a room of a cast, following a room that
    /// cast has no session for. It never leads a group on the way there, so
    /// it is not subscribed to and reports nothing: the grouping is all that
    /// tells. A room following one of its cast is still in it: Sonos has
    /// handed that one the stream.
    fn moved_to_a_stranger(&self, groups: &[ZoneGroup], room: &PlaybackSession) -> bool {
        let ip = &room.speaker_ip;
        group_of(groups, ip).is_some_and(|g| {
            g.coordinator_ip != *ip
                && self
                    .sessions
                    .get(&room.stream_id, &g.coordinator_ip)
                    .is_none()
        })
    }

    /// Whether the room at `ip`, which says it is in `group`, is there with other
    /// rooms of its cast, one of which leads them instead of the cast's leader:
    /// Sonos does that when the leader is taken out in the app. Two rooms taken
    /// out as a group say the same.
    fn has_its_cast_still(&self, ip: &str, group: &ZoneGroup) -> bool {
        let Some(room) = self.sessions.get_by_speaker_ip(ip) else {
            return false;
        };
        let in_cast = |ip: &str| self.sessions.get(&room.stream_id, ip).is_some();
        room.coordinator_uuid.as_ref() != Some(&group.coordinator_uuid)
            && in_cast(&group.coordinator_ip)
            && group.members.iter().any(|m| m.ip != ip && in_cast(&m.ip))
    }

    /// Forgets the last move of ours of `ip`, as the room is about to leave
    /// the group it was moved to, or has. Returns whether there was one.
    pub(crate) fn forget_move(&self, ip: &str) -> bool {
        self.moves.lock().remove(ip).is_some()
    }

    /// Forgets every move of ours, as [`OWN_MOVE_SETTLE`] on.
    #[cfg(test)]
    pub(crate) fn settle_moves(&self) {
        self.moves.lock().clear();
    }

    /// Records that a join of ours has just moved `room_ip`, a room of a
    /// cast, to `coordinator_uuid`, also for as long as its session lasts
    /// (see [`Self::stopped_since_moved`]).
    fn note_move(&self, room_ip: &str, coordinator_uuid: &str) {
        self.note_rejoin(room_ip, coordinator_uuid, false);
        self.joined
            .lock()
            .insert(room_ip.to_string(), Instant::now());
    }

    /// Records that a join of ours has just moved `room_ip` to
    /// `coordinator_uuid`, a room put back into its old group as well as a
    /// room of a cast or a promoted room (see [`OwnMoves`]), for the reads
    /// that trail it (see [`Household::moved`]). Or that Sonos has, which
    /// `carried` it along (see [`OwnMove::carried`]).
    fn note_rejoin(&self, room_ip: &str, coordinator_uuid: &str, carried: bool) {
        let moved = OwnMove {
            coordinator_uuid: coordinator_uuid.to_string(),
            at: tokio::time::Instant::now(),
            carried,
        };
        self.moves.lock().insert(room_ip.to_string(), moved);
    }

    /// Splits a cast group's slaves for a stop: rooms to make leave, rooms
    /// that stay grouped with the coordinator because they were grouped with
    /// it before the cast, and rooms someone else has regrouped since, which
    /// get nothing at all.
    fn split_slaves(&self, seen: &Household, slaves: Vec<PlaybackSession>) -> SlaveSplit {
        let mut split = SlaveSplit::default();
        for slave in slaves {
            if !seen.still_follows(&slave.speaker_ip, slave.coordinator_uuid.as_deref()) {
                log::info!(
                    "[GroupSync] {} was regrouped by someone else; leaving it alone",
                    slave.speaker_ip
                );
                self.forget_move(&slave.speaker_ip);
                split.regrouped.push(slave);
            } else if slave.old_group.as_ref().is_some_and(|g| g.kept) {
                split.stay.push(slave);
            } else {
                split.leave.push(slave);
            }
        }
        split
    }

    /// Whether the cast coordinator at `ip` is put back when it stops: it
    /// left a group for the cast (or every room it kept has gone), no room
    /// stays in its group (`keeps_partners`; one the household added does),
    /// and it still leads a group of cast rooms only, so nobody else
    /// regrouped it.
    fn coordinator_goes_back(
        &self,
        seen: &Household,
        coordinator: &PlaybackSession,
        cast_rooms: &HashSet<String>,
        keeps_partners: bool,
    ) -> bool {
        if coordinator.old_group.is_none() || keeps_partners {
            return false;
        }
        let ours = self
            .room_uuid(seen, &coordinator.speaker_ip)
            .is_some_and(|uuid| seen.leads_only(&uuid, cast_rooms));
        if !ours {
            log::info!(
                "[GroupSync] {} was regrouped by someone else; not putting it back",
                coordinator.speaker_ip
            );
        }
        ours
    }

    /// A [`Leaving`] for a room that recorded its old group.
    fn leaving(&self, seen: &Household, session: &PlaybackSession) -> Option<Leaving> {
        let old_group = session.old_group.clone()?;
        Some(Leaving {
            uuid: self.room_uuid(seen, &session.speaker_ip)?,
            ip: session.speaker_ip.clone(),
            old_group,
        })
    }

    /// Puts rooms that have just left a cast back into the groups they were
    /// in (see [`plan_restore`]), with no Play. Every room of the cast that
    /// is not being put back is listed in `other_cast_rooms`, so no room is
    /// ever sent into a group the cast still plays in, nor into one where
    /// another cast plays, whose sound it would take up. Best effort: a room
    /// that cannot be put back is left standing alone.
    async fn put_back(
        &self,
        seen: &Household,
        leaving: &[Leaving],
        other_cast_rooms: &HashSet<String>,
    ) -> usize {
        if leaving.is_empty() {
            return 0;
        }
        // The rooms as well as their leaders: the list can still have a room
        // where it was before its cast. The leaving rooms can still have the
        // sessions that are ending.
        let sessions = self.sessions.all_sessions();
        let mut busy = self.room_uuids(seen, &sessions);
        busy.extend(sessions.into_iter().filter_map(|s| s.coordinator_uuid));
        busy.retain(|uuid| !leaving.iter().any(|room| room.uuid == *uuid));
        let rejoins = plan_restore(leaving, &seen.coordinator_of, other_cast_rooms, &busy);
        let futures = rejoins.iter().map(|rejoin| async move {
            match self
                .sonos
                .rejoin_group(&rejoin.ip, &rejoin.coordinator_uuid)
                .await
            {
                Ok(()) => {
                    self.note_rejoin(&rejoin.ip, &rejoin.coordinator_uuid, false);
                    log::info!("[GroupSync] Put {} back into its old group", rejoin.ip);
                }
                Err(e) => log::warn!(
                    "[GroupSync] Could not put {} back into its old group: {} (left standing alone)",
                    rejoin.ip,
                    e
                ),
            }
        });
        futures::future::join_all(futures).await;
        *self.last_left.lock() = Some(tokio::time::Instant::now());
        rejoins.len()
    }

    /// Puts back the rooms a failed cast start moved: called by the start
    /// path, which already holds the regroup lock. The grouping is read
    /// fresh, since the start itself may just have promoted a room.
    pub(crate) async fn put_back_after_failed_start(
        &self,
        moved: &[(String, OldGroup)],
        other_cast_rooms: &HashSet<String>,
    ) {
        if moved.is_empty() {
            return;
        }
        let ips: Vec<String> = moved.iter().map(|(ip, _)| ip.clone()).collect();
        let mut seen = self.fresh_household(&ips).await;
        let leaving: Vec<Leaving> = moved
            .iter()
            .filter_map(|(ip, old_group)| {
                Some(Leaving {
                    uuid: self.room_uuid(&seen, ip)?,
                    ip: ip.clone(),
                    old_group: old_group.clone(),
                })
            })
            .collect();
        self.ask_rooms(&mut seen, Vec::new(), &leaving).await;
        if self.put_back(&seen, &leaving, other_cast_rooms).await > 0 {
            self.schedule_topology_refresh();
        }
    }

    /// Stops every speaker of `stream_ids` (best effort), puts their rooms
    /// back, and ends the streams: their HTTP is closed before the speaker
    /// calls, and their sessions are removed after them.
    ///
    /// The HTTP goes first as the client has often stopped sending audio by
    /// now, and a speaker waiting for more on an open connection leaves a stop
    /// unanswered for about 10 s, on UPnP and port 1443 alike. With it closed,
    /// a Play:1 answered within 0.1 s and read STOPPED about 0.1 s later, so
    /// it was not playing out its buffer (AAC over UPnP, muted, 2026-12-23).
    ///
    /// All of it runs under the regroup lock, and the speakers are read from
    /// the sessions only once the lock is held: a cast start still joining
    /// rooms finishes first, so the rooms it joined are stopped and put back
    /// too, and once the lock is released the streams are gone, so a start
    /// queued behind it finds no stream to play.
    ///
    /// With `budget`, the speaker calls are cut off that long after the
    /// lock is held (a shutdown bounds them); the streams still end. The
    /// wait for the lock is not counted: a cast start in flight is bounded by
    /// its own speaker timeouts, and counting it would leave rooms it joined
    /// playing and out of their groups.
    pub async fn stop_streams(&self, stream_ids: &[String], budget: Option<Duration>) {
        let _regroup = self.lock_regroup().await;
        let by = budget.map(|budget| tokio::time::Instant::now() + budget);
        // The stop switches every room to its queue, out of the group or back
        // into an old one before the sessions are removed below: none of
        // their NOTIFYs is a source change meanwhile.
        let _releasing = self.sessions.release(
            stream_ids
                .iter()
                .flat_map(|id| self.sessions.get_ips_for_stream(id)),
        );
        for stream_id in stream_ids {
            self.stream_registry.remove_stream(stream_id);
        }
        match by {
            Some(deadline) => {
                if tokio::time::timeout_at(deadline, self.stop_locked(stream_ids))
                    .await
                    .is_err()
                {
                    log::warn!("[GroupSync] Ran out of time stopping and putting rooms back");
                    self.schedule_topology_refresh();
                }
            }
            None => self.stop_locked(stream_ids).await,
        }
        for stream_id in stream_ids {
            self.end_all_sessions(stream_id);
        }
    }

    /// The speaker calls of [`Self::stop_streams`], under the regroup lock,
    /// with the grouping read fresh:
    /// 1. Slaves leave the cast's group, except rooms that were grouped with
    ///    the coordinator before the cast (they stay with it) and rooms
    ///    someone else has regrouped since (they are not touched).
    /// 2. Coordinators are stopped and switched to their queue.
    /// 3. Rooms that left a group for the cast are put back (see
    ///    [`plan_restore`]), with no Play; the coordinator only if it still
    ///    leads a group of cast rooms only and every slave that had to leave
    ///    it did. A slave that could not leave stays where it is.
    ///
    /// A speaker whose session belongs to another stream is never touched,
    /// so this teardown cannot silence a cast that has just replaced it.
    async fn stop_locked(&self, stream_ids: &[String]) {
        let mut coordinators: Vec<PlaybackSession> = Vec::new();
        let mut slaves = Vec::new();
        for stream_id in stream_ids {
            for ip in self.sessions.get_ips_for_stream(stream_id) {
                let Some(session) = self.sessions.get(stream_id, &ip) else {
                    continue;
                };
                match session.role {
                    GroupRole::Coordinator => coordinators.push(session),
                    GroupRole::Slave => slaves.push(session),
                }
            }
        }
        if coordinators.is_empty() && slaves.is_empty() {
            return;
        }

        let all: Vec<PlaybackSession> = coordinators.iter().chain(&slaves).cloned().collect();
        let seen = self.household_for_stop(&all).await;
        let any_slaves = !slaves.is_empty();
        let split = self.split_slaves(&seen, slaves);
        let cast_rooms = self.room_uuids(&seen, &all);

        log::debug!(
            "[GroupSync] stop: {} coordinators, {} slaves leaving, {} staying, {} regrouped",
            coordinators.len(),
            split.leave.len(),
            split.stay.len(),
            split.regrouped.len()
        );

        // Both blocks end with leave_sync_session so the arbiter clears sync_ips
        // and restores GroupRenderingControl subscriptions for each speaker.
        // Without this, sync_ips retains stale entries indefinitely (no GENA
        // expiry), causing TopologyMonitor to permanently skip GRC subscriptions.

        // Block 1 (parallel across slaves): leave_group → leave_sync_session
        let stuck = self.leave_slaves(&split).await;

        // Block 2 (parallel across coordinators, AFTER block 1):
        // stop → switch_to_queue → leave_sync_session
        {
            let futures: Vec<_> = coordinators
                .iter()
                .map(|session| async move {
                    let ip = &session.speaker_ip;
                    if let Err(e) = self.sonos.stop(ip).await {
                        log::warn!("[GroupSync] Failed to stop {}: {}", ip, e);
                    }

                    if let Some(uuid) = self.sonos_state.get_coordinator_uuid_by_ip(ip) {
                        if let Err(e) = self.sonos.switch_to_queue(ip, &uuid).await {
                            log::warn!("[GroupSync] Failed to switch {} to queue: {}", ip, e);
                        }
                    }

                    self.leave_sync_session(ip).await;
                })
                .collect();
            futures::future::join_all(futures).await;
        }

        // Block 3: put the rooms back.
        let mut leaving: Vec<Leaving> = split
            .leave
            .iter()
            .filter(|s| !stuck.contains(&s.speaker_ip))
            .filter_map(|s| self.leaving(&seen, s))
            .collect();
        for session in &coordinators {
            let ip = session.speaker_ip.as_str();
            let follows = |s: &PlaybackSession| s.coordinator_ip.as_deref() == Some(ip);
            if split
                .leave
                .iter()
                .any(|s| follows(s) && stuck.contains(&s.speaker_ip))
            {
                log::warn!("[GroupSync] A room still follows {ip}; not putting {ip} back");
                continue;
            }
            let keeps_partners = split.stay.iter().any(follows);
            if self.coordinator_goes_back(&seen, session, &cast_rooms, keeps_partners) {
                leaving.extend(self.leaving(&seen, session));
            }
        }
        let gone: HashSet<&str> = leaving.iter().map(|l| l.uuid.as_str()).collect();
        let others: HashSet<String> = cast_rooms
            .iter()
            .filter(|uuid| !gone.contains(uuid.as_str()))
            .cloned()
            .collect();
        let restored = self.put_back(&seen, &leaving, &others).await;

        if any_slaves || restored > 0 {
            self.schedule_topology_refresh();
        }
    }

    /// Makes the slaves in `split.leave` leave the cast's group, in
    /// parallel, and releases every slave's sync session. Returns the IPs of
    /// the slaves that could not leave: they still follow their coordinator.
    async fn leave_slaves(&self, split: &SlaveSplit) -> HashSet<String> {
        let leaving = split.leave.iter().map(|s| (s, true));
        let others = split
            .stay
            .iter()
            .chain(&split.regrouped)
            .map(|s| (s, false));
        let futures: Vec<_> = leaving
            .chain(others)
            .map(|(session, leave)| async move {
                let ip = &session.speaker_ip;
                let mut stuck = None;
                if leave {
                    self.forget_move(ip);
                    if let Err(e) = self.sonos.leave_group(ip).await {
                        log::warn!("[GroupSync] Failed to unjoin slave {}: {}", ip, e);
                        stuck = Some(ip.clone());
                    }
                }
                self.leave_sync_session(ip).await;
                stuck
            })
            .collect();
        futures::future::join_all(futures)
            .await
            .into_iter()
            .flatten()
            .collect()
    }

    /// Tears down a speaker from a stream: leaves the sync session, removes
    /// its session, and emits a `PlaybackStopped` event.
    pub(crate) async fn teardown_speaker(
        &self,
        stream_id: &str,
        speaker_ip: &str,
        reason: Option<SpeakerRemovalReason>,
    ) {
        self.moves.lock().remove(speaker_ip);
        self.joined.lock().remove(speaker_ip);
        self.leave_sync_session(speaker_ip).await;
        self.end_session(stream_id, speaker_ip, reason);
    }

    /// Ends the session of a cast's old coordinator, as
    /// [`Self::teardown_speaker`] does. One that is `lost` (it does not
    /// answer) is sent nothing: its subscriptions are dropped here only (see
    /// [`SubscriptionArbiter::forget`]), what the stream still sends it is
    /// ended from this end (see [`crate::stream::StreamState::end_deliveries_to`]),
    /// and it is watched in case it comes back (see
    /// [`Self::stop_if_it_comes_back`]).
    async fn end_speaker(
        &self,
        stream_id: &str,
        speaker_ip: &str,
        reason: Option<SpeakerRemovalReason>,
        lost: bool,
    ) {
        if !lost {
            self.teardown_speaker(stream_id, speaker_ip, reason).await;
            return;
        }
        let found_lost = std::time::Instant::now();
        self.arbiter.forget(speaker_ip);
        self.sonos.forget(speaker_ip);
        if let (Some(stream), Ok(ip)) = (
            self.stream_registry.get_stream(stream_id),
            speaker_ip.parse(),
        ) {
            // Under its start lock, so a start of this stream on it that is
            // under way (the speaker back, started again by an older client,
            // which takes no regroup lock) finishes first, and its fetch is
            // then left alone as newer than the loss. Off the hand-on's path:
            // the lock may be held by a SOAP call to the lost speaker that
            // runs to its timeout, which the room taking over must not wait
            // for. The stream is held weakly while it waits: a strong hold
            // would keep a cast stopped meanwhile from ending, and one that
            // has ended closes what is stuck on it itself.
            let sessions = Arc::clone(&self.sessions);
            let stream = Arc::downgrade(&stream);
            let (stream_id, speaker_ip) = (stream_id.to_string(), speaker_ip.to_string());
            tokio::spawn(async move {
                let _start = sessions.lock_speaker_start(&stream_id, &speaker_ip).await;
                if let Some(stream) = stream.upgrade() {
                    stream.end_deliveries_to(ip, found_lost);
                }
            });
        }
        if let Some(session) = self.sessions.get(stream_id, speaker_ip) {
            self.stop_if_it_comes_back(stream_id, speaker_ip, session.stream_url);
        }
        self.end_session(stream_id, speaker_ip, reason);
    }

    /// Acts on the cast `stream_id` whose leader at `leader_ip` is lost, with
    /// `lost_rooms` the rooms following it found lost too, for `reason`
    /// ([`SpeakerRemovalReason::SpeakerLost`] or
    /// [`SpeakerRemovalReason::NetworkLost`]).
    ///
    /// The lost rooms that still follow it end first, as `playback_stopped`,
    /// so the cast is handed on only to a room not found lost. Then the
    /// leader is removed with `reason` (see
    /// [`Self::stop_speaker_for_stream`]): the cast is handed on to a room
    /// that follows it then, or, with none left, it ends, the leader last,
    /// so a client's last word on the cast is `reason`. None of the lost
    /// speakers is sent anything; each is only forgotten here (see
    /// [`Self::end_speaker`]).
    ///
    /// Under the regroup lock. A cast whose leader is no longer `leader_ip`
    /// is left as it is.
    ///
    /// # Returns
    /// The speakers whose sessions ended.
    pub(crate) async fn hand_on_lost_cast(
        &self,
        stream_id: &str,
        leader_ip: &str,
        lost_rooms: &[String],
        reason: SpeakerRemovalReason,
    ) -> Vec<String> {
        let _regroup = self.lock_regroup().await;
        let leads = self
            .sessions
            .get(stream_id, leader_ip)
            .is_some_and(|session| session.role == GroupRole::Coordinator);
        if !leads {
            return Vec::new();
        }
        let mut ended = Vec::new();
        for (key, _) in self
            .sessions
            .get_slaves_for_coordinator(stream_id, leader_ip)
        {
            if lost_rooms.contains(&key.speaker_ip) {
                let reason = Some(SpeakerRemovalReason::PlaybackStopped);
                self.end_speaker(stream_id, &key.speaker_ip, reason, true)
                    .await;
                ended.push(key.speaker_ip);
            }
        }
        if !ended.is_empty() {
            self.schedule_topology_refresh();
        }
        ended.extend(
            self.stop_speaker_for_stream_locked(stream_id, leader_ip, Some(reason), true)
                .await,
        );
        ended
    }

    /// Ends the cast `stream_id` whose leader at `leader_ip` answers but
    /// cannot go on, for `reason`, as a normal stop does: its followers
    /// leave its group, it is stopped, and their rooms are put back (see
    /// [`Self::stop_coordinator_and_slaves`]). The leader ends last, so a
    /// client's last word on the cast is `reason`.
    ///
    /// Under the regroup lock. A cast whose leader is no longer `leader_ip`
    /// is left as it is.
    ///
    /// # Returns
    /// The speakers whose sessions ended.
    pub(crate) async fn end_cast(
        &self,
        stream_id: &str,
        leader_ip: &str,
        reason: SpeakerRemovalReason,
    ) -> Vec<String> {
        let _regroup = self.lock_regroup().await;
        let leads = self
            .sessions
            .get(stream_id, leader_ip)
            .is_some_and(|session| session.role == GroupRole::Coordinator);
        if !leads {
            return Vec::new();
        }
        let _releasing = self
            .sessions
            .release(self.sessions.get_ips_for_stream(stream_id));
        let seen = self
            .household_for_stop(&self.sessions.sessions_for_stream(stream_id))
            .await;
        let grouped = self.sessions.has_slaves_for_stream(stream_id);
        let stopped = self
            .stop_coordinator_and_slaves(&seen, stream_id, leader_ip, Some(reason), None, false)
            .await;
        if grouped && !stopped.is_empty() {
            self.schedule_topology_refresh();
        }
        stopped
    }

    /// Stops a lost speaker that comes back still playing `stream_id`.
    ///
    /// One cut off from the network rather than unplugged still has the
    /// stream as its current item, and may play it again once it is back,
    /// alone and out of step with the rooms that carried on, with no session
    /// for anything to stop it by. So while the stream lasts and it is in
    /// no cast it is asked whether it is back, [`COME_BACK_CHECK`] after
    /// each time it did not answer (each takes up to
    /// [`crate::protocol_constants::SPEAKER_CONNECT_TIMEOUT_SECS`] to fail,
    /// so about every 9 s), and once it says what it plays it is stopped if
    /// that is this stream. Under its start lock, so a start of this stream
    /// on it meanwhile is not undone.
    fn stop_if_it_comes_back(&self, stream_id: &str, speaker_ip: &str, stream_url: String) {
        let sonos = Arc::clone(&self.sonos);
        let sessions = Arc::clone(&self.sessions);
        let registry = Arc::clone(&self.stream_registry);
        let (stream_id, ip) = (stream_id.to_string(), speaker_ip.to_string());
        tokio::spawn(async move {
            let free = || {
                registry.get_stream(&stream_id).is_some()
                    && sessions.get_by_speaker_ip(&ip).is_none()
            };
            loop {
                tokio::time::sleep(COME_BACK_CHECK).await;
                if !free() {
                    return;
                }
                if sonos.probe(&ip).await.is_err() {
                    continue;
                }
                let _start = sessions.lock_speaker_start(&stream_id, &ip).await;
                if !free() {
                    return;
                }
                // A read that fails says nothing: port 1443 may still be
                // refusing or waiting out its reconnect backoff.
                let Ok(position) = sonos.get_position_info(&ip).await else {
                    continue;
                };
                if same_stream(&position.track_uri, &stream_url) {
                    log::info!(
                        "[GroupSync] Lost speaker {ip} came back playing {stream_id}; stopping it"
                    );
                    if let Err(e) = sonos.stop(&ip).await {
                        log::warn!("[GroupSync] Could not stop {ip}: {e}");
                    }
                }
                return;
            }
        });
    }

    /// Whether a promotion's cast has ended while it ran: its stream is gone,
    /// or, for a removal, the client that asked for it has gone away (see
    /// [`abandoned`]), and the stream goes with it. The promotion then fails
    /// there, before the stream is given to anyone, so its caller stops the
    /// rest of the cast and puts its rooms back as after any failed
    /// promotion. A hand-on for a cast that takes the old coordinator is the
    /// other client's work, so its abandoning does not count.
    fn cast_ended(&self, stream_id: &str, promotion: Promotion<'_>) -> Result<(), String> {
        let ended = (matches!(promotion, Promotion::Removed) && abandoned())
            || self.stream_registry.get_stream(stream_id).is_none();
        if ended {
            return Err(format!(
                "cast {stream_id} ended during its hand-on; giving the stream to no one"
            ));
        }
        Ok(())
    }

    /// Removes a speaker's session and emits a `PlaybackStopped` event, then
    /// ends any promotion's hold on it; its sync session is left to the
    /// caller.
    fn end_session(&self, stream_id: &str, speaker_ip: &str, reason: Option<SpeakerRemovalReason>) {
        self.sessions.remove(stream_id, speaker_ip);
        self.emit_event(StreamEvent::PlaybackStopped {
            stream_id: stream_id.to_string(),
            speaker_ip: speaker_ip.to_string(),
            reason,
            timestamp: now_millis(),
        });
        self.room_left(stream_id, speaker_ip);
    }

    /// Hands each running cast led by one of `taken` (rooms `stream_id` is
    /// about to take) on to a room it keeps, so it plays on there; the caller
    /// holds the regroup lock.
    ///
    /// A cast's other rooms follow its coordinator with `x-rincon`. Taking
    /// the coordinator as it stands (stopping it, or making it leave its
    /// group) stops them with it or leaves Sonos to promote one of them to
    /// play the stream unseen, which the companion then reads as a source
    /// change, ending the cast; which of those happened came down to timing.
    /// The cast is handed on as Remove hands it on instead: one of its other
    /// rooms takes the stream, the rest re-join it, and the taken room ends
    /// its session there as [`SpeakerRemovalReason::SpeakerTakenOver`],
    /// stopped and standing alone, ready for the new cast. A cast every one
    /// of whose rooms is taken is left to the taking.
    pub(crate) async fn hand_on_taken(&self, stream_id: &str, taken: &[String]) {
        for ip in taken {
            let Some((key, session)) = self.sessions.find_other_stream(ip, stream_id) else {
                continue;
            };
            if session.role != GroupRole::Coordinator {
                continue;
            }
            let other = key.stream_id;
            let keeps_one = self
                .sessions
                .get_slaves_for_coordinator(&other, ip)
                .iter()
                .any(|(slave, _)| !taken.contains(&slave.speaker_ip));
            if !keeps_one {
                continue;
            }
            log::info!(
                "[GroupSync] {ip} leads stream {other} and is taken by {stream_id}; handing {other} on"
            );
            let _releasing = self
                .sessions
                .release(self.sessions.get_ips_for_stream(&other));
            let seen = self
                .household_for_stop(&self.sessions.sessions_for_stream(&other))
                .await;
            let reason = Some(SpeakerRemovalReason::SpeakerTakenOver);
            let mut lost = false;
            if let Err(e) = self
                .promote_slave_to_coordinator(
                    &seen,
                    &other,
                    ip,
                    reason,
                    Promotion::Taken(taken),
                    &mut lost,
                )
                .await
            {
                log::warn!("[GroupSync] Could not hand {other} on ({e}); stopping it");
                // Only the rooms the other cast takes are reported as taken.
                for (slave, _) in self.sessions.get_slaves_for_coordinator(&other, ip) {
                    if !taken.contains(&slave.speaker_ip) {
                        let ended = Some(SpeakerRemovalReason::PlaybackStopped);
                        self.stop_slave_speaker(&seen, &other, &slave.speaker_ip, ended)
                            .await;
                    }
                }
                self.stop_coordinator_and_slaves(&seen, &other, ip, reason, None, lost)
                    .await;
            }
            // Its session is gone now; a late NOTIFY still naming `other` is
            // this hand-on, not the household, once the new cast has it.
            self.sessions.supersede(&session);
            self.schedule_topology_refresh();
        }
    }

    /// Stops a specific speaker for a stream, choosing the appropriate strategy
    /// based on the speaker's role, and puts its room back where it was.
    ///
    /// - **Slave**: unjoins just this speaker; coordinator and other slaves continue.
    /// - **Coordinator with slaves**: attempts to promote a slave to coordinator;
    ///   falls back to full teardown if promotion fails.
    /// - **Coordinator without slaves**: tears down the coordinator.
    ///
    /// With [`SpeakerRemovalReason::SpeakerLost`] the speaker is known not
    /// to answer: it is sent nothing at all, and only forgotten here. One
    /// that still leads other rooms of the cast is handed on; one that leads
    /// none any more ends the cast, and a room following it is left as it
    /// is.
    ///
    /// Runs under the regroup lock, with the grouping read fresh. Triggers a
    /// topology refresh when sync-group membership changes.
    ///
    /// # Returns
    /// List of speaker IPs that were stopped. Empty if the session was not found
    /// or the stop command failed.
    pub async fn stop_speaker_for_stream(
        &self,
        stream_id: &str,
        speaker_ip: &str,
        reason: Option<SpeakerRemovalReason>,
    ) -> Vec<String> {
        let _regroup = self.lock_regroup().await;
        let lost = reason == Some(SpeakerRemovalReason::SpeakerLost);
        self.stop_speaker_for_stream_locked(stream_id, speaker_ip, reason, lost)
            .await
    }

    /// [`Self::stop_speaker_for_stream`], with the regroup lock held, for a
    /// speaker that is `lost` (known not to answer) or not, whatever the
    /// `reason`.
    async fn stop_speaker_for_stream_locked(
        &self,
        stream_id: &str,
        speaker_ip: &str,
        reason: Option<SpeakerRemovalReason>,
        lost: bool,
    ) -> Vec<String> {
        let session = match self.sessions.get(stream_id, speaker_ip) {
            Some(s) => s,
            None => return Vec::new(),
        };
        let has_slaves = session.role == GroupRole::Coordinator
            && !self
                .sessions
                .get_slaves_for_coordinator(stream_id, speaker_ip)
                .is_empty();
        if lost && !has_slaves {
            if session.role != GroupRole::Coordinator {
                return Vec::new();
            }
            log::info!(
                "[GroupSync] lost {speaker_ip} leads no other room of {stream_id}; ending the cast"
            );
            self.end_speaker(stream_id, speaker_ip, reason, true).await;
            self.cleanup_stream_if_no_sessions(stream_id);
            return vec![speaker_ip.to_string()];
        }
        // Every room of the cast may be switched to its queue, out of the
        // group or into another below, before its session is removed or
        // rewritten: none of their NOTIFYs is a source change meanwhile.
        let _releasing = self
            .sessions
            .release(self.sessions.get_ips_for_stream(stream_id));
        let seen = self
            .household_for_stop(&self.sessions.sessions_for_stream(stream_id))
            .await;

        let is_sync =
            session.role == GroupRole::Slave || self.sessions.has_slaves_for_stream(stream_id);

        let stopped = match session.role {
            GroupRole::Slave => {
                self.stop_slave_speaker(&seen, stream_id, speaker_ip, reason)
                    .await
            }
            GroupRole::Coordinator if has_slaves => {
                let mut lost = lost;
                match self
                    .promote_slave_to_coordinator(
                        &seen,
                        stream_id,
                        speaker_ip,
                        reason,
                        Promotion::Removed,
                        &mut lost,
                    )
                    .await
                {
                    Ok(stopped) => stopped,
                    Err(e) => {
                        log::warn!(
                            "[GroupSync] Promotion failed ({}), falling back to teardown",
                            e
                        );
                        self.stop_coordinator_and_slaves(
                            &seen,
                            stream_id,
                            speaker_ip,
                            reason,
                            Some(session),
                            lost,
                        )
                        .await
                    }
                }
            }
            GroupRole::Coordinator => {
                self.stop_coordinator_and_slaves(&seen, stream_id, speaker_ip, reason, None, false)
                    .await
            }
        };

        if is_sync && !stopped.is_empty() {
            self.schedule_topology_refresh();
        }

        stopped
    }

    /// Stops a slave speaker by unjoining it from the group, then puts its
    /// room back where it was.
    ///
    /// Only affects this speaker - the coordinator and other slaves continue
    /// playing. A room someone else has regrouped since gets no leave and no
    /// restore: its session simply ends.
    ///
    /// # Returns
    /// List containing the stopped speaker IP on success, empty on failure.
    async fn stop_slave_speaker(
        &self,
        seen: &Household,
        stream_id: &str,
        speaker_ip: &str,
        reason: Option<SpeakerRemovalReason>,
    ) -> Vec<String> {
        log::info!(
            "[GroupSync] Stopping slave speaker {} from stream {}",
            speaker_ip,
            stream_id
        );

        let Some(session) = self.sessions.get(stream_id, speaker_ip) else {
            return Vec::new();
        };
        let cast_rooms = self.room_uuids(seen, &self.sessions.sessions_for_stream(stream_id));
        let ours = seen.still_follows(speaker_ip, session.coordinator_uuid.as_deref());

        if ours {
            if let Err(e) = self.sonos.leave_group(speaker_ip).await {
                log::warn!("[GroupSync] Failed to unjoin slave {}: {}", speaker_ip, e);
                self.emit_stop_failed(stream_id, speaker_ip, &e, reason);
                return Vec::new();
            }
        } else {
            log::info!(
                "[GroupSync] {} was regrouped by someone else; ending its session only",
                speaker_ip
            );
        }

        self.teardown_speaker(stream_id, speaker_ip, reason).await;

        if ours {
            if let Some(leaving) = self.leaving(seen, &session) {
                let others: HashSet<String> = cast_rooms
                    .into_iter()
                    .filter(|uuid| *uuid != leaving.uuid)
                    .collect();
                self.put_back(seen, &[leaving], &others).await;
            }
        }

        let remaining_slaves = self.sessions.has_slaves_for_stream(stream_id);
        if !remaining_slaves {
            if let Some(coord_ip) = self.sessions.find_coordinator_ip_for_stream(stream_id) {
                self.leave_sync_session(&coord_ip).await;
            }
        }

        self.cleanup_stream_if_no_sessions(stream_id);

        vec![speaker_ip.to_string()]
    }

    /// Stops a coordinator speaker and all its associated slaves, then puts
    /// their rooms back.
    ///
    /// Cascade operation:
    /// 1. Unjoin each slave (rooms that were grouped with the coordinator
    ///    before the cast stay with it; rooms regrouped since are not touched)
    /// 2. Stop the coordinator
    /// 3. Put back the rooms that left a group for the cast; the coordinator
    ///    only once no slave that had to leave still follows it
    ///
    /// `old_coordinator` is the coordinator's session when a failed
    /// promotion has already ended it, so it can still be put back.
    ///
    /// A coordinator that is `lost` (it does not answer) is sent nothing:
    /// its session ends, its subscriptions are forgotten here, and it is not
    /// put back. Its slaves end as `playback_stopped`, since only it is lost.
    ///
    /// # Returns
    /// List of stopped speaker IPs.
    async fn stop_coordinator_and_slaves(
        &self,
        seen: &Household,
        stream_id: &str,
        coordinator_ip: &str,
        reason: Option<SpeakerRemovalReason>,
        old_coordinator: Option<PlaybackSession>,
        lost: bool,
    ) -> Vec<String> {
        log::info!(
            "[GroupSync] Stopping coordinator {} and its slaves from stream {}",
            coordinator_ip,
            stream_id
        );

        let in_store = self.sessions.get(stream_id, coordinator_ip);
        let has_session = in_store.is_some();
        let coordinator = in_store.or(old_coordinator);
        let mut stream_sessions = self.sessions.sessions_for_stream(stream_id);
        if let (false, Some(session)) = (has_session, &coordinator) {
            stream_sessions.push(session.clone());
        }
        let cast_rooms = self.room_uuids(seen, &stream_sessions);
        let slaves: Vec<PlaybackSession> = self
            .sessions
            .get_slaves_for_coordinator(stream_id, coordinator_ip)
            .into_iter()
            .map(|(_, session)| session)
            .collect();
        let split = self.split_slaves(seen, slaves);

        let stuck = self.leave_slaves(&split).await;
        // The rooms following a lost coordinator did nothing wrong: only it
        // is reported lost.
        let slave_reason = if lost {
            Some(SpeakerRemovalReason::PlaybackStopped)
        } else {
            reason
        };
        let mut stopped_ips = Vec::new();
        for session in split
            .leave
            .iter()
            .chain(&split.stay)
            .chain(&split.regrouped)
        {
            self.end_session(stream_id, &session.speaker_ip, slave_reason);
            stopped_ips.push(session.speaker_ip.clone());
        }
        let mut leaving: Vec<Leaving> = split
            .leave
            .iter()
            .filter(|s| !stuck.contains(&s.speaker_ip))
            .filter_map(|s| self.leaving(seen, s))
            .collect();

        let coordinator_uuid = coordinator
            .as_ref()
            .and_then(|s| s.coordinator_uuid.clone())
            .or_else(|| self.sonos_state.get_coordinator_uuid_by_ip(coordinator_ip));

        let stop = if lost {
            Ok(())
        } else {
            self.sonos.stop(coordinator_ip).await
        };
        let stopped = match stop {
            Ok(()) => {
                if let (false, Some(uuid)) = (lost, coordinator_uuid) {
                    if let Err(e) = self.sonos.switch_to_queue(coordinator_ip, &uuid).await {
                        log::warn!(
                            "[GroupSync] Failed to switch coordinator {} to queue: {}",
                            coordinator_ip,
                            e
                        );
                    }
                }

                if has_session {
                    self.end_speaker(stream_id, coordinator_ip, reason, lost)
                        .await;
                }
                if let (false, Some(session)) = (lost, &coordinator) {
                    if !stuck.is_empty() {
                        log::warn!(
                            "[GroupSync] A room still follows {coordinator_ip}; not putting it back"
                        );
                    } else if self.coordinator_goes_back(
                        seen,
                        session,
                        &cast_rooms,
                        !split.stay.is_empty(),
                    ) {
                        leaving.extend(self.leaving(seen, session));
                    }
                }
                stopped_ips.push(coordinator_ip.to_string());
                true
            }
            Err(e) => {
                log::warn!(
                    "[GroupSync] Failed to stop coordinator {}: {}",
                    coordinator_ip,
                    e
                );
                self.emit_stop_failed(stream_id, coordinator_ip, &e, reason);
                false
            }
        };

        let going_back: HashSet<&str> = leaving.iter().map(|l| l.uuid.as_str()).collect();
        let others: HashSet<String> = cast_rooms
            .iter()
            .filter(|uuid| !going_back.contains(uuid.as_str()))
            .cloned()
            .collect();
        self.put_back(seen, &leaving, &others).await;

        if stopped {
            self.cleanup_stream_if_no_sessions(stream_id);
        }
        stopped_ips
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Coordinator promotion
    // ─────────────────────────────────────────────────────────────────────────────

    /// Has `coordinator`'s speaker leave its group and hand the cast to
    /// `promoted_ip`, which plays on without a stop, and waits until that
    /// room has requested `stream` and plays it. `false` if it did not work:
    /// the caller then starts the stream afresh.
    ///
    /// Only for PCM, which a room taking over can ask for from the byte it
    /// needs, and only while the coordinator plays: a hand-over does not
    /// start a room (see [`Self::hand_over_paused`]).
    async fn hand_over(
        &self,
        coordinator: &PlaybackSession,
        stream: &StreamState,
        promoted_ip: &str,
        promoted_uuid: &str,
    ) -> bool {
        let ip = &coordinator.speaker_ip;
        if coordinator.codec != AudioCodec::Pcm {
            return false;
        }
        let since = Instant::now();
        if let Err(e) = self.sonos.hand_over_group(ip, promoted_uuid).await {
            log::warn!("[GroupSync] {ip} did not hand its group to {promoted_ip}: {e}");
            // One that did not answer in time may have done it.
            if !e.unanswered() {
                return false;
            }
        }
        // It plays on from the audio it holds even if it cannot reach the
        // stream, so its playing is not enough.
        let requested = || {
            promoted_ip
                .parse()
                .is_ok_and(|speaker| stream.may_have_been_requested(speaker, since))
        };
        let plays_on = async {
            while !(requested() && self.plays(promoted_ip, &coordinator.stream_url).await) {
                tokio::time::sleep(HAND_OVER_POLL).await;
            }
        };
        if tokio::time::timeout(HAND_OVER_WAIT, plays_on).await.is_ok() {
            return true;
        }
        log::warn!("[GroupSync] {promoted_ip} did not play on after {ip} left");
        // It may lead the other rooms by now, and would hand them the stream
        // as it leaves them.
        if let Err(e) = self.sonos.stop(promoted_ip).await {
            log::warn!("[GroupSync] Could not stop {promoted_ip}: {e}");
        }
        false
    }

    /// Has `coordinator`'s speaker leave its group and hand its paused cast to
    /// one of `followers`, which stays paused (Play:1, 2026-12-23), and waits
    /// until that room is on the stream. It is the room at `wanted_ip`, or on
    /// port 1443 the one Sonos picks. Returns its address, or `None` if no room
    /// took the cast; `lost` is set if the old coordinator turns out not to
    /// answer.
    ///
    /// Whatever the codec: no audio has to carry on, as a room that is told
    /// to play requests the stream then.
    async fn hand_over_paused(
        &self,
        coordinator: &PlaybackSession,
        (wanted_ip, wanted_uuid): (&str, &str),
        lost: &mut bool,
    ) -> Option<String> {
        let ip = &coordinator.speaker_ip;
        let leader = match self.sonos.hand_over_group(ip, wanted_uuid).await {
            Ok(picked) => picked.unwrap_or_else(|| wanted_ip.to_string()),
            Err(e) => {
                log::warn!("[GroupSync] {ip} did not hand its paused group over: {e}");
                // One that did not answer in time may have done it.
                if !e.unanswered() {
                    *lost = e.never_connected();
                    return None;
                }
                wanted_ip.to_string()
            }
        };
        // Someone may press Play meanwhile: it has the cast all the same.
        let took_it = async {
            while self
                .has_stream(&leader, &coordinator.stream_url)
                .await
                .is_none()
            {
                tokio::time::sleep(HAND_OVER_POLL).await;
            }
        };
        if tokio::time::timeout(HAND_OVER_WAIT, took_it).await.is_ok() {
            return Some(leader);
        }
        log::warn!("[GroupSync] {leader} did not take the paused cast over from {ip}");
        if let Err(e) = self.sonos.stop(&leader).await {
            log::warn!("[GroupSync] Could not stop {leader}: {e}");
        }
        None
    }

    /// Whether a request for the stream from the speaker at `ip` belongs to a
    /// paused cast it is being handed, and is no sign that it was told to
    /// play.
    pub(crate) fn is_taking_over_paused(&self, ip: &str) -> bool {
        self.paused_hand_overs.lock().contains(ip)
    }

    /// What `state`, reported by the speaker at `ip`, says of the cast it
    /// leads: a cast that Sonos plays as radio (see [`AudioCodec::is_radio`])
    /// reads as STOPPED when it is paused (Play:1, 2026-12-23), and is told
    /// from one that is over only by its session still being there. One that
    /// was just given the stream is still starting. `track` is the track
    /// reported with it, if any.
    pub(crate) fn cast_reads(
        &self,
        ip: &str,
        state: TransportState,
        track: Option<&str>,
    ) -> TransportState {
        if state == TransportState::Playing {
            self.sessions.note_playing(ip, track);
        }
        let paused = state == TransportState::Stopped
            && self.sessions.get_by_speaker_ip(ip).is_some_and(|s| {
                s.role == GroupRole::Coordinator
                    && s.codec.is_radio()
                    && !self.sessions.is_starting(ip, &s.stream_url)
                    && track.map_or(true, |track| same_stream(track, &s.sonos_uri()))
            });
        if paused {
            TransportState::Paused
        } else {
            state
        }
    }

    /// What the cast `stream_id`, led by the speaker at `ip`, is doing: as it
    /// says now, or as last recorded if it is `lost` or does not say. One that
    /// never took the connection is `lost` from here on.
    async fn cast_state(
        &self,
        stream_id: &str,
        ip: &str,
        lost: &mut bool,
    ) -> Option<TransportState> {
        if !*lost {
            match self.sonos.get_transport_info(ip).await {
                Ok(state) => return Some(self.cast_reads(ip, state, None)),
                Err(e) => *lost = e.never_connected(),
            }
        }
        let recorded = self.sonos_state.transport_states.get(ip).map(|s| *s);
        // Only a pause is taken on trust, and only while nobody has asked for
        // the cast to play since: a cast is not handed over for one that was
        // playing when last heard.
        let play_asked = self.plays_asked.lock().contains_key(stream_id);
        recorded.filter(|state| *state == TransportState::Paused && !play_asked)
    }

    /// Whether the speaker at `ip` says it is playing the stream at
    /// `stream_url`.
    async fn plays(&self, ip: &str, stream_url: &str) -> bool {
        self.has_stream(ip, stream_url).await == Some(TransportState::Playing)
    }

    /// The transport state of the speaker at `ip`, if it says it is on the
    /// stream at `stream_url`.
    async fn has_stream(&self, ip: &str, stream_url: &str) -> Option<TransportState> {
        let (state, position) = tokio::join!(
            self.sonos.get_transport_info(ip),
            self.sonos.get_position_info(ip),
        );
        let on_stream = position.is_ok_and(|p| same_stream(&p.track_uri, stream_url));
        state.ok().filter(|_| on_stream)
    }

    /// Promotes a slave to coordinator when the current coordinator is removed.
    ///
    /// Instead of tearing down the entire group, picks a slave to become the
    /// new coordinator, and has Sonos hand it the cast with no gap (see
    /// [`Self::hand_over`]). Where that does not work, it leaves the group
    /// and is given the stream, and the remaining slaves leave and rejoin
    /// it. Then the old coordinator is put back where it was before the cast.
    ///
    /// With [`Promotion::Taken`] the old coordinator is going to another
    /// cast: it is not switched to its queue or put back, and no room that
    /// cast takes too is picked.
    ///
    /// A paused cast is never started afresh, which would play it aloud: it
    /// is handed over paused (see [`Self::hand_over_paused`]), or the promotion
    /// fails and the caller ends it. One whose leader is lost does not count as
    /// paused once a Play was asked for (see [`PlayAsked`]).
    ///
    /// `lost` says the old coordinator is known not to answer, and is set
    /// when the first call to it finds it so, for the caller's fallback too: it is then
    /// sent nothing (more), its session ends with its subscriptions
    /// forgotten here, and it is not put back. A promotion whose cast ends
    /// meanwhile fails before the stream is given to anyone (see
    /// [`Self::cast_ended`]).
    ///
    /// # Returns
    /// List of stopped speaker IPs (only the old coordinator).
    /// On failure, returns `Err` so the caller can fall back to full teardown.
    async fn promote_slave_to_coordinator(
        &self,
        seen: &Household,
        stream_id: &str,
        coordinator_ip: &str,
        reason: Option<SpeakerRemovalReason>,
        promotion: Promotion<'_>,
        lost: &mut bool,
    ) -> Result<Vec<String>, String> {
        // 1. Gather info from coordinator session
        let coord_session = self
            .sessions
            .get(stream_id, coordinator_ip)
            .ok_or("Coordinator session not found")?;

        let stream_url = coord_session.stream_url.clone();
        let codec = coord_session.codec;
        let coordinator_uuid = coord_session.coordinator_uuid.clone();
        let cast_rooms = self.room_uuids(seen, &self.sessions.sessions_for_stream(stream_id));
        let taken = match promotion {
            Promotion::Removed => None,
            Promotion::Taken(rooms) => Some(rooms),
        };
        // Decided before anything moves: whether the old coordinator still
        // leads a group of cast rooms only. One going to another cast stays.
        let goes_back =
            taken.is_none() && self.coordinator_goes_back(seen, &coord_session, &cast_rooms, false);

        // 2. Gather slave sessions. The room the coordinator took the lead from
        // may be out of the cast: it is not given it back.
        let mut slave_sessions = self
            .sessions
            .get_slaves_for_coordinator(stream_id, coordinator_ip);
        if let Some(before) = self.may_have_left(stream_id, coordinator_ip) {
            if !seen.still_follows(&before, coordinator_uuid.as_deref())
                && slave_sessions
                    .iter()
                    .any(|(key, _)| key.speaker_ip == before)
            {
                let reason = SpeakerRemovalReason::SpeakerStopped;
                self.drop_regrouped_room(stream_id, &before, reason).await;
                slave_sessions.retain(|(key, _)| key.speaker_ip != before);
            }
        }

        // 3. Pick the first slave to promote that is not being taken too, and
        // still follows the old coordinator if any does.
        // Every room re-forms around it, so none of them stays in a group it
        // was in before the cast.
        let free = |ip: &String| !taken.is_some_and(|rooms| rooms.contains(ip));
        let follows = |ip: &str| seen.still_follows(ip, coordinator_uuid.as_deref());
        let ips = || slave_sessions.iter().map(|(key, _)| &key.speaker_ip);
        let Some(chosen) = ips()
            .position(|ip| free(ip) && follows(ip))
            .or_else(|| ips().position(free))
        else {
            return Err("No slaves found to promote".to_string());
        };
        let promoted_ip = slave_sessions[chosen].0.speaker_ip.clone();
        let promoted_old_group = moved(slave_sessions[chosen].1.old_group.clone());
        let promoted_uuid = self
            .sonos_state
            .get_member_uuid_by_ip(&promoted_ip)
            .ok_or_else(|| format!("No UUID for promoted slave {}", promoted_ip))?;

        // 4. Get stream state for audio_format, metadata, artwork_url
        let stream_state = self
            .stream_registry
            .get_stream(stream_id)
            .ok_or("Stream state not found")?;
        let audio_format = stream_state.audio_format;
        let metadata = stream_state.metadata.read().clone();
        let artwork_url = self.network.url_builder().artwork_url();

        log::info!(
            "[GroupSync] Promoting slave {} (uuid={}) to coordinator, replacing {} (stream={})",
            promoted_ip,
            promoted_uuid,
            coordinator_ip,
            stream_id
        );

        // 5. Have the old coordinator hand the cast over, which leaves no gap.
        // One going to another cast, perhaps with rooms of this one, is
        // stopped instead. Its STOPPED is held back until its session ends.
        let since = Instant::now();
        let _left = PromotionHold::new(&self.promotions, stream_id, coordinator_ip);
        let state = self.cast_state(stream_id, coordinator_ip, lost).await;
        let can_hand_over = !*lost
            && taken.is_none()
            && seen.still_follows(&promoted_ip, coordinator_uuid.as_deref());
        // Before the speaker is asked: the room requests the stream before the
        // old coordinator has answered. Until its session says it leads.
        let followers: Vec<String> = ips().cloned().collect();
        let _quiet = (state == Some(TransportState::Paused))
            .then(|| PausedHandOver::new(&self.paused_hand_overs, &followers));
        let (promoted_ip, promoted_uuid, promoted_old_group, handed_over) =
            if state == Some(TransportState::Paused) {
                // Starting the stream afresh would play it aloud, so a paused
                // cast that cannot be handed over ends instead.
                if !can_hand_over {
                    return Err("the cast is paused, and cannot be handed over".to_string());
                }
                let wanted = (promoted_ip.as_str(), promoted_uuid.as_str());
                let ip = self
                    .hand_over_paused(&coord_session, wanted, lost)
                    .await
                    .ok_or("the cast is paused, and no room took it over")?;
                let uuid = self
                    .sonos_state
                    .get_member_uuid_by_ip(&ip)
                    .ok_or_else(|| format!("No UUID for promoted slave {ip}"))?;
                let old_group = slave_sessions
                    .iter()
                    .find(|(key, _)| key.speaker_ip == ip)
                    .and_then(|(_, session)| moved(session.old_group.clone()));
                (ip, uuid, old_group, true)
            } else {
                let handed_over = can_hand_over
                    && state == Some(TransportState::Playing)
                    && self
                        .hand_over(&coord_session, &stream_state, &promoted_ip, &promoted_uuid)
                        .await;
                (promoted_ip, promoted_uuid, promoted_old_group, handed_over)
            };

        // Otherwise stop it, unless it is known not to answer
        if !*lost && !handed_over {
            if let Err(e) = self.sonos.stop(coordinator_ip).await {
                log::warn!(
                    "[GroupSync] Failed to stop old coordinator {}: {}",
                    coordinator_ip,
                    e
                );
                // Continue - the speaker may already be stopped; one that never
                // took the connection is sent nothing more
                *lost = e.never_connected();
            }
        }

        if *lost {
            log::info!("[GroupSync] {coordinator_ip} does not answer; sending it nothing more");
        } else if let (None, Some(uuid)) = (taken, &coordinator_uuid) {
            // One going to another cast is given that cast's stream next.
            if let Err(e) = self.sonos.switch_to_queue(coordinator_ip, uuid).await {
                log::warn!(
                    "[GroupSync] Failed to switch old coordinator {} to queue: {}",
                    coordinator_ip,
                    e
                );
            }
        }
        self.end_speaker(stream_id, coordinator_ip, reason, *lost)
            .await;

        // 6. Promote the chosen slave.
        //
        // Under the speaker's start lock: another client may be starting its
        // own stream on this very speaker right now, and that start removes our
        // slave session, stops the speaker and inserts its own. Without the
        // lock the SOAP calls below would interleave with that start and the
        // insert would displace the other client's session with no event, so
        // the speaker would play this stream while the store said otherwise.
        // Holding the lock also serialises with promote's own callers: nothing
        // that reaches here holds a speaker lock (it is entered from the stop
        // path), so this can never nest. The guard also admits the promoted
        // speaker as a reader of the stream: it fetches the URL the moment
        // `play_uri` lands, before the coordinator session below exists, and
        // its old slave session may already be gone by then.
        let promoted_start = self
            .sessions
            .lock_speaker_start(stream_id, &promoted_ip)
            .await;
        if self.sessions.get(stream_id, &promoted_ip).is_none() {
            return Err(format!(
                "Slave {} was taken by another stream while waiting to promote it",
                promoted_ip
            ));
        }
        self.forget_move(&promoted_ip);
        if handed_over {
            if let Err(ended) = self.cast_ended(stream_id, promotion) {
                // It plays the stream already.
                if let Err(e) = self.sonos.stop(&promoted_ip).await {
                    log::warn!("[GroupSync] Could not stop {promoted_ip}: {e}");
                }
                return Err(ended);
            }
        } else {
            // Leaving its group and taking the stream puts the room through
            // STOPPED, which a client would take for the room stopping if it
            // heard it (2026-12-19): it stays held until it plays, its session
            // ends, or for PROMOTION_GRACE, and at once if the promotion fails.
            let hold = PromotionHold::new(&self.promotions, stream_id, &promoted_ip);
            self.cast_ended(stream_id, promotion)?;
            if let Err(e) = self.sonos.leave_group(&promoted_ip).await {
                log::warn!(
                    "[GroupSync] Failed to unjoin promoted slave {}: {}",
                    promoted_ip,
                    e
                );
                // Continue - may already be detached if coordinator stopped
            }
            self.cast_ended(stream_id, promotion)?;

            hold.told_to_play();
            self.sessions.note_starting(&promoted_ip, &stream_url);
            self.sonos
                .play_uri(
                    &promoted_ip,
                    &stream_url,
                    codec,
                    &audio_format,
                    Some(&metadata),
                    &artwork_url,
                )
                .await
                .map_err(|e| {
                    format!(
                        "Failed to start stream on promoted slave {}: {}",
                        promoted_ip, e
                    )
                })?;
            hold.promoted();
        }

        // Update promoted slave's session to coordinator role
        self.sessions.insert(PlaybackSession {
            stream_id: stream_id.to_string(),
            speaker_ip: promoted_ip.clone(),
            stream_url: stream_url.clone(),
            codec,
            role: GroupRole::Coordinator,
            coordinator_ip: None,
            coordinator_uuid: Some(promoted_uuid.clone()),
            old_group: promoted_old_group,
        });

        // It leads a group of its own now, which a read can trail (see
        // `OwnMoves`).
        self.note_rejoin(&promoted_ip, &promoted_uuid, handed_over);
        drop(promoted_start);
        // One that took over a paused cast was not told to play: it requests
        // the stream only once someone presses Play.
        if state != Some(TransportState::Paused) {
            self.note_leader_told(stream_id, &promoted_ip, since);
        }

        log::info!(
            "[GroupSync] Promoted {} to coordinator successfully",
            promoted_ip
        );

        // 7. Re-point remaining slaves to new coordinator. Those the other
        // cast takes too stay with the old coordinator, which it takes with
        // them: they move once, with it.
        let mut remaining_slaves: Vec<(PlaybackSessionKey, PlaybackSession)> = slave_sessions
            .into_iter()
            .filter(|(key, _)| key.speaker_ip != promoted_ip)
            .filter(|(key, _)| !taken.is_some_and(|rooms| rooms.contains(&key.speaker_ip)))
            .collect();
        if handed_over {
            // Sonos moved these with the cast; only the sessions follow.
            for (key, _) in remaining_slaves.drain(..) {
                if seen.still_follows(&key.speaker_ip, coordinator_uuid.as_deref()) {
                    self.note_rejoin(&key.speaker_ip, &promoted_uuid, true);
                }
            }
            self.repoint_followers(stream_id, coordinator_ip, &promoted_ip, &promoted_uuid);
        }
        if state == Some(TransportState::Paused) {
            // It may have reported STOPPED before its session said it leads.
            self.sonos_state
                .record_transport_state(&promoted_ip, TransportState::Paused);
            self.emitter.emit_sonos(SonosEvent::transport_read(
                promoted_ip.clone(),
                TransportState::Paused,
            ));
        }

        let repoint_futures: Vec<_> = remaining_slaves
            .iter()
            // No `move` — promoted_ip/promoted_uuid are owned Strings that outlive join_all,
            // so borrowing avoids cloning them into each future.
            .map(|(slave_key, slave_session)| async {
                // Same race as the promotion above, per slave. Each future
                // locks only its own speaker, so they still run concurrently.
                let slave_ip = &slave_key.speaker_ip;
                let _start = self.sessions.lock_speaker_start(stream_id, slave_ip).await;
                let in_cast = || self.sessions.get(stream_id, slave_ip).is_some();
                if !in_cast() {
                    log::info!(
                        "[GroupSync] Slave {} was taken by another stream; not re-pointing it",
                        slave_ip
                    );
                    return Repoint::Done;
                }

                log::debug!(
                    "[GroupSync] Re-pointing slave {} to new coordinator {}",
                    slave_ip,
                    promoted_ip
                );

                if let Err(e) = self.sonos.leave_group(slave_ip).await {
                    log::warn!(
                        "[GroupSync] Failed to unjoin slave {} during re-point: {}",
                        slave_ip,
                        e
                    );
                    return Repoint::StillFollows;
                }

                // A room asked again after a refusal is still in the cast,
                // and so is its new coordinator, still leading it.
                let wanted = || {
                    in_cast()
                        && self
                            .sessions
                            .get(stream_id, &promoted_ip)
                            .is_some_and(|s| s.role == GroupRole::Coordinator)
                };
                if let Err(e) = self
                    .join_group_once_more(slave_ip, &promoted_ip, &promoted_uuid, wanted)
                    .await
                {
                    if !in_cast() {
                        log::info!(
                            "[GroupSync] Slave {slave_ip} left the cast while it was re-pointed"
                        );
                        return Repoint::Done;
                    }
                    log::warn!(
                        "[GroupSync] Failed to re-point slave {} to new coordinator {}: {}",
                        slave_ip,
                        promoted_ip,
                        e
                    );
                    return Repoint::Stranded(slave_session.clone());
                }

                self.note_move(slave_ip, &promoted_uuid);
                // Update session to point to new coordinator
                let rincon_uri = format!("x-rincon:{}", promoted_uuid);
                self.sessions.insert(PlaybackSession {
                    stream_id: stream_id.to_string(),
                    speaker_ip: slave_ip.clone(),
                    stream_url: rincon_uri,
                    codec,
                    role: GroupRole::Slave,
                    coordinator_ip: Some(promoted_ip.clone()),
                    coordinator_uuid: Some(promoted_uuid.clone()),
                    old_group: moved(slave_session.old_group.clone()),
                });
                Repoint::Done
            })
            .collect();

        let repoints = futures::future::join_all(repoint_futures).await;

        // A room that left but could not join the new coordinator stands
        // alone: its session ends, and it goes back to its old group.
        let mut leaving: Vec<Leaving> = Vec::new();
        for repoint in &repoints {
            if let Repoint::Stranded(session) = repoint {
                self.teardown_speaker(
                    stream_id,
                    &session.speaker_ip,
                    Some(SpeakerRemovalReason::PlaybackStopped),
                )
                .await;
                leaving.extend(self.leaving(seen, session));
            }
        }

        // 8. Put the old coordinator back where it was before the cast, once
        // no room that failed to leave it still follows it.
        let still_followed = repoints.iter().any(|r| matches!(r, Repoint::StillFollows));
        if still_followed {
            log::warn!("[GroupSync] A room still follows {coordinator_ip}; not putting it back");
        } else if goes_back && !*lost {
            leaving.extend(self.leaving(seen, &coord_session));
        }
        if !leaving.is_empty() {
            let going_back: HashSet<&str> = leaving.iter().map(|l| l.uuid.as_str()).collect();
            let others: HashSet<String> = self
                .room_uuids(seen, &self.sessions.sessions_for_stream(stream_id))
                .into_iter()
                .filter(|uuid| !going_back.contains(uuid.as_str()))
                .collect();
            self.put_back(seen, &leaving, &others).await;
        }

        // 9. Cleanup stream if no sessions remain (edge case)
        self.cleanup_stream_if_no_sessions(stream_id);

        Ok(vec![coordinator_ip.to_string()])
    }
}

/// Why a cast's coordinator is handed on (see
/// [`SyncGroupManager::promote_slave_to_coordinator`]).
#[derive(Clone, Copy)]
enum Promotion<'a> {
    /// It was removed from the cast, and goes back where it was.
    Removed,
    /// Another cast takes it, along with these rooms (by IP).
    Taken(&'a [String]),
}

/// What re-pointing one slave to a promoted coordinator did.
enum Repoint {
    /// It follows the new coordinator, or another stream took it first.
    Done,
    /// It could not leave, so it still follows the old coordinator.
    StillFollows,
    /// It left but could not join the new coordinator: it stands alone.
    Stranded(PlaybackSession),
}

/// A room someone added to a cast's group in the Sonos app (see
/// [`SyncGroupManager::joined_rooms`]).
#[derive(Debug, Clone)]
pub(crate) struct JoinedRoom {
    /// The cast's stream.
    pub(crate) stream_id: String,
    /// The room.
    pub(crate) room: RoomRef,
    /// The IP of the room leading the group.
    coordinator_ip: String,
    /// Its player UUID.
    coordinator_uuid: String,
    /// The cast's codec.
    codec: AudioCodec,
}

/// A cast whose sessions [`SyncGroupManager::follow_regroup`] rewrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Regrouped {
    /// The cast's stream.
    pub(crate) stream_id: String,
    /// The old leader that left the cast's group, whose session ended.
    pub(crate) left: Option<String>,
}

/// Where the topology has a room against a group (see
/// [`SyncGroupManager::placed`]).
enum Placed {
    /// It is in the group.
    InGroupOf,
    /// It is in another group, the group's leader not with it.
    Elsewhere,
    /// The topology does not say yet.
    Unknown,
}

/// The scheme of the URI a room following another plays.
const RINCON_SCHEME: &str = "x-rincon:";

/// Whether `uri` is the `x-rincon:` URI of a room following another.
pub(super) fn is_rincon(uri: &str) -> bool {
    rincon_uuid(uri).is_some()
}

/// The UUID of the room an `x-rincon:` URI follows (not `x-rincon-queue:`
/// or any other `x-rincon-` scheme).
fn rincon_uuid(uri: &str) -> Option<&str> {
    let scheme = uri.get(..RINCON_SCHEME.len())?;
    scheme
        .eq_ignore_ascii_case(RINCON_SCHEME)
        .then(|| &uri[RINCON_SCHEME.len()..])
        .filter(|uuid| !uuid.is_empty())
}

/// Where `groups` has `ip` against the group `leader_ip` leads.
fn placed(groups: &[ZoneGroup], ip: &str, leader_ip: &str) -> Placed {
    let Some(group) = group_of(groups, ip) else {
        return Placed::Unknown;
    };
    if group.coordinator_ip == leader_ip {
        Placed::InGroupOf
    } else if has_speaker(group, leader_ip) {
        // Still the grouping from before: not caught up yet.
        Placed::Unknown
    } else {
        Placed::Elsewhere
    }
}

/// `old` with `kept` cleared: the room has moved into a group it was not in.
/// A room the household put in the cast's group (it has no partners on
/// record, see [`SyncGroupManager::follow_household`]) keeps the group
/// whoever leads it.
fn moved(old: Option<OldGroup>) -> Option<OldGroup> {
    old.map(|group| OldGroup {
        kept: group.kept && group.partners.is_empty(),
        ..group
    })
}

/// A cast group's slaves, split for a stop (see
/// [`SyncGroupManager::split_slaves`]).
#[derive(Default)]
struct SlaveSplit {
    leave: Vec<PlaybackSession>,
    stay: Vec<PlaybackSession>,
    regrouped: Vec<PlaybackSession>,
}

/// The household's grouping as one stop or restore read it.
struct Household {
    groups: Vec<ZoneGroup>,
    /// The groups listed without a leader, whose rooms are not in `groups`.
    leaderless: Vec<HouseholdGroup>,
    /// Rooms a join of ours moved within [`OWN_MOVE_SETTLE`], and rooms that
    /// have said themselves whom they follow, to the coordinator's UUID: a
    /// read can trail a move, and a room it shows elsewhere must not be taken
    /// for one regrouped in the Sonos app. A read that does show a move of
    /// ours says nothing of the next, which may come from a speaker further
    /// behind. See [`OwnMoves`] for a promoted room.
    moved: HashMap<String, String>,
    /// Each room's coordinator, by primary UUID: as `groups` has it, with
    /// `moved` over it, as [`Self::still_follows`] goes by. A group listed
    /// without a leader is led by its only room, or by the one that leads a
    /// cast of ours, if there is just one.
    coordinator_of: Coordinators,
}

impl Household {
    /// The household as read, with the moves of ours it may not show yet, and
    /// the IPs of the rooms `leading` our casts.
    fn new(
        read: ZoneGroupSnapshot,
        moved: HashMap<String, String>,
        leading: &HashSet<String>,
    ) -> Self {
        let groups = read.groups;
        let mut leaderless = read.household.groups;
        leaderless.retain(|g| !g.has_leader());
        let mut coordinator_of = coordinators(&groups);
        for group in &leaderless {
            let rooms: Vec<&HouseholdDevice> = group
                .members
                .iter()
                .filter(|m| !m.zone_bridge && !m.device.invisible)
                .map(|m| &m.device)
                .collect();
            let mut leaders = rooms
                .iter()
                .filter(|room| rooms.len() == 1 || leading.contains(&room.ip));
            let leader = match (leaders.next(), leaders.next()) {
                (Some(leader), None) => Some(leader.uuid.clone()),
                _ => None,
            };
            coordinator_of.extend(rooms.iter().map(|room| (room.uuid.clone(), leader.clone())));
        }
        let mut household = Self {
            groups,
            leaderless,
            moved: HashMap::new(),
            coordinator_of,
        };
        // Last: a read can trail a move of ours, with or without a leader.
        household.trust(moved);
        household
    }

    /// Takes each room of `following`, by its IP, to follow the coordinator
    /// given there, whatever the read says (see [`Self::moved`]).
    fn trust(&mut self, following: impl IntoIterator<Item = (String, String)>) {
        for (ip, coordinator_uuid) in following {
            if let Some(uuid) = self.uuid_of(&ip) {
                self.coordinator_of
                    .insert(uuid, Some(coordinator_uuid.clone()));
            }
            self.moved.insert(ip, coordinator_uuid);
        }
    }

    /// The player UUID of the speaker at `ip`.
    fn uuid_of(&self, ip: &str) -> Option<String> {
        let mut listed = self.listed();
        listed
            .find(|(_, at)| *at == ip)
            .map(|(uuid, _)| uuid.clone())
    }

    /// The UUID and IP of every speaker listed, in a group with a leader or not.
    fn listed(&self) -> impl Iterator<Item = (&String, &String)> {
        let grouped = self.groups.iter().flat_map(|g| &g.members);
        let leaderless = self.leaderless.iter().flat_map(HouseholdGroup::devices);
        grouped
            .map(|m| (&m.uuid, &m.ip))
            .chain(leaderless.map(|d| (&d.uuid, &d.ip)))
    }

    /// Forgets whom an old partner of `leaving` follows where that is one of
    /// them, or a room of `casts`: the list can be from before the cast took
    /// that one out of its group. Returns the IPs of the rooms to ask: the
    /// partners in no cast that follow nobody known, and every room that is
    /// listed under one of `leaving` and is not in a cast with it. Those were
    /// taken off its cast, or someone has added them to it since.
    ///
    /// `casts` has each room that a cast plays in, to the leader it has there.
    fn unplace(
        &mut self,
        leaving: &[Leaving],
        casts: &HashMap<String, Option<String>>,
    ) -> Vec<String> {
        let left: HashSet<&String> = leaving.iter().map(|room| &room.uuid).collect();
        let partners: HashSet<&String> = leaving
            .iter()
            .flat_map(|room| &room.old_group.partners)
            .collect();
        let mut ask = HashSet::new();
        for (uuid, leader) in &mut self.coordinator_of {
            let in_cast = casts.get(uuid);
            if left.contains(uuid) || (leader.is_some() && in_cast == Some(leader)) {
                continue;
            }
            let under_left = leader.as_ref().is_some_and(|l| left.contains(l));
            let partner = partners.contains(uuid);
            if partner {
                *leader = leader
                    .take()
                    .filter(|l| l == uuid || !(left.contains(l) || casts.contains_key(l)));
            }
            if under_left || (partner && leader.is_none() && in_cast.is_none()) {
                ask.insert(uuid.clone());
            }
        }
        self.listed()
            .filter(|(uuid, _)| ask.contains(*uuid))
            .map(|(_, ip)| ip.clone())
            .collect()
    }

    /// Whether the speaker at `ip` still follows `coordinator_uuid`: `moved`
    /// has it following that room, or the read does (see [`Self::lists_under`]).
    fn still_follows(&self, ip: &str, coordinator_uuid: Option<&str>) -> bool {
        let to_it = |to: &String| Some(to.as_str()) == coordinator_uuid;
        self.moved.get(ip).is_some_and(to_it) || self.lists_under(ip, coordinator_uuid)
    }

    /// Whether the read has the speaker at `ip` following `coordinator_uuid`. A
    /// speaker missing from the grouping counts as following. In a group listed
    /// without a leader it follows while that room is in the group too.
    fn lists_under(&self, ip: &str, coordinator_uuid: Option<&str>) -> bool {
        match group_of(&self.groups, ip) {
            Some(group) => Some(group.coordinator_uuid.as_str()) == coordinator_uuid,
            None => self
                .leaderless
                .iter()
                .filter(|g| g.devices().any(|d| d.ip == ip))
                .all(|g| {
                    g.devices()
                        .any(|d| Some(d.uuid.as_str()) == coordinator_uuid)
                }),
        }
    }

    /// Whether `uuid` leads a group whose rooms are all in `rooms`.
    fn leads_only(&self, uuid: &str, rooms: &HashSet<String>) -> bool {
        let led = |c: &Option<String>| c.as_deref() == Some(uuid);
        self.coordinator_of.get(uuid).is_some_and(led)
            && self
                .coordinator_of
                .iter()
                .filter(|(_, c)| led(c))
                .all(|(room, _)| rooms.contains(room))
    }
}

/// Marks the rooms one of which is being handed a paused cast, until dropped
/// (see [`SyncGroupManager::is_taking_over_paused`]).
struct PausedHandOver<'a> {
    rooms: &'a parking_lot::Mutex<HashSet<String>>,
    marked: &'a [String],
}

impl<'a> PausedHandOver<'a> {
    fn new(rooms: &'a parking_lot::Mutex<HashSet<String>>, marked: &'a [String]) -> Self {
        rooms.lock().extend(marked.iter().cloned());
        Self { rooms, marked }
    }
}

impl Drop for PausedHandOver<'_> {
    fn drop(&mut self) {
        let mut rooms = self.rooms.lock();
        for ip in self.marked {
            rooms.remove(ip);
        }
    }
}

/// The rooms whose transport is held while they are promoted to lead a
/// cast (see [`SyncGroupManager::promote_slave_to_coordinator`]).
struct PromotionHolds {
    sonos_state: Arc<SonosState>,
    emitter: Arc<dyn EventEmitter>,
    /// See [`SyncGroupManager::set_held_elsewhere`].
    held_elsewhere: OnceLock<HeldElsewhere>,
    /// Each room held, by IP.
    held: parking_lot::Mutex<HashMap<String, Held>>,
    next_token: AtomicU64,
}

/// One promoted room's hold.
struct Held {
    /// Tells the promotion holding it apart from an earlier one.
    token: u64,
    /// The cast it is promoted in.
    stream_id: String,
    /// Whether it has been told to play the stream: only a PLAYING or
    /// PAUSED it reports from then on ends the hold.
    told_to_play: bool,
    /// When it was held, or told to play once it was. Only a state the
    /// room reported after this is told as the hold ends.
    since: Instant,
}

impl PromotionHolds {
    /// Ends promotion `token`'s hold on `ip`, if it still holds it. With
    /// `tell`, clients are told the state GENA last recorded for the room if
    /// they were shown another and the room reported it since it was held,
    /// or told to play: a room that never played shows the STOPPED it
    /// reported. An older record says nothing of the promotion: a promoted
    /// room is often not subscribed yet, and its record can be a STOPPED
    /// from before it joined the cast, while it plays. The transport stays
    /// held while another owner holds it.
    ///
    /// `None` if the hold was not this promotion's; else whether clients
    /// could be told the recorded state.
    fn release(&self, ip: &str, token: u64, tell: bool) -> Option<bool> {
        let since = {
            let mut held = self.held.lock();
            if held.get(ip).map(|hold| hold.token) != Some(token) {
                return None;
            }
            held.remove(ip)?.since
        };
        let elsewhere = self.held_elsewhere.get().is_some_and(|held| held(ip));
        if elsewhere {
            return Some(false);
        }
        let told = tell
            && self
                .sonos_state
                .transport_state_received
                .get(ip)
                .is_some_and(|heard| *heard > since);
        if told {
            tell_released(&self.sonos_state, self.emitter.as_ref(), ip);
        } else {
            self.sonos_state.release_transport(ip);
        }
        Some(told)
    }

    /// Ends the hold a promotion in `stream_id` has on `ip`, if one does:
    /// the room's session there has ended, so nothing it reports is the
    /// promotion any more. As at the end of the grace, clients are told the
    /// state it reported since it was held, and nothing older.
    fn end(&self, stream_id: &str, ip: &str) {
        let token = match self.held.lock().get(ip) {
            Some(hold) if hold.stream_id == stream_id => hold.token,
            _ => return,
        };
        self.release(ip, token, true);
    }
}

/// One promotion's hold on its room's transport (see
/// [`SonosState::hold_transport`]). Dropped before [`Self::promoted`], as
/// on every way a promotion fails, it ends at once.
struct PromotionHold {
    holds: Arc<PromotionHolds>,
    ip: String,
    token: u64,
    /// Whether [`Self::promoted`] has handed it to its grace.
    handed_on: bool,
}

impl PromotionHold {
    /// Holds `ip`'s transport for a promotion in `stream_id`.
    fn new(holds: &Arc<PromotionHolds>, stream_id: &str, ip: &str) -> Self {
        let token = holds.next_token.fetch_add(1, Ordering::Relaxed);
        holds.held.lock().insert(
            ip.to_string(),
            Held {
                token,
                stream_id: stream_id.to_string(),
                told_to_play: false,
                since: Instant::now(),
            },
        );
        holds.sonos_state.hold_transport(ip);
        Self {
            holds: Arc::clone(holds),
            ip: ip.to_string(),
            token,
            handed_on: false,
        }
    }

    /// The room is being told to play the stream.
    fn told_to_play(&self) {
        if let Some(hold) = self.holds.held.lock().get_mut(&self.ip) {
            if hold.token == self.token {
                hold.told_to_play = true;
                hold.since = Instant::now();
            }
        }
    }

    /// The room leads the cast now: it stays held until it reports PLAYING
    /// or PAUSED (see [`SyncGroupManager::promotion_reported`]), its
    /// session ends (see [`SyncGroupManager::room_left`]), or
    /// [`PROMOTION_GRACE`] has passed.
    fn promoted(mut self) {
        self.handed_on = true;
        let holds = Arc::clone(&self.holds);
        let (ip, token) = (self.ip.clone(), self.token);
        tokio::spawn(async move {
            tokio::time::sleep(PROMOTION_GRACE).await;
            let recorded = holds.sonos_state.transport_states.get(&ip).map(|s| *s);
            let Some(told) = holds.release(&ip, token, true) else {
                return;
            };
            log::info!(
                "[GroupSync] Promoted {ip} did not report PLAYING within {} ms; its recorded \
                 state ({}) {}",
                PROMOTION_GRACE.as_millis(),
                recorded.map_or_else(|| "none".to_string(), |s| s.to_string()),
                if told {
                    "is shown"
                } else {
                    "is from before, or the room is held elsewhere, so is not told"
                }
            );
        });
    }
}

impl Drop for PromotionHold {
    fn drop(&mut self) {
        if !self.handed_on {
            self.holds.release(&self.ip, self.token, true);
        }
    }
}

/// Stops holding `speaker_ip`'s transport state, and tells clients the
/// state GENA last reported if they were shown another.
pub(crate) fn tell_released(
    sonos_state: &SonosState,
    emitter: &dyn EventEmitter,
    speaker_ip: &str,
) {
    if let Some(state) = sonos_state.release_transport(speaker_ip) {
        emitter.emit_sonos(SonosEvent::transport_read(speaker_ip.to_string(), state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::regroup::fixtures::{household, leaving, staying};
    use crate::sonos::types::HouseholdMember;

    #[test]
    fn rincon_uuid_names_the_room_followed_and_nothing_else() {
        assert_eq!(
            rincon_uuid("x-rincon:RINCON_ABC01400"),
            Some("RINCON_ABC01400")
        );
        assert_eq!(
            rincon_uuid("X-RINCON:RINCON_ABC01400"),
            Some("RINCON_ABC01400")
        );
        assert_eq!(rincon_uuid("x-rincon:"), None);
        assert_eq!(rincon_uuid("x-rincon-queue:RINCON_ABC01400#0"), None);
        assert_eq!(rincon_uuid("x-rincon-mp3radio://host/stream"), None);
        assert_eq!(rincon_uuid("http://host:49400/stream/abc/live.wav"), None);
        assert!(is_rincon("x-rincon:RINCON_ABC01400"));
        assert!(!is_rincon("http://host:49400/stream/abc/live"));
    }

    /// A household read from groups of room names (see [`household`]),
    /// with our recent `moved` rooms by name.
    fn seen(groups: &[&[&str]], moved: &[(&str, &str)]) -> Household {
        let moved = moved
            .iter()
            .map(|(room, to)| (format!("ip-{room}"), format!("RINCON_{to}")))
            .collect();
        Household::new(household(groups).into(), moved, &HashSet::new())
    }

    /// Who leads the rooms of a group listed without a leader: a room alone
    /// in it, or the one leading a cast of ours; else nobody is known to. A
    /// move of ours the read trails goes before that (issue #475).
    #[test]
    fn the_leader_of_a_group_listed_without_one_is_only_taken_from_what_we_know() {
        let read = |rooms: &[&str]| {
            let member = |room: &&str| HouseholdMember {
                device: HouseholdDevice {
                    uuid: format!("RINCON_{room}"),
                    ip: format!("ip-{room}"),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut read = ZoneGroupSnapshot::default();
            read.household.groups = vec![HouseholdGroup {
                members: rooms.iter().map(member).collect(),
                ..Default::default()
            }];
            read
        };
        let leader_of = |rooms: &[&str], leading: &[&str], moved: &[(&str, &str)], room: &str| {
            let leading = leading.iter().map(|room| format!("ip-{room}")).collect();
            let moved = moved
                .iter()
                .map(|(room, to)| (format!("ip-{room}"), format!("RINCON_{to}")))
                .collect();
            let seen = Household::new(read(rooms), moved, &leading);
            let leader = seen.coordinator_of[&format!("RINCON_{room}")].clone();
            leader.map(|uuid| uuid.replace("RINCON_", ""))
        };
        let both = &["Kitchen", "Office"];
        assert_eq!(
            leader_of(&["Kitchen"], &[], &[], "Kitchen").as_deref(),
            Some("Kitchen")
        );
        assert_eq!(
            leader_of(both, &["Office"], &[], "Kitchen").as_deref(),
            Some("Office")
        );
        assert_eq!(leader_of(both, &[], &[], "Kitchen"), None);
        assert_eq!(leader_of(both, both, &[], "Kitchen"), None);
        let moved = &[("Kitchen", "Den")];
        assert_eq!(
            leader_of(both, &["Office"], moved, "Kitchen").as_deref(),
            Some("Den")
        );
        assert_eq!(
            leader_of(both, &["Office"], moved, "Office").as_deref(),
            Some("Office")
        );
    }

    #[test]
    fn a_room_is_put_back_where_we_moved_its_old_partner_before_a_read_shows_it() {
        // Patio was in Kitchen's group. Kitchen has just been put back into
        // Hall's group, but the read still shows Kitchen alone.
        let seen = seen(
            &[&["Kitchen"], &["Hall"], &["Patio"]],
            &[("Kitchen", "Hall")],
        );
        let plan = plan_restore(
            &[leaving("Patio", "Kitchen", &["Kitchen"])],
            &seen.coordinator_of,
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].ip, "ip-Patio");
        assert_eq!(plan[0].coordinator_uuid, "RINCON_Hall");
    }

    /// Kitchen led Den, and leaves the cast it leads, which plays in Study as
    /// well. Another cast plays in Office and Patio.
    #[test]
    fn only_rooms_that_decide_where_a_room_goes_back_to_are_asked() {
        let asked = |groups: &[&[&str]]| {
            let mut seen = seen(groups, &[]);
            let leaving = [leaving("Kitchen", "Kitchen", &["Den"])];
            let casts = [
                ("Kitchen", "Kitchen"),
                ("Study", "Kitchen"),
                ("Office", "Office"),
                ("Patio", "Office"),
            ]
            .map(|(room, leader)| (format!("RINCON_{room}"), Some(format!("RINCON_{leader}"))));
            let mut ask = seen.unplace(&leaving, &casts.into());
            ask.sort();
            (ask, seen.coordinator_of)
        };
        let (ask, leads) = asked(&[
            &["Kitchen", "Study", "Den", "Hall", "Patio"],
            &["Office", "Attic"],
        ]);
        assert_eq!(ask, ["ip-Den", "ip-Hall", "ip-Patio"]);
        assert_eq!(leads["RINCON_Den"], None);
        for room in ["Hall", "Patio"] {
            let leader = leads[&format!("RINCON_{room}")].as_deref();
            assert_eq!(leader, Some("RINCON_Kitchen"), "{room}");
        }

        let (ask, _) = asked(&[
            &["Kitchen", "Study"],
            &["Den"],
            &["Office", "Patio", "Attic"],
        ]);
        assert!(ask.is_empty(), "{ask:?}");
    }

    #[test]
    fn a_promoted_room_leads_before_a_read_shows_it() {
        // Den was promoted to lead Attic, but the read still shows both
        // following Office.
        let seen = seen(
            &[&["Office", "Den", "Attic"]],
            &[("Den", "Den"), ("Attic", "Den")],
        );
        assert!(seen.leads_only("RINCON_Den", &staying(&["Den", "Attic"])));
        assert!(!seen.leads_only("RINCON_Den", &staying(&["Den"])));
    }
}
