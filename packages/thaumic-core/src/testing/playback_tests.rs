//! Playback start, takeover, grouping and promotion, end to end against the
//! fake household.
//!
//! These run on the steady clock (see [`super::clock`]).

use std::net::Ipv4Addr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::api::http::create_router;
use crate::events::{BroadcastEvent, SonosEvent, SpeakerRemovalReason, StreamEvent};
use crate::services::GroupRole;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;
use crate::stream::AudioCodec;

use super::fake_desk::{FakeApp, FakeDesk};
use super::fake_sonos::Failure;
use super::harness::{eventually, joins_since, within, TestSystem};

/// AVTransport actions the speaker at `ip` received at or after `seq`.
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

fn av_actions(sys: &TestSystem, ip: &str) -> Vec<String> {
    av_actions_since(sys, ip, 0)
}

/// Proves: a single start is `SetAVTransportURI` then `Play`, in that order,
/// carrying the stream URI and DIDL metadata; the speaker then fetches the
/// stream URL from its own address; a coordinator session is recorded and
/// `PlaybackStarted` is emitted.
#[tokio::test]
async fn a_single_start_sets_the_uri_plays_and_is_fetched() {
    within("single start", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");

        assert_eq!(av_actions(&sys, &kitchen), ["SetAVTransportURI", "Play"]);
        let set_uri = sys
            .fake
            .calls_for(&kitchen)
            .into_iter()
            .find(|call| call.action == "SetAVTransportURI")
            .expect("SetAVTransportURI");
        assert_eq!(
            set_uri.arg("CurrentURI"),
            Some(sys.speaker_uri(&stream).as_str())
        );
        assert!(
            set_uri
                .arg("CurrentURIMetaData")
                .is_some_and(|didl| didl.contains("<dc:title>Thaumic Cast</dc:title>")),
            "DIDL-Lite metadata travels with the URI"
        );

        let speaker = sys.fake.speaker_named("Kitchen");
        let fetches = speaker.fetches();
        assert_eq!(fetches.len(), 1, "one fetch of the stream URL");
        assert_eq!(fetches[0].url, sys.stream_url(&stream));
        assert_eq!(fetches[0].local_ip.to_string(), kitchen);
        assert_eq!(fetches[0].status, 200);
        assert!(speaker.is_fetching(), "the connection stays open");

        let session = sys.session(&stream, "Kitchen").expect("a session");
        assert_eq!(session.role, GroupRole::Coordinator);
        assert_eq!(session.coordinator_uuid, Some(sys.uuid("Kitchen")));
        assert_eq!(session.stream_url, sys.stream_url(&stream));

        sys.events
            .wait_for_stream(|event| {
                matches!(event, StreamEvent::PlaybackStarted { stream_id, speaker_ip, .. }
                    if *stream_id == stream && *speaker_ip == kitchen)
            })
            .await;
    })
    .await;
}

/// Proves: when a second stream takes a speaker, the first stream's `Stop`
/// lands before the second's `SetAVTransportURI`, the displaced client is
/// told `SpeakerTakenOver`, and only the new session remains.
#[tokio::test]
async fn a_takeover_stops_the_old_stream_before_setting_the_new_uri() {
    within("takeover", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream_a = sys.new_stream();
        let stream_b = sys.new_stream();

        assert!(sys.start(&stream_a, &["Kitchen"], false).await[0].success);
        let takeover_from = sys.fake.next_seq();
        assert!(sys.start(&stream_b, &["Kitchen"], false).await[0].success);

        let calls = sys.fake.calls_since(takeover_from);
        let stop = calls
            .iter()
            .find(|call| call.is(&kitchen, "Stop"))
            .expect("Stop for the old stream");
        let set_b = calls
            .iter()
            .find(|call| call.sets_uri_starting_with(&kitchen, &sys.speaker_uri(&stream_b)))
            .expect("SetAVTransportURI for the new stream");
        assert!(stop.seq < set_b.seq, "Stop must land before the new URI");
        assert_eq!(
            av_actions_since(&sys, &kitchen, takeover_from),
            ["Stop", "SetAVTransportURI", "Play"]
        );

        let stopped = sys.events.playback_stopped();
        assert_eq!(
            stopped,
            vec![(
                stream_a.clone(),
                kitchen.clone(),
                Some(SpeakerRemovalReason::SpeakerTakenOver)
            )]
        );

        let sessions = sys.sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].stream_id, stream_b);

        let fetches = sys.fake.speaker_named("Kitchen").fetches();
        assert_eq!(fetches.len(), 2);
        assert_eq!(fetches[1].url, sys.stream_url(&stream_b));
    })
    .await;
}

