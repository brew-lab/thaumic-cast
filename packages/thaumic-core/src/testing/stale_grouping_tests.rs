//! Casts planned and stopped while a speaker still lists a room where it was
//! before it moved, as the speakers that did not move themselves have done for up to
//! 13 s (2026-12-30, issue 552). The room that moved is right about itself at
//! once, so only the others are held back here, but for the tests of a room
//! that its leader does not have, as seen on port 1443.

use std::time::Duration;

use crate::services::GroupRole;
use crate::sonos::types::TransportState;
use crate::sonos::Route;
use crate::stream::AudioCodec;

use super::fake_sonos::Failure;
use super::harness::{both_routes, within, TestSystem, MUSIC, PAST_CONFIRM};

/// A household of `names` on `route`, each room by itself.
async fn rooms_on(route: Route, names: &[&str]) -> TestSystem {
    TestSystem::builder()
        .speakers(names.iter().copied())
        .route(route)
        .build()
        .await
}

/// Has each of `names` go on listing the rooms as they are grouped now, on
/// either route.
fn trail(sys: &TestSystem, names: &[&str]) {
    for name in names {
        sys.fake.hold_grouping_on(name);
    }
}

/// Casts a new stream to `names`, which all start, and returns it.
async fn cast(sys: &TestSystem, names: &[&str]) -> String {
    let stream = sys.new_stream();
    start(sys, &stream, names).await;
    stream
}

/// Starts `stream` in `names`, all of which are reported as playing.
async fn start(sys: &TestSystem, stream: &str, names: &[&str]) {
    let results = sys.start_rooms(stream, names, None).await;
    assert!(
        results.iter().all(|r| r.success),
        "{results:?}\n{}",
        sys.fake.format_log()
    );
}

/// The group the room `name` is really in, sorted.
fn group_of(sys: &TestSystem, name: &str) -> Vec<String> {
    let mut groups = sys.fake.grouping().into_iter();
    groups
        .find(|group| group.iter().any(|room| room == name))
        .expect("a room of the household")
}

both_routes! {
/// Proves: a cast stopped and started again plays in both its rooms, though
/// the leader still lists the other room beside it, where it no longer is.
async fn a_cast_started_again_at_once_plays_in_every_room(route) {
    within("cast again at once", async {
        let sys = rooms_on(route, &["Kitchen", "Office"]).await;
        let first = cast(&sys, &["Kitchen", "Office"]).await;
        trail(&sys, &["Kitchen"]);
        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(group_of(&sys, "Office"), ["Office"]);

        let second = cast(&sys, &["Kitchen", "Office"]).await;
        assert_eq!(
            sys.session(&second, "Office").map(|s| s.role),
            Some(GroupRole::Slave)
        );
        assert_eq!(
            group_of(&sys, "Office"),
            ["Kitchen", "Office"],
            "reported as playing\n{}",
            sys.fake.format_log()
        );

        // They stood alone before the cast, so they do after it.
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(group_of(&sys, "Office"), ["Office"]);
    })
    .await;
}
}

