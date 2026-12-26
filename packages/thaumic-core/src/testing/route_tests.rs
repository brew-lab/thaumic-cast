//! The household's route, against the fake household: UPnP switched off is
//! found on the local Control API, the route moves back when UPnP comes back
//! on, holds while a cast is live on port 1443, and is lost when
//! Authentication is on.

use std::time::Duration;

use crate::protocol_constants::SPEAKERS_UPNP_DISABLED;
use crate::services::PlaybackResult;
use crate::sonos::lan::fake::BrokenPort;
use crate::sonos::Route;
use crate::state::save_remembered_speakers;
use crate::stream::AudioCodec;

use super::fake_sonos::{Failure, FAKE_HOUSEHOLD_ID};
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

/// Proves: the speakers drop our UPnP subscriptions when UPnP goes off, so all
/// are made again once it is back, whether or not port 1443 stood in for it:
/// a room regrouped in the Sonos app would show only at the next full refresh.
#[tokio::test]
async fn back_on_upnp_the_speakers_are_subscribed_to_afresh() {
    within("subscribed afresh", async {
        for port_1443 in [true, false] {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office"])
                .build()
                .await;
            sys.refresh_topology().await;
            let held = |sys: &TestSystem| {
                let subs = sys.fake.subscriptions();
                let mut held: Vec<String> = subs
                    .iter()
                    .map(|sub| format!("{} {:?}", sub.speaker_ip, sub.service))
                    .collect();
                held.sort();
                held
            };
            let before = held(&sys);
            assert!(before.len() >= 5, "{before:?}");

            sys.fake.set_lan_authentication(!port_1443);
            sys.fake.set_upnp_enabled(false);
            let _ = sys.try_refresh_topology().await;
            let route = if port_1443 { Route::Lan } else { Route::None };
            assert_eq!(sys.route(), route);

            sys.fake.set_upnp_enabled(true);
            sys.refresh_topology().await;
            assert_eq!(sys.route(), Route::Upnp);
            assert_eq!(held(&sys), before, "port 1443: {port_1443}");
        }
    })
    .await;
}

/// Proves: a room read over port 1443 alone keeps its UUID known when a later
/// read leaves it out, as one read over UPnP does.
#[tokio::test]
async fn on_port_1443_a_room_left_out_of_the_groups_stays_known() {
    within("uuid kept", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(Route::Lan)
            .build()
            .await;
        sys.refresh_topology().await;
        let (state, office) = (&sys.services.sonos_state, sys.ip("Office"));
        let uuid = state.get_member_uuid_by_ip(&office);
        assert!(uuid.is_some());
        state.groups.write().retain(|g| g.coordinator_ip != office);
        assert_eq!(state.get_member_uuid_by_ip(&office), uuid);
    })
    .await;
}

/// Proves: one speaker refusing UPnP does not move a household on it, whether
/// it did so once or is one of another household on the same network, whose
/// UPnP is off: every subscription stays, and no cast is moved.
#[tokio::test]
async fn one_refusal_does_not_move_a_household_whose_upnp_is_on() {
    within("one refusal", async {
        for (refusing, failure) in [
            ("Office", Failure::UpnpOffOnce),
            ("Kitchen", Failure::UpnpOff),
        ] {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office"])
                .build()
                .await;
            let read = |name: &str| {
                let (ip, uuid) = (sys.ip(name), sys.fake.speaker_named(name).uuid.clone());
                let sonos = sys.services.sonos.clone();
                async move { sonos.refresh_zone_groups(&ip, &uuid).await }
            };
            read("Office").await.expect("the groups");
            let subscriptions = sys.fake.subscriptions().len();

            let ip = sys.ip(refusing);
            sys.fake.fail(&ip, "GetZoneGroupState", failure);
            let groups = read(refusing).await.expect("the groups").groups;
            assert_eq!(groups.len(), 2, "{refusing}");
            assert_eq!(sys.route(), Route::Upnp, "{refusing}");
            assert_eq!(sys.fake.subscriptions().len(), subscriptions);
            assert!(sys.fake.lan_calls().is_empty(), "{refusing}");
        }
    })
    .await;
}

/// Proves: a cast whose room refuses UPnP once, in a household that stays on
/// it, is started all the same.
#[tokio::test]
async fn a_cast_refused_once_with_upnp_on_still_starts() {
    within("refused once", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();
        sys.fake.fail(
            &sys.ip("Kitchen"),
            "GetZoneGroupState",
            Failure::UpnpOffOnce,
        );
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results[0].success, "{:?}", results[0].error);
        assert_eq!(sys.route(), Route::Upnp);
    })
    .await;
}

