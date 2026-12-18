//! Failure injection: speakers that fault, and speakers that never answer.
//!
//! Everything here runs on the real clock, including the hang tests, and
//! that is deliberate. A paused tokio clock auto-advances to the next timer
//! whenever the runtime parks without a cross-thread unpark; I/O readiness
//! found during the zero-length park does not count (`did_wake` is only set
//! by `Handle::unpark`). With a SOAP timeout pending, every loopback round
//! trip — even the first `GetZoneGroupState` — would therefore land after
//! the deadline and time out. So a hang costs a real SOAP timeout, and the
//! hang tests shorten that timeout through the builder so the cost is
//! milliseconds; only the retry back-off (1.7s over three retries) is paid
//! at its production length.

use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::events::{SpeakerRemovalReason, StreamEvent};
use crate::sonos::retry::{run_abandonable, with_retry};
use crate::sonos::services::SonosService;
use crate::sonos::soap::{soap_request, SoapError};
use crate::sonos::types::TransportState;
use crate::sonos::zone_groups::get_zone_group_state;

use super::fake_sonos::{Failure, FakeSonosSystem};
use super::harness::{within, TestSystem};

/// AVTransport SOAP actions the speaker at `ip` received at or after `seq`.
fn av_actions_since(sys: &TestSystem, ip: &str, seq: usize) -> Vec<String> {
    sys.fake
        .calls_since(seq)
        .into_iter()
        .filter(|call| {
            call.speaker_ip == ip && call.service == SonosService::AVTransport && !call.is_gena()
        })
        .map(|call| call.action)
        .collect()
}

/// Proves: a `Play` that faults with a code the retry policy does not treat
/// as transient (402, invalid args) fails the start at once and leaves no
/// session, no stream admission and no `PlaybackStarted` behind.
#[tokio::test]
async fn a_faulting_play_fails_the_start_and_leaves_no_session() {
    within("faulting play", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.fail(&kitchen, "Play", Failure::Fault(402));
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;

        assert!(!results[0].success, "{results:?}");
        assert!(
            results[0]
                .error
                .as_deref()
                .is_some_and(|error| error.contains("SOAP fault")),
            "{results:?}"
        );
        assert_eq!(
            av_actions_since(&sys, &kitchen, 0),
            ["SetAVTransportURI", "Play"],
            "a fault is not retried"
        );
        assert!(sys.sessions().is_empty());
        assert!(sys.coordinator().allowed_reader_ips(&stream).is_empty());
        assert!(!sys
            .events
            .stream_events()
            .iter()
            .any(|event| matches!(event, StreamEvent::PlaybackStarted { .. })));
        assert!(sys.fake.speaker_named("Kitchen").fetches().is_empty());
    })
    .await;
}

/// Proves: a `Play` that faults with 701 (transition not available, the
/// speaker is between states) is retried until the retry budget is spent —
/// one attempt and three retries — and only then fails the start, leaving
/// nothing behind. Hardware reports the code in the fault detail, not the
/// faultstring, and the fake does the same, so this is the path a real
/// speaker takes.
#[tokio::test]
async fn a_transient_play_fault_is_retried_until_the_budget_is_spent() {
    within("transient play fault", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.fail(&kitchen, "Play", Failure::Fault(701));
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;

        assert!(!results[0].success, "{results:?}");
        let plays = av_actions_since(&sys, &kitchen, 0)
            .iter()
            .filter(|action| *action == "Play")
            .count();
        assert_eq!(plays, 4, "one attempt and three retries");
        assert!(sys.sessions().is_empty());
        assert!(sys.coordinator().allowed_reader_ips(&stream).is_empty());
        assert!(sys.fake.speaker_named("Kitchen").fetches().is_empty());
    })
    .await;
}

