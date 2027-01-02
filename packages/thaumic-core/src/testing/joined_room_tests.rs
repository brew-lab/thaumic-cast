//! A room added to a cast's Sonos group in the Sonos app, end to end: the
//! fake household is regrouped, the topology refreshed, and the room must
//! become a room of the cast, which can carry it on, be taken out of it, and
//! keeps the grouping the household made when the cast stops.

use std::time::Duration;

use crate::events::{SpeakerRemovalReason, StreamEvent};
use crate::services::GroupRole;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;
use crate::sonos::Route;

use super::fake_sonos::Failure;
use super::harness::{
    both_routes, eventually, trail_everywhere_but, within, TestSystem, PAST_CONFIRM,
};

/// A household of Kitchen, Office and Den, with a cast in Kitchen.
async fn cast_in_kitchen() -> (TestSystem, String) {
    cast_in_kitchen_on(Route::Upnp).await
}

/// [`cast_in_kitchen`], in a household on `route`.
async fn cast_in_kitchen_on(route: Route) -> (TestSystem, String) {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office", "Den"])
        .route(route)
        .build()
        .await;
    let stream = sys.new_stream();
    let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    (sys, stream)
}

/// Adds `room` to Kitchen's group in the Sonos app and waits until the
/// clients hear that it plays the cast.
async fn add_in_sonos_app(sys: &TestSystem, stream: &str, room: &str) {
    sys.fake.regroup_externally(room, "Kitchen");
    sys.refresh_topology().await;
    let ip = sys.ip(room);
    sys.events
        .wait_for_stream(|event| {
            matches!(event, StreamEvent::PlaybackStarted { stream_id, speaker_ip, .. }
                if stream_id == stream && *speaker_ip == ip)
        })
        .await;
}

/// Proves: the room is recorded as following the cast's leader, nothing is
/// sent to it to make it play, and the clients hear of it once.
#[tokio::test]
async fn a_room_added_in_the_sonos_app_is_a_room_of_the_cast() {
    within("room added", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;

        let office = sys.session(&stream, "Office").expect("a room of the cast");
        assert_eq!(office.role, GroupRole::Slave);
        assert_eq!(office.coordinator_ip, Some(sys.ip("Kitchen")));
        let ip = sys.ip("Office");
        for action in ["SetAVTransportURI", "Play", "SetVolume"] {
            assert!(
                !sys.fake.calls_for(&ip).iter().any(|c| c.is(&ip, action)),
                "{action} sent to Office\n{}",
                sys.fake.format_log()
            );
        }

        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        let started = sys
            .events
            .stream_events()
            .into_iter()
            .filter(|e| matches!(e, StreamEvent::PlaybackStarted { speaker_ip, .. } if *speaker_ip == ip))
            .count();
        assert_eq!(started, 1);
        assert!(sys.session(&stream, "Den").is_none());
    })
    .await;
}

both_routes! {
/// Proves: a room added in the Sonos app that does not answer when asked whom
/// it follows waits, and is a room of the cast after the next read of the
/// grouping.
async fn an_added_room_slow_to_answer_is_taken_in_after_the_next_read(route) {
    within("added room slow once", async {
        let (sys, stream) = cast_in_kitchen_on(route).await;
        sys.fake.fail_grouping_on("Office", Failure::Hang);
        sys.fake.regroup_externally("Office", "Kitchen");
        sys.refresh_topology().await;
        // A room is given 0.5 s to answer.
        tokio::time::sleep(PAST_CONFIRM + Duration::from_millis(500)).await;
        assert!(sys.session(&stream, "Office").is_none());

        sys.fake
            .fail_grouping_on("Office", Failure::Delay(Duration::ZERO));
        sys.refresh_topology().await;
        eventually(Duration::from_secs(5), "the room of the cast", || {
            sys.session(&stream, "Office")
                .is_some_and(|office| office.role == GroupRole::Slave)
        })
        .await;
    })
    .await;
}
}

both_routes! {
/// Proves: a room moved out of the cast in the Sonos app that does not answer
/// when asked whom it follows stays, and leaves after the next read of the
/// grouping.
async fn a_departed_room_slow_to_answer_leaves_after_the_next_read(route) {
    within("departed room slow once", async {
        let (sys, stream) = cast_in_kitchen_on(route).await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        sys.fake.fail_grouping_on("Office", Failure::Hang);
        sys.fake.regroup_externally("Office", "Den");
        sys.refresh_topology().await;
        // A room is given 0.5 s to answer.
        tokio::time::sleep(PAST_CONFIRM + Duration::from_millis(500)).await;
        assert!(sys.session(&stream, "Office").is_some());

        sys.fake
            .fail_grouping_on("Office", Failure::Delay(Duration::ZERO));
        sys.refresh_topology().await;
        eventually(Duration::from_secs(5), "the room out of the cast", || {
            sys.session(&stream, "Office").is_none()
        })
        .await;
    })
    .await;
}
}

