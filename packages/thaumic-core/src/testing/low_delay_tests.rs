//! Low delay, end to end against the fake household: which casts get it, what
//! a speaker's playout is given, and when what an earlier cast measured of the
//! speaker is gone by.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::api::http::create_router;
use crate::api::serve;
use crate::capture::{AudioSource, CaptureError, CaptureSourceFactory};
use crate::model::DriftMode;
use crate::sonos::lan::queue::CloudQueues;
use crate::sonos::Route;
use crate::state::Config;
use crate::stream::{pcm_segment_uri, AudioCodec, AudioFormat, ConnectionTap, StreamState};

use super::fake_desk::{FakeApp, FakeDesk};
use super::fake_sonos::Failure;
use super::harness::{both_routes, fetch, within, TestSystem, TestSystemBuilder};

/// Milliseconds in a frame of the streams.
const FRAME_MS: u32 = 20;

/// Bytes in a second of the streams: 16-bit stereo at 48 kHz.
const BYTES_PER_SECOND: u32 = 192_000;

/// Two rooms whose casts ask for low delay.
fn household() -> TestSystemBuilder {
    TestSystem::builder()
        .speakers(["Kitchen", "Office"])
        .codec(AudioCodec::Pcm)
        .low_delay()
}

/// The same two rooms, grouped before any cast.
fn grouped() -> TestSystemBuilder {
    household().groups(&[&["Kitchen", "Office"]])
}

/// A PCM stream of `sys` that asks for 200 ms of smoothing.
fn new_stream(sys: &TestSystem) -> Arc<StreamState> {
    let id = sys.new_stream();
    sys.coordinator().get_stream(&id).expect("the stream")
}

/// Casts `stream` to both rooms.
async fn start_both(sys: &TestSystem, stream: &StreamState) {
    let results = sys
        .start_rooms(&stream.id, &["Kitchen", "Office"], None)
        .await;
    assert!(results.iter().all(|r| r.success), "{results:?}");
}

/// The Kitchen's address.
fn kitchen(sys: &TestSystem) -> IpAddr {
    sys.ip("Kitchen").parse().expect("a speaker address")
}

/// Plays `stream` until the Kitchen's playout has begun, one other than
/// `before`, and returns its tap.
async fn playing(
    sys: &TestSystem,
    stream: &StreamState,
    before: Option<&Arc<ConnectionTap>>,
) -> Arc<ConnectionTap> {
    loop {
        stream.push_frame(stream.audio_format.silence_frame(FRAME_MS));
        if let Some(tap) = stream.timing.current_tap_for(kitchen(sys)) {
            if !before.is_some_and(|before| Arc::ptr_eq(before, &tap)) {
                return tap;
            }
        }
        tokio::time::sleep(Duration::from_millis(u64::from(FRAME_MS))).await;
    }
}

/// Has the Kitchen, whose playout is `before`, fetch `stream` anew, and returns
/// the tap of the playout that begins.
async fn played_again(
    sys: &TestSystem,
    stream: &StreamState,
    before: &Arc<ConnectionTap>,
) -> Arc<ConnectionTap> {
    let chain = stream.playout.get(kitchen(sys)).expect("a playout");
    chain.retire("test");
    let _fetched = fetch(&sys.stream_url(&stream.id), &sys.ip("Kitchen"), None).await;
    playing(sys, stream, Some(before)).await
}

/// Casts to both rooms twice, and each time has the Kitchen, of which nothing
/// is known, measured to hold `held_ms`: that is known from then on, if what
/// the casts began with was certain.
async fn learn(sys: &TestSystem, held_ms: f64) {
    for _ in 0..2 {
        let stream = new_stream(sys);
        start_both(sys, &stream).await;
        let tap = playing(sys, &stream, None).await;
        let low_delay = tap.low_delay().expect("a low-delay playout");
        assert_eq!(low_delay.holds_ms(), None);
        low_delay.measured(held_ms);
        sys.coordinator().remove_stream_async(&stream.id).await;
    }
}

/// What is known of the Kitchen in a cast to both rooms, as it starts.
async fn known_at_start(sys: &TestSystem) -> Option<f64> {
    known_at_start_of(sys, new_stream(sys)).await
}

/// What is known of the Kitchen as a cast of `stream` to both rooms starts.
async fn known_at_start_of(sys: &TestSystem, stream: Arc<StreamState>) -> Option<f64> {
    start_both(sys, &stream).await;
    let tap = playing(sys, &stream, None).await;
    tap.low_delay().expect("a low-delay playout").holds_ms()
}

