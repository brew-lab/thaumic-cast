//! The casts of apps on this computer, end to end against the fake household:
//! how each starts, what ends it, that nothing of it is left behind, and that
//! none of them disturbs another.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::net::TcpSocket;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::app_cast::{
    AppCast, AppCastEnded, AppCastError, AppCastPhase, AppCastRequest, AppCastStarted, AppCasts,
    AppCastsState, CastRoom, ComputerMute, EndReason, LastRoom,
};
use crate::capture::CaptureError;
use crate::error::ErrorCode;
use crate::events::{SpeakerRemovalReason, StreamEvent};
use crate::model::DriftMode;
use crate::services::{GroupRole, PlaybackResult};
use crate::sonos::types::TransportState;

use super::fake_desk::{FakeDesk, Sound, APPS};
use super::fake_sonos::Failure;
use super::harness::{both_routes, eventually, within, TestSystem, TestSystemBuilder};
use super::released_log::ReleasedLog;

const SPOTIFY: &str = "Spotify:1";
const VLC: &str = "VLC:1";
const FIREFOX: &str = "Firefox:1";

const JOIN: &str = "SetAVTransportURI";
const LEAVE: &str = "BecomeCoordinatorOfStandaloneGroup";

type Started = Result<AppCastStarted, AppCastError>;

/// A household, and the computer that casts to it.
struct Rig {
    sys: TestSystem,
    desk: Arc<FakeDesk>,
    casts: Arc<AppCasts>,
}

impl Rig {
    /// Rooms Kitchen, Office and Den, each on its own.
    async fn new() -> Self {
        Self::from(TestSystem::builder().speakers(["Kitchen", "Office", "Den"])).await
    }

    async fn from(builder: TestSystemBuilder) -> Self {
        Self::with_apps(builder, APPS).await
    }

    async fn with_apps(builder: TestSystemBuilder, apps: &[&str]) -> Self {
        let sys = builder.build().await;
        let desk = FakeDesk::new(&sys.fake, apps);
        let casts = desk.app_casts(&sys);
        casts.list().await.expect("a list");
        Self { sys, desk, casts }
    }

    fn rooms(&self, names: &[&str]) -> Vec<CastRoom> {
        names
            .iter()
            .map(|name| CastRoom {
                uuid: self.sys.uuid(name),
                ip: self.sys.ip(name),
            })
            .collect()
    }

    fn request(&self, app: &str, names: &[&str]) -> AppCastRequest {
        AppCastRequest {
            app_id: app.into(),
            rooms: self.rooms(names),
            start_volume: None,
            artwork_url: self.sys.artwork_url(),
            low_delay: false,
        }
    }

    async fn try_start(&self, app: &str, names: &[&str]) -> Started {
        self.casts.start(self.request(app, names)).await
    }

    /// Casts `app` to the rooms, all of which must take it. Returns the cast.
    async fn start(&self, app: &str, names: &[&str]) -> String {
        let started = self.try_start(app, names).await.expect("a start");
        assert!(started.rooms.iter().all(|r| r.success), "{started:?}");
        assert!(self.is_casting(&started.cast_id));
        started.cast_id
    }

    /// Starts without waiting for the answer.
    fn start_soon(&self, app: &str, names: &[&str]) -> JoinHandle<Started> {
        let (casts, request) = (Arc::clone(&self.casts), self.request(app, names));
        tokio::spawn(async move { casts.start(request).await })
    }

    /// Starts `app` and returns while it is being opened, with the cast.
    async fn start_held(&self, app: &str, names: &[&str]) -> (String, JoinHandle<Started>) {
        let fake = self.desk.app(app);
        fake.hold_open.store(true, Ordering::SeqCst);
        let before = fake.opened.load(Ordering::SeqCst);
        let start = self.start_soon(app, names);
        eventually(Duration::from_secs(5), "the open", || {
            fake.opened.load(Ordering::SeqCst) > before
        })
        .await;
        (self.cast_of(app).cast_id, start)
    }

    fn let_open(&self, app: &str) {
        self.desk.app(app).hold_open.store(false, Ordering::SeqCst);
    }

    /// Adds rooms to a cast without waiting for the answer.
    fn add_soon(
        &self,
        cast_id: &str,
        names: &[&str],
    ) -> JoinHandle<Result<Vec<PlaybackResult>, AppCastError>> {
        let (casts, cast_id) = (Arc::clone(&self.casts), cast_id.to_string());
        let (rooms, artwork) = (self.rooms(names), self.sys.artwork_url());
        tokio::spawn(async move { casts.add_rooms(&cast_id, &rooms, None, &artwork).await })
    }

    fn stop_soon(&self, cast_id: &str) -> JoinHandle<()> {
        let (casts, cast_id) = (Arc::clone(&self.casts), cast_id.to_string());
        tokio::spawn(async move { casts.stop(&cast_id).await })
    }

    fn state(&self) -> AppCastsState {
        self.casts.watch().borrow().clone()
    }

    fn mute(&self) -> ComputerMute {
        self.state().mute
    }

    fn cast(&self, cast_id: &str) -> Option<AppCast> {
        let casts = self.state().casts;
        casts.into_iter().find(|cast| cast.cast_id == cast_id)
    }

    /// The cast of `app`, which must have one.
    fn cast_of(&self, app: &str) -> AppCast {
        let mut casts = self.state().casts.into_iter();
        casts.find(|cast| cast.app_id == app).expect("a cast")
    }

    fn stream(&self, cast_id: &str) -> String {
        let cast = self.cast(cast_id).expect("a cast");
        cast.stream_id.expect("a stream")
    }

    fn is_casting(&self, cast_id: &str) -> bool {
        self.cast(cast_id)
            .is_some_and(|cast| cast.phase == AppCastPhase::Casting)
    }

    async fn wait_for(&self, what: &str, is: impl FnMut(&AppCastsState) -> bool) {
        let mut state = self.casts.watch();
        let found = tokio::time::timeout(Duration::from_secs(10), state.wait_for(is)).await;
        assert!(found.is_ok(), "{what} not reached: {:?}", self.state());
    }

    /// Waits until `cast_id` is being stopped.
    async fn stopping(&self, cast_id: &str) {
        self.wait_for("stopping", |state| {
            let mut casts = state.casts.iter();
            casts.any(|c| c.cast_id == cast_id && c.phase == AppCastPhase::Stopping)
        })
        .await;
    }

    /// Waits until `cast_id` has gone.
    async fn gone(&self, cast_id: &str) {
        self.wait_for("the end", |state| {
            state.casts.iter().all(|cast| cast.cast_id != cast_id)
        })
        .await;
    }

    /// Waits for the end of a cast that played. With no other left, checks
    /// that nothing is left behind.
    async fn ended(&self, cast_id: &str) -> AppCastEnded {
        self.gone(cast_id).await;
        let state = self.state();
        if state.casts.is_empty() {
            self.assert_nothing_left();
        }
        let mut ended = state.ended.into_iter();
        let ended = ended.find(|ended| ended.cast_id == cast_id);
        let ended = ended.expect("a word of the end");
        assert!(!ended.rooms.is_empty());
        ended
    }

    fn assert_nothing_left(&self) {
        assert!(!self.desk.is_muted(), "{:?}", self.desk.done());
        assert!(!self.desk.is_capturing());
        for stream_id in self.streams() {
            assert!(self.sys.coordinator().get_stream(&stream_id).is_none());
            assert!(self.rooms_of(&stream_id).is_empty());
            for speaker in self.sys.fake.speakers() {
                let plays = speaker.transport_state() == TransportState::Playing
                    && speaker.current_uri().contains(&stream_id);
                assert!(!plays, "{} still plays", speaker.name);
            }
        }
    }

    /// The names of the rooms that play `stream_id`, in order.
    fn rooms_of(&self, stream_id: &str) -> Vec<String> {
        let sessions = self.sys.sessions().into_iter();
        let mut rooms: Vec<String> = sessions
            .filter(|session| session.stream_id == stream_id)
            .map(|session| self.sys.fake.speaker_at(&session.speaker_ip).name.clone())
            .collect();
        rooms.sort();
        rooms
    }

    /// The streams of this app's casts so far, by who may not know them.
    fn streams(&self) -> Vec<String> {
        let probe = self
            .sys
            .services
            .ws_manager
            .register(SocketAddr::from((Ipv4Addr::LOCALHOST, 1)), None);
        self.sys
            .events
            .stream_events()
            .into_iter()
            .filter_map(|event| match event {
                StreamEvent::Created { stream_id, .. } => Some(stream_id),
                _ => None,
            })
            .filter(|id| probe.stream_is_owned_by_other(id))
            .collect()
    }

