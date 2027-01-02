//! A speaker told to play a stream it cannot reach the companion for, end to
//! end against the fake household: the cast ends on it, saying why, and only
//! when no request came.
//!
//! These run on the steady clock (see [`super::clock`]).

use std::time::{Duration, Instant};

use crate::events::SpeakerRemovalReason;
use crate::protocol_constants::{SPEAKER_NEVER_FETCHED, SPEAKER_NOT_ANSWERING};
use crate::services::sync_group_manager::NewLeader;
use crate::sonos::types::TransportState;
use crate::stream::AudioCodec;

use super::fake_sonos::Failure;
use super::harness::{eventually, TestSystem};

/// How soon a refused speaker gives up (measured: 3.3 s).
const REFUSED: Duration = Duration::from_secs(3);

/// Past the point where a speaker that gave up at [`REFUSED`] is noticed.
const NOTICED_BY: Duration = Duration::from_secs(5);

async fn household() -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .soap_timeout(Duration::from_secs(1))
        .build()
        .await;
    let stream = sys.new_stream();
    (sys, stream)
}

/// The rooms told they stopped, in order, with the reasons.
fn stopped(sys: &TestSystem) -> Vec<(String, Option<SpeakerRemovalReason>)> {
    sys.events
        .playback_stopped()
        .into_iter()
        .map(|(_, ip, reason)| (sys.fake.speaker_at(&ip).name.clone(), reason))
        .collect()
}

/// Whether any room was said never to have requested the stream.
fn blamed_the_network(sys: &TestSystem) -> bool {
    let never_fetched = Some(SpeakerRemovalReason::NeverFetched);
    stopped(sys).iter().any(|(_, why)| *why == never_fetched)
}

/// Waits up to `limit` for the room `name` to stop as never fetched.
async fn never_fetched_within(sys: &TestSystem, name: &str, limit: Duration) {
    let told = (name.to_string(), Some(SpeakerRemovalReason::NeverFetched));
    eventually(limit, "never_fetched", || stopped(sys).contains(&told)).await;
}

/// Proves: a speaker that answers Play and gives up without a request ends
/// the cast as `never_fetched`.
#[tokio::test]
async fn a_speaker_that_never_connects_ends_the_cast_and_says_why() {
    let (sys, stream) = household().await;
    sys.fake.firewall("Kitchen", REFUSED);
    let results = sys.start(&stream, &["Kitchen"], false).await;
    assert!(results[0].success, "{results:?}");

    never_fetched_within(&sys, "Kitchen", NOTICED_BY).await;
    assert!(sys.sessions().is_empty());
}

/// Proves: a speaker that keeps trying for longer than any was seen to is
/// not waited for without end.
#[tokio::test]
async fn a_speaker_that_never_stops_trying_ends_the_cast_too() {
    let (sys, stream) = household().await;
    sys.fake.firewall("Kitchen", Duration::from_secs(60));
    sys.start(&stream, &["Kitchen"], false).await;

    never_fetched_within(&sys, "Kitchen", Duration::from_secs(18)).await;
}

/// Proves: a speaker that connects late, before it gives up, plays on, and
/// no audio need have been sent for its request to count (none is here).
#[tokio::test]
async fn a_speaker_that_connects_late_plays_on() {
    let (sys, stream) = household().await;
    sys.fake.firewall("Kitchen", REFUSED);
    sys.start(&stream, &["Kitchen"], false).await;
    tokio::time::sleep(REFUSED - Duration::from_millis(500)).await;
    sys.fake.lift_firewall("Kitchen").await;

    tokio::time::sleep(NOTICED_BY / 2).await;
    assert!(sys.session(&stream, "Kitchen").is_some());
    assert!(stopped(&sys).is_empty(), "{:?}", stopped(&sys));
}

/// Proves: a room that follows the leader is not expected to fetch.
#[tokio::test]
async fn a_room_that_follows_need_not_fetch() {
    let (sys, stream) = household().await;
    let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    assert!(sys.fake.speaker_named("Office").fetches().is_empty());
    tokio::time::sleep(NOTICED_BY).await;
    assert!(stopped(&sys).is_empty(), "{:?}", stopped(&sys));
}

/// Proves: a leader that never fetches ends its whole grouped cast, its
/// reason last.
#[tokio::test]
async fn a_leader_that_never_connects_ends_the_grouped_cast() {
    let (sys, stream) = household().await;
    sys.fake.firewall("Kitchen", REFUSED);
    sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
    never_fetched_within(&sys, "Kitchen", NOTICED_BY).await;
    assert_eq!(
        stopped(&sys).last(),
        Some(&(
            "Kitchen".to_string(),
            Some(SpeakerRemovalReason::NeverFetched)
        ))
    );
    assert!(sys.sessions().is_empty());
}

/// Proves: a cast stopped, or a speaker given another source, before it would
/// have been noticed is not reported, and the other source plays on.
#[tokio::test]
async fn a_speaker_that_left_first_is_not_reported() {
    let (sys, stream) = household().await;
    sys.fake.firewall("Kitchen", REFUSED);
    sys.fake.firewall("Office", REFUSED);
    sys.start(&stream, &["Kitchen", "Office"], false).await;
    sys.coordinator()
        .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
        .await;
    sys.fake
        .play_music("Office", "x-sonos-spotify:spotify%3atrack%3a1");

    tokio::time::sleep(NOTICED_BY).await;
    assert!(!blamed_the_network(&sys), "{:?}", stopped(&sys));
    assert_eq!(
        sys.fake.speaker_named("Office").transport_state(),
        TransportState::Playing
    );
}

