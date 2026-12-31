//! What a low-delay playout and the monitor measuring its speaker share.
//!
//! A speaker holds some audio before it starts to play, and all it holds
//! beyond what it needs is delay. How much that is differs from one model to
//! the next and with what it is grouped or bonded with, so it is never
//! assumed, only measured (see [`crate::services::speaker_monitor`]).
//!
//! It can be measured once the speaker has moved on by itself from one PCM
//! segment to the next: on the first one it reports its position ahead of the
//! audio, by an amount that differs as well. So the first segment of such a
//! playout is a short one ([`FIRST_SEGMENT`]). The surplus is then left out by
//! the live edge (see [`super::live_edge`]). What the speaker held is
//! remembered, and once two casts in a row began with as much, the next leaves
//! it out from the start.
//!
//! A speaker left with too little falls silent and goes on saying it plays.
//! Whatever is not certain is therefore not left out, and what was left out on
//! the word of earlier casts is given back unless this one soon proves it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;

use super::{AudioCodec, AudioFormat, RateAdapter};

/// Length of the first segment: long enough for the next one to be queued
/// behind it, also at the second try (`ARM_DELAY`, `ARM_RETRY` and
/// `ARM_MIN_LEFT` of the continuation service).
pub const FIRST_SEGMENT: Duration = Duration::from_secs(40);

/// What a speaker is left holding, in ms.
///
/// The least that plays whole is not known for a speaker in general. One was
/// heard to with 141 ms and to break up with 131, another one starts with
/// 180 of its own accord. The rest is what a measurement can be off by and
/// what the speaker's clock drains before drift correction has learnt it.
pub(super) const NEEDED_MS: f64 = 180.0;

/// How far from what it needs a speaker may be found and be left as it is, in
/// ms: a measurement is about half as far off, and each correction is heard.
pub(crate) const SLACK_MS: f64 = 30.0;

/// Length of the frames [`NEEDED_MS`] was found with, in ms. Longer ones leave
/// a speaker shorter just before the next, and so do several sent at once.
const NEEDED_WITH_FRAMES_MS: f64 = 10.0;

/// Whether audio of this kind can be played in the low-delay mode: only what
/// drift correction takes, as nothing else keeps so thin a reserve from
/// running dry, and only at the data rates [`NEEDED_MS`] was found at. Part of
/// what a speaker needs is a number of bytes, so mono takes it longer.
pub fn applies_to(codec: AudioCodec, format: &AudioFormat) -> bool {
    codec.facts().paced
        && RateAdapter::supports(format)
        && format.channels == 2
        && format.sample_rate >= 44_100
}

/// What speakers were measured to hold when they started to play, by the name
/// of the start (see [`LowDelay::starting`]).
#[derive(Debug, Default)]
pub struct HeldAtStart(Mutex<HashMap<String, Start>>);

/// The latest start under one name that was measured.
#[derive(Debug)]
struct Start {
    /// What the speaker held, in ms.
    held_ms: f64,
    /// Whether it held as much the time before. One start says little: with
    /// the network held up just then the speaker starts with more than usual,
    /// and leaving that out of the next would silence it.
    again: bool,
}

/// One low-delay playout's surplus: what its speaker holds, as far as that is
/// known, and what of it the live edge has left out.
#[derive(Debug, Default)]
pub struct LowDelay(Mutex<Inner>);

/// [`LowDelay`]'s state.
#[derive(Debug, Default)]
struct Inner {
    /// Where what the speaker started with is to be remembered, and under
    /// what name, until it has been measured.
    start: Option<(Arc<HeldAtStart>, String)>,
    /// What the speaker holds, in ms, if known.
    holds_ms: Option<f64>,
    /// Audio left out so far, less silence added, in ms.
    left_out_ms: f64,
    /// How often what the speaker holds, or what is known of it, has changed.
    changes: u32,
    /// The most audio that came at once, in ms, once known.
    block_ms: f64,
    /// Whether what the speaker holds goes back to a measurement made in this
    /// playout.
    measured: bool,
    /// Whether what was left out was borne out by one, or given back.
    proven: bool,
    /// The correction wanted that has not been made in full yet, if any: audio
    /// to leave out, or below zero silence to add, in ms.
    wanted_ms: Option<f64>,
}