    /// What the room `name` was told to change since `seq`.
    fn told_since(&self, seq: usize, name: &str) -> Vec<String> {
        let ip = self.sys.ip(name);
        let calls = self.sys.fake.calls_since(seq).into_iter();
        calls
            .filter(|call| call.speaker_ip == ip && !call.is_gena())
            .filter(|call| !call.action.starts_with("Get"))
            .map(|call| call.action)
            .collect()
    }

    /// Waits until a speaker is asked for `action`.
    async fn wait_for_call(&self, seq: usize, action: &str) {
        let asked = |call: &super::fake_sonos::Call| call.action == action;
        self.sys.fake.wait_for_call(seq, asked).await;
    }

    /// Makes the speaker in room `name` take `millis` over `action`.
    fn slow(&self, name: &str, action: &str, millis: u64) {
        let slow = Failure::Delay(Duration::from_millis(millis));
        self.sys.fake.fail(&self.sys.ip(name), action, slow);
    }

    fn asked_for_transport(&self, name: &str) -> usize {
        let calls = self.sys.fake.calls_for(&self.sys.ip(name));
        calls
            .iter()
            .filter(|call| call.action == "GetTransportInfo")
            .count()
    }

    /// Core hears `name` say it is stopped, whatever it does.
    fn hear_stopped(&self, name: &str) {
        self.sys
            .services
            .sonos_state
            .record_transport_state(&self.sys.ip(name), TransportState::Stopped);
    }

    /// The room that leads `stream_id`.
    fn leader(&self, stream_id: &str) -> String {
        let sessions = self.sys.sessions();
        let leader = sessions
            .iter()
            .find(|s| s.stream_id == stream_id && s.role == GroupRole::Coordinator);
        let ip = &leader.expect("a leader").speaker_ip;
        self.sys.fake.speaker_at(ip).name.clone()
    }
}

/// Ends what still plays. A test can use several rigs in turn, all on its one
/// thread, and streams left running to nobody took so much of it on a busy
/// machine that the next rig's speakers did not answer in time.
impl Drop for Rig {
    fn drop(&mut self) {
        self.casts.close();
        let streams = self.sys.coordinator().stream_registry();
        for stream_id in streams.list_stream_ids() {
            streams.remove_stream(&stream_id);
        }
    }
}

/// Runs `work`, which must not wait for an app that is held: the fake holds
/// one for longer than this allows.
async fn promptly<T>(work: impl Future<Output = T>) -> T {
    let done = tokio::time::timeout(Duration::from_secs(5), work).await;
    done.expect("an answer without waiting for the app")
}

/// Long enough for every cast to have been looked at.
async fn a_look() {
    tokio::time::sleep(Duration::from_millis(1300)).await;
}

// ── Several casts ──────────────────────────────────────────────────────────

/// Proves: whatever ends one of two casts, the other's rooms are told nothing
/// and its session, its capture and the mute stay as they were.
#[tokio::test]
async fn the_end_of_one_cast_leaves_the_other_alone() {
    type End = fn(&Rig);
    let ends: [(&str, EndReason, End); 3] = [
        (
            "stopped by a speaker that hangs",
            EndReason::Stopped,
            |rig| {
                let ip = rig.sys.ip("Kitchen");
                rig.sys.fake.fail(&ip, "Stop", Failure::Hang);
                rig.stop_soon(&rig.cast_of(SPOTIFY).cast_id);
            },
        ),
        ("the app exits", EndReason::AppClosed, |rig| {
            rig.desk.app(SPOTIFY).exit();
        }),
        ("the capture fails", EndReason::CaptureFailed, |rig| {
            rig.desk.app(SPOTIFY).end_capture(None);
        }),
    ];
    for (what, reason, end) in ends {
        within(what, async {
            let builder = TestSystem::builder().soap_timeout(Duration::from_secs(2));
            let rig = Rig::from(builder.speakers(["Kitchen", "Office"])).await;
            rig.casts.set_mute(true).await;
            let spotify = rig.start(SPOTIFY, &["Kitchen"]).await;
            let vlc = rig.start(VLC, &["Office"]).await;
            let stream = rig.stream(&vlc);
            assert_ne!(stream, rig.stream(&spotify));
            let order: Vec<String> = rig.state().casts.into_iter().map(|c| c.app_id).collect();
            assert_eq!(order, [SPOTIFY, VLC]);

            let seq = rig.sys.fake.next_seq();
            end(&rig);
            assert_eq!(rig.ended(&spotify).await.reason, reason);
            a_look().await;
            assert!(rig.is_casting(&vlc) && !rig.desk.app(SPOTIFY).is_capturing());
            assert!(rig.cast(&vlc).unwrap().sounding);
            assert_eq!(rig.rooms_of(&stream), ["Office"]);
            assert!(rig.told_since(seq, "Office").is_empty());
            assert_eq!(rig.desk.mute_calls(), ["muted"]);

            rig.casts.stop(&vlc).await;
            rig.ended(&vlc).await;
            assert_eq!(rig.desk.mute_calls(), ["muted", "put back"]);
        })
        .await;
    }
}

/// Proves: an app has one cast at a time, whether that is starting, playing or
/// being stopped, and two running copies are two apps.
#[tokio::test]
async fn an_app_is_cast_once() {
    within("the same app twice", async {
        let rig = Rig::new().await;
        let (first, start) = rig.start_held(SPOTIFY, &["Kitchen"]).await;
        let again = || async { rig.try_start(SPOTIFY, &["Office"]).await.unwrap_err() };
        assert_eq!(again().await, AppCastError::AlreadyCasting);
        rig.let_open(SPOTIFY);
        assert_eq!(start.await.unwrap().unwrap().cast_id, first);
        assert_eq!(again().await, AppCastError::AlreadyCasting);

        rig.slow("Kitchen", "Stop", 600);
        let stop = rig.stop_soon(&first);
        rig.stopping(&first).await;
        assert_eq!(again().await, AppCastError::AlreadyCasting);
        stop.await.unwrap();
        assert_ne!(rig.start(SPOTIFY, &["Office"]).await, first);

        rig.start(FIREFOX, &["Kitchen"]).await;
        rig.start("Firefox:2", &["Den"]).await;
        assert_eq!(rig.state().casts.len(), 3);
    })
    .await;
}

