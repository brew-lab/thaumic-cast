//! Bringing back a cast whose leading speaker starved while the companion
//! was cut off from its network.
//!
//! When the machine running the companion (a phone, a laptop) loses its
//! Wi-Fi, the speaker leading a PCM cast plays out what it holds, closes its
//! fetch part way through the segment and stops. Nothing brings it back: once
//! the network returns it reports STOPPED, which a client reads as the room
//! stopping by itself, and the cast ends on it (or its other rooms go silent
//! with it).
//!
//! So when the leader's fetch closes part way ([`PlayoutEvent::ClosedMid`]),
//! the speaker, and up to three others as witnesses (see
//! [`StreamCoordinator::witnesses`]), are asked at once what they are doing,
//! for at most [`CUT_PROBE_TIMEOUT`]. The household's speakers are taken as
//! they are then, for every later ask too: a discovery during the outage
//! finds none and empties the groups. A leader that answers, other than
//! playing this stream, was paused, stopped or skipped by someone with the
//! network up, and is left to the usual handling; so is one whose silence a
//! witness or a GENA event shows is not the companion's. Otherwise its
//! transport state is held (see [`SonosState::hold_transport`]), so the
//! STOPPED it reports is not shown, and it is asked again every
//! [`WATCH_TICK`] until it settles:
//!
//! - **Still playing this stream:** it plays out what it holds. It is
//!   released once it fetches again, or after [`DRAIN_MAX`]. A fetch that
//!   closes part way in turn is watched as the first was.
//! - **Playing, or moving to, another segment of this stream than the one
//!   it last fetched, at the companion's address:** with the network down
//!   it moved on to the segment queued next, which it could not fetch: it
//!   holds nothing. Once the network is back it fetches that segment by
//!   itself, 3.5 to 4.4 s after it answered in device tests, answering no
//!   command until then; one told to play meanwhile restarts a second time.
//!   So it is given [`MOVED_ON_WAIT`] to fetch, which settles it. Only one
//!   that has not fetched by then is told to play the segment it last
//!   fetched, which starts it from the live edge as a Play does below; one
//!   that fetches while that segment is being set is sent no Play.
//! - **Playing or paused otherwise:** someone saw to it already; released.
//! - **Stopped on this stream's URL, at the companion's address now:** it
//!   starved, and is told to Play. It fetches the same URL again, which
//!   starts it from the live edge, and its followers come back with it, as
//!   they stay joined to it throughout.
//! - **Stopped on anything else:** another source, or no media; it is
//!   released and the STOPPED shown, as before.
//! - **Stopped on this stream's URL at an address the companion does not
//!   have:** the address may only lag the network's return, so it is looked
//!   for again, and asked again until [`CUT_OFF_MAX`].
//!
//! After the Play, or the play of the segment, the hold lasts until GENA
//! reports PLAYING, or the speaker answers PLAYING, on the segment it was
//! told to play: the STOPPED of the outage, which GENA may deliver seconds
//! after the network returns, comes before it and is not shown. One still
//! on the segment it moved on to has not played it, and is told again.
//! With no word from GENA in [`RESTART_PLAY_TIMEOUT`] the speaker is asked
//! again, and one still stopped is told once more; one that no longer
//! answers is cut off again, and waited for afresh.
//!
//! A speaker still on an old address at [`CUT_OFF_MAX`] after the close,
//! or that will not play again, answers, so the network is up: the whole
//! cast ends as a normal stop does, its rooms put back (see
//! [`SyncGroupManager::end_cast`]), with [`SpeakerRemovalReason::NetworkLost`]
//! so clients say why rather than that the room stopped. One that does not
//! answer by then ends the cast with nothing sent to any of its rooms (see
//! [`SyncGroupManager::hand_on_lost_cast`]): as `NetworkLost` when the
//! witnesses do not answer either; when one does, the companion's network
//! is up and the speaker is the one lost, so, as for a lost leader, the
//! cast is handed on to a room that answered, if it has one, with
//! [`SpeakerRemovalReason::SpeakerLost`]. With no other speaker to ask, a
//! lost speaker cannot be told from a lost network, and it ends as
//! `SpeakerLost`.
//!
//! [`PlayoutEvent::ClosedMid`]: crate::stream::PlayoutEvent::ClosedMid
//! [`SonosState::hold_transport`]: crate::state::SonosState::hold_transport
//! [`SyncGroupManager::end_cast`]: crate::services::sync_group_manager::SyncGroupManager::end_cast
//! [`SyncGroupManager::hand_on_lost_cast`]: crate::services::sync_group_manager::SyncGroupManager::hand_on_lost_cast

