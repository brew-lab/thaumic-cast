//! A cast never gets a second leader: a room added to a running cast joins
//! the room leading it, found in the grouping read fresh for the add, even
//! when the cached grouping has lost that room (as it can just after the
//! speaker reboots); when the leader cannot be found, the add fails.

use crate::services::GroupRole;

use super::fake_sonos::Failure;
use super::harness::{joins_since, within, TestSystem};

/// Drops the room `name` from the cached grouping only, as a topology
/// refresh does that hears nothing from a speaker that just booted. The
/// household itself still lists it.
fn forget_in_cache(sys: &TestSystem, name: &str) {
    let uuid = sys.uuid(name);
    sys.services
        .sonos_state
        .groups
        .write()
        .retain(|g| g.members.iter().all(|m| m.uuid != uuid));
}

/// The rooms the stream's URI was handed to with `SetAVTransportURI`.
fn given_the_stream(sys: &TestSystem, stream: &str, names: &[&str]) -> Vec<String> {
    let uri = sys.speaker_uri(stream);
    let calls = sys.fake.calls();
    names
        .iter()
        .filter(|name| {
            let ip = sys.ip(name);
            calls
                .iter()
                .any(|call| call.sets_uri_starting_with(&ip, &uri))
        })
        .map(|name| name.to_string())
        .collect()
}

/// Proves: a room added to a cast whose leader the cache has lost joins that
/// leader, found in the fresh grouping, and is never given the stream itself.
#[tokio::test]
async fn an_added_room_joins_a_leader_the_cache_has_lost() {
    within("lost leader joined", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        forget_in_cache(&sys, "Kitchen");

        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        assert_eq!(
            sys.session(&stream, "Kitchen")
                .and_then(|s| s.coordinator_uuid),
            Some(sys.uuid("Kitchen")),
            "the leader's UUID comes from the plan, not the cache"
        );

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(
            sys.outcome(&added),
            [("Office".to_string(), true)],
            "{}",
            sys.fake.format_log()
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(
            sys.session(&stream, "Office").map(|s| s.role),
            Some(GroupRole::Slave)
        );
        assert_eq!(
            given_the_stream(&sys, &stream, &["Kitchen", "Office"]),
            ["Kitchen"],
            "{}",
            sys.fake.format_log()
        );
        sys.fake.assert_no_grouped_coordinator_joined();
    })
    .await;
}

/// Proves: when the cast's leader is in no group of the fresh grouping and
/// does not answer, a room added to the cast fails at once rather than
/// leading a second copy of it.
#[tokio::test]
async fn an_added_room_fails_when_the_leader_cannot_be_found() {
    within("leader not found", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        forget_in_cache(&sys, "Kitchen");
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        sys.fake.vanish("Kitchen");
        sys.fake.unplug("Kitchen");

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(sys.outcome(&added), [("Office".to_string(), false)]);
        assert_eq!(
            added[0].error.as_deref(),
            Some("The cast's group has changed")
        );
        assert_eq!(
            given_the_stream(&sys, &stream, &["Kitchen", "Office"]),
            ["Kitchen"],
            "{}",
            sys.fake.format_log()
        );
        assert!(sys.session(&stream, "Office").is_none());
    })
    .await;
}

/// Proves: a room added to a cast whose leader has just restarted, and is in
/// no group until the household takes it back, waits for it and joins it,
/// rather than failing while the leader answers but is not listed yet (issue
/// 376).
#[tokio::test]
async fn an_added_room_waits_for_a_leader_that_is_restarting() {
    within("leader restarting", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        sys.fake.vanish("Kitchen");
        let fake = std::sync::Arc::clone(&sys.fake);
        let back = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            fake.reappear("Kitchen");
        });

        let added = sys.start_rooms(&stream, &["Office"], None).await;
        back.await.unwrap();

        assert_eq!(
            sys.outcome(&added),
            [("Office".to_string(), true)],
            "{added:?}\n{}",
            sys.fake.format_log()
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(
            given_the_stream(&sys, &stream, &["Kitchen", "Office"]),
            ["Kitchen"],
            "{}",
            sys.fake.format_log()
        );
        sys.fake.assert_no_grouped_coordinator_joined();
    })
    .await;
}