/// Proves: a speaker that does not answer Play in time and never requested
/// the stream fails to start with that reason, which the desktop app hears
/// too.
#[tokio::test]
async fn an_unanswered_play_with_no_request_says_why() {
    let (sys, stream) = household().await;
    sys.fake.fail(&sys.ip("Kitchen"), "Play", Failure::Hang);
    let results = sys.start(&stream, &["Kitchen"], false).await;

    assert!(!results[0].success);
    assert_eq!(results[0].error.as_deref(), Some(SPEAKER_NEVER_FETCHED));
    never_fetched_within(&sys, "Kitchen", NOTICED_BY).await;
}

/// Proves: a speaker that hangs before it is told to play is said not to
/// answer, not to be blocked.
#[tokio::test]
async fn a_speaker_that_hangs_before_play_is_said_not_to_answer() {
    let (sys, stream) = household().await;
    sys.fake
        .fail(&sys.ip("Kitchen"), "SetAVTransportURI", Failure::Hang);
    let results = sys.start(&stream, &["Kitchen"], false).await;

    assert!(!results[0].success);
    assert_eq!(results[0].error.as_deref(), Some(SPEAKER_NOT_ANSWERING));
}

/// Proves: so is a speaker that is off or still starting up, though the
/// household still lists it.
#[tokio::test]
async fn an_unplugged_speaker_is_said_not_to_answer() {
    let (sys, stream) = household().await;
    sys.fake.unplug("Kitchen");
    let results = sys.start(&stream, &["Kitchen"], false).await;

    assert!(!results[0].success);
    assert_eq!(results[0].error.as_deref(), Some(SPEAKER_NOT_ANSWERING));
}

/// Proves: a room that takes a cast over from its leader is watched too.
#[tokio::test]
async fn a_room_that_takes_over_and_never_connects_ends_the_cast() {
    let (sys, stream) = household().await;
    sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
    sys.fake.firewall("Office", REFUSED);
    sys.coordinator()
        .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
        .await;

    never_fetched_within(&sys, "Office", NOTICED_BY).await;
    assert!(sys.sessions().is_empty());
}

/// Proves: a speaker that fetched the stream in an earlier part of the cast
/// is watched afresh when it is added again.
#[tokio::test]
async fn a_speaker_blocked_since_it_last_played_ends_the_cast() {
    let (sys, stream) = household().await;
    sys.start(&stream, &["Kitchen", "Office"], false).await;
    assert_eq!(sys.fake.speaker_named("Kitchen").fetches().len(), 1);
    sys.coordinator()
        .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
        .await;
    sys.fake.firewall("Kitchen", REFUSED);
    let results = sys.start(&stream, &["Kitchen"], false).await;
    assert!(results[0].success, "{results:?}");

    never_fetched_within(&sys, "Kitchen", NOTICED_BY).await;
}

/// Proves: a start repeated to a speaker that plays the stream already sends
/// it nothing, so it is not then expected to fetch, whatever it does next.
/// Clients repeat a start when they hear that the speaker plays.
#[tokio::test]
async fn a_repeated_start_that_sends_nothing_is_not_watched() {
    let sys = TestSystem::builder()
        .speakers(["Kitchen"])
        .codec(AudioCodec::Pcm)
        .build()
        .await;
    let stream = sys.new_stream();
    sys.start_rooms(&stream, &["Kitchen"], None).await;
    let kitchen = sys.fake.speaker_named("Kitchen");
    assert_eq!(kitchen.fetches().len(), 1);
    let playing = TransportState::Playing;
    let states = &sys.services.sonos_state.transport_states;
    states.insert(sys.ip("Kitchen"), playing);
    let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
    assert!(results[0].success, "{results:?}");
    assert_eq!(kitchen.fetches().len(), 1, "the repeat reloaded the stream");

    let stop = sys.services.sonos.stop(&sys.ip("Kitchen")).await;
    assert!(stop.is_ok(), "{stop:?}");
    tokio::time::sleep(NOTICED_BY / 2).await;
    assert!(!blamed_the_network(&sys), "{:?}", stopped(&sys));
}

/// Proves: a speaker the companion itself is stopping has not given up. The
/// stop is still being carried out as the speaker is looked at, 2 s in.
#[tokio::test]
async fn a_speaker_being_stopped_has_not_given_up() {
    let (sys, stream) = household().await;
    let kitchen = sys.ip("Kitchen");
    sys.fake.firewall("Kitchen", Duration::from_secs(60));
    let leader = NewLeader {
        stream_id: stream.clone(),
        speaker_ip: kitchen.clone(),
        since: Instant::now(),
        told: Some(SpeakerRemovalReason::NeverFetched),
    };
    sys.start(&stream, &["Kitchen"], false).await;
    let stop = async {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        // The switch back to the queue, after the Stop, takes until 2.5 s.
        sys.fake.fail(&kitchen, "SetAVTransportURI", Failure::Hang);
        sys.coordinator()
            .stop_playback_speaker(&stream, &kitchen, None)
            .await;
    };
    let (gave_up, _) = tokio::join!(sys.coordinator().gave_up_unfetched(&leader, &[]), stop);
    assert_eq!(
        gave_up, None,
        "its own stop was taken for the speaker giving up"
    );
    assert!(sys.sessions().is_empty());
}
