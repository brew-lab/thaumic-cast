//! GENA subscribe, renew, rebuild and NOTIFY handling, end to end: the real
//! GENA client subscribes to the fakes, and the fakes push NOTIFYs to the real
//! router, through the real parsers and event processor.
//!
//! The household's steady clock throughout, which passes no faster than real
//! time. So that no test waits for a subscription to run down, the fake grants
//! a lifetime shorter than the renewal buffer, and the first renewal check
//! finds the subscription due.

use std::time::Duration;

use crate::events::{SonosEvent, SpeakerRemovalReason, StreamEvent};
use crate::protocol_constants::GENA_SUBSCRIPTION_TIMEOUT_SECS;
use crate::sonos::gena::GenaError;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;

use super::fake_sonos::{Call, Failure};
use super::harness::{eventually, within, TestSystem};

/// Proves: seeding the topology subscribes ZoneGroupTopology on the first
/// speaker and AVTransport plus GroupRenderingControl on every coordinator,
/// each SUBSCRIBE naming the real listener's callback URL.
#[tokio::test]
async fn reconciling_the_topology_subscribes_with_the_callback_url() {
    within("subscribe", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let (kitchen, office) = (sys.ip("Kitchen"), sys.ip("Office"));
        let callback = format!("<{}>", sys.services.network.gena_callback_url());

        let subscribes: Vec<Call> = sys
            .fake
            .calls()
            .into_iter()
            .filter(|call| call.action == "SUBSCRIBE")
            .collect();
        assert!(
            subscribes
                .iter()
                .all(|call| call.arg("CALLBACK") == Some(callback.as_str())),
            "{subscribes:?}"
        );
        let has = |ip: &str, service: SonosService| {
            subscribes
                .iter()
                .any(|call| call.speaker_ip == ip && call.service == service)
        };
        assert!(has(&kitchen, SonosService::ZoneGroupTopology));
        for ip in [&kitchen, &office] {
            assert!(has(ip, SonosService::AVTransport), "{ip} AVTransport");
            assert!(
                has(ip, SonosService::GroupRenderingControl),
                "{ip} GroupRenderingControl"
            );
            assert!(sys
                .services
                .discovery_service
                .gena_manager()
                .is_subscribed(ip, SonosService::AVTransport));
        }
        assert_eq!(sys.fake.subscriptions().len(), 5);
    })
    .await;
}

/// Proves: an AVTransport NOTIFY that still names our stream updates the
/// cached transport state without touching the session, and one that names
/// a foreign source raises `SourceChanged`, removes the session with
/// `SourceChanged` as the reason, and ends the stream.
#[tokio::test]
async fn a_foreign_track_uri_ends_the_session_as_a_source_change() {
    within("source change", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);

        // Still ours: the speaker reports the URI it was given.
        let ours = sys.fake.speaker_named("Kitchen").current_uri();
        assert_eq!(
            sys.fake
                .notify_av_transport(&kitchen, TransportState::Playing, &ours)
                .await,
            200
        );
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == kitchen && *state == TransportState::Playing)
            })
            .await;
        assert_eq!(
            sys.services
                .sonos_state
                .transport_states
                .get(&kitchen)
                .map(|s| *s),
            Some(TransportState::Playing)
        );
        assert!(sys.session(&stream, "Kitchen").is_some());
        assert!(!sys
            .events
            .sonos_events()
            .iter()
            .any(|event| matches!(event, SonosEvent::SourceChanged { .. })));

        // Someone picked Spotify on the speaker.
        let foreign = "x-sonos-spotify:spotify%3atrack%3a4uLU6hMCjMI75M1A2tKUQC?sid=12&flags=8224";
        assert_eq!(
            sys.fake
                .notify_av_transport(&kitchen, TransportState::Playing, foreign)
                .await,
            200
        );
        let changed = sys
            .events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::SourceChanged { speaker_ip, .. } if *speaker_ip == kitchen)
            })
            .await;
        match changed {
            SonosEvent::SourceChanged {
                current_uri,
                expected_uri,
                ..
            } => {
                assert_eq!(current_uri, foreign);
                assert_eq!(expected_uri, Some(sys.speaker_uri(&stream)));
            }
            other => panic!("unexpected {other:?}"),
        }
        sys.events
            .wait_for_stream(|event| {
                matches!(event, StreamEvent::PlaybackStopped { stream_id, speaker_ip, reason, .. }
                    if *stream_id == stream
                        && *speaker_ip == kitchen
                        && *reason == Some(SpeakerRemovalReason::SourceChanged))
            })
            .await;
        sys.events
            .wait_for_stream(|event| {
                matches!(event, StreamEvent::Ended { stream_id, .. } if *stream_id == stream)
            })
            .await;
        assert!(sys.sessions().is_empty());
        assert!(sys.coordinator().get_stream(&stream).is_none());
    })
    .await;
}