/// Proves: two starts racing for one speaker are serialised by the
/// per-speaker lock — the call log shows one complete start sequence, then a
/// `Stop`, then the other — exactly one session survives, and the loser is
/// told `SpeakerTakenOver`.
#[tokio::test]
async fn concurrent_starts_on_one_speaker_do_not_interleave() {
    within("concurrent starts", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let stream_a = sys.new_stream();
        let stream_b = sys.new_stream();

        let (results_a, results_b) = tokio::join!(
            sys.start(&stream_a, &["Kitchen"], false),
            sys.start(&stream_b, &["Kitchen"], false)
        );
        assert!(results_a[0].success && results_b[0].success);

        assert_eq!(
            av_actions(&sys, &kitchen),
            [
                "SetAVTransportURI",
                "Play",
                "Stop",
                "SetAVTransportURI",
                "Play"
            ],
            "one whole start, then the takeover, then the other whole start"
        );
        let uris: Vec<String> = sys
            .fake
            .calls_for(&kitchen)
            .into_iter()
            .filter(|call| call.action == "SetAVTransportURI")
            .map(|call| call.arg("CurrentURI").unwrap_or_default().to_string())
            .collect();
        let (first, second) = (&uris[0], &uris[1]);
        assert_ne!(first, second);
        let stream_of = |uri: &str| {
            if *uri == sys.speaker_uri(&stream_a) {
                stream_a.clone()
            } else {
                assert_eq!(*uri, sys.speaker_uri(&stream_b));
                stream_b.clone()
            }
        };
        let (loser, winner) = (stream_of(first), stream_of(second));

        let sessions = sys.sessions();
        assert_eq!(sessions.len(), 1, "exactly one session survives");
        assert_eq!(sessions[0].stream_id, winner);
        assert_eq!(
            sys.events.playback_stopped(),
            vec![(loser, kitchen, Some(SpeakerRemovalReason::SpeakerTakenOver))]
        );
    })
    .await;
}

/// Proves: a synced start gives the coordinator the stream URL and joins the
/// others with `x-rincon:<coordinator uuid>`; the slaves never fetch the
/// stream; sessions carry the right roles; and the arbiter moves the group
/// onto RenderingControl subscriptions.
#[tokio::test]
async fn a_grouped_start_joins_slaves_to_the_coordinator() {
    within("grouped start", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Bedroom"])
            .build()
            .await;
        let (kitchen, office, bedroom) = (sys.ip("Kitchen"), sys.ip("Office"), sys.ip("Bedroom"));
        let stream = sys.new_stream();
        let from = sys.fake.next_seq();

        let results = sys
            .start(&stream, &["Kitchen", "Office", "Bedroom"], true)
            .await;
        assert!(results.iter().all(|r| r.success), "{results:?}");

        assert_eq!(
            av_actions_since(&sys, &kitchen, from),
            ["SetAVTransportURI", "Play"]
        );
        let join_uri = format!("x-rincon:{}", sys.uuid("Kitchen"));
        for slave in [&office, &bedroom] {
            assert_eq!(
                av_actions_since(&sys, slave, from),
                ["SetAVTransportURI", "Play"]
            );
            assert!(
                sys.fake
                    .calls_since(from)
                    .iter()
                    .any(|call| call.sets_uri_starting_with(slave, &join_uri)),
                "{slave} joins the coordinator"
            );
            assert!(
                sys.fake.speaker_at(slave).fetches().is_empty(),
                "a slave never fetches the stream"
            );
            assert_eq!(
                sys.fake.speaker_at(slave).coordinator_uuid(),
                sys.uuid("Kitchen")
            );
        }
        assert_eq!(sys.fake.speaker_named("Kitchen").fetches().len(), 1);

        let coordinator = sys
            .session(&stream, "Kitchen")
            .expect("coordinator session");
        assert_eq!(coordinator.role, GroupRole::Coordinator);
        for name in ["Office", "Bedroom"] {
            let slave = sys.session(&stream, name).expect("slave session");
            assert_eq!(slave.role, GroupRole::Slave);
            assert_eq!(slave.coordinator_ip.as_deref(), Some(kitchen.as_str()));
            assert_eq!(slave.coordinator_uuid, Some(sys.uuid("Kitchen")));
            assert_eq!(slave.stream_url, join_uri);
        }

        for ip in [&kitchen, &office, &bedroom] {
            assert!(
                sys.fake
                    .subscription(ip, SonosService::RenderingControl)
                    .is_some(),
                "{ip} is on RenderingControl for the sync session"
            );
        }

        // A slave's own volume now arrives through RenderingControl and is
        // cached under the slave's address, not the coordinator's.
        assert_eq!(
            sys.fake.notify_rendering_control(&office, 40, false).await,
            200
        );
        sys.events
            .wait_for_sonos(|event| {
                matches!(event, SonosEvent::GroupVolume { speaker_ip, volume, .. }
                    if *speaker_ip == office && *volume == 40)
            })
            .await;
        assert_eq!(
            sys.services
                .sonos_state
                .group_volumes
                .get(&office)
                .map(|v| *v),
            Some(40)
        );
    })
    .await;
}

