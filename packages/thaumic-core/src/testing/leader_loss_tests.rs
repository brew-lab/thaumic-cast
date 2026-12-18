//! A cast whose leading speaker stops answering, end to end against the fake
//! household: the cast is handed on to another of its rooms, or ended when
//! it has no other room, only when the leader cannot be reached and another
//! speaker can; the lost leader is sent nothing more, and a hand-on whose
//! cast has ended gives no room the stream.
//!
//! These run on the real clock (see `failure_tests` for why) with the speaker
//! monitor running, so a leader is noticed after its real poll cadence: a
//! few seconds per test.

use std::time::Duration;

use bytes::Bytes;
use tokio_util::sync::CancellationToken;

use crate::events::SpeakerRemovalReason;
use crate::services::GroupRole;
use crate::sonos::retry::run_abandonable;
use crate::sonos::services::SonosService;

use super::fake_sonos::Failure;
use super::harness::{within, TestSystem};

/// Longest a leader takes to be noticed, with room to spare: a poll at the
/// monitor's cadence (2-3 s apart) that fails, and the probes; with no room
/// left to take the cast on, the probes again 3 s later.
const NOTICED_WITHIN: Duration = Duration::from_secs(10);

/// How long a cast is watched to show nothing is done: several failed polls
/// of its leader, each reported and checked.
const LEFT_ALONE_FOR: Duration = Duration::from_secs(8);

/// Longer than the speaker monitor waits between polls of a speaker that
/// failed its last few (5 s): a speaker still polled is polled within it.
const UNPOLLED_FOR: Duration = Duration::from_secs(6);

/// A household of Kitchen and Office with the speaker monitor running, and
/// a stream fed with audio, so the speaker fetching it is polled.
async fn monitored_stream() -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .soap_timeout(Duration::from_secs(1))
        .build()
        .await;
    sys.services.speaker_monitor.start();
    let stream = sys.new_stream();
    let state = sys.coordinator().get_stream(&stream).expect("the stream");
    // Ends with the test's runtime.
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(20));
        loop {
            tick.tick().await;
            state.push_frame(Bytes::from_static(&[0; 256]));
        }
    });
    (sys, stream)
}

/// Kitchen leading Office in a cast to both, started the way a current
/// client starts one, with the speaker monitor polling Kitchen.
async fn cast_to_kitchen_and_office() -> (TestSystem, String) {
    let (sys, stream) = monitored_stream().await;
    let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    assert_eq!(results[0].speaker_ip, sys.ip("Kitchen"));
    // The monitor is polling the leader.
    let kitchen = sys.ip("Kitchen");
    sys.fake
        .wait_for_call(0, |call| call.is(&kitchen, "GetPositionInfo"))
        .await;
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

/// Waits up to `limit` for `done`, checking every 100 ms.
async fn eventually(limit: Duration, what: &str, done: impl Fn() -> bool) {
    let waited = tokio::time::timeout(limit, async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "{what} not within {limit:?}");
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

    sys.fake.unplug("Kitchen");

    eventually(NOTICED_WITHIN, "the hand-on", || {
        leader(&sys, &stream).as_deref() == Some("Office")
    })
    .await;
    assert_eq!(
        stopped_for(&sys, "Kitchen"),
        [Some(SpeakerRemovalReason::SpeakerLost)]
    );
    assert!(stopped_for(&sys, "Office").is_empty());
    assert!(sys.fake.speaker_named("Office").is_fetching());
    assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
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

/// Proves: a leader lost from its cast is no longer polled by the speaker
/// monitor, though its stream fetch is still open, as a room a client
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
    let (sys, stream) = monitored_stream().await;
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
/// with `speaker_lost`, the stream ends, and Kitchen is sent nothing.
#[tokio::test]
async fn a_one_room_cast_whose_speaker_is_unplugged_ends() {
    let (sys, stream) = cast_to_kitchen().await;
    let kitchen = sys.ip("Kitchen");
    let from = sys.fake.next_seq();

    sys.fake.unplug("Kitchen");

    eventually(NOTICED_WITHIN, "the end of the cast", || {
        sys.coordinator().get_stream(&stream).is_none()
    })
    .await;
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