/// Proves: the renewal task renews a subscription that is inside the renewal
/// buffer with a SUBSCRIBE carrying the SID alone — no CALLBACK — as
/// hardware expects.
#[tokio::test]
async fn a_subscription_inside_the_renewal_buffer_is_renewed_by_sid() {
    within("renewal", async {
        // Granted 30s: inside the renewal buffer, so the first check renews it.
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .gena_timeout_secs(30)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let sid = sys
            .fake
            .subscription(&kitchen, SonosService::AVTransport)
            .expect("AVTransport subscription")
            .sid;
        let from = sys.fake.next_seq();

        sys.services.discovery_service.start_renewal_task();

        let renew = sys
            .fake
            .wait_for_call(from, |call| {
                call.action == "RENEW"
                    && call.speaker_ip == kitchen
                    && call.service == SonosService::AVTransport
            })
            .await;
        assert_eq!(renew.arg("SID"), Some(sid.as_str()));
        assert_eq!(renew.arg("CALLBACK"), None, "a renewal carries no callback");
        let asked = format!("Second-{GENA_SUBSCRIPTION_TIMEOUT_SECS}");
        assert_eq!(renew.arg("TIMEOUT"), Some(asked.as_str()));
        assert!(
            sys.fake
                .subscription(&kitchen, SonosService::AVTransport)
                .is_some(),
            "the fake still holds it"
        );
    })
    .await;
}

/// Proves: after the advertised address changes, the next topology refresh
/// unsubscribes every subscription built against the old callback URL and
/// subscribes afresh with the new one, UNSUBSCRIBE before SUBSCRIBE.
#[tokio::test]
async fn an_address_change_rebuilds_subscriptions_against_the_new_callback() {
    within("callback rebuild", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let old_callback = sys.services.network.gena_callback_url();
        let old_sids: Vec<String> = sys
            .fake
            .subscriptions()
            .into_iter()
            .map(|sub| sub.sid)
            .collect();
        assert_eq!(old_sids.len(), 3);
        let from = sys.fake.next_seq();

        sys.services.network.set_local_ip("127.0.0.9".to_string());
        let new_callback = sys.services.network.gena_callback_url();
        assert_ne!(new_callback, old_callback);
        sys.refresh_topology().await;

        let calls = sys.fake.calls_since(from);
        for service in [
            SonosService::ZoneGroupTopology,
            SonosService::AVTransport,
            SonosService::GroupRenderingControl,
        ] {
            let unsubscribe = calls
                .iter()
                .find(|call| {
                    call.action == "UNSUBSCRIBE"
                        && call.service == service
                        && call
                            .arg("SID")
                            .is_some_and(|sid| old_sids.contains(&sid.to_string()))
                })
                .unwrap_or_else(|| {
                    panic!(
                        "UNSUBSCRIBE {} of a stale SID\n{}",
                        service.name(),
                        sys.fake.format_log()
                    )
                });
            let subscribe = calls
                .iter()
                .find(|call| {
                    call.action == "SUBSCRIBE"
                        && call.service == service
                        && call.arg("CALLBACK") == Some(format!("<{new_callback}>").as_str())
                })
                .unwrap_or_else(|| {
                    panic!(
                        "SUBSCRIBE {} with the new callback\n{}",
                        service.name(),
                        sys.fake.format_log()
                    )
                });
            assert!(
                unsubscribe.seq < subscribe.seq,
                "{}: the stale subscription is dropped before its replacement is made",
                service.name()
            );
        }

        let subscriptions = sys.fake.subscriptions();
        assert_eq!(subscriptions.len(), 3);
        assert!(subscriptions
            .iter()
            .all(|sub| sub.callback_url == new_callback && !old_sids.contains(&sub.sid)));
        assert!(sys
            .services
            .discovery_service
            .gena_manager()
            .is_subscribed(&kitchen, SonosService::AVTransport));
    })
    .await;
}