impl Inner {
    /// What the speaker needs to hold, in ms.
    fn needs_ms(&self) -> f64 {
        NEEDED_MS + (self.block_ms - NEEDED_WITH_FRAMES_MS).max(0.0)
    }

    /// Audio to leave out for the speaker to hold what it needs, or below zero
    /// silence to add, in ms: `None` if it is close enough. Of what was left
    /// out as much is given back as it lacks, but no more: a speaker that
    /// starts with less than others plays with that by itself.
    fn change_ms(&self) -> Option<f64> {
        let surplus = self.holds_ms? - self.needs_ms();
        (surplus.abs() > SLACK_MS)
            .then(|| surplus.max(-self.left_out_ms))
            .filter(|ms| *ms != 0.0)
    }

    /// See [`LowDelay::expected_ms`].
    fn expected_ms(&self) -> f64 {
        self.holds_ms.map_or_else(
            || self.needs_ms(),
            |holds_ms| holds_ms - self.wanted_ms.unwrap_or(0.0),
        )
    }
}

impl LowDelay {
    /// For a speaker that starts to play in the way `name` stands for: which
    /// one it is, over which route, and with which others. What it held the
    /// last two times is trusted for this start only, until this playout has
    /// been measured in turn.
    pub fn starting(held: &Arc<HeldAtStart>, name: String) -> Self {
        let known = held
            .0
            .lock()
            .get_mut(&name)
            .and_then(|start| std::mem::take(&mut start.again).then_some(start.held_ms));
        let mut inner = Inner {
            holds_ms: known,
            start: Some((Arc::clone(held), name)),
            ..Inner::default()
        };
        inner.wanted_ms = inner.change_ms();
        Self(Mutex::new(inner))
    }

    /// For a speaker known to hold `surplus_ms` more than it needs.
    #[cfg(test)]
    pub(crate) fn with_surplus(surplus_ms: f64) -> Self {
        let mut inner = Inner {
            holds_ms: Some(NEEDED_MS + surplus_ms),
            left_out_ms: 1000.0,
            proven: true,
            ..Inner::default()
        };
        inner.wanted_ms = inner.change_ms();
        Self(Mutex::new(inner))
    }

    /// Takes in what the speaker was measured to hold. Returns whether that is
    /// corrected now.
    pub fn measured(&self, held_ms: f64) -> bool {
        let mut inner = self.0.lock();
        inner.holds_ms = Some(held_ms);
        (inner.measured, inner.proven) = (true, true);
        inner.changes += 1;
        inner.wanted_ms = inner.change_ms();
        if let Some((held, name)) = inner.start.take() {
            // Audio that comes in blocks can have it start with up to a block
            // more, which another source may not send.
            let started_with = held_ms + inner.left_out_ms + NEEDED_MS - inner.needs_ms();
            let mut starts = held.0.lock();
            let before = starts
                .get(&name)
                .map(|start| start.held_ms)
                .filter(|before| (before - started_with).abs() <= SLACK_MS);
            let start = Start {
                held_ms: before.map_or(started_with, |before| before.min(started_with)),
                again: before.is_some(),
            };
            starts.insert(name, start);
        }
        inner.wanted_ms.is_some()
    }

    /// The speaker has begun to play afresh, or may have: it holds whatever it
    /// waited for this time, and that is not how it started.
    pub(crate) fn restarted(&self) {
        let mut inner = self.0.lock();
        *inner = Inner {
            changes: inner.changes + 1,
            block_ms: inner.block_ms,
            ..Inner::default()
        };
    }

    /// The speaker's place in the audio is no longer known: it moved to
    /// another segment, but neither by itself nor as it was told to. What it
    /// is measured to hold from now on says nothing about how it started.
    pub(super) fn lost_track(&self) {
        let mut inner = self.0.lock();
        *inner = Inner {
            changes: inner.changes + 1,
            block_ms: inner.block_ms,
            left_out_ms: inner.left_out_ms,
            proven: inner.proven,
            ..Inner::default()
        };
    }

