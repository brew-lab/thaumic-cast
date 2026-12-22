//! Removing the room that leads a cast: Sonos hands the cast to a room that
//! followed it, which plays on without a stop, and core starts the stream
//! afresh there only where that does not work.

use crate::events::StreamEvent;
use crate::services::GroupRole;
use crate::sonos::types::TransportState;
use crate::sonos::Route;
use crate::stream::AudioCodec;

use super::fake_sonos::{Call, Failure};
use super::harness::{within, TestSystem};

const ROOMS: [&str; 3] = ["Kitchen", "Office", "Bedroom"];
const HAND_OVER: &str = "DelegateGroupCoordinationTo";

/// Casts `codec` to three rooms, Kitchen leading, takes Kitchen out after
/// `before` and a topology refresh, checks that the other two play on as one
/// group, and returns the system with what the speakers were told meanwhile.
async fn remove_kitchen(
    codec: AudioCodec,
    before: impl FnOnce(&TestSystem),
) -> (TestSystem, Vec<Call>) {
    remove_kitchen_on(Route::Upnp, codec, before).await
}

/// [`remove_kitchen`] with the household controlled over `route`.
async fn remove_kitchen_on(
    route: Route,
    codec: AudioCodec,
    before: impl FnOnce(&TestSystem),
) -> (TestSystem, Vec<Call>) {
    let sys = TestSystem::builder()
        // The Den keeps the household from having no groups when the cast's own
        // is reported without a leader.
        .speakers(ROOMS.into_iter().chain(["Den"]))
        .codec(codec)
        .route(route)
        .build()
        .await;
    let stream = sys.new_stream();
    let results = sys.start_rooms(&stream, &ROOMS, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    let kitchen = sys.ip("Kitchen");
    assert_eq!(results[0].speaker_ip, kitchen);
    before(&sys);
    sys.refresh_topology().await;

    let from = sys.fake.next_seq();
    let stopped = sys
        .coordinator()
        .stop_playback_speaker(&stream, &kitchen, None)
        .await;
    assert_eq!(stopped, std::slice::from_ref(&kitchen));

    assert!(sys.session(&stream, "Kitchen").is_none());
    assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Kitchen");
    sys.events
        .wait_for_stream(|event| {
            matches!(event, StreamEvent::PlaybackStopped { speaker_ip, .. }
                if *speaker_ip == kitchen)
        })
        .await;
    assert_eq!(sys.events.playback_stopped().len(), 1);
    let (leader, follower) = match sys.session(&stream, "Office").expect("Office").role {
        GroupRole::Coordinator => ("Office", "Bedroom"),
        GroupRole::Slave => ("Bedroom", "Office"),
    };
    let session = sys.session(&stream, follower).expect("the follower");
    assert_eq!(session.role, GroupRole::Slave);
    assert_eq!(session.coordinator_ip, Some(sys.ip(leader)));
    assert_eq!(sys.fake.coordinator_name_of(leader), leader);
    assert_eq!(sys.fake.coordinator_name_of(follower), leader);
    assert_eq!(
        sys.fake.speaker_named(leader).transport_state(),
        TransportState::Playing
    );
    assert!(sys.fake.speaker_named(leader).is_fetching());

    let mut calls = sys.fake.calls_since(from);
    calls.retain(|call| !call.is_gena() && !call.action.starts_with("Get"));
    (sys, calls)
}

/// Whether any speaker was told to do `action`.
fn told(calls: &[Call], action: &str) -> bool {
    calls.iter().any(|call| call.action == action)
}

/// Proves: a PCM cast's leader hands the cast over, and nothing is sent to
/// the rooms that play on, so nothing interrupts them.
#[tokio::test]
async fn a_removed_leader_hands_the_cast_over() {
    within("hand over", async {
        let (sys, calls) = remove_kitchen(AudioCodec::Pcm, |_| {}).await;
        assert!(told(&calls, HAND_OVER), "{calls:?}");
        let kitchen = sys.ip("Kitchen");
        assert!(
            calls.iter().all(|call| call.speaker_ip == kitchen),
            "{calls:?}"
        );
    })
    .await;
}

/// Proves: a leader that refuses to hand the cast over is stopped, and the
/// stream started afresh in the next room.
#[tokio::test]
async fn a_refused_hand_over_starts_the_stream_afresh() {
    within("refused hand over", async {
        let (_sys, calls) = remove_kitchen(AudioCodec::Pcm, |sys| {
            sys.fake
                .fail(&sys.ip("Kitchen"), HAND_OVER, Failure::Fault(701));
        })
        .await;
        assert!(told(&calls, HAND_OVER) && told(&calls, "Play"), "{calls:?}");
    })
    .await;
}

/// Proves: over port 1443, which has no such hand-over, the stream is started
/// afresh in the next room.
#[tokio::test]
async fn over_port_1443_the_stream_is_started_afresh() {
    within("removed leader over port 1443", async {
        let (sys, calls) = remove_kitchen_on(Route::Lan, AudioCodec::Pcm, |_| {}).await;
        assert!(!told(&calls, HAND_OVER), "{calls:?}");
        assert!(sys.services.route.is_held());
    })
    .await;
}

/// Proves: a room handed the cast that is not seen to play it is stopped and
/// given the stream.
#[tokio::test]
async fn a_room_not_seen_to_play_on_is_given_the_stream() {
    within("unseen hand over", async {
        let (_sys, calls) = remove_kitchen(AudioCodec::Pcm, |sys| {
            for room in ["Office", "Bedroom"] {
                sys.fake
                    .fail(&sys.ip(room), "GetPositionInfo", Failure::Fault(501));
            }
        })
        .await;
        assert!(told(&calls, HAND_OVER) && told(&calls, "Play"), "{calls:?}");
    })
    .await;
}

/// Proves: other codecs, which a room cannot ask for from a byte, are started
/// afresh as before.
#[tokio::test]
async fn a_cast_that_is_not_pcm_is_started_afresh() {
    within("other codec", async {
        let (_sys, calls) = remove_kitchen(AudioCodec::Mp3, |_| {}).await;
        assert!(
            !told(&calls, HAND_OVER) && told(&calls, "Play"),
            "{calls:?}"
        );
    })
    .await;
}

/// Proves: the cast goes on in the other rooms when the speakers report its
/// group with no coordinator, and no room is lost from the groups meanwhile
/// (issue #469).
#[tokio::test]
async fn a_cast_goes_on_when_its_group_is_reported_without_a_leader() {
    within("leaderless group", async {
        let (sys, _calls) = remove_kitchen(AudioCodec::Pcm, |sys| {
            sys.fake.hold_leaderless_grouping("Kitchen");
        })
        .await;
        let groups = sys.services.sonos_state.groups.read();
        let known: usize = groups.iter().map(|g| g.members.len()).sum();
        assert_eq!(known, ROOMS.len() + 1, "{groups:?}");
    })
    .await;
}