/// Proves: the fake's other NOTIFY bodies parse through the real parsers —
/// a GroupRenderingControl NOTIFY updates the cached group volume and mute,
/// and a ZoneGroupTopology NOTIFY asks for a refresh of the groups without its
/// own body reaching clients (issue #477).
#[tokio::test]
async fn a_topology_notify_only_asks_for_a_refresh_and_volume_reaches_clients() {
    within("notifies", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");

        assert_eq!(
            sys.fake.notify_group_rendering(&kitchen, 33, true).await,
            200
        );
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::GroupMute { speaker_ip, muted, .. }
                    if *speaker_ip == kitchen && *muted)
            })
            .await;
        assert_eq!(
            sys.services
                .sonos_state
                .group_volumes
                .get(&kitchen)
                .map(|v| *v),
            Some(33)
        );
        assert_eq!(
            sys.services
                .sonos_state
                .group_mutes
                .get(&kitchen)
                .map(|m| *m),
            Some(true)
        );

        sys.forget_refresh_asked().await;
        assert_eq!(sys.fake.notify_zone_group_topology().await, 200);
        sys.services
            .discovery_service
            .topology_monitor()
            .refresh_asked()
            .await;
        // Events are handled in order: once this one is out, so is the other.
        sys.fake.notify_group_rendering(&kitchen, 34, false).await;
        sys.events
            .wait_for_sonos(|event| matches!(event, SonosEvent::GroupMute { muted: false, .. }))
            .await;
        let raw = |event: &SonosEvent| matches!(event, SonosEvent::ZoneGroupsUpdated { .. });
        assert!(!sys.events.sonos_events().iter().any(raw));
    })
    .await;
}

/// Proves: a room removed from a cast, whose first AVTransport event after it
/// leads again is lost to the subscribe race, does not keep the PLAYING it
/// reported while it followed the cast: the companion reads its transport
/// once subscribed, records STOPPED and tells clients, so it never reads as
/// in use with nothing playing on it.
#[tokio::test]
async fn a_room_leading_again_shows_its_transport_with_its_first_event_lost() {
    within("stale transport after remove", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio"])
            .build()
            .await;
        let (kitchen, patio) = (sys.ip("Kitchen"), sys.ip("Patio"));
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Patio"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(results[0].speaker_ip, kitchen);

        // Joined, Patio reports the group's PLAYING before it stops leading
        // and its AVTransport subscription goes.
        let joined = format!("x-rincon:{}", sys.uuid("Kitchen"));
        assert_eq!(
            sys.fake
                .notify_av_transport(&patio, TransportState::Playing, &joined)
                .await,
            200
        );
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == patio && *state == TransportState::Playing)
            })
            .await;
        sys.refresh_topology().await;
        assert!(sys
            .fake
            .subscription(&patio, SonosService::AVTransport)
            .is_none());

        // Removed, Patio stands alone and stopped. Its new subscription's
        // first event never comes (the fake sends none unless told).
        let stopped = sys
            .coordinator()
            .stop_playback_speaker(&stream, &patio, None)
            .await;
        assert_eq!(stopped, std::slice::from_ref(&patio));
        assert_eq!(
            sys.fake.speaker_named("Patio").transport_state(),
            TransportState::Stopped
        );
        let from = sys.events.all().len();
        sys.refresh_topology().await;
        assert!(sys
            .fake
            .subscription(&patio, SonosService::AVTransport)
            .is_some());

        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == patio && *state == TransportState::Stopped)
            })
            .await;
        assert!(sys.events.all().len() > from);
        assert_eq!(
            sys.services
                .sonos_state
                .shown_transport_states()
                .get(&patio),
            Some(&TransportState::Stopped)
        );
    })
    .await;
}

/// The transport states sent to clients for `ip`, oldest first.
fn transport_sent(sys: &TestSystem, ip: &str) -> Vec<TransportState> {
    sys.events
        .sonos_events()
        .into_iter()
        .filter_map(|event| match event {
            SonosEvent::TransportState {
                speaker_ip, state, ..
            } if speaker_ip == ip => Some(state),
            _ => None,
        })
        .collect()
}

/// Proves: a cast's leader that reports STOPPED and then plays, with its
/// PLAYING event late or lost, is asked, and clients hear PLAYING before the
/// 500 ms after which they take the room for stopped.
#[tokio::test]
async fn a_leader_whose_playing_event_never_comes_is_reported_playing() {
    let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    let ours = sys.fake.speaker_named("Kitchen").current_uri();

    sys.fake
        .notify_av_transport(&kitchen, TransportState::Stopped, &ours)
        .await;
    let playing = sys.events.wait_for_sonos(|event| {
        matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
            if *speaker_ip == kitchen && *state == TransportState::Playing)
    });
    let in_time = tokio::time::timeout(Duration::from_millis(480), playing).await;
    assert!(in_time.is_ok(), "told too late");

    assert_eq!(
        transport_sent(&sys, &kitchen),
        [TransportState::Stopped, TransportState::Playing]
    );
    assert!(sys.session(&stream, "Kitchen").is_some());
}

