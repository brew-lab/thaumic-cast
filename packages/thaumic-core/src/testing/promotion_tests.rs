//! A room promoted to lead a cast when its leader is removed goes through
//! STOPPED as it leaves the group and takes the stream. Clients that hear
//! that end the cast on it, so the room's transport is held: until it plays,
//! for a grace at most, and not at all once the promotion fails.

use std::time::Duration;

use crate::events::SonosEvent;
use crate::services::stream_coordinator::MEMBER_GRACE;
use crate::services::GroupRole;
use crate::sonos::types::TransportState;

use super::fake_sonos::Failure;
use super::harness::{within, TestSystem};

/// A cast in Kitchen and Office, Kitchen leading, with Office's own
/// AVTransport subscription still open from before it joined, as a stale
/// topology refresh had left one (2026-12-19).
async fn cast_in_kitchen_and_office() -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .build()
        .await;
    let stream = sys.new_stream();
    let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    assert_eq!(results[0].speaker_ip, sys.ip("Kitchen"));
    (sys, stream)
}

/// Removes Kitchen from the cast, and has Office report STOPPED while it is
/// told to play, as Sonos sends it while the room switches.
async fn remove_kitchen_while_office_reports_stopped(sys: &TestSystem, stream: &str) {
    let (office, kitchen) = (sys.ip("Office"), sys.ip("Kitchen"));
    let seq = sys.fake.next_seq();
    tokio::join!(
        sys.coordinator()
            .stop_playback_speaker(stream, &kitchen, None),
        async {
            sys.fake
                .wait_for_call(seq, |call| call.is(&office, "Play"))
                .await;
            sys.fake
                .notify_av_transport(&office, TransportState::Stopped, &sys.speaker_uri(stream))
                .await;
        }
    );
}

/// Whether the clients were told `ip` is in `state`.
fn told(sys: &TestSystem, ip: &str, state: TransportState) -> bool {
    sys.events.sonos_events().iter().any(|event| {
        matches!(event, SonosEvent::TransportState { speaker_ip, state: s, .. }
            if speaker_ip == ip && *s == state)
    })
}

/// Proves: the STOPPED a promoted room reports as it takes the stream is
/// never shown, and the PLAYING it reports next is, ending the hold.
#[tokio::test]
async fn a_promoted_room_is_not_shown_stopped_as_it_takes_the_stream() {
    within("promotion's stop held back", async {
        let (sys, stream) = cast_in_kitchen_and_office().await;
        let office = sys.ip("Office");
        sys.fake
            .fail(&office, "Play", Failure::Delay(Duration::from_millis(300)));

        remove_kitchen_while_office_reports_stopped(&sys, &stream).await;

        let session = sys.session(&stream, "Office").expect("Office plays on");
        assert_eq!(session.role, GroupRole::Coordinator);
        assert!(sys.services.sonos_state.is_transport_held(&office));

        sys.fake
            .notify_av_transport(&office, TransportState::Playing, &sys.speaker_uri(&stream))
            .await;
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == office && *state == TransportState::Playing)
            })
            .await;
        assert!(!told(&sys, &office, TransportState::Stopped));
        assert!(!sys.services.sonos_state.is_transport_held(&office));
    })
    .await;
}

/// Proves: a promoted room that never reports PLAYING is shown the STOPPED
/// it reported once the grace has passed, so the cast ends on it.
#[tokio::test]
async fn a_promoted_room_that_never_plays_is_shown_stopped_after_the_grace() {
    within("promotion's grace", async {
        let (sys, stream) = cast_in_kitchen_and_office().await;
        let office = sys.ip("Office");
        sys.fake.firewall("Office", Duration::ZERO);

        remove_kitchen_while_office_reports_stopped(&sys, &stream).await;
        assert!(!told(&sys, &office, TransportState::Stopped));

        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == office && *state == TransportState::Stopped)
            })
            .await;
        assert!(!sys.services.sonos_state.is_transport_held(&office));
    })
    .await;
}

/// Proves: a promoted room that plays, with its PLAYING event late or lost, is
/// asked and shown playing, and never the STOPPED it reported.
#[tokio::test]
async fn a_promoted_room_whose_playing_event_never_comes_is_shown_playing() {
    within("promotion asked", async {
        let (sys, stream) = cast_in_kitchen_and_office().await;
        let office = sys.ip("Office");

        remove_kitchen_while_office_reports_stopped(&sys, &stream).await;
        tokio::time::sleep(MEMBER_GRACE + Duration::from_millis(500)).await;

        assert!(told(&sys, &office, TransportState::Playing));
        assert!(!told(&sys, &office, TransportState::Stopped));
        assert!(!sys.services.sonos_state.is_transport_held(&office));
    })
    .await;
}

