//! A cast's rooms regrouped in the Sonos app while they keep playing it, end
//! to end: the fake household is regrouped, the topology refreshed (which is
//! when a room that leads a group now is subscribed to, and so can report),
//! and the fakes push the AVTransport NOTIFYs Sonos sends when the room
//! leading a cast's group leaves it, or two rooms swap which one leads; the
//! cast must play on in its rooms. A room that leaves for anything else is
//! still a source change.

use std::time::Duration;

use crate::events::{SonosEvent, SpeakerRemovalReason};
use crate::services::GroupRole;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;
use crate::sonos::Route;

use super::harness::{both_routes, within, TestSystem, MUSIC, PAST_CONFIRM};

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

/// Waits until the speaker at `ip` has its own level followed
/// (RenderingControl), as a room of a cast in which a room follows another.
async fn wait_for_own_level_followed(sys: &TestSystem, ip: &str) {
    for _ in 0..100 {
        if sys
            .fake
            .subscription(ip, SonosService::RenderingControl)
            .is_some()
            && sys
                .fake
                .subscription(ip, SonosService::GroupRenderingControl)
                .is_none()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!(
        "{ip} does not have its own level followed\n{}",
        sys.fake.format_log()
    );
}

/// Casts `stream` to `rooms` as one group and returns the IP of the room
/// leading it and those of its followers.
async fn cast(sys: &TestSystem, stream: &str, rooms: &[&str]) -> (String, Vec<String>) {
    let results = sys.start_rooms(stream, rooms, None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    // The refresh a cast's start asks for: it shows the joins, so a regroup
    // in the Sonos app read after it is followed at once.
    sys.refresh_topology().await;
    leader_and_followers(sys, stream)
}

/// Takes the room at `ip` out of its group in the Sonos app: it stops, and
/// Sonos hands the group's stream to the room that followed it first. The
/// topology is refreshed, and the room that left reports that it stopped.
async fn leave_group(sys: &TestSystem, stream: &str, ip: &str) {
    sys.fake.make_standalone_externally(&name_of(sys, ip));
    sys.refresh_topology().await;
    sys.fake
        .notify_av_transport(ip, TransportState::Stopped, &sys.speaker_uri(stream))
        .await;
}

/// The one of the two `followers` that the household has lead the other now,
/// and the other.
fn next_and_other(sys: &TestSystem, followers: &[String]) -> (String, String) {
    let next = sys.ip(&sys.fake.coordinator_name_of(&name_of(sys, &followers[0])));
    let other = followers.iter().find(|ip| **ip != next);
    (next.clone(), other.expect("a second follower").clone())
}

/// Pushes the NOTIFY of the room at `ip` reporting that it plays the
/// cast's own stream, and checks the callback took it.
async fn report_stream(sys: &TestSystem, stream: &str, ip: &str) {
    assert_eq!(
        sys.fake
            .notify_av_transport(ip, TransportState::Playing, &sys.speaker_uri(stream))
            .await,
        200
    );
}

/// Proves: when the room leading a cast's group leaves it in the Sonos app
/// and Sonos hands the cast's stream to a room left behind, that room leads
/// the cast's group from then on, the other room that followed the old
/// leader follows it, and no client hears of any room leaving. The old
/// leader, standing alone and stopped, is out of the cast, so giving it
/// other music afterwards ends nothing.
#[tokio::test]
async fn a_follower_given_the_stream_when_its_leader_leaves_carries_the_cast() {
    within("leader leaves", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (old_leader, followers) = cast(&sys, &stream, &["Kitchen", "Office", "Den"]).await;

        leave_group(&sys, &stream, &old_leader).await;
        let (promoted, other) = next_and_other(&sys, &followers);
        report_stream(&sys, &stream, &promoted).await;

        assert_leads(&sys, &stream, &promoted);
        assert_follows(&sys, &stream, &other, &promoted);
        assert!(sys.session(&stream, &name_of(&sys, &old_leader)).is_none());
        assert_cast_plays_on(&sys, &stream);

        // Its next report of the stream is just the stream.
        report_stream(&sys, &stream, &promoted).await;
        assert_cast_plays_on(&sys, &stream);

        // The old leader, now on its own, is given other music.
        sys.fake
            .notify_av_transport(&old_leader, TransportState::Playing, MUSIC)
            .await;
        assert_leads(&sys, &stream, &promoted);
        assert_follows(&sys, &stream, &other, &promoted);
        assert_cast_plays_on(&sys, &stream);
        wait_for_group_level_followed(&sys, &old_leader).await;
    })
    .await;
}

/// Proves: when the leader leaves right after the start, a room that follows
/// the room taking over stays in the cast, though that one's report is late and
/// the last state the follower reported is the STOPPED of its own switch.
#[tokio::test]
async fn a_room_following_a_new_leader_soon_after_the_start_stays() {
    within("leader leaves at once, report late", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        // No refresh after the start: the followers can still report.
        let rooms = ["Kitchen", "Office", "Den"];
        let results = sys.start_rooms(&stream, &rooms, None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let (leader, followers) = leader_and_followers(&sys, &stream);
        sys.fake.make_standalone_externally(&name_of(&sys, &leader));
        let (_, other) = next_and_other(&sys, &followers);
        sys.fake
            .notify_av_transport(&other, TransportState::Stopped, "")
            .await;

        sys.look().await;
        sys.look().await;
        assert!(sys.session(&stream, &name_of(&sys, &other)).is_some());
        assert_cast_plays_on(&sys, &stream);
    })
    .await;
}

both_routes! {
/// Proves: a room that is late to name its new leader, after the cast's leader
/// was removed in the app and Sonos moved the others along, stays in the cast.
async fn a_room_late_to_name_its_new_leader_stays(route) {
    within("leader removed, a follower trails", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .route(route)
            .build()
            .await;
        let stream = sys.new_stream();
        let rooms = ["Kitchen", "Office", "Den"];
        let (leader, _) = cast(&sys, &stream, &rooms).await;
        sys.coordinator()
            .stop_playback_speaker(&stream, &leader, None)
            .await;
        let (next, others) = leader_and_followers(&sys, &stream);
        assert_eq!(others.len(), 1);
        let [leader, next, other] = [&leader, &next, &others[0]].map(|ip| name_of(&sys, ip));
        let halfway: [(&str, &[&str]); 2] = [(&leader, &[&leader, &other]), (&next, &[&next])];
        for room in rooms {
            sys.fake.hold_view_on(room, &halfway);
        }
        sys.look().await;
        assert_eq!(leader_and_followers(&sys, &stream).1, others);
    })
    .await;
}
}