/// Proves: a leader that did stop is not said to play, and one that starts
/// late, within the time clients allow a room that has just joined, is.
#[tokio::test]
async fn a_leader_that_is_stopped_is_only_reported_playing_once_it_plays() {
    let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    // Cannot reach the companion yet, so it does not play.
    sys.fake.firewall("Kitchen", Duration::ZERO);
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    let ours = sys.fake.speaker_named("Kitchen").current_uri();
    sys.fake
        .notify_av_transport(&kitchen, TransportState::Stopped, &ours)
        .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(transport_sent(&sys, &kitchen), [TransportState::Stopped]);

    sys.fake.play_music("Kitchen", &ours);
    within(
        "late start",
        sys.events.wait_for_sonos(|event| {
            matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                if *speaker_ip == kitchen && *state == TransportState::Playing)
        }),
    )
    .await;
    assert_eq!(
        transport_sent(&sys, &kitchen),
        [TransportState::Stopped, TransportState::Playing]
    );
}

/// Proves: a leader that stopped the cast for something else, with the event
/// naming its new source late, is not said to play the cast.
#[tokio::test]
async fn a_leader_playing_something_else_is_not_reported_playing() {
    let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    let ours = sys.fake.speaker_named("Kitchen").current_uri();
    sys.fake.play_music("Kitchen", "x-sonos-spotify:track");
    sys.fake
        .notify_av_transport(&kitchen, TransportState::Stopped, &ours)
        .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(transport_sent(&sys, &kitchen), [TransportState::Stopped]);
}

/// Proves: a speaker that leads no cast is not asked, with a cast in another
/// room.
#[tokio::test]
async fn a_speaker_in_no_cast_is_not_asked_whether_it_stopped() {
    let sys = TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .build()
        .await;
    let office = sys.ip("Office");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    let from = sys.fake.next_seq();
    sys.fake
        .notify_av_transport(&office, TransportState::Stopped, "")
        .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let asked = |call: &Call| call.is(&office, "GetTransportInfo");
    assert!(!sys.fake.calls_since(from).iter().any(asked));
}

/// A cast playing in the Kitchen, which has said so and says nothing more.
async fn playing_in_the_kitchen() -> (TestSystem, String, String) {
    let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    let ours = sys.fake.speaker_named("Kitchen").current_uri();
    say(&sys, &kitchen, TransportState::Playing, &ours).await;
    (sys, kitchen, stream)
}

/// Has the speaker at `ip` report `state` on `uri`, and waits until clients hear
/// it.
async fn say(sys: &TestSystem, ip: &str, state: TransportState, uri: &str) {
    let sent = transport_sent(sys, ip).len();
    sys.fake.notify_av_transport(ip, state, uri).await;
    let heard = || transport_sent(sys, ip).len() > sent;
    eventually(Duration::from_secs(5), "its report", heard).await;
}

/// Waits until clients have heard that the speaker at `ip` stopped.
async fn told_stopped(sys: &TestSystem, ip: &str) {
    sys.events
        .wait_for_sonos(|event| {
            matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                if speaker_ip == ip && *state == TransportState::Stopped)
        })
        .await;
}

/// Proves: a room whose cast was stopped is asked, and clients hear STOPPED
/// before the 500 ms after which they show it as in use, with its own event
/// late; and that a PLAYING of the cast that comes later still is put right.
#[tokio::test]
async fn a_room_whose_stopped_event_is_late_is_reported_stopped_after_its_cast() {
    let (sys, kitchen, stream) = playing_in_the_kitchen().await;
    let ours = sys.fake.speaker_named("Kitchen").current_uri();
    sys.coordinator().remove_stream_async(&stream).await;
    let in_time =
        tokio::time::timeout(Duration::from_millis(480), told_stopped(&sys, &kitchen)).await;
    assert!(in_time.is_ok(), "told too late");

    say(&sys, &kitchen, TransportState::Playing, &ours).await;
    let put_right = || transport_sent(&sys, &kitchen).last() == Some(&TransportState::Stopped);
    eventually(Duration::from_secs(5), "put right", put_right).await;
}