/// Proves: in a low-delay cast, a speaker gets no head start from a stream that
/// holds plenty of audio, though smoothing and a head start are both asked for.
#[tokio::test]
async fn low_delay_serves_no_head_start() {
    within("low-delay start", async {
        let sys = household().build().await;
        assert_eq!(sys.app_state.config.read().pcm_connect_burst_ms, 500);
        let stream = new_stream(&sys);
        for _ in 0..200 {
            stream.push_frame(stream.audio_format.silence_frame(FRAME_MS));
        }

        start_both(&sys, &stream).await;
        let tap = playing(&sys, &stream, None).await;
        let head_start = tap.head_start().expect("recorded");
        assert_eq!((head_start.sent_ms, head_start.configured_ms), (0, 0));
        let delivered = tap.delivered_ms().expect("a PCM playout");
        assert!(delivered < 200, "{delivered} ms sent at once");
    })
    .await;
}

/// Proves: what a cast measured of a speaker is gone by when it starts in the
/// same way again, on either route, by itself or leading its group.
#[tokio::test]
async fn a_speaker_that_starts_as_before_is_known() {
    for route in [Route::Upnp, Route::Lan] {
        for builder in [household(), grouped()] {
            within("three casts", async {
                let sys = builder.route(route).build().await;
                learn(&sys, 300.0).await;
                assert_eq!(known_at_start(&sys).await, Some(300.0), "{route:?}");
            })
            .await;
        }
    }
}

/// Proves: a speaker that starts with other rooms in its group than before, or
/// without them, is taken for unknown. One that holds less by itself than with
/// others would be left with nothing to play.
#[tokio::test]
async fn a_speaker_that_starts_in_another_way_is_not_known() {
    for regrouped in [true, false] {
        within("three casts", async {
            let sys = if regrouped { grouped() } else { household() }
                .build()
                .await;
            learn(&sys, 510.0).await;
            if regrouped {
                sys.fake.make_standalone_externally("Office");
            } else {
                sys.fake.group("Kitchen", &["Office"]);
            }
            assert_eq!(known_at_start(&sys).await, None, "{regrouped}");
        })
        .await;
    }
}

/// Proves: a cast at another sample rate is another start. The speaker waits
/// for a number of bytes, which are fewer milliseconds of a higher rate.
#[tokio::test]
async fn a_start_at_another_sample_rate_is_not_known() {
    within("three casts", async {
        let sys = household().build().await;
        learn(&sys, 300.0).await;
        let format = AudioFormat::new(44_100, 2, 16);
        let id = sys
            .coordinator()
            .create_stream(AudioCodec::Pcm, format, 200, FRAME_MS, true)
            .expect("create stream");
        let stream = sys.coordinator().get_stream(&id).expect("the stream");
        assert_eq!(known_at_start_of(&sys, stream).await, None);
    })
    .await;
}

/// Proves: when the other speakers still list the Office where it was before
/// it moved, nothing is gone by, and what is measured then is not remembered:
/// how the Kitchen starts is not certain.
#[tokio::test]
async fn a_start_the_rooms_disagree_on_is_not_known() {
    for route in [Route::Upnp, Route::Lan] {
        within("a start after a move", async {
            let sys = grouped().route(route).build().await;
            learn(&sys, 510.0).await;
            sys.fake.hold_grouping_on("Kitchen");
            sys.fake.make_standalone_externally("Office");
            learn(&sys, 300.0).await;
            assert_eq!(known_at_start(&sys).await, None, "{route:?}");
        })
        .await;
    }
}

/// Proves: nor is anything gone by when a room does not say where it is, and
/// one that says nothing at all hardly holds up the start.
#[tokio::test]
async fn a_start_with_a_room_that_does_not_answer_is_not_known() {
    for failure in [Failure::Fault(501), Failure::Hang] {
        within("a start with no answer", async {
            let sys = grouped().build().await;
            learn(&sys, 510.0).await;
            sys.fake
                .fail(&sys.ip("Office"), "GetZoneGroupState", failure);
            let asked_at = Instant::now();
            assert_eq!(known_at_start(&sys).await, None);
            // A read of the groups may take 3 s.
            assert!(asked_at.elapsed() < Duration::from_secs(2), "{failure:?}");
        })
        .await;
    }
}