/// Proves: a `Play` that faults with 701 once and then answers is retried
/// and the start succeeds — the speaker fetches, the session is recorded —
/// which is what a speaker caught between states looks like in practice.
#[tokio::test]
async fn a_transient_play_fault_is_retried_and_the_start_succeeds() {
    within("transient play fault, then recovery", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.fail(&kitchen, "Play", Failure::FaultOnce(701));
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;

        assert!(results[0].success, "{results:?}");
        assert_eq!(
            av_actions_since(&sys, &kitchen, 0),
            ["SetAVTransportURI", "Play", "Play"],
            "one fault, one retry, no second SetAVTransportURI"
        );
        assert_eq!(sys.fake.speaker_named("Kitchen").fetches().len(), 1);
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: a `Stop` answered with 701 means the speaker is already stopped
/// and is reported as success, while any other fault is still an error.
#[tokio::test]
async fn a_stop_answered_with_701_counts_as_already_stopped() {
    within("stop on a stopped speaker", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let office = sys.ip("Office");
        sys.fake.fail(&kitchen, "Stop", Failure::Fault(701));
        sys.fake.fail(&office, "Stop", Failure::Fault(500));

        assert!(sys.services.sonos.stop(&kitchen).await.is_ok());
        assert!(matches!(
            sys.services.sonos.stop(&office).await,
            Err(SoapError::Fault {
                code: Some(500),
                ..
            })
        ));
    })
    .await;
}

/// Proves: a `Stop` that faults during teardown is logged and teardown
/// continues — the speaker is still switched to its queue, the session is
/// removed and `Ended` is emitted.
#[tokio::test]
async fn a_faulting_stop_does_not_abort_teardown() {
    within("faulting stop", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        sys.fake.fail(&kitchen, "Stop", Failure::Fault(500));
        let from = sys.fake.next_seq();

        sys.coordinator().remove_stream_async(&stream).await;

        assert_eq!(
            av_actions_since(&sys, &kitchen, from),
            ["Stop", "SetAVTransportURI"]
        );
        let queue_uri = format!("x-rincon-queue:{}#0", sys.uuid("Kitchen"));
        assert!(sys
            .fake
            .calls_since(from)
            .iter()
            .any(|call| call.sets_uri_starting_with(&kitchen, &queue_uri)));

        assert!(sys.sessions().is_empty());
        assert!(sys.coordinator().get_stream(&stream).is_none());
        assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
        sys.events
            .wait_for_stream(|event| {
                matches!(event, StreamEvent::Ended { stream_id, .. } if *stream_id == stream)
            })
            .await;
    })
    .await;
}

/// Proves: a `Stop` that never answers holds teardown for exactly one SOAP
/// timeout — `stop` deliberately does not retry — after which teardown
/// continues: the speaker is switched to its queue over a fresh connection,
/// the session is removed and `Ended` is emitted.
///
/// Runs with a shortened SOAP timeout; see the module docs for why the clock
/// is not paused instead.
#[tokio::test]
async fn a_hanging_stop_holds_teardown_for_one_soap_timeout_then_continues() {
    let timeout = Duration::from_millis(300);
    let sys = TestSystem::builder()
        .speakers(["Kitchen"])
        .soap_timeout(timeout)
        .build()
        .await;
    let kitchen = sys.ip("Kitchen");
    let stream = sys.new_stream();
    assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
    sys.fake.fail(&kitchen, "Stop", Failure::Hang);
    let from = sys.fake.next_seq();

    let started = std::time::Instant::now();
    within(
        "teardown past a hanging Stop",
        sys.coordinator().remove_stream_async(&stream),
    )
    .await;
    let elapsed = started.elapsed();

    assert!(
        elapsed >= timeout,
        "returned after {elapsed:?}, before the timeout"
    );
    assert!(
        elapsed < timeout + Duration::from_secs(2),
        "returned after {elapsed:?}, well past one timeout"
    );
    assert_eq!(
        av_actions_since(&sys, &kitchen, from),
        ["Stop", "SetAVTransportURI"],
        "one Stop, no retry, then the queue switch"
    );
    assert!(sys.sessions().is_empty());
    assert!(sys.coordinator().get_stream(&stream).is_none());
    sys.events
        .wait_for_stream(
            |event| matches!(event, StreamEvent::Ended { stream_id, .. } if *stream_id == stream),
        )
        .await;
}