/// Proves: the same for a room last heard starting, which shows as loading.
#[tokio::test]
async fn a_room_last_heard_starting_is_reported_stopped_after_its_cast() {
    let (sys, kitchen, stream) = playing_in_the_kitchen().await;
    let ours = sys.fake.speaker_named("Kitchen").current_uri();
    say(&sys, &kitchen, TransportState::Transitioning, &ours).await;
    sys.coordinator().remove_stream_async(&stream).await;
    within("stopped", told_stopped(&sys, &kitchen)).await;
}

/// Proves: the same for a cast whose client went away, which sends the room no
/// stop: it stops by itself, once it has played what it was sent.
#[tokio::test]
async fn a_room_whose_casts_client_went_away_is_reported_stopped() {
    let (sys, kitchen, stream) = playing_in_the_kitchen().await;
    sys.coordinator().remove_stream(&stream);
    tokio::time::sleep(Duration::from_millis(400)).await;
    sys.fake.go_idle("Kitchen");
    within("stopped", told_stopped(&sys, &kitchen)).await;
}

/// Proves: a room that is asked while the next cast is still starting in it, and
/// reads as stopped, is reported playing once it plays, with its own event late.
#[tokio::test]
async fn a_room_asked_between_two_casts_is_reported_playing_in_the_next() {
    let (sys, kitchen, stream) = playing_in_the_kitchen().await;
    sys.coordinator().remove_stream_async(&stream).await;
    let slow = Failure::Delay(Duration::from_millis(600));
    sys.fake.fail(&kitchen, "Play", slow);
    let next = sys.new_stream();
    assert!(sys.start(&next, &["Kitchen"], false).await[0].success);
    assert_eq!(
        transport_sent(&sys, &kitchen),
        [TransportState::Playing, TransportState::Stopped]
    );
    let playing = || transport_sent(&sys, &kitchen).last() == Some(&TransportState::Playing);
    eventually(Duration::from_secs(3), "PLAYING", playing).await;
}

/// Proves: with no event heard from any speaker, a cast's end records nothing,
/// which would hide that none reaches the companion.
#[tokio::test]
async fn a_room_never_heard_of_is_not_reported_after_its_cast() {
    let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    sys.coordinator().remove_stream_async(&stream).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(sys.services.sonos_state.transport_states.is_empty());
}

/// Proves: a room cast to again at once is not reported stopped for the cast
/// that left it.
#[tokio::test]
async fn a_room_cast_to_again_is_not_reported_stopped_for_the_last_cast() {
    let (sys, kitchen, stream) = playing_in_the_kitchen().await;
    sys.coordinator().remove_stream_async(&stream).await;
    let next = sys.new_stream();
    // Cannot reach the companion yet, so it reads as stopped in the new cast.
    sys.fake.firewall("Kitchen", Duration::ZERO);
    assert!(sys.start(&next, &["Kitchen"], false).await[0].success);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(transport_sent(&sys, &kitchen), [TransportState::Playing]);
}

/// Proves: an app that stops as its cast ends goes on hearing the speaker until
/// it has reported, but looks for no more rooms to subscribe to; then ends its
/// subscriptions; and that it does not wait with no cast just ended.
#[tokio::test]
async fn a_shutdown_hears_the_last_reports_of_the_cast_it_ended() {
    let (sys, kitchen, _stream) = playing_in_the_kitchen().await;
    let services = sys.services.clone();
    let from = sys.fake.next_seq();
    let shutdown = tokio::spawn(async move { services.shutdown().await });
    let stop = |call: &Call| call.is(&kitchen, "Stop");
    sys.fake.wait_for_call(from, stop).await;

    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(sys
        .services
        .discovery_service
        .topology_monitor()
        .has_stopped());
    say(&sys, &kitchen, TransportState::Stopped, "").await;
    assert!(!shutdown.is_finished(), "still listening");
    shutdown.await.unwrap();
    assert!(sys.fake.subscriptions().is_empty(), "every one ended");

    tokio::time::sleep(Duration::from_secs(1)).await;
    let again = sys.services.shutdown();
    let at_once = tokio::time::timeout(Duration::from_millis(800), again).await;
    assert!(at_once.is_ok(), "waited with no cast just ended");
}