/// Proves: with no route left, any read UPnP answers brings the household
/// back to it: only a refresh did, and a search can find no room to ask.
#[tokio::test]
async fn any_read_over_upnp_brings_back_a_household_without_a_route() {
    within("back from no route", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(Route::Lan)
            .build()
            .await;
        sys.fake.set_lan_authentication(true);
        assert!(sys.try_refresh_topology().await.is_err());
        assert_eq!(sys.route(), Route::None);

        sys.fake.set_upnp_enabled(true);
        let kitchen = sys.ip("Kitchen");
        let read = sys.services.sonos.get_zone_group_state(&kitchen).await;
        assert!(read.is_ok());
        assert_eq!(sys.route(), Route::Upnp);

        // And Kitchen counts as having answered: another household's refusal
        // does not undo it.
        let office = sys.fake.speaker_named("Office");
        let (ip, uuid) = (sys.ip("Office"), office.uuid.clone());
        sys.fake.fail(&ip, "GetZoneGroupState", Failure::UpnpOff);
        let read = sys.services.sonos.refresh_zone_groups(&ip, &uuid).await;
        assert!(read.is_ok());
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
    sys.forget_refresh_asked().await;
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

/// Has `sys` know Kitchen and Office by their addresses alone, as at the start
/// of a run, from the directory returned.
fn begin_a_fresh_run(sys: &TestSystem) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a data directory");
    let kept = ["Kitchen", "Office"].map(|room| sys.ip(room).parse().expect("an address"));
    save_remembered_speakers(dir.path(), &kept).expect("remember the speakers");
    sys.services.discovery_service.set_app_data_dir(dir.path());
    sys.services.sonos_state.groups.write().clear();
    dir
}

/// Proves: so does one started while the companion has only just started
/// itself and knows the speakers by their addresses alone: it need not wait
/// for a search to name them.
#[tokio::test]
async fn a_start_on_a_fresh_run_finds_port_1443_by_a_remembered_speaker() {
    within("start on a fresh run", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let _dir = begin_a_fresh_run(&sys);
        let result = start_with_upnp_just_off(&sys).await;
        assert!(result.success, "{result:?}");
        assert_eq!(sys.route(), Route::Lan);
        assert!(sys.fake.lan_session("Kitchen").is_some());
    })
    .await;
}

/// Proves: such a start plays when the port of another remembered speaker is
/// closed or does not answer.
#[tokio::test]
async fn a_start_on_a_fresh_run_gets_past_a_speaker_without_port_1443() {
    within("past one speaker", async {
        for how in [BrokenPort::Closed, BrokenPort::Silent] {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office"])
                .build()
                .await;
            let _dir = begin_a_fresh_run(&sys);
            *sys.lan.broken.lock() = Some((sys.ip("Office"), how));
            let result = start_with_upnp_just_off(&sys).await;
            assert!(result.success, "{how:?}: {result:?}");
            assert_eq!(sys.route(), Route::Lan, "{how:?}");
        }
    })
    .await;
}

/// Proves: with no rooms shown, as after an outage, one refusal by every
/// speaker known does not move a household that was last on UPnP.
#[tokio::test]
async fn one_refusal_after_an_outage_does_not_move_the_household() {
    within("one refusal after an outage", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let _dir = begin_a_fresh_run(&sys);
        for room in ["Kitchen", "Office"] {
            sys.fake
                .fail(&sys.ip(room), "GetZoneGroupState", Failure::UpnpOffOnce);
        }
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Upnp);
        assert!(sys.fake.lan_calls().is_empty());
    })
    .await;
}

/// Proves: on a fresh run, a speaker that is slow to answer over UPnP is still
/// heard after another has refused and has no way to port 1443 either.
#[tokio::test]
async fn a_fresh_run_hears_a_slow_speaker_after_another_refused() {
    within("a slow speaker", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let _dir = begin_a_fresh_run(&sys);
        let read = "GetZoneGroupState";
        sys.fake.fail(&sys.ip("Kitchen"), read, Failure::UpnpOff);
        *sys.lan.broken.lock() = Some((sys.ip("Kitchen"), BrokenPort::Closed));
        let slow = Failure::Delay(Duration::from_millis(1500));
        sys.fake.fail(&sys.ip("Office"), read, slow);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Upnp);
        assert_eq!(sys.services.sonos_state.groups.read().len(), 2);
    })
    .await;
}