/// Proves: only the playout the start began goes by what is known; one after
/// it may find the speaker holding something else.
#[tokio::test]
async fn only_the_first_playout_goes_by_what_is_known() {
    within("a second playout", async {
        let sys = household().build().await;
        learn(&sys, 300.0).await;
        let stream = new_stream(&sys);
        start_both(&sys, &stream).await;
        let first = playing(&sys, &stream, None).await;
        assert_eq!(first.low_delay().unwrap().holds_ms(), Some(300.0));

        let second = played_again(&sys, &stream, &first).await;
        assert_eq!(second.low_delay().unwrap().holds_ms(), None);
    })
    .await;
}

/// Proves: a failed start leaves nothing behind that a later playout of that
/// speaker would go by.
#[tokio::test]
async fn a_failed_start_leaves_nothing_behind() {
    within("a failed start", async {
        let sys = household().build().await;
        learn(&sys, 300.0).await;
        let stream = new_stream(&sys);
        sys.fake
            .fail(&sys.ip("Kitchen"), "Play", Failure::Fault(701));
        let results = sys
            .start_rooms(&stream.id, &["Kitchen", "Office"], None)
            .await;
        assert!(results.iter().all(|r| !r.success), "{results:?}");
        let start = sys
            .coordinator()
            .take_low_delay_start(&stream.id, &sys.ip("Kitchen"));
        assert_eq!(start.holds_ms(), None);
    })
    .await;
}

/// Proves: low delay goes by the settings as a speaker connects. Without drift
/// correction in force nothing holds a thin reserve against the speaker's
/// clock, so it is played as usual, also in a cast that has low delay. One that
/// connects once correction is back is not taken for known: that was its start.
#[tokio::test]
async fn a_speaker_that_connects_without_drift_correction_is_played_as_usual() {
    let on = (DriftMode::On, true);
    // What is known of the speaker if it gets low delay, and its head start.
    let as_usual = (None, 500);
    for off in [
        (DriftMode::Off, true),
        (DriftMode::Observe, true),
        (DriftMode::On, false),
    ] {
        for playouts in [
            [(on, (Some(Some(300.0)), 0)), (off, as_usual)],
            [(off, as_usual), (on, (Some(None), 0))],
        ] {
            within("two playouts", async {
                let sys = household().build().await;
                learn(&sys, 300.0).await;
                let stream = new_stream(&sys);
                let mut before = None;
                for ((drift, monitor), expected) in playouts {
                    {
                        let mut config = sys.app_state.config.write();
                        config.drift_compensation = drift;
                        config.speaker_monitor = monitor;
                    }
                    let tap = if let Some(before) = &before {
                        played_again(&sys, &stream, before).await
                    } else {
                        start_both(&sys, &stream).await;
                        playing(&sys, &stream, None).await
                    };
                    let known = tap.low_delay().map(|low_delay| low_delay.holds_ms());
                    let head_start = tap.head_start().expect("recorded").configured_ms;
                    assert_eq!((known, head_start), expected, "{drift:?}, {monitor}");
                    before = Some(tap);
                }
            })
            .await;
        }
    }
}

