//! Hands the blocks of a tap from Core Audio's own thread to that of the cast.
//!
//! Core Audio's thread must never wait: it serves the sound of the whole
//! process. So it neither locks nor allocates here, and what finds no room is
//! dropped. The device's count shows that as lost.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::steady::{CHANNELS, SAMPLE_RATE};

/// How late the cast's thread may be: 200 ms, as on Windows
/// (`DEFAULT_BUFFER_MS`). Core holds no more than that either.
const SAMPLES: usize = SAMPLE_RATE as usize / 5 * CHANNELS as usize;
/// Room for as many blocks as that is, down to blocks of 1 ms.
const BLOCKS: usize = 200;

/// What [`Block::position`] is for a block that has none.
const NO_POSITION: u64 = u64::MAX;

/// What is known of a block besides its samples.
#[derive(Default)]
struct Block {
    samples: AtomicU32,
    position: AtomicU64,
    /// When it came, in nanoseconds after [`Ring::began`].
    came: AtomicU64,
}

/// One writer, one reader. Each counts up only what is its own, after it is
/// done with the samples.
pub(super) struct Ring {
    began: Instant,
    samples: Box<[AtomicU32]>,
    blocks: Box<[Block]>,
    /// The blocks and samples written so far.
    written: [AtomicU64; 2],
    /// The blocks and samples read so far.
    read: [AtomicU64; 2],
}

impl Default for Ring {
    fn default() -> Self {
        Self {
            began: Instant::now(),
            samples: (0..SAMPLES).map(|_| AtomicU32::default()).collect(),
            blocks: (0..BLOCKS).map(|_| Block::default()).collect(),
            written: Default::default(),
            read: Default::default(),
        }
    }
}

impl Ring {
    /// Takes a block that came at `now`. Only Core Audio's thread calls it.
    pub fn write(&self, data: &[f32], position: Option<u64>, now: Instant) {
        let [blocks, samples] = [0, 1].map(|n| self.written[n].load(Ordering::Relaxed));
        let [blocks_read, samples_read] = [0, 1].map(|n| self.read[n].load(Ordering::Acquire));
        if blocks - blocks_read >= BLOCKS as u64
            || samples - samples_read + data.len() as u64 > SAMPLES as u64
        {
            return;
        }
        for (at, sample) in (samples..).zip(data) {
            self.samples[at as usize % SAMPLES].store(sample.to_bits(), Ordering::Relaxed);
        }
        let block = &self.blocks[blocks as usize % BLOCKS];
        let came = now.saturating_duration_since(self.began).as_nanos() as u64;
        block.samples.store(data.len() as u32, Ordering::Relaxed);
        block
            .position
            .store(position.unwrap_or(NO_POSITION), Ordering::Relaxed);
        block.came.store(came, Ordering::Relaxed);
        self.written[1].store(samples + data.len() as u64, Ordering::Relaxed);
        self.written[0].store(blocks + 1, Ordering::Release);
    }

    /// Gives `each` every block that has come since the last time: its samples,
    /// its position and when it came. `buffer` is reused between calls. Only
    /// the cast's thread calls it.
    pub fn read(&self, buffer: &mut Vec<f32>, mut each: impl FnMut(&[f32], Option<u64>, Instant)) {
        let written = self.written[0].load(Ordering::Acquire);
        let [mut blocks, mut samples] = [0, 1].map(|n| self.read[n].load(Ordering::Relaxed));
        while blocks < written {
            let block = &self.blocks[blocks as usize % BLOCKS];
            let end = samples + u64::from(block.samples.load(Ordering::Relaxed));
            buffer.clear();
            buffer.extend((samples..end).map(|at| {
                f32::from_bits(self.samples[at as usize % SAMPLES].load(Ordering::Relaxed))
            }));
            let position = block.position.load(Ordering::Relaxed);
            let came = Duration::from_nanos(block.came.load(Ordering::Relaxed));
            (blocks, samples) = (blocks + 1, end);
            self.read[1].store(samples, Ordering::Release);
            self.read[0].store(blocks, Ordering::Release);
            let position = (position != NO_POSITION).then_some(position);
            each(buffer, position, self.began + came);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every block that is there, with its position.
    fn all(ring: &Ring) -> Vec<(Vec<f32>, Option<u64>)> {
        let mut all = Vec::new();
        ring.read(&mut Vec::new(), |data, position, _| {
            all.push((data.to_vec(), position));
        });
        all
    }

    #[test]
    fn blocks_come_out_as_they_went_in() {
        let ring = Ring::default();
        assert_eq!(all(&ring), []);
        let now = ring.began + Duration::from_millis(7);
        ring.write(&[1.0, 2.0], Some(0), now);
        ring.write(&[3.0], None, now);
        let mut came = Vec::new();
        let mut seen = Vec::new();
        ring.read(&mut Vec::new(), |data, position, at| {
            seen.push((data.to_vec(), position));
            came.push(at);
        });
        assert_eq!(seen, [(vec![1.0, 2.0], Some(0)), (vec![3.0], None)]);
        assert_eq!(came, [now, now]);
        assert_eq!(all(&ring), []);
    }

    #[test]
    fn what_finds_no_room_is_dropped_and_what_is_there_stays() {
        let ring = Ring::default();
        let now = Instant::now();
        let half = vec![0.5; SAMPLES / 2];
        for position in 0..3 {
            ring.write(&half, Some(position), now);
        }
        assert_eq!(all(&ring), [(half.clone(), Some(0)), (half, Some(1))]);
        for position in 0..BLOCKS as u64 + 5 {
            ring.write(&[0.5], Some(position), now);
        }
        assert_eq!(all(&ring).len(), BLOCKS);
        ring.write(&[0.25], Some(9), now);
        assert_eq!(all(&ring), [(vec![0.25], Some(9))]);
    }

    /// Both sides at once, many times round. The writer drops blocks while the
    /// reader is behind, and no block may ever hold another's samples.
    #[test]
    fn no_block_is_torn_between_two_threads() {
        let ring = Ring::default();
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut data = [0.0; 700];
                for n in 0..20_000u64 {
                    let length = 1 + (n % 700) as usize;
                    data.fill(n as f32);
                    ring.write(&data[..length], Some(n), Instant::now());
                }
                done.store(true, Ordering::Release);
            });
            let mut last = None;
            loop {
                let over = done.load(Ordering::Acquire);
                for (data, position) in all(&ring) {
                    let n = position.unwrap();
                    assert!(last < Some(n));
                    assert_eq!(data.len(), 1 + (n % 700) as usize);
                    assert!(data.iter().all(|sample| *sample == n as f32));
                    last = Some(n);
                }
                if over {
                    break;
                }
            }
            assert!(last.is_some());
        });
    }
}
