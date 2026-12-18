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
//! the speaker is asked at once what it is doing, for at most
//! [`CUT_PROBE_TIMEOUT`]. One that answers was paused, stopped or skipped by
//! someone with the network up, and is left to the usual handling. One that
//! does not is taken for cut off: its transport state is held (see
//! [`SonosState::hold_transport`]), so the STOPPED it reports is not shown,
//! and it is asked again every [`WATCH_TICK`] until it answers:
//!
//! - **Playing or paused:** someone saw to it already; it is released.
//! - **Stopped on this stream's URL, at the companion's address now:** it
//!   starved, and is told to Play. It fetches the same URL again, which
//!   starts it from the live edge, and its followers come back with it, as
//!   they stay joined to it throughout.
//! - **Stopped on anything else:** another source, or no media; it is
//!   released and the STOPPED shown, as before.
//! - **Stopped on this stream's URL at an address the companion no longer
//!   has:** nothing serves that URL, so the cast ends.
//!
//! After the Play the hold lasts until GENA reports PLAYING: the STOPPED of
//! the outage, which GENA may deliver seconds after the network returns,
//! comes before it and is not shown. With no word from GENA in
//! [`RESTART_PLAY_TIMEOUT`] the speaker is asked, and one not playing is told
//! once more.
//!
//! A speaker that does not answer within [`CUT_OFF_MAX`] of the close, or
//! will not play again, ends the whole cast with
//! [`SpeakerRemovalReason::NetworkLost`], so clients say why rather than that
//! the room stopped. Nothing is sent to any of its rooms (see
//! [`SyncGroupManager::hand_on_lost_cast`]).
//!
//! [`PlayoutEvent::ClosedMid`]: crate::stream::PlayoutEvent::ClosedMid
//! [`SonosState::hold_transport`]: crate::state::SonosState::hold_transport
//! [`SyncGroupManager::hand_on_lost_cast`]: crate::services::sync_group_manager::SyncGroupManager::hand_on_lost_cast

use std::collections::HashMap;
use std::future::Future;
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
use crate::sonos::types::TransportState;
use crate::stream::parse_stream_uri;

/// How long a speaker whose fetch closed part way has to answer before it
/// is taken for cut off. With the network up one answers in well under a
/// second; in every Wi-Fi drop seen, the close came 0.1 to 0.2 s after the
/// drop, with nothing answering for many seconds after.
const CUT_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// How long after the close a speaker that does not answer is waited for
/// before its cast ends.
const CUT_OFF_MAX: Duration = Duration::from_secs(120);

/// How often a speaker told to play again is checked for GENA's PLAYING.
const PLAY_CHECK: Duration = Duration::from_millis(500);

/// The speakers cut off from the companion, one watch per speaker playout.
#[derive(Default)]
pub(super) struct CutOffs(Mutex<HashMap<HandoffKey, CutOff>>);

