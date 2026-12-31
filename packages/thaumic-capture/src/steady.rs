//! Exact packets for core, from systems that promise none.
//!
//! Core plays one packet per 10 ms, so a packet of any other size plays too
//! fast or too slow. WASAPI delivers that size and goes on while an app is
//! paused. What it leaves out all the same, `packet_times` tells. Elsewhere
//! blocks come in any size, and may stop with the sound.

use std::sync::Arc;
use std::time::{Duration, Instant};

use thaumic_core::capture::{AudioSink, BufferFlags};
use thaumic_core::protocol_constants::DEFAULT_JITTER_BUFFER_MS;
use thaumic_core::services::stream_coordinator::CAPTURE_PACKET_DURATION_MS;
use thaumic_core::stream::crossfade_samples;

/// The sample rate that [`Steady`] takes and gives.
pub(crate) const SAMPLE_RATE: u32 = 48_000;
/// The channels that [`Steady`] takes and gives, interleaved.
pub(crate) const CHANNELS: u16 = 2;

/// The frames of one packet: 10 ms, as core plays them.
pub(crate) const PACKET_FRAMES: usize = (SAMPLE_RATE * CAPTURE_PACKET_DURATION_MS / 1000) as usize;
const PACKET_SAMPLES: usize = PACKET_FRAMES * CHANNELS as usize;

/// The most silence pushed for one gap. Core holds this much and has played
/// silence of its own for the rest, so more would only make the cast later. With
/// low delay it holds nothing, and leaves out what comes too late.
pub(crate) const MAX_FILL: Duration = Duration::from_millis(DEFAULT_JITTER_BUFFER_MS);

/// The longest that silence is held back for the block that may come next: half
/// of the 200 ms that core holds, or with low delay the speaker nearly as much,
/// so that neither runs dry. A longer block is a device catching up, and says
/// nothing about the next.
const MAX_HOLD: Duration = Duration::from_millis(DEFAULT_JITTER_BUFFER_MS / 2);

/// How long the longest block is remembered: this second of audio and the one
/// before. At least ten of the longest blocks fit in one, so the usual length is
/// always among them, and a device that caught up once is soon forgotten.
const SECOND: Duration = Duration::from_secs(1);

/// How far a device's count may run ahead of the clock and still be a loss:
/// 100 ms, for blocks that came late. More is a new count.
const AHEAD_OF_CLOCK: Duration = Duration::from_millis(100);

/// The frames over which a cut is softened: 2 ms, as in core.
const FADE_FRAMES: usize = crossfade_samples(SAMPLE_RATE);

/// Turns blocks of any size into packets of 10 ms, and time without any into
/// silent ones.
///
/// Time is told by the audio while it comes, and by the computer's clock only
/// while it does not. The two run apart by some ms an hour, so the clock
/// counts from the last block and never from the start.
pub(crate) struct Steady {
    sink: Arc<dyn AudioSink>,
    /// The packet being filled. Never whole between calls.
    packet: Vec<f32>,
    /// Whether any of `packet` is audio.
    has_audio: bool,
    /// The last frame put into a packet, which silence fades out from.
    last: [f32; CHANNELS as usize],
    /// Frames lost before `packet`, to be told with it.
    lost: u32,
    /// The moment up to which audio and silence have been taken.
    through: Instant,
    /// The longest block of this second of audio and of the one before it, each
    /// up to [`MAX_HOLD`]. One long block must not hold back the silence of every
    /// later pause, nor a short one before a pause hide how long the rest are.
    longest: [Duration; 2],
    /// The audio taken in this second. Pauses do not count, or one short block
    /// could be all that a second knows of.
    taken: Duration,
    /// Whether silence was the last thing taken.
    idle: bool,
    /// The device position the next block should have, where that is known.
    expected: Option<u64>,
}

impl Steady {
    /// Starts at `now`, with nothing pushed yet.
    pub(crate) fn new(sink: Arc<dyn AudioSink>, now: Instant) -> Self {
        Self {
            sink,
            packet: Vec::with_capacity(PACKET_SAMPLES),
            has_audio: false,
            last: [0.0; CHANNELS as usize],
            lost: 0,
            through: now,
            longest: [Duration::ZERO; 2],
            taken: Duration::ZERO,
            idle: false,
            expected: None,
        }
    }

