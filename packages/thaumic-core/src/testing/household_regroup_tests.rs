//! A cast's rooms regrouped in the Sonos app while they keep playing it, end
//! to end: the fakes push the AVTransport NOTIFYs Sonos sends when the room
//! leading a cast's group leaves it, or two rooms swap which one leads, and
//! the cast must play on in its rooms. A room that leaves for anything else
//! is still a source change.

use std::time::Duration;

use crate::events::{SonosEvent, SpeakerRemovalReason};
use crate::services::GroupRole;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;

use super::harness::{within, TestSystem};

const MUSIC: &str = "x-sonos-spotify:spotify%3atrack%3a1";

/// The IP of the room leading `stream`'s group and the IPs of its
/// followers.
fn leader_and_followers(sys: &TestSystem, stream: &str) -> (String, Vec<String>) {
    let mut leader = None;
    let mut followers = Vec::new();
    for session in sys.sessions().into_iter().filter(|s| s.stream_id == stream) {
        match session.role {
            GroupRole::Coordinator => leader = Some(session.speaker_ip),
            GroupRole::Slave => followers.push(session.speaker_ip),
        }
    }
    followers.sort();
    (leader.expect("a room leading the cast"), followers)
}

/// The room name of the speaker at `ip`.
fn name_of(sys: &TestSystem, ip: &str) -> String {
    ["Kitchen", "Office", "Den"]
        .into_iter()
        .find(|name| sys.ip(name) == ip)
        .expect("a known room")
        .to_string()
}

/// Asserts that the speaker at `ip` follows the speaker at `leader_ip` in
/// `stream`'s session.
fn assert_follows(sys: &TestSystem, stream: &str, ip: &str, leader_ip: &str) {
    let session = sys
        .session(stream, &name_of(sys, ip))
        .unwrap_or_else(|| panic!("{ip} still in the cast"));
    let leader_uuid = sys.uuid(&name_of(sys, leader_ip));
    assert_eq!(session.role, GroupRole::Slave, "{ip}: {session:?}");
    assert_eq!(session.coordinator_ip.as_deref(), Some(leader_ip));
    assert_eq!(
        session.coordinator_uuid.as_deref(),
        Some(leader_uuid.as_str())
    );
    assert_eq!(session.stream_url, format!("x-rincon:{leader_uuid}"));
}

/// Asserts that the speaker at `ip` leads `stream`'s group in its session,
/// playing the cast's own stream.
fn assert_leads(sys: &TestSystem, stream: &str, ip: &str) {
    let name = name_of(sys, ip);
    let session = sys
        .session(stream, &name)
        .unwrap_or_else(|| panic!("{ip} still in the cast"));
    assert_eq!(session.role, GroupRole::Coordinator, "{ip}: {session:?}");
    assert_eq!(session.stream_url, sys.stream_url(stream));
    assert_eq!(session.coordinator_ip, None);
    assert_eq!(
        session.coordinator_uuid.as_deref(),
        Some(sys.uuid(&name).as_str())
    );
}

/// Asserts that nothing told a client the cast, or any room of it, ended.
fn assert_cast_plays_on(sys: &TestSystem, stream: &str) {
    assert!(
        sys.events.playback_stopped().is_empty(),
        "{:?}",
        sys.events.playback_stopped()
    );
    assert!(
        !sys.events
            .sonos_events()
            .iter()
            .any(|event| matches!(event, SonosEvent::SourceChanged { .. })),
        "no source change reaches a client"
    );
    assert!(sys.coordinator().get_stream(stream).is_some());
}

/// Waits until the speaker at `ip` has its group's level followed again
/// (GroupRenderingControl) rather than its own (RenderingControl).
async fn wait_for_group_level_followed(sys: &TestSystem, ip: &str) {
    for _ in 0..100 {
        if sys
            .fake
            .subscription(ip, SonosService::RenderingControl)
            .is_none()
            && sys
                .fake
                .subscription(ip, SonosService::GroupRenderingControl)
                .is_some()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!(
        "{ip} still has its own level followed\n{}",
        sys.fake.format_log()
    );
}

/// Proves: when the room leading a cast's group leaves it in the Sonos app
/// and Sonos hands the cast's stream to a room left behind, that room leads
/// the cast's group from then on, the other room that followed the old
/// leader follows it, and no client hears of any room leaving. The old
/// leader keeps its session, so switching it to other music afterwards ends
/// it alone.
#[tokio::test]
async fn a_follower_given_the_stream_when_its_leader_leaves_carries_the_cast() {
    within("leader leaves", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys
            .start_rooms(&stream, &["Kitchen", "Office", "Den"], None)
            .await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let (old_leader, followers) = leader_and_followers(&sys, &stream);
        let (promoted, other) = (followers[0].clone(), followers[1].clone());

        sys.fake
            .notify_av_transport(
                &old_leader,
                TransportState::Stopped,
                &sys.speaker_uri(&stream),
            )
            .await;
        assert_eq!(
            sys.fake
                .notify_av_transport(
                    &promoted,
                    TransportState::Playing,
                    &sys.speaker_uri(&stream)
                )
                .await,
            200
        );

        assert_leads(&sys, &stream, &promoted);
        assert_follows(&sys, &stream, &other, &promoted);
        assert_leads(&sys, &stream, &old_leader);
        assert_cast_plays_on(&sys, &stream);

        // Its next report of the stream is just the stream.
        sys.fake
            .notify_av_transport(
                &promoted,
                TransportState::Playing,
                &sys.speaker_uri(&stream),
            )
            .await;
        assert_cast_plays_on(&sys, &stream);

        // The old leader, now on its own, is given other music.
        sys.fake
            .notify_av_transport(&old_leader, TransportState::Playing, MUSIC)
            .await;
        assert_eq!(
            sys.events.playback_stopped(),
            [(
                stream.clone(),
                old_leader.clone(),
                Some(SpeakerRemovalReason::SourceChanged)
            )]
        );
        assert_leads(&sys, &stream, &promoted);
        assert_follows(&sys, &stream, &other, &promoted);
        assert!(sys.coordinator().get_stream(&stream).is_some());
    })
    .await;
}