/// Proves: when the only room the cast was started in leaves the group, the
/// room added in the Sonos app may fetch the stream and carries the cast on.
#[tokio::test]
async fn an_added_room_carries_the_cast_on_when_its_leader_leaves() {
    within("leader leaves an added room", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        let office = sys.ip("Office");
        assert!(sys
            .coordinator()
            .allowed_reader_ips(&stream)
            .contains(&office));

        sys.fake.make_standalone_externally("Kitchen");
        sys.refresh_topology().await;
        sys.fake
            .notify_av_transport(&office, TransportState::Playing, &sys.speaker_uri(&stream))
            .await;

        let session = sys.session(&stream, "Office").expect("still in the cast");
        assert_eq!(session.role, GroupRole::Coordinator);
        assert!(sys.session(&stream, "Kitchen").is_none());
        assert!(sys.coordinator().get_stream(&stream).is_some());

        // Kitchen was taken away from it, so a stop does not join the two again.
        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
        assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Kitchen");
    })
    .await;
}

/// Proves: stopping the cast leaves the group as the household made it, even
/// when the cast had taken its leader out of another group.
#[tokio::test]
async fn stopping_keeps_the_group_the_household_made() {
    within("stop with an added room", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .groups(&[&["Den", "Kitchen"], &["Office"]])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        add_in_sonos_app(&sys, &stream, "Office").await;

        sys.coordinator().remove_stream_async(&stream).await;
        assert!(sys.sessions().is_empty());
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Kitchen");
    })
    .await;
}

/// Proves: a room that was added and then removed by the client leaves the
/// group and stays out of the cast, even when a refresh made just before
/// still had it in the group.
#[tokio::test]
async fn a_removed_room_does_not_come_back() {
    within("remove an added room", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        let office = sys.ip("Office");
        let before = sys.services.sonos_state.groups.read().clone();

        let stopped = sys
            .coordinator()
            .stop_playback_speaker(&stream, &office, None)
            .await;
        assert_eq!(stopped, vec![office.clone()]);
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");

        // What a read in the moment after would still say.
        *sys.services.sonos_state.groups.write() = before;
        sys.coordinator().follow_household();
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: a cast by an older client, which names a speaker for its whole
/// group, gains no rooms that client does not know of.
#[tokio::test]
async fn an_older_clients_cast_gains_no_rooms() {
    within("older client", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .groups(&[&["Kitchen", "Den"], &["Office"]])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake.regroup_externally("Office", "Kitchen");
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert_eq!(sys.sessions().len(), 1);
    })
    .await;
}

/// Proves: with two added rooms, the one that follows the room taking over
/// from the leader stays in its group when the cast stops.
#[tokio::test]
async fn added_rooms_stay_grouped_after_the_leader_changed() {
    within("stop after a handover between added rooms", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        add_in_sonos_app(&sys, &stream, "Den").await;

        sys.fake.make_standalone_externally("Kitchen");
        sys.refresh_topology().await;
        let leader = sys.fake.coordinator_name_of("Den");
        assert_ne!(leader, "Kitchen");
        assert_eq!(sys.fake.coordinator_name_of("Office"), leader);
        sys.fake
            .notify_av_transport(
                &sys.ip(&leader),
                TransportState::Playing,
                &sys.speaker_uri(&stream),
            )
            .await;
        assert_eq!(sys.sessions().len(), 2);

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(sys.fake.coordinator_name_of("Den"), leader);
        assert_eq!(sys.fake.coordinator_name_of("Office"), leader);
    })
    .await;
}

/// Proves: a room taken out in the Sonos app that reports only that it
/// stopped, naming no track, leaves the cast, and can be added again.
#[tokio::test]
async fn a_room_taken_out_and_added_again_is_back_in_the_cast() {
    within("out and in again", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        let office = sys.ip("Office");

        sys.fake.make_standalone_externally("Office");
        sys.refresh_topology().await;
        sys.fake
            .notify_av_transport(&office, TransportState::Stopped, "")
            .await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());

        sys.fake.regroup_externally("Office", "Kitchen");
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_some());
    })
    .await;
}

