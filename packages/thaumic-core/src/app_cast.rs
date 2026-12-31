//! Casts the sound of apps on this computer, started from the desktop app's
//! own window.
//!
//! [`AppCasts`] holds the casts there are. Each cast is one task, and only
//! that task opens the capture, starts the first rooms and tears everything
//! down. Whatever ends a cast goes through one place: the first reason wins,
//! and the task does the rest. Only an app that is still being opened then is
//! left to a task of its own, as the system may be asking the user about it.
//!
//! A task looks at the sessions once a second instead of keeping its own
//! account of the rooms from events: events can be dropped, and another cast
//! that takes every room ends the sessions but not the stream.
//!
//! This computer's mute belongs to the casts together: the first one to play
//! carries it out, and the end of the last puts it back. Which casts there are
//! and what the mute is to be are decided under one lock, which is never held
//! while anything is waited for.
//!
//! Only the desktop's own state may hold an [`AppCasts`]. It must never be
//! reachable from `api::AppState`: a client on the network could then choose
//! an app on this computer to listen to.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::bootstrap::{BootstrappedServices, StopAllOutcome};
use crate::capture::{
    AppAudio, CaptureError, CaptureHandle, CastableApp, MuteStanding, OutputMute,
};
use crate::error::ErrorCode;
use crate::events::{BroadcastEvent, SpeakerRemovalReason, StreamEvent};
use crate::protocol_constants::{
    DEFAULT_JITTER_BUFFER_MS, WS_HEARTBEAT_CHECK_INTERVAL_SECS, WS_HEARTBEAT_TIMEOUT_SECS,
};
pub use crate::services::start_volume::StartVolumeRequest;
use crate::services::stream_coordinator::{
    CaptureStreamError, RoomsRequest, StartLevels, CAPTURE_PACKET_DURATION_MS,
};
use crate::services::{CaptureStreamSession, GroupRole, PlaybackResult, PlaybackSession};
use crate::sonos::retry::run_abandonable;
use crate::sonos::types::TransportState;
use crate::state::Config;
use crate::stream::StreamMetadata;

/// How many casts that are over are kept to be told of.
const ENDED_KEPT: usize = 10;

/// How often a cast is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(WS_HEARTBEAT_CHECK_INTERVAL_SECS);

/// A gap between two looks this long means the computer slept. It ends an
/// extension's cast too, whose heartbeat goes missing as long.
const SLEPT_AFTER: Duration = Duration::from_secs(WS_HEARTBEAT_TIMEOUT_SECS);

/// How long a room that has begun to lead the cast may say it is stopped, as
/// one does while it starts. The extension's `START_GRACE_MS`.
const LEADER_GRACE: Duration = Duration::from_secs(5);

/// A room to cast to, as `get_groups` names its members.
#[derive(Debug, Clone, Deserialize)]
pub struct CastRoom {
    /// The room's player UUID.
    pub uuid: String,
    /// The room's address.
    pub ip: String,
}

/// What to cast, and where.
#[derive(Debug, Clone)]
pub struct AppCastRequest {
    /// The [`CastableApp::id`] of an app in the last [`AppCasts::list`].
    pub app_id: String,
    /// The rooms to cast to.
    pub rooms: Vec<CastRoom>,
    /// The levels the rooms start at.
    pub start_volume: Option<StartVolumeRequest>,
    /// The artwork URL to show on the speakers, as it is now.
    pub artwork_url: String,
    /// Whether to play it with low delay, which it gets only if
    /// [`Config::gives_low_delay`].
    pub low_delay: bool,
}

/// What the desktop app is casting. The payload of `app-casts-changed`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCastsState {
    /// The casts there are, in the order they were started.
    pub casts: Vec<AppCast>,
    /// The last casts that played and are over, oldest first. One leaves when
    /// its app is cast again.
    pub ended: VecDeque<AppCastEnded>,
    /// This computer's mute, one for all the casts.
    pub mute: ComputerMute,
}

/// One cast of an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCast {
    /// Names it in every command.
    pub cast_id: String,
    /// How far it has come.
    pub phase: AppCastPhase,
    /// At least one room took the cast. Stays true while it is stopping.
    pub played: bool,
    /// The app's [`CastableApp::id`].
    pub app_id: String,
    /// See [`CastableApp::remember_key`].
    pub remember_key: String,
    /// See [`CastableApp::name`].
    pub name: String,
    /// See [`CastableApp::icon`].
    pub icon: Option<String>,
    /// The addresses of its rooms: those that play, as last seen, then those
    /// in `joining`.
    pub rooms: Vec<String>,
    /// The addresses of the rooms on their way in: asked for, and not tried
    /// yet.
    pub joining: Vec<String>,
    /// The cast's stream. `None` until the app is open.
    pub stream_id: Option<String>,
    /// The app made a sound in the last second or so.
    pub sounding: bool,
    /// The app has made a sound since the cast began.
    pub heard: bool,
    /// The cast has low delay. Settled once there is a `stream_id`.
    pub low_delay: bool,
}

/// How far a cast has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AppCastPhase {
    /// The app is being opened, or the rooms are being started.
    Starting,
    /// At least one room took the cast.
    Casting,
    /// The end is decided. The speakers may take seconds.
    Stopping,
}

/// This computer's mute.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerMute {
    /// The user's wish to have this computer muted while casts play. It says
    /// nothing of an output that someone else muted.
    pub on: bool,
    /// The system refused the last change. Cleared by the next press, or when
    /// the casts end.
    pub failed: bool,
}

/// A cast that played and is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCastEnded {
    /// See [`AppCast::cast_id`].
    pub cast_id: String,
    /// See [`CastableApp::remember_key`].
    pub remember_key: String,
    /// See [`CastableApp::name`].
    pub name: String,
    /// Why it ended.
    pub reason: EndReason,
    /// The addresses of the rooms it played in, as last seen. Never empty.
    pub rooms: Vec<String>,
    /// The room whose loss ended it, with [`EndReason::RoomsLost`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_room: Option<LastRoom>,
}

