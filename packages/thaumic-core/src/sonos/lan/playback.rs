//! Casts over port 1443: the speaker plays a cloud queue Thaumic serves.
//!
//! A cast on a coordinator creates a playback session on its group, follows
//! the session's and the group's events, and loads a queue whose item is the
//! PCM segment the services asked for (see [`super::queue`]). The household's
//! route is held on port 1443 for as long as the cast is live.
//!
//! What the services see is what UPnP gives them (measured on firmware 86.10):
//! - **State and position** come from `getPlaybackStatus`. The position is
//!   floored to whole seconds, as RelTime is, so the monitor's model is
//!   unchanged. A cast paused at its item's declared end reads as STOPPED,
//!   as a UPnP speaker stops when a body ends, so the services' restart
//!   path takes over; a pause before the end stays PAUSED.
//! - **The track URI** is the item's own segment URL, or, while the speaker
//!   is idle, the item it last played.
//! - **The next segment** is listed in the queue behind the current one
//!   when the cast continues (`PcmContinuation` `auto` or `next`), so the
//!   speaker fetches and plays it itself with no gap, and `set_next_uri`
//!   has nothing left to send. A next segment the speaker could not play
//!   leaves it PAUSED on that segment, never having played it: that reads as
//!   STOPPED on the segment before, so the restart path loads the next one.
//! - **MP3 and AAC** are not queued: they are loaded with `loadStreamUrl`,
//!   which the speaker fetches as it does an `x-rincon-mp3radio` cast (a
//!   plain GET, then a Winamp GET with `icy-metadata: 1`), so ICY titles work
//!   as on port 1400. The speaker names the item itself: while the session is
//!   ours, whatever item it plays is the stream, and once that is in doubt,
//!   only the item last seen before.
//! - **FLAC** is refused: neither a queued FLAC item (finite or live) nor a
//!   FLAC stream URL ever played on firmware 86.10. The services tell the user
//!   to cast PCM or AAC, or switch UPnP on (owner decision, 2026-10-27).
//! - **Resume** loads the current item again: after a pause, `play` makes the
//!   speaker fetch once and end the item.
//! - **Stop** ends the queue first, so a speaker that asks again gets nothing,
//!   then pauses and leaves the session. The HTTP side is closed before
//!   this, as on UPnP.
//! - **Authentication switched on** mid-cast refuses every command, but
//!   closing the HTTP side still silences the room (it plays out what it
//!   holds and pauses). A stop then forgets the cast, and the session is left
//!   again every [`LEAVE_RETRY_EVERY`] until the speaker lets it go, as it
//!   does once Authentication is off.
//! - **A takeover** is any eviction of a live session we did not cause:
//!   another app's session, the Sonos app, or the TV input. Its reason cannot
//!   tell it from our own leave, so a session is ours to end only through
//!   [`LanClient::end_cast`], which forgets it first. An evicted session is
//!   never paused afterwards: that would pause the TV.
//! - **A dropped socket** is reopened and the session joined again: playback
//!   carries on over the same audio request, and the speaker returns the same
//!   session. An eviction can be lost with the socket, and joining would evict
//!   whatever took the room over, so the speaker's current item is read first:
//!   if it is ours, playing or not, the cast is still ours. A load refused
//!   because the session is gone is looked into the same way.
//! - **A coordinator moved by the household** (it left its group in the Sonos
//!   app) hands the group and our session to the room promoted in its place,
//!   which was seen both to stay PAUSED and to ask for the stream from where
//!   its leader was. The cast goes on there, as on UPnP, and a room left
//!   paused is told to play. If the message about the move is lost, the next
//!   status finds it: that asks about the group the cast was started on, and
//!   the room that left answers with where the group went. Handed to a room
//!   outside the cast, it ends as a takeover, and the session is left there so
//!   nothing plays out of view.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::time::Instant;

use super::client::LanClient;
use super::protocol::{code, transport_error, Command, Frame, Target};
use super::queue::{CloudQueue, CloudQueues, QueueItem, TrackInfo, API_VERSION, PATH_PREFIX};
use crate::error::SoapResult;
use crate::sonos::gena::SonosEvent;
use crate::sonos::retry::abandoned;
use crate::sonos::routed::LanHold;
use crate::sonos::soap::SoapError;
use crate::sonos::traits::{NextItem, SonosPlayback};
use crate::sonos::types::{PositionInfo, TransportState};
use crate::sonos::utils::build_sonos_stream_uri;
use crate::stream::{
    parse_stream_uri, uri_for_log, AudioCodec, AudioFormat, PcmContinuation, PcmHttpSwitches,
    SegmentLayout, StreamMetadata,
};
use crate::utils::now_millis;

/// The app id our sessions carry.
pub const APP_ID: &str = "com.thaumic.cast";

/// The namespaces a cast uses.
pub(super) const PLAYBACK: &str = "playback:1";
const SESSION: &str = "playbackSession:1";

/// How a status names an item that is not ours.
const FOREIGN_ITEM: &str = "x-sonos-lan-item:";

/// A cast this new is still starting: a status saying it stopped is the
/// speaker between our session and our load (a new session leaves the group
/// idle until the load), not the cast ending.
const START_GRACE: Duration = Duration::from_secs(5);

/// A cast paused this close to its item's declared end has reached it.
const END_TOLERANCE_MS: u64 = 2_000;

/// A status read this recently is reused by the event pump instead of
/// asking again.
pub const STATUS_FRESH_FOR: Duration = Duration::from_millis(1_500);

/// How often a session the speaker refused to leave is left again.
pub const LEAVE_RETRY_EVERY: Duration = Duration::from_secs(15);

/// How long a refused leave is tried again before it is given up.
const LEAVE_RETRY_FOR: Duration = Duration::from_secs(20 * 60);

/// A session ended while the speaker refused to leave it.
#[derive(Debug, Clone)]
pub struct Unleft {
    /// The coordinator it is on.
    pub ip: String,
    /// The session.
    pub session_id: String,
    /// When it was ended.
    pub since: Instant,
    /// When it was last tried.
    pub tried: Instant,
}

/// A resume this soon after a load, with no pause since, is the speaker still
/// starting it, and loading again would only restart it.
const RELOAD_GUARD: Duration = Duration::from_secs(5);

/// How long after a stream is set a Play still means it. The services send
/// the Play right behind it, or decide against one: a later Play then resumes
/// what the speaker has.
const SET_COUNTS_FOR: Duration = Duration::from_secs(5);

/// A stream set on a speaker, for the Play that follows to load: this route
/// has no way to load one without playing it.
pub struct SetStream {
    uri: String,
    codec: AudioCodec,
    audio_format: AudioFormat,
    metadata: Option<StreamMetadata>,
    artwork_url: String,
    at: Instant,
}

/// What `getPlaybackStatus` and `playbackStatus` events carry that a cast
/// needs.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStatus {
    /// `PLAYBACK_STATE_PLAYING`, `…_PAUSED`, `…_IDLE` or `…_BUFFERING`.
    pub playback_state: String,
    /// The position in the item, in ms.
    #[serde(default)]
    pub position_millis: u64,
    /// The item playing.
    #[serde(default)]
    pub item_id: Option<String>,
    /// The item played before it.
    #[serde(default)]
    pub previous_item_id: Option<String>,
}

/// A load the speaker answered.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// When it answered.
    at: Instant,
    /// Whether it was seen playing since. A pause seen before that may be the
    /// one the load ended, still being reported.
    played: bool,
    /// The item a stream URL plays as, by the name the speaker last gave it.
    stream_item: Option<String>,
}

impl Loaded {
    /// A load answered just now.
    fn now() -> Self {
        Self {
            at: Instant::now(),
            played: false,
            stream_item: None,
        }
    }
}

/// How long a room the household moved a cast to may take to be on our item,
/// before the cast there counts as taken over.
const MOVE_GRACE: Duration = Duration::from_secs(3);

/// A room the household moved a playing cast to that is still paused after
/// this long is told to play. It may play on by itself, which a load would
/// only interrupt.
pub(super) const PLAY_AFTER_MOVE: Duration = Duration::from_millis(1_500);

/// How often a cast whose coordinator is leaving is looked for on the room
/// that takes it.
const MOVE_POLL: Duration = Duration::from_millis(100);

/// A cast's move to the room the household promoted, until it has settled.
#[derive(Debug, Clone, Copy)]
struct Moved {
    at: Instant,
    /// Whether the cast was playing, so has to play there too.
    playing: bool,
}

/// A session of ours, and the group it is on.
struct Session {
    id: String,
    group: String,
}

