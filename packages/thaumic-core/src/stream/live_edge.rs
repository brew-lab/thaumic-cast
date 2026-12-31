//! PCM from the live edge: each frame is handed on as it arrives.
//!
//! The cadence (see [`super::cadence`]) keeps the time itself and holds the
//! audio to its own ticks, which costs delay. Here the source keeps the
//! time. The speaker starts once it holds a fixed amount and then plays at a
//! steady pace, so its delay stays what it was as long as the audio handed
//! on keeps pace with the clock. The rule here therefore watches one figure:
//! how late a frame comes, by the count of the audio before it.
//!
//! A late frame needs nothing done: those behind it catch up, and the
//! speaker plays what still comes in time and throws away the rest. Two
//! things would move the delay for good: audio that never arrives, which
//! silence replaces, and audio that arrives after silence has stood in for
//! it, which is left out.
//!
//! The delay is moved on purpose only where the speaker was measured to hold
//! more than it needs, or less (see [`super::low_delay`]).

use std::sync::{Arc, Weak};
use std::time::Duration;

use async_stream::stream;
use bytes::Bytes;
use futures::Stream;
use tokio::sync::broadcast;
use tokio::time::{sleep_until, Instant as TokioInstant};

use super::cadence::{
    log_lagged, shape, CadenceConfig, ChainStats, CrossfadeState, DriftHook, PipelineSampler,
};
use super::delivery::EpochHook;
use super::low_delay::LowDelay;
use super::StreamState;

/// How long no audio may arrive before silence is sent, in ms. A speaker
/// comes back to its delay by itself after a gap of up to 300 ms, and silence
/// sent sooner would take the place of audio that is only late.
pub(crate) const STOPPED_AFTER_MS: f64 = 250.0;

/// How long the frames are watched before they are judged, in ms: long enough
/// to hold some that came in good time even when a source sends 100 ms at
/// once.
const WINDOW_MS: f64 = 500.0;

/// Most the count follows the source by in one window, in ms: a source whose
/// clock is 250 ppm off, more than two crystals differ by.
const FOLLOW_MS: f64 = 0.125;

/// How long after the first frame a correction is made at the earliest, in ms:
/// the speaker is playing by then, and what it holds can come off in one step.
const CORRECT_AFTER_MS: f64 = 1000.0;

/// How much audio shows in what blocks it comes, in ms, after the first second:
/// one hold-up in as much changes nothing.
const BLOCKS_OVER_MS: f64 = 10_000.0;

/// How long after a correction made on the word of earlier casts the speaker
/// must have been measured, in ms. It can be from [`FIRST_SEGMENT`] on, which
/// takes 10 s, and the rest is for a second and a third try.
///
/// [`FIRST_SEGMENT`]: super::low_delay::FIRST_SEGMENT
const PROVEN_WITHIN_MS: f64 = 90_000.0;

/// How far off the count a frame may come and nothing be taken for lost or
/// for doubled, as a share of a frame: a source's timing shifts a little
/// under load, and to answer that with a gap would be the only thing heard.
const GIVE: f64 = 0.75;

/// What to hand on: this much silence, then the frame just received if it is
/// to be played.
struct Step {
    silence_ms: f64,
    play: bool,
}

/// A correction to what the speaker holds.
struct Correction {
    /// Audio still to be left out, or below zero silence to be added, in ms.
    ms: f64,
    /// Audio left out for it so far, less silence added, in ms.
    left_out_ms: f64,
}

/// Decides what is handed on and when. Every time is in ms since the body was
/// first polled.
struct LiveEdge {
    /// Length of one frame of silence.
    frame_ms: f64,
    /// How far the source's audio has been seen to, on the source's clock:
    /// played, left out or replaced by silence. A frame that ends there as it
    /// arrives came in good time.
    reached: f64,
    /// How late the best frame of this window came. One late frame says
    /// nothing, so only the best counts.
    late: Option<f64>,
    /// Whether a window has been judged. The first one shows when frames come.
    settled: bool,
    window_end: f64,
    last_frame_at: f64,
    /// Whether the source has stopped and silence is being sent.
    stopped: bool,
    /// What the speaker holds and is to hold, the correction being made to
    /// that, and from when one may be, once a frame has come.
    low_delay: Arc<LowDelay>,
    correction: Option<Correction>,
    correct_from: Option<f64>,
    /// Whether it is known in what blocks the audio comes.
    blocks_known: bool,
    /// Frames received since that was last looked at, and at how many
    /// different times.
    received: u32,
    arrivals: u32,
}

impl LiveEdge {
    /// The rule for a body whose silence comes in frames of `frame_ms`.
    fn new(frame_ms: f64, low_delay: Arc<LowDelay>) -> Self {
        Self {
            frame_ms,
            // The first frame is in good time if it is there at once.
            reached: -frame_ms,
            late: None,
            settled: false,
            window_end: WINDOW_MS,
            last_frame_at: 0.0,
            stopped: false,
            low_delay,
            correction: None,
            correct_from: None,
            blocks_known: false,
            received: 0,
            arrivals: 0,
        }
    }