use std::collections::HashMap;
use std::future::Future;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::time::Instant;

use super::continuation::{
    url_segment_of, HandoffKey, RESTART_ATTEMPTS, RESTART_PLAY_TIMEOUT, WATCH_TICK,
};
use super::leader_loss::pick_witnesses;
use super::StreamCoordinator;
use crate::error::SoapResult;
use crate::events::SpeakerRemovalReason;
use crate::services::playback_session_store::GroupRole;
use crate::sonos::types::TransportState;
use crate::stream::{parse_stream_uri, uri_for_log};

/// How long a speaker whose fetch closed part way has to answer before it
/// is taken for cut off. With the network up one answers in well under a
/// second; in every Wi-Fi drop seen, the close came 0.1 to 0.2 s after the
/// drop, with nothing answering for many seconds after.
const CUT_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// How long after the close a speaker that does not answer, or answers on
/// an address the companion does not have, is waited for before its cast
/// ends.
const CUT_OFF_MAX: Duration = Duration::from_secs(120);

/// How long after the close a speaker still playing this stream is held
/// while it neither fetches again nor stops: one whose connection died in a
/// short drop plays out what it holds, then stops, and must not be shown
/// stopping.
const DRAIN_MAX: Duration = Duration::from_secs(20);

/// How long a leader on a segment it never fetched (see the module docs)
/// is given to fetch by itself, from its first such answer: about twice the
/// 3.5 and 4.4 s seen.
const MOVED_ON_WAIT: Duration = Duration::from_secs(8);

/// How often a speaker told to play again is checked for GENA's PLAYING.
const PLAY_CHECK: Duration = Duration::from_millis(500);

/// The speakers cut off from the companion, one watch per speaker playout.
#[derive(Default)]
pub(super) struct CutOffs(Mutex<HashMap<HandoffKey, CutOff>>);

/// One speaker watched after its fetch closed part way.
#[derive(Default)]
struct CutOff {
    /// The URL segment it last fetched, or was told to Play on.
    last_fetched: u32,
    /// Whether its transport state is held: once it was taken for cut off.
    held: bool,
    /// Whether GENA reported any state for it before it was held, which
    /// shows the companion can hear it.
    reported: bool,
    /// Whether it is told to Play and has not been cut off again since.
    played: bool,
    /// Whether it needs nothing more: GENA reported it PAUSED, or PLAYING
    /// on the segment it last fetched or on a track not of this stream,
    /// since the watch began or the last Play was sent, or, before any
    /// Play, it fetched the stream again.
    settled: bool,
}

impl CutOffs {
    /// The speakers held by a cut-off watch.
    pub(super) fn held(&self) -> Vec<String> {
        self.0
            .lock()
            .iter()
            .filter(|(_, cut_off)| cut_off.held)
            .map(|(key, _)| key.speaker_ip.clone())
            .collect()
    }

    /// Whether a cut-off watch holds `speaker_ip`.
    pub(super) fn holds(&self, speaker_ip: &str) -> bool {
        self.0
            .lock()
            .iter()
            .any(|(key, cut_off)| cut_off.held && key.speaker_ip == speaker_ip)
    }
}

