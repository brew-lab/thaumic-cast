//! A cast whose leading speaker stops answering, end to end against the fake
//! household: the cast is handed on to another of its rooms, or ended when
//! it has no other room, only when the leader cannot be reached and another
//! speaker can; the lost leader is sent nothing more, and a hand-on whose
//! cast has ended gives no room the stream. A leader that starved because the
//! companion was the one cut off plays again instead.
//!
//! These run on the steady clock (see [`super::clock`]) with the speaker
//! monitor running, so a leader is noticed after its real poll cadence: a
//! few seconds per test.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use tokio_util::sync::CancellationToken;

use crate::events::{SonosEvent, SpeakerRemovalReason, StreamEvent};
use crate::services::GroupRole;
use crate::sonos::retry::run_abandonable;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;
use crate::sonos::Route;
use crate::stream::{AudioCodec, AudioFormat, LoggingStreamGuard};

use super::fake_sonos::Failure;
use super::harness::{both_routes, eventually, within, TestSystem};
use super::lan_cast_tests::{says, until_recorded};

/// Longest a leader takes to be noticed, with room to spare: a poll at the
/// monitor's cadence (2-3 s apart) that fails, and the probes; with no room
/// left to take the cast on, the probes again 3 s later.
const NOTICED_WITHIN: Duration = Duration::from_secs(10);

/// Longest a lost leader takes to be noticed on `route`.
fn noticed_within(route: Route) -> Duration {
    match route {
        // Its open socket goes silent instead of closing, so each poll of it
        // first waits out the call timeout.
        Route::Lan => Duration::from_secs(25),
        _ => NOTICED_WITHIN,
    }
}

/// How long a cast is watched to show nothing is done: several failed polls
/// of its leader, each reported and checked.
const LEFT_ALONE_FOR: Duration = Duration::from_secs(8);

/// Longer than the speaker monitor waits between polls of a speaker that
/// failed its last few (5 s): a speaker still polled is polled within it.
const UNPOLLED_FOR: Duration = Duration::from_secs(6);

/// A household of Kitchen and Office with the speaker monitor running, and
/// a stream of `codec` fed with audio, so the speaker fetching it is polled.
async fn monitored_stream(codec: AudioCodec) -> (TestSystem, String) {
    monitored_household(Route::Upnp, &["Kitchen", "Office"], codec).await
}

/// [`monitored_stream`], in a household of `rooms` on `route`.
async fn monitored_household(
    route: Route,
    rooms: &[&str],
    codec: AudioCodec,
) -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(rooms.iter().copied())
        .route(route)
        .soap_timeout(Duration::from_secs(1))
        .codec(codec)
        .build()
        .await;
    sys.services.speaker_monitor.start();
    let stream = sys.new_stream();
    let state = sys.coordinator().get_stream(&stream).expect("the stream");
    let frame = Bytes::from(vec![0; AudioFormat::default().frame_bytes(20)]);
    // Ends with the test's runtime.
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(20));
        loop {
            tick.tick().await;
            state.push_frame(frame.clone());
        }
    });
    (sys, stream)
}

/// Kitchen leading Office in a cast to both, started the way a current
/// client starts one, with the speaker monitor polling Kitchen.
async fn cast_to_kitchen_and_office() -> (TestSystem, String) {
    cast_of_kitchen_and_office(AudioCodec::Aac).await
}

/// [`cast_to_kitchen_and_office`], of `codec`.
async fn cast_of_kitchen_and_office(codec: AudioCodec) -> (TestSystem, String) {
    cast_on(Route::Upnp, &["Kitchen", "Office"], codec).await
}