    /// Takes a block of any size that came at `now`. What came at one time must
    /// be one block, as its length says when it began. `position` is that of
    /// its first frame by the device's count, where there is one: what is
    /// missing since the block before is told to the sink as lost. A count that
    /// jumps by more than the time that has passed has begun anew.
    pub(crate) fn audio(&mut self, data: &[f32], position: Option<u64>, now: Instant) {
        let frames = data.len() / usize::from(CHANNELS);
        if frames == 0 {
            // It marks no time, so a pause goes on through it.
            return;
        }
        if let (Some(expected), Some(position)) = (self.expected, position) {
            let most = now.saturating_duration_since(self.through) + AHEAD_OF_CLOCK;
            if position.saturating_sub(expected) > frames_in(most) as u64 {
                log::debug!("The device counts anew, from {position}");
                self.idle(now);
            }
        }
        let length = time_of(frames);
        if self.taken >= SECOND {
            self.longest = [Duration::ZERO, self.longest[0]];
            self.taken = Duration::ZERO;
        }
        self.taken += length;
        self.longest[0] = self.longest[0].max(length.min(MAX_HOLD));
        let mut cut = false;
        if self.idle {
            // The last bit of the gap, up to where this block began.
            self.fill_until(now.checked_sub(length));
            self.idle = false;
            // Unless the gap was too short for any silence.
            cut = self.last == [0.0; CHANNELS as usize];
        }
        if let (Some(expected), Some(position)) = (self.expected, position) {
            cut |= self.lose(position.saturating_sub(expected));
        }
        self.expected = position.map(|position| position + frames as u64);
        self.through = now;

        // The frames that rise from nothing after a cut, and how far they are.
        let mut risen = if cut { 0 } else { FADE_FRAMES };
        let mut rest = data;
        while !rest.is_empty() {
            let (taken, left) = rest.split_at(rest.len().min(PACKET_SAMPLES - self.packet.len()));
            let from = self.packet.len();
            self.packet.extend_from_slice(taken);
            for frame in self.packet[from..].chunks_exact_mut(usize::from(CHANNELS)) {
                if risen == FADE_FRAMES {
                    break;
                }
                for sample in frame {
                    *sample *= risen as f32 / FADE_FRAMES as f32;
                }
                risen += 1;
            }
            self.has_audio = true;
            self.last = *self.packet.last_chunk().expect("a frame was just taken");
            self.push_if_whole();
            rest = left;
        }
    }

    /// Nothing marks time now: pushes silence, up to where a block would have
    /// begun that comes right after `now`. [`Self::audio`] fills the rest.
    /// Without that, each pause would make the cast later.
    ///
    /// Call it at least every 100 ms while that lasts, and once after the
    /// device was opened anew. The next block's position is then a new start,
    /// so that time filled here is not told as lost too.
    pub(crate) fn idle(&mut self, now: Instant) {
        self.idle = true;
        self.expected = None;
        let [this, before] = self.longest;
        self.fill_until(now.checked_sub(this.max(before)));
    }

    /// `None` is a time before the clock's own start, so nothing is missing.
    fn fill_until(&mut self, until: Option<Instant>) {
        let Some(until) = until else { return };
        let gap = until.saturating_duration_since(self.through);
        let frames = frames_in(gap.min(MAX_FILL));
        self.silence(frames);
        // Not to `until`: the part of a frame that is left counts next time.
        self.through = if gap > MAX_FILL {
            until
        } else {
            self.through + time_of(frames)
        };
    }

    /// Core puts what is lost before a packet, never inside one, so a packet
    /// that was begun is filled up first. Returns whether that was all of it:
    /// core then knows of no loss, and does not soften the resume.
    fn lose(&mut self, frames: u64) -> bool {
        let room = match self.packet.len() {
            0 => 0,
            samples => (PACKET_SAMPLES - samples) / usize::from(CHANNELS),
        };
        let filled = frames.min(room as u64);
        self.silence(filled as usize);
        let lost = u32::try_from(frames - filled).unwrap_or(u32::MAX);
        self.lost = self.lost.saturating_add(lost);
        filled > 0 && lost == 0
    }