/// Proves: two starts may overlap, and one that fails leaves the other be.
#[tokio::test]
async fn two_starts_at_once_both_play() {
    within("two starts", async {
        let rig = Rig::new().await;
        let (a, b) = tokio::join!(
            rig.try_start(SPOTIFY, &["Kitchen"]),
            rig.try_start(VLC, &["Office", "Den"]),
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!(a.rooms.iter().chain(&b.rooms).all(|r| r.success));
        assert_eq!(rig.rooms_of(&rig.stream(&a.cast_id)), ["Kitchen"]);
        assert_eq!(rig.rooms_of(&rig.stream(&b.cast_id)), ["Den", "Office"]);
    })
    .await;

    within("one fails", async {
        let rig = Rig::new().await;
        let refused = Failure::Fault(402);
        let kitchen = rig.sys.ip("Kitchen");
        rig.sys.fake.fail(&kitchen, "SetAVTransportURI", refused);
        let (a, b) = tokio::join!(
            rig.try_start(SPOTIFY, &["Kitchen"]),
            rig.try_start(VLC, &["Office"]),
        );
        assert!(a.unwrap().rooms.iter().all(|r| !r.success));
        a_look().await;
        assert!(rig.is_casting(&b.unwrap().cast_id));
        assert_eq!(rig.state().casts.len(), 1);
        assert!(rig.state().ended.is_empty());
    })
    .await;
}

/// Proves: a start stopped while it waits behind another takes no room from a
/// third cast.
#[tokio::test]
async fn a_start_stopped_in_the_queue_takes_no_room() {
    within("queued start", async {
        let rig = Rig::new().await;
        let firefox = rig.start(FIREFOX, &["Den"]).await;
        rig.slow("Kitchen", "SetAVTransportURI", 800);
        let seq = rig.sys.fake.next_seq();
        let first = rig.start_soon(SPOTIFY, &["Kitchen"]);
        rig.wait_for_call(seq, "SetAVTransportURI").await;
        let queued = rig.start_soon(VLC, &["Den"]);
        rig.wait_for("a stream", |state| {
            let mut casts = state.casts.iter();
            casts.any(|c| c.app_id == VLC && c.stream_id.is_some())
        })
        .await;
        rig.casts.stop(&rig.cast_of(VLC).cast_id).await;

        assert_eq!(queued.await.unwrap().unwrap_err(), AppCastError::Stopped);
        assert!(first.await.unwrap().unwrap().rooms[0].success);
        assert!(rig.told_since(seq, "Den").is_empty());
        a_look().await;
        assert_eq!(rig.rooms_of(&rig.stream(&firefox)), ["Den"]);
    })
    .await;
}

/// A newer cast that takes `rooms`: another app's, or a client's. Returns its
/// stream.
async fn take(rig: &Rig, by_a_client: bool, rooms: &[&str]) -> String {
    if by_a_client {
        let stream = rig.sys.new_stream();
        let taken = rig.sys.start_rooms(&stream, rooms, None).await;
        assert!(taken.iter().all(|r| r.success), "{taken:?}");
        stream
    } else {
        rig.stream(&rig.start(VLC, rooms).await)
    }
}

async fn taking_every_room_ends_the_cast(by_a_client: bool) {
    for rooms in [&["Kitchen"][..], &["Kitchen", "Office"]] {
        within("every room taken", async {
            let rig = Rig::new().await;
            let older = rig.start(SPOTIFY, rooms).await;
            let newer = take(&rig, by_a_client, rooms).await;
            let ended = rig.ended(&older).await;
            assert_eq!(ended.reason, EndReason::RoomsLost);
            let last = ended.last_room.expect("the last room");
            assert_eq!(last.reason, Some(SpeakerRemovalReason::SpeakerTakenOver));
            assert_eq!(rig.rooms_of(&newer), rooms, "the newer plays on");
        })
        .await;
    }
}

/// Proves: another app's cast that takes every room of one ends it, which
/// nothing else would.
#[tokio::test]
async fn another_app_that_takes_every_room_ends_the_cast() {
    taking_every_room_ends_the_cast(false).await;
}

/// Proves: the same of a client's cast.
#[tokio::test]
async fn a_client_that_takes_every_room_ends_the_cast() {
    taking_every_room_ends_the_cast(true).await;
}

/// Proves: a cast whose leader another takes, an app's or a client's, plays on
/// in the room it keeps.
#[tokio::test]
async fn a_cast_that_loses_its_leader_plays_on() {
    for by_a_client in [false, true] {
        within("the leader taken", async {
            let rig = Rig::new().await;
            let older = rig.start(SPOTIFY, &["Kitchen", "Office"]).await;
            let stream = rig.stream(&older);
            let leader = rig.leader(&stream);
            take(&rig, by_a_client, &[&leader]).await;
            a_look().await;
            assert!(rig.is_casting(&older));
            assert_eq!(rig.rooms_of(&stream).len(), 1);
            assert!(!rig.rooms_of(&stream).contains(&leader));
        })
        .await;
    }
}

/// Proves: an app's cast gets the room it names from a client's.
#[tokio::test]
async fn an_app_takes_a_clients_room() {
    within("ours takes a client's", async {
        let rig = Rig::new().await;
        let other = take(&rig, true, &["Kitchen"]).await;
        let ours = rig.start(SPOTIFY, &["Kitchen"]).await;
        assert!(rig.rooms_of(&other).is_empty());
        a_look().await;
        assert!(rig.is_casting(&ours));
    })
    .await;
}

/// Proves: a room whose old partner plays in another cast stays alone and
/// silent when its own cast stops.
#[tokio::test]
async fn a_stopped_room_does_not_join_its_old_partners_cast() {
    within("old partners", async {
        let builder = TestSystem::builder().speakers(["Kitchen", "Office"]);
        let rig = Rig::from(builder.groups(&[&["Kitchen", "Office"]])).await;
        let spotify = rig.start(SPOTIFY, &["Kitchen"]).await;
        let vlc = rig.start(VLC, &["Office"]).await;
        rig.casts.stop(&spotify).await;
        assert_eq!(rig.sys.fake.coordinator_name_of("Kitchen"), "Kitchen");
        assert_eq!(rig.sys.fake.coordinator_name_of("Office"), "Office");
        a_look().await;
        assert!(rig.is_casting(&vlc));
    })
    .await;
}

/// Proves: with one place left on the server, two starts at once give one
/// cast, and the other says why not.
#[tokio::test]
async fn the_servers_limit_holds_for_two_starts() {
    within("limit", async {
        let rig = Rig::new().await;
        let most = rig
            .sys
            .app_state
            .config
            .read()
            .streaming
            .max_concurrent_streams;
        for _ in 1..most {
            rig.sys.new_stream();
        }
        let (_, a) = rig.start_held(SPOTIFY, &["Kitchen"]).await;
        let (_, b) = rig.start_held(VLC, &["Office"]).await;
        rig.let_open(SPOTIFY);
        rig.let_open(VLC);
        let results = [a.await.unwrap(), b.await.unwrap()];
        let (started, refused): (Vec<_>, Vec<_>) = results.into_iter().partition(Result::is_ok);
        assert_eq!(started.len(), 1);
        assert_eq!(
            refused[0].as_ref().unwrap_err(),
            &AppCastError::TooManyCasts
        );
        assert_eq!(rig.state().casts.len(), 1);

        let refused = rig.try_start(FIREFOX, &["Den"]).await.unwrap_err();
        assert_eq!(refused.code(), "too_many_casts");
        assert_eq!(rig.desk.app(FIREFOX).opened.load(Ordering::SeqCst), 0);
    })
    .await;
}

/// Proves: "Stop all casts" stops this app's with the others, counts each
/// once, and stops one that has no stream yet.
#[tokio::test]
async fn stop_all_stops_every_cast_and_counts_each_once() {
    within("stop all", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        let playing = rig.start(SPOTIFY, &["Kitchen"]).await;
        let other = rig.sys.new_stream();
        rig.sys.start_rooms(&other, &["Office"], None).await;
        let (starting, start) = rig.start_held(VLC, &["Den"]).await;

        let casts = Arc::clone(&rig.casts);
        let stop = tokio::spawn(async move { casts.stop_all(None).await });
        rig.gone(&starting).await;
        assert!(!rig.desk.is_muted(), "the sound is back at once");
        assert_eq!(stop.await.unwrap().stopped, 2);
        rig.let_open(VLC);
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::Stopped);
        assert!(rig.state().casts.is_empty());
        assert_eq!(rig.ended(&playing).await.reason, EndReason::Stopped);
        assert_eq!(rig.sys.coordinator().stream_count(), 0);
        assert_eq!(rig.desk.mute_calls(), ["muted", "put back"]);
    })
    .await;
}

/// Proves: quitting refuses new casts, gives the sound back and leaves the
/// rooms to the shutdown, which keeps to its time with a speaker that never
/// answers and a start still in the queue.
#[tokio::test]
async fn quitting_ends_every_cast_in_time() {
    within("quit", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        let casts = [
            rig.start(SPOTIFY, &["Kitchen"]).await,
            rig.start(VLC, &["Office"]).await,
        ];
        let (_, queued) = rig.start_held(FIREFOX, &["Den"]).await;
        let kitchen = rig.sys.ip("Kitchen");
        rig.sys.fake.fail(&kitchen, "Stop", Failure::Hang);
        rig.casts.close();
        assert_eq!(rig.desk.done().last().unwrap(), "settled");
        rig.casts.close();
        assert!(!rig.desk.is_muted());
        rig.let_open(FIREFOX);
        let refused = rig.try_start("Firefox:2", &["Den"]).await;
        assert_eq!(refused.unwrap_err(), AppCastError::NotReady);

        let began = Instant::now();
        rig.sys.services.shutdown().await;
        let took = began.elapsed();
        assert!(took < Duration::from_secs(6), "{took:?}");
        assert_eq!(queued.await.unwrap().unwrap_err(), AppCastError::Stopped);
        // The speaker, never told, plays what it holds and runs dry.
        rig.wait_for("the end", |state| state.casts.is_empty())
            .await;
        let ended = rig.state().ended;
        let all_stopped = ended.iter().all(|e| e.reason == EndReason::Stopped);
        assert!(ended.len() == casts.len() && all_stopped, "{ended:?}");
        assert_eq!(rig.sys.coordinator().stream_count(), 0);
    })
    .await;
}

/// Proves: a sleep of over 30 s ends every cast, each with its own word, and a
/// shorter one ends none.
#[tokio::test]
async fn a_long_sleep_ends_every_cast() {
    // Not `within`: its own time limit would pass with the sleep.
    let rig = Rig::new().await;
    let spotify = rig.start(SPOTIFY, &["Kitchen"]).await;
    let vlc = rig.start(VLC, &["Office"]).await;
    a_look().await;
    tokio::time::advance(Duration::from_secs(28)).await;
    a_look().await;
    assert!(rig.is_casting(&spotify) && rig.is_casting(&vlc));
    tokio::time::advance(Duration::from_secs(31)).await;
    assert_eq!(rig.ended(&spotify).await.reason, EndReason::Slept);
    assert_eq!(rig.ended(&vlc).await.reason, EndReason::Slept);
}