/// Proves: a PCM stream is handed over as an `http://...live.wav` URI, the
/// speaker fetches exactly that URL, and the fetch is answered — after the
/// prefill delay the PCM path imposes — with the stream's WAV response.
#[tokio::test]
async fn a_pcm_start_is_fetched_as_a_wav_url() {
    within("pcm start", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen"])
            .codec(AudioCodec::Pcm)
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen"], false).await;
        assert!(results[0].success, "{results:?}");

        let uri = sys.speaker_uri(&stream);
        assert!(uri.starts_with("http://") && uri.ends_with(".wav"), "{uri}");
        assert!(sys
            .fake
            .calls_for(&kitchen)
            .iter()
            .any(|call| call.sets_uri_starting_with(&kitchen, &uri)));
        let fetches = sys.fake.speaker_named("Kitchen").fetches();
        assert_eq!(fetches.len(), 1);
        assert_eq!(fetches[0].url, uri);
        assert_eq!(fetches[0].status, 200);
        assert!(sys.fake.speaker_named("Kitchen").is_fetching());
        assert_eq!(
            sys.coordinator().get_expected_stream(&kitchen).as_deref(),
            Some(uri.as_str())
        );
    })
    .await;
}

/// Proves: removing the coordinator of a synced group stops it and promotes
/// a slave, which leaves its group, receives the stream URL, and fetches it
/// from its own address; the remaining slave is re-pointed to the promoted
/// speaker's UUID; session roles follow; and `PlaybackStopped` is emitted for
/// the old coordinator only.
#[tokio::test]
async fn removing_the_coordinator_promotes_a_slave_and_repoints_the_rest() {
    within("promotion", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Bedroom"])
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let stream = sys.new_stream();
        assert!(sys
            .start(&stream, &["Kitchen", "Office", "Bedroom"], true)
            .await
            .iter()
            .all(|r| r.success));
        let from = sys.fake.next_seq();

        let stopped = sys
            .coordinator()
            .stop_playback_speaker(&stream, &kitchen, Some(SpeakerRemovalReason::UserRemoved))
            .await;
        assert_eq!(stopped, vec![kitchen.clone()]);

        assert_eq!(
            av_actions_since(&sys, &kitchen, from),
            ["GetTransportInfo", "Stop", "SetAVTransportURI"],
            "old coordinator: asked whether it is paused, stopped, then switched to its queue"
        );
        let queue_uri = format!("x-rincon-queue:{}#0", sys.uuid("Kitchen"));
        assert!(sys
            .fake
            .calls_since(from)
            .iter()
            .any(|call| call.sets_uri_starting_with(&kitchen, &queue_uri)));

        // Which slave got promoted is up to the session store's iteration
        // order; the log says which received the stream URL.
        let promoted = ["Office", "Bedroom"]
            .into_iter()
            .find(|name| {
                sys.fake.calls_since(from).iter().any(|call| {
                    call.sets_uri_starting_with(&sys.ip(name), &sys.speaker_uri(&stream))
                })
            })
            .expect("one slave receives the stream URL");
        let remaining = if promoted == "Office" {
            "Bedroom"
        } else {
            "Office"
        };
        let (promoted_ip, remaining_ip) = (sys.ip(promoted), sys.ip(remaining));

        assert_eq!(
            av_actions_since(&sys, &promoted_ip, from),
            [
                "BecomeCoordinatorOfStandaloneGroup",
                "SetAVTransportURI",
                "Play"
            ]
        );
        let fetches = sys.fake.speaker_named(promoted).fetches();
        assert_eq!(
            fetches.len(),
            1,
            "{promoted} fetches the stream once promoted"
        );
        assert_eq!(fetches[0].local_ip.to_string(), promoted_ip);
        assert_eq!(fetches[0].status, 200);
        assert!(sys.fake.speaker_named(promoted).is_fetching());

        assert_eq!(
            av_actions_since(&sys, &remaining_ip, from),
            [
                "BecomeCoordinatorOfStandaloneGroup",
                "SetAVTransportURI",
                "Play"
            ]
        );
        let repoint_uri = format!("x-rincon:{}", sys.uuid(promoted));
        assert!(
            sys.fake
                .calls_since(from)
                .iter()
                .any(|call| call.sets_uri_starting_with(&remaining_ip, &repoint_uri)),
            "{remaining} is re-pointed to the promoted speaker"
        );
        assert!(sys.fake.speaker_named(remaining).fetches().is_empty());

        assert!(sys.session(&stream, "Kitchen").is_none());
        let promoted_session = sys.session(&stream, promoted).expect("promoted session");
        assert_eq!(promoted_session.role, GroupRole::Coordinator);
        assert_eq!(promoted_session.coordinator_uuid, Some(sys.uuid(promoted)));
        assert_eq!(promoted_session.stream_url, sys.stream_url(&stream));
        let remaining_session = sys.session(&stream, remaining).expect("remaining session");
        assert_eq!(remaining_session.role, GroupRole::Slave);
        assert_eq!(remaining_session.coordinator_ip, Some(promoted_ip.clone()));
        assert_eq!(remaining_session.stream_url, repoint_uri);

        assert_eq!(
            sys.events.playback_stopped(),
            vec![(stream, kitchen, Some(SpeakerRemovalReason::UserRemoved))],
            "only the old coordinator is reported stopped"
        );
    })
    .await;
}