/// Proves: a room that has only ever followed another, and so has no transport
/// state recorded, shows the music it inherits when the room it followed joins
/// a cast and its first AVTransport event is lost: the companion reads it once
/// subscribed and reports PLAYING, so the picker marks it in use.
#[tokio::test]
async fn a_room_inheriting_music_shows_it_with_its_first_event_lost() {
    within("inherited music after a coordinator joins a cast", async {
        let sys = TestSystem::builder()
            .speakers(["Bathroom", "Office", "Kitchen"])
            .groups(&[&["Bathroom", "Office"]])
            .build()
            .await;
        let (bathroom, office, kitchen) = (sys.ip("Bathroom"), sys.ip("Office"), sys.ip("Kitchen"));
        sys.fake.play_music("Bathroom", "x-sonos-spotify:track");

        // Events reach the companion (Kitchen has told it it is stopped), but
        // Office has only followed Bathroom, so nothing is recorded for it.
        assert_eq!(
            sys.fake
                .notify_av_transport(&kitchen, TransportState::Stopped, "")
                .await,
            200
        );
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, .. }
                    if *speaker_ip == kitchen)
            })
            .await;
        assert!(!sys
            .services
            .sonos_state
            .transport_states
            .contains_key(&office));

        // Bathroom joins a cast; Sonos hands the music to Office, which now
        // leads its own group. Its new subscription's first event never comes.
        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Bathroom"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(results[0].speaker_ip, bathroom);
        assert_eq!(sys.fake.coordinator_name_of("Office"), "Office");
        assert_eq!(
            sys.fake.speaker_named("Office").transport_state(),
            TransportState::Playing
        );
        sys.refresh_topology().await;
        assert!(sys
            .fake
            .subscription(&office, SonosService::AVTransport)
            .is_some());

        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::TransportState { speaker_ip, state, .. }
                    if *speaker_ip == office && *state == TransportState::Playing)
            })
            .await;
        assert_eq!(
            sys.services
                .sonos_state
                .shown_transport_states()
                .get(&office),
            Some(&TransportState::Playing)
        );
    })
    .await;
}

/// Proves: while no speaker has reported anything, a fresh subscription is not
/// read, so the empty cache that tells a refresh no event reaches the companion
/// stays empty.
#[tokio::test]
async fn nothing_is_read_while_no_event_has_arrived() {
    within("no read without events", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio"])
            .build()
            .await;
        sys.refresh_topology().await;
        assert!(sys
            .fake
            .subscription(&sys.ip("Kitchen"), SonosService::AVTransport)
            .is_some());
        assert!(!sys
            .fake
            .calls()
            .iter()
            .any(|call| call.action == "GetTransportInfo"));
        assert!(sys.services.sonos_state.transport_states.is_empty());
    })
    .await;
}

/// Proves: a SUBSCRIBE to a household with Sonos UPnP switched off fails with
/// `GenaError::UpnpDisabled`, not a bare status.
#[tokio::test]
async fn a_subscribe_with_upnp_off_is_refused_as_such() {
    within("upnp off subscribe", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let gena = sys.services.discovery_service.gena_manager();
        gena.unsubscribe_by_ip_and_service(&kitchen, SonosService::RenderingControl)
            .await;
        sys.fake.set_upnp_enabled(false);

        let result = gena
            .subscribe(
                kitchen,
                SonosService::RenderingControl,
                "http://127.0.0.1:1/sonos/gena".to_string(),
            )
            .await;

        assert!(matches!(result, Err(GenaError::UpnpDisabled)), "{result:?}");
    })
    .await;
}

/// Proves: when UPnP is switched off mid-session, the next renewal is
/// refused and the subscription is reported lost, which prompts the refresh
/// that raises the notice.
#[tokio::test]
async fn a_renewal_refused_for_upnp_off_reports_the_subscription_lost() {
    within("upnp off renewal", async {
        // Granted 30s: inside the renewal buffer, so the first check renews it.
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .gena_timeout_secs(30)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.set_upnp_enabled(false);

        sys.services.discovery_service.start_renewal_task();

        let lost = sys
            .events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::SubscriptionLost { speaker_ip, .. }
                    if *speaker_ip == kitchen)
            })
            .await;
        let SonosEvent::SubscriptionLost { reason, .. } = lost else {
            unreachable!()
        };
        assert!(reason.contains("UPnP is switched off"), "{reason}");
    })
    .await;
}

/// Starts stream `a` and then stream `b` on Kitchen, so the companion switches
/// the room from one of its own streams to another. Returns `(a, b)`.
async fn switch_kitchen_between_streams(sys: &TestSystem) -> (String, String) {
    let a = sys.new_stream();
    assert!(sys.start(&a, &["Kitchen"], false).await[0].success);
    let b = sys.new_stream();
    assert!(sys.start(&b, &["Kitchen"], false).await[0].success);
    assert!(sys.session(&b, "Kitchen").is_some());
    (a, b)
}