/// Proves: the last ten casts that ended are told of, oldest first, until
/// their app is cast again.
#[tokio::test]
async fn the_last_ends_are_kept() {
    within("ends", async {
        let names = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K"];
        let builder = TestSystem::builder().speakers(["Kitchen", "Office"]);
        let rig = Rig::with_apps(builder, &names).await;
        for name in names {
            let cast_id = rig.start(&format!("{name}:1"), &["Kitchen"]).await;
            rig.casts.stop(&cast_id).await;
        }
        let told = || {
            let ended = rig.state().ended.into_iter();
            ended.map(|e| e.name).collect::<Vec<_>>()
        };
        assert_eq!(told(), names[1..]);
        rig.start("C:1", &["Kitchen"]).await;
        assert_eq!(told().len(), 9);
        assert!(!told().contains(&"C".to_string()));
    })
    .await;
}

/// Proves: a command that names a cast that has gone changes nothing in those
/// that play.
#[tokio::test]
async fn a_command_for_a_cast_that_has_gone_changes_nothing() {
    within("an old cast", async {
        let rig = Rig::new().await;
        let old = rig.start(SPOTIFY, &["Kitchen"]).await;
        rig.casts.stop(&old).await;
        let now = rig.start(SPOTIFY, &["Kitchen"]).await;
        let seq = rig.sys.fake.next_seq();
        let kitchen = rig.sys.ip("Kitchen");
        let (casts, office) = (&rig.casts, rig.rooms(&["Office"]));
        let added = casts.add_rooms(&old, &office, None, "").await;
        assert_eq!(added.unwrap_err(), AppCastError::NoCast);
        let removed = casts.remove_room(&old, &kitchen).await;
        assert_eq!(removed.unwrap_err(), AppCastError::NoCast);
        casts.stop(&old).await;
        assert!(rig.is_casting(&now));
        for room in ["Kitchen", "Office"] {
            assert!(rig.told_since(seq, room).is_empty());
        }
    })
    .await;
}

// ── The mute ───────────────────────────────────────────────────────────────

/// Proves: the wish outlives the casts, and a cast that ends while another
/// starts does not give the sound back, unless that start then fails.
#[tokio::test]
async fn the_mute_lasts_from_the_first_cast_to_the_last() {
    within("mute", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        assert!(rig.mute().on && !rig.desk.is_muted(), "nothing plays yet");
        let spotify = rig.start(SPOTIFY, &["Kitchen"]).await;
        eventually(Duration::from_secs(5), "the mute", || rig.desk.is_muted()).await;

        let (vlc, start) = rig.start_held(VLC, &["Office"]).await;
        rig.casts.stop(&spotify).await;
        assert!(rig.desk.is_muted());
        rig.desk.app(VLC).refuse_open(CaptureError::AppGone);
        rig.let_open(VLC);
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::AppGone);
        rig.gone(&vlc).await;
        assert!(!rig.desk.is_muted());
        assert!(rig.mute().on, "the next cast mutes again");
        assert_eq!(rig.desk.mute_calls(), ["muted", "put back"]);

        let spotify = rig.start(SPOTIFY, &["Kitchen"]).await;
        eventually(Duration::from_secs(5), "the mute", || rig.desk.is_muted()).await;
        rig.casts.stop(&spotify).await;
        assert_eq!(
            rig.desk.mute_calls(),
            ["muted", "put back", "muted", "put back"]
        );
    })
    .await;
}

/// Proves: a computer the user has muted stays muted, whether that was before
/// or during the casts and whatever the switch says, which shows only the wish.
#[tokio::test]
async fn a_mute_of_the_users_stays() {
    for before in [true, false] {
        within("the user's mute", async {
            let rig = Rig::new().await;
            if before {
                rig.desk.press_mute_key(true);
                rig.casts.set_mute(true).await;
            }
            assert_eq!(rig.mute().on, before);
            let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
            rig.desk.press_mute_key(true);
            a_look().await;
            assert_eq!(rig.mute().on, before);
            rig.casts.set_mute(true).await;
            rig.casts.set_mute(false).await;
            assert!(rig.desk.is_muted(), "not ours to undo");
            assert!(!rig.mute().on);
            rig.casts.set_mute(before).await;
            rig.casts.stop(&cast).await;
            assert!(rig.desk.is_muted(), "not ours to undo");
            assert_eq!(rig.mute().on, before, "the wish, with nothing cast");
        })
        .await;
    }
}

/// Proves: unmuting by key ends the wish, so a later cast does not mute.
#[tokio::test]
async fn unmuting_by_key_ends_the_wish() {
    within("the mute key", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        eventually(Duration::from_secs(5), "the mute", || rig.desk.is_muted()).await;
        // Until the mute is noted as ours, a change is not read as the user's.
        a_look().await;
        rig.desk.press_mute_key(false);
        rig.wait_for("the key", |state| !state.mute.on).await;
        rig.casts.stop(&cast).await;
        assert!(!rig.mute().on, "the wish, with nothing cast");
        rig.start(VLC, &["Office"]).await;
        a_look().await;
        assert!(!rig.desk.is_muted());
        assert_eq!(rig.desk.mute_calls(), ["muted", "put back"]);
    })
    .await;
}

/// Proves: of two quick presses the last wins, and the switch never shows
/// anything but the wish on the way there.
#[tokio::test]
async fn the_last_press_wins() {
    within("two presses", async {
        let rig = Rig::new().await;
        rig.start(SPOTIFY, &["Kitchen"]).await;
        let shown = Arc::new(Mutex::new(vec![rig.mute().on]));
        let (mut state, log) = (rig.casts.watch(), Arc::clone(&shown));
        tokio::spawn(async move {
            while state.changed().await.is_ok() {
                log.lock().push(state.borrow_and_update().mute.on);
            }
        });

        rig.desk.hold_mute.store(true, Ordering::SeqCst);
        let press = |on| {
            let casts = Arc::clone(&rig.casts);
            tokio::spawn(async move { casts.set_mute(on).await })
        };
        let first = press(true);
        rig.wait_for("on", |state| state.mute.on).await;
        let second = press(false);
        rig.wait_for("off", |state| !state.mute.on).await;
        let third = press(true);
        rig.wait_for("on again", |state| state.mute.on).await;
        rig.desk.hold_mute.store(false, Ordering::SeqCst);
        for press in [first, second, third] {
            press.await.unwrap();
        }
        assert!(rig.desk.is_muted() && rig.mute().on);
        a_look().await;
        rig.casts.set_mute(false).await;
        assert!(!rig.desk.is_muted() && !rig.mute().on);

        a_look().await;
        let mut shown = shown.lock().clone();
        shown.dedup();
        assert_eq!(shown, [false, true, false, true, false]);
    })
    .await;
}

/// Proves: a mute still on its way when the casts end does nothing.
#[tokio::test]
async fn a_mute_that_comes_too_late_does_nothing() {
    within("a late mute", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        rig.desk.hold_mute.store(true, Ordering::SeqCst);
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        let stop = rig.stop_soon(&cast);
        rig.stopping(&cast).await;
        rig.desk.hold_mute.store(false, Ordering::SeqCst);
        stop.await.unwrap();
        rig.ended(&cast).await;
        assert_eq!(rig.desk.mute_calls(), ["put back"]);
        assert_eq!(
            rig.mute(),
            ComputerMute {
                on: true,
                failed: false
            }
        );
    })
    .await;
}

/// Proves: a refusal shows in the state, pressed or not, ends the wish and
/// leaves the casts playing; the next press or the end of the casts clears it.
#[tokio::test]
async fn a_refused_mute_is_shown() {
    let refused = ComputerMute {
        on: false,
        failed: true,
    };
    within("refused", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        rig.desk.mute_refused.store(true, Ordering::SeqCst);
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        rig.wait_for("the refusal", |state| state.mute == refused)
            .await;

        rig.casts.set_mute(true).await;
        assert_eq!(rig.mute(), refused);
        assert!(rig.is_casting(&cast));
        rig.desk.mute_refused.store(false, Ordering::SeqCst);
        rig.casts.set_mute(true).await;
        assert!(rig.mute().on && !rig.mute().failed);

        rig.casts.set_mute(false).await;
        rig.desk.mute_refused.store(true, Ordering::SeqCst);
        rig.casts.set_mute(true).await;
        assert_eq!(rig.mute(), refused);

        // The output changes to one that cannot be muted, with nobody pressing.
        rig.desk.mute_refused.store(false, Ordering::SeqCst);
        rig.casts.set_mute(true).await;
        assert!(rig.mute().on);
        rig.desk.use_unmutable_output();
        rig.wait_for("the refusal", |state| state.mute == refused)
            .await;
        rig.casts.stop(&cast).await;
        assert_eq!(rig.mute(), ComputerMute::default());
    })
    .await;
}