/// Proves: on port 1443, a room that follows the room taking over stays in the
/// cast, though no other lists it there yet.
#[tokio::test]
async fn a_room_its_new_leader_does_not_list_yet_stays_over_lan() {
    within("leader leaves at once, the next one trails", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .route(Route::Lan)
            .build()
            .await;
        let stream = sys.new_stream();
        let (leader, followers) = cast(&sys, &stream, &["Kitchen", "Office", "Den"]).await;
        sys.fake.make_standalone_externally(&name_of(&sys, &leader));
        let other = name_of(&sys, &next_and_other(&sys, &followers).1);
        let alone: [(&str, &[&str]); 3] = [
            ("Kitchen", &["Kitchen"]),
            ("Office", &["Office"]),
            ("Den", &["Den"]),
        ];
        for (room, _) in alone.iter().filter(|(room, _)| *room != other) {
            sys.fake.hold_view_on(room, &alone);
        }
        sys.look().await;
        assert!(sys.session(&stream, &other).is_some());
    })
    .await;
}

/// Proves: of two rooms taken out together, one following the other now, both
/// leave the cast at the same look.
#[tokio::test]
async fn two_rooms_taken_out_together_leave_the_cast() {
    within("two rooms taken out as a group", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (leader, followers) = cast(&sys, &stream, &["Kitchen", "Office", "Den"]).await;
        let [first, second] = [0, 1].map(|i| name_of(&sys, &followers[i]));
        sys.fake.make_standalone_externally(&first);
        sys.fake.regroup_externally(&second, &first);
        sys.coordinator().settle_moves();
        sys.refresh_topology().await;
        sys.fake
            .notify_av_transport(&followers[0], TransportState::Stopped, "")
            .await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert_eq!(leader_and_followers(&sys, &stream), (leader, vec![]));
    })
    .await;
}