    /// A frame of `length` ms was received at `now`, with `waiting` more
    /// behind it.
    fn frame(&mut self, now: f64, length: f64, waiting: usize) -> Step {
        // How late this frame comes. What waits has arrived as well: without
        // it a connection that took nothing for a while would look like a
        // source that lost audio.
        let late_by = |reached: f64| now - reached - length * (waiting + 1) as f64;
        let mut silence_ms = 0.0;
        if self.stopped || now >= self.window_end {
            match self.late {
                _ if self.stopped => {
                    // Time that neither silence nor waiting audio covers. If
                    // they cover more, whole frames are left out below, and
                    // the rest of one is made up for here.
                    let gap = late_by(self.reached);
                    silence_ms = if gap < 0.0 {
                        gap.rem_euclid(length)
                    } else {
                        gap
                    };
                }
                Some(late) if !self.settled => self.reached += late,
                Some(late) if late >= GIVE * self.frame_ms => silence_ms = late,
                Some(late) => self.reached += late.clamp(-FOLLOW_MS, FOLLOW_MS),
                None => {}
            }
            self.stopped = false;
            self.settled = true;
            self.late = None;
            self.window_end = now + WINDOW_MS;
        }
        self.reached += silence_ms;

        let first = self.correct_from.is_none();
        self.correct_from.get_or_insert(now + CORRECT_AFTER_MS);
        self.received += 1;
        // By the time and not by what waits: a block may be taken as fast as
        // it is put in.
        self.arrivals += u32::from(first || now - self.last_frame_at >= length / 2.0);
        self.last_frame_at = now;
        let (added_ms, skip) = self.correct(now, length);
        let late = late_by(self.reached);
        let play = !skip && late >= -GIVE * length;
        if play {
            self.late = Some(self.late.map_or(late, |best| best.min(late)));
        }
        if play || skip {
            self.reached += length;
        }
        Step {
            silence_ms: silence_ms + added_ms,
            play,
        }
    }

    /// Makes what it can of the correction wanted, if any, with the `length`
    /// ms due at `now`: returns how much silence goes before them, in ms, and
    /// whether they are left out.
    fn correct(&mut self, now: f64, length: f64) -> (f64, bool) {
        let Some(from) = self.correct_from.filter(|&from| now >= from) else {
            return (0.0, false);
        };
        if self.correction.is_none() {
            let received = f64::from(self.received);
            if !self.blocks_known || received * length >= BLOCKS_OVER_MS {
                let block = (received / f64::from(self.arrivals.max(1))).round();
                // No source's blocks are longer: silence stands in by then.
                // What is, was held up on its way to the speaker.
                let block_ms = (block * length).min(STOPPED_AFTER_MS);
                self.low_delay.comes_in_blocks(block_ms);
                (self.blocks_known, self.received, self.arrivals) = (true, 0, 0);
            }
            if now >= from + PROVEN_WITHIN_MS {
                self.low_delay.prove();
            }
            self.correction = self.low_delay.take_correction().map(|ms| Correction {
                ms,
                left_out_ms: 0.0,
            });
        }
        let Some(correction) = &mut self.correction else {
            return (0.0, false);
        };
        let (change, corrected) = if correction.ms < 0.0 {
            (correction.ms, (-correction.ms, false))
        } else if correction.ms >= length {
            (length, (0.0, true))
        } else {
            (0.0, (0.0, false))
        };
        correction.ms -= change;
        correction.left_out_ms += change;
        if correction.ms < length {
            self.low_delay.corrected(correction.left_out_ms);
            self.correction = None;
        }
        corrected
    }

    /// When [`Self::fill`] is due if no frame arrives before.
    fn fill_at(&self) -> f64 {
        if self.stopped {
            self.reached + 2.0 * self.frame_ms
        } else {
            self.last_frame_at + STOPPED_AFTER_MS
        }
    }

    /// No frame arrived by [`Self::fill_at`], which is now: one frame of
    /// silence. It keeps a frame behind, so the audio that ends the stop finds
    /// room at the delay it had before.
    fn fill(&mut self) -> Step {
        let now = self.fill_at();
        self.stopped = true;
        self.reached += self.frame_ms;
        let (added_ms, skip) = self.correct(now, self.frame_ms);
        Step {
            silence_ms: added_ms + if skip { 0.0 } else { self.frame_ms },
            play: false,
        }
    }
}

/// `frame`, which does not follow on from the last one handed on, ramped in
/// from the last sample of that one, or from zero after silence.
fn join(crossfade: &mut CrossfadeState, silence_frame: &Bytes, frame: Bytes) -> Bytes {
    let tail = crossfade.enter_silence(silence_frame);
    let mut joined = crossfade.maybe_fade_in(frame).to_vec();
    for (out, tail) in joined.chunks_exact_mut(2).zip(tail.chunks_exact(2)) {
        let sum = i16::from_le_bytes([out[0], out[1]])
            .saturating_add(i16::from_le_bytes([tail[0], tail[1]]));
        out.copy_from_slice(&sum.to_le_bytes());
    }
    Bytes::from(joined)
}