/// Proves: a refused unmute leaves the switch on, so that the next press asks
/// for it again, also once the casts have ended.
#[tokio::test]
async fn a_refused_unmute_leaves_the_switch_on() {
    let refused = ComputerMute {
        on: true,
        failed: true,
    };
    within("a refused unmute", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        rig.casts.set_mute(true).await;
        rig.desk.mute_refused.store(true, Ordering::SeqCst);
        rig.casts.set_mute(false).await;
        assert!(rig.desk.is_muted());
        assert_eq!(rig.mute(), refused);

        rig.desk.mute_refused.store(false, Ordering::SeqCst);
        rig.casts.set_mute(false).await;
        assert!(!rig.desk.is_muted());
        assert_eq!(rig.mute(), ComputerMute::default());

        rig.casts.set_mute(true).await;
        rig.desk.mute_refused.store(true, Ordering::SeqCst);
        rig.casts.set_mute(false).await;
        assert_eq!(rig.mute(), refused);

        // The casts end, and it is refused once more: still shown, still to be
        // had by a press.
        rig.casts.stop(&cast).await;
        assert!(rig.desk.is_muted());
        assert_eq!(rig.mute(), refused);
        rig.desk.mute_refused.store(false, Ordering::SeqCst);
        rig.casts.set_mute(false).await;
        assert!(!rig.desk.is_muted());
        assert_eq!(rig.mute(), ComputerMute::default());
    })
    .await;
}

// ── One cast ───────────────────────────────────────────────────────────────

both_routes! {
    /// Proves: an app is cast to two rooms and stopped, in the order that
    /// gives this computer its sound back first and leaves the speakers last.
    async fn two_rooms_start_and_stop(route) {
        within("start and stop", async {
            let builder = TestSystem::builder().speakers(["Kitchen", "Office"]);
            let rig = Rig::from(builder.route(route)).await;
            rig.casts.set_mute(true).await;
            let cast = rig.start(SPOTIFY, &["Kitchen", "Office"]).await;
            eventually(Duration::from_secs(5), "the mute", || rig.desk.is_muted()).await;
            assert_eq!(rig.sys.sessions().len(), 2);

            let stop = rig.sys.fake.next_seq();
            rig.casts.stop(&cast).await;
            let ended = rig.ended(&cast).await;
            assert_eq!(ended.reason, EndReason::Stopped);
            assert_eq!(ended.rooms.len(), 2);
            assert_eq!(ended.last_room, None);
            assert_eq!(rig.sys.fake.grouping().len(), 2, "the rooms are put back");

            assert_eq!(rig.desk.done(), ["muted", "put back", "Spotify stopped"]);
            assert_eq!(rig.desk.first("Spotify stopped"), Some(stop), "a speaker was told first");
        })
        .await;
    }
}

/// Proves: a stop does not wait for an app that is still being opened. It calls
/// no speaker, the start says it was stopped, and the app can be cast again
/// before the first open returns, which then starts nothing.
#[tokio::test]
async fn a_stop_does_not_wait_for_the_app_to_open() {
    within("stop during open", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        let before = rig.sys.fake.next_seq();
        let (cast, start) = rig.start_held(SPOTIFY, &["Kitchen"]).await;
        assert_eq!(rig.cast(&cast).unwrap().phase, AppCastPhase::Starting);

        promptly(rig.casts.stop(&cast)).await;
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::Stopped);
        assert!(rig.state().casts.is_empty() && rig.state().ended.is_empty());
        assert!(rig.desk.mute_calls().is_empty());
        assert_eq!(rig.sys.fake.calls_since(before).len(), 0);

        let (again, start) = rig.start_held(SPOTIFY, &["Kitchen"]).await;
        rig.let_open(SPOTIFY);
        assert_eq!(start.await.unwrap().unwrap().cast_id, again);
        a_look().await;
        assert!(rig.is_casting(&again));
        assert_eq!(rig.streams().len(), 1);
        assert_eq!(rig.desk.app(SPOTIFY).started.load(Ordering::SeqCst), 1);
        rig.casts.stop(&again).await;
        rig.assert_nothing_left();
    })
    .await;
}

/// Proves: a capture that begins only after its cast was stopped is stopped
/// too and its stream removed, with no speaker called.
#[tokio::test]
async fn a_capture_that_begins_after_the_stop_is_undone() {
    within("a late capture", async {
        let rig = Rig::new().await;
        let app = rig.desk.app(SPOTIFY);
        app.hold_start.store(true, Ordering::SeqCst);
        let before = rig.sys.fake.next_seq();
        let start = rig.start_soon(SPOTIFY, &["Kitchen"]);
        eventually(Duration::from_secs(5), "the capture's start", || {
            app.started.load(Ordering::SeqCst) == 1
        })
        .await;

        promptly(rig.casts.stop(&rig.cast_of(SPOTIFY).cast_id)).await;
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::Stopped);
        assert!(rig.state().casts.is_empty() && rig.state().ended.is_empty());
        assert!(rig.streams().is_empty());

        app.hold_start.store(false, Ordering::SeqCst);
        eventually(Duration::from_secs(5), "the late stream's end", || {
            rig.streams().len() == 1 && rig.sys.coordinator().stream_count() == 0
        })
        .await;
        assert_eq!(rig.sys.fake.calls_since(before).len(), 0);
        rig.assert_nothing_left();
    })
    .await;
}

/// Proves: a system that does not let this app hear others is told apart from
/// an app that cannot be captured. No speaker is called, and the next press
/// asks again.
#[tokio::test]
async fn a_cast_that_is_not_permitted_calls_no_speaker() {
    within("not permitted", async {
        let rig = Rig::new().await;
        let app = rig.desk.app(SPOTIFY);
        app.refuse_open(CaptureError::NotPermitted);
        let before = rig.sys.fake.next_seq();
        let refused = rig.try_start(SPOTIFY, &["Kitchen"]).await.unwrap_err();
        assert_eq!(refused, AppCastError::NotPermitted);
        assert_eq!(refused.code(), "not_permitted");
        assert_eq!(rig.state(), AppCastsState::default());
        assert_eq!(rig.sys.fake.calls_since(before).len(), 0);
        rig.assert_nothing_left();

        app.run_again();
        rig.start(SPOTIFY, &["Kitchen"]).await;
    })
    .await;
}

/// Proves: a stop before the first room is given the stream gives it to none.
#[tokio::test]
async fn a_stop_before_the_first_room_plays_nothing() {
    within("stop before the first room", async {
        let rig = Rig::new().await;
        for room in ["Kitchen", "Office", "Den"] {
            rig.slow(room, "GetZoneGroupState", 600);
        }
        let seq = rig.sys.fake.next_seq();
        let start = rig.start_soon(SPOTIFY, &["Kitchen", "Office"]);
        rig.wait_for_call(seq, "GetZoneGroupState").await;
        rig.casts.stop(&rig.cast_of(SPOTIFY).cast_id).await;
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::Stopped);
        assert!(rig.state().ended.is_empty());
        for room in ["Kitchen", "Office"] {
            assert!(rig.told_since(seq, room).is_empty());
        }
        rig.assert_nothing_left();
    })
    .await;
}

/// Proves: a room that joins while the cast is stopped is stopped too, and
/// put back where it was.
#[tokio::test]
async fn a_stop_during_a_join_takes_the_room_back_out() {
    within("stop during a join", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        for room in ["Kitchen", "Office"] {
            let slow = Failure::Delay(Duration::from_millis(600));
            rig.sys.fake.fail_joins(&rig.sys.ip(room), slow);
        }
        let seq = rig.sys.fake.next_seq();
        let start = rig.start_soon(SPOTIFY, &["Kitchen", "Office"]);
        rig.sys
            .fake
            .wait_for_call(seq, |call| {
                call.arg("CurrentURI")
                    .is_some_and(|uri| uri.starts_with("x-rincon:"))
            })
            .await;
        let cast = rig.cast_of(SPOTIFY).cast_id;
        rig.casts.stop(&cast).await;
        let started = start.await.unwrap().expect("a room had begun");
        assert!(started.rooms.iter().any(|r| r.success));
        assert_eq!(rig.ended(&cast).await.reason, EndReason::Stopped);
        assert_eq!(rig.sys.fake.grouping().len(), 3);
        assert!(rig.desk.mute_calls().is_empty());
    })
    .await;
}