/// Proves: a cast's leader that leaves its group in the Sonos app is asked, and
/// clients hear that it stopped with its own event late.
#[tokio::test]
async fn a_leader_that_left_is_reported_stopped_with_its_event_late() {
    within("old leader stopped", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (old_leader, followers) = cast(&sys, &stream, &["Kitchen", "Office"]).await;
        report_stream(&sys, &stream, &old_leader).await;

        sys.fake
            .make_standalone_externally(&name_of(&sys, &old_leader));
        sys.refresh_topology().await;
        report_stream(&sys, &stream, &followers[0]).await;
        assert_leads(&sys, &stream, &followers[0]);
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == old_leader && *state == TransportState::Stopped)
            })
            .await;
        assert_cast_plays_on(&sys, &stream);
    })
    .await;
}

/// Proves: after the leader left and a follower took the cast on, a room
/// added to the cast joins the room that plays it now, not the one that
/// left, and that room can be added back.
#[tokio::test]
async fn a_room_added_after_the_leader_left_joins_the_new_leader() {
    within("add after leader leaves", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (old_leader, followers) = cast(&sys, &stream, &["Kitchen", "Office"]).await;
        let promoted = followers[0].clone();
        leave_group(&sys, &stream, &old_leader).await;
        report_stream(&sys, &stream, &promoted).await;
        let promoted_name = name_of(&sys, &promoted);

        let results = sys.start_rooms(&stream, &["Den"], None).await;
        assert_eq!(sys.outcome(&results), [("Den".to_string(), true)]);
        assert_eq!(sys.fake.coordinator_name_of("Den"), promoted_name);
        assert_follows(&sys, &stream, &sys.ip("Den"), &promoted);

        let old_name = name_of(&sys, &old_leader);
        let results = sys.start_rooms(&stream, &[old_name.as_str()], None).await;
        assert_eq!(sys.outcome(&results), [(old_name.clone(), true)]);
        assert_eq!(sys.fake.coordinator_name_of(&old_name), promoted_name);
        assert_follows(&sys, &stream, &old_leader, &promoted);
        assert!(
            sys.events.playback_stopped().is_empty(),
            "{:?}",
            sys.events.playback_stopped()
        );
    })
    .await;
}

/// Proves: when the leader of a two-room cast leaves the group, the room
/// left carries the cast alone, and with no room following another any
/// more its group's level is followed again, as after a Remove, and so is
/// the old leader's.
#[tokio::test]
async fn a_room_left_alone_by_its_leader_follows_its_group_level_again() {
    within("leader leaves two rooms", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (old_leader, followers) = cast(&sys, &stream, &["Kitchen", "Office"]).await;
        let promoted = followers[0].clone();
        assert!(sys
            .fake
            .subscription(&promoted, SonosService::RenderingControl)
            .is_some());

        leave_group(&sys, &stream, &old_leader).await;
        report_stream(&sys, &stream, &promoted).await;

        assert_leads(&sys, &stream, &promoted);
        assert_eq!(sys.sessions().len(), 1, "{:?}", sys.sessions());
        assert_cast_plays_on(&sys, &stream);
        wait_for_group_level_followed(&sys, &promoted).await;
        wait_for_group_level_followed(&sys, &old_leader).await;
    })
    .await;
}

/// Runs a swap of which room leads a two-room cast and checks the cast
/// follows it. The old leader reports following the new one on the
/// subscription it has as a leader, so only before the topology refresh
/// that ends it (`leader_first`); the new leader reports the stream on the
/// subscription that refresh gives it. Without the old leader's report,
/// the topology says where it is.
async fn swap(leader_first: bool) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .build()
        .await;
    let stream = sys.new_stream();
    let (old_leader, followers) = cast(&sys, &stream, &["Kitchen", "Office"]).await;
    let new_leader = followers[0].clone();
    let follows_new = format!("x-rincon:{}", sys.uuid(&name_of(&sys, &new_leader)));
    sys.fake
        .make_standalone_externally(&name_of(&sys, &old_leader));
    sys.fake
        .group(&name_of(&sys, &new_leader), &[&name_of(&sys, &old_leader)]);

    if leader_first {
        assert_eq!(
            sys.fake
                .notify_av_transport(&old_leader, TransportState::Playing, &follows_new)
                .await,
            200
        );
    }
    sys.refresh_topology().await;
    report_stream(&sys, &stream, &new_leader).await;

    assert_leads(&sys, &stream, &new_leader);
    assert_follows(&sys, &stream, &old_leader, &new_leader);
    assert_cast_plays_on(&sys, &stream);
    wait_for_own_level_followed(&sys, &old_leader).await;
    wait_for_own_level_followed(&sys, &new_leader).await;
}