/// The last room a cast lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRoom {
    /// The room's address.
    pub speaker_ip: String,
    /// Why it left the cast.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<SpeakerRemovalReason>,
}

/// Why a cast ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// It was stopped in the app.
    Stopped,
    /// The app being cast has closed.
    AppClosed,
    /// The app's sound could no longer be captured.
    CaptureFailed,
    /// No room plays it any more.
    RoomsLost,
    /// The computer slept.
    Slept,
}

/// What came of a start.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCastStarted {
    /// See [`AppCast::cast_id`].
    pub cast_id: String,
    /// What each room did.
    pub rooms: Vec<PlaybackResult>,
}

/// Why a command about an app's cast was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AppCastError {
    /// This system cannot capture an app. For the shell, which then has no
    /// [`AppCasts`].
    #[error("Casting an app is not supported on this system")]
    NotSupported,
    /// The server has no port yet, or the app is quitting.
    #[error("Not ready to cast")]
    NotReady,
    /// The apps could not be listed.
    #[error("The apps could not be listed: {0}")]
    ListFailed(String),
    /// This app's cast is starting, playing or being stopped.
    #[error("The app is already being cast")]
    AlreadyCasting,
    /// That copy of the app has closed, or was not in the last list.
    #[error("The app has closed")]
    AppGone,
    /// The system refuses to have the app captured.
    #[error("The app cannot be captured. It may be running as administrator.")]
    AppBlocked,
    /// The system has not let us capture any app: the user refused it, or has
    /// not answered.
    #[error("Capturing the sound of other apps is not permitted")]
    NotPermitted,
    /// The server has as many casts as it takes.
    #[error("Too many casts are running")]
    TooManyCasts,
    /// The capture or its stream could not begin, or broke off before a room
    /// played.
    #[error("The cast could not start: {0}")]
    StartFailed(String),
    /// Stopped before any room played.
    #[error("The cast was stopped")]
    Stopped,
    /// That cast has gone, or no room of it plays yet.
    #[error("That cast is not playing")]
    NoCast,
    /// The speaker refused to stop, and stays in the cast.
    #[error("The speaker did not stop")]
    StillPlaying,
}

impl ErrorCode for AppCastError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotSupported => "not_supported",
            Self::NotReady => "not_ready",
            Self::ListFailed(_) => "list_failed",
            Self::AlreadyCasting => "already_casting",
            Self::AppGone => "app_gone",
            Self::AppBlocked => "app_blocked",
            Self::NotPermitted => "not_permitted",
            Self::TooManyCasts => "too_many_casts",
            Self::StartFailed(_) => "start_failed",
            Self::Stopped => "stopped",
            Self::NoCast => "no_cast",
            Self::StillPlaying => "still_playing",
        }
    }
}

impl From<CaptureError> for AppCastError {
    fn from(error: CaptureError) -> Self {
        match error {
            CaptureError::AppGone | CaptureError::ProcessExited => Self::AppGone,
            CaptureError::AccessDenied => Self::AppBlocked,
            CaptureError::NotPermitted => Self::NotPermitted,
            other => Self::StartFailed(other.to_string()),
        }
    }
}

impl From<CaptureStreamError> for AppCastError {
    fn from(error: CaptureStreamError) -> Self {
        match error {
            CaptureStreamError::TooManyStreams(_) => Self::TooManyCasts,
            CaptureStreamError::Capture(e) => e.into(),
            CaptureStreamError::UnsupportedChannels(_) => Self::StartFailed(error.to_string()),
        }
    }
}

impl From<EndReason> for AppCastError {
    /// What a start says when its cast ended before a room played.
    fn from(reason: EndReason) -> Self {
        match reason {
            EndReason::AppClosed => Self::AppGone,
            EndReason::CaptureFailed => Self::StartFailed("the capture ended".into()),
            _ => Self::Stopped,
        }
    }
}

/// The rooms of a cast, by address.
struct CastRooms {
    /// Those that play, as last seen.
    playing: Vec<String>,
    /// Those asked for and not tried yet.
    coming: Vec<String>,
}

impl CastRooms {
    /// Notes the rooms in `sessions`, each keeping its place. None at all is
    /// not noted: they are briefly missing as a cast is handed on, and at the
    /// end the last ones seen are told.
    fn see(&mut self, sessions: &[PlaybackSession]) {
        if sessions.is_empty() {
            return;
        }
        let mut seen: Vec<&String> = sessions.iter().map(|s| &s.speaker_ip).collect();
        seen.sort();
        self.playing.retain(|ip| seen.contains(&ip));
        for ip in seen {
            if !self.playing.contains(ip) {
                self.playing.push(ip.clone());
            }
        }
    }

    /// Those that do not play yet, each once.
    fn joining(&self) -> Vec<String> {
        let mut joining: Vec<String> = Vec::new();
        for ip in &self.coming {
            if !self.playing.contains(ip) && !joining.contains(ip) {
                joining.push(ip.clone());
            }
        }
        joining
    }
}

/// One cast, from the press of Cast until everything is put back.
struct Cast {
    id: String,
    app: CastableApp,
    rooms: Mutex<CastRooms>,
    /// Set once the capture runs and its stream exists.
    stream_id: OnceLock<String>,
    /// At least one room took the cast. Set only under the [`Casts`] lock.
    playing: AtomicBool,
    sounding: AtomicBool,
    heard: AtomicBool,
    low_delay: AtomicBool,
    /// Why it ends. The first reason stays. Set only under the [`Casts`] lock.
    reason: OnceLock<EndReason>,
    /// Cancelled as soon as the end is decided.
    ending: CancellationToken,
    /// Cancelled once all is put back and the cast has left the list.
    finished: CancellationToken,
}