/// Sends Kitchen's AVTransport NOTIFY naming `uri` and waits until the
/// processor has recorded it.
async fn notify_kitchen(sys: &TestSystem, state: TransportState, uri: &str) {
    let kitchen = sys.ip("Kitchen");
    assert_eq!(
        sys.fake.notify_av_transport(&kitchen, state, uri).await,
        200
    );
    sys.events
        .wait_for_sonos(|event| {
            matches!(event, SonosEvent::TransportState { speaker_ip, current_uri: Some(current), .. }
                if *speaker_ip == kitchen && current == uri)
        })
        .await;
}

/// How many source changes the processor has raised so far.
fn source_changes(sys: &TestSystem) -> usize {
    sys.events
        .sonos_events()
        .iter()
        .filter(|event| matches!(event, SonosEvent::SourceChanged { .. }))
        .count()
}

/// Proves: a NOTIFY that still names the stream the companion just switched a
/// room away from (Sonos reporting the `Stop` for the old stream after the new
/// one's `Play` was answered) is the switch itself, not the household taking
/// the room: the new cast keeps the room and its stream. Switcher-8, 00:44:44.
#[tokio::test]
async fn a_late_notify_of_the_stream_a_room_was_switched_from_is_not_a_source_change() {
    within("superseded echo", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let (a, b) = switch_kitchen_between_streams(&sys).await;

        notify_kitchen(&sys, TransportState::Stopped, &sys.speaker_uri(&a)).await;

        assert_eq!(source_changes(&sys), 0, "{:?}", sys.events.sonos_events());
        assert!(sys.session(&b, "Kitchen").is_some(), "the new cast keeps the room");
        assert!(sys.coordinator().get_stream(&b).is_some(), "and its stream");
        let stream_events = sys.events.stream_events();
        assert!(!stream_events.iter().any(|event| matches!(event,
            StreamEvent::PlaybackStopped { stream_id, .. } | StreamEvent::Ended { stream_id, .. }
                if *stream_id == b)));
        // The old cast was told it lost the room, as before.
        assert!(stream_events.iter().any(|event| matches!(event,
            StreamEvent::PlaybackStopped { stream_id, speaker_ip, reason: Some(SpeakerRemovalReason::SpeakerTakenOver), .. }
                if *stream_id == a && *speaker_ip == kitchen)));
    })
    .await;
}

/// Proves: the allowance for a late NOTIFY of the old stream covers only that
/// stream. Another source, or another companion's stream (a different server,
/// or the same stream id on a different server), still ends the new cast.
#[tokio::test]
async fn after_a_switch_any_other_source_is_still_a_source_change() {
    for case in ["spotify", "other server", "same id elsewhere"] {
        within("other source after switch", async {
            let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
            let (a, b) = switch_kitchen_between_streams(&sys).await;
            let current = match case {
                "spotify" => "x-sonos-spotify:spotify%3atrack%3a4uLU6hMCjMI75M1A2tKUQC".to_string(),
                "other server" => {
                    "http://192.168.1.99:49400/stream/0f4d3c2b-other/live.wav".to_string()
                }
                _ => {
                    let ours = sys.speaker_uri(&a);
                    let path = &ours[ours.find("/stream/").expect("a stream URI")..];
                    format!("http://192.168.1.99:49400{path}")
                }
            };

            notify_kitchen(&sys, TransportState::Playing, &current).await;

            assert_eq!(source_changes(&sys), 1, "{case}");
            assert!(sys.session(&b, "Kitchen").is_none(), "{case}");
            sys.events
                .wait_for_stream(|event| {
                    matches!(event, StreamEvent::PlaybackStopped { stream_id, reason: Some(SpeakerRemovalReason::SourceChanged), .. }
                        if *stream_id == b)
                })
                .await;
        })
        .await;
    }
}

/// Proves: once the room reports the stream it was switched to, the old
/// stream showing up again is a real change, not a late report of the switch.
#[tokio::test]
async fn the_old_stream_counts_as_a_source_change_once_the_room_has_caught_up() {
    within("superseded echo cleared", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let (a, b) = switch_kitchen_between_streams(&sys).await;

        notify_kitchen(&sys, TransportState::Playing, &sys.speaker_uri(&b)).await;
        assert_eq!(source_changes(&sys), 0);

        notify_kitchen(&sys, TransportState::Playing, &sys.speaker_uri(&a)).await;
        assert_eq!(source_changes(&sys), 1);
        assert!(sys.session(&b, "Kitchen").is_none());
    })
    .await;
}