/// Proves: when another stream takes the would-be-promoted slave while the
/// promotion is still stopping the old coordinator, the promotion notices
/// under the speaker's start lock and does not overwrite the new stream's
/// session; the slave's call log holds only the takeover, with no
/// interleaved promotion calls.
#[tokio::test]
async fn a_promotion_that_loses_the_slave_to_a_takeover_stands_down() {
    within("promotion vs takeover", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let (kitchen, office) = (sys.ip("Kitchen"), sys.ip("Office"));
        let stream_a = sys.new_stream();
        assert!(sys
            .start(&stream_a, &["Kitchen", "Office"], true)
            .await
            .iter()
            .all(|r| r.success));
        let stream_b = sys.new_stream();
        let from = sys.fake.next_seq();

        // Hold the promotion in its first step so the takeover lands while
        // it is in flight.
        sys.fake
            .fail(&kitchen, "Stop", Failure::Delay(Duration::from_millis(300)));

        let (stopped, results_b) = tokio::join!(
            sys.coordinator().stop_playback_speaker(
                &stream_a,
                &kitchen,
                Some(SpeakerRemovalReason::UserRemoved)
            ),
            async {
                sys.fake
                    .wait_for_call(from, |call| call.is(&kitchen, "Stop"))
                    .await;
                sys.start(&stream_b, &["Office"], false).await
            }
        );
        assert!(results_b[0].success, "{results_b:?}");
        assert_eq!(stopped, vec![kitchen.clone()]);

        assert_eq!(
            av_actions_since(&sys, &office, from),
            [
                "BecomeCoordinatorOfStandaloneGroup",
                "SetAVTransportURI",
                "Play"
            ],
            "only the takeover touched the slave, leaving its group, not stopping it"
        );
        let sessions = sys.sessions();
        assert_eq!(sessions.len(), 1, "{sessions:?}");
        assert_eq!(sessions[0].stream_id, stream_b);
        assert_eq!(sessions[0].speaker_ip, office);
        assert_eq!(sessions[0].role, GroupRole::Coordinator);
        assert_eq!(
            sys.coordinator().get_expected_stream(&office),
            Some(sys.speaker_uri(&stream_b))
        );
        assert_eq!(
            sys.fake
                .speaker_named("Office")
                .fetches()
                .last()
                .map(|f| f.url.clone()),
            Some(sys.stream_url(&stream_b))
        );
        assert!(sys.events.playback_stopped().contains(&(
            stream_a,
            office,
            Some(SpeakerRemovalReason::SpeakerTakenOver)
        )));
    })
    .await;
}

/// Proves: the re-point step of a promotion, like the promotion itself,
/// stands down for a slave that another stream has taken while the promotion
/// was in flight. The taken speaker sees only the takeover — never the
/// re-point's leave and re-join — and keeps the new stream's session.
///
/// Which slave gets promoted is not fixed, so both slaves' `leave` is delayed
/// and the promoted one is learned from the first leave that arrives; the
/// takeover then targets the other.
#[tokio::test]
async fn a_repoint_that_loses_its_slave_to_a_takeover_stands_down() {
    within("re-point vs takeover", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Bedroom"])
            .build()
            .await;
        let (kitchen, office, bedroom) = (sys.ip("Kitchen"), sys.ip("Office"), sys.ip("Bedroom"));
        let stream_a = sys.new_stream();
        assert!(sys
            .start(&stream_a, &["Kitchen", "Office", "Bedroom"], true)
            .await
            .iter()
            .all(|r| r.success));
        let stream_b = sys.new_stream();
        let from = sys.fake.next_seq();

        for slave in [&office, &bedroom] {
            sys.fake.fail(
                slave,
                "BecomeCoordinatorOfStandaloneGroup",
                Failure::Delay(Duration::from_millis(300)),
            );
        }

        let taken = Arc::new(Mutex::new(String::new()));
        let (stopped, results_b) = tokio::join!(
            sys.coordinator().stop_playback_speaker(
                &stream_a,
                &kitchen,
                Some(SpeakerRemovalReason::UserRemoved)
            ),
            async {
                let leave = sys
                    .fake
                    .wait_for_call(from, |call| {
                        call.action == "BecomeCoordinatorOfStandaloneGroup"
                            && (call.speaker_ip == office || call.speaker_ip == bedroom)
                    })
                    .await;
                let other = if leave.speaker_ip == office {
                    "Bedroom"
                } else {
                    "Office"
                };
                *taken.lock().unwrap() = sys.ip(other);
                sys.start(&stream_b, &[other], false).await
            }
        );
        assert!(results_b[0].success, "{results_b:?}");
        assert_eq!(stopped, vec![kitchen.clone()]);
        let taken = taken.lock().unwrap().clone();
        let promoted = if taken == office { &bedroom } else { &office };

        let joins: Vec<_> = sys
            .fake
            .calls_since(from)
            .into_iter()
            .filter(|call| call.sets_uri_starting_with(&taken, "x-rincon:"))
            .collect();
        assert!(
            joins.is_empty(),
            "the taken slave was re-pointed: {joins:?}"
        );
        let session = sys.sessions().into_iter().find(|s| s.speaker_ip == taken);
        assert_eq!(
            session.as_ref().map(|s| (s.stream_id.clone(), s.role)),
            Some((stream_b.clone(), GroupRole::Coordinator)),
            "{session:?}"
        );
        assert_eq!(
            sys.fake.speaker_at(&taken).current_uri(),
            sys.speaker_uri(&stream_b)
        );
        let promoted_session = sys.session(
            &stream_a,
            if promoted == &office {
                "Office"
            } else {
                "Bedroom"
            },
        );
        assert_eq!(
            promoted_session.as_ref().map(|s| s.role),
            Some(GroupRole::Coordinator),
            "the other slave was still promoted: {:?}",
            sys.sessions()
        );
    })
    .await;
}