impl Cast {
    fn new(app: &CastableApp, rooms: &[CastRoom]) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            app: app.clone(),
            rooms: Mutex::new(CastRooms {
                playing: Vec::new(),
                coming: rooms.iter().map(|room| room.ip.clone()).collect(),
            }),
            stream_id: OnceLock::new(),
            playing: AtomicBool::new(false),
            sounding: AtomicBool::new(false),
            heard: AtomicBool::new(false),
            low_delay: AtomicBool::new(false),
            reason: OnceLock::new(),
            ending: CancellationToken::new(),
            finished: CancellationToken::new(),
        }
    }

    /// Whether its end is not decided yet.
    fn is_live(&self) -> bool {
        self.reason.get().is_none()
    }

    fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// Notes whether the app sounded since this was last asked.
    fn hear(&self, sounded: &AtomicBool) {
        let sounding = sounded.swap(false, Ordering::Relaxed);
        self.sounding.store(sounding, Ordering::SeqCst);
        self.heard.fetch_or(sounding, Ordering::SeqCst);
    }

    /// The cast as the window is told of it.
    fn state(&self) -> AppCast {
        let (playing, joining) = {
            let rooms = self.rooms.lock();
            (rooms.playing.clone(), rooms.joining())
        };
        AppCast {
            cast_id: self.id.clone(),
            phase: match (self.is_live(), self.is_playing()) {
                (false, _) => AppCastPhase::Stopping,
                (true, true) => AppCastPhase::Casting,
                (true, false) => AppCastPhase::Starting,
            },
            played: self.is_playing(),
            app_id: self.app.id.clone(),
            remember_key: self.app.remember_key.clone(),
            name: self.app.name.clone(),
            icon: self.app.icon.clone(),
            rooms: [playing, joining.clone()].concat(),
            joining,
            stream_id: self.stream_id.get().cloned(),
            sounding: self.sounding.load(Ordering::SeqCst),
            heard: self.heard.load(Ordering::SeqCst),
            low_delay: self.low_delay.load(Ordering::SeqCst),
        }
    }
}

/// What this computer's mute is to be. How it is, only the output knows.
#[derive(Default)]
struct Mute {
    /// Whether to mute while casts play, as last asked.
    wanted: bool,
    /// Open from the first cast that plays until no live cast is left, and
    /// cancelled then. Only within it is the output muted.
    period: Option<CancellationToken>,
    /// `wanted` has yet to be carried out.
    pending: bool,
    /// The change that failed last: whether it was to mute.
    failed: Option<bool>,
    /// How our mute stands, as the output last told.
    standing: MuteStanding,
}

impl Mute {
    /// Opens the period, with the first cast that plays.
    fn open(&mut self) {
        if self.period.is_none() {
            self.period = Some(CancellationToken::new());
            // An unmute that is still due stays so.
            self.pending |= self.wanted;
        }
    }

    /// Closes the period. Returns whether one was open.
    fn close(&mut self) -> bool {
        let Some(period) = self.period.take() else {
            return false;
        };
        period.cancel();
        self.pending = false;
        self.failed = None;
        true
    }

    /// Notes a press of the switch.
    fn press(&mut self, wanted: bool) {
        self.wanted = wanted;
        self.failed = None;
        // What could not be undone as the casts ended can still be.
        let left = !wanted && self.standing == MuteStanding::StillMuted;
        self.pending = self.period.is_some() || left;
    }

    /// What is to be carried out now, if anything.
    fn due(&self) -> Option<(bool, CancellationToken)> {
        self.pending
            .then(|| (self.wanted, self.period.clone().unwrap_or_default()))
    }

    /// Notes what came of carrying out `muted`. One pressed meanwhile stays
    /// due.
    fn carried_out(&mut self, muted: bool, succeeded: bool) {
        if self.wanted == muted {
            self.pending = false;
            self.failed = (!succeeded).then_some(muted);
            self.wanted &= succeeded;
        }
    }

    /// Notes how our mute stands. Whatever ended it ends the wish too: after
    /// someone unmuted the output by hand, we do not mute it again behind
    /// their back.
    fn heed(&mut self, standing: MuteStanding) {
        self.standing = standing;
        let holds = matches!(standing, MuteStanding::Kept | MuteStanding::StillMuted);
        if self.wanted && self.period.is_some() && !self.pending && !holds {
            self.wanted = false;
            self.failed = (standing == MuteStanding::Refused).then_some(true);
        }
    }

    /// Whether the output is muted by us though it is not to be: with the
    /// switch off, or with no cast.
    fn could_not_undo(&self) -> bool {
        let left = match self.standing {
            MuteStanding::StillMuted => true,
            // Being undone, unless that has failed.
            MuteStanding::Kept => self.failed == Some(false),
            _ => false,
        };
        left && !self.pending && (!self.wanted || self.period.is_none())
    }

    /// The mute as the window is told of it. One that could not be undone is
    /// on, so that a press tries again.
    fn state(&self) -> ComputerMute {
        let left = self.could_not_undo();
        ComputerMute {
            on: self.wanted || left,
            failed: left || self.failed == Some(true),
        }
    }
}

/// The casts there are, and what they share.
#[derive(Default)]
struct Casts {
    /// The app is quitting: nothing starts any more.
    closed: bool,
    /// In the order started. A cast leaves when all is put back.
    casts: Vec<Arc<Cast>>,
    ended: VecDeque<AppCastEnded>,
    mute: Mute,
}

/// What a cast's task has seen of its rooms.
struct RoomWatch {
    stream_id: String,
    events: broadcast::Receiver<BroadcastEvent>,
    last_room: Option<LastRoom>,
    /// The leading room, and since when it has been seen to lead.
    leader: Option<(String, Instant)>,
    /// The leader's report of a stop that it has denied since, by its time.
    denied: Option<std::time::Instant>,
}

