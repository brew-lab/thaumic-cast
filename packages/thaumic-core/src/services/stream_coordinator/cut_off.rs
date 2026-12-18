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
//! for at most [`CUT_PROBE_TIMEOUT`]. A leader that answers, other than
//! playing this stream, was paused, stopped or skipped by someone with the
//! network up, and is left to the usual handling; so is one whose silence a
//! witness or a GENA event shows is not the companion's. Otherwise its
//! transport state is held (see [`SonosState::hold_transport`]), so the
//! STOPPED it reports is not shown, and it is asked again every
//! [`WATCH_TICK`] until it settles:
//!
//! - **Still playing this stream:** it plays out what it holds. It is
//!   released once it fetches again, or after [`DRAIN_MAX`].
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
//! After the Play the hold lasts until GENA reports PLAYING: the STOPPED of
//! the outage, which GENA may deliver seconds after the network returns,
//! comes before it and is not shown. With no word from GENA in
//! [`RESTART_PLAY_TIMEOUT`] the speaker is asked again, and one still
//! stopped is told once more; one that no longer answers is cut off again,
//! and waited for afresh.
//!
//! A speaker that does not answer within [`CUT_OFF_MAX`] of the close, is
//! still on an old address then, or will not play again, ends the whole
//! cast with [`SpeakerRemovalReason::NetworkLost`], so clients say why
//! rather than that the room stopped. Nothing is sent to any of its rooms
//! (see [`SyncGroupManager::hand_on_lost_cast`]). When a witness answers by
//! then, the companion's network is up and the speaker is the one lost: as
//! for a lost leader, the cast is handed on to a room that answered, if it
//! has one, with [`SpeakerRemovalReason::SpeakerLost`].
//!
//! [`PlayoutEvent::ClosedMid`]: crate::stream::PlayoutEvent::ClosedMid
//! [`SonosState::hold_transport`]: crate::state::SonosState::hold_transport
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
use super::StreamCoordinator;
use crate::error::SoapResult;
use crate::events::SpeakerRemovalReason;
use crate::services::playback_session_store::GroupRole;
use crate::sonos::soap::SoapError;
use crate::sonos::types::TransportState;
use crate::stream::parse_stream_uri;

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

/// How often a speaker told to play again is checked for GENA's PLAYING.
const PLAY_CHECK: Duration = Duration::from_millis(500);

/// The speakers cut off from the companion, one watch per speaker playout.
#[derive(Default)]
pub(super) struct CutOffs(Mutex<HashMap<HandoffKey, CutOff>>);

/// One speaker watched after its fetch closed part way.
#[derive(Default)]
struct CutOff {
    /// Whether its transport state is held: once it was taken for cut off.
    held: bool,
    /// Whether GENA reported any state for it before it was held, which
    /// shows the companion can hear it.
    reported: bool,
    /// Whether it is told to Play and has not been cut off again since.
    played: bool,
    /// Whether it needs nothing more: GENA reported it PLAYING or PAUSED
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
}

/// What a cut-off speaker said once it answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// Playing, paused, or stopped on another source or none, or an error
    /// of its own: left to the usual handling.
    Settled,
    /// Playing this stream (or moving to): with its fetch closed, it plays
    /// out what it holds.
    Draining,
    /// Stopped on this URL segment of the stream, at the companion's address.
    Starved(u32),
    /// Stopped on this stream at an address the companion does not have.
    Stale,
}

/// Why a watch ends the cast.
#[derive(Debug, Clone, Copy)]
enum GiveUp {
    /// The speaker did not answer by [`CUT_OFF_MAX`].
    Unanswered,
    /// It was still on an old address then.
    Stale,
    /// It would not play again.
    WontPlay,
}

impl GiveUp {
    fn why(self) -> &'static str {
        match self {
            GiveUp::Unanswered => "it did not answer",
            GiveUp::Stale => "its URL names an address the companion no longer has",
            GiveUp::WontPlay => "it would not play again",
        }
    }
}