    /// The speaker should have been measured by now. If it was not, what was
    /// left out on the word of earlier casts is given back.
    pub(super) fn prove(&self) {
        let mut inner = self.0.lock();
        if !inner.proven && inner.left_out_ms > 0.0 {
            inner.proven = true;
            inner.start = None;
            inner.wanted_ms = Some(-inner.left_out_ms);
        }
    }

    /// What the speaker holds, in ms, if known.
    pub fn holds_ms(&self) -> Option<f64> {
        self.0.lock().holds_ms
    }

    /// What the speaker is left holding, in ms, once the correction wanted has
    /// been made, or what it needs until it is known what it holds.
    pub fn expected_ms(&self) -> f64 {
        self.0.lock().expected_ms()
    }

    /// Where drift correction is to hold what the speaker holds, in ms: at
    /// what it needs, or at more where it was found with more and left so.
    /// `None` until it was measured in this playout.
    pub fn level_ms(&self) -> Option<f64> {
        let inner = self.0.lock();
        inner
            .measured
            .then(|| inner.expected_ms().max(inner.needs_ms()))
    }

    /// How often what the speaker holds, or what is known of it, has changed.
    pub fn changes(&self) -> u32 {
        self.0.lock().changes
    }

    /// What the speaker needs to hold, in ms.
    pub fn needs_ms(&self) -> f64 {
        self.0.lock().needs_ms()
    }

    /// Whether a correction is wanted that has not been made in full yet.
    pub fn correcting(&self) -> bool {
        self.0.lock().wanted_ms.is_some()
    }

    /// Of late, `block_ms` of audio come at once: just before the next the
    /// speaker is shorter by as much. A source that did so may again, so the
    /// need only grows.
    pub(super) fn comes_in_blocks(&self, block_ms: f64) {
        let mut inner = self.0.lock();
        let needed = inner.needs_ms();
        inner.block_ms = inner.block_ms.max(block_ms);
        if inner.needs_ms() > needed {
            inner.changes += 1;
            // More is needed than was thought: a surplus not made use of so
            // far stays, and only a lack is something new to correct.
            let change_ms = inner.change_ms();
            if inner.wanted_ms.is_some() || change_ms.is_some_and(|ms| ms < 0.0) {
                inner.wanted_ms = change_ms;
            }
        }
    }

    /// The correction for the live edge to make now, if one is wanted: audio
    /// to leave out, or below zero silence to add, in ms.
    pub(crate) fn take_correction(&self) -> Option<f64> {
        self.0.lock().wanted_ms
    }