/// Proves: when `Play` never answers, the start fails after the SOAP timeout
/// and its three retries — within the budget those allow — and leaves no
/// session, no stream admission and no `PlaybackStarted` behind.
///
/// Runs with a shortened SOAP timeout, so the cost is four short timeouts
/// plus the production retry back-off; see the module docs for why the clock
/// is not paused instead.
#[tokio::test]
async fn a_hanging_play_fails_the_start_within_the_retry_budget() {
    let timeout = Duration::from_millis(300);
    let sys = TestSystem::builder()
        .speakers(["Kitchen"])
        .soap_timeout(timeout)
        .build()
        .await;
    let kitchen = sys.ip("Kitchen");
    sys.fake.fail(&kitchen, "Play", Failure::Hang);
    let stream = sys.new_stream();

    let started = std::time::Instant::now();
    let results = sys.start(&stream, &["Kitchen"], false).await;
    let elapsed = started.elapsed();

    assert!(!results[0].success, "{results:?}");
    let plays = av_actions_since(&sys, &kitchen, 0)
        .iter()
        .filter(|action| *action == "Play")
        .count();
    assert_eq!(plays, 4, "one attempt and three retries");
    // Four timeouts plus the 200 + 500 + 1000 ms retry back-off, with slack.
    let backoff = Duration::from_millis(1700);
    let budget = timeout * 4 + backoff + Duration::from_secs(3);
    assert!(elapsed <= budget, "took {elapsed:?}, more than {budget:?}");
    assert!(
        elapsed >= timeout * 4 + backoff,
        "took {elapsed:?}, less than four timeouts and the back-off"
    );
    assert!(sys.sessions().is_empty());
    assert!(sys.coordinator().allowed_reader_ips(&stream).is_empty());
    assert!(!sys
        .events
        .stream_events()
        .iter()
        .any(|event| matches!(event, StreamEvent::PlaybackStarted { .. })));
    assert!(sys.fake.speaker_named("Kitchen").fetches().is_empty());
}

/// Proves: the fake answers an action it does not model with a SOAP fault the
/// real client surfaces as `SoapError::Fault`, so a test that drives an
/// unmodelled action fails loudly instead of passing by accident.
#[tokio::test]
async fn the_fake_faults_on_actions_it_does_not_model() {
    within("unknown action", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");

        let result = soap_request(
            sys.services.http_client(),
            &kitchen,
            sys.fake.port(),
            SonosService::AVTransport,
            "Seek",
            &[
                ("InstanceID", "0"),
                ("Unit", "REL_TIME"),
                ("Target", "0:00:10"),
            ],
        )
        .await;

        assert!(
            matches!(
                result,
                Err(SoapError::Fault {
                    code: Some(401),
                    ..
                })
            ),
            "{result:?}"
        );
        let seek = sys
            .fake
            .calls_for(&kitchen)
            .into_iter()
            .find(|call| call.action == "Seek")
            .expect("the attempt is logged");
        assert_eq!(seek.arg("Target"), Some("0:00:10"));
    })
    .await;
}

/// Proves: a speaker whose household has Sonos UPnP switched off refuses a
/// zone group read with `SoapError::UpnpDisabled`, asked once.
#[tokio::test]
async fn a_household_with_upnp_off_refuses_control() {
    within("upnp off read", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.set_upnp_enabled(false);
        let seq = sys.fake.next_seq();

        let result =
            get_zone_group_state(sys.services.http_client(), &kitchen, sys.fake.port()).await;

        assert!(matches!(result, Err(SoapError::UpnpDisabled)), "{result:?}");
        assert_eq!(sys.fake.calls_since(seq).len(), 1);
    })
    .await;
}

/// Proves: a refusal for UPnP being off is not retried, unlike a transient
/// fault: one `SetAVTransportURI` reaches the speaker.
#[tokio::test]
async fn a_refusal_for_upnp_off_is_not_retried() {
    within("upnp off no retry", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        sys.fake.set_upnp_enabled(false);
        let seq = sys.fake.next_seq();

        let result = with_retry("SetAVTransportURI", || {
            soap_request(
                sys.services.http_client(),
                &kitchen,
                sys.fake.port(),
                SonosService::AVTransport,
                "SetAVTransportURI",
                &[
                    ("InstanceID", "0"),
                    ("CurrentURI", "http://example.invalid/stream"),
                    ("CurrentURIMetaData", ""),
                ],
            )
        })
        .await;

        assert!(matches!(result, Err(SoapError::UpnpDisabled)), "{result:?}");
        assert_eq!(
            av_actions_since(&sys, &kitchen, seq),
            ["SetAVTransportURI"],
            "a refusal is not retried"
        );
    })
    .await;
}

