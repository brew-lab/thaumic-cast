//! The household's route, against the fake household: UPnP switched off is
//! found on the local Control API, the route moves back when UPnP comes back
//! on, holds while a cast is live on port 1443, and is lost when
//! Authentication is on.

use std::time::Duration;

use crate::protocol_constants::SPEAKERS_UPNP_DISABLED;
use crate::services::PlaybackResult;
use crate::sonos::Route;

use super::fake_sonos::FAKE_HOUSEHOLD_ID;
use super::harness::{eventually, within, TestSystem};

/// How many GENA subscriptions the household has been asked for so far.
fn subscribes(sys: &TestSystem) -> usize {
    sys.fake
        .calls()
        .iter()
        .filter(|call| call.action == "SUBSCRIBE")
        .count()
}

/// How many times a speaker was asked which household it is in.
fn household_asks(sys: &TestSystem) -> usize {
    let expected = sys.lan.expected.lock();
    expected
        .iter()
        .filter(|(_, e)| e.household_id.is_none())
        .count()
}

/// Proves: with UPnP off from the start, the household is found on port
/// 1443: the first connection asks the player discovery named for its
/// description, with no household yet; every command then carries the
/// household it gave; and no GENA subscription is ever asked for.
#[tokio::test]
async fn with_upnp_off_the_household_is_found_on_port_1443() {
    within("detection", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio", "Office"])
            .groups(&[&["Kitchen", "Patio"]])
            .route(Route::Lan)
            .build()
            .await;

        assert_eq!(sys.route(), Route::Lan);
        let groups = sys.services.sonos_state.groups.read().clone();
        assert_eq!(groups.len(), 2, "{groups:#?}");

        let expected = sys.lan.expected.lock().clone();
        let (first_ip, first) = &expected[0];
        assert_eq!(first_ip, &sys.ip("Kitchen"));
        assert_eq!(first.player_id, sys.uuid("Kitchen"));
        assert_eq!(first.household_id, None);
        assert!(expected[1..]
            .iter()
            .all(|(_, e)| e.household_id.as_deref() == Some(FAKE_HOUSEHOLD_ID)));

        let calls = sys.fake.lan_calls();
        assert_eq!(
            (calls[0].speaker_ip.as_str(), calls[0].command.as_str()),
            (sys.ip("Kitchen").as_str(), "getGroups")
        );
        assert!(calls
            .iter()
            .all(|c| c.household_id.as_deref() == Some(FAKE_HOUSEHOLD_ID)));
        // Reads, and the volume subscriptions they keep: nothing that plays.
        let harmless = ["getGroups", "subscribe", "getPlaybackStatus"];
        assert!(calls.iter().all(|c| harmless.contains(&c.command.as_str())));
        assert_eq!(subscribes(&sys), 0, "{}", sys.fake.format_log());
    })
    .await;
}

/// Proves: UPnP switched off on a household found on UPnP moves it to port
/// 1443 at the next refresh, and switched back on moves it back.
#[tokio::test]
async fn the_route_follows_the_upnp_switch() {
    within("switch", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        assert_eq!(sys.route(), Route::Upnp);
        assert!(sys.fake.lan_calls().is_empty());

        sys.fake.set_upnp_enabled(false);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);
        assert_eq!(sys.services.sonos_state.groups.read().len(), 2);

        sys.fake.set_upnp_enabled(true);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Upnp);
    })
    .await;
}

/// Proves: while a cast is live on port 1443 the household stays there when
/// UPnP comes back on, without even asking port 1400; once nothing is live
/// it moves back to UPnP and its coordinators are subscribed.
#[tokio::test]
async fn a_live_cast_on_port_1443_holds_the_route() {
    within("hold", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(Route::Lan)
            .build()
            .await;
        let hold = sys.services.route.hold();

        sys.fake.set_upnp_enabled(true);
        let seq = sys.fake.next_seq();
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);
        assert!(
            sys.fake.calls_since(seq).is_empty(),
            "{}",
            sys.fake.format_log()
        );

        drop(hold);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Upnp);
        for room in ["Kitchen", "Office"] {
            assert!(
                sys.fake
                    .calls()
                    .iter()
                    .any(|c| c.is(&sys.ip(room), "SUBSCRIBE")
                        && c.service == crate::sonos::SonosService::AVTransport),
                "{room} not subscribed:\n{}",
                sys.fake.format_log()
            );
        }
    })
    .await;
}

/// Proves: Authentication switched on leaves the household with no route,
/// and a refresh fails as UPnP switched off, the fix for both; once it is
/// off again the household is learnt afresh and found on port 1443.
#[tokio::test]
async fn authentication_on_leaves_no_route_until_it_is_off() {
    within("authentication", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .route(Route::Lan)
            .build()
            .await;

        sys.fake.set_lan_authentication(true);
        let refused = sys.try_refresh_topology().await;
        assert!(refused.is_err());
        assert_eq!(sys.route(), Route::None);

        sys.fake.set_lan_authentication(false);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Lan);
        assert_eq!(household_asks(&sys), 2, "the household is asked for again");
    })
    .await;
}