/// Proves: a cast no room takes goes with the answer that says so, with this
/// computer never muted, and one that some rooms take goes on in those.
#[tokio::test]
async fn a_cast_needs_one_room() {
    within("failing rooms", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        let (kitchen, refused) = (rig.sys.ip("Kitchen"), Failure::Fault(402));
        rig.sys.fake.fail(&kitchen, "SetAVTransportURI", refused);
        let started = rig.try_start(SPOTIFY, &["Kitchen"]).await.unwrap();
        assert!(!started.rooms[0].success);
        assert!(rig.state().casts.is_empty() && rig.state().ended.is_empty());
        rig.assert_nothing_left();
        assert!(rig.desk.mute_calls().is_empty());

        rig.sys
            .fake
            .fail_joins(&rig.sys.ip("Den"), Failure::Fault(402));
        let started = rig.try_start(SPOTIFY, &["Office", "Den"]).await.unwrap();
        assert_eq!(
            rig.sys.outcome(&started.rooms),
            [("Office".to_string(), true), ("Den".to_string(), false)]
        );
        a_look().await;
        assert!(rig.is_casting(&started.cast_id));
    })
    .await;
}

/// Proves: a look while the cast is handed from one room to another, when it
/// can have no session for a moment, does not end it.
#[tokio::test]
async fn a_look_while_the_cast_is_handed_on_does_not_end_it() {
    within("hand-on", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen", "Office"]).await;
        let leader = rig.leader(&rig.stream(&cast));
        for room in ["Kitchen", "Office"] {
            for action in ["SetAVTransportURI", "Play", LEAVE] {
                rig.slow(room, action, 700);
            }
        }
        let ip = rig.sys.ip(&leader);
        rig.casts.remove_room(&cast, &ip).await.unwrap();
        a_look().await;
        assert!(rig.is_casting(&cast));
        assert_eq!(rig.sys.sessions().len(), 1);
    })
    .await;
}

/// Proves: the app exiting ends its cast at any point of it.
#[tokio::test]
async fn the_app_exiting_ends_the_cast() {
    within("exits while it is opened", async {
        let rig = Rig::new().await;
        rig.desk.app(SPOTIFY).refuse_open(CaptureError::AppGone);
        let refused = rig.try_start(SPOTIFY, &["Kitchen"]).await;
        assert_eq!(refused.unwrap_err(), AppCastError::AppGone);
        assert_eq!(rig.state(), AppCastsState::default());
    })
    .await;

    within("exits before a room plays", async {
        let rig = Rig::new().await;
        for room in ["Kitchen", "Office", "Den"] {
            rig.slow(room, "GetZoneGroupState", 600);
        }
        let seq = rig.sys.fake.next_seq();
        let start = rig.start_soon(SPOTIFY, &["Kitchen"]);
        rig.wait_for_call(seq, "GetZoneGroupState").await;
        rig.desk.app(SPOTIFY).exit();
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::AppGone);
        assert_eq!(rig.state(), AppCastsState::default());
        rig.assert_nothing_left();
    })
    .await;

    within("exits as a room begins", async {
        let rig = Rig::new().await;
        rig.slow("Kitchen", "SetAVTransportURI", 600);
        let seq = rig.sys.fake.next_seq();
        let start = rig.start_soon(SPOTIFY, &["Kitchen"]);
        rig.wait_for_call(seq, "SetAVTransportURI").await;
        rig.desk.app(SPOTIFY).exit();
        let started = start.await.unwrap().expect("the room had begun");
        let ended = rig.ended(&started.cast_id).await;
        assert_eq!(ended.reason, EndReason::AppClosed);
    })
    .await;

    within("exits while it plays", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        rig.desk.app(SPOTIFY).exit();
        assert_eq!(rig.ended(&cast).await.reason, EndReason::AppClosed);
    })
    .await;
}

/// Proves: a capture that fails ends the cast, whether it says so or not.
#[tokio::test]
async fn a_failed_capture_ends_the_cast() {
    for error in [Some(CaptureError::DeviceDisconnected), None] {
        within("capture failure", async {
            let rig = Rig::new().await;
            let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
            rig.desk.app(SPOTIFY).end_capture(error.clone());
            assert_eq!(rig.ended(&cast).await.reason, EndReason::CaptureFailed);
        })
        .await;
    }
}

/// Proves: a leader that has stopped leaves the cast, but not while it starts,
/// and only on its own word: an old report changes nothing.
#[tokio::test]
async fn a_leader_that_stopped_leaves_the_cast() {
    within("really stopped", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        let ip = rig.sys.ip("Kitchen");
        a_look().await;
        rig.sys.services.sonos.stop(&ip).await.unwrap();
        rig.hear_stopped("Kitchen");
        a_look().await;
        assert!(rig.is_casting(&cast), "it may still be starting");

        tokio::time::advance(Duration::from_secs(5)).await;
        let ended = rig.ended(&cast).await;
        assert_eq!(ended.reason, EndReason::RoomsLost);
        assert_eq!(
            ended.last_room,
            Some(LastRoom {
                speaker_ip: ip,
                reason: Some(SpeakerRemovalReason::SpeakerStopped),
            })
        );
    })
    .await;

    within("an old report", async {
        let rig = Rig::new().await;
        rig.hear_stopped("Kitchen");
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        a_look().await;
        let asked = rig.asked_for_transport("Kitchen");
        tokio::time::advance(Duration::from_secs(5)).await;
        a_look().await;
        a_look().await;
        assert!(rig.is_casting(&cast));
        let asked = rig.asked_for_transport("Kitchen") - asked;
        assert_eq!(asked, 1, "asked once for one report");
    })
    .await;

    within("no answer", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        a_look().await;
        let ip = rig.sys.ip("Kitchen");
        rig.sys.services.sonos.stop(&ip).await.unwrap();
        rig.sys.fake.fail(&ip, "GetTransportInfo", Failure::Hang);
        rig.hear_stopped("Kitchen");
        tokio::time::advance(Duration::from_secs(5)).await;
        tokio::time::sleep(Duration::from_secs(4)).await;
        assert!(rig.is_casting(&cast), "not without its own word");

        // It reports nothing more, so it has to be asked again.
        rig.slow("Kitchen", "GetTransportInfo", 0);
        let ended = rig.ended(&cast).await;
        assert_eq!(ended.reason, EndReason::RoomsLost);
        let reason = ended.last_room.and_then(|room| room.reason);
        assert_eq!(reason, Some(SpeakerRemovalReason::SpeakerStopped));
    })
    .await;
}

/// Proves: a speaker that never answers does not keep this computer muted, and
/// the window is told at once.
#[tokio::test]
async fn a_silent_speaker_does_not_hold_up_the_sound() {
    within("hanging speaker", async {
        let builder = TestSystem::builder().soap_timeout(Duration::from_secs(2));
        let rig = Rig::from(builder).await;
        rig.casts.set_mute(true).await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        eventually(Duration::from_secs(5), "the mute", || rig.desk.is_muted()).await;
        let kitchen = rig.sys.ip("Kitchen");
        rig.sys.fake.fail(&kitchen, "Stop", Failure::Hang);
        let began = Instant::now();
        let stop = rig.stop_soon(&cast);
        rig.stopping(&cast).await;
        assert!(began.elapsed() < Duration::from_millis(500));
        assert!(!rig.desk.is_muted());
        stop.await.unwrap();
        assert!(began.elapsed() >= Duration::from_secs(2));
        assert!(rig.state().casts.is_empty(), "gone once the stop returns");
    })
    .await;
}

/// Proves: a cast that asks for low delay gets it only while clock drift
/// correction is in force.
#[tokio::test]
async fn an_app_cast_gets_low_delay_only_with_drift_correction_in_force() {
    within("casts", async {
        let rig = Rig::new().await;
        for (drift, asks, given) in [
            (DriftMode::On, true, true),
            (DriftMode::On, false, false),
            (DriftMode::Off, true, false),
        ] {
            rig.sys.app_state.config.write().drift_compensation = drift;
            let request = AppCastRequest {
                low_delay: asks,
                ..rig.request(SPOTIFY, &["Kitchen"])
            };
            let started = rig.casts.start(request).await.expect("a start");
            let stream = rig.stream(&started.cast_id);
            let stream = rig.sys.coordinator().get_stream(&stream);
            let low_delay = stream.expect("the stream").low_delay;
            assert_eq!(low_delay, given, "{drift:?}, asks {asks}");
            assert_eq!(
                rig.cast_of(SPOTIFY).low_delay,
                given,
                "as the window is told"
            );
            rig.casts.stop(&started.cast_id).await;
        }
    })
    .await;
}