/// Proves: a cast started on one speaker, without reading the grouping,
/// says the speakers refused for UPnP being off in the same word as a
/// grouped cast, so the client names the setting either way.
#[tokio::test]
async fn a_direct_start_with_upnp_off_says_why() {
    within("upnp off direct start", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        sys.fake.set_upnp_enabled(false);
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;

        assert_eq!(results.len(), 1, "{results:?}");
        assert!(!results[0].success);
        assert_eq!(
            results[0].error.as_deref(),
            Some(crate::protocol_constants::SPEAKERS_UPNP_DISABLED)
        );
    })
    .await;
}

/// Whether the start left anything behind: a session, a stream admission or a
/// `PlaybackStarted`.
fn assert_nothing_started(sys: &TestSystem, stream: &str) {
    assert!(sys.sessions().is_empty());
    assert!(sys.coordinator().allowed_reader_ips(stream).is_empty());
    assert!(!sys
        .events
        .stream_events()
        .iter()
        .any(|event| matches!(event, StreamEvent::PlaybackStarted { .. })));
}

/// Proves: a start to a room that never answers stops after the attempt in
/// flight once nobody waits for it (the client stopped and closed its socket),
/// instead of running out every retry. Switcher-8: a move to an unplugged
/// Kitchen held the stopped cast's teardown for 44 s of retries.
#[tokio::test]
async fn an_abandoned_start_to_a_silent_room_stops_after_the_attempt_in_flight() {
    let timeout = Duration::from_millis(300);
    let sys = TestSystem::builder()
        .speakers(["Kitchen"])
        .soap_timeout(timeout)
        .build()
        .await;
    let kitchen = sys.ip("Kitchen");
    sys.fake.fail(&kitchen, "SetAVTransportURI", Failure::Hang);
    let stream = sys.new_stream();
    let token = CancellationToken::new();
    let cancel = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(timeout / 2).await;
        cancel.cancel();
    });

    let started = std::time::Instant::now();
    let results = run_abandonable(token, sys.start(&stream, &["Kitchen"], false)).await;
    let elapsed = started.elapsed();

    assert!(!results[0].success, "{results:?}");
    assert_eq!(
        av_actions_since(&sys, &kitchen, 0),
        ["SetAVTransportURI"],
        "the attempt in flight runs out; no retry follows"
    );
    let budget = timeout * 2 + Duration::from_millis(500);
    assert!(elapsed < budget, "took {elapsed:?}, more than {budget:?}");
    assert_nothing_started(&sys, &stream);
}

/// Proves: a start abandoned before the room is given the stream sends it
/// nothing and says it was stopped.
#[tokio::test]
async fn an_abandoned_start_gives_the_room_nothing() {
    within("abandoned start", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        let token = CancellationToken::new();
        token.cancel();

        let results = run_abandonable(token, sys.start(&stream, &["Kitchen"], false)).await;

        assert!(!results[0].success, "{results:?}");
        assert_eq!(results[0].error.as_deref(), Some("The cast was stopped"));
        assert!(av_actions_since(&sys, &kitchen, 0).is_empty());
        assert_nothing_started(&sys, &stream);
    })
    .await;
}

/// Proves: abandoning a start never strands a room half-way. Once
/// `SetAVTransportURI` has been answered, `Play` is still sent and the
/// session recorded, so the teardown that abandoned it can stop the room.
#[tokio::test]
async fn a_start_abandoned_after_the_room_took_the_stream_is_followed_through() {
    within("abandoned mid start", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let delay = Duration::from_millis(200);
        sys.fake
            .fail(&kitchen, "SetAVTransportURI", Failure::Delay(delay));
        let stream = sys.new_stream();
        let token = CancellationToken::new();
        let cancel = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(delay / 2).await;
            cancel.cancel();
        });

        let results = run_abandonable(token, sys.start(&stream, &["Kitchen"], false)).await;

        assert!(results[0].success, "{results:?}");
        assert_eq!(
            av_actions_since(&sys, &kitchen, 0),
            ["SetAVTransportURI", "Play"]
        );
        assert!(sys.session(&stream, "Kitchen").is_some());
    })
    .await;
}