/// Puts the household's speakers in `id`, whose sockets close with the move.
fn move_household(sys: &TestSystem, id: &str) {
    sys.fake.set_household_id(id);
    for speaker in sys.fake.speakers() {
        sys.fake.drop_lan_sockets(&speaker.name);
    }
}

/// Proves: speakers on port 1443 that turn up in another household, as after
/// a reset, are followed there at the next refresh: every command and
/// subscription after it carries the new household.
#[tokio::test]
async fn a_household_whose_id_changed_is_followed() {
    within("another household", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(Route::Lan)
            .build()
            .await;
        // Every level is followed before the household changes.
        let subscribed = |household: &str| {
            sys.fake
                .lan_calls()
                .iter()
                .filter(|c| {
                    c.command == "subscribe" && c.household_id.as_deref() == Some(household)
                })
                .count()
        };
        let limit = Duration::from_secs(5);
        eventually(limit, "the subscriptions", || {
            subscribed(FAKE_HOUSEHOLD_ID) == 5
        })
        .await;

        const NEW: &str = "Sonos_NEWHOUSEHOLD0000000000.fake";
        move_household(&sys, NEW);
        sys.refresh_topology().await;
        let followed = sys.fake.lan_calls().len();
        assert_eq!(sys.route(), Route::Lan);
        eventually(limit, "the subscriptions again", || subscribed(NEW) >= 5).await;
        sys.services
            .sonos
            .set_speaker_volume(&sys.ip("Office"), 12)
            .await
            .expect("a command after the change");
        assert_eq!(sys.fake.speaker_named("Office").volume(), 12);
        let after = &sys.fake.lan_calls()[followed..];
        assert!(after.iter().any(|c| c.command == "setVolume"));
        assert!(after.iter().all(|c| c.household_id.as_deref() == Some(NEW)));
    })
    .await;
}

/// Proves: with a cast live on port 1443 the household is not changed under
/// it, whatever the speaker asked says, and is followed once it has ended.
#[tokio::test]
async fn a_live_cast_keeps_its_household() {
    within("household under a cast", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .route(Route::Lan)
            .build()
            .await;
        let hold = sys.services.route.hold();
        move_household(&sys, "Sonos_NEWHOUSEHOLD0000000000.fake");
        assert!(sys.try_refresh_topology().await.is_err());
        assert_eq!(sys.route(), Route::Lan);
        assert_eq!(household_asks(&sys), 1);

        drop(hold);
        sys.refresh_topology().await;
        assert_eq!(household_asks(&sys), 2);
    })
    .await;
}

/// Starts a cast on Kitchen with UPnP just switched off, and the household
/// still on it, while the refresh the start has to ask for is carried out as
/// the topology monitor would.
async fn start_with_upnp_just_off(sys: &TestSystem) -> PlaybackResult {
    let stream = sys.new_stream();
    sys.fake.set_upnp_enabled(false);
    let monitor = sys.services.discovery_service.topology_monitor();
    // A refresh asked for before the start is not the start's.
    let _ = tokio::time::timeout(Duration::from_millis(50), monitor.refresh_asked()).await;
    let refresh = async {
        monitor.refresh_asked().await;
        let _ = sys.try_refresh_topology().await;
        std::future::pending().await
    };
    let results = tokio::select! {
        results = sys.start_rooms(&stream, &["Kitchen"], None) => results,
        () = refresh => unreachable!(),
    };
    results.into_iter().next().expect("a result")
}

/// Proves: a cast started just after UPnP was switched off, before any
/// refresh has found the household on port 1443, asks for one, waits for it
/// and plays there.
#[tokio::test]
async fn a_start_just_after_upnp_went_off_waits_for_port_1443() {
    within("start as UPnP goes off", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let result = start_with_upnp_just_off(&sys).await;
        assert!(result.success, "{result:?}");
        assert_eq!(sys.route(), Route::Lan);
        assert!(sys.fake.lan_session("Kitchen").is_some());
    })
    .await;
}

/// Proves: with Authentication on too, such a start still says UPnP is off,
/// as soon as port 1443 has refused.
#[tokio::test]
async fn a_start_with_no_route_left_still_says_upnp_is_off() {
    within("start with no route", async {
        let sys = TestSystem::builder().build().await;
        sys.fake.set_lan_authentication(true);
        let started = std::time::Instant::now();
        let result = start_with_upnp_just_off(&sys).await;
        assert_eq!(result.error.as_deref(), Some(SPEAKERS_UPNP_DISABLED));
        assert_eq!(sys.route(), Route::None);
        assert!(started.elapsed() < Duration::from_secs(2));
    })
    .await;
}