both_routes! {
/// Proves: a room cast to by itself is not grouped, once that cast stops, with
/// a room that only an old list had beside it.
async fn a_room_is_not_put_back_with_one_it_had_left(route) {
    within("cast to one of the rooms", async {
        let sys = rooms_on(route, &["Kitchen", "Office"]).await;
        let first = cast(&sys, &["Kitchen", "Office"]).await;
        trail(&sys, &["Kitchen"]);
        sys.coordinator().remove_stream_async(&first).await;

        let second = cast(&sys, &["Kitchen"]).await;
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(
            sys.fake.grouping(),
            [["Kitchen"], ["Office"]],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room taken off a running cast and added again with another joins
/// it, though the other room, asked first, still lists it beside the leader.
async fn a_room_added_again_with_another_joins_the_cast(route) {
    within("added again", async {
        let sys = rooms_on(route, &["Kitchen", "Office", "Den"]).await;
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        trail(&sys, &["Den"]);
        sys.coordinator()
            .stop_playback_speaker(&stream, &sys.ip("Office"), None)
            .await;
        assert_eq!(group_of(&sys, "Office"), ["Office"]);

        start(&sys, &stream, &["Den", "Office"]).await;
        assert_eq!(
            group_of(&sys, "Kitchen"),
            ["Den", "Kitchen", "Office"],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room put back into another room's group as a cast stopped is
/// taken out of it for the next cast, though the leader still lists it with
/// itself, and goes back there again.
async fn a_room_put_back_elsewhere_joins_the_next_cast(route) {
    within("put back, then cast again", async {
        let sys = TestSystem::builder()
            .speakers(["Office", "Kitchen", "Den"])
            .groups(&[&["Den", "Kitchen"]])
            .route(route)
            .build()
            .await;
        sys.fake.play_music("Den", MUSIC);
        let first = cast(&sys, &["Office", "Kitchen"]).await;
        assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Office");
        trail(&sys, &["Office"]);
        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);

        let second = cast(&sys, &["Office", "Kitchen"]).await;
        assert_eq!(
            group_of(&sys, "Kitchen"),
            ["Kitchen", "Office"],
            "{}",
            sys.fake.format_log()
        );
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);
    })
    .await;
}
}

both_routes! {
/// Proves: a cast is not led by a room that has moved to the group of a room
/// not chosen since the first room asked last heard of it: the chosen rooms
/// play together, and the one not chosen is left out.
async fn a_room_that_has_moved_away_does_not_lead_the_cast_as_it_is(route) {
    within("leader moved", async {
        let sys = TestSystem::builder()
            .speakers(["Office", "Kitchen", "Den", "Hall", "Patio"])
            .groups(&[&["Kitchen", "Den", "Hall"]])
            .route(route)
            .build()
            .await;
        trail(&sys, &["Office"]);
        sys.fake.regroup_externally("Kitchen", "Patio");

        cast(&sys, &["Office", "Kitchen", "Den", "Hall"]).await;
        assert_eq!(group_of(&sys, "Patio"), ["Patio"]);
        assert_eq!(
            group_of(&sys, "Kitchen"),
            ["Den", "Hall", "Kitchen", "Office"]
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room taken off a running cast is not taken for one added to it in
/// the Sonos app while the leader still lists it, whether it says where it is
/// or does not answer.
async fn a_room_taken_off_a_cast_is_not_brought_back_by_an_old_list(route) {
    for silent in [false, true] {
        within("taken off, list trails", async {
            let sys = rooms_on(route, &["Kitchen", "Office"]).await;
            let stream = cast(&sys, &["Kitchen", "Office"]).await;
            trail(&sys, &["Kitchen"]);
            sys.coordinator()
                .stop_playback_speaker(&stream, &sys.ip("Office"), None)
                .await;
            assert_eq!(group_of(&sys, "Office"), ["Office"]);
            let mut wait = PAST_CONFIRM;
            if silent {
                sys.fake.fail_grouping_on("Office", Failure::Hang);
                // A room is given 0.5 s to answer.
                wait += Duration::from_millis(500);
            }

            sys.refresh_topology().await;
            tokio::time::sleep(wait).await;
            assert!(sys.session(&stream, "Office").is_none(), "silent={silent}");
        })
        .await;
    }
}
}

/// Proves: a start repeated for a cast that plays, as a client does to resume
/// it, keeps a room that has joined, though the leader does not list it yet.
/// On port 1443 the leader is the one that adds a room, so it knows.
#[tokio::test]
async fn a_repeated_start_keeps_a_room_the_leader_does_not_list_yet() {
    within("start repeated", async {
        let sys = rooms_on(Route::Upnp, &["Kitchen", "Office"]).await;
        trail(&sys, &["Kitchen"]);
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);

        start(&sys, &stream, &["Kitchen", "Office"]).await;
        assert!(sys.session(&stream, "Office").is_some());
    })
    .await;
}

/// Den, Kitchen, and Patio with Office, on `route`. Den and Patio go on listing
/// them so, and so does Kitchen over UPnP. On port 1443 a leader knows whom it
/// was told to add.
async fn office_about_to_leave_patio(route: Route) -> TestSystem {
    let sys = TestSystem::builder()
        .speakers(["Den", "Kitchen", "Patio", "Office"])
        .groups(&[&["Patio", "Office"]])
        .route(route)
        .build()
        .await;
    trail(&sys, &["Den", "Patio"]);
    if route == Route::Upnp {
        trail(&sys, &["Kitchen"]);
    }
    sys
}

/// The two ways to name the rooms of a cast: the first is asked first.
const EITHER_ORDER: [[&str; 2]; 2] = [["Kitchen", "Office"], ["Office", "Kitchen"]];

both_routes! {
/// Proves: a room that has just left another group stays in the cast while
/// others still list it there, whether the cast or someone in the Sonos app
/// moved it, though a start is repeated meanwhile and the leader is slow.
async fn a_room_stays_in_the_cast_while_others_list_it_where_it_was(route) {
    for names in EITHER_ORDER {
        for moved_in_app in [false, true] {
            within("in the cast, listed elsewhere", async {
                let sys = office_about_to_leave_patio(route).await;
                if moved_in_app {
                    sys.fake.regroup_externally("Office", "Kitchen");
                }
                let stream = cast(&sys, &names).await;
                start(&sys, &stream, &names).await;
                assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);
                sys.coordinator().settle_moves();
                sys.fake.fail_grouping_on("Kitchen", Failure::Hang);

                sys.refresh_topology().await;
                tokio::time::sleep(PAST_CONFIRM * 2).await;
                assert!(
                    sys.session(&stream, "Office").is_some(),
                    "{names:?}, moved_in_app={moved_in_app}"
                );
            })
            .await;
        }
    }
}
}

both_routes! {
/// Proves: a room stays in the cast while the list that is read lacks the
/// cast's leader, as it does for some time after that has restarted (13 s,
/// 2026-12-22).
async fn a_room_stays_in_the_cast_while_its_leader_is_in_no_list(route) {
    within("the leader has just restarted", async {
        let sys = rooms_on(route, &["Den", "Kitchen", "Office"]).await;
        sys.fake.vanish("Kitchen");
        trail(&sys, &["Den"]);
        sys.fake.reappear("Kitchen");
        // On port 1443 the list comes from a room that leads a cast.
        cast(&sys, &["Den"]).await;
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        if route == Route::Upnp {
            // As it switches to the leader.
            sys.fake
                .notify_av_transport(&sys.ip("Office"), TransportState::Stopped, "")
                .await;
        }
        sys.coordinator().settle_moves();

        sys.refresh_topology().await;
        let kitchen = sys.uuid("Kitchen");
        let listed = sys.services.sonos_state.groups.read().clone();
        assert!(listed.iter().all(|g| g.coordinator_uuid != kitchen));
        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(
            sys.session(&stream, "Office").is_some(),
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room moved to the leader in the Sonos app just before the cast,
/// and on to another room before anyone else has listed it with the leader,
/// leaves the cast.
async fn a_room_moved_on_before_a_list_had_it_in_the_cast_leaves_it(route) {
    for names in EITHER_ORDER {
        within("moved on at once", async {
            let sys = office_about_to_leave_patio(route).await;
            sys.fake.regroup_externally("Office", "Kitchen");
            let stream = cast(&sys, &names).await;
            sys.fake.release_grouping();
            sys.fake.regroup_externally("Office", "Den");

            sys.refresh_topology().await;
            tokio::time::sleep(PAST_CONFIRM).await;
            assert!(sys.session(&stream, "Office").is_none(), "{names:?}");
            assert!(sys.session(&stream, "Kitchen").is_some());
        })
        .await;
    }
}
}

/// Proves: a cast stopped before the leader lists a room that joined it leaves
/// that room alone again: by its own word, as a move of ours is trusted over a
/// list for less time than the lists have been seen to trail one, or by that
/// move if the room does not answer.
#[tokio::test]
async fn a_stop_takes_out_a_room_the_leader_does_not_list_yet() {
    for silent in [false, true] {
        within("stopped, list trails", async {
            let sys = rooms_on(Route::Upnp, &["Kitchen", "Office"]).await;
            trail(&sys, &["Kitchen"]);
            let stream = cast(&sys, &["Kitchen", "Office"]).await;
            if silent {
                sys.fake.fail_grouping_on("Office", Failure::Hang);
            } else {
                sys.coordinator().settle_moves();
            }

            sys.coordinator().remove_stream_async(&stream).await;
            assert_eq!(group_of(&sys, "Office"), ["Office"], "silent: {silent}");
        })
        .await;
    }
}

both_routes! {
/// Proves: rooms that are grouped already are not told to join, and a room of
/// theirs that does not say where it is hardly holds up the start: the list
/// is all there is to go by then.
async fn rooms_grouped_already_are_left_as_they_are(route) {
    for silent in [false, true] {
        within("a ready-made group", async {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office"])
                .groups(&[&["Kitchen", "Office"]])
                .route(route)
                .build()
                .await;
            if silent {
                sys.fake.fail_grouping_on("Office", Failure::Hang);
            }
            let asked_at = tokio::time::Instant::now();
            cast(&sys, &["Kitchen", "Office"]).await;
            assert!(
                asked_at.elapsed() < Duration::from_secs(2),
                "took {:?}",
                asked_at.elapsed()
            );
            assert!(sys.fake.joins().is_empty(), "{:?}", sys.fake.joins());
            assert_eq!(group_of(&sys, "Kitchen"), ["Kitchen", "Office"]);
        })
        .await;
    }
}
}

/// Proves: a cast to one room that stands alone asks that room where it is,
/// and waits for no other.
#[tokio::test]
async fn a_cast_to_a_room_by_itself_asks_one_speaker() {
    within("a room by itself", async {
        let sys = rooms_on(Route::Upnp, &["Kitchen", "Office", "Den"]).await;
        let from = sys.fake.next_seq();
        cast(&sys, &["Kitchen"]).await;
        let calls = sys.fake.calls_since(from);
        let reads = calls.iter().filter(|c| c.action == "GetZoneGroupState");
        assert_eq!(reads.count(), 1, "{}", sys.fake.format_log());
    })
    .await;
}

both_routes! {
/// Proves: a room added to a cast joins its leader, which has just left another
/// room's group for the cast, though the added room still lists it there.
async fn a_room_joins_a_leader_it_still_lists_in_another_group(route) {
    within("leader just left its group", async {
        let sys = TestSystem::builder()
            .speakers(["Den", "Kitchen", "Office"])
            .groups(&[&["Den", "Kitchen"]])
            .route(route)
            .build()
            .await;
        trail(&sys, &["Office"]);
        let stream = cast(&sys, &["Kitchen"]).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Kitchen"]);

        start(&sys, &stream, &["Office"]).await;
        assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);
    })
    .await;
}
}

/// Proves: on port 1443, where a room can say it is in a group whose leader
/// does not have it and then plays nothing (2026-12-22), such a room leaves
/// the cast, though not at the first look, when the leader may only trail our
/// join.
#[tokio::test]
async fn a_room_its_leader_does_not_have_leaves_the_cast_over_lan() {
    within("the leader does not have it", async {
        let sys = rooms_on(Route::Lan, &["Kitchen", "Office"]).await;
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        trail(&sys, &["Office"]);
        sys.fake.make_standalone_externally("Office");

        sys.look().await;
        assert!(sys.session(&stream, "Office").is_some());

        sys.look().await;
        assert!(sys.session(&stream, "Office").is_none());
    })
    .await;
}

/// Proves: such a room is not taken into the cast either, though a list has
/// shown it in the leader's group.
#[tokio::test]
async fn a_room_its_leader_does_not_have_is_not_taken_in_over_lan() {
    within("listed, but the leader does not have it", async {
        let sys = rooms_on(Route::Lan, &["Kitchen", "Office"]).await;
        let stream = cast(&sys, &["Kitchen"]).await;
        sys.fake.regroup_externally("Office", "Kitchen");
        sys.refresh_topology().await;
        trail(&sys, &["Office"]);
        sys.fake.make_standalone_externally("Office");

        tokio::time::sleep(PAST_CONFIRM).await;
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: a start repeated over port 1443 does not report such a room as
/// playing either.
#[tokio::test]
async fn a_repeated_start_goes_by_the_leader_over_lan() {
    within("start repeated, the leader does not have it", async {
        let sys = rooms_on(Route::Lan, &["Kitchen", "Office"]).await;
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        sys.coordinator().settle_moves();
        trail(&sys, &["Office"]);
        sys.fake.make_standalone_externally("Office");

        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert_eq!(
            sys.outcome(&results),
            [("Kitchen".to_string(), true), ("Office".to_string(), false)]
        );
        assert!(sys.session(&stream, "Office").is_none());
    })
    .await;
}

/// Proves: a group a stop has just made whole again is still there after a cast
/// to all of it, though its leader did not list the room put back yet when that
/// cast started.
#[tokio::test]
async fn a_group_made_whole_again_outlasts_the_next_cast() {
    within("a ready-made group, cast to twice", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .groups(&[&["Kitchen", "Office"]])
            .build()
            .await;
        let first = cast(&sys, &["Office"]).await;
        trail(&sys, &["Kitchen"]);
        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);

        let second = cast(&sys, &["Kitchen", "Office"]).await;
        assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);
    })
    .await;
}

/// Proves: a room chosen by its satellite is asked where it is as well: it is
/// not grouped, once the cast stops, with a room that only an old list had
/// beside it. Port 1443 lists no satellites.
#[tokio::test]
async fn a_home_theatre_chosen_by_its_satellite_is_asked_too() {
    within("chosen by its satellite", async {
        let sys = TestSystem::builder()
            .speakers(["Den", "Office", "Lounge", "Sub"])
            .home_theatre("Lounge", &["Sub"])
            .build()
            .await;
        let first = cast(&sys, &["Office", "Lounge"]).await;
        trail(&sys, &["Den", "Office"]);
        sys.coordinator().remove_stream_async(&first).await;

        let second = cast(&sys, &["Den", "Sub"]).await;
        assert_eq!(group_of(&sys, "Lounge"), ["Den", "Lounge"]);
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(group_of(&sys, "Lounge"), ["Lounge"]);
    })
    .await;
}

/// Proves: a room that led the last cast and was put back into another room's
/// group is taken out of it for the next cast, though both other rooms still
/// list it leading, and goes back there again. On port 1443 the leader is the
/// one that adds a room, so it knows.
#[tokio::test]
async fn a_leader_put_back_elsewhere_joins_the_next_cast() {
    within("leader put back, then cast again", async {
        let sys = TestSystem::builder()
            .speakers(["Den", "Kitchen", "Office"])
            .groups(&[&["Den", "Kitchen"]])
            .build()
            .await;
        let first = cast(&sys, &["Kitchen"]).await;
        start(&sys, &first, &["Office"]).await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        trail(&sys, &["Office", "Den"]);
        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);

        let second = cast(&sys, &["Office", "Kitchen"]).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Kitchen", "Office"]);
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);
    })
    .await;
}

/// Proves: over port 1443 a cast is loaded on the room that leads it, though a
/// room asked where it is still lists that room leading the group it has left
/// to another, which goes by the same id. A command for that id is answered
/// with where the group went, and follows it there.
#[tokio::test]
async fn a_cast_is_not_loaded_on_a_group_its_leader_has_left() {
    for (rooms, low_delay) in [(["Kitchen", "Office"], false), (["Kitchen", "Den"], true)] {
        within("the group went to another room", async {
            let mut builder = TestSystem::builder()
                .speakers(["Kitchen", "Office", "Den"])
                .groups(&[&["Kitchen", "Office", "Den"]])
                .codec(AudioCodec::Pcm)
                .route(Route::Lan);
            if low_delay {
                builder = builder.low_delay();
            }
            let sys = builder.build().await;
            sys.fake.hold_lan_groups_on("Den");
            sys.fake.make_standalone_externally("Kitchen");
            // Den answers last.
            sys.fake
                .fail_grouping_on("Den", Failure::Delay(Duration::from_millis(100)));

            let from = sys.fake.lan_calls().len();
            let results = sys.start_rooms(&sys.new_stream(), &rooms, None).await;
            assert!(results[0].success, "low delay: {low_delay} {results:?}");
            let calls = sys.fake.lan_calls().split_off(from);
            let loaded: Vec<&str> = calls
                .iter()
                .filter(|call| call.command == "createSession")
                .map(|call| sys.fake.speaker_at(&call.speaker_ip).name.as_str())
                .collect();
            assert_eq!(loaded, ["Kitchen"], "low delay: {low_delay}");
        })
        .await;
    }
}

/// Proves: over port 1443 a cast leaves alone the room that plays on in the
/// group its leader has left, though the first room to answer still lists the
/// leader there: for a new cast, which ends the one before it on the leader, and
/// for a room by itself that is added to that one.
#[tokio::test]
async fn a_cast_leaves_alone_the_group_its_leader_has_left() {
    let grouped: &[&[&str]] = &[&["Kitchen", "Office"], &["Hall", "Den"]];
    for (added, groups) in [(false, grouped), (true, &grouped[..1])] {
        within("the first room lists the old group", async {
            let sys = TestSystem::builder()
                .speakers(["Hall", "Den", "Kitchen", "Office"])
                .groups(groups)
                .codec(AudioCodec::Pcm)
                .route(Route::Lan)
                .build()
                .await;
            sys.fake.hold_lan_groups_on("Den");
            let old_group = sys.fake.lan_group("Kitchen");
            let first = cast(&sys, &["Kitchen"]).await;
            sys.fake.take_over_unseen("Office");

            let from = sys.fake.lan_calls().len();
            if added {
                start(&sys, &first, &["Den"]).await;
            } else {
                cast(&sys, &["Den", "Kitchen"]).await;
            }
            assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);
            let office = sys.fake.speaker_named("Office").transport_state();
            assert_eq!(office, TransportState::Playing, "added={added}");
            let calls = sys.fake.lan_calls().split_off(from);
            let changes = ["createSession", "pause", "modifyGroupMembers"];
            let to_old_group = calls.iter().find(|call| {
                changes.contains(&call.command.as_str()) && call.target.as_ref() == Some(&old_group)
            });
            assert!(to_old_group.is_none(), "added={added} {to_old_group:?}");
        })
        .await;
    }
}

/// Proves: over port 1443 a room that is told to join and never does is not
/// reported as playing, though the leader still lists it from before.
#[tokio::test]
async fn an_old_list_does_not_pass_for_a_join_over_lan() {
    within("the join never happens", async {
        let sys = rooms_on(Route::Lan, &["Kitchen", "Office"]).await;
        let first = cast(&sys, &["Kitchen", "Office"]).await;
        trail(&sys, &["Kitchen"]);
        sys.coordinator().remove_stream_async(&first).await;
        sys.fake.refuse_join("Office", "Kitchen");

        let results = sys
            .start_rooms(&sys.new_stream(), &["Kitchen", "Office"], None)
            .await;
        assert_eq!(
            sys.outcome(&results),
            [("Kitchen".to_string(), true), ("Office".to_string(), false)]
        );
    })
    .await;
}

/// Proves: over port 1443 a stop leaves alone a room that says it is in the
/// cast's group, which its leader does not have, and puts the leader back
/// where it was.
#[tokio::test]
async fn a_stop_goes_by_the_leader_over_lan() {
    within("stopped, the leader does not have it", async {
        let sys = TestSystem::builder()
            .speakers(["Den", "Kitchen", "Office"])
            .groups(&[&["Den", "Kitchen"]])
            .route(Route::Lan)
            .build()
            .await;
        let stream = cast(&sys, &["Kitchen"]).await;
        start(&sys, &stream, &["Office"]).await;
        sys.coordinator().settle_moves();
        trail(&sys, &["Office"]);
        sys.fake.make_standalone_externally("Office");

        let from = sys.fake.lan_calls().len();
        sys.coordinator().remove_stream_async(&stream).await;
        let calls = sys.fake.lan_calls().split_off(from);
        let office = sys.ip("Office");
        assert!(
            !calls
                .iter()
                .any(|call| call.speaker_ip == office && call.command == "modifyGroupMembers"),
            "{calls:?}"
        );
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);
    })
    .await;
}

both_routes! {
/// Proves: a repeated start keeps the room that follows the leader, though the
/// first room to answer has them both where they were, and the leader is slow,
/// whether that room answers in time or not.
async fn a_repeated_start_keeps_a_room_whose_leader_is_slow(route) {
    for silent in [false, true] {
        within("a slow leader", async {
            let sys = TestSystem::builder()
                .speakers(["Den", "Kitchen", "Office"])
                .groups(&[&["Den", "Kitchen", "Office"]])
                .route(route)
                .build()
                .await;
            trail(&sys, &["Den"]);
            let stream = cast(&sys, &["Kitchen", "Office"]).await;
            assert_eq!(group_of(&sys, "Kitchen"), ["Kitchen", "Office"]);
            let slow = Failure::Delay(Duration::from_secs(1));
            sys.fake.fail_grouping_on("Kitchen", slow);
            if silent {
                sys.fake.fail_grouping_on("Office", slow);
            }

            let results = sys
                .start_rooms(&stream, &["Den", "Kitchen", "Office"], None)
                .await;
            assert_eq!(
                sys.outcome(&results)
                    .into_iter()
                    .filter(|(name, _)| name != "Den")
                    .collect::<Vec<_>>(),
                [("Kitchen".to_string(), true), ("Office".to_string(), true)],
                "silent={silent} {results:?}"
            );
            assert!(sys.session(&stream, "Office").is_some());
        })
        .await;
    }
}
}

/// Proves: a room added to a cast joins it when it says it is elsewhere, though
/// the leader still lists it with itself and is slow to say so. On port 1443
/// the leader is the one that adds a room, so it knows.
#[tokio::test]
async fn a_slow_leader_does_not_overrule_a_room_that_has_answered() {
    within("a slow leader with an old list", async {
        let sys = TestSystem::builder()
            .speakers(["Den", "Patio", "Kitchen", "Office"])
            .groups(&[&["Patio", "Kitchen", "Office"]])
            .build()
            .await;
        trail(&sys, &["Den"]);
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        trail(&sys, &["Kitchen"]);
        sys.coordinator()
            .stop_playback_speaker(&stream, &sys.ip("Office"), None)
            .await;
        assert_eq!(group_of(&sys, "Office"), ["Office", "Patio"]);
        let slow = Failure::Delay(Duration::from_millis(800));
        sys.fake.fail_grouping_on("Kitchen", slow);

        start(&sys, &stream, &["Den", "Office"]).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen", "Office"]);
    })
    .await;
}

both_routes! {
/// Proves: a room that has moved to one that has just come to lead a group
/// itself is taken out of that group for the cast, and goes back there, though
/// the first room to answer has both where they were.
async fn a_room_that_follows_a_new_leader_leaves_it_first(route) {
    within("a new leader", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Attic", "Patio", "Office", "Hall", "Den"])
            .groups(&[&["Patio", "Office"], &["Hall", "Den"]])
            .route(route)
            .build()
            .await;
        let stream = cast(&sys, &["Kitchen"]).await;
        trail(&sys, &["Attic"]);
        sys.fake.make_standalone_externally("Den");
        sys.fake.regroup_externally("Office", "Den");

        start(&sys, &stream, &["Attic", "Office"]).await;
        assert_eq!(group_of(&sys, "Office"), ["Attic", "Kitchen", "Office"]);
        let old_group = sys.session(&stream, "Office").and_then(|s| s.old_group);
        assert_eq!(
            old_group.map(|old| old.coordinator_uuid),
            Some(sys.uuid("Den"))
        );
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(group_of(&sys, "Office"), ["Den", "Office"]);
    })
    .await;
}
}

both_routes! {
/// Proves: a group a stop has made whole again leads the next cast as it is,
/// though the first room to answer has its rooms by themselves.
async fn a_group_made_whole_again_leads_the_next_cast(route) {
    within("a ready-made group and another room", async {
        let sys = TestSystem::builder()
            .speakers(["Den", "Kitchen", "Office"])
            .groups(&[&["Kitchen", "Office"]])
            .route(route)
            .build()
            .await;
        let first = cast(&sys, &["Office"]).await;
        trail(&sys, &["Den"]);
        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(group_of(&sys, "Office"), ["Kitchen", "Office"]);

        let second = cast(&sys, &["Den", "Kitchen", "Office"]).await;
        assert_eq!(group_of(&sys, "Den"), ["Den", "Kitchen", "Office"]);
        sys.fake.release_grouping();
        sys.coordinator().remove_stream_async(&second).await;
        assert_eq!(sys.fake.grouping(), [vec!["Den"], vec!["Kitchen", "Office"]]);
    })
    .await;
}
}

/// Office, Kitchen, Den and Hall on `route`, in `groups`, each leader first.
async fn four_rooms(route: Route, groups: &[&[&str]]) -> TestSystem {
    TestSystem::builder()
        .speakers(["Office", "Kitchen", "Den", "Hall"])
        .groups(groups)
        .route(route)
        .build()
        .await
}

/// Kitchen leads Den, and Office leads Hall, on `route`.
async fn two_ready_made_groups(route: Route) -> TestSystem {
    four_rooms(route, &[&["Kitchen", "Den"], &["Office", "Hall"]]).await
}

/// [`two_ready_made_groups`] as they are listed before a cast.
const TWO_GROUPS: &[(&str, &[&str])] = &[
    ("Kitchen", &["Kitchen", "Den"]),
    ("Office", &["Office", "Hall"]),
];

both_routes! {
/// Proves: a room moved into another room's group in the Sonos app right after
/// it joined the cast stays there when the cast is stopped, or the room taken
/// off it, before the app has looked at the change (issue 608).
async fn a_room_moved_on_right_after_it_joined_is_left_alone(route) {
    for taken_off in [false, true] {
        within("moved on, then stopped", async {
            let sys = rooms_on(route, &["Kitchen", "Office", "Den"]).await;
            let stream = cast(&sys, &["Kitchen", "Office"]).await;
            sys.fake.regroup_externally("Office", "Den");

            let cast = sys.coordinator();
            if taken_off {
                let office = sys.ip("Office");
                cast.stop_playback_speaker(&stream, &office, None).await;
            } else {
                cast.remove_stream_async(&stream).await;
            }
            assert!(sys.session(&stream, "Office").is_none());
            assert_eq!(group_of(&sys, "Office"), ["Den", "Office"]);
            assert!(!cast.own_moves().contains_key(&sys.ip("Office")));
        })
        .await;
    }
}
}

both_routes! {
/// Proves: two rooms moved into another room's group together, right after they
/// joined the cast, both stay there when the cast is stopped.
async fn rooms_moved_on_together_are_left_alone(route) {
    within("two moved on, then stopped", async {
        let sys = four_rooms(route, &[&["Kitchen"], &["Office"], &["Den"], &["Hall"]]).await;
        let stream = cast(&sys, &["Kitchen", "Office", "Den"]).await;
        sys.fake.regroup_externally("Office", "Hall");
        sys.fake.regroup_externally("Den", "Hall");

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(group_of(&sys, "Hall"), ["Den", "Hall", "Office"]);
    })
    .await;
}
}

both_routes! {
/// Proves: a cast stopped right after its leader was taken out in the Sonos app
/// puts its other rooms back, though Sonos has handed the cast to one of them
/// and they all name that one now.
async fn rooms_whose_leader_was_taken_out_go_back(route) {
    within("leader taken out, then stopped", async {
        let sys = four_rooms(route, &[&["Kitchen"], &["Hall", "Office"], &["Den"]]).await;
        let stream = cast(&sys, &["Kitchen", "Office", "Den"]).await;
        sys.fake.make_standalone_externally("Kitchen");

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(
            sys.fake.grouping(),
            [vec!["Den"], vec!["Hall", "Office"], vec!["Kitchen"]]
        );
    })
    .await;
}
}

/// Kitchen leads Den and Hall, as it is listed before a cast.
const KITCHEN_LEADS_TWO: &[(&str, &[&str])] = &[
    ("Kitchen", &["Kitchen", "Den", "Hall"]),
    ("Office", &["Office"]),
];

both_routes! {
/// Proves: a room that led a group goes back to it when the cast that took it
/// is stopped, though the cast's leader still lists the rooms it left behind
/// under it, as from before the cast (issue 555).
async fn a_room_goes_back_to_the_group_it_led(route) {
    within("back to its group", async {
        let sys = two_ready_made_groups(route).await;
        let stream = cast(&sys, &["Office", "Hall", "Kitchen"]).await;
        assert_eq!(sys.fake.coordinator_name_of("Den"), "Den");
        sys.fake.hold_view_on("Office", TWO_GROUPS);

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(
            sys.fake.grouping(),
            [["Den", "Kitchen"], ["Hall", "Office"]],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

/// Proves: the same later in the cast, when a move of ours is no longer trusted
/// over a list. On port 1443 a leader knows whom it was told to add.
#[tokio::test]
async fn a_room_goes_back_to_the_group_it_led_later_in_the_cast() {
    within("back to its group, later", async {
        let sys = two_ready_made_groups(Route::Upnp).await;
        let stream = cast(&sys, &["Office", "Hall", "Kitchen"]).await;
        sys.fake.hold_view_on("Office", TWO_GROUPS);
        sys.coordinator().settle_moves();

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(
            sys.fake.grouping(),
            [["Den", "Kitchen"], ["Hall", "Office"]]
        );
    })
    .await;
}

both_routes! {
/// Proves: a room taken off a running cast goes back to the group it led, by
/// the word of the rooms it left behind.
async fn a_room_taken_off_a_cast_goes_back_to_the_group_it_led(route) {
    within("taken off, back to its group", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den", "Hall"]]).await;
        let stream = cast(&sys, &["Office", "Kitchen"]).await;
        let view: &[(&str, &[&str])] =
            &[("Office", &["Office", "Kitchen"]), ("Kitchen", &["Den", "Hall"])];
        // Which of them is asked first is down to chance.
        for name in ["Office", "Kitchen"] {
            sys.fake.hold_view_on(name, view);
        }

        sys.coordinator()
            .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
            .await;
        assert_eq!(
            sys.fake.grouping(),
            [vec!["Den", "Hall", "Kitchen"], vec!["Office"]]
        );
    })
    .await;
}
}

both_routes! {
/// Proves: the room that leads the cast goes back too when it is taken off,
/// though another room of the cast still lists its old partner with it: that is
/// not taken for someone having regrouped it.
async fn the_leader_taken_off_a_cast_goes_back_to_the_group_it_led(route) {
    within("leader taken off", async {
        let sys = two_ready_made_groups(route).await;
        let stream = cast(&sys, &["Kitchen", "Office"]).await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        let view: &[(&str, &[&str])] =
            &[("Kitchen", &["Kitchen", "Den", "Office"]), ("Hall", &["Hall"])];
        // Which of them is asked first is down to chance.
        for name in ["Office", "Kitchen"] {
            sys.fake.hold_view_on(name, view);
        }

        sys.coordinator()
            .stop_playback_speaker(&stream, &sys.ip("Kitchen"), None)
            .await;
        assert_eq!(
            sys.fake.grouping(),
            [vec!["Den", "Kitchen"], vec!["Hall"], vec!["Office"]]
        );
    })
    .await;
}
}

both_routes! {
/// Proves: with the leader of a group taken by a second cast, a room that an
/// earlier cast took out of it goes back to the room left behind, and not after
/// the leader, though its own list still has that one leading the group.
async fn a_room_goes_back_when_another_cast_has_the_leader(route) {
    for second in [&["Hall"][..], &["Office", "Hall"]] {
        for later in [false, true] {
            within("leader in another cast", async {
                let sys = four_rooms(route, &[&["Hall", "Kitchen", "Den"]]).await;
                let first = cast(&sys, &["Kitchen"]).await;
                trail(&sys, &["Kitchen"]);
                cast(&sys, second).await;
                assert_eq!(sys.fake.coordinator_name_of("Den"), "Den");
                if later {
                    sys.coordinator().settle_moves();
                }

                sys.coordinator().remove_stream_async(&first).await;
                assert_eq!(
                    group_of(&sys, "Kitchen"),
                    ["Den", "Kitchen"],
                    "{second:?}, later={later}\n{}",
                    sys.fake.format_log()
                );
            })
            .await;
        }
    }
}
}

both_routes! {
/// Proves: a room that left its group to lead a cast goes back to it, though
/// the only list with a leader for every group still has it there: it is not
/// taken for someone having regrouped it.
async fn the_casts_leader_goes_back_though_it_is_listed_where_it_was(route) {
    within("leader listed in its old group", async {
        let sys = four_rooms(route, &[&["Kitchen", "Office", "Den"]]).await;
        trail(&sys, &["Hall"]);
        let stream = cast(&sys, &["Office", "Kitchen"]).await;
        assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Office");
        // Den in a group whose leader is not in it.
        let view: &[(&str, &[&str])] =
            &[("Office", &["Office", "Kitchen"]), ("Kitchen", &["Den"]), ("Hall", &["Hall"])];
        sys.fake.hold_view_on("Office", view);
        sys.fake.hold_view_on("Kitchen", view);

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(
            sys.fake.grouping(),
            [vec!["Den", "Kitchen", "Office"], vec!["Hall"]],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room that left its group for a cast that then could not start goes
/// back, though only a room that still lists the old group answers.
async fn a_room_goes_back_after_a_failed_start_by_an_old_list(route) {
    within("failed start", async {
        let sys = two_ready_made_groups(route).await;
        trail(&sys, &["Office"]);
        let kitchen = sys.ip("Kitchen");
        sys.fake.fail_grouping_on("Kitchen", Failure::Fault(501));
        for play in ["Play", "playbackSession:1 loadStreamUrl"] {
            sys.fake.fail(&kitchen, play, Failure::Fault(701));
        }
        let results = sys.start_rooms(&sys.new_stream(), &["Kitchen"], None).await;
        assert!(!results[0].success, "{results:?}");
        assert_eq!(
            group_of(&sys, "Kitchen"),
            ["Den", "Kitchen"],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room goes where its old partner is now, though the list read has
/// that one in the old group, and someone has moved it to another since.
async fn a_room_follows_an_old_partner_that_was_moved_on(route) {
    within("partner moved on", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den"]]).await;
        let stream = cast(&sys, &["Office", "Kitchen"]).await;
        let view: &[(&str, &[&str])] =
            &[("Kitchen", &["Kitchen", "Den"]), ("Office", &["Office"]), ("Hall", &["Hall"])];
        sys.fake.hold_view_on("Office", view);
        sys.fake.regroup_externally("Den", "Hall");

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Hall", "Kitchen"]);
    })
    .await;
}
}

both_routes! {
/// Proves: an old partner that does not answer hardly holds up the stop, and
/// the room goes back to one that does, whether it led the cast or not.
async fn a_room_goes_back_to_the_old_partner_that_answers(route) {
    for names in [&["Office", "Kitchen"][..], &["Kitchen"]] {
        within("a silent partner", async {
            let sys = four_rooms(route, &[&["Kitchen", "Den", "Hall"]]).await;
            let stream = cast(&sys, names).await;
            sys.fake.hold_view_on(names[0], KITCHEN_LEADS_TWO);
            sys.fake.make_standalone_externally("Den");
            sys.fake.fail_grouping_on("Den", Failure::Hang);

            let stopped_at = tokio::time::Instant::now();
            sys.coordinator().remove_stream_async(&stream).await;
            assert!(
                stopped_at.elapsed() < Duration::from_secs(2),
                "took {:?}",
                stopped_at.elapsed()
            );
            assert_eq!(group_of(&sys, "Kitchen"), ["Hall", "Kitchen"], "{names:?}");
        })
        .await;
    }
}
}

both_routes! {
/// Proves: a room that led a group goes back to what is left of it while a
/// second cast plays in another room of it, though the list read still has both
/// of them under it.
async fn a_room_goes_back_to_the_old_partner_that_is_in_no_cast(route) {
    within("a partner in another cast", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den", "Hall"]]).await;
        let first = cast(&sys, &["Kitchen"]).await;
        cast(&sys, &["Den"]).await;
        sys.fake.hold_view_on("Kitchen", KITCHEN_LEADS_TWO);

        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(
            sys.fake.grouping(),
            [vec!["Den"], vec!["Hall", "Kitchen"], vec!["Office"]],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a room that led a group goes back to it after a cast it led, though
/// its list still has a room with it that was taken off the cast, and may be in
/// another one by then.
async fn a_room_goes_back_though_one_taken_off_the_cast_is_listed_with_it(route) {
    for cast_again in [false, true] {
        within("taken off, still listed", async {
            let sys = four_rooms(route, &[&["Kitchen", "Den"]]).await;
            let stream = cast(&sys, &["Kitchen"]).await;
            start(&sys, &stream, &["Office"]).await;
            trail(&sys, &["Kitchen"]);
            sys.coordinator()
                .stop_playback_speaker(&stream, &sys.ip("Office"), None)
                .await;
            if cast_again {
                cast(&sys, &["Office"]).await;
            }

            sys.coordinator().remove_stream_async(&stream).await;
            assert_eq!(
                group_of(&sys, "Kitchen"),
                ["Den", "Kitchen"],
                "cast_again={cast_again}\n{}",
                sys.fake.format_log()
            );
        })
        .await;
    }
}
}

both_routes! {
/// Proves: a room does not go after an old partner that a second cast has
/// taken, to where the list read had that one before.
async fn a_room_does_not_follow_an_old_partner_into_a_group_it_has_left(route) {
    within("partner moved, then cast to", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den"]]).await;
        let first = cast(&sys, &["Kitchen"]).await;
        sys.fake.regroup_externally("Den", "Hall");
        trail(&sys, &["Kitchen"]);
        cast(&sys, &["Den"]).await;

        sys.coordinator().remove_stream_async(&first).await;
        assert_eq!(group_of(&sys, "Kitchen"), ["Kitchen"]);
        assert_eq!(group_of(&sys, "Hall"), ["Hall"]);
    })
    .await;
}
}

both_routes! {
/// Proves: a room that someone added to the cast's leader in the Sonos app
/// stays with it after a stop, though it does not say where it is, and though
/// it was in another cast until then.
async fn a_room_stays_with_one_that_was_added_to_it(route) {
    for from_a_cast in [false, true] {
        within("a silent room added", async {
            let sys = two_ready_made_groups(route).await;
            let stream = cast(&sys, &["Kitchen"]).await;
            if from_a_cast {
                cast(&sys, &["Office", "Hall"]).await;
            }
            sys.fake.fail_grouping_on("Hall", Failure::Hang);
            sys.fake.regroup_externally("Hall", "Kitchen");

            sys.coordinator().remove_stream_async(&stream).await;
            assert_eq!(
                group_of(&sys, "Kitchen"),
                ["Hall", "Kitchen"],
                "from_a_cast={from_a_cast}\n{}",
                sys.fake.format_log()
            );
        })
        .await;
    }
}
}

both_routes! {
/// Proves: while the first old partner does not say where it is, a room does
/// not go after another one that someone has put in a group of its own.
async fn a_room_does_not_join_strangers_while_an_old_partner_is_silent(route) {
    within("a silent partner, one moved on", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den", "Hall"]]).await;
        let stream = cast(&sys, &["Kitchen"]).await;
        sys.fake.make_standalone_externally("Den");
        sys.fake.regroup_externally("Hall", "Office");
        let view: &[(&str, &[&str])] =
            &[("Kitchen", &["Kitchen", "Den"]), ("Office", &["Office", "Hall"])];
        sys.fake.hold_view_on("Kitchen", view);
        sys.fake.fail_grouping_on("Den", Failure::Hang);

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(
            group_of(&sys, "Kitchen"),
            ["Kitchen"],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: two rooms of a group go back to each other while the third does not
/// say where it is.
async fn rooms_go_back_to_each_other_while_an_old_partner_is_silent(route) {
    within("a silent partner of two", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den", "Hall"]]).await;
        let stream = cast(&sys, &["Office", "Kitchen", "Den"]).await;
        sys.fake.hold_view_on("Office", KITCHEN_LEADS_TWO);
        sys.fake.fail_grouping_on("Hall", Failure::Hang);

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(
            group_of(&sys, "Kitchen"),
            ["Den", "Kitchen"],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
}

both_routes! {
/// Proves: a cast starts in every room though it splits a ready-made group:
/// the room that led it leaves at the same moment as another one.
async fn a_cast_takes_the_leader_and_another_room_out_of_a_group(route) {
    within("a group split", async {
        let sys = four_rooms(route, &[&["Kitchen", "Den", "Hall"]]).await;
        cast(&sys, &["Office", "Kitchen", "Den"]).await;
        assert_eq!(sys.fake.grouping(), [vec!["Den", "Kitchen", "Office"], vec!["Hall"]]);
    })
    .await;
}
}

/// Proves: a stop with a list that is up to date asks no other room.
#[tokio::test]
async fn a_stop_by_an_up_to_date_list_asks_one_speaker() {
    within("nothing more asked", async {
        let sys = two_ready_made_groups(Route::Upnp).await;
        let stream = cast(&sys, &["Office", "Hall", "Kitchen"]).await;
        let from = sys.fake.next_seq();
        sys.coordinator().remove_stream_async(&stream).await;
        let calls = sys.fake.calls_since(from);
        let reads = calls.iter().filter(|c| c.action == "GetZoneGroupState");
        assert_eq!(reads.count(), 1, "{}", sys.fake.format_log());
        assert_eq!(group_of(&sys, "Kitchen"), ["Den", "Kitchen"]);
    })
    .await;
}