/// Proves: only an app from the last list can be cast, and one the system
/// refuses is told apart from one that has gone.
#[tokio::test]
async fn only_an_offered_app_is_cast() {
    within("refusals", async {
        let rig = Rig::new().await;
        let refused = rig.try_start("Notepad:9", &["Kitchen"]).await;
        assert_eq!(refused.unwrap_err(), AppCastError::AppGone);
        let refused = rig.try_start("Admin:1", &["Kitchen"]).await;
        assert_eq!(refused.unwrap_err().code(), "app_blocked");
        assert_eq!(rig.state(), AppCastsState::default());

        let listed = rig.casts.list().await.unwrap().into_iter();
        let names: Vec<_> = listed.map(|app| (app.name, app.window_title)).collect();
        let named = |name: &str, title: Option<&str>| (name.into(), title.map(Into::into));
        assert_eq!(
            names,
            [
                named("Admin tool", None),
                named("Firefox", Some("Music")),
                named("Firefox", Some("News")),
                named("Spotify", None),
                named("VLC", None),
            ]
        );
    })
    .await;
}

/// Proves: rooms are added and removed while it plays, one whose speaker
/// refuses stays, and removing the last is a stop.
#[tokio::test]
async fn rooms_come_and_go() {
    within("rooms", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        let artwork = rig.sys.artwork_url();
        let added = rig
            .casts
            .add_rooms(&cast, &rig.rooms(&["Office"]), None, &artwork)
            .await;
        assert!(added.unwrap().iter().all(|r| r.success));
        assert_eq!(rig.sys.sessions().len(), 2);

        let (kitchen, office) = (rig.sys.ip("Kitchen"), rig.sys.ip("Office"));
        rig.sys.fake.fail(&office, LEAVE, Failure::Fault(501));
        assert_eq!(
            rig.casts.remove_room(&cast, &office).await,
            Err(AppCastError::StillPlaying)
        );
        rig.slow("Office", LEAVE, 0);
        rig.casts.remove_room(&cast, &office).await.unwrap();
        let again = rig.casts.remove_room(&cast, &office).await;
        again.expect("already gone");
        assert!(rig.is_casting(&cast));

        rig.casts.remove_room(&cast, &kitchen).await.unwrap();
        assert_eq!(rig.ended(&cast).await.reason, EndReason::Stopped);

        // Neither is the last when both are asked for at once.
        let cast = rig.start(SPOTIFY, &["Kitchen", "Office"]).await;
        let _ = tokio::join!(
            rig.casts.remove_room(&cast, &kitchen),
            rig.casts.remove_room(&cast, &office)
        );
        assert_eq!(rig.ended(&cast).await.reason, EndReason::Stopped);
    })
    .await;
}

/// Proves: removing the only room that plays, while another is on its way in,
/// moves the cast there, and stops it only if that room fails.
#[tokio::test]
async fn a_cast_moves_to_a_room_on_its_way_in() {
    for joins in [true, false] {
        within("a move", async {
            let rig = Rig::new().await;
            let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
            let stream = rig.stream(&cast);
            let kitchen = rig.sys.ip("Kitchen");
            if joins {
                rig.slow("Office", JOIN, 800);
            } else {
                let refused = Failure::Fault(501);
                rig.sys.fake.fail(&rig.sys.ip("Office"), JOIN, refused);
            }
            let add = rig.add_soon(&cast, &["Office"]);
            rig.wait_for("Office on its way", |state| state.casts[0].rooms.len() == 2)
                .await;
            rig.casts.remove_room(&cast, &kitchen).await.unwrap();
            assert_eq!(add.await.unwrap().unwrap()[0].success, joins);
            if joins {
                a_look().await;
                assert!(rig.is_casting(&cast));
                assert_eq!(rig.rooms_of(&stream), ["Office"]);
            } else {
                assert_eq!(rig.ended(&cast).await.reason, EndReason::Stopped);
            }
        })
        .await;
    }
}

/// Proves: a cast names the rooms on their way into it, then those that play:
/// from the press of Cast, as rooms are added, fail to join and leave.
#[tokio::test]
async fn a_cast_names_its_rooms() {
    within("the rooms of a cast", async {
        let rig = Rig::new().await;
        let ips =
            |names: &[&str]| -> Vec<String> { names.iter().map(|name| rig.sys.ip(name)).collect() };
        let rooms = |cast: &str| rig.cast(cast).expect("a cast").rooms;
        let joining = |cast: &str| rig.cast(cast).expect("a cast").joining;

        rig.sys
            .fake
            .fail(&rig.sys.ip("Den"), JOIN, Failure::Fault(501));
        let (cast, start) = rig.start_held(SPOTIFY, &["Kitchen", "Den"]).await;
        assert_eq!(rooms(&cast), ips(&["Kitchen", "Den"]), "those asked for");
        assert_eq!(joining(&cast), rooms(&cast));
        rig.let_open(SPOTIFY);
        start.await.unwrap().expect("one room");
        assert_eq!(rooms(&cast), ips(&["Kitchen"]), "those that play");

        rig.slow("Office", JOIN, 400);
        let add = rig.add_soon(&cast, &["Office"]);
        rig.wait_for("Office on its way", |state| state.casts[0].rooms.len() == 2)
            .await;
        assert!(!add.is_finished());
        assert_eq!(rooms(&cast), ips(&["Kitchen", "Office"]));
        assert_eq!(joining(&cast), ips(&["Office"]));
        let office = rig.sys.ip("Office");
        assert_eq!(
            rig.casts.remove_room(&cast, &office).await,
            Err(AppCastError::StillPlaying),
            "not in yet, and not kept out"
        );
        add.await.unwrap().expect("an answer");
        assert_eq!(rooms(&cast), ips(&["Kitchen", "Office"]));
        assert!(joining(&cast).is_empty());

        let kitchen = rig.sys.ip("Kitchen");
        rig.casts.remove_room(&cast, &kitchen).await.unwrap();
        assert_eq!(rooms(&cast), ips(&["Office"]));

        // Taken by another, which only a look can tell.
        rig.start(VLC, &["Office"]).await;
        assert_eq!(rig.ended(&cast).await.rooms, ips(&["Office"]));
    })
    .await;
}

/// Proves: a room's level is set alone or with its whole cast, and never in
/// another cast.
#[tokio::test]
async fn a_level_reaches_one_room_or_one_cast() {
    within("levels", async {
        let rig = Rig::new().await;
        let cast = rig.start(SPOTIFY, &["Kitchen", "Office"]).await;
        let leader = rig.leader(&rig.stream(&cast));
        rig.start(VLC, &["Den"]).await;
        let services = &rig.sys.services;
        let kitchen = rig.sys.ip("Kitchen");
        let level = |name| rig.sys.fake.speaker_named(name).volume();
        let den = level("Den");
        rig.sys.fake.speaker_named("Office").set_volume(20);

        services.set_room_volume(&kitchen, 40, false).await.unwrap();
        assert_eq!((level("Kitchen"), level("Office")), (40, 20));
        let now = services.room_volume(&kitchen).await.unwrap();
        assert_eq!((now.volume, now.muted, now.fixed), (40, false, Some(false)));

        // Whether the output is fixed can be left out of the answer.
        let refuses = Failure::Fault(501);
        rig.sys.fake.fail(&kitchen, "GetOutputFixed", refuses);
        let now = services.room_volume(&kitchen).await.unwrap();
        assert_eq!((now.volume, now.muted, now.fixed), (40, false, None));

        services.set_room_volume(&kitchen, 60, true).await.unwrap();
        assert_eq!(rig.sys.fake.speaker_named(&leader).group_volume(), 60);
        assert_ne!(rig.sys.fake.speaker_named("Den").group_volume(), 60);
        services.set_room_mute(&kitchen, true, false).await.unwrap();
        assert!(rig.sys.fake.speaker_named("Kitchen").muted());
        assert!(!rig.sys.fake.speaker_named("Office").muted());
        let seq = rig.sys.fake.next_seq();
        services.set_room_mute(&kitchen, true, true).await.unwrap();
        assert_eq!(rig.told_since(seq, &leader), ["SetGroupMute"]);
        assert_eq!(level("Den"), den);
    })
    .await;
}

/// Proves: silence of either kind is told apart from sound, app by app, and
/// `heard` never goes back.
#[tokio::test]
async fn silence_is_told_from_sound() {
    within("sound", async {
        let rig = Rig::new().await;
        let app = rig.desk.app(SPOTIFY);
        app.play(Sound::Flagged);
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        let vlc = rig.start(VLC, &["Office"]).await;
        a_look().await;
        app.play(Sound::Zeros);
        a_look().await;
        let now = rig.cast(&cast).unwrap();
        assert!(!now.sounding && !now.heard);
        assert!(rig.cast(&vlc).unwrap().sounding);

        app.play(Sound::Loud);
        let is = |state: &AppCastsState, sounding| {
            let mut casts = state.casts.iter();
            casts.any(|c| c.cast_id == cast && c.sounding == sounding && c.heard)
        };
        rig.wait_for("sound", |state| is(state, true)).await;
        app.play(Sound::Zeros);
        rig.wait_for("silence", |state| is(state, false)).await;
    })
    .await;
}