impl RoomWatch {
    fn new(events: broadcast::Receiver<BroadcastEvent>, stream_id: String) -> Self {
        Self {
            stream_id,
            events,
            last_room: None,
            leader: None,
            denied: None,
        }
    }

    /// Notes the last room that has left.
    fn note(&mut self) {
        loop {
            match self.events.try_recv() {
                Ok(BroadcastEvent::Stream(StreamEvent::PlaybackStopped {
                    stream_id,
                    speaker_ip,
                    reason,
                    ..
                })) if stream_id == self.stream_id => {
                    self.last_room = Some(LastRoom { speaker_ip, reason });
                }
                Ok(_) | Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(_) => return,
            }
        }
    }
}

/// Casts apps of this computer, each to its own rooms (see the
/// [module](self)).
pub struct AppCasts {
    services: BootstrappedServices,
    config: Arc<RwLock<Config>>,
    apps: Arc<dyn AppAudio>,
    output: Arc<dyn OutputMute>,
    /// The last list. Only an app that was offered can be opened.
    listed: Mutex<Vec<CastableApp>>,
    casts: Mutex<Casts>,
    /// Held while the wish to mute is carried out, so that the last one wins.
    mute_turn: tokio::sync::Mutex<()>,
    state: watch::Sender<AppCastsState>,
}

impl AppCasts {
    /// Creates the holder of this app's casts, with nothing cast yet. Call it
    /// from any thread.
    pub fn new(
        services: &BootstrappedServices,
        config: Arc<RwLock<Config>>,
        apps: Arc<dyn AppAudio>,
        output: Arc<dyn OutputMute>,
    ) -> Arc<Self> {
        let mut standing = output.standing();
        let this = Arc::new(Self {
            services: services.clone(),
            config,
            apps,
            output,
            listed: Mutex::default(),
            casts: Mutex::default(),
            mute_turn: tokio::sync::Mutex::default(),
            state: watch::Sender::default(),
        });
        let casts = Arc::downgrade(&this);
        services.spawner.spawn(async move {
            while standing.changed().await.is_ok() {
                let Some(casts) = casts.upgrade() else { return };
                casts.change(|_| ());
            }
        });
        this
    }

    /// What is cast now, and every change after it. Changes may be merged; the
    /// latest always arrives.
    pub fn watch(&self) -> watch::Receiver<AppCastsState> {
        self.state.subscribe()
    }

    /// The apps that can be cast now, by name.
    ///
    /// # Errors
    ///
    /// [`AppCastError::ListFailed`]. No app at all is an empty list.
    pub async fn list(&self) -> Result<Vec<CastableApp>, AppCastError> {
        let apps = Arc::clone(&self.apps);
        let mut listed = blocking(move || apps.list())
            .await
            .map_err(|e| AppCastError::ListFailed(e.to_string()))?;
        listed.sort_by_cached_key(|app| (app.name.to_lowercase(), app.window_title.clone()));
        self.listed.lock().clone_from(&listed);
        Ok(listed)
    }

    /// Casts an app beside those already cast, and answers with what each room
    /// did once all have been tried. It resolves when every room failed too;
    /// the cast has then gone.
    ///
    /// # Errors
    ///
    /// When the app cannot be cast, or the cast ended before a room played:
    /// see [`AppCastError`].
    pub async fn start(
        self: &Arc<Self>,
        request: AppCastRequest,
    ) -> Result<AppCastStarted, AppCastError> {
        let cast = self.change(|casts| self.begin(casts, &request))?;
        let cast_id = cast.id.clone();
        let (answer, answered) = oneshot::channel();
        let this = Arc::clone(self);
        self.services
            .spawner
            .spawn(async move { this.run(cast, request, answer).await });
        let rooms = answered
            .await
            .unwrap_or_else(|_| Err(AppCastError::StartFailed("the cast's task died".into())))?;
        Ok(AppCastStarted { cast_id, rooms })
    }

    /// Adds the cast asked for to `casts`, if it may start now.
    fn begin(
        &self,
        casts: &mut Casts,
        request: &AppCastRequest,
    ) -> Result<Arc<Cast>, AppCastError> {
        let app_id = &request.app_id;
        if casts.closed || self.services.network.get_port() == 0 {
            return Err(AppCastError::NotReady);
        }
        if casts.casts.iter().any(|cast| cast.app.id == *app_id) {
            return Err(AppCastError::AlreadyCasting);
        }
        // Asked again as the stream is created: another can come before it.
        if self.services.stream_coordinator.stream_count()
            >= self.config.read().streaming.max_concurrent_streams
        {
            return Err(AppCastError::TooManyCasts);
        }
        let cast = self
            .listed
            .lock()
            .iter()
            .find(|app| app.id == *app_id)
            .map(|app| Arc::new(Cast::new(app, &request.rooms)))
            .ok_or(AppCastError::AppGone)?;
        casts
            .ended
            .retain(|ended| ended.remember_key != cast.app.remember_key);
        casts.casts.push(Arc::clone(&cast));
        Ok(cast)
    }

    /// Adds rooms to the cast `cast_id`. Name only rooms that are not in it.
    ///
    /// Await it to the end: a room told to join must be recorded.
    ///
    /// # Errors
    ///
    /// [`AppCastError::NoCast`] when that cast is not playing.
    pub async fn add_rooms(
        &self,
        cast_id: &str,
        rooms: &[CastRoom],
        start_volume: Option<&StartVolumeRequest>,
        artwork_url: &str,
    ) -> Result<Vec<PlaybackResult>, AppCastError> {
        let (cast, stream_id) = self.playing(cast_id)?;
        let ips = rooms.iter().map(|room| room.ip.clone());
        self.change(|_| cast.rooms.lock().coming.extend(ips));
        let results = self
            .start_rooms(&cast, &stream_id, rooms, start_volume, artwork_url)
            .await;
        let sessions = self.sessions(&stream_id);
        self.change(|_| {
            let mut now = cast.rooms.lock();
            // One of each: another command may be adding the same room.
            for room in rooms {
                if let Some(at) = now.coming.iter().position(|ip| *ip == room.ip) {
                    now.coming.remove(at);
                }
            }
            now.see(&sessions);
        });
        Ok(results)
    }