/// Proves: the settings view can tell that a speaker which plays still has the
/// settings it connected with, for each setting its cast uses, until the
/// setting is put back or the speaker connects anew.
#[tokio::test]
async fn a_speaker_that_plays_keeps_the_settings_it_connected_with() {
    /// The setting, its change, and whether that waits in a cast with low
    /// delay.
    type Change = (&'static str, fn(&mut Config), bool);
    let changes: [Change; 3] = [
        ("monitoring", |c| c.speaker_monitor = false, true),
        ("drift", |c| c.drift_compensation = DriftMode::Off, true),
        ("head start", |c| c.pcm_connect_burst_ms = 1000, false),
    ];
    for low_delay in [true, false] {
        for (change, make, with_low_delay) in changes {
            let waits = with_low_delay || !low_delay;
            within("a changed setting", async {
                let rooms = TestSystem::builder()
                    .speakers(["Kitchen", "Office"])
                    .codec(AudioCodec::Pcm);
                let rooms = if low_delay { rooms.low_delay() } else { rooms };
                let sys = rooms.build().await;
                let config = &sys.app_state.config;
                let asks = || sys.coordinator().speaker_settings_wait(&config.read());
                assert!(!asks(), "nothing plays");
                let stream = new_stream(&sys);
                start_both(&sys, &stream).await;
                let tap = playing(&sys, &stream, None).await;
                assert!(!asks(), "as it connected");

                let before = config.read().clone();
                make(&mut config.write());
                assert_eq!(asks(), waits, "{change}, low delay {low_delay}");
                *config.write() = before;
                assert!(!asks(), "{change}, put back");

                make(&mut config.write());
                let _again = played_again(&sys, &stream, &tap).await;
                assert!(!asks(), "{change}, connected anew");
            })
            .await;
        }
    }
}

/// Proves: a speaker that asks for what follows the audio it holds, as it
/// does when resumed from the Sonos app, is sent all of it, though it is known
/// what it starts with.
#[tokio::test]
async fn nothing_is_left_out_mid_audio() {
    for (from_byte, known) in [(None, Some(300.0)), (Some(192_000), None)] {
        within("the first fetch of a cast", async {
            let sys = household().build().await;
            learn(&sys, 300.0).await;
            // Its own fetch never arrives, so the one below is the first.
            sys.fake.firewall("Kitchen", Duration::from_secs(60));
            let stream = new_stream(&sys);
            start_both(&sys, &stream).await;

            let (url, kitchen) = (sys.stream_url(&stream.id), sys.ip("Kitchen"));
            let (_body, tap) = tokio::join!(
                fetch(&url, &kitchen, from_byte),
                playing(&sys, &stream, None)
            );
            let holds_ms = tap.low_delay().expect("a low-delay playout").holds_ms();
            assert_eq!(holds_ms, known, "from byte {from_byte:?}");
        })
        .await;
    }
}

/// How long the segment is that `body` begins, by its header, in seconds.
async fn seconds_told(body: &mut reqwest::Response) -> u32 {
    let header = body.chunk().await.expect("a body").expect("a header");
    let bytes = u32::from_le_bytes(header[40..44].try_into().unwrap());
    bytes / BYTES_PER_SECOND
}

/// How many queues `room` was told to load on port 1443, and how long the
/// first two segments of the last one are by that queue, in seconds.
fn queues_loaded(sys: &TestSystem, room: &str) -> (usize, [u32; 2]) {
    let mut loads = sys.fake.lan_calls();
    loads.retain(|call| call.speaker_ip == sys.ip(room) && call.command == "loadCloudQueue");
    let last = loads.last().expect("a queue");
    let queue = last.body["queueVersion"].as_str().expect("its id");
    let seconds = [0, 1].map(|segment| {
        let item_id = CloudQueues::item_id(queue, segment);
        let (item, _) = sys.services.cloud_queues.item(&item_id).expect("an item");
        (item.duration_ms.expect("a length") / 1000) as u32
    });
    (loads.len(), seconds)
}

both_routes! {
/// Proves: a cast that asks for low delay has it, and one beside it that does
/// not is played as usual. Only the first one's first segment is short, so that
/// the speaker soon moves on by itself and can be measured, and not for a player
/// on this machine, which has only the first. On port 1443 each speaker is told
/// the lengths of the segments it is served, also when the cast is started on it
/// again.
async fn only_a_cast_that_asks_has_low_delay(route) {
    within("two casts", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .codec(AudioCodec::Pcm)
            .route(route)
            .build()
            .await;
        let casts = [("Kitchen", true), ("Office", false)].map(|(room, asks)| {
            let format = AudioFormat::default();
            let id = sys
                .coordinator()
                .create_stream(AudioCodec::Pcm, format, 200, FRAME_MS, asks)
                .expect("create stream");
            let stream = sys.coordinator().get_stream(&id).expect("the stream");
            for _ in 0..100 {
                stream.push_frame(format.silence_frame(FRAME_MS));
            }
            (room, asks, stream)
        });
        for (room, _, stream) in &casts {
            let results = sys.start(&stream.id, &[*room], false).await;
            assert!(results[0].success, "{results:?}");
        }
        for starts in 1..=2 {
            if starts == 2 {
                // As when the household moves to port 1443: every cast is
                // started on its speaker again.
                sys.coordinator().rehome_casts().await;
            }
            for (room, asks, stream) in &casts {
                assert_eq!(stream.low_delay, *asks);
                let live = sys.stream_url(&stream.id);
                let mut served = [0; 2];
                for (segment, seconds) in (0..).zip(&mut served) {
                    let url = pcm_segment_uri(&live, segment);
                    let mut body = fetch(&url, &sys.ip(room), None).await;
                    *seconds = seconds_told(&mut body).await;
                }
                assert!(served[1] > 3_600, "{served:?}");
                let first = if *asks { 40 } else { served[1] };
                assert_eq!(served[0], first, "{room}, start {starts}");
                let mut body = fetch(&live, "127.0.0.1", None).await;
                assert_eq!(seconds_told(&mut body).await, served[1], "a player here");
                if route == Route::Lan {
                    assert_eq!(queues_loaded(&sys, room), (starts, served), "{room}");
                }
            }
        }
    })
    .await;
}
}