/// Sends `room`'s AVTransport NOTIFY naming `uri` and waits until the
/// processor has recorded it.
async fn notify_room(sys: &TestSystem, room: &str, state: TransportState, uri: &str) {
    let ip = sys.ip(room);
    assert_eq!(sys.fake.notify_av_transport(&ip, state, uri).await, 200);
    sys.events
        .wait_for_sonos(|event| {
            matches!(event, SonosEvent::TransportState { speaker_ip, current_uri: Some(current), .. }
                if *speaker_ip == ip && current == uri)
        })
        .await;
}

/// Proves: a room joined into a second cast straight from a first one (the
/// switch `join_room` makes) is not lost to its late NOTIFY of the first
/// stream: the second cast keeps it.
#[tokio::test]
async fn a_late_notify_of_the_old_stream_from_a_room_joined_into_a_new_cast_is_ignored() {
    within("superseded echo, joined room", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio"])
            .build()
            .await;
        let a = sys.new_stream();
        assert!(sys.start_rooms(&a, &["Patio"], None).await[0].success);
        let b = sys.new_stream();
        let results = sys.start_rooms(&b, &["Kitchen", "Patio"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert!(sys.session(&b, "Patio").is_some());

        notify_room(&sys, "Patio", TransportState::Stopped, &sys.speaker_uri(&a)).await;

        assert_eq!(source_changes(&sys), 0, "{:?}", sys.events.sonos_events());
        assert!(
            sys.session(&b, "Patio").is_some(),
            "the new cast keeps Patio"
        );
        assert!(sys.session(&b, "Kitchen").is_some());
        assert!(sys.coordinator().get_stream(&b).is_some());
    })
    .await;
}

/// Proves: a room that led a first cast, taken by a second one (the first is
/// handed on to the rooms it keeps), is not lost to its late NOTIFY of the
/// first stream: the second cast keeps it.
#[tokio::test]
async fn a_late_notify_of_the_handed_on_stream_from_a_taken_coordinator_is_ignored() {
    within("superseded echo, taken coordinator", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio", "Den"])
            .build()
            .await;
        let a = sys.new_stream();
        let results = sys
            .start_rooms(&a, &["Kitchen", "Patio", "Den"], None)
            .await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(results[0].speaker_ip, sys.ip("Kitchen"));
        let b = sys.new_stream();
        assert!(sys.start_rooms(&b, &["Kitchen"], None).await[0].success);
        assert!(sys.session(&b, "Kitchen").is_some());

        notify_room(
            &sys,
            "Kitchen",
            TransportState::Stopped,
            &sys.speaker_uri(&a),
        )
        .await;

        assert_eq!(source_changes(&sys), 0, "{:?}", sys.events.sonos_events());
        assert!(
            sys.session(&b, "Kitchen").is_some(),
            "the new cast keeps Kitchen"
        );
        assert!(sys.coordinator().get_stream(&b).is_some());
    })
    .await;
}

/// Proves: a speaker that lost power, and with it every subscription, is
/// subscribed to again at the next refresh: for regroups, for what it plays,
/// and, in a cast, for its own level.
#[tokio::test]
async fn a_rebooted_speaker_is_subscribed_to_again() {
    within("reboot", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let held = || {
            [
                SonosService::ZoneGroupTopology,
                SonosService::AVTransport,
                SonosService::GroupRenderingControl,
                SonosService::RenderingControl,
            ]
            .map(|service| sys.fake.subscription(&kitchen, service).is_some())
        };
        assert_eq!(held(), [true, true, true, false]);

        sys.fake.reboot("Kitchen");
        assert_eq!(held(), [false; 4]);
        sys.refresh_topology().await;
        assert_eq!(held(), [true, true, true, false]);

        let stream = sys.new_stream();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        assert_eq!(held(), [true, true, false, true]);

        sys.fake.reboot("Kitchen");
        sys.refresh_topology().await;
        assert_eq!(held(), [true, true, false, true]);

        // A new address of our own costs the cast's room nothing either.
        sys.services.network.set_local_ip("127.0.0.9".to_string());
        sys.refresh_topology().await;
        assert_eq!(held(), [true, true, false, true]);
    })
    .await;
}