/// Proves: on a fresh run, one remembered speaker that refuses UPnP does not
/// move a household whose other speaker answers over it.
#[tokio::test]
async fn a_fresh_run_stays_on_upnp_when_one_remembered_speaker_refuses() {
    within("one refusal on a fresh run", async {
        for refusing in ["Kitchen", "Office"] {
            let sys = TestSystem::builder()
                .speakers(["Kitchen", "Office"])
                .build()
                .await;
            let _dir = begin_a_fresh_run(&sys);
            sys.fake
                .fail(&sys.ip(refusing), "GetZoneGroupState", Failure::UpnpOff);
            sys.refresh_topology().await;
            assert_eq!(sys.route(), Route::Upnp, "{refusing}");
            assert_eq!(sys.services.sonos_state.groups.read().len(), 2);
            assert!(sys.fake.lan_calls().is_empty(), "{refusing}");
        }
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
        let started = tokio::time::Instant::now();
        let result = start_with_upnp_just_off(&sys).await;
        assert_eq!(result.error.as_deref(), Some(SPEAKERS_UPNP_DISABLED));
        assert_eq!(sys.route(), Route::None);
        assert!(started.elapsed() < Duration::from_secs(2));
    })
    .await;
}

/// Has Office and Den each report that it joined Kitchen, which has neither.
fn disagree_on_the_groups(sys: &TestSystem) {
    for room in ["Office", "Den"] {
        sys.fake.regroup_externally(room, "Kitchen");
        sys.fake.hold_lan_groups_on(room);
        sys.fake.make_standalone_externally(room);
    }
}

/// The coordinators of the groups the clients were last told of.
fn shown_leaders(sys: &TestSystem) -> Vec<String> {
    let groups = sys.services.sonos_state.groups.read();
    let mut leaders: Vec<_> = groups.iter().map(|g| g.coordinator_ip.clone()).collect();
    leaders.sort();
    leaders
}

/// Proves: speakers that disagree on the groups over port 1443 do not have
/// the companion go back and forth between them, each switch asking for the
/// next refresh: it settles on what one of them says.
#[tokio::test]
async fn speakers_that_disagree_on_the_groups_are_not_asked_in_turn() {
    within("disagreeing speakers", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .route(Route::Lan)
            .build()
            .await;
        disagree_on_the_groups(&sys);
        // It lists another room first too, which a refresh then asks.
        sys.fake.hold_lan_groups_on("Kitchen");

        let monitor = sys.services.discovery_service.topology_monitor();
        let mut refreshes = 0;
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                sys.refresh_topology().await;
                refreshes += 1;
                monitor.refresh_asked().await;
            }
        })
        .await;
        assert!(refreshes < 10, "{refreshes} refreshes");

        let shown = shown_leaders(&sys);
        for _ in 0..3 {
            sys.refresh_topology().await;
            assert_eq!(shown_leaders(&sys), shown);
        }
    })
    .await;
}

/// Proves: during a cast over port 1443 the groups shown are its leader's,
/// which knows the rooms it plays in, whatever another room says.
#[tokio::test]
async fn the_leader_of_a_cast_says_which_rooms_are_with_it() {
    within("the leader's groups", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .codec(AudioCodec::Pcm)
            .route(Route::Lan)
            .build()
            .await;
        disagree_on_the_groups(&sys);
        // As above, so that a refresh asks another room.
        sys.fake.hold_lan_groups_on("Kitchen");
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results[0].success, "{results:?}");
        for _ in 0..3 {
            sys.refresh_topology().await;
            assert_eq!(shown_leaders(&sys).len(), 3);
        }
    })
    .await;
}

/// Proves: when the leader of a cast does not say what the groups are, the
/// companion settles on one other speaker, not on each in turn.
#[tokio::test]
async fn a_silent_leader_does_not_have_the_others_asked_in_turn() {
    within("a silent leader", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .codec(AudioCodec::Pcm)
            .route(Route::Lan)
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results[0].success, "{results:?}");
        disagree_on_the_groups(&sys);
        // It lists another room first, which the next refresh then asks.
        sys.fake.hold_lan_groups_on("Kitchen");
        sys.refresh_topology().await;
        sys.fake
            .fail(&sys.ip("Kitchen"), "groups:1 getGroups", Failure::Hang);

        sys.refresh_topology().await;
        let shown = shown_leaders(&sys);
        for _ in 0..3 {
            sys.refresh_topology().await;
            assert_eq!(shown_leaders(&sys), shown);
        }
    })
    .await;
}