/// One live cast, on the coordinator it plays on.
pub struct Cast {
    /// The stream it plays.
    pub stream_id: String,
    /// The playback session.
    pub session_id: String,
    /// The group the session is on. It keeps its id when its coordinator
    /// leaves it, so this finds the cast when the news of that was lost.
    group: String,
    /// The queue loaded now; empty for a stream URL.
    pub gen: String,
    /// A later queue whose load was never answered: the speaker may be on it.
    pub unanswered: Option<String>,
    /// The stream URL loaded instead of a queue, and the name shown for it.
    pub stream: Option<(String, String)>,
    /// The item loaded, or the last seen playing since.
    pub item: QueueItem,
    /// The segments seen playing since the load.
    pub played: HashSet<u32>,
    /// The queue's base URL.
    pub queue_url: String,
    /// Its last load; none while one is on its way.
    pub loaded: Option<Loaded>,
    /// The last status read, and when.
    pub status: Option<(Instant, TransportState, PositionInfo)>,
    /// The state and track last reported as an event.
    pub reported: Option<(TransportState, String)>,
    /// The player leading the group now, once `ip` has said it is another.
    pub moved_to: Option<String>,
    /// Whether the session may no longer be ours: its socket dropped, or the
    /// speaker said it or its group is gone. Joining it again settles that.
    pub unjoined: bool,
    /// Its move to the coordinator it is on, while that settles.
    moved: Option<Moved>,
    /// Set as its paused group is handed over: the next move leaves it
    /// paused, however long that takes and whatever was last reported.
    stays_paused: bool,
    /// Keeps the household on port 1443; none once its coordinator is lost.
    hold: Option<LanHold>,
}

impl Cast {
    /// A cast of `stream_id` at `item`, not loaded yet, whose queue or stream
    /// URL is still to be set.
    fn new(stream_id: String, session: Session, item: QueueItem) -> Self {
        Self {
            stream_id,
            session_id: session.id,
            group: session.group,
            gen: String::new(),
            unanswered: None,
            stream: None,
            item,
            played: HashSet::new(),
            queue_url: String::new(),
            loaded: None,
            status: None,
            reported: None,
            moved_to: None,
            unjoined: false,
            moved: None,
            stays_paused: false,
            hold: None,
        }
    }

    /// The command that loads it, and its body: its queue at its current
    /// item, or its stream URL.
    fn load_command(&self) -> (&'static str, Value) {
        match &self.stream {
            Some((url, title)) => (
                "loadStreamUrl",
                json!({
                    "streamUrl": url,
                    "playOnCompletion": true,
                    "stationMetadata": { "name": title },
                }),
            ),
            None => (
                "loadCloudQueue",
                json!({
                    "queueBaseUrl": self.queue_url,
                    "itemId": self.item.id,
                    "queueVersion": self.gen,
                    "positionMillis": 0,
                    "playOnCompletion": true,
                }),
            ),
        }
    }

    /// Has it start over on another coordinator, which has its session and is
    /// on its item: whether it is, the next poll settles.
    fn move_on(&mut self) {
        let at = Instant::now();
        // Moved again before the first move settled, it goes by that one.
        let playing = !std::mem::take(&mut self.stays_paused)
            && self.moved.map_or_else(
                || {
                    let last = self.reported.as_ref().map(|(state, _)| *state);
                    !matches!(last, Some(TransportState::Paused | TransportState::Stopped))
                },
                |moved| moved.playing,
            );
        self.moved = Some(Moved { at, playing });
        let stream_item = self.loaded.take().and_then(|load| load.stream_item);
        self.loaded = Some(Loaded {
            at,
            played: true,
            stream_item,
        });
        self.unjoined = true;
        self.moved_to = None;
        self.status = None;
        self.reported = None;
    }

    /// Whether this is the cast of queue `gen` in session `session_id`.
    fn is(&self, session_id: &str, gen: &str) -> bool {
        self.session_id == session_id && self.gen == gen
    }

    /// The queues the speaker may be on.
    fn gens(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.gen).chain(&self.unanswered)
    }

    /// Forgets the name the speaker gave its stream URL: it may have loaded
    /// that again, under a new one.
    fn forget_stream_item(&mut self) {
        if let Some(load) = &mut self.loaded {
            load.stream_item = None;
        }
    }

    /// Whether it was loaded less than `within` ago, or is being loaded.
    fn loading(&self, within: Duration) -> bool {
        self.loaded_at().map_or(true, |at| at.elapsed() < within)
    }

    /// When the speaker answered its last load; none while one is on its way.
    fn loaded_at(&self) -> Option<Instant> {
        self.loaded.as_ref().map(|load| load.at)
    }

    /// Whether it was last seen paused, having played since its load.
    fn paused(&self) -> bool {
        self.loaded.as_ref().is_some_and(|load| load.played)
            && matches!(self.status, Some((_, TransportState::Paused, _)))
    }

    /// Whether the item `id` a group in `state` is on is this cast's stream
    /// URL. Sonos plays that as radio, and names no item (`id` is empty) while
    /// it is paused, which reads as stopped (Play:1, 2026-12-23): only our
    /// session tells then.
    fn streams(&self, id: &str, state: TransportState) -> bool {
        if id.is_empty() {
            return self.stream.is_some() && !self.unjoined && state == TransportState::Stopped;
        }
        let known = self.loaded.as_ref().and_then(|l| l.stream_item.as_deref());
        self.stream.is_some()
            && match known {
                _ if !self.unjoined => true,
                Some(known) => known == id,
                // One lost with its speaker may be back with another app's.
                None => self.hold.is_some() && state != TransportState::Stopped,
            }
    }
}

/// Whether the speaker may have acted on a load that failed with `e`: it was
/// sent, and no answer came.
fn may_have_loaded(e: &SoapError) -> bool {
    matches!(e, SoapError::Lan { code: c, .. } if c == code::LOAD_TIMEOUT || c == code::SOCKET_CLOSED)
}

/// The state and track URI a status means for the services, given the
/// segments seen playing since the load.
fn read_status(
    queues: &CloudQueues,
    status: &PlaybackStatus,
    played: &HashSet<u32>,
) -> (TransportState, String) {
    let ours = |id: &Option<String>| {
        id.as_deref()
            .filter(|id| !id.is_empty())
            .and_then(|id| queues.item(id))
    };
    let item = ours(&status.item_id);
    // A segment after the first that the speaker moved onto and never
    // played: it could not fetch it.
    let stuck = item
        .as_ref()
        .filter(|(item, first)| item.segment != *first && !played.contains(&item.segment));
    let state = match status.playback_state.as_str() {
        "PLAYBACK_STATE_PLAYING" => TransportState::Playing,
        "PLAYBACK_STATE_BUFFERING" => TransportState::Transitioning,
        "PLAYBACK_STATE_IDLE" => TransportState::Stopped,
        "PLAYBACK_STATE_PAUSED" if stuck.is_some() => TransportState::Stopped,
        "PLAYBACK_STATE_PAUSED" => {
            let at_end = item
                .as_ref()
                .and_then(|(i, _)| i.duration_ms)
                .is_some_and(|ms| status.position_millis + END_TOLERANCE_MS >= ms);
            if at_end {
                TransportState::Stopped
            } else {
                TransportState::Paused
            }
        }
        _ => TransportState::Transitioning,
    };
    let track = match (&item, state) {
        (Some((item, _)), TransportState::Stopped) if stuck.is_some() => {
            let before = CloudQueues::item_id(
                item.id.rsplit_once('-').map_or("", |(g, _)| g),
                item.segment - 1,
            );
            queues
                .item(&before)
                .map(|(i, _)| i.media_url)
                .unwrap_or_default()
        }
        (Some((item, _)), _) => item.media_url.clone(),
        (None, TransportState::Stopped) => ours(&status.previous_item_id)
            .map(|(i, _)| i.media_url)
            .unwrap_or_default(),
        (None, _) => status
            .item_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(|id| format!("{FOREIGN_ITEM}{id}"))
            .unwrap_or_default(),
    };
    (state, track)
}

/// The refusal of a FLAC cast.
fn flac_refused() -> SoapError {
    transport_error(
        code::FLAC_NEEDS_UPNP,
        "FLAC never plays when cast over port 1443",
    )
}

/// Whether a cast lists the next segment behind each one: when the services
/// move a speaker on with a queued next item.
fn continues() -> bool {
    matches!(
        PcmHttpSwitches::from_env().settings.continuation,
        PcmContinuation::Auto | PcmContinuation::Next
    )
}

