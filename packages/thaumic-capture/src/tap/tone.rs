//! Test tones, and which of them a recording holds.

use std::f64::consts::TAU;

use thaumic_core::stream::create_wav_header_with_data_size;

use crate::steady::{CHANNELS, PACKET_FRAMES, SAMPLE_RATE};

/// How loud each is played.
const AMPLITUDE: f64 = 0.25;
/// From here on a tone is there, 28 dB under the played one. Blocks lost on a
/// busy computer smear one tone over the places of others, but stay below this.
const PRESENT: f64 = 0.01;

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
    let seconds = samples.chunks_exact((SAMPLE_RATE * u32::from(CHANNELS)) as usize);
    assert!(seconds.len() > 0, "{what}: not a second of sound");
    for (n, second) in seconds.enumerate() {
        let levels = TONES.map(|hz| (hz, level(second, hz)));
        for (hz, level) in levels {
            let is_right = (level >= PRESENT) == wanted.contains(&hz);
            assert!(
                is_right,
                "{what}: wants {wanted:?} Hz only, second {n} has {levels:.4?}"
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
