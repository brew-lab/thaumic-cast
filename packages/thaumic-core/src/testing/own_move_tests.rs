//! A room a regroup of ours has just moved into a group, while the speakers
//! the topology monitor reads the grouping from still show it leading one of
//! its own. It must not be subscribed as a coordinator from such a read: its
//! own subscription would go on reporting the group's transport while it
//! follows, and a client can take that for the room's (2026-12-19).

use crate::sonos::SonosService;

use super::harness::{within, TestSystem};

/// Has every speaker but `room` go on answering with the grouping as it is
/// now, as the household's other speakers trail a move of `room`.
fn trail_everywhere_but(sys: &TestSystem, room: &str) {
    for speaker in sys.fake.speakers() {
        if speaker.name != room {
            sys.fake.hold_grouping_on(&speaker.name);
        }
    }
}

/// Whether the topology monitor holds an AVTransport subscription on `name`.
fn av_subscribed(sys: &TestSystem, name: &str) -> bool {
    sys.services
        .discovery_service
        .gena_manager()
        .is_subscribed(&sys.ip(name), SonosService::AVTransport)
}

/// Proves: a room put back into its old group as a cast stops is not taken
/// for a new coordinator from a read that still shows it leading the cast,
/// and a fresh read that agrees leaves it unsubscribed.
#[tokio::test]
async fn a_room_put_back_is_not_subscribed_from_a_read_that_trails() {
    within("put back, read trails", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio", "Office"])
            .groups(&[&["Kitchen", "Patio"]])
            .build()
            .await;
        assert!(!av_subscribed(&sys, "Patio"));
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Patio"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(sys.fake.coordinator_name_of("Patio"), "Patio");
        trail_everywhere_but(&sys, "Patio");

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(sys.fake.coordinator_name_of("Patio"), "Kitchen");
        sys.refresh_topology().await;

        assert!(!av_subscribed(&sys, "Patio"), "{}", sys.fake.format_log());

        sys.fake.release_grouping();
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Patio"));
        assert!(av_subscribed(&sys, "Kitchen"));
    })
    .await;
}

/// Proves: a room joined to a cast loses the subscription it had as a
/// coordinator, though the read still shows it leading; once the move is
/// no longer trusted over a read, a read that still shows it leading is
/// followed, and the next read that agrees with the move drops it again.
#[tokio::test]
async fn a_room_just_joined_loses_its_coordinator_subscription() {
    within("join, read trails", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .build()
            .await;
        assert!(av_subscribed(&sys, "Office"));
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        trail_everywhere_but(&sys, "Office");

        let added = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(added.iter().all(|r| r.success), "{added:?}");
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Office"), "{}", sys.fake.format_log());
        assert!(av_subscribed(&sys, "Kitchen"));

        sys.coordinator().settle_moves();
        sys.refresh_topology().await;
        assert!(av_subscribed(&sys, "Office"));

        sys.fake.release_grouping();
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Office"));
    })
    .await;
}

/// Proves: a room taken out of its group in the Sonos app after a read has
/// shown a join of ours moving it there is subscribed at once.
#[tokio::test]
async fn a_room_made_standalone_after_a_read_showed_our_move_is_followed() {
    within("join shown, then standalone in the app", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Office"));

        sys.fake.make_standalone_externally("Office");
        sys.refresh_topology().await;

        assert!(av_subscribed(&sys, "Office"), "{}", sys.fake.format_log());
    })
    .await;
}

/// Proves: a room taken out of its group in the Sonos app before any read
/// has shown a join of ours moving it there is subscribed once the move is
/// no longer trusted over a read.
#[tokio::test]
async fn a_room_made_standalone_before_a_read_showed_our_move_is_followed() {
    within("join unshown, then standalone in the app", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");

        sys.fake.make_standalone_externally("Office");
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Office"));

        sys.coordinator().settle_moves();
        sys.refresh_topology().await;
        assert!(av_subscribed(&sys, "Office"), "{}", sys.fake.format_log());
    })
    .await;
}

/// Proves: a room promoted to lead a cast just after a join of ours moved
/// it into the cast's group is subscribed as the coordinator it now is.
#[tokio::test]
async fn a_room_promoted_just_after_its_join_is_subscribed() {
    within("join, then promoted", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Office"));

        let kitchen = sys.ip("Kitchen");
        sys.coordinator()
            .stop_playback_speaker(&stream, &kitchen, None)
            .await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
        sys.refresh_topology().await;

        assert!(av_subscribed(&sys, "Office"), "{}", sys.fake.format_log());
    })
    .await;
}

/// Proves: a room a cast's stop makes leave the group it joined just before
/// stands alone, and is subscribed as the coordinator it now is.
#[tokio::test]
async fn a_room_left_alone_by_a_stop_just_after_its_join_is_subscribed() {
    within("join, then stop", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        sys.refresh_topology().await;
        assert!(!av_subscribed(&sys, "Office"));

        sys.coordinator().remove_stream_async(&stream).await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
        sys.refresh_topology().await;

        assert!(av_subscribed(&sys, "Office"), "{}", sys.fake.format_log());
    })
    .await;
}

/// Proves: a follower a cast drops just after a join of ours moved it into
/// the cast's group, before any read showed the join, stands alone and is
/// subscribed as the coordinator it now is.
#[tokio::test]
async fn a_follower_dropped_just_after_its_join_is_subscribed() {
    within("join, then follower dropped", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");

        let office = sys.ip("Office");
        sys.coordinator()
            .stop_playback_speaker(&stream, &office, None)
            .await;
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
        sys.refresh_topology().await;

        assert!(av_subscribed(&sys, "Office"), "{}", sys.fake.format_log());
    })
    .await;
}
