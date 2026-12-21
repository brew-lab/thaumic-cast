//! The audio a room gets when it takes over a cast's group from the room
//! that led it, end to end: Sonos hands it the stream while core still has
//! it following, and it asks for the stream from the byte after the audio it
//! holds. It must hear the cast go on from there, not from a point nearer
//! the live edge, which would leave it short of audio for good.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use tokio::task::JoinHandle;

use crate::services::GroupRole;
use crate::stream::{AudioCodec, StreamState};

use super::harness::{within, TestSystem};

/// Bytes of WAV header before a segment's audio.
const WAV_HEADER: usize = 44;
/// Milliseconds in each frame pushed.
const FRAME_MS: u32 = 20;
/// Bytes in a second of 48 kHz 16-bit stereo.
const SECOND: usize = 192_000;
/// Bytes in one frame.
const FRAME: usize = SECOND * FRAME_MS as usize / 1000;

/// A frame whose every sample is `n`'s tag, so audio can be told apart by
/// when it was captured. Silence is 0 and never a tag.
fn tagged(n: i16) -> Bytes {
    Bytes::from((n + 1).to_le_bytes().repeat(FRAME / 2))
}

/// Fills the ring of `stream` at once, then pushes a frame each frame's
/// time on the tokio clock until the task is aborted. While `hold` is set
/// no frame is pushed, so the ring stands still.
fn feed(stream: Arc<StreamState>, hold: Arc<AtomicBool>) -> JoinHandle<()> {
    let filled = 150;
    for n in 0..filled {
        stream.push_frame(tagged(n));
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(u64::from(FRAME_MS)));
        let mut n = filled;
        while n < i16::MAX {
            tick.tick().await;
            if !hold.load(Ordering::Acquire) {
                stream.push_frame(tagged(n));
                n += 1;
            }
        }
    })
}

/// Fetches `url` as the speaker at `ip` does, from `data_byte` of the audio
/// on when one is given, and returns the open response.
async fn fetch(url: &str, ip: &str, data_byte: Option<usize>) -> reqwest::Response {
    let mut request = reqwest::Client::builder()
        .local_address(ip.parse::<IpAddr>().expect("a speaker address"))
        .build()
        .expect("client")
        .get(url);
    if let Some(byte) = data_byte {
        let range = format!("bytes={}-", byte + WAV_HEADER);
        request = request.header(reqwest::header::RANGE, range);
    }
    let response = request.send().await.expect("fetch");
    let expected = if data_byte.is_some() { 206 } else { 200 };
    assert_eq!(response.status().as_u16(), expected);
    response
}

/// Reads at least `n` more bytes of `response` onto `into`.
async fn read(response: &mut reqwest::Response, into: &mut Vec<u8>, n: usize) {
    let target = into.len() + n;
    while into.len() < target {
        let chunk = response.chunk().await.expect("chunk").expect("more audio");
        into.extend_from_slice(&chunk);
    }
}

/// The tag of the sample at byte `at` of `audio`.
fn tag(audio: &[u8], at: usize) -> i32 {
    i32::from(i16::from_le_bytes([audio[at], audio[at + 1]]))
}

/// Proves: a room that still follows the leader in its session, asking for
/// the stream from 0.8 s behind what the leader has been sent, gets the
/// audio the leader got at those very bytes.
///
/// The ring is held still from working out the byte to ask for until the
/// room's fetch is answered. Without that, the cast went on while a busy
/// machine built the client and made the fetch, so the room asked from
/// further behind than the ring holds and was sent later audio (#365).
/// The paused clock keeps the rest of the cast from running ahead of the
/// test too; note that it leaves tokio time apart from `Instant::now()`,
/// which the link-window and epoch timings still use.
#[tokio::test(start_paused = true)]
async fn a_room_taking_over_gets_the_audio_at_the_byte_it_asks_for() {
    within("handover audio", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .codec(AudioCodec::Pcm)
            .build()
            .await;
        let stream = sys.new_stream();
        let hold = Arc::new(AtomicBool::new(false));
        let the_stream = sys.coordinator().get_stream(&stream).expect("the stream");
        let feeder = feed(the_stream, Arc::clone(&hold));
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        let ip_with = |role: GroupRole| {
            sys.sessions()
                .into_iter()
                .find(|s| s.stream_id == stream && s.role == role)
                .expect("a room with the role")
                .speaker_ip
        };
        let (leader, follower) = (ip_with(GroupRole::Coordinator), ip_with(GroupRole::Slave));
        let url = sys.speaker_uri(&stream);
        let url = url.replace("x-rincon-mp3radio://", "http://");

        // The leader, 40 s into the cast, on a connection read here.
        let base = 40 * SECOND;
        let mut leading = fetch(&url, &leader, Some(base)).await;
        let mut heard = Vec::new();
        read(&mut leading, &mut heard, 2 * SECOND).await;

        // As Sonos does it: a plain fetch, dropped at once, then the rest of
        // the audio after what the room holds. 0.8 s is neither the head
        // start (0.5 s) nor what is sent when it cannot be measured (1.5 s).
        let mut plain = fetch(&url, &follower, None).await;
        read(&mut plain, &mut Vec::new(), SECOND / 10).await;
        drop(plain);
        read(&mut leading, &mut heard, SECOND / 4).await;
        hold.store(true, Ordering::Release);
        let behind = heard.len() / 4 * 4 - SECOND * 8 / 10;
        let mut taking_over = fetch(&url, &follower, Some(base + behind)).await;
        hold.store(false, Ordering::Release);
        let mut caught_up = Vec::new();
        read(&mut taking_over, &mut caught_up, SECOND / 2).await;

        // The middle of each frame: drift correction's filter blurs the edges,
        // and begins with a few samples of silence.
        for at in (FRAME / 2..SECOND / 2).step_by(FRAME) {
            let (expected, got) = (tag(&heard, behind + at), tag(&caught_up, at));
            assert!(
                (expected - got).abs() <= 3,
                "{} ms in: the leader got frame {expected}, the room taking over {got}",
                at * 1000 / SECOND
            );
        }
        feeder.abort();
    })
    .await;
}

/// Proves: a room taking over the stream has the grouping read again, so
/// core learns which room leads now even if no event says so.
#[tokio::test]
async fn a_room_taking_over_has_the_grouping_read_again() {
    within("handover refresh", async {
        let sys = TestSystem::builder()
            .speakers(["Kitchen", "Office"])
            .codec(AudioCodec::Pcm)
            .build()
            .await;
        let stream = sys.new_stream();
        let the_stream = sys.coordinator().get_stream(&stream).expect("the stream");
        let feeder = feed(the_stream, Arc::new(AtomicBool::new(false)));
        let results = sys.start_rooms(&stream, &["Kitchen", "Office"], None).await;
        assert!(results.iter().all(|r| r.success), "{results:?}");
        // The start asks for one of its own.
        let monitor = sys.services.discovery_service.topology_monitor();
        monitor.refresh_asked().await;
        let follower = sys
            .sessions()
            .into_iter()
            .find(|s| s.stream_id == stream && s.role == GroupRole::Slave)
            .expect("a room that follows")
            .speaker_ip;

        let url = sys.speaker_uri(&stream);
        let url = url.replace("x-rincon-mp3radio://", "http://");
        let _taking_over = fetch(&url, &follower, Some(40 * SECOND)).await;

        monitor.refresh_asked().await;
        feeder.abort();
    })
    .await;
}