/// Proves: a grouped start abandoned while its coordinator is being given the
/// stream follows the coordinator through, then tells no further room to
/// join, so the teardown that abandoned it has one recorded room to stop.
#[tokio::test]
async fn an_abandoned_grouped_start_joins_no_further_room() {
    within("abandoned grouped start", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let delay = Duration::from_millis(200);
        for room in ["Kitchen", "Office"] {
            sys.fake.fail(&sys.ip(room), "Play", Failure::Delay(delay));
        }
        let stream = sys.new_stream();
        let token = CancellationToken::new();
        let cancel = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(delay / 2).await;
            cancel.cancel();
        });

        let results = run_abandonable(
            token,
            sys.start_rooms(&stream, &["Kitchen", "Office"], None),
        )
        .await;

        assert_eq!(results.len(), 2, "{results:?}");
        assert_eq!(
            results.iter().filter(|result| result.success).count(),
            1,
            "{results:?}"
        );
        assert!(results.iter().any(
            |result| !result.success && result.error.as_deref() == Some("The cast was stopped")
        ));
        assert!(sys.fake.joins().is_empty(), "{:?}", sys.fake.joins());
        assert_eq!(sys.sessions().len(), 1);
    })
    .await;
}

/// Records `leader_ip` as reporting PLAYING `delay` after `room_ip` is first
/// told to join a group, as a leader's GENA NOTIFY would.
fn play_after_first_join(sys: &TestSystem, leader_ip: &str, room_ip: &str, delay: Duration) {
    let fake = sys.fake.clone();
    let state = sys.services.sonos_state.clone();
    let (leader, room) = (leader_ip.to_string(), room_ip.to_string());
    tokio::spawn(async move {
        fake.wait_for_call(0, |call| call.sets_uri_starting_with(&room, "x-rincon:"))
            .await;
        tokio::time::sleep(delay).await;
        state.record_transport_state(&leader, TransportState::Playing);
    });
}

/// Proves: a room that refuses a join with fault 1001 is told to join once
/// more as soon as its leader reports PLAYING, and joins. Issue 371: rooms
/// joining a leader that had been sent `Play` but did not yet report PLAYING
/// were refused with 1001, and every one joined on a later try.
#[tokio::test]
async fn a_join_refused_with_1001_is_tried_once_more_when_the_leader_plays() {
    within("join refused once", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let office = sys.ip("Office");
        sys.fake
            .fail(&office, "SetAVTransportURI", Failure::FaultOnce(1001));
        let stream = sys.new_stream();
        play_after_first_join(&sys, &kitchen, &office, Duration::from_millis(300));

        let started = std::time::Instant::now();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        let elapsed = started.elapsed();

        assert!(results.iter().all(|result| result.success), "{results:?}");
        assert_eq!(joins_since(&sys, 0, &office), 2);
        assert!(sys.session(&stream, "Office").is_some());
        assert!(
            elapsed < Duration::from_millis(2500),
            "the retry waits for the leader to play, not the whole cap: took {elapsed:?}"
        );
    })
    .await;
}

/// Proves: a room that refuses a join with fault 1001 twice is told to join
/// only twice, after a short wait when its leader reported PLAYING while the
/// refusal was on its way, and is then reported as failed with the refusal,
/// as a refused join always was.
#[tokio::test]
async fn a_join_refused_with_1001_twice_fails() {
    within("join refused twice", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let office = sys.ip("Office");
        let refusal = Duration::from_millis(500);
        sys.fake.fail(
            &office,
            "SetAVTransportURI",
            Failure::SlowFault(1001, refusal),
        );
        play_after_first_join(&sys, &sys.ip("Kitchen"), &office, Duration::ZERO);
        let stream = sys.new_stream();

        let started = std::time::Instant::now();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        let elapsed = started.elapsed();

        assert_eq!(
            sys.outcome(&results),
            [("Kitchen".to_string(), true), ("Office".to_string(), false)]
        );
        let office_result = results.iter().find(|r| r.speaker_ip == office).unwrap();
        assert!(
            office_result
                .error
                .as_deref()
                .is_some_and(|error| error.contains("1001")),
            "{results:?}"
        );
        assert_eq!(joins_since(&sys, 0, &office), 2);
        assert!(sys.session(&stream, "Office").is_none());
        assert!(sys.session(&stream, "Kitchen").is_some());
        assert!(
            elapsed >= 2 * refusal + Duration::from_secs(1),
            "the second try waits for the leader to settle: took {elapsed:?}"
        );
    })
    .await;
}