/// Proves: when two rooms of a cast swap which one leads while both keep
/// playing it, and the old leader's report comes first, the cast follows
/// the swap and plays on, each room's own level still followed.
#[tokio::test]
async fn a_swap_reported_by_the_old_leader_first_keeps_the_cast() {
    within("swap, leader first", swap(true)).await;
}

/// Proves: the same swap, reported by the new leader first (the old
/// leader, in its group by the topology, follows it at once).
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
        // No refresh after the start: the follower's subscription from
        // before it joined is still open, and it reports the change.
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

/// Proves: a follower taken out of the group, left standing stopped on the
/// cast's stream (as Sonos leaves a room that leaves a group on its own
/// last track), has left the cast: it is no new leader of it, and the
/// rooms that followed with it still follow their leader.
#[tokio::test]
async fn a_follower_left_stopped_on_the_stream_leaves_the_cast() {
    within("follower leaves, stopped", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (leader, followers) = cast(&sys, &stream, &["Kitchen", "Office", "Den"]).await;
        let (leaving, staying) = (followers[0].clone(), followers[1].clone());
        sys.fake
            .make_standalone_externally(&name_of(&sys, &leaving));
        sys.refresh_topology().await;

        sys.fake
            .notify_av_transport(&leaving, TransportState::Stopped, &sys.speaker_uri(&stream))
            .await;

        assert_eq!(
            sys.events.playback_stopped(),
            [(
                stream.clone(),
                leaving.clone(),
                Some(SpeakerRemovalReason::SourceChanged)
            )]
        );
        assert_leads(&sys, &stream, &leader);
        assert_follows(&sys, &stream, &staying, &leader);
    })
    .await;
}

/// Proves: the cast's leader switched to another app has changed source:
/// it ends with the room that followed it, and so does the cast.
#[tokio::test]
async fn a_leader_switched_to_another_app_still_ends_the_cast() {
    within("leader changes source", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (leader, followers) = cast(&sys, &stream, &["Kitchen", "Office"]).await;

        sys.fake
            .notify_av_transport(&leader, TransportState::Playing, MUSIC)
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
        assert_eq!(stopped, expected);
        assert!(sys.sessions().is_empty(), "{:?}", sys.sessions());
        assert!(sys.coordinator().get_stream(&stream).is_none());
    })
    .await;
}

/// Proves: the cast's leader grouped with a room outside the cast in the
/// Sonos app leaves the cast alone: the room that followed it keeps its
/// session, and when Sonos hands it the stream it carries the cast.
#[tokio::test]
async fn a_leader_joining_a_room_outside_the_cast_leaves_the_cast_to_its_followers() {
    within("leader joins a stranger", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let (leader, followers) = cast(&sys, &stream, &["Kitchen", "Office"]).await;
        let follower = followers[0].clone();

        // The leader's own subscription reports first.
        sys.fake
            .notify_av_transport(
                &leader,
                TransportState::Playing,
                &format!("x-rincon:{}", sys.uuid("Den")),
            )
            .await;
        assert_eq!(
            sys.events.playback_stopped(),
            [(
                stream.clone(),
                leader.clone(),
                Some(SpeakerRemovalReason::SourceChanged)
            )]
        );
        assert!(sys.session(&stream, &name_of(&sys, &follower)).is_some());
        assert!(sys.coordinator().get_stream(&stream).is_some());

        // Sonos hands the follower the stream; once the topology names it a
        // coordinator, it reports it.
        sys.fake.regroup_externally(&name_of(&sys, &leader), "Den");
        sys.refresh_topology().await;
        report_stream(&sys, &stream, &follower).await;

        assert_leads(&sys, &stream, &follower);
        assert_eq!(sys.sessions().len(), 1, "{:?}", sys.sessions());
        assert_eq!(sys.events.playback_stopped().len(), 1);
        assert!(sys.coordinator().get_stream(&stream).is_some());
        wait_for_group_level_followed(&sys, &follower).await;
    })
    .await;
}