    /// Takes the room at `speaker_ip` out of the cast `cast_id`. The last one,
    /// with no other on its way in, is a stop.
    ///
    /// # Errors
    ///
    /// [`AppCastError::NoCast`] when that cast is not playing, and
    /// [`AppCastError::StillPlaying`] when the room stays in it: the speaker
    /// refused to stop, or the room is still on its way in, which only a stop
    /// of the whole cast calls off.
    pub async fn remove_room(&self, cast_id: &str, speaker_ip: &str) -> Result<(), AppCastError> {
        let (cast, stream_id) = self.playing(cast_id)?;
        let plays = |sessions: &[PlaybackSession]| {
            sessions
                .iter()
                .any(|session| session.speaker_ip == speaker_ip)
        };
        // Before the sessions, as it leaves the one once it is in the other.
        let joins = cast.rooms.lock().coming.iter().any(|ip| ip == speaker_ip);
        let sessions = self.sessions(&stream_id);
        if !plays(&sessions) {
            return if joins {
                Err(AppCastError::StillPlaying)
            } else {
                Ok(())
            };
        }
        // A room on its way in takes the cast over: taking this one out waits
        // for it behind the regroup lock.
        let is_last = self.change(|_| {
            let mut rooms = cast.rooms.lock();
            rooms.see(&sessions);
            rooms.playing == [speaker_ip] && rooms.joining().is_empty()
        });
        if is_last {
            self.stop(cast_id).await;
            return Ok(());
        }
        self.take_out(&stream_id, speaker_ip, SpeakerRemovalReason::UserRemoved)
            .await;
        let sessions = self.sessions(&stream_id);
        self.change(|_| cast.rooms.lock().see(&sessions));
        if plays(&sessions) {
            return Err(AppCastError::StillPlaying);
        }
        Ok(())
    }

    /// Whether to mute this computer while casts play: carried out now if one
    /// does, else once one does. Turned off, it undoes only our own mute. A
    /// refusal shows in the state.
    pub async fn set_mute(&self, muted: bool) {
        self.change(|casts| casts.mute.press(muted));
        self.carry_out_mute().await;
    }

    /// Stops the cast `cast_id`, one that is starting too, and returns once all
    /// is put back. An app still being opened is not waited for. Harmless when
    /// the cast has gone.
    pub async fn stop(&self, cast_id: &str) {
        let cast = self.change(|casts| {
            let cast = casts
                .casts
                .iter()
                .find(|cast| cast.id == cast_id)
                .cloned()?;
            self.end_in(casts, &cast, EndReason::Stopped);
            Some(cast)
        });
        if let Some(cast) = cast {
            cast.finished.cancelled().await;
        }
    }

    /// "Stop all casts" with this app's own among them, those that have no
    /// stream yet included (see [`BootstrappedServices::stop_all_casts`]).
    pub async fn stop_all(&self, host_ip: Option<IpAddr>) -> StopAllOutcome {
        // Counted first: a cast's task may remove its stream before the clear
        // gets to it.
        let running = self.services.stream_coordinator.stream_count();
        let ours = self.change(|casts| self.end_all(casts));
        let outcome = self.services.stop_all_casts(host_ip).await;
        for cast in ours {
            cast.finished.cancelled().await;
        }
        StopAllOutcome {
            stopped: running.max(outcome.stopped),
            ..outcome
        }
    }

    /// For quitting: refuses new casts and ends those there are, whose rooms
    /// are left to [`BootstrappedServices::shutdown`]. Returns once this
    /// computer has its sound back. Blocking, for three seconds at most,
    /// and harmless to repeat.
    pub fn close(&self) {
        self.change(|casts| {
            casts.closed = true;
            self.end_all(casts);
        });
        if let Err(e) = self.output.settle() {
            log::warn!("[AppCast] This computer may still be muted: {e}");
        }
    }

    /// Changes the casts under their lock, and tells the window what came of
    /// it. Everything that changes them goes through here.
    fn change<T>(&self, change: impl FnOnce(&mut Casts) -> T) -> T {
        let mut casts = self.casts.lock();
        let result = change(&mut casts);
        casts.mute.heed(*self.output.standing().borrow());
        let now = AppCastsState {
            casts: casts.casts.iter().map(|cast| cast.state()).collect(),
            ended: casts.ended.clone(),
            mute: casts.mute.state(),
        };
        self.state.send_if_modified(|shown| {
            let changed = *shown != now;
            *shown = now;
            changed
        });
        result
    }

    /// Decides the end of every cast, and returns them.
    fn end_all(&self, casts: &mut Casts) -> Vec<Arc<Cast>> {
        let all = casts.casts.clone();
        for cast in &all {
            self.end_in(casts, cast, EndReason::Stopped);
        }
        all
    }

    /// Decides the end of `cast`. The first reason stays. The last live cast's
    /// end gives this computer its sound back, before any speaker is waited
    /// for. Returns whether it was not decided yet.
    fn end_in(&self, casts: &mut Casts, cast: &Cast, reason: EndReason) -> bool {
        if cast.reason.set(reason).is_err() {
            return false;
        }
        log::info!(
            "[AppCast] Ending the cast of stream {}: {reason:?}",
            cast.stream_id.get().map_or("<none>", String::as_str)
        );
        if !casts.casts.iter().any(|cast| cast.is_live()) && casts.mute.close() {
            self.output.put_back();
        }
        cast.ending.cancel();
        true
    }