/// The stream's base URL (`…/stream/{id}/live`) from the URL of any of its
/// segments, as the services pass it (`…/live` or `…/live/{n}`).
fn stream_base(uri: &str) -> &str {
    match uri.rsplit_once('/') {
        Some((head, tail)) if head.ends_with("/live") && tail.parse::<u32>().is_ok() => head,
        _ => uri,
    }
}

/// How a PCM cast of `format` is cut into segments, as served now.
fn segment_layout(format: &AudioFormat, low_delay: bool) -> Option<SegmentLayout> {
    let settings = PcmHttpSwitches::from_env().settings;
    settings
        .segments
        .then(|| SegmentLayout::of_cast(format, settings.segment_bytes, low_delay))
}

impl LanClient {
    /// Sends `command` for session `session_id`, on `ip`'s socket.
    async fn on_session(
        &self,
        ip: &str,
        session_id: &str,
        command: &'static str,
        body: Value,
    ) -> SoapResult<Value> {
        let household_id = self.household()?;
        let cmd =
            Command::new(SESSION, command, Target::Session(session_id.to_string())).with_body(body);
        Ok(self.hub().call(ip, &household_id, &cmd).await?.frame.body)
    }

    /// Follows the playback of the group and the errors of the session of the
    /// cast on `ip`, on its socket. A failure is logged: the poll still sees the
    /// state.
    async fn follow(&self, ip: &str, session_id: &str) {
        let subscribed = self.on_cast_group(ip, PLAYBACK, "subscribe", json!({}));
        match subscribed.await {
            // Dropped again once the cast is over (`ensure_subscriptions`).
            Ok(_) => self.playback_followed(ip),
            Err(e) => log::warn!("[Lan] {ip}: playback subscribe: {e}"),
        }
        if let Err(e) = self
            .on_session(ip, session_id, "subscribe", json!({}))
            .await
        {
            log::warn!("[Lan] {ip}: session subscribe: {e}");
        }
    }

    /// The group the cast on `ip` is on.
    pub(super) fn cast_group(&self, ip: &str) -> Option<String> {
        self.casts.lock().get(ip).map(|cast| cast.group.clone())
    }

    /// Where the group of the cast on `ip` went, once `ip` has said so.
    fn moved_to(&self, ip: &str) -> Option<String> {
        self.casts.lock().get(ip)?.moved_to.clone()
    }

    /// Sends a command in `namespace` for the group of the cast on `ip`, or for
    /// the group `ip` leads if it has no cast, and returns the reply's body.
    ///
    /// Refused, the cast learns from `ip` what became of its group, for a poll
    /// to act on: another room leads it ([`Cast::moved_to`]), which
    /// need not be in reach; or it is gone, and the cast goes by the group `ip`
    /// leads now, its session in doubt.
    async fn on_cast_group(
        &self,
        ip: &str,
        namespace: &'static str,
        command: &'static str,
        body: Value,
    ) -> SoapResult<Value> {
        let Some(group) = self.cast_group(ip) else {
            return self.on_group(ip, namespace, command, body).await;
        };
        let household_id = self.household()?;
        let cmd = Command::new(namespace, command, Target::Group(group.clone())).with_body(body);
        let frame = self.hub().call_once(ip, &household_id, &cmd).await?.frame;
        let mut moved_to = self.hub().moved_from(ip, &frame);
        let refused = match frame.into_result() {
            Ok(frame) => return Ok(frame.body),
            Err(e) => e,
        };
        let mut led = None;
        if moved_to.is_none() {
            let Ok(groups) = self.read_groups(ip, &household_id).await else {
                return Err(refused);
            };
            match groups.groups.iter().find(|g| g.id == group) {
                Some(g) => {
                    let leader = groups.ip_of(&g.coordinator_id).filter(|at| *at != ip);
                    moved_to = leader.map(str::to_string);
                }
                None => led = self.led_by(&groups, ip),
            }
        }
        // One the household has just moved the cast to can be behind on that.
        let settled = |c: &&mut Cast| c.moved.map_or(true, |m| m.at.elapsed() >= MOVE_GRACE);
        let mut casts = self.casts.lock();
        let cast = casts.get_mut(ip).filter(|c| c.group == group);
        if let Some(cast) = cast.filter(settled) {
            cast.moved_to = moved_to;
            if let Some(led) = led {
                log::info!("[Lan] {ip}: the cast's group {group} is gone; it leads {led}");
                cast.group = led;
                cast.unjoined = true;
            }
        }
        Err(refused)
    }

    /// Plays the cast on `ip` again, the way to resume on this route: loads its
    /// queue at its current item, or its stream URL, into its session. One
    /// being loaded, or loaded less than [`RELOAD_GUARD`] ago and not paused
    /// since, is left.
    async fn resume(&self, ip: &str) -> SoapResult<()> {
        // Moved to this room while playing, it may be about to play on by
        // itself; `settle_move` sees to it if it does not.
        self.load_again(ip, |c| {
            let moving = c
                .moved
                .is_some_and(|m| m.playing && m.at.elapsed() < MOVE_GRACE);
            let load = !moving && (!c.loading(RELOAD_GUARD) || c.paused());
            if load {
                c.moved = None;
            }
            load
        })
        .await
    }

    /// Loads the cast on `ip` again, if `wanted` says so of it.
    async fn load_again(&self, ip: &str, wanted: impl FnOnce(&mut Cast) -> bool) -> SoapResult<()> {
        let (session_id, gen, (command, body), before) = {
            let mut casts = self.casts.lock();
            let Some(c) = casts.get_mut(ip) else {
                return Err(transport_error(
                    code::UNSUPPORTED,
                    format!("no cast on {ip} to resume"),
                ));
            };
            if !wanted(c) {
                return Ok(());
            }
            (
                c.session_id.clone(),
                c.gen.clone(),
                c.load_command(),
                c.loaded.take(),
            )
        };
        let result = self.send_load(ip, &session_id, command, body).await;
        let mut casts = self.casts.lock();
        if let Some(cast) = casts.get_mut(ip).filter(|c| c.is(&session_id, &gen)) {
            cast.loaded = match &result {
                Ok(()) => {
                    // Read before the load, it would be reported again.
                    cast.status = None;
                    Some(Loaded::now())
                }
                Err(_) => before,
            };
            if result.as_ref().is_err_and(may_have_loaded) {
                cast.forget_stream_item();
            }
        }
        result
    }

    /// Sends the load `command` to session `session_id`.
    async fn send_load(
        &self,
        ip: &str,
        session_id: &str,
        command: &'static str,
        body: Value,
    ) -> SoapResult<()> {
        match self.on_session(ip, session_id, command, body).await {
            Ok(_) => Ok(()),
            Err(SoapError::Lan { code: c, message }) if c == code::TIMEOUT => {
                Err(transport_error(code::LOAD_TIMEOUT, message))
            }
            Err(e) => {
                if matches!(&e, SoapError::Lan { code: c, .. } if c == code::NO_SUCH_OBJECT) {
                    self.doubt_session(ip);
                }
                Err(e)
            }
        }
    }

    /// The session of the cast on `ip`, or a new one on its group for
    /// `stream_id`, and whether it is new.
    ///
    /// A creation left unanswered is sent once more: the hub has given that
    /// socket up, which may have died unnoticed, and opens another. Nothing
    /// plays yet, and a session the first one did create is only replaced.
    async fn session_for(&self, ip: &str, stream_id: &str) -> SoapResult<(Session, bool)> {
        let existing = self.casts.lock().get(ip).map(|c| Session {
            id: c.session_id.clone(),
            group: c.group.clone(),
        });
        if let Some(session) = existing {
            return Ok((session, false));
        }
        let create = || {
            let body = json!({ "appId": APP_ID, "appContext": stream_id });
            self.on_led_group(ip, SESSION, "createSession", body)
        };
        let (body, group) = match create().await {
            Err(e) if e.is_transient() && !abandoned() => {
                log::info!("[Lan] {ip}: creating the session again: {e}");
                create().await?
            }
            created => created?,
        };
        let id = body["sessionId"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| transport_error(code::BAD_REPLY, "createSession named no session"))?;
        Ok((Session { id, group }, true))
    }

    /// Ends the queues of `cast`: they list nothing from now on.
    fn end_queues(&self, cast: &Cast) {
        for gen in cast.gens() {
            self.queues.end(gen);
        }
    }

    /// Drops the queues of `cast`.
    fn drop_queues(&self, cast: &Cast) {
        for gen in cast.gens() {
            self.queues.remove(gen);
        }
    }