/// What a cut-off speaker said once it answered.
#[derive(Debug, Clone, Copy)]
enum Answer {
    /// Playing, paused, or stopped on another source or none, or an error
    /// of its own: left to the usual handling.
    Settled,
    /// Playing this stream, or moving to (TRANSITIONING) if not `playing`:
    /// with its fetch closed, it plays out what it holds.
    Draining { playing: bool },
    /// Stopped on this URL segment of the stream, at the companion's address.
    Starved(u32),
    /// Playing, or moving to (TRANSITIONING), a URL segment it never
    /// fetched, at the companion's address.
    MovedOn,
    /// Stopped on this stream at an address the companion does not have.
    Stale,
}

/// Why a watch ends the cast, for the log, and whether the speaker
/// answers.
type GiveUp = (&'static str, bool);

/// What the speakers other than a cut-off one said.
enum Witnesses {
    /// There are none to ask.
    Absent,
    /// None answered: the companion's network is down.
    Silent,
    /// One answered, so the companion's network is up: the followers that
    /// did not.
    Answered(Vec<String>),
}

/// `call`'s result, or `None` if the speaker could not be reached (see
/// [`SoapError::unreachable`]) or took longer than [`CUT_PROBE_TIMEOUT`].
///
/// [`SoapError::unreachable`]: crate::sonos::soap::SoapError::unreachable
pub(super) async fn ask<T>(call: impl Future<Output = SoapResult<T>>) -> Option<SoapResult<T>> {
    match tokio::time::timeout(CUT_PROBE_TIMEOUT, call).await {
        Err(_) => None,
        Ok(Err(e)) if e.unreachable() => None,
        Ok(result) => Some(result),
    }
}

/// The host of a URL's `host:port`, without an IPv6 address's brackets.
fn host_of(authority: &str) -> &str {
    authority
        .rsplit_once(':')
        .map_or(authority, |(host, _)| host)
        .trim_start_matches('[')
        .trim_end_matches(']')
}

impl StreamCoordinator {
    /// Starts watching `key`'s speaker after its fetch of URL segment
    /// `url_segment` closed part way, if it leads a live cast (see the module
    /// docs). One watched already and not told to Play, whose fetch since
    /// settled it, is watched on: that fetch closed part way too.
    pub(super) fn watch_cut_off(self: &Arc<Self>, key: HandoffKey, url_segment: u32) {
        if !self.leads_cast(&key) {
            return;
        }
        {
            let mut cut_offs = self.cut_offs.0.lock();
            if let Some(cut_off) = cut_offs.get_mut(&key) {
                cut_off.last_fetched = url_segment;
                if !cut_off.played {
                    cut_off.settled = false;
                }
                return;
            }
            cut_offs.insert(
                key.clone(),
                CutOff {
                    last_fetched: url_segment,
                    ..CutOff::default()
                },
            );
        }
        let coordinator = Arc::clone(self);
        self.spawn_control(async move { coordinator.run_cut_off(key).await });
    }

    /// Notes a transport state GENA reported for `speaker_ip`, on
    /// `track_uri`, for a watch of it.
    pub(super) fn note_cut_off_state(
        &self,
        speaker_ip: &str,
        state: TransportState,
        track_uri: Option<&str>,
    ) {
        for (key, cut_off) in self.cut_offs.0.lock().iter_mut() {
            if key.speaker_ip == speaker_ip {
                cut_off.reported |= !cut_off.held;
                cut_off.settled |= match state {
                    TransportState::Paused => true,
                    // With no track named, the next answer decides.
                    TransportState::Playing => track_uri.is_some_and(|uri| {
                        url_segment_of(uri, &key.stream_id)
                            .map_or(true, |s| s == cut_off.last_fetched)
                    }),
                    TransportState::Stopped | TransportState::Transitioning => false,
                };
            }
        }
    }

    /// Notes that `key`'s speaker fetched URL segment `url_segment` of its
    /// stream again: one watched and not yet told to Play needs nothing
    /// more. After a Play the fetch is the Play's, and GENA's PLAYING is
    /// waited for.
    pub(super) fn note_cut_off_fetch(&self, key: &HandoffKey, url_segment: u32) {
        if let Some(cut_off) = self.cut_offs.0.lock().get_mut(key) {
            cut_off.last_fetched = url_segment;
            cut_off.settled |= !cut_off.played;
        }
    }

    /// Whether `key`'s speaker still leads its cast, which is still live.
    pub(super) fn leads_cast(&self, key: &HandoffKey) -> bool {
        self.get_stream(&key.stream_id).is_some()
            && self
                .sessions
                .get(&key.stream_id, &key.speaker_ip)
                .is_some_and(|s| s.role == GroupRole::Coordinator)
    }

    /// Whether the watch of `key` is over: the cast on the speaker ended, or
    /// it needs nothing more (see [`CutOff::settled`]).
    fn cut_off_settled(&self, key: &HandoffKey) -> bool {
        !self.leads_cast(key)
            || self
                .cut_offs
                .0
                .lock()
                .get(key)
                .map_or(true, |cut_off| cut_off.settled)
    }

    /// Whether `key`'s speaker, on URL segment `url_segment`, is on one other than it last fetched.
    fn cut_off_moved_on(&self, key: &HandoffKey, url_segment: u32) -> bool {
        self.cut_offs
            .0
            .lock()
            .get(key)
            .is_some_and(|cut_off| cut_off.last_fetched != url_segment)
    }

    /// Marks `key`'s speaker told to Play. Whether something settled it
    /// since it was last marked or played (see [`CutOff::settled`]), which
    /// no longer counts: what it does after the play decides. Also `true`
    /// when its watch is gone.
    fn mark_cut_off_played(&self, key: &HandoffKey) -> bool {
        self.cut_offs.0.lock().get_mut(key).map_or(true, |cut_off| {
            cut_off.played = true;
            std::mem::take(&mut cut_off.settled)
        })
    }

    /// Changes `key`'s watch with `change`.
    fn update_cut_off(&self, key: &HandoffKey, change: impl FnOnce(&mut CutOff)) {
        if let Some(cut_off) = self.cut_offs.0.lock().get_mut(key) {
            change(cut_off);
        }
    }

    /// The rooms following `key`'s speaker.
    fn cut_off_followers(&self, key: &HandoffKey) -> Vec<String> {
        self.sessions
            .get_slaves_for_coordinator(&key.stream_id, &key.speaker_ip)
            .into_iter()
            .map(|(follower, _)| follower.speaker_ip)
            .collect()
    }

    /// Asks the speakers other than `key`'s, its followers first, then the
    /// others of `household` (see [`StreamCoordinator::witnesses`]).
    async fn ask_witnesses(&self, key: &HandoffKey, household: &[String]) -> Witnesses {
        let rooms = self.cut_off_followers(key);
        let witnesses = pick_witnesses(&key.speaker_ip, &rooms, household);
        if witnesses.is_empty() {
            return Witnesses::Absent;
        }
        let answered: Vec<bool> =
            futures::future::join_all(witnesses.iter().map(|ip| ask(self.sonos.probe(ip))))
                .await
                .iter()
                .map(Option::is_some)
                .collect();
        if !answered.contains(&true) {
            return Witnesses::Silent;
        }
        Witnesses::Answered(
            rooms
                .into_iter()
                .zip(answered)
                .filter(|(_, answered)| !answered)
                .map(|(ip, _)| ip)
                .collect(),
        )
    }

    /// The watch of `key`, from the probe to the release.
    async fn run_cut_off(self: Arc<Self>, key: HandoffKey) {
        let deadline = Instant::now() + CUT_OFF_MAX;
        let drained_by = Instant::now() + DRAIN_MAX;
        let household = self.household();
        let (answer, witnesses) = tokio::join!(
            self.read_cut_off(&key, false),
            self.ask_witnesses(&key, &household)
        );
        let network_up = matches!(witnesses, Witnesses::Answered(_));
        let hold = {
            let mut cut_offs = self.cut_offs.0.lock();
            let heard = cut_offs.get(&key).map_or(true, |c| c.reported || c.settled);
            let hold = !heard
                && match answer {
                    Some(answer) => matches!(answer, Answer::Draining { .. } | Answer::MovedOn),
                    None => !network_up,
                };
            match cut_offs.get_mut(&key) {
                Some(cut_off) if hold => cut_off.held = true,
                _ => {
                    cut_offs.remove(&key);
                }
            }
            hold
        };
        if !hold {
            log::info!(
                "[Stream] Closed mid-segment: stream={} speaker={}: not held; answered {:?}, \
                 others answered {}",
                key.stream_id,
                key.speaker_ip,
                answer,
                network_up
            );
            return;
        }
        self.sonos_state.hold_transport(&key.speaker_ip);
        log::info!(
            "[Stream] Cut off: stream={} speaker={} ({}); holding its state until it settles",
            key.stream_id,
            key.speaker_ip,
            if answer.is_some() {
                "playing out what it holds"
            } else {
                "no answer"
            }
        );
        if let Err((why, answers)) = self.ride_out_cut_off(&key, deadline, drained_by).await {
            self.give_up_cut_off(&key, &household, why, answers).await;
        }
        let held = self
            .cut_offs
            .0
            .lock()
            .remove(&key)
            .is_some_and(|cut_off| cut_off.held);
        if held && !self.held_speakers().contains(&key.speaker_ip) {
            self.release_transport(&key.speaker_ip);
        }
    }

    /// Asks `key`'s speaker every [`WATCH_TICK`] until it settles, and plays
    /// it again when it starved (see the module docs).
    async fn ride_out_cut_off(
        &self,
        key: &HandoffKey,
        mut deadline: Instant,
        drained_by: Instant,
    ) -> Result<(), GiveUp> {
        let mut plays = 0;
        let mut moved_on_at = None;
        loop {
            tokio::time::sleep(WATCH_TICK).await;
            if self.cut_off_settled(key) {
                return Ok(());
            }
            let answer = self.read_cut_off(key, true).await;
            let now = Instant::now();
            match answer {
                Some(Answer::Settled) => return Ok(()),
                // Given a while to fetch by itself, which settles it.
                Some(Answer::MovedOn)
                    if plays == 0 && now < *moved_on_at.get_or_insert(now) + MOVED_ON_WAIT => {}
                // After a Play, PLAYING is the Play working; TRANSITIONING
                // is read again.
                Some(Answer::Draining { playing }) => {
                    let done = if plays > 0 {
                        playing || now >= deadline
                    } else {
                        now >= drained_by
                    };
                    if done {
                        return Ok(());
                    }
                }
                Some(Answer::Starved(_) | Answer::MovedOn) if plays >= RESTART_ATTEMPTS => {
                    return Err(("it would not play again", true))
                }
                Some(answer @ (Answer::Starved(_) | Answer::MovedOn)) => {
                    plays += 1;
                    if self.play_cut_off(key, answer, plays).await {
                        return Ok(());
                    }
                }
                Some(Answer::Stale) if now >= deadline => {
                    return Err(("its URL names an address the companion no longer has", true))
                }
                Some(Answer::Stale) => {}
                // Cut off again after a Play: waited for afresh.
                None if plays > 0 => {
                    plays = 0;
                    moved_on_at = None;
                    deadline = now + CUT_OFF_MAX;
                    self.update_cut_off(key, |cut_off| cut_off.played = false);
                    log::info!(
                        "[Stream] Cut off again: stream={} speaker={}",
                        key.stream_id,
                        key.speaker_ip
                    );
                }
                None if now >= deadline => return Err(("it did not answer", false)),
                None => {}
            }
        }
    }

    /// Asks `key`'s speaker what it is doing and, if `record` (it is held),
    /// records the transport state it gives in place of the one from before
    /// the cut. `None` while it cannot be reached.
    async fn read_cut_off(&self, key: &HandoffKey, record: bool) -> Option<Answer> {
        let ip = key.speaker_ip.as_str();
        let Ok(state) = ask(self.sonos.get_transport_info(ip)).await? else {
            return Some(Answer::Settled);
        };
        let track_uri = match state {
            TransportState::Paused => None,
            _ => match ask(self.sonos.get_position_info(ip)).await? {
                Ok(position) => Some(position.track_uri),
                Err(_) => return Some(Answer::Settled),
            },
        };
        let ours = track_uri
            .as_deref()
            .and_then(|uri| Some((uri, url_segment_of(uri, &key.stream_id)?)));
        let answer = match (state, ours) {
            (TransportState::Paused, _) | (_, None) => Answer::Settled,
            (TransportState::Stopped, Some((uri, url_segment))) => {
                if self.at_our_address(ip, uri) {
                    Answer::Starved(url_segment)
                } else {
                    Answer::Stale
                }
            }
            (TransportState::Playing | TransportState::Transitioning, Some((uri, url_segment)))
                if self.cut_off_moved_on(key, url_segment) && self.at_our_address(ip, uri) =>
            {
                Answer::MovedOn
            }
            (TransportState::Playing | TransportState::Transitioning, Some(_)) => {
                Answer::Draining {
                    playing: state == TransportState::Playing,
                }
            }
        };
        let on = track_uri.as_deref().map_or("its track".into(), uri_for_log);
        if record {
            self.sonos_state.record_transport_state(ip, state);
            log::info!(
                "[Stream] Cut off: stream={} speaker={ip} answered {state} on {on}",
                key.stream_id
            );
        } else {
            log::debug!(
                "[Stream] Closed mid-segment: stream={} speaker={ip} answered {state} on {on}",
                key.stream_id
            );
        }
        Some(answer)
    }

    /// Whether `uri` names the companion's address. When it does not, the
    /// address may only lag the network's return, so it is looked for again
    /// (see [`crate::context::NetworkContext::prefer_address_reachable_from`])
    /// first.
    fn at_our_address(&self, speaker_ip: &str, uri: &str) -> bool {
        let Some(host) = parse_stream_uri(uri).map(|parsed| host_of(parsed.authority).to_string())
        else {
            return false;
        };
        if host == self.network.get_local_ip() {
            return true;
        }
        if let Ok(speaker) = speaker_ip.parse::<Ipv4Addr>() {
            self.network.prefer_address_reachable_from(&[speaker]);
        }
        host == self.network.get_local_ip()
    }

    /// Tells `key`'s speaker to play again, for the `attempt`th time, as
    /// its `answer` calls for: stopped on a URL segment of its cast
    /// ([`Answer::Starved`]), with a Play; moved on to one it never fetched
    /// ([`Answer::MovedOn`]), with a play of the segment it last fetched,
    /// whose Play is not sent if a fetch, or GENA's word, settles it while
    /// the segment is set (the next answer then decides). Whether it needs
    /// nothing more within [`RESTART_PLAY_TIMEOUT`]: GENA reports it PAUSED,
    /// or PLAYING on the segment it was told to play (see
    /// [`CutOff::settled`]), or the cast on it ends.
    async fn play_cut_off(&self, key: &HandoffKey, answer: Answer, attempt: u32) -> bool {
        let (stopped_on, sending) = match answer {
            Answer::Starved(url_segment) => (Some(url_segment), "sending Play"),
            _ => (None, "playing the segment it last fetched"),
        };
        let ip = key.speaker_ip.as_str();
        let sent = {
            let _start = self.sessions.lock_speaker_start(&key.stream_id, ip).await;
            // A fetch since, or GENA's word, settled it while this waited.
            if self.cut_off_settled(key) {
                return true;
            }
            let (Some(stream), Some(session)) = (
                self.get_stream(&key.stream_id),
                self.sessions.get(&key.stream_id, ip),
            ) else {
                return true;
            };
            let url_segment = {
                let mut cut_offs = self.cut_offs.0.lock();
                let Some(cut_off) = cut_offs.get_mut(key) else {
                    return true;
                };
                // Marked played only before the Play: a fetch while the
                // segment is set settles it, and then no Play is sent.
                cut_off.played = false;
                // A Play fetches the segment it stopped on.
                cut_off.last_fetched = stopped_on.unwrap_or(cut_off.last_fetched);
                cut_off.last_fetched
            };
            log::info!(
                "[Stream] Cut-off resume: stream={} speaker={ip} url_segment={url_segment} \
                 attempt={attempt}, {sending}",
                key.stream_id
            );
            let set = match stopped_on {
                Some(_) => Ok(()),
                None => {
                    self.set_segment(key, &stream, &session, url_segment, false)
                        .await
                }
            };
            match set {
                Err(e) => Err(e),
                Ok(()) if self.mark_cut_off_played(key) => {
                    log::info!(
                        "[Stream] Cut-off resume: stream={} speaker={ip}: it fetched by \
                         itself while its segment was set; no Play sent",
                        key.stream_id
                    );
                    return false;
                }
                Ok(()) => self.sonos.play(ip).await,
            }
        };
        if let Err(e) = sent {
            log::warn!(
                "[Stream] Cut-off resume: stream={} speaker={}: {} failed ({})",
                key.stream_id,
                key.speaker_ip,
                sending,
                e
            );
            return false;
        }
        let until = Instant::now() + RESTART_PLAY_TIMEOUT;
        while Instant::now() < until {
            tokio::time::sleep(PLAY_CHECK).await;
            if self.cut_off_settled(key) {
                return true;
            }
        }
        false
    }

    /// Ends the cast `key`'s speaker leads, which it cannot go on with, for
    /// `why`. One that `answers` is stopped with its rooms as a normal stop
    /// does. One that does not is sent nothing, nor are its rooms; when a
    /// witness answers it is lost, not cut off: then, as for a lost leader
    /// (see [`super::leader_loss`]), only the followers that did not answer
    /// end, and the cast is handed on to one that did. The witnesses come
    /// from `household`, as it was when the watch began.
    async fn give_up_cut_off(
        &self,
        key: &HandoffKey,
        household: &[String],
        why: &str,
        answers: bool,
    ) {
        use SpeakerRemovalReason::{NetworkLost, SpeakerLost};
        let (stream_id, ip) = (key.stream_id.as_str(), key.speaker_ip.as_str());
        let (reason, lost_rooms) = if answers {
            (NetworkLost, None)
        } else {
            match self.ask_witnesses(key, household).await {
                Witnesses::Silent => (NetworkLost, Some(self.cut_off_followers(key))),
                // With none to ask, a lost speaker cannot be told from a lost
                // network; it has no followers either.
                Witnesses::Absent => (SpeakerLost, Some(Vec::new())),
                Witnesses::Answered(lost_rooms) => (SpeakerLost, Some(lost_rooms)),
            }
        };
        log::warn!(
            "[Stream] Cut off: stream={stream_id} speaker={ip}: {why}; ending the cast ({reason:?})"
        );
        match lost_rooms {
            None => self.sync_group.end_cast(stream_id, ip, reason).await,
            Some(lost_rooms) => {
                self.sync_group
                    .hand_on_lost_cast(stream_id, ip, &lost_rooms, reason)
                    .await
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonos::lan::protocol::{code, transport_error};
    use crate::sonos::soap::SoapError;

    /// Proves: over port 1443 a missing reply and a socket that closed or
    /// would not open mean the speaker cannot be reached, as a failed request
    /// does over UPnP; what the speaker itself said is an answer.
    #[tokio::test]
    async fn only_an_error_that_is_no_answer_counts_as_unreachable() {
        let unreachable = |e| async { ask(async { Err::<(), _>(e) }).await.is_none() };
        for c in [code::TIMEOUT, code::SOCKET_CLOSED, code::CONNECT_FAILED] {
            assert!(unreachable(transport_error(c, "")).await, "{c}");
        }
        for c in [code::BAD_REPLY, code::GROUP_MOVED, "ERROR_COMMAND_FAILED"] {
            assert!(!unreachable(transport_error(c, "")).await, "{c}");
        }
        assert!(!unreachable(SoapError::UpnpDisabled).await);
    }
}