/// Proves: a cast begins to play as one that was heard, however long the mute
/// before the first look takes.
#[tokio::test]
async fn sound_during_the_start_is_heard_at_once() {
    within("sound at once", async {
        let rig = Rig::new().await;
        rig.casts.set_mute(true).await;
        rig.desk.hold_mute.store(true, Ordering::SeqCst);
        let cast = rig.start(SPOTIFY, &["Kitchen"]).await;
        let now = rig.cast(&cast).unwrap();
        rig.desk.hold_mute.store(false, Ordering::SeqCst);
        assert_eq!(now.phase, AppCastPhase::Casting);
        assert!(now.sounding && now.heard);
    })
    .await;
}

/// Everything the client connecting from `from` is told, as text.
async fn listen_in(rig: &Rig, from: Ipv4Addr) -> Arc<Mutex<Vec<String>>> {
    let port = rig.sys.services.network.get_port();
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind(SocketAddr::from((from, 0))).unwrap();
    let tcp = socket
        .connect(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .await
        .unwrap();
    let url = format!("ws://127.0.0.1:{port}/ws");
    let (mut ws, _) = tokio_tungstenite::client_async(url, tcp).await.unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&heard);
    tokio::spawn(async move {
        while let Some(Ok(message)) = ws.next().await {
            log.lock().push(message.to_string());
        }
    });
    heard
}

/// Proves: no client is told the cast's real stream id, one on this computer
/// included, whether it connected before, during or after the cast; each knows
/// it by one alias and hears it end under that.
#[tokio::test]
async fn no_client_learns_the_stream() {
    within("clients", async {
        let rig = Rig::new().await;
        let addresses = [Ipv4Addr::LOCALHOST, Ipv4Addr::new(127, 0, 0, 2)];
        let mut clients = Vec::new();
        for from in addresses {
            clients.push(listen_in(&rig, from).await);
        }
        let cast_id = rig.start(SPOTIFY, &["Kitchen", "Office"]).await;
        let stream_id = rig.stream(&cast_id);
        let peers = rig.sys.services.ws_manager.remote_peers(None);
        assert_eq!(peers.streams, 0);
        for from in addresses {
            clients.push(listen_in(&rig, from).await);
        }
        // A speaker quotes the stream's URL in its own events.
        rig.sys.refresh_topology().await;
        let leader = rig.leader(&stream_id);
        let uri = rig.sys.fake.speaker_named(&leader).current_uri();
        assert!(uri.contains(&stream_id));
        rig.sys
            .fake
            .notify_av_transport(&rig.sys.ip(&leader), TransportState::Paused, &uri)
            .await;
        a_look().await;
        rig.casts.stop(&cast_id).await;

        for heard in &clients {
            eventually(Duration::from_secs(5), "the end", || {
                heard.lock().iter().any(|m| m.contains("\"ended\""))
            })
            .await;
        }
        for from in addresses {
            clients.push(listen_in(&rig, from).await);
        }
        a_look().await;
        for heard in &clients {
            let heard = heard.lock();
            assert!(!heard.is_empty());
            for message in heard.iter() {
                assert!(!message.contains(&stream_id), "{message}");
            }
        }
        let alias = |heard: &[String]| {
            heard.iter().find(|m| m.contains("\"ended\"")).map(|m| {
                let event: Value = serde_json::from_str(m).unwrap();
                event.to_string().split("redacted-").nth(1).unwrap()[..16].to_string()
            })
        };
        let first = alias(&clients[0].lock()).expect("an end");
        for heard in &clients[..4] {
            let heard = heard.lock();
            assert_eq!(alias(&heard).as_ref(), Some(&first));
            let named = heard.iter().filter(|m| m.contains(&first)).count();
            assert!(named > 1, "the alias it knew the cast by: {heard:?}");
        }
    })
    .await;
}

/// Proves: the window is sent what the contract says.
#[tokio::test]
async fn the_window_is_told_in_the_agreed_words() {
    within("json", async {
        let rig = Rig::new().await;
        let told = || serde_json::to_value(rig.state()).unwrap();
        let quiet = json!({ "on": false, "failed": false });
        assert_eq!(told(), json!({ "casts": [], "ended": [], "mute": quiet }));

        let (cast, start) = rig.start_held(SPOTIFY, &["Kitchen"]).await;
        let mut words = json!({
            "castId": cast, "phase": "starting", "played": false, "appId": "Spotify:1",
            "rememberKey": "spotify.exe", "name": "Spotify", "icon": null,
            "rooms": [rig.sys.ip("Kitchen")], "joining": [rig.sys.ip("Kitchen")],
            "streamId": null,
            "sounding": false, "heard": false, "lowDelay": false,
        });
        assert_eq!(told()["casts"], json!([words]));
        rig.let_open(SPOTIFY);
        let started = serde_json::to_value(start.await.unwrap().unwrap()).unwrap();
        assert_eq!(started["castId"], json!(cast));
        assert_eq!(started["rooms"][0]["success"], true);

        rig.wait_for("sound", |state| state.casts[0].sounding).await;
        words["phase"] = json!("casting");
        words["played"] = json!(true);
        words["joining"] = json!([]);
        words["streamId"] = json!(rig.stream(&cast));
        words["sounding"] = json!(true);
        words["heard"] = json!(true);
        assert_eq!(told()["casts"], json!([words]));

        rig.slow("Kitchen", "Stop", 600);
        let stop = rig.stop_soon(&cast);
        rig.stopping(&cast).await;
        assert_eq!(told()["casts"][0]["phase"], "stopping");
        assert_eq!(told()["casts"][0]["played"], true);
        stop.await.unwrap();
        let mut ended = rig.ended(&cast).await;
        assert_eq!(
            told()["ended"],
            json!([{
                "castId": cast, "rememberKey": "spotify.exe", "name": "Spotify",
                "reason": "stopped", "rooms": [rig.sys.ip("Kitchen")],
            }])
        );
        ended.reason = EndReason::RoomsLost;
        ended.last_room = Some(LastRoom {
            speaker_ip: "192.168.1.31".into(),
            reason: Some(SpeakerRemovalReason::NeverFetched),
        });
        let ended = serde_json::to_value(ended).unwrap();
        assert_eq!(ended["reason"], "rooms_lost");
        assert_eq!(
            ended["lastRoom"],
            json!({ "speakerIp": "192.168.1.31", "reason": "never_fetched" })
        );

        let apps = serde_json::to_value(rig.casts.list().await.unwrap()).unwrap();
        assert_eq!(apps[1]["windowTitle"], "Music");
        assert_eq!(
            apps[3],
            json!({
                "id": "Spotify:1", "rememberKey": "spotify.exe", "name": "Spotify",
                "blocked": false,
            })
        );
    })
    .await;
}

/// Proves: a released build's log names an app when it could not be cast,
/// whether it closed before its capture began or before a room played, and
/// not when its cast was stopped.
#[tokio::test]
async fn the_released_log_names_an_app_only_when_it_cannot_be_cast() {
    const APP: &str = "Mothwick:1";
    let log = ReleasedLog::record();
    within("casts that are stopped and casts that fail", async {
        let rooms = TestSystem::builder().speakers(["Kitchen"]);
        let rig = Rig::with_apps(rooms, &["Mothwick"]).await;
        let cast = rig.start(APP, &["Kitchen"]).await;
        let stream = rig.stream(&cast);
        rig.casts.stop(&cast).await;
        rig.ended(&cast).await;
        let (stopped, start) = rig.start_held(APP, &["Kitchen"]).await;
        rig.casts.stop(&stopped).await;
        rig.let_open(APP);
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::Stopped);
        let end = format!("Ending the cast of stream {stream}: Stopped");
        assert_eq!(log.lines_with(&end).len(), 1);
        assert_eq!(log.lines_with("Mothwick"), [""; 0]);

        rig.slow("Kitchen", "GetZoneGroupState", 600);
        let seq = rig.sys.fake.next_seq();
        let start = rig.start_soon(APP, &["Kitchen"]);
        rig.wait_for_call(seq, "GetZoneGroupState").await;
        rig.desk.app(APP).exit();
        assert_eq!(start.await.unwrap().unwrap_err(), AppCastError::AppGone);
        let refused = rig.try_start(APP, &["Kitchen"]).await;
        assert_eq!(refused.unwrap_err(), AppCastError::AppGone);
        assert_eq!(
            log.lines_with("Mothwick"),
            ["[AppCast] Could not cast Mothwick: The app has closed"; 2]
        );
    })
    .await;
}