/// Proves: a start abandoned while a room refused with fault 1001 waits for
/// its leader stops waiting and does not tell the room to join again.
#[tokio::test]
async fn a_join_refused_with_1001_is_not_retried_once_abandoned() {
    within("join refused then abandoned", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let office = sys.ip("Office");
        sys.fake
            .fail(&office, "SetAVTransportURI", Failure::FaultOnce(1001));
        let stream = sys.new_stream();
        let token = CancellationToken::new();
        let cancel = token.clone();
        let fake = sys.fake.clone();
        let joining = office.clone();
        tokio::spawn(async move {
            fake.wait_for_call(0, |call| call.sets_uri_starting_with(&joining, "x-rincon:"))
                .await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            cancel.cancel();
        });

        let started = std::time::Instant::now();
        let results = run_abandonable(
            token,
            sys.start_rooms(&stream, &["Kitchen", "Office"], None),
        )
        .await;
        let elapsed = started.elapsed();

        assert_eq!(
            sys.outcome(&results),
            [("Kitchen".to_string(), true), ("Office".to_string(), false)]
        );
        assert_eq!(joins_since(&sys, 0, &office), 1);
        assert!(sys.session(&stream, "Office").is_none());
        assert!(
            elapsed < Duration::from_secs(2),
            "the wait ends when the start is abandoned: took {elapsed:?}"
        );
    })
    .await;
}

/// Proves: a PLAYING the leader reported before the join was asked does not
/// count as the leader playing the cast. It may be other music the leader
/// was playing, or stale behind a dead callback, so the refused room waits
/// for a PLAYING heard since, rather than only settling for a second.
#[tokio::test]
async fn a_join_refused_with_1001_waits_for_a_playing_heard_since() {
    within("join refused with a stale playing", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let office = sys.ip("Office");
        sys.fake
            .fail(&office, "SetAVTransportURI", Failure::FaultOnce(1001));
        sys.services
            .sonos_state
            .record_transport_state(&kitchen, TransportState::Playing);
        let fresh = Duration::from_millis(1500);
        play_after_first_join(&sys, &kitchen, &office, fresh);
        let stream = sys.new_stream();

        let started = std::time::Instant::now();
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        let elapsed = started.elapsed();

        assert!(results.iter().all(|result| result.success), "{results:?}");
        assert_eq!(joins_since(&sys, 0, &office), 2);
        assert!(
            elapsed >= fresh && elapsed < Duration::from_millis(2500),
            "the retry waits for the PLAYING heard since the join, not the old one \
             or the whole cap: took {elapsed:?}"
        );
    })
    .await;
}

/// Casts to Office, Kitchen and Bedroom, then makes the next group join of
/// Kitchen and Bedroom fail with fault 1001. Removing Office, the leader,
/// promotes one of them, which is never told to join, and re-points the
/// other to it. Returns the system, the stream and the two followers.
async fn cast_with_refused_repoints() -> (TestSystem, String, [String; 2]) {
    let sys = TestSystem::builder()
        .speakers(["Office", "Kitchen", "Bedroom"])
        .build()
        .await;
    let stream = sys.new_stream();
    let results = sys
        .start_rooms(&stream, &["Office", "Kitchen", "Bedroom"], None)
        .await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
    let followers = [sys.ip("Kitchen"), sys.ip("Bedroom")];
    for ip in &followers {
        sys.fake.fail_joins(ip, Failure::FaultOnce(1001));
    }
    (sys, stream, followers)
}