/// Proves: a room that was in the leader's group already, or was added to it,
/// leaves the cast when it is moved on to another room, though no list was read
/// in between.
#[tokio::test]
async fn a_room_moved_on_to_another_room_leaves_the_cast() {
    for grouped_before in [false, true] {
        within("moved on", async {
            let (sys, mut stream) = cast_in_kitchen().await;
            if grouped_before {
                sys.fake.regroup_externally("Office", "Kitchen");
                stream = sys.new_stream();
                let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
                assert!(results.iter().all(|r| r.success), "{results:?}");
            } else {
                add_in_sonos_app(&sys, &stream, "Office").await;
            }
            assert!(sys.session(&stream, "Office").is_some());

            sys.fake.regroup_externally("Office", "Den");
            sys.refresh_topology().await;
            tokio::time::sleep(PAST_CONFIRM).await;
            assert!(
                sys.session(&stream, "Office").is_none(),
                "grouped_before={grouped_before}"
            );
        })
        .await;
    }
}

/// Proves: a room Sonos has handed the stream, which has not reported it
/// yet, is not taken for one that left.
#[tokio::test]
async fn a_room_taking_over_is_not_taken_for_one_that_left() {
    within("slow handover", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        sys.fake.make_standalone_externally("Kitchen");
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_some());
    })
    .await;
}

/// Proves: that holds when the last thing the room reported is a STOPPED
/// from before it was in the cast, whether it was added in the Sonos app, was
/// grouped with the leader before the cast began (issue #476), or was told to
/// join by us.
#[tokio::test]
async fn a_room_taking_over_is_not_dropped_for_an_old_stop() {
    within("slow handover after a stop", async {
        let both = &["Kitchen", "Office"][..];
        for (came, rooms) in [
            ("added in the app", &["Kitchen"][..]),
            ("grouped before", both),
            ("told to join", both),
        ] {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office", "Den"])
                .build()
                .await;
            let office = sys.ip("Office");
            sys.fake
                .notify_av_transport(&office, TransportState::Stopped, "")
                .await;
            let stream = sys.new_stream();
            if came == "grouped before" {
                sys.fake.regroup_externally("Office", "Kitchen");
                sys.refresh_topology().await;
            }
            let results = sys.start_rooms(&stream, rooms, None).await;
            assert!(results.iter().all(|r| r.success), "{results:?}");
            if came == "added in the app" {
                add_in_sonos_app(&sys, &stream, "Office").await;
            }
            sys.refresh_topology().await;
            sys.coordinator().settle_moves();

            sys.fake.hold_subscribes(&office, SonosService::AVTransport);
            sys.fake.make_standalone_externally("Kitchen");
            // Never done: Office does not answer the SUBSCRIBE.
            let refresh = tokio::time::timeout(PAST_CONFIRM, sys.refresh_topology()).await;
            assert!(refresh.is_err());
            assert!(sys.session(&stream, "Office").is_some(), "{came}");
        }
    })
    .await;
}

/// Joins Office to the cast in Kitchen while the household goes on showing
/// the grouping from before, as it did for up to 8 s after a join
/// (2026-12-19). Office last reported the STOPPED of an earlier cast.
async fn join_office_while_the_household_trails(sys: &TestSystem, stream: &str) {
    let office = sys.ip("Office");
    sys.fake
        .notify_av_transport(&office, TransportState::Stopped, "")
        .await;
    sys.fake.hold_grouping();
    let results = sys.start_rooms(stream, &["Office"], None).await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
}

/// Proves: a room the cast has just joined is not taken for one regrouped
/// outside the cast while the household trails the join longer than our
/// own moves are trusted over it, though the last state it reported is the
/// STOPPED of an earlier cast; and the cast's stop then takes it out of the
/// group.
#[tokio::test]
async fn a_room_just_joined_stays_while_the_household_trails_the_join() {
    within("join trailed past the settle", async {
        let (sys, stream) = cast_in_kitchen().await;
        join_office_while_the_household_trails(&sys, &stream).await;

        sys.coordinator().settle_moves();
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(
            sys.session(&stream, "Office").is_some(),
            "{}",
            sys.fake.format_log()
        );

        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
    })
    .await;
}