    /// The live edge has made the correction it took, leaving out
    /// `left_out_ms`, or adding silence where that is below zero.
    pub(crate) fn corrected(&self, left_out_ms: f64) {
        let mut inner = self.0.lock();
        inner.left_out_ms += left_out_ms;
        inner.changes += 1;
        inner.holds_ms = inner.holds_ms.map(|ms| ms - left_out_ms);
        inner.wanted_ms = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A playout that starts as "Kitchen" does.
    fn start(held: &Arc<HeldAtStart>) -> LowDelay {
        LowDelay::starting(held, "Kitchen".to_string())
    }

    /// Makes the correction asked for to the full, and returns it.
    fn correct(playout: &LowDelay) -> Option<f64> {
        let asked = playout.take_correction()?;
        assert!(playout.correcting());
        playout.corrected(asked);
        assert!(!playout.correcting());
        Some(asked)
    }

    /// Starts that held `held` ms each, whole, one after another.
    fn started_with(held: &[f64]) -> Arc<HeldAtStart> {
        let starts = Arc::new(HeldAtStart::default());
        for &held in held {
            start(&starts).measured(held);
        }
        starts
    }

    /// A speaker is left whole until it has been measured. From then on it
    /// holds what it needs, and once it began twice with as much, its next
    /// cast does from the start.
    #[test]
    fn a_measured_surplus_is_left_out_and_remembered() {
        let starts = Arc::new(HeldAtStart::default());
        for held in [310.0, 300.0] {
            let first = start(&starts);
            assert_eq!((correct(&first), first.holds_ms()), (None, None));
            assert!(first.measured(held));
            assert_eq!(correct(&first), Some(held - 180.0));
            assert_eq!(first.holds_ms(), Some(180.0));
            assert!(!first.measured(188.0), "as it should be");
        }

        for _ in 0..3 {
            let next = start(&starts);
            assert_eq!(next.holds_ms(), Some(300.0));
            assert_eq!(correct(&next), Some(120.0));
            assert_eq!(next.holds_ms(), Some(180.0));
            assert!(!next.measured(190.0));
        }
        let other = LowDelay::starting(&starts, "Kitchen, Office".to_string());
        assert_eq!(correct(&other), None, "another start is another matter");
    }

    /// A start that held more than the one before is not gone by: the network
    /// may have been held up just then. Nor is the one before it any longer.
    #[test]
    fn a_start_unlike_the_one_before_is_not_gone_by() {
        for (held, known) in [
            (&[300.0][..], None),
            (&[650.0, 300.0], None),
            (&[300.0, 650.0], None),
            (&[300.0, 305.0, 360.0], None),
            (&[650.0, 300.0, 320.0], Some(300.0)),
        ] {
            assert_eq!(start(&started_with(held)).holds_ms(), known, "{held:?}");
        }
    }

    /// A speaker that starts with no more than it needs is never touched, nor
    /// is one that starts with less: it plays with that by itself.
    #[test]
    fn a_speaker_with_nothing_to_spare_is_left_alone() {
        let starts = Arc::new(HeldAtStart::default());
        for held in [179.0, 90.0, 209.0] {
            for _ in 0..3 {
                let playout = start(&starts);
                assert_eq!(correct(&playout), None);
                assert!(!playout.measured(held));
                assert_eq!(playout.holds_ms(), Some(held));
            }
        }
    }

    /// One that holds less than was remembered of it gets back what it lacks,
    /// but no more than was left out, and is left whole the next time.
    #[test]
    fn too_much_left_out_is_given_back_and_forgotten() {
        for (held, given_back) in [(60.0, -120.0), (-200.0, -330.0)] {
            let starts = started_with(&[510.0, 510.0]);
            let playout = start(&starts);
            assert_eq!(correct(&playout), Some(330.0));
            assert!(playout.measured(held));
            assert_eq!(correct(&playout), Some(given_back));
            assert_eq!(playout.holds_ms(), Some(held - given_back));
            assert_eq!(correct(&start(&starts)), None);
        }
    }

    /// A playout that ends before it was measured, or whose speaker began
    /// afresh, leaves nothing behind that a later start would go by.
    #[test]
    fn an_unproven_start_is_not_remembered() {
        for restarted in [false, true] {
            let starts = started_with(&[300.0, 300.0]);
            let playout = start(&starts);
            assert_eq!(correct(&playout), Some(120.0));
            if restarted {
                playout.restarted();
                assert_eq!(playout.holds_ms(), None);
                assert!(playout.measured(300.0), "its surplus is left out again");
                assert_eq!(correct(&playout), Some(120.0));
            }
            assert_eq!(correct(&start(&starts)), None, "{restarted}");
        }
    }

    /// A source that sends its audio in blocks leaves the speaker shorter by a
    /// block just before the next one, so that much is not to spare. That is
    /// known before the speaker is measured.
    #[test]
    fn a_source_that_sends_blocks_needs_more() {
        let starts = Arc::new(HeldAtStart::default());
        let playout = start(&starts);
        playout.comes_in_blocks(60.0);
        assert_eq!(correct(&playout), None);
        assert_eq!(playout.needs_ms(), 230.0);
        assert_eq!(playout.expected_ms(), 230.0, "until it is measured");
        assert!(playout.measured(300.0));
        assert_eq!(playout.expected_ms(), 230.0, "once that is corrected");
        assert_eq!(correct(&playout), Some(70.0));
        assert!(!playout.measured(236.0));
        assert_eq!(playout.level_ms(), Some(236.0));

        let next = start(&starts);
        assert!(!next.measured(200.0));
        assert_eq!(correct(&start(&starts)), None, "300 were 250 and a block");

        // One that starts to send blocks later gets back what it lacks then.
        let playout = start(&Arc::default());
        assert!(playout.measured(510.0));
        assert_eq!(playout.level_ms(), Some(180.0));
        assert_eq!(correct(&playout), Some(330.0));
        for (block_ms, given_back, level_ms) in [
            (10.0, None, 180.0),
            (30.0, None, 200.0),
            (100.0, Some(-90.0), 270.0),
            (10.0, None, 270.0),
        ] {
            playout.comes_in_blocks(block_ms);
            assert_eq!(correct(&playout), given_back, "{block_ms}");
            assert_eq!(playout.level_ms(), Some(level_ms), "{block_ms}");
        }

        let playout = start(&started_with(&[300.0, 300.0]));
        assert!(playout.correcting(), "until its blocks are known");
        playout.comes_in_blocks(110.0);
        assert_eq!(correct(&playout), None);
        assert!(!playout.correcting());
    }

    /// What a speaker is expected to hold is the level a correction brings it
    /// to, from the moment it is wanted.
    #[test]
    fn a_correction_is_expected_before_it_is_made() {
        let playout = start(&started_with(&[300.0, 300.0]));
        assert_eq!(playout.expected_ms(), 180.0);
        assert_eq!(correct(&playout), Some(120.0));
        assert_eq!(playout.expected_ms(), 180.0);

        for (held, left_with) in [(300.0, 180.0), (190.0, 190.0), (90.0, 90.0)] {
            let playout = start(&Arc::default());
            assert_eq!(playout.expected_ms(), 180.0);
            playout.measured(held);
            assert_eq!(playout.expected_ms(), left_with);
            correct(&playout);
            assert_eq!(playout.expected_ms(), left_with);

            for lose in [LowDelay::lost_track, LowDelay::restarted] {
                playout.measured(held);
                lose(&playout);
                assert_eq!(playout.expected_ms(), 180.0);
            }
        }
    }

    /// A speaker that moved to another segment, but neither by itself nor as
    /// it was told to, is measured and corrected as ever. How it started is not
    /// known from that.
    #[test]
    fn a_start_is_not_remembered_once_track_was_lost() {
        let starts = Arc::default();
        for _ in 0..3 {
            let playout = start(&starts);
            assert_eq!(correct(&playout), None);
            playout.lost_track();
            assert!(playout.measured(510.0));
            assert_eq!(correct(&playout), Some(330.0));
        }
    }

    /// What was left out on the word of earlier casts is given back if the
    /// speaker could not be measured since. Once it was, or if it was left
    /// whole, nothing is.
    #[test]
    fn what_is_not_proven_in_time_is_given_back() {
        for (lost_track, measured, given_back) in [
            (false, None, Some(-120.0)),
            (true, None, Some(-120.0)),
            (false, Some(185.0), None),
        ] {
            let playout = start(&started_with(&[300.0, 300.0]));
            assert_eq!(correct(&playout), Some(120.0));
            assert_eq!(playout.level_ms(), None, "not proven");
            if lost_track {
                playout.lost_track();
            }
            if let Some(held_ms) = measured {
                assert!(!playout.measured(held_ms));
            }
            for given_back in [given_back, None] {
                playout.prove();
                assert_eq!(correct(&playout), given_back, "{measured:?}");
            }
            // As much as it is thought to have begun with, which is not left
            // out again when blocks turn up.
            let expected_ms = match (lost_track, measured) {
                (false, None) => 300.0,
                _ => measured.unwrap_or(180.0),
            };
            assert_eq!(playout.expected_ms(), expected_ms);
            playout.comes_in_blocks(20.0);
            assert_eq!(correct(&playout), None);
        }
        let whole = start(&Arc::default());
        whole.prove();
        assert!(whole.measured(300.0), "still measured");
        assert_eq!(correct(&whole), Some(120.0));
    }

    /// What a speaker needs was found with 16-bit stereo at 48 kHz. Audio with
    /// fewer bytes to the second takes it longer.
    #[test]
    fn only_stereo_at_the_usual_rates_is_played_at_a_low_delay() {
        for (sample_rate, channels, applies) in [
            (48_000, 2, true),
            (44_100, 2, true),
            (48_000, 1, false),
            (32_000, 2, false),
        ] {
            let format = AudioFormat::new(sample_rate, channels, 16);
            assert_eq!(applies_to(AudioCodec::Pcm, &format), applies, "{format:?}");
        }
    }
}