/// Proves: a promoted room that reports nothing in the grace is not shown
/// the STOPPED it last reported before the promotion: a room not yet
/// subscribed can play with that old record standing (2026-12-19), and
/// telling it would end the cast.
#[tokio::test]
async fn a_promoted_room_is_not_shown_a_stop_from_before_the_promotion() {
    within("promotion's grace on an old record", async {
        let (sys, stream) = cast_in_kitchen_and_office().await;
        let office = sys.ip("Office");
        sys.services
            .sonos_state
            .record_transport_state(&office, TransportState::Stopped);

        sys.coordinator()
            .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
            .await;
        let session = sys.session(&stream, "Office").expect("Office plays on");
        assert_eq!(session.role, GroupRole::Coordinator);

        while sys.services.sonos_state.is_transport_held(&office) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!told(&sys, &office, TransportState::Stopped));
    })
    .await;
}

/// Proves: a promotion that fails holds nothing afterwards, so what the room
/// reports is shown at once.
#[tokio::test]
async fn a_failed_promotion_holds_nothing() {
    within("failed promotion", async {
        let (sys, stream) = cast_in_kitchen_and_office().await;
        let office = sys.ip("Office");
        sys.fake.fail(&office, "Play", Failure::Fault(402));

        sys.coordinator()
            .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
            .await;

        assert!(sys.session(&stream, "Office").is_none());
        assert!(!sys.services.sonos_state.is_transport_held(&office));
    })
    .await;
}

/// How many times the clients were told `ip` is in `state`.
fn times_told(sys: &TestSystem, ip: &str, state: TransportState) -> usize {
    sys.events
        .sonos_events()
        .iter()
        .filter(|event| {
            matches!(event, SonosEvent::TransportState { speaker_ip, state: s, .. }
                if speaker_ip == ip && *s == state)
        })
        .count()
}

/// Promotes Office, which reports STOPPED as it takes the stream, ends
/// its session with `end`, and checks the hold ended with it: the STOPPED
/// is told once, then, and the grace that would have ended the hold tells
/// nothing more (2026-12-20: it ended one 4 s after the cast had).
async fn promotion_ends_with_the_session<F>(end: impl FnOnce(TestSystem, String) -> F)
where
    F: std::future::Future<Output = (TestSystem, String)>,
{
    let (sys, stream) = cast_in_kitchen_and_office().await;
    let office = sys.ip("Office");
    remove_kitchen_while_office_reports_stopped(&sys, &stream).await;
    assert!(sys.services.sonos_state.is_transport_held(&office));

    let (sys, _stream) = end(sys, stream).await;

    assert!(!sys.services.sonos_state.is_transport_held(&office));
    sys.events
        .wait_for_sonos(|event| {
            matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                if *speaker_ip == office && *state == TransportState::Stopped)
        })
        .await;
    tokio::time::sleep(MEMBER_GRACE + Duration::from_millis(500)).await;
    assert_eq!(times_told(&sys, &office, TransportState::Stopped), 1);
}

/// Proves: removing a promoted room ends its hold at once.
#[tokio::test]
async fn removing_a_promoted_room_ends_its_hold() {
    within("promotion ended by removal", async {
        promotion_ends_with_the_session(|sys, stream| async move {
            sys.coordinator()
                .stop_playback_speaker(&stream, &sys.ip("Office"), None)
                .await;
            assert!(sys.session(&stream, "Office").is_none());
            (sys, stream)
        })
        .await;
    })
    .await;
}

/// Proves: stopping the cast a room was promoted in ends its hold at once.
#[tokio::test]
async fn stopping_the_cast_ends_a_promotion_hold() {
    within("promotion ended by the cast's stop", async {
        promotion_ends_with_the_session(|sys, stream| async move {
            sys.coordinator().remove_stream_async(&stream).await;
            (sys, stream)
        })
        .await;
    })
    .await;
}

/// Proves: dropping the cast's guard, the sync removal, ends a promotion
/// hold at once too.
#[tokio::test]
async fn dropping_the_cast_ends_a_promotion_hold() {
    within("promotion ended by the cast's guard", async {
        promotion_ends_with_the_session(|sys, stream| async move {
            sys.coordinator().remove_stream(&stream);
            (sys, stream)
        })
        .await;
    })
    .await;
}