/// Proves: when the leader of a two-room cast leaves the group, the room
/// left carries the cast alone, and with no room following another any
/// more its group's level is followed again, as after a Remove.
#[tokio::test]
async fn a_room_left_alone_by_its_leader_follows_its_group_level_again() {
    within("leader leaves two rooms", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let (_, followers) = leader_and_followers(&sys, &stream);
        let promoted = followers[0].clone();
        assert!(sys
            .fake
            .subscription(&promoted, SonosService::RenderingControl)
            .is_some());

        sys.fake
            .notify_av_transport(
                &promoted,
                TransportState::Playing,
                &sys.speaker_uri(&stream),
            )
            .await;

        assert_leads(&sys, &stream, &promoted);
        assert_cast_plays_on(&sys, &stream);
        wait_for_group_level_followed(&sys, &promoted).await;
    })
    .await;
}

/// Runs a swap of which room leads a two-room cast, the old leader's
/// NOTIFY first when `leader_first`, and checks the cast follows it.
async fn swap(leader_first: bool) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .build()
        .await;
    let stream = sys.new_stream();
    let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    let (old_leader, followers) = leader_and_followers(&sys, &stream);
    let new_leader = followers[0].clone();
    let follows_new = format!("x-rincon:{}", sys.uuid(&name_of(&sys, &new_leader)));

    let reports = [
        (old_leader.clone(), follows_new),
        (new_leader.clone(), sys.speaker_uri(&stream)),
    ];
    let order: Vec<_> = if leader_first {
        reports.iter().collect()
    } else {
        reports.iter().rev().collect()
    };
    for (ip, uri) in order {
        assert_eq!(
            sys.fake
                .notify_av_transport(ip, TransportState::Playing, uri)
                .await,
            200
        );
    }

    assert_leads(&sys, &stream, &new_leader);
    assert_follows(&sys, &stream, &old_leader, &new_leader);
    assert_cast_plays_on(&sys, &stream);
}

/// Proves: when two rooms of a cast swap which one leads while both keep
/// playing it, and the old leader's report comes first, the cast follows
/// the swap and plays on.
#[tokio::test]
async fn a_swap_reported_by_the_old_leader_first_keeps_the_cast() {
    within("swap, leader first", swap(true)).await;
}

/// Proves: the same swap, reported by the new leader first.
#[tokio::test]
async fn a_swap_reported_by_the_new_leader_first_keeps_the_cast() {
    within("swap, follower first", swap(false)).await;
}

/// Proves: a room following the cast's leader that is grouped with a room
/// outside the cast has changed source: its session ends, and the cast
/// plays on in its leader.
#[tokio::test]
async fn a_follower_joining_a_room_outside_the_cast_changes_source() {
    within("follower joins a stranger", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let (leader, followers) = leader_and_followers(&sys, &stream);
        let follower = followers[0].clone();

        sys.fake
            .notify_av_transport(
                &follower,
                TransportState::Playing,
                &format!("x-rincon:{}", sys.uuid("Den")),
            )
            .await;

        assert_eq!(
            sys.events.playback_stopped(),
            [(
                stream.clone(),
                follower.clone(),
                Some(SpeakerRemovalReason::SourceChanged)
            )]
        );
        assert!(sys.session(&stream, &name_of(&sys, &leader)).is_some());
        assert!(sys.coordinator().get_stream(&stream).is_some());
    })
    .await;
}

/// Proves: the cast's leader switched to another app, or grouped with a
/// room outside the cast, has changed source: it ends with the room that
/// followed it, and so does the cast.
#[tokio::test]
async fn a_leader_switched_to_another_source_still_ends_the_cast() {
    within("leader changes source", async {
        for uri in [MUSIC.to_string(), "x-rincon:{Den}".to_string()] {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office", "Den"])
                .build()
                .await;
            let uri = uri.replace("{Den}", &sys.uuid("Den"));
            let stream = sys.new_stream();
            let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
            assert!(results.iter().all(|r| r.success), "{results:?}");
            let (leader, followers) = leader_and_followers(&sys, &stream);

            sys.fake
                .notify_av_transport(&leader, TransportState::Playing, &uri)
                .await;

            let mut stopped = sys.events.playback_stopped();
            stopped.sort_by(|a, b| a.1.cmp(&b.1));
            let mut expected = vec![
                (
                    stream.clone(),
                    leader.clone(),
                    Some(SpeakerRemovalReason::SourceChanged),
                ),
                (
                    stream.clone(),
                    followers[0].clone(),
                    Some(SpeakerRemovalReason::SourceChanged),
                ),
            ];
            expected.sort_by(|a, b| a.1.cmp(&b.1));
            assert_eq!(stopped, expected, "{uri}");
            assert!(sys.sessions().is_empty(), "{uri}: {:?}", sys.sessions());
            assert!(sys.coordinator().get_stream(&stream).is_none(), "{uri}");
        }
    })
    .await;
}
