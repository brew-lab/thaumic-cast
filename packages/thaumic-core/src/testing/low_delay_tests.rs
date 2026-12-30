//! The low-delay mode, end to end against the fake household: what a
//! speaker's playout is given, and when what an earlier cast measured of the
//! speaker is gone by.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::model::DriftMode;
use crate::sonos::Route;
use crate::stream::{pcm_segment_uri, AudioCodec, AudioFormat, ConnectionTap, StreamState};

use super::fake_sonos::Failure;
use super::harness::{fetch, within, TestSystem, TestSystemBuilder};

/// Milliseconds in a frame of the streams.
const FRAME_MS: u32 = 20;

/// Bytes in a second of the streams: 16-bit stereo at 48 kHz.
const BYTES_PER_SECOND: u32 = 192_000;

/// Two rooms with the low-delay mode on.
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

/// Proves: with the low-delay mode on, a speaker gets no head start from a
/// stream that holds plenty of audio, though smoothing and a head start are
/// both asked for.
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
            .create_stream(AudioCodec::Pcm, format, 200, FRAME_MS)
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
            sys.fake.hold_lan_groups_on("Kitchen");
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

        let chain = stream.playout.get(kitchen(&sys)).expect("a playout");
        chain.retire("test");
        let _fetched = fetch(&sys.stream_url(&stream.id), &sys.ip("Kitchen"), None).await;
        let second = playing(&sys, &stream, Some(&first)).await;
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

/// Proves: with nothing to hold a thin reserve against the speaker's clock,
/// none is made, while the playout is in the low-delay mode all the same.
#[tokio::test]
async fn a_speaker_is_left_whole_without_drift_correction() {
    for (drift, monitor) in [
        (DriftMode::Off, true),
        (DriftMode::Observe, true),
        (DriftMode::On, false),
    ] {
        within("low-delay start", async {
            let sys = household().build().await;
            learn(&sys, 300.0).await;
            {
                let mut config = sys.app_state.config.write();
                config.drift_compensation = drift;
                config.speaker_monitor = monitor;
            }
            assert_eq!(
                known_at_start(&sys).await,
                None,
                "{drift:?}, monitor {monitor}"
            );
        })
        .await;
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

/// Proves: only a low-delay cast's first segment is short, so that the speaker
/// soon moves on by itself and can be measured. Without the mode every segment
/// has the ordinary length, and so it has with it for a player on this
/// machine, which has only the first.
#[tokio::test]
async fn only_a_low_delay_cast_begins_with_a_short_segment() {
    for low_delay in [true, false] {
        within("a cast", async {
            let builder = TestSystem::builder().speakers(["Kitchen", "Office"]);
            let builder = builder.codec(AudioCodec::Pcm);
            let sys = if low_delay {
                builder.low_delay().build().await
            } else {
                builder.build().await
            };
            let stream = new_stream(&sys);
            start_both(&sys, &stream).await;
            let _tap = playing(&sys, &stream, None).await;

            // Each fetch is told the length of its segment first.
            let live = sys.stream_url(&stream.id);
            let mut seconds = Vec::new();
            for url in [0, 1].map(|segment| pcm_segment_uri(&live, segment)) {
                let mut body = fetch(&url, &sys.ip("Kitchen"), None).await;
                seconds.push(seconds_told(&mut body).await);
            }
            let ordinary = seconds[1];
            assert!(ordinary > 3_600, "{seconds:?}");
            let first = if low_delay { 40 } else { ordinary };
            assert_eq!(seconds[0], first, "low delay {low_delay}");
            let mut body = fetch(&live, "127.0.0.1", None).await;
            assert_eq!(seconds_told(&mut body).await, ordinary, "a player here");
        })
        .await;
    }
}