/// A cast of `codec` to every one of `rooms`, the whole household, on
/// `route`, led by the first, with the speaker monitor polling it.
async fn cast_on(route: Route, rooms: &[&str], codec: AudioCodec) -> (TestSystem, String) {
    let (sys, stream) = monitored_household(route, rooms, codec).await;
    let results = sys.start_rooms(&stream, rooms, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    let leader = sys.ip(rooms[0]);
    assert_eq!(results[0].speaker_ip, leader);
    if route == Route::Lan {
        eventually(NOTICED_WITHIN, "a poll of the leader", || {
            sys.fake
                .lan_calls()
                .iter()
                .any(|call| call.speaker_ip == leader && call.command == "getPlaybackStatus")
        })
        .await;
    } else {
        sys.fake
            .wait_for_call(0, |call| call.is(&leader, "GetPositionInfo"))
            .await;
    }
    (sys, stream)
}

/// The room leading `stream`'s cast, by its session.
fn leader(sys: &TestSystem, stream: &str) -> Option<String> {
    sys.sessions()
        .into_iter()
        .find(|s| s.stream_id == stream && s.role == GroupRole::Coordinator)
        .map(|s| sys.fake.speaker_at(&s.speaker_ip).name.clone())
}

/// The `PlaybackStopped` reasons sent for the room `name` so far.
fn stopped_for(sys: &TestSystem, name: &str) -> Vec<Option<SpeakerRemovalReason>> {
    let ip = sys.ip(name);
    sys.events
        .playback_stopped()
        .into_iter()
        .filter(|(_, speaker, _)| *speaker == ip)
        .map(|(_, _, reason)| reason)
        .collect()
}

/// Longest a lost speaker back on the network and still playing takes to be
/// stopped when its first answer is a refusal: two of its 5 s checks.
const LEFT_WITHIN: Duration = Duration::from_secs(15);

/// Waits until the cast of `stream` plays in `room` alone, and checks that
/// clients hear only that `lost` was lost.
async fn plays_on_in(sys: &TestSystem, stream: &str, room: &str, lost: &str) {
    eventually(noticed_within(sys.route()), "the hand-on", || {
        leader(sys, stream).as_deref() == Some(room) && sys.fake.speaker_named(room).is_fetching()
    })
    .await;
    assert_eq!(sys.sessions().len(), 1, "{:?}", sys.sessions());
    assert_eq!(
        stopped_for(sys, lost),
        [Some(SpeakerRemovalReason::SpeakerLost)]
    );
    assert!(stopped_for(sys, room).is_empty());
    assert_eq!(sys.fake.coordinator_name_of(room), room);
}

/// Unplugs Kitchen, leading Office in the cast of `stream`, and checks that
/// Office takes the stream and clients hear only that Kitchen was lost.
async fn unplugged_kitchen_hands_on_to_office(sys: &TestSystem, stream: &str) {
    sys.fake.unplug("Kitchen");
    plays_on_in(sys, stream, "Office", "Kitchen").await;
}

/// Proves: a cast whose leader is unplugged plays on in the room that
/// followed it. Office takes the stream, clients hear Kitchen left with
/// `speaker_lost`, and Kitchen is sent nothing: its subscriptions are only
/// forgotten here. Once it is plugged back in, still holding the stream, it
/// is stopped.
#[tokio::test]
async fn a_cast_whose_leader_is_unplugged_plays_on_in_the_other_room() {
    let (sys, stream) = cast_to_kitchen_and_office().await;
    let kitchen = sys.ip("Kitchen");
    let gena = sys.services.discovery_service.gena_manager();
    assert!(gena.is_subscribed(&kitchen, SonosService::AVTransport));
    let from = sys.fake.next_seq();

    unplugged_kitchen_hands_on_to_office(&sys, &stream).await;
    let to_kitchen: Vec<_> = sys
        .fake
        .calls_since(from)
        .into_iter()
        .filter(|call| call.speaker_ip == kitchen)
        .collect();
    assert!(to_kitchen.is_empty(), "{to_kitchen:?}");
    assert!(
        !gena.is_subscribed(&kitchen, SonosService::AVTransport),
        "the lost leader's subscriptions were kept"
    );

    // Back on the network with its stream still open, it would play alone.
    let back = sys.fake.next_seq();
    sys.fake.plug_in("Kitchen").await;
    sys.fake
        .wait_for_call(back, |call| call.is(&kitchen, "Stop"))
        .await;
    assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Office"));
}

/// Proves: over port 1443, where only the room itself can take it out of a
/// group whose leader is gone, a lost leader's cast is handed on as over
/// UPnP, whether it plays from a queue (PCM) or a stream URL (AAC). Kitchen,
/// back and still playing, is paused and its session left, though it refuses
/// the first question about what it plays.
async fn a_lost_leader_is_handed_on_over_port_1443(codec: AudioCodec) {
    let (sys, stream) = cast_on(Route::Lan, &["Kitchen", "Office"], codec).await;
    let kitchen = sys.ip("Kitchen");

    unplugged_kitchen_hands_on_to_office(&sys, &stream).await;

    let before = sys.fake.lan_calls().len();
    sys.fake.fail(
        &kitchen,
        "playback:1 getPlaybackStatus",
        Failure::FaultOnce(500),
    );
    sys.fake.plug_in("Kitchen").await;
    eventually(LEFT_WITHIN, "Kitchen's session left", || {
        sys.fake.lan_calls()[before..]
            .iter()
            .any(|call| call.speaker_ip == kitchen && call.command == "leaveSession")
    })
    .await;
    assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Office"));
}

#[tokio::test]
async fn a_lost_leaders_pcm_cast_is_handed_on_over_port_1443() {
    a_lost_leader_is_handed_on_over_port_1443(AudioCodec::Pcm).await;
}

#[tokio::test]
async fn a_lost_leaders_aac_cast_is_handed_on_over_port_1443() {
    a_lost_leader_is_handed_on_over_port_1443(AudioCodec::Aac).await;
}

/// Proves: over port 1443 a lost leader that another app plays on once it is
/// back is left alone, though an AAC cast cannot tell its item by name.
#[tokio::test]
async fn a_lost_leader_back_with_another_app_playing_is_left_alone() {
    let (sys, stream) = cast_on(Route::Lan, &["Kitchen", "Office"], AudioCodec::Aac).await;
    let kitchen = sys.ip("Kitchen");
    unplugged_kitchen_hands_on_to_office(&sys, &stream).await;

    let before = sys.fake.lan_calls().len();
    sys.fake.take_over_unseen("Kitchen");
    sys.fake.plug_in("Kitchen").await;
    let sent = || {
        let calls = sys.fake.lan_calls().split_off(before);
        calls.into_iter().filter(|c| c.speaker_ip == kitchen)
    };
    eventually(LEFT_WITHIN, "Kitchen asked what it plays", || {
        sent().any(|c| c.command == "getPlaybackStatus")
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let disturbed: Vec<_> = sent()
        .map(|c| c.command)
        .filter(|c| c == "pause" || c == "leaveSession")
        .collect();
    assert_eq!(disturbed, [""; 0]);
}

both_routes! {
/// Proves: on either route, with two rooms left when the leader is lost, one
/// takes the stream and the other follows it.
async fn every_room_left_by_a_lost_leader_plays_on(route) {
    let rooms = ["Kitchen", "Office", "Patio"];
    let (sys, stream) = cast_on(route, &rooms, AudioCodec::Pcm).await;

    sys.fake.unplug("Kitchen");
    eventually(noticed_within(route), "both rooms playing on", || {
        let led_by = leader(&sys, &stream);
        let sessions = sys.sessions();
        led_by.is_some_and(|name| {
            name != "Kitchen"
                && sessions.len() == 2
                && ["Office", "Patio"]
                    .iter()
                    .all(|room| sys.fake.coordinator_name_of(room) == name)
        })
    })
    .await;

    let led_by = leader(&sys, &stream).expect("a leader");
    assert!(sys.fake.speaker_named(&led_by).is_fetching());
    assert!(stopped_for(&sys, "Office").is_empty());
    assert!(stopped_for(&sys, "Patio").is_empty());
}
}

/// Proves: a cast over port 1443 whose only speaker is lost stops keeping the
/// household there: with UPnP back on, the next refresh returns to it though
/// the speaker has not come back.
#[tokio::test]
async fn a_lost_speaker_does_not_keep_the_household_on_port_1443() {
    let (sys, stream) =
        monitored_household(Route::Lan, &["Office", "Kitchen"], AudioCodec::Pcm).await;
    let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    assert!(sys.services.route.is_held());

    sys.fake.unplug("Kitchen");
    eventually(noticed_within(Route::Lan), "the end of the cast", || {
        sys.coordinator().get_stream(&stream).is_none()
    })
    .await;

    assert!(!sys.services.route.is_held());
    sys.fake.set_upnp_enabled(true);
    let office = sys.fake.speaker_named("Office");
    sys.services
        .sonos
        .refresh_zone_groups(&office.ip_string(), &office.uuid)
        .await
        .expect("the groups, over UPnP");
    assert_eq!(sys.route(), Route::Upnp);
}

/// Longer than the hub waits for a reply (5 s) to the event pump's first look
/// (up to 2 s, and 1.5 s for a status still fresh, into the outage), so the
/// open sockets are given up during it.
const OUTAGE: Duration = Duration::from_secs(10);

/// Longest a starved leader takes to play again once the network is back: the
/// wait before its socket is dialled again (up to 5 s), and a few looks at it.
const PLAYS_AGAIN_WITHIN: Duration = Duration::from_secs(20);

/// Proves: over port 1443 a cast whose companion loses its network for a
/// while, starving the leader, plays again by itself once that is back: the
/// segment is loaded once, into the session the cast had, and clients are
/// never told that the room stopped.
#[tokio::test]
async fn a_cast_on_port_1443_rides_out_the_companions_network_loss() {
    let (sys, stream) = cast_on(Route::Lan, &["Kitchen", "Office"], AudioCodec::Pcm).await;
    let kitchen = sys.ip("Kitchen");
    let session = sys.fake.lan_session("Kitchen");
    let states = &sys.services.sonos_state.transport_states;
    let playing = || states.get(&kitchen).map(|s| *s) == Some(TransportState::Playing);
    eventually(NOTICED_WITHIN, "Kitchen playing", playing).await;
    let shown = sys.events.sonos_events().len();
    let before = sys.fake.lan_calls().len();

    sys.fake.cut_companion_off("Kitchen");
    tokio::time::sleep(OUTAGE).await;
    for room in ["Kitchen", "Office"] {
        sys.fake.plug_in(room).await;
    }

    let speaker = sys.fake.speaker_named("Kitchen");
    eventually(PLAYS_AGAIN_WITHIN, "Kitchen playing again", || {
        speaker.is_fetching() && playing()
    })
    .await;
    // Long enough for a second load, or a late stop, to show.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(speaker.is_fetching());
    let loads = sys.fake.lan_calls()[before..]
        .iter()
        .filter(|c| c.command == "loadCloudQueue")
        .count();
    assert_eq!(loads, 1);
    assert_eq!(sys.fake.lan_session("Kitchen"), session);
    assert!(sys.services.route.is_held());
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Kitchen"));
    assert!(sys.events.playback_stopped().is_empty());
    let told = sys.events.sonos_events().split_off(shown);
    assert!(
        !told.iter().any(
            |e| matches!(e, SonosEvent::TransportState { speaker_ip, state, .. }
            if *speaker_ip == kitchen && *state == TransportState::Stopped)
        ),
        "{told:?}"
    );
}

/// Proves: so does one whose leader is taken out of the group meanwhile: the
/// room promoted in its place plays once the network is back.
#[tokio::test]
async fn a_cast_on_port_1443_moved_during_the_network_loss_plays_again() {
    let rooms = ["Kitchen", "Patio", "Den"];
    let (sys, stream) = cast_on(Route::Lan, &rooms, AudioCodec::Pcm).await;
    let kitchen = sys.ip("Kitchen");
    let states = &sys.services.sonos_state.transport_states;
    eventually(NOTICED_WITHIN, "Kitchen playing", || {
        states.get(&kitchen).map(|s| *s) == Some(TransportState::Playing)
    })
    .await;

    sys.fake.cut_companion_off("Kitchen");
    sys.fake.lose_group_moves();
    tokio::time::sleep(OUTAGE / 2).await;
    sys.fake.coordinator_leaves_starved_in_app("Kitchen");
    tokio::time::sleep(OUTAGE / 2).await;
    for room in rooms {
        sys.fake.plug_in(room).await;
    }

    eventually(PLAYS_AGAIN_WITHIN, "Patio playing", || {
        let patio = sys.fake.speaker_named("Patio");
        patio.is_fetching() && leader(&sys, &stream).as_deref() == Some("Patio")
    })
    .await;
}

/// How soon after its speaker is found lost a stream's connection to it is
/// closed: at once, give or take the hand-on's own steps.
const CLOSED_WITHIN: Duration = Duration::from_secs(1);

/// Longest the server's writes to a fetch no longer read take to get stuck:
/// the speaker's receive window, the kernel's send buffer and hyper's own
/// buffer filling at the stream's rate.
const STUCK_WITHIN: Duration = Duration::from_secs(60);

/// Makes `name` stop reading its fetch of `stream`, as a speaker unplugged
/// does, and waits until the server's writes to it are stuck, so only
/// closing the connection can end it. Returns the fetch's record.
async fn stuck_fetch(sys: &TestSystem, stream: &str, name: &str) -> Arc<LoggingStreamGuard> {
    let ip: IpAddr = sys.ip(name).parse().expect("an address");
    let state = sys.coordinator().get_stream(stream).expect("the stream");
    let mut open = state.open_deliveries_to(ip);
    assert_eq!(open.len(), 1, "one open fetch");
    let fetch = open.remove(0);
    sys.fake.stop_reading(name);
    tokio::time::timeout(STUCK_WITHIN, fetch.stuck_for(Duration::from_millis(500)))
        .await
        .expect("the writes to a fetch no longer read get stuck");
    fetch
}

/// Waits up to [`CLOSED_WITHIN`] for the server to drop the body of `fetch`.
async fn closed_promptly(fetch: &LoggingStreamGuard) {
    eventually(
        CLOSED_WITHIN,
        "the lost speaker's connection closed",
        || fetch.body_closed(),
    )
    .await;
}

/// Proves: a leader unplugged mid-cast, whose stream fetch the server can no
/// longer write to, has that connection closed and its PCM playout dropped
/// once it is found lost, rather than left open, the playout taking audio
/// for nobody, until TCP gives up on the connection many minutes later.
#[tokio::test]
async fn a_lost_leaders_stuck_stream_connection_is_closed() {
    let (sys, stream) = cast_of_kitchen_and_office(AudioCodec::Pcm).await;
    let kitchen: IpAddr = sys.ip("Kitchen").parse().expect("an address");
    let state = sys.coordinator().get_stream(&stream).expect("the stream");
    assert!(state.playout.get(kitchen).is_some());
    let fetch = stuck_fetch(&sys, &stream, "Kitchen").await;

    sys.fake.unplug("Kitchen");
    eventually(NOTICED_WITHIN, "the hand-on", || {
        leader(&sys, &stream).as_deref() == Some("Office")
    })
    .await;

    closed_promptly(&fetch).await;
    assert!(state.playout.get(kitchen).is_none());
    let office = sys.ip("Office").parse().expect("an address");
    assert_eq!(state.open_deliveries_to(office).len(), 1);
}

/// Proves: the hand-on does not wait for the lost leader's start lock, which
/// a SOAP call to it running to its timeout can hold: Office takes the cast
/// while the lock is held, and Kitchen's stuck connection is closed once it
/// is free.
#[tokio::test]
async fn a_held_start_lock_on_the_lost_leader_does_not_delay_the_hand_on() {
    let (sys, stream) = cast_of_kitchen_and_office(AudioCodec::Pcm).await;
    let fetch = stuck_fetch(&sys, &stream, "Kitchen").await;
    let store = Arc::clone(sys.coordinator().session_store());
    let kitchen = sys.ip("Kitchen");
    let start = store.lock_speaker_start(&stream, &kitchen).await;

    sys.fake.unplug("Kitchen");
    eventually(NOTICED_WITHIN, "the hand-on", || {
        leader(&sys, &stream).as_deref() == Some("Office")
    })
    .await;
    assert!(!fetch.body_closed(), "closed without the start lock");

    drop(start);
    closed_promptly(&fetch).await;
}

/// Proves: a leader lost from its cast is no longer polled by the speaker
/// monitor, though it never closed its stream fetch, as a room a client
/// removes is not. Once back, it is asked nothing about its position: its
/// come-back check never gets past its first question, which it is made
/// never to answer, so any position asked of it is a poll.
#[tokio::test]
async fn a_lost_leader_is_no_longer_polled() {
    let (sys, stream) = cast_to_kitchen_and_office().await;
    let kitchen = sys.ip("Kitchen");

    sys.fake.unplug("Kitchen");
    eventually(NOTICED_WITHIN, "the hand-on", || {
        leader(&sys, &stream).as_deref() == Some("Office")
    })
    .await;
    sys.fake.fail(&kitchen, "GetTransportInfo", Failure::Hang);
    sys.fake.plug_in("Kitchen").await;
    let back = sys.fake.next_seq();
    tokio::time::sleep(UNPOLLED_FOR).await;

    assert!(sys.fake.speaker_named("Kitchen").is_fetching());
    let polls: Vec<_> = sys
        .fake
        .calls_since(back)
        .into_iter()
        .filter(|call| call.is(&kitchen, "GetPositionInfo"))
        .collect();
    assert!(
        polls.is_empty(),
        "the lost leader is still polled: {polls:?}"
    );
}

/// Proves: when nothing answers, as when the companion's own network is
/// down, the cast is left as it is, however long that lasts; and once
/// another room answers again while the leader still does not, it is
/// handed on.
#[tokio::test]
async fn a_phone_off_its_network_does_nothing() {
    let (sys, stream) = cast_to_kitchen_and_office().await;

    sys.fake.unplug("Kitchen");
    sys.fake.unplug("Office");
    tokio::time::sleep(LEFT_ALONE_FOR).await;

    assert_eq!(leader(&sys, &stream).as_deref(), Some("Kitchen"));
    assert!(sys.events.playback_stopped().is_empty());
    assert!(sys.session(&stream, "Office").is_some());

    sys.fake.plug_in("Office").await;
    eventually(NOTICED_WITHIN, "the hand-on once Office answers", || {
        leader(&sys, &stream).as_deref() == Some("Office")
    })
    .await;
    assert_eq!(
        stopped_for(&sys, "Kitchen"),
        [Some(SpeakerRemovalReason::SpeakerLost)]
    );
}

/// A cast to Kitchen alone, with the speaker monitor polling it.
async fn cast_to_kitchen() -> (TestSystem, String) {
    let (sys, stream) = monitored_stream(AudioCodec::Aac).await;
    let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    let kitchen = sys.ip("Kitchen");
    sys.fake
        .wait_for_call(0, |call| call.is(&kitchen, "GetPositionInfo"))
        .await;
    (sys, stream)
}

/// Proves: a cast to one room whose speaker is unplugged, while another
/// speaker of the household answers, ends: clients hear the room stopped
/// with `speaker_lost`, the stream ends, Kitchen is sent nothing, and its
/// stream connection, no longer read, is closed.
#[tokio::test]
async fn a_one_room_cast_whose_speaker_is_unplugged_ends() {
    let (sys, stream) = cast_to_kitchen().await;
    let kitchen = sys.ip("Kitchen");
    let fetch = stuck_fetch(&sys, &stream, "Kitchen").await;
    let from = sys.fake.next_seq();

    sys.fake.unplug("Kitchen");

    eventually(NOTICED_WITHIN, "the end of the cast", || {
        sys.coordinator().get_stream(&stream).is_none()
    })
    .await;
    // Closed with the speaker, not left to the stream's end.
    closed_promptly(&fetch).await;
    assert_eq!(
        stopped_for(&sys, "Kitchen"),
        [Some(SpeakerRemovalReason::SpeakerLost)]
    );
    assert!(sys.session(&stream, "Kitchen").is_none());
    let to_kitchen: Vec<_> = sys
        .fake
        .calls_since(from)
        .into_iter()
        .filter(|call| call.speaker_ip == kitchen)
        .collect();
    assert!(to_kitchen.is_empty(), "{to_kitchen:?}");
}

/// Proves: a cast to one room is left as it is while nothing answers, as
/// when the companion's own network is down.
#[tokio::test]
async fn a_one_room_cast_with_the_phone_off_its_network_is_left_alone() {
    let (sys, stream) = cast_to_kitchen().await;

    sys.fake.unplug("Kitchen");
    sys.fake.unplug("Office");
    tokio::time::sleep(LEFT_ALONE_FOR).await;

    assert!(sys.session(&stream, "Kitchen").is_some());
    assert!(sys.events.playback_stopped().is_empty());
    assert!(sys.coordinator().get_stream(&stream).is_some());
}

/// Proves: removing a leader that has been unplugged sends it nothing after
/// the `Stop` that finds it gone: no queue switch, no GENA, no put-back.
/// Its subscriptions are forgotten here, and the other room takes the cast.
#[tokio::test]
async fn removing_an_unplugged_leader_sends_it_one_command() {
    within("removing an unplugged leader", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .soap_timeout(Duration::from_secs(1))
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let kitchen = sys.ip("Kitchen");
        let gena = sys.services.discovery_service.gena_manager();
        assert!(gena.is_subscribed(&kitchen, SonosService::AVTransport));

        sys.fake.unplug("Kitchen");
        // Its idle connections close; a request must not find one open.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let stopped = sys
            .coordinator()
            .stop_playback_speaker(&stream, &kitchen, Some(SpeakerRemovalReason::UserRemoved))
            .await;

        assert_eq!(stopped, std::slice::from_ref(&kitchen));
        assert_eq!(leader(&sys, &stream).as_deref(), Some("Office"));
        assert_eq!(
            stopped_for(&sys, "Kitchen"),
            [Some(SpeakerRemovalReason::UserRemoved)]
        );
        assert!(
            !gena.is_subscribed(&kitchen, SonosService::AVTransport),
            "the unplugged leader's subscriptions were kept"
        );
        assert!(!sys
            .services
            .stream_coordinator
            .is_speaker_in_sync_session(&kitchen)
            .unwrap_or(false));
    })
    .await;
}

/// Proves: a removal whose cast ends (its client goes away) while the other
/// room is being handed the cast stops there: no room is given the ended
/// cast's stream, and the stop of the cast puts the rooms right.
#[tokio::test]
async fn a_promotion_whose_cast_ends_gives_nobody_the_stream() {
    within("a promotion whose cast ends", async {
        let (sys, stream) = cast_to_kitchen_and_office().await;
        let office = sys.ip("Office");
        sys.fake.fail(
            &office,
            "BecomeCoordinatorOfStandaloneGroup",
            Failure::Delay(Duration::from_millis(300)),
        );
        let from = sys.fake.next_seq();

        let token = CancellationToken::new();
        let removal = {
            let coordinator = std::sync::Arc::clone(sys.coordinator());
            let stream = stream.clone();
            let kitchen = sys.ip("Kitchen");
            tokio::spawn(run_abandonable(token.clone(), async move {
                coordinator
                    .stop_playback_speaker(
                        &stream,
                        &kitchen,
                        Some(SpeakerRemovalReason::UserRemoved),
                    )
                    .await
            }))
        };
        sys.fake
            .wait_for_call(from, |call| {
                call.is(&office, "BecomeCoordinatorOfStandaloneGroup")
            })
            .await;
        token.cancel();
        removal.await.expect("removal");

        let given: Vec<_> = sys
            .fake
            .calls_since(from)
            .into_iter()
            .filter(|call| call.is(&office, "SetAVTransportURI"))
            .collect();
        assert!(
            given.is_empty(),
            "Office was given the ended cast: {given:?}"
        );

        sys.coordinator().remove_stream_async(&stream).await;
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
        assert!(!sys.fake.speaker_named("Office").is_fetching());
    })
    .await;
}

/// Waits until the cast of `stream`, which Kitchen was taken out of or lost
/// from, has ended, and checks that it did not go back there.
async fn ends_without_kitchen(sys: &TestSystem, stream: &str) {
    eventually(noticed_within(Route::Lan), "the end of the cast", || {
        sys.coordinator().get_stream(stream).is_none()
    })
    .await;
    assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
    assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
}

/// Casts `codec` to `rooms` over port 1443, led by Kitchen, and has Kitchen
/// taken out in the Sonos app just as Patio, which is to lead next, loses
/// power. `news_lost`: whether the news of the move is lost. Returns once the
/// rooms have been looked up again, as the move asks for.
async fn lost_as_it_takes_the_lead(
    codec: AudioCodec,
    rooms: &[&str],
    news_lost: bool,
) -> (TestSystem, String) {
    let (sys, stream) = lost_before_a_look_up(codec, rooms, news_lost).await;
    let monitor = sys.services.discovery_service.topology_monitor();
    monitor.refresh_asked().await;
    sys.refresh_topology().await;
    (sys, stream)
}

/// [`lost_as_it_takes_the_lead`], with the rooms not looked up yet.
async fn lost_before_a_look_up(
    codec: AudioCodec,
    rooms: &[&str],
    news_lost: bool,
) -> (TestSystem, String) {
    let (sys, stream) = cast_on(Route::Lan, rooms, codec).await;
    if news_lost {
        sys.fake.lose_group_moves();
    }
    sys.fake.unplug("Patio");
    sys.fake.coordinator_leaves_in_app("Kitchen");
    eventually(NOTICED_WITHIN, "Patio leading", || {
        leader(&sys, &stream).as_deref() == Some("Patio")
    })
    .await;
    (sys, stream)
}

/// Proves: a room that loses power as the household has it take the lead,
/// before it asks for the stream, hands the cast on, though nothing polls it.
#[tokio::test]
async fn a_room_lost_as_it_takes_the_lead_hands_the_cast_on() {
    let codecs = [AudioCodec::Aac, AudioCodec::Pcm].into_iter();
    let cases = codecs.flat_map(|codec| [false, true].map(|news_lost| (codec, news_lost)));
    let cases = cases.map(|(codec, news_lost)| async move {
        let rooms = ["Kitchen", "Patio", "Den"];
        let (sys, stream) = lost_as_it_takes_the_lead(codec, &rooms, news_lost).await;
        plays_on_in(&sys, &stream, "Den", "Patio").await;
    });
    futures::future::join_all(cases).await;
}

/// Proves: with no other room in the cast it ends, and does not go back to
/// the room that was taken out.
#[tokio::test]
async fn the_last_room_lost_as_it_takes_the_lead_ends_the_cast() {
    let cases = [false, true].map(|news_lost| async move {
        let rooms = ["Kitchen", "Patio"];
        let (sys, stream) = lost_as_it_takes_the_lead(AudioCodec::Aac, &rooms, news_lost).await;
        ends_without_kitchen(&sys, &stream).await;
        assert_eq!(
            stopped_for(&sys, "Patio"),
            [Some(SpeakerRemovalReason::SpeakerLost)]
        );
    });
    futures::future::join_all(cases).await;
}

/// Proves: nor does it go back there when the rooms have not been looked up by
/// then, and the room that was taken out still counts as one of the cast,
/// whether the new leader had asked for the stream or not.
#[tokio::test]
async fn a_room_taken_out_is_not_handed_the_cast_back() {
    let rooms = ["Kitchen", "Patio"];
    let unasked = async {
        let (sys, stream) = lost_before_a_look_up(AudioCodec::Aac, &rooms, false).await;
        ends_without_kitchen(&sys, &stream).await;
    };
    let asked = async {
        let (sys, stream) = cast_on(Route::Lan, &rooms, AudioCodec::Pcm).await;
        sys.fake.coordinator_leaves_in_app("Kitchen");
        eventually(NOTICED_WITHIN, "Patio playing on", || {
            leader(&sys, &stream).as_deref() == Some("Patio")
                && sys.fake.speaker_named("Patio").is_fetching()
        })
        .await;
        // As a request of its from the middle of the audio does on hardware.
        let took_over_from = sys
            .coordinator()
            .leader_followed_by(&stream, &sys.ip("Patio"));
        assert_eq!(took_over_from, Some(sys.ip("Kitchen")));
        sys.fake.unplug("Patio");
        ends_without_kitchen(&sys, &stream).await;
    };
    tokio::join!(unasked, asked);
}

/// Proves: nor is it brought back to follow the room that takes over.
#[tokio::test]
async fn a_room_taken_out_is_not_brought_back_to_the_cast() {
    let rooms = ["Kitchen", "Patio", "Den"];
    let (sys, stream) = lost_before_a_look_up(AudioCodec::Aac, &rooms, false).await;
    plays_on_in(&sys, &stream, "Den", "Patio").await;
    assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Kitchen");
}

/// Proves: nor is it given the cast back when the client removes the room that
/// took over.
#[tokio::test]
async fn removing_the_new_leader_does_not_bring_back_the_room_taken_out() {
    let (sys, stream) = cast_on(Route::Lan, &["Kitchen", "Patio"], AudioCodec::Aac).await;
    sys.fake.coordinator_leaves_playing_in_app("Kitchen");
    eventually(NOTICED_WITHIN, "Patio leading", || {
        leader(&sys, &stream).as_deref() == Some("Patio")
    })
    .await;
    let removed = Some(SpeakerRemovalReason::UserRemoved);
    sys.coordinator()
        .stop_playback_speaker(&stream, &sys.ip("Patio"), removed)
        .await;

    ends_without_kitchen(&sys, &stream).await;
}

/// Proves: a room that is back a few seconds after it was lost as it took the
/// lead keeps the cast, though the room that was taken out answers meanwhile.
#[tokio::test]
async fn a_room_back_soon_after_it_took_the_lead_keeps_the_cast() {
    let rooms = ["Kitchen", "Patio"];
    let (sys, stream) = lost_before_a_look_up(AudioCodec::Aac, &rooms, false).await;
    // It is found lost after 2 to 4 s, and asked again 3 s later.
    tokio::time::sleep(Duration::from_millis(4500)).await;
    sys.fake.plug_in("Patio").await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Patio"));
    assert!(stopped_for(&sys, "Patio").is_empty());
}

/// Proves: with UPnP on, so does one that had just said it leads.
#[tokio::test]
async fn a_room_lost_just_after_it_took_the_lead_hands_the_cast_on() {
    let (sys, stream) = cast_on(Route::Upnp, &["Kitchen", "Patio", "Den"], AudioCodec::Aac).await;
    sys.refresh_topology().await;
    let (kitchen, patio, uri) = (sys.ip("Kitchen"), sys.ip("Patio"), sys.speaker_uri(&stream));
    sys.fake.firewall("Patio", Duration::from_secs(60));
    sys.fake.make_standalone_externally("Kitchen");
    sys.refresh_topology().await;
    sys.fake
        .notify_av_transport(&kitchen, TransportState::Stopped, &uri)
        .await;
    sys.fake
        .notify_av_transport(&patio, TransportState::Transitioning, &uri)
        .await;
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Patio"));
    sys.fake.unplug("Patio");
    plays_on_in(&sys, &stream, "Den", "Patio").await;
}

/// A cast on `route` to Kitchen, which leads, and Den, whose leader has lost
/// power before it connected.
async fn lost_before_it_fetches(route: Route) -> (TestSystem, String) {
    let rooms = ["Kitchen", "Den"];
    let (sys, stream) = monitored_household(route, &rooms, AudioCodec::Aac).await;
    sys.fake.firewall("Kitchen", Duration::from_secs(60));
    let results = sys.start_rooms(&stream, &rooms, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    sys.fake.unplug("Kitchen");
    (sys, stream)
}

both_routes! {
/// Proves: a leader that loses power at the start of a cast, before it has
/// connected, hands it on.
async fn a_leader_lost_before_it_fetches_hands_the_cast_on(route) {
    let (sys, stream) = lost_before_it_fetches(route).await;
    plays_on_in(&sys, &stream, "Den", "Kitchen").await;
}
}

/// Proves: with no speaker answering, as when the companion's own network is
/// down, a short loss changes nothing, and a cast whose leader had yet to
/// connect does not stay silent for good: it ends, saying why.
#[tokio::test]
async fn a_network_lost_before_the_leader_fetches_ends_the_cast() {
    let (sys, stream) = lost_before_it_fetches(Route::Upnp).await;
    sys.fake.unplug("Den");
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Kitchen"));
    assert!(sys.events.playback_stopped().is_empty());
    eventually(NOTICED_WITHIN * 2, "the end of the cast", || {
        sys.coordinator().get_stream(&stream).is_none()
    })
    .await;
    assert_eq!(
        stopped_for(&sys, "Kitchen"),
        [Some(SpeakerRemovalReason::NetworkLost)]
    );
}

// ── A leader lost while its cast is paused ─────────────────────────────────

/// Longest the check after a failed Play takes to act, with room to spare: the
/// probes, and with no room to take the cast on, the probes again 3 s later.
const CHECKED_WITHIN: Duration = Duration::from_secs(6);

/// A cast of `codec` on `route` to `rooms`, led by the first, that someone
/// paused in the Sonos app. An AAC cast's connection closes as it is paused, so
/// nothing polls its leader; that of a PCM cast stays open here.
async fn paused(route: Route, rooms: &[&str], codec: AudioCodec) -> (TestSystem, String) {
    let (sys, stream) = monitored_household(route, &["Kitchen", "Den", "Patio"], codec).await;
    let results = sys.start_rooms(&stream, rooms, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    let leader = sys.ip(rooms[0]);
    within("a paused cast", async {
        says(&sys, route, &stream, rooms[0], TransportState::Playing).await;
        until_recorded(&sys, &leader, TransportState::Playing).await;
        sys.fake.pause_in_app(rooms[0]);
        // An AAC cast is radio to Sonos, which it can only stop.
        let now = sys.fake.speaker_named(rooms[0]).transport_state();
        says(&sys, route, &stream, rooms[0], now).await;
        until_recorded(&sys, &leader, TransportState::Paused).await;
    })
    .await;
    (sys, stream)
}

/// Checks that none of `rooms` has asked for the stream, for as long as the
/// check of a leader takes.
async fn stays_quiet(sys: &TestSystem, rooms: &[&str]) {
    tokio::time::sleep(CHECKED_WITHIN).await;
    for room in rooms {
        let room = sys.fake.speaker_named(room);
        assert!(room.fetches().is_empty(), "{} plays", room.name);
    }
}

both_routes! {
/// Proves: when the leader of a paused cast is gone, pressing Play has another
/// of its rooms play it, whether the household still lists the leader or not.
async fn a_play_finds_the_leader_lost_while_paused(route) {
    let cases = [
        (AudioCodec::Aac, true),
        (AudioCodec::Aac, false),
        (AudioCodec::Pcm, true),
        (AudioCodec::Pcm, false),
    ];
    let plays_on = cases.map(|(codec, listed)| async move {
        let rooms = ["Kitchen", "Den"];
        let (sys, stream) = paused(route, &rooms, codec).await;
        sys.fake.unplug("Kitchen");
        if !listed {
            sys.fake.vanish("Kitchen");
        }
        let results = sys.start_rooms(&stream, &rooms, None).await;
        assert!(results.iter().all(|r| !r.success), "{results:?}");
        plays_on_in(&sys, &stream, "Den", "Kitchen").await;
    });
    futures::future::join_all(plays_on).await;
}
}

/// Proves: with no other room to play it, the cast ends and says why.
#[tokio::test]
async fn a_play_ends_a_one_room_cast_whose_speaker_is_gone() {
    let (sys, stream) = paused(Route::Upnp, &["Kitchen"], AudioCodec::Aac).await;
    sys.fake.unplug("Kitchen");
    sys.start_rooms(&stream, &["Kitchen"], None).await;
    ends_without_kitchen(&sys, &stream).await;
    let lost = Some(SpeakerRemovalReason::SpeakerLost);
    assert_eq!(stopped_for(&sys, "Kitchen"), [lost]);
}

/// Proves: adding a room is no Play: a paused cast whose leader is gone stays
/// silent in the rooms it has, and in the one added.
#[tokio::test]
async fn a_room_added_to_a_paused_cast_does_not_play_it() {
    let (sys, stream) = paused(Route::Upnp, &["Kitchen", "Den"], AudioCodec::Aac).await;
    sys.fake.unplug("Kitchen");
    sys.fake.vanish("Kitchen");
    sys.start_rooms(&stream, &["Patio"], None).await;
    stays_quiet(&sys, &["Den", "Patio"]).await;
}

/// Proves: once the client that pressed Play has gone, no room is given the
/// stream, though the leader was being checked for it.
#[tokio::test]
async fn a_play_nobody_waits_for_any_more_plays_nowhere() {
    let rooms = ["Kitchen", "Den"];
    let (sys, stream) = paused(Route::Upnp, &rooms, AudioCodec::Aac).await;
    sys.fake.unplug("Kitchen");
    let client = CancellationToken::new();
    run_abandonable(client.clone(), sys.start_rooms(&stream, &rooms, None)).await;
    // The leader has yet to answer, or not, to the check.
    client.cancel();
    stays_quiet(&sys, &["Den"]).await;
}

/// Proves: with no speaker in reach a Play changes nothing: the companion may
/// only be off its network, and the next Play resumes the cast.
#[tokio::test]
async fn a_play_with_no_speaker_in_reach_leaves_the_cast() {
    let rooms = ["Kitchen", "Den"];
    let (sys, stream) = paused(Route::Upnp, &rooms, AudioCodec::Aac).await;
    for room in ["Kitchen", "Den", "Patio"] {
        sys.fake.unplug(room);
    }
    sys.start_rooms(&stream, &rooms, None).await;
    tokio::time::sleep(CHECKED_WITHIN).await;
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Kitchen"));
    assert!(sys.events.playback_stopped().is_empty());
    for room in ["Kitchen", "Den", "Patio"] {
        sys.fake.plug_in(room).await;
    }
    let results = sys.start_rooms(&stream, &rooms, None).await;
    assert!(results[0].success, "{results:?}");
    eventually(NOTICED_WITHIN, "Kitchen playing", || {
        sys.fake.speaker_named("Kitchen").is_fetching()
    })
    .await;
}

/// Proves: a leader that refuses the Play is not taken for lost.
#[tokio::test]
async fn a_leader_that_refuses_a_play_keeps_the_cast() {
    let rooms = ["Kitchen", "Den"];
    let (sys, stream) = paused(Route::Upnp, &rooms, AudioCodec::Aac).await;
    sys.fake
        .fail(&sys.ip("Kitchen"), "Play", Failure::Fault(402));
    let results = sys.start_rooms(&stream, &rooms, None).await;
    assert!(!results[0].success, "{results:?}");
    stays_quiet(&sys, &["Den"]).await;
    assert_eq!(leader(&sys, &stream).as_deref(), Some("Kitchen"));
}

/// Proves: a cast moved to port 1443 whose leader takes the stream and cannot
/// connect again ends, as one that could not move, once clients know it moved.
#[tokio::test]
async fn a_moved_cast_whose_leader_cannot_connect_again_ends() {
    let rooms = ["Kitchen", "Den"];
    let (sys, stream) = cast_on(Route::Upnp, &rooms, AudioCodec::Pcm).await;
    sys.fake.firewall("Kitchen", Duration::from_secs(3));
    sys.fake.set_upnp_enabled(false);
    sys.refresh_topology().await;
    eventually(NOTICED_WITHIN, "the end of the cast", || {
        sys.coordinator().get_stream(&stream).is_none()
    })
    .await;
    let failed = Some(SpeakerRemovalReason::MoveFailed);
    assert_eq!(stopped_for(&sys, "Kitchen"), [failed]);
    let events = sys.events.stream_events();
    let first = |wanted: fn(&StreamEvent) -> bool| events.iter().position(wanted);
    let moved = first(|e| matches!(e, StreamEvent::CastMoved { .. }));
    let stopped = first(|e| matches!(e, StreamEvent::PlaybackStopped { .. }));
    assert!(moved.is_some() && moved < stopped, "{events:?}");
}