/// Proves: a room the cast has just joined that reports STOPPED as it
/// switches, while the household still shows it where it was, is not taken
/// for one regrouped outside the cast.
#[tokio::test]
async fn a_room_just_joined_that_reports_stopped_stays() {
    within("join trailed, fresh stop", async {
        let (sys, stream) = cast_in_kitchen().await;
        join_office_while_the_household_trails(&sys, &stream).await;
        sys.fake
            .notify_av_transport(&sys.ip("Office"), TransportState::Stopped, "")
            .await;

        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(
            sys.session(&stream, "Office").is_some(),
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}

both_routes! {
/// Proves: a room the cast joined that is then taken out in the Sonos app
/// leaves the cast once a second read agrees, on UPnP if it has reported
/// STOPPED, and is back in it when added again.
async fn a_joined_room_taken_out_in_the_sonos_app_leaves_the_cast(route) {
    within("joined room taken out", async {
        let (sys, stream) = cast_in_kitchen_on(route).await;
        let office = sys.ip("Office");
        let results = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.refresh_topology().await;

        sys.fake.make_standalone_externally("Office");
        sys.refresh_topology().await;
        if route == Route::Upnp {
            sys.fake
                .notify_av_transport(&office, TransportState::Stopped, "")
                .await;
        }
        tokio::time::sleep(PAST_CONFIRM).await;
        sys.look().await;
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());

        sys.fake.regroup_externally("Office", "Kitchen");
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_some());
    })
    .await;
}
}

both_routes! {
/// Proves: a room the cast joined that is moved straight into another room's
/// group in the Sonos app leaves the cast. Nothing but the grouping tells of
/// it: a room that follows another has no AVTransport subscription, before
/// the move or after it, so it reports nothing.
async fn a_joined_room_moved_into_another_group_leaves_the_cast(route) {
    within("joined room moved to a stranger", async {
        let (sys, stream) = cast_in_kitchen_on(route).await;
        let office = sys.ip("Office");
        let results = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.refresh_topology().await;

        sys.fake.regroup_externally("Office", "Den");
        for _ in 0..2 {
            sys.refresh_topology().await;
            assert!(sys
                .fake
                .subscription(&office, SonosService::AVTransport)
                .is_none());
            tokio::time::sleep(PAST_CONFIRM).await;
        }
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());
        assert_eq!(
            sys.events.playback_stopped(),
            [(stream, office, Some(SpeakerRemovalReason::SourceChanged))]
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Den");
    })
    .await;
}
}

/// Proves: a room taken out in the Sonos app before any read has shown that
/// the cast joined it leaves the cast too: once it has said itself where it is,
/// it is subscribed to again, and reports STOPPED.
#[tokio::test]
async fn a_joined_room_taken_out_before_a_read_showed_the_join_leaves_the_cast() {
    within("taken out, join never shown", async {
        let (sys, stream) = cast_in_kitchen().await;
        let office = sys.ip("Office");
        let results = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake.make_standalone_externally("Office");
        let monitor = sys.services.discovery_service.topology_monitor();
        monitor.refresh_asked().await;
        sys.refresh_topology().await;
        // Asked for after Office's word.
        monitor.refresh_asked().await;
        sys.refresh_topology().await;
        sys.fake
            .notify_av_transport(&office, TransportState::Stopped, "")
            .await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: a room that reported STOPPED as it switched into the cast, and then
/// takes the cast over before any read has shown the join, is not taken for one
/// that left.
#[tokio::test]
async fn a_room_just_joined_that_takes_over_stays() {
    within("handed the cast, join never shown", async {
        let (sys, stream) = cast_in_kitchen().await;
        let results = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.fake
            .notify_av_transport(&sys.ip("Office"), TransportState::Stopped, "")
            .await;

        sys.fake.make_standalone_externally("Kitchen");
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_some());
    })
    .await;
}

/// Proves: a room the cast took out of another room's group is not taken for
/// one moved back into it while the household trails the join.
#[tokio::test]
async fn a_room_taken_from_a_group_stays_while_the_household_trails_the_join() {
    within("join out of a group trailed", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .groups(&[&["Kitchen"], &["Den", "Office"]])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        trail_everywhere_but(&sys, "Office");
        let results = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");

        for _ in 0..2 {
            sys.refresh_topology().await;
            tokio::time::sleep(PAST_CONFIRM).await;
        }
        assert!(
            sys.session(&stream, "Office").is_some(),
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}

/// Proves: when the cast's leader leaves, a room that follows the room taking
/// over, which has not reported the stream yet, is not taken for one moved
/// outside the cast.
#[tokio::test]
async fn a_room_following_the_one_taking_over_stays() {
    within("slow handover with a follower", async {
        let (sys, stream) = cast_in_kitchen().await;
        add_in_sonos_app(&sys, &stream, "Office").await;
        add_in_sonos_app(&sys, &stream, "Den").await;
        sys.fake.make_standalone_externally("Kitchen");
        sys.refresh_topology().await;
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_some());
        assert!(sys.session(&stream, "Den").is_some());
    })
    .await;
}