/// Proves: a room added to a cast whose leader has just restarted waits for
/// it while the room itself lists the leader nowhere, though the leader
/// already lists itself as a group of its own, and then joins it without a
/// refusal. Seen on Kitchen and Office (2026-12-22, issue 376): for 13 s
/// Kitchen listed itself alone and Office did not list Kitchen. The fake
/// refuses, with fault 800, a join to a leader the room does not list.
#[tokio::test]
async fn an_added_room_waits_until_it_lists_a_restarted_leader() {
    within("leader restarted, joining room not told", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        let office = sys.ip("Office");
        sys.fake.vanish("Kitchen");
        sys.fake.hold_grouping_on("Office");
        sys.fake.reappear("Kitchen");
        let fake = std::sync::Arc::clone(&sys.fake);
        let back = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(13)).await;
            fake.release_grouping();
        });
        let from = sys.fake.next_seq();

        let added = sys.start_rooms(&stream, &["Office"], None).await;
        back.await.unwrap();

        assert_eq!(
            sys.outcome(&added),
            [("Office".to_string(), true)],
            "{added:?}\n{}",
            sys.fake.format_log()
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(
            joins_since(&sys, from, &office),
            1,
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}

/// Proves: a Stop asked while an add waits for a restarting leader is not
/// held up behind the wait, and the add then fails as the stream has ended.
#[tokio::test]
async fn a_stop_is_not_held_up_by_an_add_waiting_for_a_restarting_leader() {
    within("stop during leader restart wait", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        sys.fake.vanish("Kitchen");
        let asked = tokio::time::Instant::now();

        let (added, stopped_after) =
            tokio::join!(sys.start_rooms(&stream, &["Office"], None), async {
                tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                sys.coordinator().remove_stream_async(&stream).await;
                asked.elapsed()
            });

        assert!(
            stopped_after < std::time::Duration::from_secs(5),
            "the Stop waited {stopped_after:?}"
        );
        assert!(
            asked.elapsed() < std::time::Duration::from_secs(5),
            "the add went on waiting: {:?}",
            asked.elapsed()
        );
        assert_eq!(sys.outcome(&added), [("Office".to_string(), false)]);
        assert_eq!(
            added[0].error.as_deref(),
            Some(format!("Stream not found: {stream}").as_str())
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
    })
    .await;
}

/// Proves: a room that refuses to join a cast's leader with fault 800, as a
/// room did while the leader it was told to join had just restarted, is told
/// again once it lists the leader, and joins it (issue 376).
#[tokio::test]
async fn a_join_refused_with_800_is_tried_again() {
    within("join refused with 800", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        let office = sys.ip("Office");
        sys.fake.fail_joins(&office, Failure::FaultOnce(800));
        let from = sys.fake.next_seq();

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(
            sys.outcome(&added),
            [("Office".to_string(), true)],
            "{added:?}\n{}",
            sys.fake.format_log()
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(
            joins_since(&sys, from, &office),
            2,
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}

/// Proves: a room that goes on refusing to join with fault 800 though it
/// lists the cast's leader is told once more only, so the add fails in a few
/// seconds rather than holding the regroup lock for the whole wait.
#[tokio::test]
async fn a_join_still_refused_with_800_is_not_tried_a_third_time() {
    within("join refused with 800 for good", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        let office = sys.ip("Office");
        sys.fake.fail_joins(&office, Failure::Fault(800));
        let from = sys.fake.next_seq();
        let asked = tokio::time::Instant::now();

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(sys.outcome(&added), [("Office".to_string(), false)]);
        assert!(
            asked.elapsed() < std::time::Duration::from_secs(6),
            "the add took {:?}",
            asked.elapsed()
        );
        assert_eq!(
            joins_since(&sys, from, &office),
            2,
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}

/// Proves: a room added to a cast whose leader has just left the room's
/// group joins the leader, though the room itself still shows the leader in
/// its group: the leader's own view decides whether it leads one
/// (2026-12-19).
#[tokio::test]
async fn an_added_room_joins_a_leader_that_just_left_its_group() {
    within("leader just left the added room's group", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .groups(&[&["Office", "Kitchen"]])
            .build()
            .await;
        sys.fake.hold_grouping_on("Office");
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        assert_eq!(sys.fake.coordinator_name_of("Kitchen"), "Kitchen");

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(
            sys.outcome(&added),
            [("Office".to_string(), true)],
            "{added:?}\n{}",
            sys.fake.format_log()
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(
            given_the_stream(&sys, &stream, &["Kitchen", "Office"]),
            ["Kitchen"],
            "{}",
            sys.fake.format_log()
        );
        sys.fake.assert_no_grouped_coordinator_joined();
    })
    .await;
}

/// Proves: a room added to a cast whose leader was moved into another group
/// in the Sonos app fails, as the leader itself reports the move.
#[tokio::test]
async fn an_added_room_fails_when_the_leader_joined_another_group() {
    within("leader regrouped", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        let stream = sys.new_stream();
        let first = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");
        sys.fake.regroup_externally("Kitchen", "Den");

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(sys.outcome(&added), [("Office".to_string(), false)]);
        assert_eq!(
            added[0].error.as_deref(),
            Some("The cast's group has changed")
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
        assert!(sys.session(&stream, "Office").is_none());
    })
    .await;
}

/// Proves: a cast started the older way, by speaker IP, while the cache had
/// lost its speaker, is found by that IP in the fresh grouping when a room is
/// added, and the room joins it.
#[tokio::test]
async fn an_added_room_joins_a_leader_started_by_ip() {
    within("leader by ip", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        forget_in_cache(&sys, "Kitchen");
        let first = sys.start(&stream, &["Kitchen"], false).await;
        assert!(first.iter().all(|r| r.success), "{first:?}");

        let added = sys.start_rooms(&stream, &["Office"], None).await;

        assert_eq!(
            sys.outcome(&added),
            [("Office".to_string(), true)],
            "{}",
            sys.fake.format_log()
        );
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        assert_eq!(
            given_the_stream(&sys, &stream, &["Kitchen", "Office"]),
            ["Kitchen"],
            "{}",
            sys.fake.format_log()
        );
    })
    .await;
}