/// Waits for the first group join one of `followers` is sent at or after
/// `from`, and returns the promoted and the re-pointed follower's addresses.
async fn first_repoint(
    fake: &FakeSonosSystem,
    from: usize,
    followers: &[String; 2],
) -> (String, String) {
    let call = fake
        .wait_for_call(from, |call| {
            followers
                .iter()
                .any(|ip| call.sets_uri_starting_with(ip, "x-rincon:"))
        })
        .await;
    let promoted = followers.iter().find(|ip| **ip != call.speaker_ip).unwrap();
    (promoted.clone(), call.speaker_ip)
}

/// Removes the room at `ip` from `stream` and says how long it took.
async fn timed_removal(sys: &TestSystem, stream: &str, ip: &str) -> Duration {
    let started = std::time::Instant::now();
    sys.coordinator()
        .stop_playback_speaker(stream, ip, Some(SpeakerRemovalReason::UserRemoved))
        .await;
    started.elapsed()
}

/// How many times the speaker at `ip` was told to join a group at or after
/// `from`.
fn joins_since(sys: &TestSystem, from: usize, ip: &str) -> usize {
    sys.fake
        .calls_since(from)
        .iter()
        .filter(|call| call.sets_uri_starting_with(ip, "x-rincon:"))
        .count()
}

/// Proves: a room that refuses to follow the room promoted to lead a cast
/// with fault 1001 is told once more when the new leader plays, and follows
/// it. A device test saw a room re-pointed just after its new leader was
/// told to play refused with 1001, then left out of the cast.
#[tokio::test]
async fn a_repoint_refused_with_1001_is_tried_once_more_when_the_new_leader_plays() {
    within("re-point refused once", async {
        let (sys, stream, followers) = cast_with_refused_repoints().await;
        let from = sys.fake.next_seq();
        let fake = sys.fake.clone();
        let state = sys.services.sonos_state.clone();
        let watching = tokio::spawn(async move {
            let (promoted, repointed) = first_repoint(&fake, from, &followers).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            state.record_transport_state(&promoted, TransportState::Playing);
            (promoted, repointed)
        });

        let elapsed = timed_removal(&sys, &stream, &sys.ip("Office")).await;
        let (promoted, repointed) = watching.await.unwrap();

        assert_eq!(joins_since(&sys, from, &promoted), 0);
        assert_eq!(
            joins_since(&sys, from, &repointed),
            2,
            "{}",
            sys.fake.format_log()
        );
        let session = sys
            .sessions()
            .into_iter()
            .find(|s| s.stream_id == stream && s.speaker_ip == repointed)
            .expect("the re-pointed room stays in the cast");
        assert_eq!(session.coordinator_ip.as_deref(), Some(promoted.as_str()));
        assert_eq!(
            sys.fake
                .coordinator_name_of(&sys.fake.speaker_at(&repointed).name),
            sys.fake.speaker_at(&promoted).name,
            "{}",
            sys.fake.format_log()
        );
        assert!(
            elapsed < Duration::from_millis(2500),
            "the retry waits for the new leader to play, not the whole cap: took {elapsed:?}"
        );
    })
    .await;
}

/// Proves: a room whose session ends while it waits to be told once more to
/// follow a new leader is not told again, and the wait ends with it.
#[tokio::test]
async fn a_repoint_refused_with_1001_is_not_retried_once_the_room_has_left() {
    within("re-point refused then left", async {
        let (sys, stream, followers) = cast_with_refused_repoints().await;
        let from = sys.fake.next_seq();
        let fake = sys.fake.clone();
        let coordinator = sys.coordinator().clone();
        let leaving = stream.clone();
        let watching = tokio::spawn(async move {
            let (_, repointed) = first_repoint(&fake, from, &followers).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            coordinator.remove_test_session(&leaving, &repointed);
            repointed
        });

        let elapsed = timed_removal(&sys, &stream, &sys.ip("Office")).await;
        let repointed = watching.await.unwrap();

        assert_eq!(
            joins_since(&sys, from, &repointed),
            1,
            "{}",
            sys.fake.format_log()
        );
        assert!(sys
            .sessions()
            .iter()
            .all(|s| !(s.stream_id == stream && s.speaker_ip == repointed)));
        assert!(
            elapsed < Duration::from_secs(2),
            "the wait ends when the room leaves the cast: took {elapsed:?}"
        );
    })
    .await;
}