/// Creates a PCM stream that hands each frame on as it arrives, for 16-bit
/// audio played with as little delay as the speaker allows.
///
/// It takes the same parts as [`create_wav_stream_with_cadence`], and treats
/// the statistics, the epoch hook and drift correction the same way. It keeps
/// no queue, so of `config` the queue depths and the prefill are not used.
/// What `low_delay` asks for is left out in whole frames, or added as silence,
/// from a second after the first frame on.
///
/// [`create_wav_stream_with_cadence`]: super::create_wav_stream_with_cadence
pub fn create_live_edge_stream(
    mut rx: broadcast::Receiver<Bytes>,
    stats: Arc<ChainStats>,
    config: CadenceConfig,
    low_delay: Arc<LowDelay>,
    stream_state: Option<Weak<StreamState>>,
    mut epoch_hook: Option<EpochHook>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> {
    stream! {
        let burst_ms = config.burst_ms();
        let CadenceConfig {
            silence_frame,
            frame_duration_ms,
            audio_format,
            burst_frames,
            epoch_candidate,
            rate_control,
            ..
        } = config;
        let block = audio_format.bytes_per_sample() * usize::from(audio_format.channels);
        let samples_per_ms = f64::from(audio_format.sample_rate) / 1000.0;
        // Measured, not taken from the declared frame duration: at 22.05 kHz
        // a frame is not a whole number of ms, and the error would add up.
        let ms_of = |bytes: usize| (bytes / block) as f64 / samples_per_ms;
        log::info!(
            "[Stream] Live edge: client={}, burst={burst_ms}ms, holds={}, \
             frame_ms={frame_duration_ms}",
            stats.client_ip,
            low_delay.holds_ms().map_or("unknown".to_string(), |ms| format!("{ms:.0}ms"))
        );

        let started = TokioInstant::now();
        let mut edge = LiveEdge::new(ms_of(silence_frame.len()), low_delay);
        let mut crossfade = CrossfadeState::new(&audio_format, frame_duration_ms);
        // The adapter comes after the rule, which counts the source's time:
        // what drift correction adds or removes must not move its count.
        let mut drift = rate_control
            .and_then(|control| DriftHook::new(control, &audio_format, stats.client_ip))
            .map(DriftHook::without_net_limit);
        let mut sampler = PipelineSampler::new(&stats);
        let mut last_lagged_log: Option<TokioInstant> = None;
        // The silence sent since the last real frame.
        let mut silent_ms = 0.0;
        // Whether a frame was left out since the last real frame.
        let mut left_out = false;

        for frame in burst_frames {
            if let Some(hook) = epoch_hook.take() {
                hook.fire(epoch_candidate);
            }
            crossfade.track_frame(&frame);
            yield Ok(shape(&mut drift, frame));
        }

        loop {
            let fill_at = started + Duration::from_secs_f64(edge.fill_at() / 1000.0);
            let (frame, step) = tokio::select! {
                // A frame that is there always goes before silence.
                biased;

                received = rx.recv() => match received {
                    Ok(frame) => {
                        let now = started.elapsed().as_nanos() as f64 / 1e6;
                        let step = edge.frame(now, ms_of(frame.len()), rx.len());
                        (Some(frame), step)
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        log_lagged(n, &mut last_lagged_log, "");
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                () = sleep_until(fill_at) => (None, edge.fill()),
            };

            let mut silence = (step.silence_ms * samples_per_ms).round() as usize * block;
            while silence > 0 {
                if silent_ms == 0.0 {
                    log::info!("[Stream] Entering silence (live edge)");
                    stats.count_silence_event();
                } else {
                    stats.count_silence_frame();
                }
                let mut chunk = crossfade.enter_silence(&silence_frame);
                chunk.truncate(silence);
                silence -= chunk.len();
                silent_ms += ms_of(chunk.len());
                yield Ok(shape(&mut drift, chunk));
            }

            match frame {
                Some(mut frame) if step.play => {
                    if let Some(hook) = epoch_hook.take() {
                        hook.fire(epoch_candidate);
                    }
                    if silent_ms > 0.0 {
                        log::info!("[Stream] Exiting silence (live edge) after {silent_ms:.0}ms");
                    }
                    if silent_ms > 0.0 || left_out {
                        frame = join(&mut crossfade, &silence_frame, frame);
                        silent_ms = 0.0;
                        left_out = false;
                    }
                    crossfade.track_frame(&frame);
                    yield Ok(shape(&mut drift, frame));
                }
                Some(_) => {
                    stats.count_dropped_frame();
                    left_out = true;
                }
                None => {}
            }

            sampler.tick(&stats, stream_state.as_ref(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    use futures::{FutureExt, StreamExt};
    use tokio::time;

    use crate::stream::low_delay::NEEDED_MS;
    use crate::stream::manager::TimestampedFrame;
    use crate::stream::{AudioCodec, AudioFormat, PcmStream, RateControl};

    /// The frame lengths a source can send, in ms.
    const FRAME_LENGTHS: [f64; 3] = [10.0, 20.0, 40.0];

    /// One decision of the rule.
    struct Handed {
        at: f64,
        silence_ms: f64,
        left_out: bool,
        /// How much more has been handed on than time has passed.
        lead: f64,
    }

    /// The rule fed by made-up arrivals, its silence falling due in between
    /// as it does in the stream.
    struct Fed {
        edge: LiveEdge,
        length: f64,
        /// Audio handed on so far, silence included.
        sent: f64,
        handed: Vec<Handed>,
    }

    impl Fed {
        /// The rule asked to have the speaker hold `less_ms` less.
        fn new(length: f64, less_ms: f64) -> Self {
            Self {
                edge: LiveEdge::new(length, Arc::new(LowDelay::with_surplus(less_ms))),
                length,
                sent: 0.0,
                handed: Vec::new(),
            }
        }

        fn note(&mut self, at: f64, step: Step, frame: bool) {
            self.sent += step.silence_ms + if step.play { self.length } else { 0.0 };
            self.handed.push(Handed {
                at,
                silence_ms: step.silence_ms,
                left_out: frame && !step.play,
                lead: self.sent - at,
            });
        }

        /// Lets the time pass up to `at` with nothing arriving.
        fn wait_until(&mut self, at: f64) {
            while self.edge.fill_at() < at {
                let due = self.edge.fill_at();
                let step = self.edge.fill();
                self.note(due, step, false);
            }
        }

        /// `count` frames arrive at once at `at`.
        fn arrive(&mut self, at: f64, count: usize) {
            self.wait_until(at);
            for waiting in (0..count).rev() {
                let step = self.edge.frame(at, self.length, waiting);
                self.note(at, step, true);
            }
        }

        /// Frames arrive one by one from `from` up to `to`, each a little
        /// late by an amount that varies. Returns when the next one is due.
        fn play(&mut self, from: f64, to: f64) -> f64 {
            let mut due = from;
            let mut i = 0;
            while due < to {
                let late = f64::from(i * 7 % 10) * 0.2;
                self.arrive(due + late, 1);
                due += self.length;
                i += 1;
            }
            due
        }

        fn silence_since(&self, from: f64) -> f64 {
            self.since(from).map(|h| h.silence_ms).sum()
        }

        fn left_out_since(&self, from: f64) -> usize {
            self.since(from).filter(|h| h.left_out).count()
        }

        fn since(&self, from: f64) -> impl Iterator<Item = &Handed> {
            self.handed.iter().filter(move |h| h.at >= from)
        }

        /// The highest lead between two times: the delay of the playout, up
        /// to a constant.
        fn delay(&self, from: f64, to: f64) -> f64 {
            self.since(from)
                .take_while(|h| h.at < to)
                .map(|h| h.lead)
                .fold(f64::NEG_INFINITY, f64::max)
        }
    }

    /// Proves: audio held up for 100 ms is handed on whole when it comes,
    /// with nothing put in its place, and the delay afterwards is the same.
    #[test]
    fn a_frame_100_ms_late_is_sent_and_nothing_else() {
        for length in FRAME_LENGTHS {
            let mut fed = Fed::new(length, 0.0);
            let due = fed.play(3.0, 10_000.0);
            let held = (100.0 / length).floor() as usize + 1;
            fed.arrive(due + 100.0, held);
            let after = due + held as f64 * length;
            fed.play(after, after + 10_000.0);
            assert_eq!(fed.silence_since(0.0), 0.0, "{length}");
            assert_eq!(fed.left_out_since(0.0), 0, "{length}");
            assert_eq!(
                fed.delay(0.0, due),
                fed.delay(after, f64::INFINITY),
                "{length}"
            );
        }
    }

    /// Proves: once 250 ms have brought no audio, silence keeps pace with the
    /// clock for as long as the stop lasts, and the audio after it plays at
    /// the delay there was before.
    #[test]
    fn a_long_stop_is_filled_in_real_time_and_ends_where_it_was() {
        for (length, piled_up) in FRAME_LENGTHS.into_iter().flat_map(|l| [(l, 0), (l, 9)]) {
            let mut fed = Fed::new(length, 0.0);
            let due = fed.play(3.0, 10_000.0);
            let before = fed.delay(5_000.0, due);
            // The source comes back at another point of its frame.
            let back = due + 180_003.7;
            fed.wait_until(back);

            let first = fed.since(due).find(|h| h.silence_ms > 0.0).unwrap().at;
            assert!(
                (due - length + 250.0..=due + 250.0).contains(&first),
                "{length}: silence from {first}, audio due at {due}"
            );
            let caught_up = due + 251.8;
            for h in fed.since(caught_up) {
                assert!(
                    h.lead > before - 2.0 * length && h.lead < before,
                    "{length}: lead {} against {before}",
                    h.lead
                );
            }

            // Silence has already stood in for what piled up at the source.
            fed.arrive(back, 1 + piled_up);
            fed.play(back + length, back + 60_000.0);
            assert_eq!(fed.left_out_since(0.0), piled_up, "{length}");
            let after = fed.delay(back, f64::INFINITY);
            assert!(
                (after - before).abs() <= 2.0,
                "{length}: {before} before, {after} after"
            );
        }
    }

    /// Proves: audio that never arrives is made up for by as much silence,
    /// wherever in a window it goes missing, so the speaker is not left
    /// holding less.
    #[test]
    fn lost_audio_is_replaced_by_equal_silence_within_about_a_second() {
        for length in FRAME_LENGTHS {
            for lost in [length, (100.0 / length).ceil() * length] {
                for phase in 0..20 {
                    let case = format!("{lost} ms of {length} ms frames, phase {phase}");
                    let mut fed = Fed::new(length, 0.0);
                    let from = fed.play(3.0, 10_000.0 + f64::from(phase) * 25.0);
                    let before = fed.delay(5_000.0, from);
                    fed.play(from + lost, from + 10_000.0);

                    let silence = fed.silence_since(from);
                    assert!((silence - lost).abs() < 0.5, "{case}: {silence}");
                    let made_up = fed.since(from).find(|h| h.silence_ms > 0.0).unwrap().at;
                    assert!(made_up - from <= 1_150.0, "{case}: {}", made_up - from);
                    assert_eq!(fed.left_out_since(0.0), 0, "{case}");
                    let after = fed.delay(from + 5_000.0, f64::INFINITY);
                    assert!((after - before).abs() < 0.5, "{case}: {before}, {after}");
                }
            }
        }
    }

    /// Proves: a surplus is left out in one go, in as many whole frames as fit,
    /// a second after the first frame, however late that came, and the delay
    /// is shorter by exactly that from then on. Longer frames leave the speaker
    /// shorter just before the next, so they have less to spare.
    #[test]
    fn a_surplus_is_left_out_once_in_whole_frames() {
        for (length, skip_ms, taken) in [
            (10.0, 120.0, 120.0),
            (10.0, 330.0, 330.0),
            (20.0, 330.0, 320.0),
            (20.0, 125.0, 100.0),
            (40.0, 130.0, 80.0),
        ] {
            for from in [3.0, 5_003.0] {
                let case = format!("{skip_ms} ms in frames of {length}, from {from}");
                let mut fed = Fed::new(length, skip_ms);
                fed.play(from, 600_000.0);
                let left_out: Vec<f64> = fed
                    .since(0.0)
                    .filter(|h| h.left_out)
                    .map(|h| h.at)
                    .collect();
                assert_eq!(left_out.len() as f64 * length, taken, "{case}");
                assert!(left_out[0] >= from + 1_000.0, "{case}: {left_out:?}");
                assert!(
                    left_out.last().unwrap() - left_out[0] <= taken,
                    "{case}: {left_out:?}"
                );
                // The first frame may end a silence part way through a frame.
                assert_eq!(fed.silence_since(from + 1.0), 0.0, "{case}");
                let shorter = fed.delay(from + 500.0, from + 1_000.0)
                    - fed.delay(from + 2_000.0, f64::INFINITY);
                assert!((shorter - taken).abs() < 0.5, "{case}: {shorter}");
                let holds = fed.edge.low_delay.holds_ms().unwrap();
                assert_eq!(holds, NEEDED_MS + skip_ms - taken, "{case}");
            }
        }
    }

    /// Proves: a correction asked for later is made at once, whether audio
    /// plays or silence stands in for it, and moves the delay by what it says
    /// it did: audio is left out, or silence added, and none of it is taken
    /// for audio lost or doubled afterwards.
    #[test]
    fn a_later_correction_is_made_at_once_and_lasts() {
        for length in FRAME_LENGTHS {
            for ms in [160.0, -110.0] {
                for stopped in [false, true] {
                    let case = format!("{ms} in frames of {length}, stopped: {stopped}");
                    let needs = NEEDED_MS + length - 10.0;
                    let mut fed = Fed::new(length, 0.0);
                    let due = fed.play(3.0, 10_000.0);
                    let before = fed.delay(5_000.0, due);
                    let resumes = if stopped { due + 4_000.0 } else { due };
                    let asked = if stopped { due + 2_000.0 } else { due };
                    fed.wait_until(asked);
                    assert!(!fed.edge.low_delay.correcting(), "{case}: none before");
                    fed.edge.low_delay = Arc::new(LowDelay::with_surplus(needs + ms - NEEDED_MS));
                    fed.edge.low_delay.comes_in_blocks(length);
                    fed.play(resumes, resumes + 60_000.0);

                    assert!(!fed.edge.low_delay.correcting(), "{case}");
                    assert_eq!(fed.edge.low_delay.holds_ms(), Some(needs), "{case}");
                    let settled = asked + 500.0;
                    let after = fed.delay(resumes.max(settled), f64::INFINITY);
                    assert!(
                        (before - after - ms).abs() <= 2.0,
                        "{case}: {before}, {after}"
                    );
                    assert_eq!(fed.left_out_since(resumes.max(settled)), 0, "{case}");
                    // The first frame may end a silence part way through one.
                    let playing = resumes.max(settled) + 1.0;
                    assert_eq!(fed.silence_since(playing), 0.0, "{case}");
                }
            }
        }
    }

    /// Proves: a source that sends its audio in blocks has as much less left
    /// out as the speaker falls short by just before a block, however fast
    /// the block is taken and whenever the audio begins, and a hold-up in the
    /// first second changes nothing.
    #[test]
    fn less_is_left_out_for_a_source_that_sends_blocks() {
        for (block, left_out) in [(1, 12), (2, 11), (5, 8), (8, 5), (12, 0)] {
            for from in [3.0, 3_003.0] {
                for one_by_one in [false, true] {
                    let mut fed = Fed::new(10.0, 120.0);
                    for i in 0..500 / block {
                        let at = from + f64::from(i * block) * 10.0;
                        if one_by_one {
                            (0..block).for_each(|n| fed.arrive(at + f64::from(n) * 0.1, 1));
                        } else {
                            fed.arrive(at, block as usize);
                        }
                    }
                    assert_eq!(
                        fed.left_out_since(from + 1_000.0),
                        left_out,
                        "blocks of {block} from {from}, one by one: {one_by_one}"
                    );
                }
            }
        }
        let mut fed = Fed::new(10.0, 120.0);
        let due = fed.play(3.0, 500.0);
        fed.arrive(due + 90.0, 10);
        fed.play(due + 100.0, 5_000.0);
        assert_eq!(fed.left_out_since(0.0), 12);
    }

    /// Proves: a source that turns to sending blocks while it plays is noticed
    /// within a while: the speaker gets back, once, what it falls short by just
    /// before a block, and keeps it when the blocks end.
    #[test]
    fn a_source_that_turns_to_blocks_has_as_much_given_back() {
        for length in FRAME_LENGTHS {
            let count = (100.0 / length).ceil();
            let block = count * length;
            let needs = NEEDED_MS + block - 10.0;
            let mut fed = Fed::new(length, 200.0);
            let mut due = fed.play(3.0, 25_000.0);
            let left_out = fed.left_out_since(0.0);
            for _ in 0..300 {
                due += block;
                fed.arrive(due - length, count as usize);
            }
            let given_back = fed.silence_since(25_000.0);
            let held = 200.0 + NEEDED_MS - left_out as f64 * length;
            assert!((held + given_back - needs).abs() < 0.5, "{length}");
            assert_eq!(fed.edge.low_delay.holds_ms(), Some(needs), "{length}");

            fed.play(due, due + 60_000.0);
            assert_eq!(fed.silence_since(25_000.0), given_back, "{length}");
            assert_eq!(fed.left_out_since(0.0), left_out, "{length}");
        }
    }

    /// Proves: audio that a bad link takes a second at a time for a while has
    /// the speaker hold no more than the longest blocks of a source would.
    #[test]
    fn a_bad_link_does_not_raise_the_need_without_end() {
        for length in FRAME_LENGTHS {
            let mut fed = Fed::new(length, 0.0);
            let count = (1_000.0 / length).ceil();
            let mut due = fed.play(3.0, 10_000.0);
            for _ in 0..60 {
                due += count * length;
                fed.arrive(due - length, count as usize);
            }
            let needs = fed.edge.low_delay.needs_ms();
            assert_eq!(needs, NEEDED_MS + STOPPED_AFTER_MS - 10.0, "{length}");
        }
    }

    /// Proves: what is left out on the word of earlier casts is given back a
    /// minute and a half later, once, unless the speaker was measured by then.
    #[test]
    fn what_was_not_proven_is_given_back() {
        for measured in [false, true] {
            let starts = Arc::default();
            let start = || LowDelay::starting(&starts, "Kitchen".to_string());
            for _ in 0..2 {
                start().measured(300.0);
            }
            let mut fed = Fed::new(10.0, 0.0);
            fed.edge.low_delay = Arc::new(start());
            let due = fed.play(3.0, 60_000.0);
            assert_eq!(fed.left_out_since(0.0), 12);
            if measured {
                fed.edge.low_delay.measured(180.0);
            }
            let due = fed.play(due, 91_000.0);
            assert_eq!(fed.silence_since(0.0), 0.0);
            fed.play(due, 300_000.0);
            let given_back = if measured { 0.0 } else { 120.0 };
            assert_eq!(fed.silence_since(0.0), given_back);
            assert_eq!(fed.left_out_since(0.0), 12);
        }
    }

    /// Proves: a source whose timing shifts by part of a frame, for longer
    /// than it is watched, and shifts back is left alone.
    #[test]
    fn a_shift_in_timing_is_not_answered_with_a_gap() {
        for length in FRAME_LENGTHS {
            let mut fed = Fed::new(length, 0.0);
            let shift = 0.7 * length;
            let due = fed.play(3.0, 5_000.0);
            let back = fed.play(due + shift, 15_000.0) - shift;
            fed.play(back, 30_000.0);
            assert_eq!(fed.silence_since(0.0), 0.0, "{length}");
            assert_eq!(fed.left_out_since(0.0), 0, "{length}");
        }
    }

    /// Proves: audio a source had piled up when the cast began is left out
    /// instead of played later than the rest, whether it is there at the
    /// first poll or comes a little after.
    #[test]
    fn a_burst_in_the_first_second_adds_no_delay() {
        for length in FRAME_LENGTHS {
            let mut fed = Fed::new(length, 0.0);
            fed.arrive(0.0, 4);
            fed.play(length, 400.0);
            fed.arrive(400.5, 10);
            fed.play(400.0 + length, 60_000.0);
            assert_eq!(fed.left_out_since(0.0), 3 + 9, "{length}");
            assert_eq!(fed.silence_since(0.0), 0.0, "{length}");
            assert!(fed.delay(0.0, f64::INFINITY) <= 1.5 * length, "{length}");
        }
    }

    /// Proves: a source that sends 100 ms at a time finds its level within
    /// the first second, wherever its blocks fall, and is left alone after.
    #[test]
    fn blocks_of_100_ms_settle_and_then_play_untouched() {
        for length in FRAME_LENGTHS {
            let count = (100.0 / length).ceil();
            let block = count * length;
            for phase in 0..20 {
                let mut fed = Fed::new(length, 0.0);
                fed.edge.low_delay = Arc::default();
                let first = block * f64::from(phase) / 20.0;
                for i in 0..3_000 {
                    fed.arrive(first + f64::from(i) * block, count as usize);
                }
                assert_eq!(fed.silence_since(1_000.0), 0.0, "{length}, {phase}");
                assert_eq!(fed.left_out_since(1_000.0), 0, "{length}, {phase}");
            }
        }
    }

    /// Proves: a source whose clock runs 200 ppm fast or slow is followed for
    /// two hours, more than a second of difference, without a frame left out
    /// or any silence put in.
    #[test]
    fn a_source_200_ppm_off_is_followed_without_a_gap() {
        for length in FRAME_LENGTHS {
            for ppm in [200.0, -200.0] {
                let mut fed = Fed::new(length, 0.0);
                let frames = (7_200_000.0 / length) as u32;
                for i in 0..frames {
                    let at = length / 2.0 + f64::from(i) * length * (1.0 - ppm * 1e-6);
                    fed.arrive(at, 1);
                }
                assert_eq!(fed.silence_since(0.0), 0.0, "{length}, {ppm}");
                assert_eq!(fed.left_out_since(0.0), 0, "{length}, {ppm}");
            }
        }
    }

    const FORMAT: AudioFormat = AudioFormat {
        sample_rate: 48_000,
        channels: 2,
        bits_per_sample: 16,
    };
    const FRAME_MS: u32 = 10;
    const SPEAKER: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

    /// 10 ms of audio, every sample `value`.
    fn frame_of(value: i16) -> Bytes {
        value
            .to_le_bytes()
            .repeat(2 * FORMAT.frame_samples(FRAME_MS))
            .into()
    }

    fn samples(audio: &[Bytes]) -> Vec<i16> {
        audio
            .iter()
            .flat_map(|item| item.chunks_exact(4))
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect()
    }

    /// The largest step from one sample to the next.
    fn largest_step(audio: &[Bytes]) -> i32 {
        samples(audio)
            .windows(2)
            .map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs())
            .max()
            .unwrap()
    }

    /// The largest step a 2 ms ramp over `range` makes.
    fn ramp_step(range: i32) -> i32 {
        range / 95 + 2
    }

    /// A body with `burst_ms` of the ring to send at once, the ring's frames
    /// valued -50 to -1.
    fn config(format: AudioFormat, burst_ms: u64) -> CadenceConfig {
        let ring = (-50..0)
            .map(|value| TimestampedFrame {
                captured_at: std::time::Instant::now(),
                data: frame_of(value),
            })
            .collect();
        CadenceConfig::new(
            format.silence_frame(FRAME_MS),
            0,
            burst_ms,
            FRAME_MS,
            format,
            ring,
        )
    }

    /// The stream, fed and polled by hand on the paused clock.
    struct Body {
        tx: broadcast::Sender<Bytes>,
        stream: PcmStream,
        stats: Arc<ChainStats>,
    }

    impl Body {
        /// A body that sends `burst_ms` at once, for a speaker known to hold
        /// `surplus_ms` more than it needs.
        fn new(burst_ms: u64, surplus_ms: f64) -> Self {
            Self::over(config(FORMAT, burst_ms), surplus_ms, None)
        }

        fn over(config: CadenceConfig, surplus_ms: f64, epoch_hook: Option<EpochHook>) -> Self {
            let (tx, rx) = broadcast::channel(512);
            let stats = Arc::new(ChainStats::new("s", SPEAKER));
            let stream = Box::pin(create_live_edge_stream(
                rx,
                Arc::clone(&stats),
                config,
                Arc::new(LowDelay::with_surplus(surplus_ms)),
                None,
                epoch_hook,
            ));
            Self { tx, stream, stats }
        }

        /// The next item, if one is ready.
        fn poll(&mut self) -> Option<Bytes> {
            tokio::task::unconstrained(self.stream.next())
                .now_or_never()
                .map(|item| item.expect("still open").expect("no error"))
        }

        /// Everything that is ready.
        fn poll_all(&mut self) -> Vec<Bytes> {
            std::iter::from_fn(|| self.poll()).collect()
        }

        /// Sends each value as a frame, 10 ms apart, and returns what comes
        /// out.
        async fn play(&mut self, values: impl IntoIterator<Item = i16>) -> Vec<Bytes> {
            let mut out = self.poll_all();
            for value in values {
                self.tx.send(frame_of(value)).unwrap();
                out.extend(self.poll_all());
                time::advance(Duration::from_millis(10)).await;
            }
            out
        }

        /// Silence events, silence frames and frames left out so far.
        fn counted(&self) -> [u64; 3] {
            let totals = self.stats.cadence_totals();
            [
                totals.silence_events,
                totals.silence_frames,
                totals.frames_dropped,
            ]
        }
    }

    /// Proves: a room taking over a group's stream is sent what it misses at
    /// once, then each frame as it comes, and nothing is taken off later.
    #[tokio::test(start_paused = true)]
    async fn a_handover_sends_its_burst_and_skips_nothing() {
        let mut body = Body::new(200, 0.0);
        let burst = body.poll_all();
        assert_eq!(burst, (-20..0).map(frame_of).collect::<Vec<_>>());
        let live = body.play(0..300).await;
        assert_eq!(live, (0..300).map(frame_of).collect::<Vec<_>>());
        assert_eq!(body.counted(), [0; 3]);
    }

    /// Proves: the epoch, and with it the speaker's monitoring, starts with
    /// the first real frame and not with the silence before it.
    #[tokio::test(start_paused = true)]
    async fn the_epoch_starts_with_the_first_real_frame() {
        let state = Arc::new(StreamState::new(
            "s".to_string(),
            AudioCodec::Pcm,
            FORMAT,
            1,
            16,
            0,
            FRAME_MS,
        ));
        let hook = EpochHook::new(Arc::downgrade(&state), std::time::Instant::now(), SPEAKER);
        let mut body = Body::over(config(FORMAT, 0), 0.0, Some(hook));
        assert!(body.poll_all().is_empty());
        time::advance(Duration::from_millis(400)).await;
        assert!(!body.poll_all().is_empty(), "silence");
        assert!(state.timing.current_epoch_for(SPEAKER).is_none());
        body.play([1]).await;
        assert!(state.timing.current_epoch_for(SPEAKER).is_some());
    }

    /// Proves: the audio after frames that were left out starts from the last
    /// sample played, not with a jump to its own.
    #[tokio::test(start_paused = true)]
    async fn a_drop_joins_without_a_click() {
        let mut body = Body::new(0, 120.0);
        // The level falls while the surplus is left out.
        let values = (0..200).map(|i| if i < 105 { 10_000 } else { -10_000 });
        let out = body.play(values).await;
        assert_eq!(body.counted(), [0, 0, 12]);
        assert_eq!(out.len(), 200 - 12);
        assert!(largest_step(&out) <= ramp_step(20_000));
    }

    /// Proves: silence that replaces lost audio fades out from the audio
    /// before it and into the audio after.
    #[tokio::test(start_paused = true)]
    async fn silence_put_into_playing_audio_joins_without_a_click() {
        let mut body = Body::new(0, 0.0);
        let mut out = body.play([10_000; 300]).await;
        time::advance(Duration::from_millis(100)).await;
        out.extend(body.play([10_000; 300]).await);
        assert_eq!(body.counted(), [1, 10, 0]);
        assert_eq!(out.len(), 610);
        assert!(largest_step(&out) <= ramp_step(10_000));
        assert_eq!(samples(&out)[0], 10_000);
    }

    /// Proves: frames that are not a whole number of ms, which their declared
    /// duration rounds, are counted at their real length: nothing is made up
    /// for or left out over a minute.
    #[tokio::test(start_paused = true)]
    async fn frames_of_a_broken_length_are_counted_in_full() {
        let mut body = Body::over(config(AudioFormat::new(22_050, 2, 16), 0), 0.0, None);
        // What a browser sends for 10 ms at this rate: 221 samples.
        let frame = Bytes::from(vec![0u8; 221 * 4]);
        body.poll_all();
        for _ in 0..6_000 {
            body.tx.send(frame.clone()).unwrap();
            body.poll_all();
            time::advance(Duration::from_secs_f64(221.0 / 22_050.0)).await;
        }
        assert_eq!(body.counted(), [0; 3]);
    }

    /// Proves: drift correction can add or remove more than a frame without
    /// the rule answering with a drop or with silence of its own.
    #[tokio::test(start_paused = true)]
    async fn drift_correction_does_not_move_the_level() {
        for ppm in [300.0, -300.0] {
            let control = Arc::new(RateControl::forced(ppm));
            let mut config = config(AudioFormat::new(8_000, 1, 16), 0);
            config.rate_control = Some(Arc::clone(&control));
            let mut body = Body::over(config, 0.0, None);
            let mut sent = body.poll_all().len();
            for _ in 0..6_000 {
                body.tx.send(Bytes::from(vec![0u8; 80 * 2])).unwrap();
                sent += body.poll_all().len();
                time::advance(Duration::from_millis(10)).await;
            }
            assert_eq!(sent, 6_000);
            assert_eq!(body.counted(), [0; 3]);
            let inserted_ms = control.net_inserted_frames() as f64 / 8.0;
            assert!(
                (inserted_ms.abs() - 18.0).abs() < 1.0,
                "{ppm}: {inserted_ms} ms"
            );
        }
    }

    /// Proves: audio that came back while the connection took nothing is all
    /// sent, with silence only for the time before it.
    #[tokio::test(start_paused = true)]
    async fn a_source_that_resumes_while_the_body_is_blocked_loses_nothing() {
        let mut body = Body::new(0, 0.0);
        body.play([1; 300]).await;
        // It stops, and silence flows until the body is blocked.
        for _ in 0..100 {
            time::advance(Duration::from_millis(10)).await;
            body.poll_all();
        }
        let [_, silence, _] = body.counted();
        time::advance(Duration::from_millis(100)).await;
        for value in 1_000..1_030 {
            body.tx.send(frame_of(value)).unwrap();
            time::advance(Duration::from_millis(10)).await;
        }
        let out = body.poll_all();
        let [_, after, left_out] = body.counted();
        assert_eq!(left_out, 0);
        assert!((8..=12).contains(&(after - silence)), "{silence}, {after}");
        assert_eq!(
            out[out.len() - 29..],
            (1_001..1_030).map(frame_of).collect::<Vec<_>>()
        );
    }

    /// Proves: a connection that takes nothing for over a second, and then
    /// catches up only slowly, is still sent every frame that came
    /// meanwhile, with no silence among them.
    #[tokio::test(start_paused = true)]
    async fn a_body_blocked_for_over_a_second_loses_no_queued_audio() {
        let mut body = Body::new(0, 0.0);
        let mut out = body.play(0..300).await;
        let mut values = 300..;
        for value in values.by_ref().take(120) {
            body.tx.send(frame_of(value)).unwrap();
            time::advance(Duration::from_millis(10)).await;
        }
        // Three frames taken for every two that arrive.
        for value in values.by_ref().take(300) {
            body.tx.send(frame_of(value)).unwrap();
            out.extend(body.poll());
            if value % 2 == 0 {
                out.extend(body.poll());
            }
            time::advance(Duration::from_millis(10)).await;
        }
        out.extend(body.play(values.take(200)).await);
        assert_eq!(out, (0..920).map(frame_of).collect::<Vec<_>>());
        assert_eq!(body.counted(), [0; 3]);
    }
}