    /// Decides the end of `cast`, as [`Self::end_in`] does. Never waits.
    fn end(&self, cast: &Cast, reason: EndReason) -> bool {
        self.change(|casts| self.end_in(casts, cast, reason))
    }

    /// The cast `cast_id`, which is playing, and its stream.
    fn playing(&self, cast_id: &str) -> Result<(Arc<Cast>, String), AppCastError> {
        let casts = self.casts.lock();
        casts
            .casts
            .iter()
            .find(|cast| cast.id == cast_id && cast.is_live() && cast.is_playing())
            .and_then(|cast| Some((Arc::clone(cast), cast.stream_id.get()?.clone())))
            .ok_or(AppCastError::NoCast)
    }

    fn sessions(&self, stream_id: &str) -> Vec<PlaybackSession> {
        let coordinator = &self.services.stream_coordinator;
        coordinator.sessions_for_stream(stream_id)
    }

    /// Mutes or unmutes this computer as last asked, if that is due.
    async fn carry_out_mute(&self) {
        let _turn = self.mute_turn.lock().await;
        let Some((muted, period)) = self.casts.lock().mute.due() else {
            return;
        };
        let output = Arc::clone(&self.output);
        let asked = period.clone();
        let result = blocking(move || output.set(muted, &asked)).await;
        if let Err(e) = &result {
            log::warn!("[AppCast] Could not change this computer's mute: {e}");
        }
        self.change(|casts| {
            // Closed meanwhile, it is put back, and another may have opened.
            if !period.is_cancelled() {
                casts.mute.carried_out(muted, result.is_ok());
            }
        });
    }

    /// The task of one cast: everything from opening the app to putting all
    /// back.
    async fn run(self: Arc<Self>, cast: Arc<Cast>, request: AppCastRequest, answer: Answer) {
        let events = self.services.broadcast_tx.subscribe();
        let session = match self.open(&cast, request.low_delay).await {
            Ok(session) => session,
            Err(e) => {
                let told = self.give_up(&cast, Err(e));
                self.finish(&cast, None);
                let _ = answer.send(told);
                return;
            }
        };
        let CaptureStreamSession {
            stream_id,
            mut handle,
            sounded,
            ..
        } = session;
        let stream = self.services.stream_coordinator.get_stream(&stream_id);
        let low_delay = stream.is_some_and(|stream| stream.low_delay);
        cast.low_delay.store(low_delay, Ordering::SeqCst);
        self.change(|_| cast.stream_id.set(stream_id.clone())).ok();
        if let Some(errors) = handle.errors.take() {
            self.end_with_capture(&cast, errors);
        }

        let results = self
            .start_rooms(
                &cast,
                &stream_id,
                &request.rooms,
                request.start_volume.as_ref(),
                &request.artwork_url,
            )
            .await;
        let started: Vec<String> = results
            .iter()
            .filter(|result| result.success)
            .map(|result| result.speaker_ip.clone())
            .collect();
        if started.is_empty() {
            let told = self.give_up(&cast, Ok(results));
            self.tear_down(&stream_id, handle).await;
            self.finish(&cast, None);
            let _ = answer.send(told);
            return;
        }

        self.change(|casts| {
            *cast.rooms.lock() = CastRooms {
                playing: started,
                coming: Vec::new(),
            };
            cast.hear(&sounded);
            cast.playing.store(true, Ordering::SeqCst);
            if cast.is_live() {
                casts.mute.open();
            }
        });
        let _ = answer.send(Ok(results));
        self.carry_out_mute().await;
        let mut watch = RoomWatch::new(events, stream_id);
        self.look_after(&cast, &mut watch, &sounded).await;
        watch.note();
        cast.rooms.lock().see(&self.sessions(&watch.stream_id));
        self.tear_down(&watch.stream_id, handle).await;
        self.finish(&cast, Some(watch));
    }

    /// Ends a cast that no room plays. Returns what to answer its start with:
    /// `result`, or why it ended if that was decided first.
    fn give_up(&self, cast: &Cast, result: Started) -> Started {
        // The reason is told to nobody: only a cast that played is.
        let told = if self.end(cast, EndReason::Stopped) {
            result
        } else {
            cast.reason.get().map_or(result, |&why| Err(why.into()))
        };
        // The log names an app only for a fault, which is hard to help with
        // otherwise. A cast that was stopped had none.
        if let Some(e) = told.as_ref().err().filter(|e| **e != AppCastError::Stopped) {
            log::warn!("[AppCast] Could not cast {}: {e}", cast.app.name);
        }
        told
    }

    /// Opens the app and starts its capture into a new stream. The system can
    /// hold either up until the user answers it, so the end of the cast does
    /// not wait for them: a capture that comes later is undone.
    async fn open(
        self: &Arc<Self>,
        cast: &Arc<Cast>,
        low_delay: bool,
    ) -> Result<CaptureStreamSession, AppCastError> {
        let (this, asked) = (Arc::clone(self), Arc::clone(cast));
        let mut opening = Box::pin(blocking(move || {
            let source = this.apps.open(&asked.app.id)?;
            if asked.ending.is_cancelled() {
                return Err(AppCastError::Stopped);
            }
            let low_delay = low_delay && this.config.read().gives_low_delay();
            let session = this.services.stream_coordinator.start_capture_stream(
                source,
                DEFAULT_JITTER_BUFFER_MS,
                CAPTURE_PACKET_DURATION_MS,
                low_delay,
                Some(metadata(&asked)),
            )?;
            // Before any speaker is told of the stream, and with it any client.
            let ws_manager = &this.services.ws_manager;
            ws_manager.claim_for_this_app(&session.stream_id);
            Ok(session)
        }));
        tokio::select! {
            biased;
            () = cast.ending.cancelled() => {}
            opened = &mut opening => return opened,
        }
        let this = Arc::clone(self);
        self.services.spawner.spawn(async move {
            if let Ok(late) = opening.await {
                log::info!("[AppCast] Undoing a capture that began after its cast ended");
                this.tear_down(&late.stream_id, late.handle).await;
            }
        });
        Err(AppCastError::Stopped)
    }