    /// Records the cast on `ip` before it is loaded, so the session's own
    /// events are known as ours from the start.
    ///
    /// Returns the cast it replaces, to put back if the load fails.
    fn record_cast(&self, ip: &str, mut cast: Cast) -> Option<Cast> {
        cast.hold = Some(self.route.hold());
        if let Some(lost) = self.lost.lock().remove(ip) {
            self.drop_queues(&lost);
        }
        let mut casts = self.casts.lock();
        if let Some(replaced) = casts.get(ip) {
            cast.reported = replaced.reported.clone();
            cast.unjoined = replaced.unjoined;
        }
        casts.insert(ip.to_string(), cast)
    }

    /// Undoes [`Self::record_cast`] after a load of queue `gen` failed with
    /// `e`: the cast it replaced plays on, so its record comes back; a new
    /// session is left. If the cast ended meanwhile (it was taken over or
    /// stopped), the one it replaced, in the same session, ended with it.
    ///
    /// The queue is dropped, unless the speaker may be on it all the same.
    async fn unrecord_cast(
        &self,
        ip: &str,
        session_id: &str,
        gen: &str,
        previous: Option<Cast>,
        e: &SoapError,
    ) {
        {
            let mut casts = self.casts.lock();
            let Some(failed) = casts.get(ip).filter(|c| c.is(session_id, gen)) else {
                if let Some(previous) = previous {
                    self.drop_queues(&previous);
                }
                self.queues.remove(gen);
                return;
            };
            if let Some(mut previous) = previous {
                previous.unjoined = failed.unjoined;
                // One that was itself being loaded counts as loaded by now.
                previous.loaded.get_or_insert_with(Loaded::now);
                if may_have_loaded(e) {
                    previous.forget_stream_item();
                    if let Some(older) = previous.unanswered.replace(gen.to_string()) {
                        self.queues.remove(&older);
                    }
                } else {
                    self.queues.remove(gen);
                }
                casts.insert(ip.to_string(), previous);
                return;
            }
            casts.remove(ip);
        }
        self.queues.remove(gen);
        let _ = self
            .on_session(ip, session_id, "leaveSession", json!({}))
            .await;
    }

    /// Loads `cast` on `ip`, in place of the one there. `created` says its
    /// session is new, and so not followed yet.
    async fn start_cast(&self, ip: &str, created: bool, cast: Cast) -> SoapResult<()> {
        let (stream_id, segment) = (cast.stream_id.clone(), cast.item.segment);
        let (session_id, gen) = (cast.session_id.clone(), cast.gen.clone());
        let (command, body) = cast.load_command();
        let previous = self.record_cast(ip, cast);
        if created {
            self.follow(ip, &session_id).await;
        }
        if let Err(e) = self.send_load(ip, &session_id, command, body).await {
            log::warn!("[Lan] {ip}: {command} of {stream_id} segment {segment}: {e}");
            self.unrecord_cast(ip, &session_id, &gen, previous, &e)
                .await;
            return Err(e);
        }
        let mut casts = self.casts.lock();
        if let Some(cast) = casts.get_mut(ip).filter(|c| c.is(&session_id, &gen)) {
            cast.loaded = Some(Loaded::now());
        }
        drop(casts);
        if let Some(previous) = previous {
            self.drop_queues(&previous);
        }
        log::info!("[Lan] {ip}: casting {stream_id} segment {segment} by {command}");
        Ok(())
    }

    /// Casts an MP3 or AAC stream on `ip` with `loadStreamUrl`.
    async fn cast_stream(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        metadata: Option<&StreamMetadata>,
    ) -> SoapResult<()> {
        let media_url = build_sonos_stream_uri(uri, codec);
        let parsed = parse_stream_uri(&media_url)
            .ok_or_else(|| transport_error(code::BAD_REPLY, format!("not a stream URL: {uri}")))?;
        let stream_id = parsed.stream_id.to_string();
        let title = metadata
            .and_then(|m| m.title.clone())
            .unwrap_or_else(|| "Thaumic".into());
        let (session, created) = self.session_for(ip, &stream_id).await?;
        let item = QueueItem {
            id: String::new(),
            segment: 0,
            media_url,
            duration_ms: None,
            track: TrackInfo {
                content_type: codec.mime_type().into(),
                title: title.clone(),
                artist: metadata.and_then(|m| m.artist.clone()),
                image_url: None,
            },
        };
        let mut cast = Cast::new(stream_id, session, item);
        cast.stream = Some((uri.to_string(), title));
        self.start_cast(ip, created, cast).await
    }