/// Sends `message` as a client on this machine would, to the companion on
/// `port`, and returns the stream made for it with the connection that keeps
/// it.
async fn client_cast(
    sys: &TestSystem,
    port: u16,
    message: Value,
) -> (Arc<StreamState>, impl Sized) {
    let url = format!("ws://127.0.0.1:{port}/ws");
    let (mut ws, _) = tokio_tungstenite::connect_async(url)
        .await
        .expect("a connection");
    ws.send(Message::text(message.to_string()))
        .await
        .expect("sent");
    loop {
        let answer = ws.next().await.expect("an answer").expect("a message");
        let answer: Value = serde_json::from_str(&answer.to_string()).unwrap_or_default();
        if answer["type"] == "HANDSHAKE_ACK" {
            let id = answer["payload"]["streamId"].as_str().expect("a stream id");
            let stream = sys.coordinator().get_stream(id).expect("the stream");
            return (stream, ws);
        }
    }
}

/// Proves: a client's cast that asks for low delay gets it only while clock
/// drift correction is in force. Otherwise it is played as one that does not
/// ask: with its smoothing and the head start.
#[tokio::test]
async fn a_client_gets_low_delay_only_with_drift_correction_in_force() {
    for (drift, asks, given) in [
        (DriftMode::On, true, true),
        (DriftMode::On, false, false),
        (DriftMode::Off, true, false),
    ] {
        within("a client's cast", async {
            let sys = TestSystem::builder().codec(AudioCodec::Pcm).build().await;
            sys.app_state.config.write().drift_compensation = drift;
            let mut encoder = json!({ "codec": "pcm", "jitterBufferMs": 200 });
            if asks {
                encoder["lowDelay"] = true.into();
            }
            let message = json!({ "type": "HANDSHAKE", "payload": { "encoderConfig": encoder } });
            let port = sys.services.network.get_port();
            let (stream, _connection) = client_cast(&sys, port, message).await;
            let case = format!("{drift:?}, asks {asks}");
            assert_eq!(stream.low_delay, given, "{case}");

            let results = sys.start(&stream.id, &["Kitchen"], false).await;
            assert!(results[0].success, "{results:?}");
            let tap = playing(&sys, &stream, None).await;
            let head_start = tap.head_start().expect("recorded");
            let expected = if given { 0 } else { 500 };
            assert_eq!(head_start.configured_ms, expected, "{case}");
        })
        .await;
    }
}

/// A browser on this machine whose sound is that of an app.
struct Browser(Arc<FakeApp>);

impl CaptureSourceFactory for Browser {
    fn available(&self) -> bool {
        true
    }

    fn create_source(&self, _browser: &'static str) -> Result<Arc<dyn AudioSource>, CaptureError> {
        Ok(Arc::clone(&self.0) as _)
    }
}

/// Proves: a cast of the whole browser that asks for low delay gets it as a
/// tab's does. It goes by the audio captured, which is in stereo here, not by
/// what the client declares.
#[tokio::test]
async fn a_browser_wide_cast_can_ask_for_low_delay() {
    within("browser-wide casts", async {
        let sys = TestSystem::builder().build().await;
        let desk = FakeDesk::new(&sys.fake, &["Browser"]);
        let mut state = sys.app_state.clone();
        state.capture_factory = Some(Arc::new(Browser(Arc::clone(desk.app("Browser:1")))));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let server = tokio::spawn(serve(listener, create_router(state)));

        for (drift, asks, given) in [
            (DriftMode::On, true, true),
            (DriftMode::On, false, false),
            (DriftMode::Off, true, false),
        ] {
            sys.app_state.config.write().drift_compensation = drift;
            let message = json!({ "type": "START_BROWSER_CAPTURE", "payload": {
                "browserName": "chrome.exe",
                "encoderConfig": { "codec": "pcm", "channels": 1, "lowDelay": asks },
            } });
            let (stream, _connection) = client_cast(&sys, port, message).await;
            assert_eq!(stream.low_delay, given, "{drift:?}, asks {asks}");
        }
        server.abort();
    })
    .await;
}