/// Proves: once another stream has taken a speaker, tearing the first stream
/// down sends that speaker nothing — it keeps playing the new stream.
///
/// A stop reads the speakers from the stream's sessions under the regroup
/// lock, so what is observable end to end is this: no SOAP reaches the taken
/// speaker, and its fetch survives.
#[tokio::test]
async fn tearing_down_a_replaced_stream_leaves_the_taken_speaker_alone() {
    within("stop after replacement", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let stream_a = sys.new_stream();
        let stream_b = sys.new_stream();
        assert!(sys.start(&stream_a, &["Kitchen"], false).await[0].success);
        assert!(sys.start(&stream_b, &["Kitchen"], false).await[0].success);
        let from = sys.fake.next_seq();

        sys.coordinator().remove_stream_async(&stream_a).await;

        assert!(
            sys.fake.calls_since(from).is_empty(),
            "no request reached the speaker: {:?}",
            sys.fake.calls_since(from)
        );
        let sessions = sys.sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].stream_id, stream_b);
        assert!(sys.fake.speaker_named("Kitchen").is_fetching());
        assert_eq!(
            sys.fake.speaker_named("Kitchen").current_uri(),
            sys.speaker_uri(&stream_b)
        );
        sys.events
            .wait_for_stream(|event| {
                matches!(event, StreamEvent::Ended { stream_id, .. } if *stream_id == stream_a)
            })
            .await;
    })
    .await;
}

/// Proves: tearing down a synced group unjoins every slave before the
/// coordinator is stopped, so no slave is left following a coordinator that
/// has gone silent, and the slaves' sync-session RenderingControl
/// subscriptions are released with the group.
#[tokio::test]
async fn tearing_down_a_synced_group_unjoins_slaves_before_stopping_the_coordinator() {
    within("synced teardown", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office", "Bedroom"])
            .build()
            .await;
        let (kitchen, office, bedroom) = (sys.ip("Kitchen"), sys.ip("Office"), sys.ip("Bedroom"));
        let stream = sys.new_stream();
        assert!(sys
            .start(&stream, &["Kitchen", "Office", "Bedroom"], true)
            .await
            .iter()
            .all(|r| r.success));
        let from = sys.fake.next_seq();

        sys.coordinator().remove_stream_async(&stream).await;

        let calls = sys.fake.calls_since(from);
        let stop = calls
            .iter()
            .find(|call| call.is(&kitchen, "Stop"))
            .expect("the coordinator is stopped");
        for slave in [&office, &bedroom] {
            let leave = calls
                .iter()
                .find(|call| call.is(slave, "BecomeCoordinatorOfStandaloneGroup"))
                .unwrap_or_else(|| panic!("{slave} is unjoined: {calls:?}"));
            assert!(
                leave.seq < stop.seq,
                "{slave} left (seq {}) before the coordinator stopped (seq {})",
                leave.seq,
                stop.seq
            );
            assert_eq!(
                sys.fake.speaker_at(slave).coordinator_uuid(),
                sys.fake.speaker_at(slave).uuid.clone()
            );
            assert!(
                sys.fake
                    .subscription(slave, SonosService::RenderingControl)
                    .is_none(),
                "{slave} is no longer on RenderingControl"
            );
        }
        assert!(sys.sessions().is_empty());
        assert!(!sys.fake.speaker_named("Kitchen").is_fetching());
    })
    .await;
}

/// Proves: an unsynced multi-speaker start gives every speaker the stream URL
/// and every speaker fetches it from its own address.
#[tokio::test]
async fn an_unsynced_start_has_every_speaker_fetch_the_stream() {
    within("unsynced start", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let stream = sys.new_stream();

        let results = sys.start(&stream, &["Kitchen", "Office"], false).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");

        for name in ["Kitchen", "Office"] {
            let ip = sys.ip(name);
            assert_eq!(av_actions(&sys, &ip), ["SetAVTransportURI", "Play"]);
            let fetches = sys.fake.speaker_named(name).fetches();
            assert_eq!(fetches.len(), 1, "{name} fetches");
            assert_eq!(fetches[0].url, sys.stream_url(&stream));
            assert_eq!(fetches[0].local_ip.to_string(), ip);
            let session = sys.session(&stream, name).expect("session");
            assert_eq!(session.role, GroupRole::Coordinator);
        }
        assert_eq!(
            sys.coordinator().allowed_reader_ips(&stream).len(),
            2,
            "both speakers are entitled to fetch"
        );
    })
    .await;
}

