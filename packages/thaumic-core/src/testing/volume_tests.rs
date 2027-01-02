//! Volume and mute against the fake household on each route: each room's
//! own level, each group's level, the start level, and the levels the
//! speakers report reaching the services.

use std::collections::HashMap;
use std::time::Duration;

use crate::events::{BroadcastEvent, SonosEvent, StreamEvent};
use crate::services::start_volume::StartVolumeRequest;
use crate::sonos::Route;

use super::fake_sonos::Failure;
use super::harness::{both_routes, eventually, within, TestSystem};

fn limit(level: u8) -> StartVolumeRequest {
    StartVolumeRequest {
        limit: Some(level),
        rooms: HashMap::new(),
    }
}

/// The action a room's level is read with on `route`, for injecting a
/// failure into it.
fn read_volume_action(route: Route) -> &'static str {
    match route {
        Route::Lan => "playerVolume:1 getVolume",
        _ => "GetVolume",
    }
}

/// Fails the test if a call went to the route the household is not on.
fn assert_only_on(sys: &TestSystem, route: Route, soap_from: usize) {
    match route {
        Route::Lan => assert!(
            sys.fake.calls_since(soap_from).is_empty(),
            "{}",
            sys.fake.format_log()
        ),
        _ => assert!(sys.fake.lan_calls().is_empty()),
    }
}

both_routes! {
/// Proves: a room's own level and mute and a group's level and mute are
/// read and set through the household's route, on the room or the group's
/// coordinator, and nothing goes to the other route.
async fn each_room_and_each_group_is_set_through_its_route(route) {
    within("volume", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Dining Room", "Office"])
            .groups(&[&["Kitchen", "Dining Room"]])
            .route(route)
            .build()
            .await;
        let sonos = sys.services.sonos.as_ref();
        let kitchen = sys.ip("Kitchen");
        let dining = sys.ip("Dining Room");
        let office = sys.ip("Office");
        let kitchen_before = sys.fake.speaker_named("Kitchen").volume();
        let seq = sys.fake.next_seq();

        sonos.set_speaker_volume(&dining, 33).await.expect("room level");
        assert_eq!(sys.fake.speaker_named("Dining Room").volume(), 33);
        assert_eq!(sonos.get_speaker_volume(&dining).await.unwrap(), 33);
        assert_eq!(sys.fake.speaker_named("Kitchen").volume(), kitchen_before);

        sonos.set_speaker_mute(&office, true).await.expect("room mute");
        assert!(sys.fake.speaker_named("Office").muted());
        assert!(sonos.get_speaker_mute(&office).await.unwrap());
        assert!(!sonos.get_speaker_output_fixed(&office).await.unwrap());

        sonos.set_group_volume(&kitchen, 40).await.expect("group level");
        assert_eq!(sys.fake.speaker_named("Kitchen").group_volume(), 40);
        assert_eq!(sonos.get_group_volume(&kitchen).await.unwrap(), 40);
        sonos.set_group_mute(&kitchen, true).await.expect("group mute");
        assert!(sonos.get_group_mute(&kitchen).await.unwrap());

        assert_only_on(&sys, route, seq);
    })
    .await;
}
}

/// Sets the level of Kitchen's group, and says whether Sonos was told to
/// record the rooms' levels first.
async fn recorded(sys: &TestSystem, level: u8) -> bool {
    let kitchen = sys.ip("Kitchen");
    let seq = sys.fake.next_seq();
    let sonos = sys.services.sonos.as_ref();
    sonos.set_group_volume(&kitchen, level).await.unwrap();
    let calls = sys.fake.calls_since(seq);
    let sent: Vec<&str> = calls
        .iter()
        .filter(|call| call.action != "GetGroupVolume")
        .map(|call| call.action.as_str())
        .collect();
    match sent[..] {
        ["SetGroupVolume"] => false,
        ["SnapshotGroupVolume", "SetGroupVolume"] => true,
        _ => panic!("{sent:?}"),
    }
}

/// Proves: Sonos is told to record the rooms' levels before a group change
/// when anything but a group change of ours moved them since the last one, so
/// that it does not share the change out from old levels (issue #346). It is
/// not told to in between, as the rooms' balance would be lost at 0.
#[tokio::test]
async fn the_rooms_levels_are_recorded_only_when_something_else_moved_them() {
    within("group level", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Dining Room", "Office"])
            .groups(&[&["Kitchen", "Dining Room"]])
            .build()
            .await;
        let sonos = sys.services.sonos.as_ref();
        let (dining, office) = (sys.ip("Dining Room"), sys.ip("Office"));
        let uuid = sys.uuid("Kitchen");
        assert!(recorded(&sys, 20).await, "the first change");
        assert!(!recorded(&sys, 0).await, "down to 0");
        assert!(!recorded(&sys, 20).await, "and back");

        // At 0 the levels say nothing of the balance, so the old record stays.
        assert!(!recorded(&sys, 0).await);
        sonos.set_speaker_volume(&office, 12).await.unwrap();
        assert!(
            !recorded(&sys, 20).await,
            "up from 0 after another room was set"
        );

        sonos.set_speaker_volume(&dining, 33).await.unwrap();
        assert!(
            recorded(&sys, 22).await,
            "a room set by us, not in the group's level yet"
        );
        assert!(!recorded(&sys, 24).await);

        sys.fake.speaker_named("Kitchen").set_group_volume(31);
        assert!(recorded(&sys, 26).await, "a room set in another app");
        assert!(!recorded(&sys, 28).await);

        sonos.join_group(&office, &uuid).await.unwrap();
        assert!(recorded(&sys, 30).await, "a room that joined");
        sonos.leave_group(&office).await.unwrap();
        assert!(recorded(&sys, 32).await, "a room that left");
    })
    .await;
}