/// One speaker watched after its fetch closed part way.
#[derive(Default)]
struct CutOff {
    /// Whether its transport state is held: once it did not answer.
    held: bool,
    /// Whether GENA has reported it PLAYING or PAUSED since the watch began
    /// or the last Play was sent.
    heard: bool,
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
enum Answer {
    /// Playing, paused, or stopped on another source or none: left to the
    /// usual handling.
    Settled,
    /// Stopped on this URL segment of the stream, at the companion's address.
    Starved(u32),
    /// Stopped on this stream at an address the companion no longer has.
    Stale,
}

/// `call`'s answer, or `None` if it failed or took longer than
/// [`CUT_PROBE_TIMEOUT`].
async fn ask<T>(call: impl Future<Output = SoapResult<T>>) -> Option<T> {
    tokio::time::timeout(CUT_PROBE_TIMEOUT, call)
        .await
        .ok()?
        .ok()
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
    /// waiting on it.
    pub(super) fn note_cut_off_state(&self, speaker_ip: &str, state: TransportState) {
        if !matches!(state, TransportState::Playing | TransportState::Paused) {
            return;
        }
        for (key, cut_off) in self.cut_offs.0.lock().iter_mut() {
            if key.speaker_ip == speaker_ip {
                cut_off.heard = true;
            }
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
    /// GENA reported it playing or paused.
    fn cut_off_settled(&self, key: &HandoffKey) -> bool {
        !self.leads_cast(key)
            || self
                .cut_offs
                .0
                .lock()
                .get(key)
                .map_or(true, |cut_off| cut_off.heard)
    }

    /// The watch of `key`, from the probe to the release.
    async fn run_cut_off(self: Arc<Self>, key: HandoffKey) {
        let deadline = Instant::now() + CUT_OFF_MAX;
        if ask(self.sonos.get_transport_info(&key.speaker_ip))
            .await
            .is_some()
        {
            self.cut_offs.0.lock().remove(&key);
            return;
        }
        if let Some(cut_off) = self.cut_offs.0.lock().get_mut(&key) {
            cut_off.held = true;
        }
        self.sonos_state.hold_transport(&key.speaker_ip);
        log::info!(
            "[Stream] Cut off: stream={} speaker={}; holding its state until it answers",
            key.stream_id,
            key.speaker_ip
        );
        if let Err(why) = self.ride_out_cut_off(&key, deadline).await {
            self.give_up_cut_off(&key, why).await;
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

    /// Waits for `key`'s speaker to answer, and plays it again if it
    /// starved. `Err` says why the cast cannot go on.
    async fn ride_out_cut_off(
        &self,
        key: &HandoffKey,
        deadline: Instant,
    ) -> Result<(), &'static str> {
        let answer = loop {
            tokio::time::sleep(WATCH_TICK).await;
            if self.cut_off_settled(key) {
                return Ok(());
            }
            match self.read_cut_off(key).await {
                Some(answer) => break answer,
                None if Instant::now() >= deadline => return Err("it did not answer"),
                None => {}
            }
        };
        match answer {
            Answer::Settled => Ok(()),
            Answer::Stale => Err("its URL names an address the companion no longer has"),
            Answer::Starved(url_segment) => self.resume_cut_off(key, url_segment).await,
        }
    }

    /// Asks `key`'s speaker what it is doing, and records the transport
    /// state it gives in place of the one from before the cut. `None` while
    /// it does not answer, or is between states.
    async fn read_cut_off(&self, key: &HandoffKey) -> Option<Answer> {
        let ip = key.speaker_ip.as_str();
        let state = ask(self.sonos.get_transport_info(ip)).await?;
        let (answer, track_uri) = match state {
            TransportState::Transitioning => return None,
            TransportState::Playing | TransportState::Paused => (Answer::Settled, None),
            TransportState::Stopped => {
                let track_uri = ask(self.sonos.get_position_info(ip)).await?.track_uri;
                let answer = match url_segment_of(&track_uri, &key.stream_id) {
                    None => Answer::Settled,
                    Some(url_segment) if self.at_our_address(&track_uri) => {
                        Answer::Starved(url_segment)
                    }
                    Some(_) => Answer::Stale,
                };
                (answer, Some(track_uri))
            }
        };
        self.sonos_state.record_transport_state(ip, state);
        log::info!(
            "[Stream] Cut off: stream={} speaker={} answered {} on {}",
            key.stream_id,
            ip,
            state,
            track_uri.as_deref().unwrap_or("its track")
        );
        Some(answer)
    }

    /// Whether `uri` names the companion's address as it is now.
    fn at_our_address(&self, uri: &str) -> bool {
        parse_stream_uri(uri)
            .is_some_and(|parsed| host_of(parsed.authority) == self.network.get_local_ip())
    }

    /// Tells `key`'s speaker, stopped on URL segment `url_segment` of its
    /// cast, to play again, up to [`RESTART_ATTEMPTS`] times. `Err` when it
    /// would not.
    async fn resume_cut_off(&self, key: &HandoffKey, url_segment: u32) -> Result<(), &'static str> {
        for attempt in 1..=RESTART_ATTEMPTS {
            let sent = {
                let _start = self
                    .sessions
                    .lock_speaker_start(&key.stream_id, &key.speaker_ip)
                    .await;
                if !self.leads_cast(key) {
                    return Ok(());
                }
                if let Some(cut_off) = self.cut_offs.0.lock().get_mut(key) {
                    cut_off.heard = false;
                }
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
            match sent {
                Ok(()) if self.await_playing(key).await => return Ok(()),
                Ok(()) => {}
                Err(e) => log::warn!(
                    "[Stream] Cut-off resume: stream={} speaker={}: Play failed ({})",
                    key.stream_id,
                    key.speaker_ip,
                    e
                ),
            }
        }
        Err("it would not play again")
    }

    /// Whether `key`'s speaker, just told to play, needs no more: GENA
    /// reports it playing or paused (or the cast on it ends) within
    /// [`RESTART_PLAY_TIMEOUT`], or, with no word from GENA by then, asked,
    /// it says it is playing or paused, or is on another source.
    async fn await_playing(&self, key: &HandoffKey) -> bool {
        let until = Instant::now() + RESTART_PLAY_TIMEOUT;
        while Instant::now() < until {
            tokio::time::sleep(PLAY_CHECK).await;
            if self.cut_off_settled(key) {
                return true;
            }
        }
        matches!(self.read_cut_off(key).await, Some(Answer::Settled))
    }

    /// Ends the cast `key`'s speaker leads, which it cannot go on with for
    /// `why`: every room of it, the leader last, with nothing sent to any.
    async fn give_up_cut_off(&self, key: &HandoffKey, why: &str) {
        log::warn!(
            "[Stream] Cut off: stream={} speaker={}: {}; ending the cast",
            key.stream_id,
            key.speaker_ip,
            why
        );
        let followers: Vec<String> = self
            .sessions
            .get_slaves_for_coordinator(&key.stream_id, &key.speaker_ip)
            .into_iter()
            .map(|(follower, _)| follower.speaker_ip)
            .collect();
        self.sync_group
            .hand_on_lost_cast(
                &key.stream_id,
                &key.speaker_ip,
                &followers,
                SpeakerRemovalReason::NetworkLost,
            )
            .await;
    }
}