/// Proves: at the moment a speaker issues its fetch — while `play_uri` is
/// still in flight and before the session is recorded — the stream's
/// allowlist already names that speaker, on the single-start path and on the
/// promotion path.
///
/// Limit: every loopback peer counts as the companion host, so with fakes on
/// 127/8 a refusal (404) cannot be provoked and `strict_stream_access` is
/// not exercised here. What is observable is the allowlist itself; the 200
/// the fetch receives is not evidence of anything, as it would be served to
/// any loopback peer. `decide_stream_access` has its own unit tests.
#[tokio::test]
async fn a_speaker_is_on_the_allowlist_when_its_fetch_arrives() {
    within("allowlist at fetch time", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let (kitchen, office) = (sys.ip("Kitchen"), sys.ip("Office"));

        /// (fetching speaker, the stream's allowlist at that moment).
        type Observed = Vec<(String, Vec<String>)>;
        let seen: Arc<Mutex<Observed>> = Arc::new(Mutex::new(Vec::new()));
        let coordinator = Arc::clone(sys.coordinator());
        let record = Arc::clone(&seen);
        sys.fake.on_fetch(move |speaker, url| {
            // .../stream/{id}/live
            let stream_id = url
                .split('/')
                .rev()
                .nth(1)
                .expect("stream id in the fetch URL")
                .to_string();
            record.lock().unwrap().push((
                speaker.ip_string(),
                coordinator.allowed_reader_ips(&stream_id),
            ));
        });

        let stream = sys.new_stream();
        assert!(sys
            .start(&stream, &["Kitchen", "Office"], true)
            .await
            .iter()
            .all(|r| r.success));
        sys.coordinator()
            .stop_playback_speaker(&stream, &kitchen, Some(SpeakerRemovalReason::UserRemoved))
            .await;

        let seen = seen.lock().unwrap().clone();
        assert_eq!(
            seen.len(),
            2,
            "one fetch at start, one at promotion: {seen:?}"
        );
        assert_eq!(seen[0].0, kitchen);
        assert!(seen[0].1.contains(&kitchen), "start: {:?}", seen[0].1);
        assert_eq!(seen[1].0, office);
        assert!(seen[1].1.contains(&office), "promotion: {:?}", seen[1].1);
    })
    .await;
}

/// Proves: "Stop all casts" ends every stream and reports how many it ended;
/// with no extension connected from another machine, none of them count as
/// remote.
#[tokio::test]
async fn stop_all_casts_reports_what_it_ended() {
    within("stop all casts", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .build()
            .await;
        let first = sys.new_stream();
        let second = sys.new_stream();
        assert!(sys.start(&first, &["Kitchen"], false).await[0].success);
        assert!(sys.start(&second, &["Office"], false).await[0].success);

        let outcome = sys.services.stop_all_casts(None).await;

        assert_eq!(outcome.stopped, 2);
        assert_eq!(outcome.remote, 0);
        assert_eq!(sys.coordinator().stream_count(), 0);
        assert!(sys.sessions().is_empty());
    })
    .await;
}

/// Proves: "Stop all casts" says that a stream ended both at once and when
/// its rooms are free, which is when a list of the casting rooms, such as the
/// window's, can be read again.
#[tokio::test]
async fn stop_all_casts_says_so_again_once_the_rooms_are_free() {
    within("stop all, told twice", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let stream = sys.new_stream();
        assert!(sys.start(&stream, &["Kitchen"], false).await[0].success);
        let mut events = sys.services.broadcast_tx.subscribe();

        let listen = async {
            let mut casting = Vec::new();
            while casting.len() < 2 {
                let event = events.recv().await.expect("an event");
                if matches!(event, BroadcastEvent::Stream(StreamEvent::Ended { .. })) {
                    casting.push(sys.sessions().len());
                }
            }
            casting
        };
        let (casting, _) = tokio::join!(listen, sys.services.stop_all_casts(None));

        assert_eq!(casting, [1, 0]);
    })
    .await;
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Connects to `/ws`, as each connection of a browser extension does.
async fn connect(sys: &TestSystem) -> Socket {
    connect_to(sys.services.network.get_port()).await
}

async fn connect_to(port: u16) -> Socket {
    let url = format!("ws://127.0.0.1:{port}/ws");
    connect_async(url).await.expect("a connection").0
}

/// The next JSON message on `socket`, or `None` once it has closed.
async fn next_message(socket: &mut Socket) -> Option<serde_json::Value> {
    while let Some(Ok(message)) = socket.next().await {
        if let Ok(message) = serde_json::from_str(&message.to_string()) {
            return Some(message);
        }
    }
    None
}

/// The payload of the next `kind` message on `socket`.
async fn answer(socket: &mut Socket, kind: &str) -> serde_json::Value {
    first_of(socket, &[kind]).await
}

/// The payload of the next message on `socket` that is one of `kinds`.
async fn first_of(socket: &mut Socket, kinds: &[&str]) -> serde_json::Value {
    loop {
        let message = next_message(socket).await.expect("an open connection");
        if kinds.iter().any(|kind| message["type"] == *kind) {
            return message["payload"].clone();
        }
    }
}