    /// Fades out from the last frame, and goes on in silence.
    fn silence(&mut self, frames: usize) {
        let mut samples = frames * usize::from(CHANNELS);
        if self.last != [0.0; CHANNELS as usize] && frames > 0 {
            let fade = FADE_FRAMES.min(frames);
            for left_over in (0..fade).rev() {
                let part = left_over as f32 / fade as f32;
                self.packet.extend(self.last.map(|sample| sample * part));
                // Core plays a packet told as silent without looking at it.
                self.has_audio = true;
                self.push_if_whole();
            }
            self.last = [0.0; CHANNELS as usize];
            samples -= fade * usize::from(CHANNELS);
        }
        while samples > 0 {
            let taken = samples.min(PACKET_SAMPLES - self.packet.len());
            self.packet.resize(self.packet.len() + taken, 0.0);
            self.push_if_whole();
            samples -= taken;
        }
    }

    fn push_if_whole(&mut self) {
        if self.packet.len() < PACKET_SAMPLES {
            return;
        }
        let flags = BufferFlags {
            discontinuity: self.lost > 0,
            silent: !self.has_audio,
            lost_frames: self.lost,
        };
        self.sink
            .push_audio(&self.packet, PACKET_FRAMES as u32, CHANNELS, flags);
        self.packet.clear();
        self.has_audio = false;
        self.lost = 0;
    }
}

/// The whole frames in `time`.
fn frames_in(time: Duration) -> usize {
    (time.as_nanos() * u128::from(SAMPLE_RATE) / 1_000_000_000) as usize
}