    /// Starts `uri` on the coordinator at `ip`: a session on its group if it
    /// has none of ours, then a fresh queue holding the segment `uri` names.
    async fn cast(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()> {
        match codec {
            AudioCodec::Pcm => {}
            AudioCodec::Aac | AudioCodec::Mp3 => {
                return self.cast_stream(ip, uri, codec, metadata).await;
            }
            AudioCodec::Flac => return Err(flac_refused()),
        }
        let media_url = build_sonos_stream_uri(uri, codec);
        let parsed = parse_stream_uri(&media_url)
            .ok_or_else(|| transport_error(code::BAD_REPLY, format!("not a stream URL: {uri}")))?;
        let segment = parsed
            .resource
            .pcm_segment()
            .ok_or_else(|| transport_error(code::BAD_REPLY, format!("not a PCM segment: {uri}")))?;
        let stream_id = parsed.stream_id.to_string();
        // The stream's own answer, as what serves it goes by: the length
        // declared for a segment has to be the one it is served with.
        let low_delay = self.streams.is_low_delay(&stream_id);
        let gen = self.queues.next_gen();
        let queue_url = format!(
            "http://{}{PATH_PREFIX}/{stream_id}/{gen}/{API_VERSION}/",
            parsed.authority
        );
        let queue = CloudQueue {
            stream_id: stream_id.clone(),
            gen: gen.clone(),
            stream_url: build_sonos_stream_uri(stream_base(uri), codec)
                .trim_end_matches(".wav")
                .to_string(),
            first: segment,
            continues: continues(),
            layout: segment_layout(audio_format, low_delay),
            track: TrackInfo {
                content_type: "audio/wav".into(),
                title: metadata
                    .and_then(|m| m.title.clone())
                    .unwrap_or_else(|| "Thaumic".into()),
                artist: metadata.and_then(|m| m.artist.clone()),
                image_url: (!artwork_url.is_empty()).then(|| artwork_url.to_string()),
            },
            ended: false,
        };
        let item = queue
            .item(segment)
            .expect("a queue holds the segment it is loaded at");
        debug_assert_eq!(item.media_url, media_url);
        self.queues.insert(queue);

        let (session, created) = match self.session_for(ip, &stream_id).await {
            Ok(session) => session,
            Err(e) => {
                self.queues.remove(&gen);
                return Err(e);
            }
        };
        let mut cast = Cast::new(stream_id, session, item);
        cast.gen = gen;
        cast.queue_url = queue_url;
        self.start_cast(ip, created, cast).await
    }

    /// Ends the cast on `ip`, if there is one: the queue lists nothing from
    /// now on, then the group is paused and the session left. Refusals are
    /// logged; the cast is forgotten either way. One lost with its speaker
    /// ([`SonosPlayback::forget`]) is ended the same way once that is back.
    ///
    /// The group paused is the one `ip` leads now, not the cast's: if `ip` has
    /// left that, another cast of ours may be playing there.
    pub(super) async fn end_cast(&self, ip: &str) {
        let live = self.casts.lock().remove(ip);
        let Some(cast) = live.or_else(|| self.lost.lock().remove(ip)) else {
            return;
        };
        self.end_queues(&cast);
        // A group last seen playing something else was taken over and the
        // eviction is still on its way: pausing it could pause the TV.
        let foreign = cast
            .status
            .as_ref()
            .is_some_and(|(_, _, position)| position.track_uri.starts_with(FOREIGN_ITEM));
        if foreign {
            log::info!("[Lan] {ip}: playing something else at stop; not paused");
        } else if let Err(e) = self.on_group(ip, PLAYBACK, "pause", json!({})).await {
            log::warn!("[Lan] {ip}: pause at stop: {e}");
        }
        if let Err(e) = self
            .on_session(ip, &cast.session_id, "leaveSession", json!({}))
            .await
        {
            log::warn!("[Lan] {ip}: leaveSession at stop: {e}");
            if matches!(e, SoapError::UpnpDisabled) {
                let now = Instant::now();
                self.unleft.lock().push(Unleft {
                    ip: ip.to_string(),
                    session_id: cast.session_id.clone(),
                    since: now,
                    tried: now,
                });
            }
        }
        self.drop_queues(&cast);
        log::info!("[Lan] {ip}: cast of {} ended", cast.stream_id);
    }

    /// Leaves again each session the speaker refused to leave at its stop,
    /// once every [`LEAVE_RETRY_EVERY`], until it lets go or
    /// [`LEAVE_RETRY_FOR`] has passed.
    pub async fn retry_leaves(&self) {
        let due: Vec<Unleft> = {
            let mut unleft = self.unleft.lock();
            unleft.retain(|u| u.since.elapsed() < LEAVE_RETRY_FOR);
            unleft
                .iter_mut()
                .filter(|u| u.tried.elapsed() >= LEAVE_RETRY_EVERY)
                .map(|u| {
                    u.tried = Instant::now();
                    u.clone()
                })
                .collect()
        };
        for u in due {
            let done = match self
                .on_session(&u.ip, &u.session_id, "leaveSession", json!({}))
                .await
            {
                Ok(_) => {
                    log::info!("[Lan] {}: session left at last", u.ip);
                    true
                }
                Err(SoapError::Lan { code: c, .. }) if c == code::NO_SUCH_OBJECT => {
                    log::info!("[Lan] {}: session is gone", u.ip);
                    true
                }
                Err(_) => false,
            };
            if done {
                self.unleft.lock().retain(|x| x.session_id != u.session_id);
            }
        }
    }

    /// Reads the playback of the cast's group (see [`Self::on_cast_group`]), as
    /// the services see it, and whether the item it is on is our cast's.
    async fn status(&self, ip: &str) -> SoapResult<(TransportState, PositionInfo, bool)> {
        let body = self
            .on_cast_group(ip, PLAYBACK, "getPlaybackStatus", json!({}))
            .await?;
        let status = PlaybackStatus::deserialize(&body)
            .map_err(|e| transport_error(code::BAD_REPLY, format!("playback status: {e}")))?;
        let played = self
            .casts
            .lock()
            .get(ip)
            .map(|c| c.played.clone())
            .unwrap_or_default();
        let (state, mut track_uri) = read_status(&self.queues, &status, &played);
        let item_id = status.item_id.as_deref().unwrap_or_default();
        let stream_url = |casts: &Mutex<HashMap<String, Cast>>| {
            let casts = casts.lock();
            let cast = casts.get(ip).filter(|c| c.streams(item_id, state))?;
            Some(cast.item.media_url.clone())
        };
        let stream = stream_url(&self.casts).or_else(|| stream_url(&self.lost));
        let ours = stream.is_some() || self.queues.item(item_id).is_some();
        if let Some(url) = stream {
            track_uri = url;
        }
        let position = PositionInfo {
            track_uri,
            rel_time_ms: status.position_millis / 1000 * 1000,
        };
        if let Some(cast) = self.casts.lock().get_mut(ip) {
            cast.status = Some((Instant::now(), state, position.clone()));
            // While in doubt it may still be on the item before the last load.
            let streams = !cast.unjoined && cast.streams(item_id, state);
            if let Some(load) = &mut cast.loaded {
                load.played |= state == TransportState::Playing;
                if streams && state != TransportState::Stopped {
                    load.stream_item = Some(item_id.to_string());
                }
            }
            let playing = CloudQueues::segment_of(&cast.gen, item_id)
                .filter(|_| state == TransportState::Playing);
            if let Some(segment) = playing {
                cast.played.insert(segment);
                if let Some(item) = self.queues.get(&cast.gen).and_then(|q| q.item(segment)) {
                    cast.item = item;
                }
            }
        }
        Ok((state, position, ours))
    }

    /// The coordinators with a live cast.
    #[must_use]
    pub fn live_casts(&self) -> Vec<String> {
        self.casts.lock().keys().cloned().collect()
    }

    /// Whether a cast is live on `ip`.
    #[must_use]
    pub fn has_cast(&self, ip: &str) -> bool {
        self.casts.lock().contains_key(ip)
    }

    /// Notes that the session of the cast on `ip` may no longer be ours (see
    /// [`Cast::unjoined`]), which the next poll settles.
    pub(super) fn doubt_session(&self, ip: &str) {
        if let Some(cast) = self.casts.lock().get_mut(ip) {
            cast.unjoined = true;
        }
    }

    /// Forgets the last status read on `ip`, so the next poll asks.
    pub fn status_stale(&self, ip: &str) {
        if let Some(cast) = self.casts.lock().get_mut(ip) {
            cast.status = None;
        }
    }

    /// The event for the cast on `ip`'s state, if it changed since the last
    /// one: from a status read within [`STATUS_FRESH_FOR`], or a fresh one. A
    /// cast whose session is in doubt is joined again, or found taken over.
    pub async fn poll(&self, ip: &str) -> Option<SonosEvent> {
        if let Some(to) = self.moved_to(ip) {
            return self.coordinator_moved(ip, &to).await;
        }
        let (unjoined, loaded_at, fresh) = {
            let casts = self.casts.lock();
            let cast = casts.get(ip)?;
            let fresh = cast
                .status
                .as_ref()
                .filter(|(at, ..)| !cast.unjoined && at.elapsed() < STATUS_FRESH_FOR)
                .map(|(_, state, position)| (*state, position.track_uri.clone(), true));
            (cast.unjoined, cast.loaded_at(), fresh)
        };
        let (state, mut track, ours) = match fresh {
            Some(read) => read,
            None => match self.status(ip).await {
                Ok((state, position, ours)) => (state, position.track_uri, ours),
                Err(e) => {
                    log::debug!("[Lan] {ip}: status poll: {e}");
                    let to = self.moved_to(ip)?;
                    return self.coordinator_moved(ip, &to).await;
                }
            },
        };
        // While a load is on its way the group may be on nothing yet.
        if let Some(loaded_at) = loaded_at.filter(|_| unjoined) {
            if ours {
                if let Err(e) = self.rejoin(ip, loaded_at, false).await {
                    log::debug!("[Lan] {ip}: joining the cast again: {e}");
                }
            } else {
                match self.rejoin_paused_stream(ip, loaded_at, state).await {
                    Ok(Some(url)) => track = url,
                    Err(e) if e.unreachable() || self.moved_to(ip).is_some() => return None,
                    Ok(None) | Err(_) => {
                        let moved = self.casts.lock().get(ip).and_then(|c| c.moved);
                        if moved.is_some_and(|m| m.at.elapsed() < MOVE_GRACE) {
                            return None;
                        }
                        return self.found_taken_over(ip, loaded_at, &track);
                    }
                }
            }
        }
        if !self.settle_move(ip, state).await {
            return None;
        }
        let mut casts = self.casts.lock();
        let cast = casts.get_mut(ip)?;
        let now = (state, track.clone());
        if cast.reported.as_ref() == Some(&now) {
            return None;
        }
        if state == TransportState::Stopped && cast.loading(START_GRACE) {
            return None;
        }
        cast.reported = Some(now);
        Some(SonosEvent::TransportState {
            speaker_ip: ip.to_string(),
            state,
            current_uri: (!track.is_empty()).then_some(track),
            next_uri: None,
            timestamp: now_millis(),
        })
    }

    /// Settles the move of the cast on `ip`, whose room reads as `state` now:
    /// one that was playing and was left paused is told to play. Returns
    /// whether `state` is the cast's own, not one the move is passing through.
    async fn settle_move(&self, ip: &str, state: TransportState) -> bool {
        {
            let mut casts = self.casts.lock();
            let Some(cast) = casts.get_mut(ip) else {
                return true;
            };
            let Some(moved) = cast.moved else {
                return true;
            };
            // Stopped: one that Sonos plays as radio, which has no pause, or one
            // that ran out of audio before the move.
            let left_paused = matches!(state, TransportState::Paused | TransportState::Stopped);
            if !left_paused || !moved.playing {
                if state == TransportState::Playing || moved.at.elapsed() >= MOVE_GRACE {
                    cast.moved = None;
                }
                return true;
            }
            if moved.at.elapsed() < PLAY_AFTER_MOVE {
                return false;
            }
            if cast.unjoined {
                // Its session still cannot be joined: it is shown paused, and
                // can be told to play from there.
                let given_up = moved.at.elapsed() >= MOVE_GRACE;
                if given_up {
                    log::warn!("[Lan] {ip}: left paused by the move, and not joined");
                    cast.moved = None;
                }
                return given_up;
            }
        }
        log::info!("[Lan] {ip}: left paused by the move; playing the cast again");
        // Once: whoever takes the move plays it. Its status may be gone by now,
        // as joining the session has the speaker push it.
        if let Err(e) = self.load_again(ip, |c| c.moved.take().is_some()).await {
            log::warn!("[Lan] {ip}: playing after the move: {e}");
        }
        false
    }

    /// The household moved the group casting on `ip`, and our session with it,
    /// to the player at `to`: `ip` was taken out of its group, or another
    /// room leads it now. When `to` is a room of the cast, the cast goes on
    /// there, and the services are told `ip` follows it, as UPnP would say of
    /// a swap; the grouping tells them whether it does or has left. Any other
    /// room ends it (see [`Self::end_moved`]).
    pub async fn coordinator_moved(&self, ip: &str, to: &str) -> Option<SonosEvent> {
        if to == ip {
            return None;
        }
        let in_cast = self.sync_rooms.get();
        let player = self
            .hub()
            .player_at(to)
            .filter(|_| in_cast.is_some_and(|rooms| rooms.is_in_sync_session(to)))
            // One that leads another cast of ours keeps that one.
            .filter(|_| !self.has_cast(to));
        let Some(player) = player else {
            return self.end_moved(ip, to).await;
        };
        let media_url = {
            let mut casts = self.casts.lock();
            let mut cast = casts.remove(ip)?;
            log::info!(
                "[Lan] {ip}: the household moved the group casting {} to {to}; it goes on there",
                cast.stream_id
            );
            cast.move_on();
            let media_url = cast.item.media_url.clone();
            casts.insert(to.to_string(), cast);
            media_url
        };
        Some(SonosEvent::SourceChanged {
            speaker_ip: ip.to_string(),
            current_uri: format!("x-rincon:{player}"),
            expected_uri: Some(media_url),
            timestamp: now_millis(),
        })
    }

    /// Ends the cast on `ip`, whose group went to the player at `to`, not a
    /// room of the cast. The services are told the cast was taken over, and
    /// the session is left on `to` (a command sent to `ip` for the group
    /// follows it there).
    async fn end_moved(&self, ip: &str, to: &str) -> Option<SonosEvent> {
        let cast = self.casts.lock().remove(ip)?;
        self.end_queues(&cast);
        log::warn!(
            "[Lan] {ip}: the household moved the group casting {} to {to}; ending it there",
            cast.stream_id
        );
        if let Err(e) = self
            .on_session(to, &cast.session_id, "leaveSession", json!({}))
            .await
        {
            log::warn!("[Lan] {to}: leaveSession after the move: {e}");
        }
        self.drop_queues(&cast);
        Some(SonosEvent::SourceChanged {
            speaker_ip: ip.to_string(),
            current_uri: format!("x-sonos-lan-moved:{to}"),
            expected_uri: Some(cast.item.media_url),
            timestamp: now_millis(),
        })
    }

    /// What a `sessionError` from `ip` means: when it evicts a live session
    /// of ours, the cast was taken over, and the services are told so.
    pub fn session_error(&self, ip: &str, frame: &Frame) -> Option<SonosEvent> {
        let reason = frame.reason().unwrap_or_default().to_string();
        if frame.error_code() != Some(code::SESSION_EVICTED) {
            log::warn!(
                "[Lan] {ip}: session error {:?}: {reason}",
                frame.error_code()
            );
            return None;
        }
        let session_id = frame.session_id()?;
        let (at, cast) = {
            let mut casts = self.casts.lock();
            let at = casts
                .iter()
                .find(|(_, c)| c.session_id == session_id)
                .map(|(at, _)| at.clone())?;
            let cast = casts.remove(&at)?;
            (at, cast)
        };
        Some(self.taken_over(at, cast, &reason))
    }

    /// The event for `cast` on `ip`, no longer recorded, having been taken
    /// over: its session ended for `reason`.
    fn taken_over(&self, ip: String, cast: Cast, reason: &str) -> SonosEvent {
        self.drop_queues(&cast);
        log::warn!(
            "[Lan] {ip}: cast of {} taken over (session evicted: {reason})",
            cast.stream_id
        );
        SonosEvent::SourceChanged {
            speaker_ip: ip,
            current_uri: format!("x-sonos-lan-evicted:{reason}"),
            expected_uri: Some(cast.item.media_url),
            timestamp: now_millis(),
        }
    }

    /// Ends the cast on `ip`, unless it was loaded again since `loaded_at`:
    /// its session was in doubt, and the speaker is on `track`, not on our
    /// item. It ended or was taken over with nobody telling us.
    fn found_taken_over(&self, ip: &str, loaded_at: Instant, track: &str) -> Option<SonosEvent> {
        let cast = {
            let mut casts = self.casts.lock();
            casts.get(ip).filter(|c| c.loaded_at() == Some(loaded_at))?;
            casts.remove(ip)?
        };
        log::warn!(
            "[Lan] {ip}: found on \"{}\" instead of our item",
            uri_for_log(track)
        );
        Some(self.taken_over(ip.to_string(), cast, "session gone"))
    }

    /// Joins the cast on `ip` again if it is a stream URL whose session is
    /// still there: in `state` stopped, the speaker names no item to know it by
    /// (see [`Cast::streams`]). Returns the stream's URL, or `None` if it is
    /// no such cast.
    async fn rejoin_paused_stream(
        &self,
        ip: &str,
        loaded_at: Instant,
        state: TransportState,
    ) -> SoapResult<Option<String>> {
        let cast = self
            .casts
            .lock()
            .get(ip)
            .filter(|c| c.stream.is_some() && state == TransportState::Stopped)
            .map(|c| (c.item.media_url.clone(), c.session_id.clone()));
        let Some((url, session_id)) = cast else {
            return Ok(None);
        };
        // Asked for by its id first: a join may open a session where ours is
        // gone, over another app's.
        let found = self
            .on_session(ip, &session_id, "subscribe", json!({}))
            .await;
        match found {
            Err(SoapError::Lan { code: c, .. }) if c == code::NO_SUCH_OBJECT => return Ok(None),
            Err(e) if e.unreachable() => return Err(e),
            _ => {}
        }
        let joined = self.rejoin(ip, loaded_at, true).await?;
        Ok(joined.then_some(url))
    }

    /// Joins the session of the cast on `ip` again, whose speaker is still on
    /// our item, and follows it on the socket open now. With `only_ours`, only
    /// the session the cast had will do. Returns whether it has joined.
    /// Does nothing if the cast was loaded again since `loaded_at`: the next
    /// poll looks afresh.
    async fn rejoin(&self, ip: &str, loaded_at: Instant, only_ours: bool) -> SoapResult<bool> {
        let same = |c: &&mut Cast| c.loaded_at() == Some(loaded_at);
        let Some(stream_id) = self
            .casts
            .lock()
            .get_mut(ip)
            .filter(same)
            .map(|c| c.stream_id.clone())
        else {
            return Ok(false);
        };
        let body = json!({ "appId": APP_ID, "appContext": stream_id });
        let body = self.on_cast_group(ip, SESSION, "joinSession", body).await?;
        let joined = body["sessionId"].as_str().unwrap_or_default().to_string();
        {
            let mut casts = self.casts.lock();
            let Some(cast) = casts.get_mut(ip).filter(same).filter(|c| c.unjoined) else {
                return Ok(casts.get_mut(ip).filter(same).is_some());
            };
            if joined != cast.session_id {
                if only_ours {
                    return Ok(false);
                }
                log::info!("[Lan] {ip}: joined another session than ours; following it");
            }
            cast.session_id.clone_from(&joined);
            cast.unjoined = false;
        }
        self.follow(ip, &joined).await;
        log::info!("[Lan] {ip}: cast of {stream_id} joined again");
        Ok(true)
    }
}

#[async_trait]
impl SonosPlayback for LanClient {
    async fn play_uri(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()> {
        self.set.lock().remove(ip);
        self.cast(ip, uri, codec, audio_format, metadata, artwork_url)
            .await
    }

    async fn set_uri(
        &self,
        ip: &str,
        uri: &str,
        codec: AudioCodec,
        audio_format: &AudioFormat,
        metadata: Option<&StreamMetadata>,
        artwork_url: &str,
    ) -> SoapResult<()> {
        if codec == AudioCodec::Flac {
            return Err(flac_refused());
        }
        let set = SetStream {
            uri: uri.to_string(),
            codec,
            audio_format: *audio_format,
            metadata: metadata.cloned(),
            artwork_url: artwork_url.to_string(),
            at: Instant::now(),
        };
        self.set.lock().insert(ip.to_string(), set);
        Ok(())
    }

    async fn set_next_uri(&self, ip: &str, _item: &NextItem<'_>) -> SoapResult<()> {
        // The queue already lists every next segment behind the current one.
        let listed = self
            .casts
            .lock()
            .get(ip)
            .and_then(|c| self.queues.get(&c.gen))
            .is_some_and(|q| q.continues);
        if listed {
            Ok(())
        } else {
            Err(transport_error(
                code::UNSUPPORTED,
                format!("no continuing cast on {ip} to queue a next item for"),
            ))
        }
    }

    async fn play(&self, ip: &str) -> SoapResult<()> {
        let set = self.set.lock().remove(ip);
        match set.filter(|set| set.at.elapsed() < SET_COUNTS_FOR) {
            Some(set) => {
                self.cast(
                    ip,
                    &set.uri,
                    set.codec,
                    &set.audio_format,
                    set.metadata.as_ref(),
                    &set.artwork_url,
                )
                .await
            }
            None => self.resume(ip).await,
        }
    }

    async fn stop(&self, ip: &str) -> SoapResult<()> {
        self.set.lock().remove(ip);
        self.end_cast(ip).await;
        Ok(())
    }

    /// Its queue lists nothing from now on, and the cast no longer keeps the
    /// household on port 1443.
    fn casts_on_group(&self, stream_id: &str, group_id: &str) -> bool {
        let casts = self.casts.lock();
        let mut casts = casts.values();
        casts.any(|cast| cast.stream_id == stream_id && cast.group == group_id)
    }

    fn forget(&self, ip: &str) {
        self.set.lock().remove(ip);
        let Some(mut cast) = self.casts.lock().remove(ip) else {
            return;
        };
        self.end_queues(&cast);
        cast.hold = None;
        cast.unjoined = true;
        log::info!("[Lan] {ip}: lost; cast of {} forgotten", cast.stream_id);
        self.lost.lock().insert(ip.to_string(), cast);
    }

    async fn switch_to_queue(&self, _ip: &str, _coordinator_uuid: &str) -> SoapResult<()> {
        // Leaving the session at stop already hands the room back.
        Ok(())
    }

    async fn get_position_info(&self, ip: &str) -> SoapResult<PositionInfo> {
        Ok(self.status(ip).await?.1)
    }

    async fn get_transport_info(&self, ip: &str) -> SoapResult<TransportState> {
        Ok(self.status(ip).await?.0)
    }

    async fn probe(&self, ip: &str) -> SoapResult<()> {
        self.status(ip).await.map(drop)
    }

    async fn join_group(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()> {
        self.join(ip, coordinator_uuid).await
    }

    async fn leave_group(&self, ip: &str) -> SoapResult<()> {
        self.leave(ip).await
    }

    async fn hand_over_group(
        &self,
        ip: &str,
        _new_coordinator_uuid: &str,
    ) -> SoapResult<Option<String>> {
        // A coordinator that leaves has its session moved, paused, to a member
        // Sonos picks. That is a hand-over only for a cast that is paused: the
        // caller starts one that plays afresh instead.
        // One that Sonos plays as radio reads as stopped when it is paused.
        let paused = matches!(
            self.status(ip).await?.0,
            TransportState::Paused | TransportState::Stopped
        );
        let session_id = self
            .casts
            .lock()
            .get_mut(ip)
            .filter(|_| paused)
            .map(|cast| {
                // Left so if the leave fails: it may have happened all the
                // same, and the caller ends the cast then.
                cast.stays_paused = true;
                cast.session_id.clone()
            });
        let Some(session_id) = session_id else {
            return Err(transport_error(
                code::UNSUPPORTED,
                format!("{ip} cannot hand its group over"),
            ));
        };
        let members = self.members_with(ip).await?;
        self.leave(ip).await?;
        // The cast has to be on the room that took it before anything else is
        // sent. The news of the move brings it there, or else the grouping.
        let taken_over = async {
            loop {
                let at = self
                    .casts
                    .lock()
                    .iter()
                    .find(|(_, cast)| cast.session_id == session_id)
                    .map(|(at, _)| at.clone());
                match at {
                    Some(at) if at != ip => return Some(at),
                    Some(_) => {}
                    None => return None,
                }
                if let Some(to) = self.leader_of(&members, ip).await {
                    self.coordinator_moved(ip, &to).await;
                } else {
                    tokio::time::sleep(MOVE_POLL).await;
                }
            }
        };
        match tokio::time::timeout(MOVE_GRACE, taken_over).await {
            Ok(Some(to)) => {
                // A paused stream URL is known there only by its session. If
                // it cannot be joined yet, the next poll tries again.
                let at = self.casts.lock().get(&to).and_then(Cast::loaded_at);
                if let Some(at) = at {
                    let state = TransportState::Stopped;
                    if let Err(e) = self.rejoin_paused_stream(&to, at, state).await {
                        log::debug!("[Lan] {to}: joining the cast handed to it: {e}");
                    }
                }
                Ok(Some(to))
            }
            _ => Err(transport_error(
                code::BAD_REPLY,
                format!("{ip} left its group, and no room was seen to take its cast"),
            )),
        }
    }

    async fn rejoin_group(&self, ip: &str, coordinator_uuid: &str) -> SoapResult<()> {
        // A room joining plays what its group plays with no command of its
        // own, so putting one back is the same as a join.
        self.join(ip, coordinator_uuid).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonos::lan::fake::{refused, Act, FakeSpeaker};

    /// A queue of segments of `length`, if they have one.
    fn queues_with(length: Option<Duration>) -> (CloudQueues, String) {
        let bytes = |length: Duration| length.as_secs() * 192_000;
        let queues = CloudQueues::default();
        let gen = queues.next_gen();
        queues.insert(CloudQueue {
            stream_id: "s1".into(),
            gen: gen.clone(),
            stream_url: "http://10.0.0.2:1/stream/s1/live".into(),
            first: 3,
            continues: true,
            layout: length.map(|l| SegmentLayout::new(&AudioFormat::default(), bytes(l))),
            track: TrackInfo {
                content_type: "audio/wav".into(),
                title: "Tab".into(),
                artist: None,
                image_url: None,
            },
            ended: false,
        });
        (queues, gen)
    }

    fn none() -> HashSet<u32> {
        HashSet::new()
    }

    fn status(
        state: &str,
        position: u64,
        item: Option<&str>,
        previous: Option<&str>,
    ) -> PlaybackStatus {
        PlaybackStatus {
            playback_state: format!("PLAYBACK_STATE_{state}"),
            position_millis: position,
            item_id: item.map(str::to_string),
            previous_item_id: previous.map(str::to_string),
        }
    }

    fn read_status_(queues: &CloudQueues, status: &PlaybackStatus) -> (TransportState, String) {
        read_status(queues, status, &none())
    }

    #[test]
    fn a_next_segment_never_played_reads_as_stopped_on_the_one_before() {
        let (queues, gen) = queues_with(Some(Duration::from_secs(60)));
        let next = CloudQueues::item_id(&gen, 4);
        let first_url = "http://10.0.0.2:1/stream/s1/live/3.wav".to_string();
        let next_url = "http://10.0.0.2:1/stream/s1/live/4.wav".to_string();
        let played: HashSet<u32> = [3].into();

        assert_eq!(
            read_status(
                &queues,
                &status("PAUSED", 0, Some(&next), Some("x")),
                &played
            ),
            (TransportState::Stopped, first_url)
        );
        // Moving onto it, and playing it: it is the current one.
        assert_eq!(
            read_status(&queues, &status("BUFFERING", 0, Some(&next), None), &played),
            (TransportState::Transitioning, next_url.clone())
        );
        assert_eq!(
            read_status(&queues, &status("PLAYING", 0, Some(&next), None), &played),
            (TransportState::Playing, next_url.clone())
        );
        // Once played, a pause on it is a pause.
        let both: HashSet<u32> = [3, 4].into();
        assert_eq!(
            read_status(&queues, &status("PAUSED", 9_000, Some(&next), None), &both),
            (TransportState::Paused, next_url)
        );
    }

    #[test]
    fn segment_urls_have_one_base() {
        assert_eq!(
            stream_base("http://h:1/stream/s/live"),
            "http://h:1/stream/s/live"
        );
        assert_eq!(
            stream_base("http://h:1/stream/s/live/7"),
            "http://h:1/stream/s/live"
        );
        assert_eq!(
            stream_base("http://h:1/stream/s/other/7"),
            "http://h:1/stream/s/other/7"
        );
    }

    #[test]
    fn our_item_reads_as_its_segment_url_in_each_state() {
        let (queues, gen) = queues_with(Some(Duration::from_secs(60)));
        let id = CloudQueues::item_id(&gen, 3);
        let url = "http://10.0.0.2:1/stream/s1/live/3.wav".to_string();
        for (state, expected) in [
            ("PLAYING", TransportState::Playing),
            ("BUFFERING", TransportState::Transitioning),
            ("PAUSED", TransportState::Paused),
        ] {
            assert_eq!(
                read_status_(&queues, &status(state, 10_000, Some(&id), None)),
                (expected, url.clone())
            );
        }
    }

    #[test]
    fn a_pause_at_the_item_s_end_reads_as_stopped_and_one_before_it_as_paused() {
        let (queues, gen) = queues_with(Some(Duration::from_secs(60)));
        let id = CloudQueues::item_id(&gen, 3);
        assert_eq!(
            read_status_(&queues, &status("PAUSED", 60_000, Some(&id), None)).0,
            TransportState::Stopped
        );
        assert_eq!(
            read_status_(&queues, &status("PAUSED", 58_500, Some(&id), None)).0,
            TransportState::Stopped
        );
        assert_eq!(
            read_status_(&queues, &status("PAUSED", 50_000, Some(&id), None)).0,
            TransportState::Paused
        );
        // With no declared length there is no end to reach.
        let (queues, gen) = queues_with(None);
        let id = CloudQueues::item_id(&gen, 3);
        assert_eq!(
            read_status_(&queues, &status("PAUSED", 86_400_000, Some(&id), None)).0,
            TransportState::Paused
        );
    }

    #[test]
    fn an_idle_speaker_names_the_item_it_last_played_and_a_foreign_one_is_not_ours() {
        let (queues, gen) = queues_with(Some(Duration::from_secs(60)));
        let id = CloudQueues::item_id(&gen, 3);
        assert_eq!(
            read_status_(&queues, &status("IDLE", 0, Some("0"), Some(&id))),
            (
                TransportState::Stopped,
                "http://10.0.0.2:1/stream/s1/live/3.wav".to_string()
            )
        );
        assert_eq!(
            read_status_(&queues, &status("IDLE", 0, None, Some("other"))),
            (TransportState::Stopped, String::new())
        );
        assert_eq!(
            read_status_(&queues, &status("PLAYING", 0, Some("spotify:1"), None)),
            (TransportState::Playing, "x-sonos-lan-item:spotify:1".into())
        );
    }

    #[test]
    fn a_recorded_status_reads() {
        let frame = Frame::parse(&super::super::protocol::tests::recorded(
            "event_playback_status",
        ))
        .unwrap();
        let status = PlaybackStatus::deserialize(&frame.body).unwrap();
        assert_eq!(status.playback_state, "PLAYBACK_STATE_IDLE");
        assert_eq!(status.previous_item_id.as_deref(), Some("i1793009200823"));
    }

    #[test]
    fn a_segment_lasts_its_data_bytes() {
        // The default 0xFFFF_0000 bytes at 48 kHz, 16-bit stereo: 6h12m49s.
        let full = 6 * 3600 + 12 * 60 + 49;
        for (low_delay, first) in [(false, full), (true, 40)] {
            let layout = segment_layout(&AudioFormat::default(), low_delay).unwrap();
            let seconds = [0, 1, 2].map(|segment| layout.duration_ms(segment) / 1000);
            assert_eq!(seconds, [first, full, full]);
        }
    }

    const OFFICE: &str = "192.168.1.10";

    /// A client that cast a stream on Office, which reports itself idle.
    async fn cast_on_idle_office() -> LanClient {
        cast_on_office(|_| None).await.0
    }

    /// A cast on Office, which answers as `script` has it, and otherwise as an
    /// idle speaker.
    async fn cast_on_office(
        script: impl Fn(&Frame) -> Option<Act> + Send + Sync + 'static,
    ) -> (LanClient, FakeSpeaker) {
        use crate::sonos::lan::fake::{ok, FakeConnector};
        use crate::sonos::lan::protocol::tests::recorded;
        use std::sync::Arc;

        let speaker = FakeSpeaker::start(move |f| {
            vec![
                script(f).unwrap_or_else(|| match f.header["command"].as_str() {
                    Some("getGroups") => {
                        ok(Frame::parse(&recorded("reply_get_groups")).unwrap().body)
                    }
                    Some("createSession") => ok(json!({ "sessionId": "S1" })),
                    Some("getPlaybackStatus") => ok(json!({
                        "playbackState": "PLAYBACK_STATE_IDLE",
                        "positionMillis": 0,
                    })),
                    _ => ok(json!({})),
                }),
            ]
        })
        .await;
        let connector = Arc::new(FakeConnector::default());
        connector.add(OFFICE, &speaker);
        connector
            .infos
            .lock()
            .insert(OFFICE.into(), recorded("local_info"));
        let lan = LanClient::new(connector);
        lan.zone_groups(OFFICE, "RINCON_000000000A0101400")
            .await
            .unwrap();
        lan.play_uri(
            OFFICE,
            "http://10.0.0.2:1/stream/s1/live",
            AudioCodec::Pcm,
            &AudioFormat::default(),
            None,
            "",
        )
        .await
        .unwrap();
        (lan, speaker)
    }

    /// Proves: a cast is asked about, and followed, by the group it was started
    /// on, though its room leads another by now. Once that group is gone it goes
    /// by the one its room leads, and ends if it is not there.
    #[tokio::test]
    async fn a_cast_goes_by_its_own_group_until_that_is_gone() {
        use crate::sonos::lan::fake::ok;
        use crate::sonos::lan::protocol::tests::recorded;
        use std::sync::atomic::{AtomicUsize, Ordering};

        const STARTED_ON: &str = "RINCON_000000000A0101400:205";
        const LEADS_NOW: &str = "RINCON_000000000A0101400:206";
        let (reads, asks) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let (lan, speaker) = cast_on_office(move |f| match f.header["command"].as_str() {
            // Every read after the one the cast started from.
            Some("getGroups") if reads.fetch_add(1, Ordering::SeqCst) > 0 => {
                let groups = recorded("reply_get_groups").replace(STARTED_ON, LEADS_NOW);
                Some(ok(Frame::parse(&groups).unwrap().body))
            }
            // Known when first asked about, and not after.
            Some("getPlaybackStatus")
                if f.group_id() == Some(STARTED_ON) && asks.fetch_add(1, Ordering::SeqCst) > 0 =>
            {
                Some(refused(code::NO_SUCH_OBJECT))
            }
            _ => None,
        })
        .await;
        let follows = |group: &str| {
            let playback = (OFFICE.to_string(), PLAYBACK, group.to_string());
            lan.wanted_subscriptions().contains(&playback)
        };

        lan.zone_groups(OFFICE, "RINCON_000000000A0101400")
            .await
            .unwrap();
        assert!(lan.poll(OFFICE).await.is_none());
        assert!(follows(STARTED_ON));

        lan.status_stale(OFFICE);
        assert!(lan.poll(OFFICE).await.is_none());
        assert!(follows(LEADS_NOW) && !follows(STARTED_ON));

        let ended = lan.poll(OFFICE).await;
        assert!(matches!(ended, Some(SonosEvent::SourceChanged { .. })));
        assert!(!lan.has_cast(OFFICE));
        let asked: Vec<String> = speaker
            .received
            .lock()
            .iter()
            .filter(|f| f.header["command"] == "getPlaybackStatus")
            .filter_map(|f| f.group_id().map(str::to_string))
            .collect();
        assert_eq!(asked, [STARTED_ON, STARTED_ON, LEADS_NOW]);
    }

    /// Proves: a cast still starting does not report the group stopped (a
    /// new session leaves it idle until the load, and a re-homed cast must
    /// not be ended by that), and once started a stop is reported.
    #[tokio::test]
    async fn a_cast_still_starting_does_not_report_stopped() {
        let lan = cast_on_idle_office().await;
        assert!(lan.poll(OFFICE).await.is_none());

        if let Some(cast) = lan.casts.lock().get_mut(OFFICE) {
            cast.loaded.as_mut().expect("a load answered").at -= START_GRACE;
            cast.status = None;
        }
        match lan.poll(OFFICE).await {
            Some(SonosEvent::TransportState { state, .. }) => {
                assert_eq!(state, TransportState::Stopped);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Proves: a socket that drops while a cast's load is on its way does not
    /// end the cast because the group is idle until the load; idle once it
    /// was loaded, the cast ended unheard.
    #[tokio::test]
    async fn a_cast_being_loaded_is_not_found_taken_over() {
        let lan = cast_on_idle_office().await;
        let set = |loaded| lan.casts.lock().get_mut(OFFICE).expect("a cast").loaded = loaded;
        let loaded = lan.casts.lock()[OFFICE].loaded.clone();
        set(None);
        lan.socket_closed(OFFICE);

        assert!(lan.poll(OFFICE).await.is_none());
        assert!(lan.has_cast(OFFICE));

        set(loaded);
        assert!(matches!(
            lan.poll(OFFICE).await,
            Some(SonosEvent::SourceChanged { .. })
        ));
        assert!(!lan.has_cast(OFFICE));
    }
}