/// Asks for the stream of the connection `audio` to play in the rooms `names`,
/// and does not wait.
async fn ask_for(audio: &mut Socket, sys: &TestSystem, names: &[&str]) {
    let ips: Vec<String> = names.iter().map(|name| sys.ip(name)).collect();
    let rooms: Vec<String> = names.iter().map(|name| sys.uuid(name)).collect();
    let start = serde_json::json!({
        "type": "START_PLAYBACK",
        "payload": { "speakerIps": ips, "rooms": rooms },
    });
    audio.send(Message::text(start.to_string())).await.unwrap();
}

/// A browser extension that casts: the connection it hears events on, the
/// one that carries the audio, and the cast's stream.
struct CastingClient {
    control: Socket,
    audio: Socket,
    stream: String,
}

impl CastingClient {
    /// Connects, with a stream that no room plays yet.
    async fn connect(sys: &TestSystem) -> Self {
        let control = connect(sys).await;
        let mut audio = connect(sys).await;
        let handshake = include_str!("../../../protocol/fixtures/handshake.json");
        audio.send(Message::text(handshake)).await.unwrap();
        let ack = answer(&mut audio, "HANDSHAKE_ACK").await;
        Self {
            control,
            audio,
            stream: ack["streamId"].as_str().unwrap().to_string(),
        }
    }

    /// Asks for its stream to play in the rooms `names`, and does not wait.
    async fn ask_for(&mut self, sys: &TestSystem, names: &[&str]) {
        ask_for(&mut self.audio, sys, names).await;
    }

    /// Connects and casts to the rooms `names`.
    async fn cast(sys: &TestSystem, names: &[&str]) -> Self {
        let mut client = Self::connect(sys).await;
        client.ask_for(sys, names).await;
        let started = answer(&mut client.audio, "PLAYBACK_RESULTS").await;
        let results = started["results"].as_array().unwrap();
        assert!(results.iter().all(|r| r["success"] == true), "{results:?}");
        client
    }

    /// The first thing the control connection says that ends the cast, or
    /// takes a room out of it: `ended`, or a speaker's `Stopped`.
    async fn first_ending(&mut self) -> String {
        while let Some(event) = next_message(&mut self.control).await {
            if event["type"] == "ended" && event["streamId"] == self.stream.as_str() {
                return "ended".to_string();
            }
            if event["type"] == "transportState" && event["state"] == "Stopped" {
                return "a speaker's Stopped".to_string();
            }
        }
        "connection closed".to_string()
    }
}

/// Proves: a companion that quits in the usual way tells each client that its
/// cast ended, ahead of anything else that ends it.
#[tokio::test]
async fn quitting_tells_a_client_that_its_cast_ended() {
    within("quit with a client", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let mut client = CastingClient::cast(&sys, &["Kitchen"]).await;

        let (first, ()) = tokio::join!(client.first_ending(), sys.services.shutdown());

        assert_eq!(first, "ended");
        assert!(sys.sessions().is_empty());
    })
    .await;
}

/// Proves: "Stop all casts" tells the client of a cast to several rooms that
/// it ended while the rooms are still being stopped, ahead of what they say
/// of it themselves, so no room reads as one that stopped by itself.
#[tokio::test]
async fn stop_all_casts_is_told_before_the_rooms_report_that_they_stopped() {
    within("stop all with several rooms", async {
        let rooms = ["Kitchen", "Office", "Study"];
        let sys = TestSystem::builder().speakers(rooms).build().await;
        let mut client = CastingClient::cast(&sys, &rooms).await;
        let leader = sys
            .sessions()
            .into_iter()
            .find(|session| session.role == GroupRole::Coordinator)
            .expect("a leader")
            .speaker_ip;
        sys.fake
            .fail(&leader, "Stop", Failure::Delay(Duration::from_millis(500)));
        let seq = sys.fake.next_seq();

        let report = async {
            sys.fake
                .wait_for_call(seq, |call| call.is(&leader, "Stop"))
                .await;
            let uri = sys.fake.speaker_at(&leader).current_uri();
            sys.fake
                .notify_av_transport(&leader, TransportState::Stopped, &uri)
                .await;
        };
        let (first, outcome, ()) = tokio::join!(
            client.first_ending(),
            sys.services.stop_all_casts(None),
            report
        );

        assert_eq!(first, "ended");
        assert_eq!(outcome.stopped, 1);
        assert!(sys.sessions().is_empty());
    })
    .await;
}

/// Proves: "Stop all casts" closes the connection that carries a cast's
/// audio, so a client that did not hear of it, its other connection being
/// down at the time, still ends its cast. Every other connection stays open.
#[tokio::test]
async fn stop_all_casts_closes_the_connections_that_carry_audio() {
    within("stop all unheard", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let CastingClient {
            control, mut audio, ..
        } = CastingClient::cast(&sys, &["Kitchen"]).await;
        drop(control);
        let mut other = connect(&sys).await;

        assert_eq!(sys.services.stop_all_casts(None).await.stopped, 1);

        while next_message(&mut audio).await.is_some() {}
        let heartbeat = r#"{"type":"HEARTBEAT"}"#;
        other.send(Message::text(heartbeat)).await.unwrap();
        answer(&mut other, "HEARTBEAT_ACK").await;
    })
    .await;
}