both_routes! {
/// Proves: before a cast, each room is turned down to the limit on its own
/// through the household's route, a quiet room is left alone, and a fixed
/// output is never set.
async fn the_start_level_is_set_room_by_room_through_its_route(route) {
    within("start level", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Dining Room", "Port"])
            .groups(&[&["Kitchen", "Dining Room"]])
            .route(route)
            .build()
            .await;
        sys.fake.speaker_named("Kitchen").set_volume(72);
        sys.fake.speaker_named("Dining Room").set_volume(20);
        sys.fake.speaker_named("Port").set_output_fixed(true);
        let seq = sys.fake.next_seq();
        let stream = sys.new_stream();
        let ips: Vec<String> = ["Kitchen", "Port"].iter().map(|n| sys.ip(n)).collect();

        sys.coordinator()
            .apply_start_volume(sys.services.sonos.as_ref(), &stream, &ips, &limit(30))
            .await;

        assert_eq!(sys.fake.speaker_named("Kitchen").volume(), 30);
        assert_eq!(sys.fake.speaker_named("Dining Room").volume(), 20);
        assert_eq!(sys.fake.speaker_named("Port").volume(), 100);
        assert_only_on(&sys, route, seq);
        if route == Route::Lan {
            // One set, on the loud room's own level.
            let sets: Vec<(String, serde_json::Value)> = sys
                .fake
                .lan_calls()
                .into_iter()
                .filter(|c| c.command == "setVolume")
                .map(|c| (c.namespace, c.body))
                .collect();
            assert_eq!(
                sets,
                [("playerVolume:1".to_string(), serde_json::json!({ "volume": 30 }))]
            );
        }
    })
    .await;
}
}

both_routes! {
/// Proves: a room whose level cannot be read starts at the limit.
async fn a_room_that_cannot_be_read_starts_at_the_limit(route) {
    within("unreadable room", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .route(route)
            .build()
            .await;
        sys.fake.speaker_named("Kitchen").set_volume(10);
        sys.fake
            .fail(&sys.ip("Kitchen"), read_volume_action(route), Failure::Fault(501));
        let stream = sys.new_stream();

        sys.coordinator()
            .apply_start_volume(
                sys.services.sonos.as_ref(),
                &stream,
                &[sys.ip("Kitchen")],
                &limit(30),
            )
            .await;

        assert_eq!(sys.fake.speaker_named("Kitchen").volume(), 30);
    })
    .await;
}
}

/// Every `PlaybackStopFailed` and own level or mute sent for the room at `ip`
/// since the first `from` events, in order.
fn told_since(sys: &TestSystem, from: usize, ip: &str) -> Vec<String> {
    sys.events.all()[from..]
        .iter()
        .filter_map(|event| match event {
            BroadcastEvent::Stream(StreamEvent::PlaybackStopFailed { speaker_ip, .. })
                if speaker_ip == ip =>
            {
                Some("stop failed".to_string())
            }
            BroadcastEvent::Sonos(SonosEvent::GroupVolume {
                speaker_ip,
                volume,
                own: true,
                ..
            }) if speaker_ip == ip => Some(format!("level {volume}")),
            BroadcastEvent::Sonos(SonosEvent::GroupMute {
                speaker_ip,
                muted,
                own: true,
                ..
            }) if speaker_ip == ip => Some(format!("muted {muted}")),
            _ => None,
        })
        .collect()
}

