//! Test tones, which of them a recording holds, and how much of it is missing.

use std::f64::consts::TAU;
use std::time::Duration;

use thaumic_core::stream::create_wav_header_with_data_size;

use crate::steady::{CHANNELS, PACKET_FRAMES, SAMPLE_RATE};

/// How loud each is played.
const AMPLITUDE: f64 = 0.25;
/// From here on a tone is there, 28 dB under the played one. Blocks lost on a
/// busy computer smear one tone over the places of others, but stay below this.
const PRESENT: f64 = 0.01;

/// The most that is put down to the computer in one recording. On GitHub's Intel
/// Mac a player, an output or a thread stands still now and then, for 1.1 s at
/// most. With the stutters around it 1.26 s were missing once, which the tenth
/// that a cast may lack covers.
const STANDSTILL: Duration = Duration::from_millis(1200);
/// How long a bit of [`gaps`] and a packet are.
const BIT: Duration = Duration::from_millis(10);

/// The tones there are, in Hz.
pub(super) const TONES: [u32; 4] = [1000, 1200, 1400, 1700];

/// How loud `hz` is in the left channel of `samples`, through a Hann window, so
/// that a loud tone does not spill into the place of another.
fn level(samples: &[f32], hz: u32) -> f64 {
    let frames = samples.len() / usize::from(CHANNELS);
    let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
    for (n, sample) in samples.iter().step_by(CHANNELS.into()).enumerate() {
        let window = 0.5 - 0.5 * (TAU * n as f64 / frames as f64).cos();
        let phase = TAU * f64::from(hz) * n as f64 / f64::from(SAMPLE_RATE);
        re += window * f64::from(*sample) * phase.cos();
        im += window * f64::from(*sample) * phase.sin();
        weight += window;
    }
    2.0 * re.hypot(im) / weight
}

/// Fails unless each whole second of `samples` holds all of `wanted` and none
/// of the other [`TONES`].
pub(super) fn assert_holds(what: &str, samples: &[f32], wanted: &[u32]) {
    assert_seconds(what, samples, wanted, wanted);
}

/// Fails unless each whole second of `samples` holds all of `wanted`, and none
/// of the [`TONES`] that are not `allowed`.
fn assert_seconds(what: &str, samples: &[f32], wanted: &[u32], allowed: &[u32]) {
    let seconds = samples.chunks_exact((SAMPLE_RATE * u32::from(CHANNELS)) as usize);
    assert!(seconds.len() > 0, "{what}: not a second of sound");
    for (n, second) in seconds.enumerate() {
        let levels = TONES.map(|hz| (hz, level(second, hz)));
        for (hz, level) in levels {
            let is_right = if level >= PRESENT {
                allowed.contains(&hz)
            } else {
                !wanted.contains(&hz)
            };
            assert!(
                is_right,
                "{what}: wants {allowed:?} Hz only, second {n} has {levels:.4?}"
            );
        }
    }
}

/// Whether all of `samples` holds `hz`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn holds(samples: &[f32], hz: u32) -> bool {
    !samples.is_empty() && level(samples, hz) >= PRESENT
}

/// How many bits of 10 ms there are in `samples`, and how many of them lack
/// `hz`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn gaps(samples: &[f32], hz: u32) -> (usize, usize) {
    let bits = samples.chunks_exact(PACKET_FRAMES * usize::from(CHANNELS));
    let lacks = |bit: &&[f32]| level(bit, hz) < AMPLITUDE / 4.0;
    (bits.len(), bits.filter(lacks).count())
}

/// Fails where a second of `cast` holds another tone than `hz`, or where much of
/// `hz` is missing, which can leave the tone audible. A tap that was lost gives
/// none, or blocks with their ends cut off.
///
/// What `on_the_mac` lacks as well, recorded for the same time, does not count,
/// up to a [`STANDSTILL`]. It is shorter where its device gave nothing. One
/// without the tone excuses nothing: its own tap may be lost.
pub(super) fn assert_whole(what: &str, cast: &[f32], hz: u32, on_the_mac: &[f32]) {
    assert_seconds(what, cast, &[], &[hz]);
    let (all, missing) = gaps(cast, hz);
    let there = gaps(on_the_mac, hz);
    println!("{what}: {hz} Hz is missing in {missing} of {all} bits, on the Mac in {there:?}");
    let excused = if holds(on_the_mac, hz) {
        (there.1 + all.saturating_sub(there.0)).min(bits_in(STANDSTILL))
    } else {
        0
    };
    let ours = missing.saturating_sub(excused);
    assert!(ours * 10 < all, "{what}: more than a tenth is missing");
}