/// Proves: a quit calls off a start that a speaker holds up. The attempt
/// under way runs out, no other follows, and no room plays.
#[tokio::test]
async fn a_quit_calls_off_a_start_that_is_held_up() {
    within("a quit during a start", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .soap_timeout(Duration::from_millis(300))
            .build()
            .await;
        let kitchen = sys.ip("Kitchen");
        let office = sys.ip("Office");
        sys.fake.fail(&kitchen, "SetAVTransportURI", Failure::Hang);
        let mut client = CastingClient::connect(&sys).await;
        let seq = sys.fake.next_seq();
        client.ask_for(&sys, &["Kitchen", "Office"]).await;
        sys.fake
            .wait_for_call(seq, |call| call.is(&kitchen, "SetAVTransportURI"))
            .await;

        sys.services.shutdown().await;

        assert_eq!(av_actions_since(&sys, &kitchen, seq), ["SetAVTransportURI"]);
        assert!(av_actions_since(&sys, &office, seq).is_empty());
        assert!(sys.sessions().is_empty());
    })
    .await;
}

/// Proves: "Stop all casts" while a room still waits to join leaves every
/// room as it was: that one is not told to join again and goes back to the
/// group it left, and the one that leads the cast stops.
#[tokio::test]
async fn stop_all_casts_puts_back_a_room_that_was_joining() {
    within("stop all during a join", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Patio", "Office"])
            .groups(&[&["Kitchen", "Patio"]])
            .build()
            .await;
        let before = sys.fake.grouping();
        // Refused, it is told again some seconds later.
        sys.fake.refuse_join("Patio", "Office");
        let patio = sys.ip("Patio");
        let mut client = CastingClient::connect(&sys).await;
        let seq = sys.fake.next_seq();
        client.ask_for(&sys, &["Office", "Patio"]).await;
        sys.fake
            .wait_for_call(seq, |call| call.sets_uri_starting_with(&patio, "x-rincon:"))
            .await;

        sys.services.stop_all_casts(None).await;

        assert_eq!(sys.fake.grouping(), before);
        assert!(sys.sessions().is_empty());
        // Once to join Office, once to go back to Kitchen.
        assert_eq!(joins_since(&sys, seq, &patio), 2);
        let mut speakers = sys.fake.speakers().iter();
        assert!(speakers.all(|s| s.transport_state() != TransportState::Playing));
    })
    .await;
}

/// Serves `sys` on one more port, where a client can have all of `browser`
/// captured. Returns that port.
async fn serve_capture_of(sys: &TestSystem, browser: &Arc<FakeApp>) -> u16 {
    let mut state = sys.app_state.clone();
    state.capture_factory = Some(Arc::clone(browser) as _);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(crate::api::serve(listener, create_router(state)));
    port
}

/// Asks for a browser-wide cast on `audio`, and does not wait.
async fn ask_for_capture(audio: &mut Socket) {
    let start = serde_json::json!({
        "type": "START_BROWSER_CAPTURE",
        "payload": { "browserName": "chrome.exe", "encoderConfig": { "codec": "pcm" } },
    });
    audio.send(Message::text(start.to_string())).await.unwrap();
}

/// Proves: "Stop all casts" ends a browser-wide cast whose capture is still
/// starting. The capture ends as soon as it has begun, the client is told
/// that the cast was stopped, and no room plays. One started afterwards does.
#[tokio::test]
async fn stop_all_casts_ends_a_browser_wide_cast_that_is_starting() {
    within("stop all before the capture", async {
        let sys = TestSystem::builder().speakers(["Kitchen"]).build().await;
        let kitchen = sys.ip("Kitchen");
        let desk = FakeDesk::new(&sys.fake, &["Chrome"]);
        let browser = desk.app("Chrome:1");
        let port = serve_capture_of(&sys, browser).await;
        let seq = sys.fake.next_seq();
        let mut stopped = connect_to(port).await;
        browser.hold_start.store(true, Ordering::SeqCst);
        ask_for_capture(&mut stopped).await;
        eventually(Duration::from_secs(5), "the capture's start", || {
            browser.started.load(Ordering::SeqCst) == 1
        })
        .await;

        sys.services.stop_all_casts(None).await;
        browser.hold_start.store(false, Ordering::SeqCst);

        let told = first_of(&mut stopped, &["ERROR", "HANDSHAKE_ACK"]).await;
        // As a client does that was given a stream.
        ask_for(&mut stopped, &sys, &["Kitchen"]).await;
        first_of(&mut stopped, &["PLAYBACK_ERROR", "PLAYBACK_RESULTS"]).await;
        assert_eq!(av_actions_since(&sys, &kitchen, seq), [""; 0]);
        assert_eq!(told["code"], "cast_stopped", "{told}");
        assert!(!browser.is_capturing());
        assert_eq!(sys.coordinator().stream_count(), 0);

        let mut next = connect_to(port).await;
        ask_for_capture(&mut next).await;
        answer(&mut next, "STREAM_READY").await;
        ask_for(&mut next, &sys, &["Kitchen"]).await;
        let results = answer(&mut next, "PLAYBACK_RESULTS").await;
        assert_eq!(results["results"][0]["success"], true, "{results}");
    })
    .await;
}