/// `call`'s result, or `None` if the speaker could not be reached: the
/// request failed on the way (no connection, a timeout) or took longer than
/// [`CUT_PROBE_TIMEOUT`]. A fault, a bad status or a reply that cannot be
/// read came from the speaker, so it is reachable, and is returned.
async fn ask<T>(call: impl Future<Output = SoapResult<T>>) -> Option<SoapResult<T>> {
    match tokio::time::timeout(CUT_PROBE_TIMEOUT, call).await {
        Err(_) | Ok(Err(SoapError::Http(_))) => None,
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
    /// Starts watching `key`'s speaker after its fetch closed part way, if it
    /// leads a live cast and is not watched already (see the module docs).
    pub(super) fn watch_cut_off(self: &Arc<Self>, key: HandoffKey) {
        if !self.leads_cast(&key) {
            return;
        }
        {
            let mut cut_offs = self.cut_offs.0.lock();
            if cut_offs.contains_key(&key) {
                return;
            }
            cut_offs.insert(key.clone(), CutOff::default());
        }
        let coordinator = Arc::clone(self);
        self.spawn_control(async move { coordinator.run_cut_off(key).await });
    }

    /// Notes a transport state GENA reported for `speaker_ip`, for a watch
    /// of it.
    pub(super) fn note_cut_off_state(&self, speaker_ip: &str, state: TransportState) {
        let plays = matches!(state, TransportState::Playing | TransportState::Paused);
        for (key, cut_off) in self.cut_offs.0.lock().iter_mut() {
            if key.speaker_ip == speaker_ip {
                cut_off.reported |= !cut_off.held;
                cut_off.settled |= plays;
            }
        }
    }

    /// Notes that `key`'s speaker fetched its stream again: one watched and
    /// not yet told to Play needs nothing more. After a Play the fetch is
    /// the Play's, and GENA's PLAYING is waited for.
    pub(super) fn note_cut_off_fetch(&self, key: &HandoffKey) {
        if let Some(cut_off) = self.cut_offs.0.lock().get_mut(key) {
            cut_off.settled |= !cut_off.played;
        }
    }

    /// Whether `key`'s speaker still leads its cast, which is still live.
    fn leads_cast(&self, key: &HandoffKey) -> bool {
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

    /// Asks the speakers other than `key`'s, its followers first (see
    /// [`StreamCoordinator::witnesses`]). When one answers, the companion's
    /// network is up: the followers that did not answer. `None` when none
    /// did.
    async fn ask_witnesses(&self, key: &HandoffKey) -> Option<Vec<String>> {
        let rooms = self.cut_off_followers(key);
        let witnesses = self.witnesses(&key.speaker_ip, &rooms);
        let answered: Vec<bool> =
            futures::future::join_all(witnesses.iter().map(|ip| ask(self.sonos.probe(ip))))
                .await
                .iter()
                .map(Option::is_some)
                .collect();
        answered.contains(&true).then(|| {
            rooms
                .into_iter()
                .zip(answered)
                .filter(|(_, answered)| !answered)
                .map(|(ip, _)| ip)
                .collect()
        })
    }

    /// The watch of `key`, from the probe to the release.
    async fn run_cut_off(self: Arc<Self>, key: HandoffKey) {
        let deadline = Instant::now() + CUT_OFF_MAX;
        let drained_by = Instant::now() + DRAIN_MAX;
        let (answer, witnesses) =
            tokio::join!(self.read_cut_off(&key, false), self.ask_witnesses(&key));
        let network_up = witnesses.is_some();
        let hold = {
            let mut cut_offs = self.cut_offs.0.lock();
            let heard = cut_offs.get(&key).map_or(true, |c| c.reported || c.settled);
            let hold = !heard
                && match answer {
                    Some(answer) => answer == Answer::Draining,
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
            log::debug!(
                "[Stream] Cut off? stream={} speaker={}: no; answered {:?}, others answered {}",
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
        if let Err(give_up) = self.ride_out_cut_off(&key, deadline, drained_by).await {
            self.give_up_cut_off(&key, give_up).await;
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
        loop {
            tokio::time::sleep(WATCH_TICK).await;
            if self.cut_off_settled(key) {
                return Ok(());
            }
            let answer = self.read_cut_off(key, true).await;
            let now = Instant::now();
            match answer {
                Some(Answer::Settled) => return Ok(()),
                // After a Play, playing this stream is the Play working.
                Some(Answer::Draining) if plays > 0 || now >= drained_by => return Ok(()),
                Some(Answer::Draining) => {}
                Some(Answer::Starved(_)) if plays >= RESTART_ATTEMPTS => {
                    return Err(GiveUp::WontPlay)
                }
                Some(Answer::Starved(url_segment)) => {
                    plays += 1;
                    if self.play_cut_off(key, url_segment, plays).await {
                        return Ok(());
                    }
                }
                Some(Answer::Stale) if now >= deadline => return Err(GiveUp::Stale),
                Some(Answer::Stale) => {}
                // Cut off again after a Play: waited for afresh.
                None if plays > 0 => {
                    plays = 0;
                    deadline = now + CUT_OFF_MAX;
                    self.update_cut_off(key, |cut_off| cut_off.played = false);
                    log::info!(
                        "[Stream] Cut off again: stream={} speaker={}",
                        key.stream_id,
                        key.speaker_ip
                    );
                }
                None if now >= deadline => return Err(GiveUp::Unanswered),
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
            (TransportState::Playing | TransportState::Transitioning, Some(_)) => Answer::Draining,
        };
        if record {
            self.sonos_state.record_transport_state(ip, state);
        }
        log::info!(
            "[Stream] Cut off: stream={} speaker={} answered {} on {}",
            key.stream_id,
            ip,
            state,
            track_uri.as_deref().unwrap_or("its track")
        );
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

    /// Tells `key`'s speaker, stopped on URL segment `url_segment` of its
    /// cast, to play again, for the `attempt`th time. Whether it needs
    /// nothing more: GENA reports it playing or paused, or the cast on it
    /// ends, within [`RESTART_PLAY_TIMEOUT`].
    async fn play_cut_off(&self, key: &HandoffKey, url_segment: u32, attempt: u32) -> bool {
        let sent = {
            let _start = self
                .sessions
                .lock_speaker_start(&key.stream_id, &key.speaker_ip)
                .await;
            if !self.leads_cast(key) {
                return true;
            }
            self.update_cut_off(key, |cut_off| {
                cut_off.played = true;
                cut_off.settled = false;
            });
            log::info!(
                "[Stream] Cut-off resume: stream={} speaker={} url_segment={} attempt={}, \
                 sending Play",
                key.stream_id,
                key.speaker_ip,
                url_segment,
                attempt
            );
            self.sonos.play(&key.speaker_ip).await
        };
        if let Err(e) = sent {
            log::warn!(
                "[Stream] Cut-off resume: stream={} speaker={}: Play failed ({})",
                key.stream_id,
                key.speaker_ip,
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

    /// Ends the cast `key`'s speaker leads, which it cannot go on with: every
    /// room of it, the leader last, with nothing sent to any. A leader that
    /// did not answer while a witness does is lost, not cut off: then, as
    /// for a lost leader (see [`super::leader_loss`]), only the followers
    /// that did not answer end, and the cast is handed on to one that did.
    async fn give_up_cut_off(&self, key: &HandoffKey, give_up: GiveUp) {
        let lost = match give_up {
            GiveUp::Unanswered => self.ask_witnesses(key).await,
            GiveUp::Stale | GiveUp::WontPlay => None,
        };
        let (reason, lost_rooms) = match lost {
            Some(lost_rooms) => (SpeakerRemovalReason::SpeakerLost, lost_rooms),
            None => (
                SpeakerRemovalReason::NetworkLost,
                self.cut_off_followers(key),
            ),
        };
        log::warn!(
            "[Stream] Cut off: stream={} speaker={}: {}; ending the cast ({:?})",
            key.stream_id,
            key.speaker_ip,
            give_up.why(),
            reason
        );
        self.sync_group
            .hand_on_lost_cast(&key.stream_id, &key.speaker_ip, &lost_rooms, reason)
            .await;
    }
}