    /// Ends `cast` when its capture does. A capture that goes without a word
    /// has ended too: its thread holds the other end of `errors`.
    fn end_with_capture(
        self: &Arc<Self>,
        cast: &Arc<Cast>,
        mut errors: mpsc::Receiver<CaptureError>,
    ) {
        let (this, cast) = (Arc::clone(self), Arc::clone(cast));
        self.services.spawner.spawn(async move {
            tokio::select! {
                biased;
                () = cast.ending.cancelled() => {}
                error = errors.recv() => {
                    log::info!("[AppCast] The capture ended: {error:?}");
                    this.end(&cast, match error {
                        Some(CaptureError::ProcessExited) => EndReason::AppClosed,
                        _ => EndReason::CaptureFailed,
                    });
                }
            }
        });
    }

    /// Starts `rooms` on the cast's stream. The end of the cast abandons it at
    /// its next safe point.
    async fn start_rooms(
        &self,
        cast: &Cast,
        stream_id: &str,
        rooms: &[CastRoom],
        start_volume: Option<&StartVolumeRequest>,
        artwork_url: &str,
    ) -> Vec<PlaybackResult> {
        let (uuids, ips): (Vec<_>, Vec<_>) = rooms
            .iter()
            .map(|room| (room.uuid.clone(), room.ip.clone()))
            .unzip();
        let start_levels = start_volume.map(|request| StartLevels {
            volume: self.services.sonos.as_ref(),
            request,
        });
        let metadata = metadata(cast);
        let request = RoomsRequest {
            stream_id,
            rooms: &uuids,
            room_ips: &ips,
            metadata: Some(&metadata),
            artwork_url,
        };
        run_abandonable(
            cast.ending.clone(),
            self.services
                .stream_coordinator
                .start_rooms(request, start_levels),
        )
        .await
    }

    /// Looks at the cast every [`LOOK_EVERY`] until its end is decided.
    async fn look_after(&self, cast: &Cast, watch: &mut RoomWatch, sounded: &AtomicBool) {
        let mut looks = tokio::time::interval(LOOK_EVERY);
        looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut looked = Instant::now();
        loop {
            tokio::select! {
                biased;
                () = cast.ending.cancelled() => return,
                _ = looks.tick() => {}
            }
            if looked.elapsed() > SLEPT_AFTER {
                self.end(cast, EndReason::Slept);
                return;
            }
            self.look(cast, watch, sounded).await;
            // From here, as a look can itself wait for a speaker.
            looked = Instant::now();
        }
    }

    async fn look(&self, cast: &Cast, watch: &mut RoomWatch, sounded: &AtomicBool) {
        let sessions = self.sessions(&watch.stream_id);
        self.change(|_| {
            cast.hear(sounded);
            cast.rooms.lock().see(&sessions);
        });
        watch.note();
        if !sessions.is_empty() {
            self.check_leader(cast, watch, &sessions).await;
            return;
        }
        let coordinator = &self.services.stream_coordinator;
        let settled = tokio::select! {
            biased;
            () = cast.ending.cancelled() => return,
            settled = coordinator.has_rooms_settled(&watch.stream_id) => settled,
        };
        if !settled {
            watch.note();
            // The last two rooms can be removed at once, neither being the
            // last when it was asked for.
            let removed = watch.last_room.as_ref().and_then(|room| room.reason)
                == Some(SpeakerRemovalReason::UserRemoved);
            self.end(
                cast,
                if removed {
                    EndReason::Stopped
                } else {
                    EndReason::RoomsLost
                },
            );
        }
    }

    /// Takes the leading room out of the cast if it has stopped, which core
    /// records and leaves to each client. The speaker is asked, as a report can
    /// be from before the cast, and asked again at each look until it answers:
    /// a stopped one reports nothing more.
    async fn check_leader(&self, cast: &Cast, watch: &mut RoomWatch, sessions: &[PlaybackSession]) {
        let Some(ip) = sessions
            .iter()
            .find(|session| session.role == GroupRole::Coordinator)
            .map(|session| session.speaker_ip.as_str())
        else {
            return;
        };
        let since = match &watch.leader {
            Some((leader, since)) if leader == ip => *since,
            _ => {
                watch.leader = Some((ip.to_string(), Instant::now()));
                watch.denied = None;
                return;
            }
        };
        let sonos = &self.services.sonos_state;
        if since.elapsed() < LEADER_GRACE
            || sonos.shown_transport_states().get(ip) != Some(&TransportState::Stopped)
        {
            return;
        }
        let reported = sonos.transport_heard_at(ip);
        if reported == watch.denied {
            return;
        }
        let state = tokio::select! {
            biased;
            () = cast.ending.cancelled() => return,
            state = self.services.stream_coordinator.read_leader_transport(ip) => state,
        };
        match state {
            None => {}
            Some(TransportState::Stopped) => {
                log::info!("[AppCast] {ip} has stopped; taking it out of the cast");
                self.take_out(&watch.stream_id, ip, SpeakerRemovalReason::SpeakerStopped)
                    .await;
            }
            Some(_) => watch.denied = reported,
        }
    }

    /// Stops one room of the cast, which plays on in the others.
    async fn take_out(&self, stream_id: &str, speaker_ip: &str, reason: SpeakerRemovalReason) {
        let stopped = self
            .services
            .stream_coordinator
            .stop_playback_speaker(stream_id, speaker_ip, Some(reason))
            .await;
        for ip in stopped {
            self.services
                .speaker_monitor
                .stop_speaker(stream_id, &ip)
                .await;
        }
    }