/// How long `frames` last.
fn time_of(frames: usize) -> Duration {
    Duration::from_nanos(frames as u64 * 1_000_000_000 / u64::from(SAMPLE_RATE))
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::{Mutex, OnceLock};

    use thaumic_core::capture::{AudioSource, CaptureError, CaptureHandle};
    use thaumic_core::{bootstrap_services_with_network, AudioFormat, Config, NetworkContext};
    use tokio_util::sync::CancellationToken;

    use super::*;

    const MS: Duration = Duration::from_millis(1);

    struct Pushed {
        left: Vec<f32>,
        silent: bool,
        lost: u32,
    }

    /// Keeps what it is given, and accepts whole packets only.
    #[derive(Default)]
    struct Sink(Mutex<Vec<Pushed>>);

    impl AudioSink for Sink {
        fn push_audio(&self, data: &[f32], frames: u32, channels: u16, flags: BufferFlags) {
            assert_eq!((data.len(), frames, channels), (960, 480, 2));
            assert_eq!(flags.discontinuity, flags.lost_frames > 0);
            assert!(data.chunks(2).all(|frame| frame[1] == -frame[0]));
            self.0.lock().unwrap().push(Pushed {
                left: data.iter().step_by(2).copied().collect(),
                silent: flags.silent,
                lost: flags.lost_frames,
            });
        }
    }

    struct Rig {
        steady: Steady,
        sink: Arc<Sink>,
        start: Instant,
        /// The number of the next frame, which is also its sample.
        next: usize,
    }

    impl Rig {
        fn new() -> Self {
            let (sink, start) = (Arc::new(Sink::default()), Instant::now());
            Self {
                steady: Steady::new(Arc::clone(&sink) as _, start),
                sink,
                start,
                next: 1,
            }
        }

        /// A block of numbered frames that comes `at` after the start.
        fn audio(&mut self, frames: usize, position: Option<u64>, at: Duration) {
            let block: Vec<f32> = (self.next..self.next + frames)
                .flat_map(|n| [n as f32, -(n as f32)])
                .collect();
            self.next += frames;
            self.steady.audio(&block, position, self.start + at);
        }

        fn idle(&mut self, at: Duration) {
            self.steady.idle(self.start + at);
        }

        fn pushed(&self) -> Vec<Pushed> {
            std::mem::take(&mut self.sink.0.lock().unwrap())
        }

        /// The frames taken so far that are not in a packet yet.
        fn waiting(&self) -> usize {
            self.steady.packet.len() / 2
        }
    }

    fn lost(pushed: &[Pushed]) -> Vec<u32> {
        pushed.iter().map(|packet| packet.lost).collect()
    }

    fn silent(pushed: &[Pushed]) -> Vec<bool> {
        pushed.iter().map(|packet| packet.silent).collect()
    }

    #[test]
    fn blocks_of_any_size_become_whole_packets_of_the_same_audio() {
        for size in [1, 7, 441, 479, 480, 481, 512, 960, 1024, 4096] {
            let mut rig = Rig::new();
            let mut position = 0;
            while position < 10_000 {
                let at = time_of(position + size);
                rig.audio(size, Some(position as u64), at);
                position += size;
            }
            let pushed = rig.pushed();
            assert_eq!(pushed.len(), position / 480, "{size}");
            assert_eq!(rig.waiting(), position % 480, "{size}");
            let audio: Vec<f32> = pushed.iter().flat_map(|p| p.left.clone()).collect();
            assert!((1..).zip(&audio).all(|(n, &s)| s == n as f32), "{size}");
            assert!(pushed.iter().all(|p| !p.silent && p.lost == 0), "{size}");
        }
    }

    #[test]
    fn a_block_of_nothing_changes_nothing() {
        let mut rig = Rig::new();
        rig.audio(480, Some(0), 10 * MS);
        rig.audio(0, Some(480), 20 * MS);
        rig.audio(480, Some(480), 20 * MS);
        assert_eq!(lost(&rig.pushed()), [0, 0]);
    }

    /// Else the time before it would never be filled, or its end would be
    /// taken for the end of the pause.
    #[test]
    fn a_block_of_nothing_in_a_pause_leaves_the_time_right() {
        let packets = |empty: &[u32]| {
            let mut rig = Rig::new();
            rig.audio(960, None, 20 * MS);
            for at in [50, 100, 150] {
                if empty.contains(&at) {
                    rig.audio(0, None, at * MS);
                }
                rig.idle((at + 5) * MS);
                if empty.contains(&(at + 5)) {
                    rig.audio(0, None, (at + 5) * MS);
                }
            }
            rig.audio(960, None, 200 * MS);
            (rig.pushed().len(), rig.waiting())
        };
        assert_eq!(packets(&[]), (20, 0));
        assert_eq!(packets(&[50, 150]), (20, 0));
        assert_eq!(packets(&[55, 105, 155]), (20, 0));
    }

    #[test]
    fn a_loss_between_packets_is_told_with_the_next_one() {
        let mut rig = Rig::new();
        rig.audio(480, Some(5000), 10 * MS);
        rig.audio(480, Some(5480 + 960), 40 * MS);
        rig.audio(480, Some(5960 + 960), 50 * MS);
        assert_eq!(lost(&rig.pushed()), [0, 960, 0]);
    }

    #[test]
    fn a_loss_inside_a_packet_keeps_the_audio_before_it_in_its_place() {
        let mut rig = Rig::new();
        rig.audio(100, Some(0), 2 * MS);
        rig.audio(480, Some(100 + 1000), 33 * MS);
        let pushed = rig.pushed();
        // 380 frames fill the packet up, and the other 620 are core's.
        assert_eq!(lost(&pushed), [0, 620]);
        assert_eq!(pushed[0].left[99], 100.0);
        // Down to nothing over 2 ms, and not at once.
        assert_eq!(pushed[0].left[147], 50.0);
        assert!(pushed[0].left[99..196].is_sorted_by(|a, b| a > b));
        assert!(pushed[0].left[195..].iter().all(|&s| s == 0.0));
        // Core fades this in, as it is told of the loss.
        assert_eq!(pushed[1].left[0], 101.0);
    }

    #[test]
    fn a_loss_that_fits_the_packet_begun_is_filled_there_and_not_told() {
        let mut rig = Rig::new();
        rig.audio(100, Some(0), 2 * MS);
        rig.audio(330, Some(150), 10 * MS);
        let pushed = rig.pushed();
        assert_eq!(lost(&pushed), [0]);
        // Core does not know of it, so both edges are softened here.
        let left = &pushed[0].left;
        assert!(left[99..150].is_sorted_by(|a, b| a > b));
        assert_eq!(left[149..151], [0.0, 0.0]);
        assert!(left[150..246].is_sorted_by(|a, b| a < b));
        // The 97th of the second block, and whole again.
        assert_eq!(left[246], 197.0);
    }

    #[test]
    fn a_position_that_goes_back_or_is_not_known_loses_nothing() {
        let mut rig = Rig::new();
        rig.audio(480, Some(90_000), 10 * MS);
        rig.audio(480, Some(0), 20 * MS);
        rig.audio(480, Some(480), 30 * MS);
        rig.audio(480, None, 40 * MS);
        rig.audio(480, Some(70_000), 50 * MS);
        assert_eq!(lost(&rig.pushed()), [0; 5]);
    }

    #[test]
    fn a_count_that_runs_ahead_of_the_clock_is_a_new_one() {
        let mut rig = Rig::new();
        rig.audio(480, Some(0), 10 * MS);
        // 90 ms are missing, and as much has passed.
        rig.audio(480, Some(4800), 110 * MS);
        assert_eq!(lost(&rig.pushed()), [0, 4320]);
        for position in [50_000_000, u64::MAX / 2] {
            rig.audio(480, Some(position), 120 * MS);
            rig.audio(480, Some(position + 480), 130 * MS);
            assert!(rig.pushed().iter().all(|packet| packet.lost == 0));
        }
    }

    #[test]
    fn time_without_audio_becomes_silent_packets() {
        let mut rig = Rig::new();
        rig.idle(9 * MS);
        assert_eq!(rig.pushed().len(), 0);
        rig.idle(35 * MS);
        assert_eq!(silent(&rig.pushed()), [true; 3]);
        // Asked twice for the same moment, or for an earlier one.
        rig.idle(35 * MS);
        rig.idle(20 * MS);
        assert_eq!(rig.pushed().len(), 0);
        rig.idle(40 * MS);
        assert_eq!(rig.pushed().len(), 1);
    }

    #[test]
    fn audio_that_waits_when_the_silence_begins_goes_out_with_it() {
        let mut rig = Rig::new();
        rig.audio(500, None, 10 * MS);
        rig.idle(45 * MS);
        let pushed = rig.pushed();
        assert_eq!(silent(&pushed), [false, false, true]);
        assert_eq!(pushed[1].left[19], 500.0);
        assert!(pushed[1].left[116..].iter().all(|&s| s == 0.0));
    }

    /// Wake-ups come at odd times, and the parts of a frame must add up.
    #[test]
    fn five_minutes_of_silence_are_as_long_as_the_clock_says() {
        let mut rig = Rig::new();
        let end = Duration::from_secs(300);
        let (mut at, mut packets) = (Duration::ZERO, 0);
        for step in [13_337_777, 20_000_001, 99_999_999].into_iter().cycle() {
            at = (at + Duration::from_nanos(step)).min(end);
            rig.idle(at);
            packets += rig.pushed().len();
            if at == end {
                break;
            }
        }
        assert_eq!(packets, 30_000);
    }

    /// The device's count runs on through the pause, as a clock would.
    #[test]
    fn a_gap_filled_with_silence_is_not_told_as_lost() {
        let mut rig = Rig::new();
        rig.audio(480, Some(0), 10 * MS);
        for at in 4..=11 {
            rig.idle(at * 10 * MS);
        }
        rig.audio(480, Some(11 * 480), 120 * MS);
        rig.audio(480, Some(12 * 480), 130 * MS);
        let pushed = rig.pushed();
        assert_eq!(lost(&pushed), [0; 13]);
        // The first one fades out.
        assert_eq!(pushed.iter().filter(|p| p.silent).count(), 9);
        // The count is followed again after it.
        rig.audio(480, Some(14 * 480), 150 * MS);
        assert_eq!(lost(&rig.pushed()), [480]);
    }

    /// Whole packets too, which leave nothing behind to fade out.
    #[test]
    fn sound_that_breaks_off_and_comes_back_has_no_hard_edge() {
        for frames in [480, 512, 333, 479, 481] {
            let mut rig = Rig::new();
            let block = [0.5, -0.5].repeat(frames);
            rig.steady.audio(&block, None, rig.start + time_of(frames));
            rig.idle(100 * MS);
            rig.steady.audio(&block, None, rig.start + 200 * MS);
            rig.steady
                .audio(&block, None, rig.start + 200 * MS + time_of(frames));
            let left: Vec<f32> = rig.pushed().into_iter().flat_map(|p| p.left).collect();
            let steps = left.windows(2).map(|two| (two[1] - two[0]).abs());
            let largest = steps.fold(0.0, f32::max);
            assert!(largest < 0.51 / FADE_FRAMES as f32, "{frames}: {largest}");
        }
    }

    #[test]
    fn a_device_opened_anew_starts_its_count_anew() {
        let mut rig = Rig::new();
        rig.audio(480, Some(0), 10 * MS);
        rig.idle(10 * MS);
        rig.audio(480, Some(1_000_000), 20 * MS);
        assert_eq!(lost(&rig.pushed()), [0, 0]);
    }

    /// Else each pause would leave core with less in hand than before.
    #[test]
    fn the_silence_reaches_up_to_the_block_that_ends_it() {
        let mut rig = Rig::new();
        rig.audio(480, None, 10 * MS);
        rig.idle(110 * MS);
        // It began at 190 ms.
        rig.audio(480, None, 200 * MS);
        let pushed = rig.pushed();
        assert_eq!(pushed.len(), 20);
        // After its fade.
        let (last, faded) = (&pushed.last().unwrap().left, FADE_FRAMES);
        assert_eq!((last[0], last[faded]), (0.0, (481 + faded) as f32));
    }

    #[test]
    fn a_thousand_pauses_leave_the_time_right() {
        let mut rig = Rig::new();
        let (mut at, mut packets) = (Duration::ZERO, 0);
        for pause in 0..1000 {
            for _ in 0..3 {
                at += time_of(512);
                rig.audio(512, None, at);
            }
            // Asked every 7 ms until the block that ends the pause has come,
            // so also while that block is being recorded.
            let comes = at + (50 + pause % 37) * MS + time_of(512);
            while at + 7 * MS < comes {
                at += 7 * MS;
                rig.idle(at);
            }
            at = comes;
            rig.audio(512, None, at);
            packets += rig.pushed().len();
        }
        let taken = packets * 480 + rig.waiting();
        // A frame at most for each pause, which begins inside one.
        assert!(frames_in(at).abs_diff(taken) <= 1000, "{taken} at {at:?}");
    }

    /// Some systems hand over what they have when the sound stops.
    #[test]
    fn a_short_block_before_each_pause_leaves_the_time_right() {
        let mut rig = Rig::new();
        let (mut at, mut packets) = (20 * MS, 0);
        rig.audio(960, None, at);
        for _ in 0..100 {
            at += MS;
            rig.audio(48, None, at);
            for _ in 0..10 {
                at += 10 * MS;
                rig.idle(at);
            }
            // It began 15 ms before the last of these.
            at += 5 * MS;
            rig.audio(960, None, at);
            packets += rig.pushed().len();
        }
        let taken = packets * 480 + rig.waiting();
        assert!(frames_in(at).abs_diff(taken) <= 100, "{taken} at {at:?}");
    }

    /// Else the sound that comes next would have silence in it.
    #[test]
    fn time_that_the_next_block_may_hold_is_not_filled() {
        let mut rig = Rig::new();
        rig.audio(960, None, 20 * MS);
        rig.idle(39 * MS);
        rig.audio(960, None, 40 * MS);
        let audio: Vec<f32> = rig.pushed().into_iter().flat_map(|p| p.left).collect();
        assert!((1..=1920).zip(&audio).all(|(n, &s)| s == n as f32));
        assert_eq!(audio.len(), 1920);
    }

    /// Such a block is a device catching up. Waiting as long for the next one
    /// would let core run dry.
    #[test]
    fn one_very_long_block_does_not_hold_the_silence_back() {
        let mut rig = Rig::new();
        rig.audio(48_000, None, 1000 * MS);
        rig.pushed();
        rig.idle(1150 * MS);
        assert_eq!(silent(&rig.pushed()), [false, true, true, true, true]);
    }

    #[test]
    fn a_long_block_does_not_hold_back_the_silence_of_later_pauses() {
        let mut rig = Rig::new();
        rig.audio(4800, None, 100 * MS);
        // Of the pause right after it, it does.
        rig.idle(199 * MS);
        assert_eq!(rig.pushed().len(), 10);
        for block in 1..=100 {
            rig.audio(960, None, (180 + block * 20) * MS);
        }
        rig.pushed();
        rig.idle(2220 * MS);
        assert_eq!(rig.pushed().len(), 2);
    }

    /// Else silence would take the place of audio that is still to come, and
    /// the cast would be later for good.
    #[test]
    fn short_blocks_do_not_hide_how_long_the_others_are() {
        let mut rig = Rig::new();
        for block in 1..=50 {
            rig.audio(960, None, block * 20 * MS);
        }
        // The first one begins a second of audio, and each is alone between two
        // pauses of more than a second.
        for at in [1001, 2500, 4000] {
            rig.audio(48, None, at * MS);
            rig.pushed();
            rig.idle((at + 19) * MS);
            assert_eq!(rig.pushed().len(), 0, "{at}");
            rig.idle((at + 1200) * MS);
        }
    }

    #[test]
    fn silence_after_a_long_stall_is_no_more_than_core_holds() {
        let mut rig = Rig::new();
        rig.audio(480, None, 10 * MS);
        rig.idle(5000 * MS);
        let silent = silent(&rig.pushed());
        assert_eq!((silent.len(), &silent[2..]), (21, &[true; 19][..]));
        rig.idle(5010 * MS);
        assert_eq!(rig.pushed().len(), 1);
    }

    #[test]
    fn nothing_is_pushed_for_the_time_before_the_first_block() {
        let mut rig = Rig::new();
        rig.audio(480, Some(77), 90 * MS);
        assert_eq!(silent(&rig.pushed()), [false]);
    }

    /// A source that hands its sink to the test.
    #[derive(Default)]
    struct Hands(OnceLock<Arc<dyn AudioSink>>);

    impl AudioSource for Hands {
        fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError> {
            assert!(self.0.set(sink).is_ok(), "started once");
            let (_, errors) = tokio::sync::mpsc::channel(1);
            let thread = std::thread::spawn(|| ());
            Ok(CaptureHandle::new(errors, CancellationToken::new(), thread))
        }

        fn name(&self) -> &str {
            "Hands"
        }

        fn format(&self) -> AudioFormat {
            AudioFormat::new(SAMPLE_RATE, CHANNELS, 32)
        }
    }

    /// Through core's own sink. A pause of 100 ms, over which the device's
    /// count runs on, is ten packets: filled here, or by core, never by both.
    #[test]
    fn core_does_not_count_a_filled_gap_again() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let network = NetworkContext::explicit(0, IpAddr::V4(Ipv4Addr::LOCALHOST));
        let services =
            bootstrap_services_with_network(&Config::default(), network, runtime.handle().clone())
                .unwrap();

        for idles in [true, false] {
            let source = Arc::new(Hands::default());
            let session = services
                .stream_coordinator
                .start_capture_stream(Arc::clone(&source) as _, 200, 10, false, None)
                .unwrap();
            let stream = services.stream_coordinator.get_stream(&session.stream_id);
            let (_, mut frames) = stream.unwrap().subscribe();

            let start = Instant::now();
            let mut steady = Steady::new(Arc::clone(source.0.get().unwrap()), start);
            let block = [0.5; PACKET_SAMPLES];
            steady.audio(&block, Some(0), start + 10 * MS);
            if idles {
                steady.idle(start + 60 * MS);
                steady.idle(start + 110 * MS);
            }
            steady.audio(&block, Some(11 * 480), start + 120 * MS);

            let packets = std::iter::from_fn(|| frames.try_recv().ok()).count();
            assert_eq!(packets, 12, "idles: {idles}");
        }
    }
}