both_routes! {
/// Proves: a room that cannot be stopped has its own level and mute sent
/// again right after clients are told: one may have dropped them as it asked
/// for the stop. They are those the speaker last reported, and not read from
/// it now, as it may not be answering.
async fn a_room_that_cannot_be_stopped_has_its_level_sent_again(route) {
    within("level sent again", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(route)
            .build()
            .await;
        let office = sys.ip("Office");
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let leave = match route {
            Route::Lan => {
                sys.fake.change_volume_in_app("Office", 14);
                "groups:1 modifyGroupMembers"
            }
            _ => {
                assert_eq!(sys.fake.notify_rendering_control(&office, 14, false).await, 200);
                "BecomeCoordinatorOfStandaloneGroup"
            }
        };
        let heard = ["level 14", "muted false"].map(String::from);
        eventually(Duration::from_secs(5), "the level reported", || {
            told_since(&sys, 0, &office).ends_with(&heard)
        })
        .await;
        // Not reported, so only a read would find it.
        sys.fake.speaker_named("Office").set_volume(40);

        sys.fake.fail(&office, leave, Failure::Fault(501));
        let from = sys.events.all().len();
        let stopped = sys.coordinator().stop_playback_speaker(&stream, &office, None).await;
        assert!(stopped.is_empty(), "{stopped:?}");
        eventually(Duration::from_secs(5), "the level and mute again", || {
            told_since(&sys, from, &office) == ["stop failed", "level 14", "muted false"]
        })
        .await;
    })
    .await;
}
}

/// Proves: the only room of a cast, which has nobody to hand it to, has its
/// own level and mute sent again too.
#[tokio::test]
async fn a_lone_room_that_cannot_be_stopped_has_its_level_sent_again() {
    within("lone room's level sent again", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start_rooms(&stream, &["Kitchen"], None).await[0].success);
        let status = sys.fake.notify_rendering_control(&kitchen, 14, true).await;
        assert_eq!(status, 200);
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::GroupMute { speaker_ip, muted: true, own: true, .. }
                    if *speaker_ip == kitchen)
            })
            .await;

        sys.fake.fail(&kitchen, "Stop", Failure::Fault(501));
        let from = sys.events.all().len();
        let stopped = sys
            .coordinator()
            .stop_playback_speaker(&stream, &kitchen, None)
            .await;
        assert!(stopped.is_empty(), "{stopped:?}");
        eventually(Duration::from_secs(5), "the level and mute again", || {
            told_since(&sys, from, &kitchen) == ["stop failed", "level 14", "muted true"]
        })
        .await;
    })
    .await;
}

/// Proves: on port 1443 a group's level the speakers push reaches the
/// services as GENA's would, and a room's own level, which counts only for
/// a room in a sync session, does not.
#[tokio::test]
async fn on_port_1443_pushed_levels_reach_the_services_from_the_source_that_counts() {
    within("pushed levels", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Dining Room"])
            .groups(&[&["Kitchen", "Dining Room"]])
            .route(Route::Lan)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");

        sys.fake.change_volume_in_app("Dining Room", 12);
        sys.fake.change_group_volume_in_app("Kitchen", 44);
        sys.events
            .wait_for_sonos(|e| {
                matches!(e, SonosEvent::GroupVolume { speaker_ip, volume: 44, own: false, .. }
                    if *speaker_ip == kitchen)
            })
            .await;
        // Processed in order: the level reached the cache, and the room's
        // own one before it went nowhere.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            sys.services
                .sonos_state
                .group_volumes
                .get(&kitchen)
                .map(|v| *v),
            Some(44)
        );
        assert!(!sys.events.sonos_events().iter().any(|e| matches!(
            e,
            SonosEvent::GroupVolume { own: true, .. } | SonosEvent::GroupMute { own: true, .. }
        )));
        // Every room's own level and every group's level was subscribed.
        let subscribes: Vec<(String, Option<String>)> = sys
            .fake
            .lan_calls()
            .into_iter()
            .filter(|c| c.command == "subscribe")
            .map(|c| (c.namespace, c.target))
            .collect();
        // Each room's own level, the group's level, and the household's
        // groups.
        assert_eq!(subscribes.len(), 4, "{subscribes:?}");
        assert!(subscribes.contains(&("groups:1".to_string(), None)));
        assert!(subscribes.contains(&(
            "groupVolume:1".to_string(),
            Some(format!("{}:1", sys.uuid("Kitchen")))
        )));
    })
    .await;
}

/// Proves: as a household moves to port 1443, the level and mute each
/// speaker pushes when it is subscribed to reach the services, with nothing
/// changed since.
#[tokio::test]
async fn the_levels_pushed_as_the_household_moves_to_port_1443_are_kept() {
    within("first levels", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let state = &sys.services.sonos_state;
        assert!(state.group_volumes.is_empty() && state.group_mutes.is_empty());
        // Every level is pushed before the last subscription is made.
        sys.fake.fail(
            &sys.ip("Kitchen"),
            "groups:1 subscribe",
            Failure::Delay(Duration::from_millis(200)),
        );

        sys.fake.set_upnp_enabled(false);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);
        eventually(Duration::from_secs(5), "the pushed levels", || {
            ["Kitchen", "Office"].iter().all(|room| {
                let ip = sys.ip(room);
                let level = sys.fake.speaker_named(room).group_volume();
                state.group_volumes.get(&ip).map(|v| *v) == Some(level)
                    && state.group_mutes.get(&ip).map(|m| *m) == Some(false)
            })
        })
        .await;
    })
    .await;
}