    /// Stops the capture and the rooms.
    async fn tear_down(&self, stream_id: &str, handle: CaptureHandle) {
        let _ = tokio::task::spawn_blocking(move || handle.stop_and_wait()).await;
        self.services.speaker_monitor.stop_stream(stream_id).await;
        let coordinator = &self.services.stream_coordinator;
        // On quitting the rooms are the shutdown's, which has a time limit.
        let quitting = self.casts.lock().closed;
        if !quitting && coordinator.get_stream(stream_id).is_some() {
            coordinator.remove_stream_async(stream_id).await;
        }
    }

    /// Takes `cast` off the list, with a word on how it ended if it `played`,
    /// and lets go whoever waits for that.
    fn finish(&self, cast: &Cast, played: Option<RoomWatch>) {
        self.change(|casts| {
            casts.casts.retain(|other| other.id != cast.id);
            let (Some(watch), Some(&reason)) = (played, cast.reason.get()) else {
                return;
            };
            if casts.ended.len() == ENDED_KEPT {
                casts.ended.pop_front();
            }
            casts.ended.push_back(AppCastEnded {
                cast_id: cast.id.clone(),
                remember_key: cast.app.remember_key.clone(),
                name: cast.app.name.clone(),
                reason,
                rooms: cast.rooms.lock().playing.clone(),
                last_room: watch.last_room.filter(|_| reason == EndReason::RoomsLost),
            });
        });
        cast.finished.cancel();
    }
}

/// What each room of a start did, or why none was to play.
type Started = Result<Vec<PlaybackResult>, AppCastError>;

/// Where a start is answered.
type Answer = oneshot::Sender<Started>;

/// What the speakers show: the app's name, and no track.
fn metadata(cast: &Cast) -> StreamMetadata {
    StreamMetadata {
        source: Some(cast.app.name.clone()),
        ..Default::default()
    }
}

/// Runs `work` where it may block.
async fn blocking<T, E>(work: impl FnOnce() -> Result<T, E> + Send + 'static) -> Result<T, E>
where
    T: Send + 'static,
    E: From<CaptureError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(CaptureError::Platform(e.to_string()).into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A period in which we have muted the output.
    fn muted() -> Mute {
        let mut mute = Mute::default();
        mute.press(true);
        mute.open();
        mute.carried_out(true, true);
        mute.heed(MuteStanding::Kept);
        assert!(mute.state().on && mute.due().is_none());
        mute
    }

    const NOT_UNDONE: ComputerMute = ComputerMute {
        on: true,
        failed: true,
    };

    #[test]
    fn our_own_unmute_is_not_read_as_someone_elses() {
        let mut mute = muted();
        // Off and on again, with the off carried out in between.
        mute.press(false);
        mute.press(true);
        mute.heed(MuteStanding::Unmuted);
        assert!(mute.state().on);
        mute.carried_out(false, true);
        assert_eq!(mute.due().map(|(muted, _)| muted), Some(true));
    }

    #[test]
    fn a_mute_that_cannot_be_undone_shows_until_it_is_and_is_no_wish() {
        let mut mute = muted();
        mute.press(false);
        mute.carried_out(false, false);
        mute.heed(MuteStanding::StillMuted);
        assert_eq!(mute.state(), NOT_UNDONE);

        // The casts end, and it is refused once more.
        mute.close();
        mute.heed(MuteStanding::StillMuted);
        assert_eq!(mute.state(), NOT_UNDONE);
        mute.press(false);
        assert!(mute.due().is_some_and(|(muted, _)| !muted), "tried again");
        mute.carried_out(false, false);
        mute.open();
        assert!(mute.due().is_none(), "the next cast does not mute");
        assert_eq!(mute.state(), NOT_UNDONE);
        mute.heed(MuteStanding::Off);
        assert_eq!(mute.state(), ComputerMute::default());
    }

    #[test]
    fn after_changes_that_took_too_long_the_output_tells_how_it_is() {
        for (standing, shown) in [
            (MuteStanding::Off, ComputerMute::default()),
            (MuteStanding::Kept, NOT_UNDONE),
            (MuteStanding::StillMuted, NOT_UNDONE),
        ] {
            let mut mute = Mute::default();
            mute.open();
            mute.press(true);
            mute.press(false);
            mute.carried_out(true, false);
            mute.carried_out(false, false);
            mute.heed(standing);
            assert_eq!(mute.state(), shown, "{standing:?}");
        }
    }

    #[test]
    fn a_mute_left_when_the_casts_end_shows_with_the_switch_on_too() {
        let mut mute = muted();
        mute.close();
        assert!(!mute.state().failed, "being put back");
        mute.heed(MuteStanding::StillMuted);
        assert_eq!(mute.state(), NOT_UNDONE);
        // The next cast is to be muted, and is.
        mute.open();
        mute.carried_out(true, true);
        mute.heed(MuteStanding::Kept);
        assert!(mute.state().on && !mute.state().failed);
    }

    #[test]
    fn a_cast_that_starts_does_not_drop_an_unmute_that_is_due() {
        let mut mute = muted();
        mute.close();
        mute.heed(MuteStanding::StillMuted);
        mute.press(false);
        mute.open();
        assert!(mute.due().is_some_and(|(muted, _)| !muted));
    }

    #[test]
    fn a_mute_being_put_back_as_the_casts_end_is_no_failure() {
        let mut mute = muted();
        mute.press(false);
        mute.close();
        mute.heed(MuteStanding::Kept);
        assert_eq!(mute.state(), ComputerMute::default());
    }

    #[test]
    fn a_change_that_a_newer_press_overtook_says_nothing_of_it() {
        let mut mute = muted();
        mute.press(false);
        mute.press(true);
        mute.carried_out(false, false);
        assert!(!mute.state().failed && mute.wanted && mute.due().is_some());
    }
}