/// Fails unless there are as many packets as come in the time that it `took`.
/// They may be fewer by what the thread that hands them on has `overslept`, up
/// to a [`STANDSTILL`]. They need not be: blocks that waited for it still come.
pub(super) fn assert_in_time(packets: usize, took: Duration, overslept: Duration) {
    // As measured: a busy Mac sleeps for longer than it is told. A cast hands
    // its silence on every 100 ms at least, so that much is on its way, and on
    // a slow runner its thread wakes as much later again.
    let least = bits_in(took.saturating_sub(overslept.min(STANDSTILL)));
    let due = least.saturating_sub(25)..=bits_in(took) + 25;
    println!("{packets} packets in {took:?}, overslept by {overslept:?}");
    assert!(due.contains(&packets), "{packets} packets, not {due:?}");
}

fn bits_in(time: Duration) -> usize {
    (time.as_millis() / BIT.as_millis()) as usize
}

/// A mono 16-bit WAV file with one tone.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn wav(hz: u32, seconds: u32) -> Vec<u8> {
    let bytes = SAMPLE_RATE * seconds * 2;
    let mut file = create_wav_header_with_data_size(SAMPLE_RATE, 1, 16, bytes).to_vec();
    for n in 0..SAMPLE_RATE * seconds {
        let turns = f64::from(hz) * f64::from(n) / f64::from(SAMPLE_RATE);
        file.extend(((AMPLITUDE * (TAU * turns).sin() * 32767.0) as i16).to_le_bytes());
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of each of `tones` at its loudness, on both channels.
    fn second(tones: &[(u32, f64)]) -> Vec<f32> {
        let sample = |n: u32| {
            let each = |(hz, loud): &(u32, f64)| {
                loud * (TAU * f64::from(*hz) * f64::from(n) / f64::from(SAMPLE_RATE)).sin()
            };
            tones.iter().map(each).sum::<f64>() as f32
        };
        (0..SAMPLE_RATE).flat_map(|n| [sample(n); 2]).collect()
    }

    fn passes(samples: &[f32], wanted: &[u32]) -> bool {
        std::panic::catch_unwind(|| assert_holds("it", samples, wanted)).is_ok()
    }

    #[test]
    fn a_tone_too_many_and_one_too_few_both_fail() {
        let both = second(&[(1000, AMPLITUDE), (1700, AMPLITUDE / 10.0)]);
        assert!(passes(&both, &[1000, 1700]));
        assert!(!passes(&both, &[1000]));
        assert!(!passes(&both, &[1000, 1400, 1700]));
        let silence = second(&[]);
        assert!(passes(&silence, &[]) && !passes(&silence, &[1000]));
    }

    #[test]
    fn one_bad_second_and_no_sound_at_all_fail() {
        let mut samples = second(&[(1000, AMPLITUDE)]);
        samples.extend(second(&[]));
        assert!(!passes(&samples, &[1000]) && !passes(&samples, &[]));
        assert!(!passes(&[], &[]));
    }

    /// Up to eight blocks lost in a second, wherever they fall.
    #[test]
    fn lost_blocks_are_not_another_tone() {
        const BLOCK: usize = 512 * 2;
        for lost in 1..=8 {
            for at in (0..80_000 - 2 * lost * BLOCK).step_by(3_554) {
                let mut samples = second(&[(1000, AMPLITUDE)]);
                for n in 0..lost {
                    let from = at + 2 * n * BLOCK;
                    samples[from..from + BLOCK].fill(0.0);
                }
                assert_holds("it", &samples, &[1000]);
            }
        }
    }

    #[test]
    fn a_wrong_rate_is_a_wrong_tone() {
        let samples: Vec<f32> = second(&[(1000, AMPLITUDE)])
            .into_iter()
            .take(88_200)
            .collect();
        let stretched: Vec<f32> = (0..96_000).map(|n| samples[n * 441 / 480]).collect();
        assert!(!passes(&stretched, &[1000]));
    }

    #[test]
    fn a_wav_file_is_as_long_as_it_says() {
        let file = wav(1000, 1);
        assert_eq!(file.len(), 44 + 96_000);
        assert_eq!(&file[40..44], &96_000u32.to_le_bytes());
    }

    /// 5.2 s of 1000 Hz, as a live test records, silent from each time to the
    /// other, in bits.
    fn recording(silent: &[(usize, usize)]) -> Vec<f32> {
        let mut samples = second(&[(1000, AMPLITUDE)]).repeat(6);
        samples.truncate(520 * 960);
        for (from, to) in silent {
            samples[from * 960..to * 960].fill(0.0);
        }
        samples
    }

    fn is_whole(cast: &[f32], on_the_mac: &[f32]) -> bool {
        std::panic::catch_unwind(|| assert_whole("it", cast, 1000, on_the_mac)).is_ok()
    }

    #[test]
    fn a_loss_of_the_casts_own_is_not_excused() {
        assert!(is_whole(&recording(&[(100, 151)]), &recording(&[])));
        assert!(!is_whole(&recording(&[(100, 152)]), &recording(&[])));
        // Nor where the Mac loses 2 s at another time.
        assert!(!is_whole(
            &recording(&[(0, 240)]),
            &recording(&[(300, 500)])
        ));
    }

    #[test]
    fn a_recording_of_the_mac_without_the_tone_excuses_nothing() {
        let lost = recording(&[(0, 520)]);
        assert!(is_whole(&recording(&[]), &lost));
        assert!(!is_whole(&recording(&[(0, 60)]), &lost));
        assert!(is_whole(&recording(&[(0, 60)]), &recording(&[(0, 60)])));
    }

    /// As where a recording can only be compared with itself.
    #[test]
    fn a_mute_that_lasts_is_not_excused_as_a_standstill() {
        let muted = |bits| recording(&[(0, bits)]);
        assert!(is_whole(&muted(171), &muted(171)));
        assert!(!is_whole(&muted(172), &muted(172)));
    }

    /// Wherever it falls, so that it can take a whole second.
    #[test]
    fn a_standstill_of_the_player_or_the_output_is_excused() {
        for from in (0..400).step_by(20) {
            let cast = recording(&[(from, from + 112)]);
            assert!(is_whole(&cast, &cast), "{from}");
            // The output gives no block for that long.
            let mut shorter = recording(&[]);
            shorter.drain(from * 960..(from + 101) * 960);
            assert!(is_whole(&cast, &shorter), "{from}");
            assert!(is_whole(&recording(&[]), &shorter), "{from}");
            assert!(passes(&shorter, &[1000]), "{from}");
        }
    }

    #[test]
    fn a_short_leak_of_another_app_is_found() {
        let both = second(&[(1000, AMPLITUDE), (1700, AMPLITUDE)]);
        for from in [0, 100, 200] {
            let mut cast = recording(&[]);
            let leak = from * 960..(from + 50) * 960;
            cast[leak.clone()].copy_from_slice(&both[..leak.len()]);
            assert!(!is_whole(&cast, &recording(&[])), "{from}");
        }
    }

    #[test]
    fn a_thread_may_oversleep_for_a_standstill_and_no_longer() {
        let is_in_time = |packets, overslept| {
            let [took, overslept] = [5120, overslept].map(Duration::from_millis);
            std::panic::catch_unwind(|| assert_in_time(packets, took, overslept)).is_ok()
        };
        assert!(is_in_time(512, 0) && is_in_time(487, 0) && !is_in_time(486, 0));
        // As measured: a sleep of 1.1 s, of which 230 ms are made up for.
        assert!(is_in_time(423, 870) && !is_in_time(423, 0));
        assert!(!is_in_time(112, 4000));
        // Two sleeps of 430 ms, of which the waiting blocks made up for most.
        assert!(is_in_time(506, 400));
        assert!(is_in_time(537, 400) && !is_in_time(538, 400));
    }

    #[test]
    fn a_hole_is_found_where_the_tone_is_missing() {
        let one = second(&[(1700, AMPLITUDE)]);
        let mut mixed = second(&[(1000, AMPLITUDE), (1700, AMPLITUDE)]);
        assert_eq!(gaps(&mixed, 1000), (100, 0));
        mixed[9600..14_400].copy_from_slice(&one[9600..14_400]);
        assert_eq!(gaps(&mixed, 1000), (100, 5));
        assert_eq!(gaps(&mixed, 1700), (100, 0));
    }
}