/// Proves: when the groups are followed on another speaker the one before is
/// told to stop sending them, so no speaker is left with a subscription the
/// companion no longer wants.
#[tokio::test]
async fn a_speaker_no_longer_followed_is_unsubscribed_from() {
    within("moved subscription", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .codec(AudioCodec::Pcm)
            .route(Route::Lan)
            .build()
            .await;
        let subscribed = |at: &str| {
            let ip = sys.ip(at);
            sys.fake.lan_subscribed("groups:1") == [ip]
        };
        sys.refresh_topology().await;
        eventually(Duration::from_secs(3), "following Kitchen", || {
            subscribed("Kitchen")
        })
        .await;

        // A cast has its leader followed.
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Office"], None).await;
        assert!(results[0].success, "{results:?}");
        sys.refresh_topology().await;
        eventually(Duration::from_secs(3), "following Office only", || {
            subscribed("Office")
        })
        .await;
    })
    .await;
}

/// Proves: once the household is back on UPnP nothing is left open on port
/// 1443, where the speakers would go on holding its subscriptions.
#[tokio::test]
async fn back_on_upnp_port_1443_is_let_go_of() {
    within("port 1443 let go of", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(Route::Lan)
            .build()
            .await;
        sys.refresh_topology().await;
        eventually(Duration::from_secs(3), "both sockets", || {
            sys.fake.lan_sockets().len() == 2
        })
        .await;

        sys.fake.set_upnp_enabled(true);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Upnp);
        eventually(Duration::from_secs(3), "no sockets", || {
            sys.fake.lan_sockets().is_empty()
        })
        .await;
        // And none is opened again.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(sys.fake.lan_sockets().is_empty());

        // Off again, everything is subscribed to afresh.
        sys.fake.set_upnp_enabled(false);
        sys.refresh_topology().await;
        eventually(Duration::from_secs(3), "subscribed again", || {
            sys.fake.lan_subscribed("groups:1").len() == 1
                && sys.fake.lan_subscribed("playerVolume:1").len() == 2
        })
        .await;
    })
    .await;
}

/// Proves: port 1443 is let go of too when a cast there was still live as the
/// household came back to UPnP, at the first refresh after it ended.
#[tokio::test]
async fn port_1443_is_let_go_of_once_its_last_cast_ends() {
    within("let go of after a cast", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .route(Route::Lan)
            .build()
            .await;
        sys.refresh_topology().await;
        let hold = sys.services.route.hold();
        // Authentication ends the route, and UPnP comes back.
        sys.fake.set_lan_authentication(true);
        let _ = sys.try_refresh_topology().await;
        assert_eq!(sys.route(), Route::None);
        sys.fake.set_upnp_enabled(true);
        sys.refresh_topology().await;
        assert_eq!(sys.route(), Route::Upnp);
        assert!(!sys.fake.lan_sockets().is_empty());

        drop(hold);
        sys.refresh_topology().await;
        eventually(Duration::from_secs(3), "no sockets", || {
            sys.fake.lan_sockets().is_empty()
        })
        .await;
    })
    .await;
}

/// Proves: a cast that ended leaves no playback subscription behind.
#[tokio::test]
async fn an_ended_cast_is_no_longer_followed() {
    within("ended cast", async {
        let sys = TestSystem::builder()
            .codec(AudioCodec::Pcm)
            .route(Route::Lan)
            .build()
            .await;
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen"], None).await;
        assert!(results[0].success, "{results:?}");
        // Kept while the cast is live.
        sys.refresh_topology().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!sys.fake.lan_subscribed("playback:1").is_empty());

        sys.services
            .sonos
            .stop(&sys.ip("Kitchen"))
            .await
            .expect("stop");
        sys.refresh_topology().await;
        eventually(Duration::from_secs(3), "no playback followed", || {
            sys.fake.lan_subscribed("playback:1").is_empty()
        })
        .await;
    })
    .await;
}

/// Proves: a room that says it is in the group already is still added to it
/// when the group's coordinator does not have it: it would play nothing.
#[tokio::test]
async fn a_room_its_coordinator_does_not_have_is_joined_again() {
    within("a join half made", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Den"])
            .route(Route::Lan)
            .build()
            .await;
        disagree_on_the_groups(&sys);
        let kitchen = sys.uuid("Kitchen");
        sys.services
            .sonos
            .join_group(&sys.ip("Office"), &kitchen)
            .await
            .expect("the join");
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Kitchen");
    })
    .await;
}
