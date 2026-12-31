//! Mixes the streams of one app into one.
//!
//! A browser plays each tab in a stream of its own, and each is recorded by
//! itself. Their blocks come at different times and in different sizes.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::steady::{CHANNELS, SAMPLE_RATE};

/// How long a stream may send nothing before the others stop waiting for it.
/// Blocks are asked for every 20 ms, and core holds 200 ms, or with low delay
/// the speaker nearly as much, so this waits for a late one and still leaves the
/// rooms something to play.
const PATIENCE: Duration = Duration::from_millis(100);

/// The most that waits of one stream: what the others can be late by.
const MAX_QUEUE: usize = samples_in(PATIENCE.as_millis() as usize);

const fn samples_in(ms: usize) -> usize {
    SAMPLE_RATE as usize / 1000 * ms * CHANNELS as usize
}

#[derive(Default)]
struct Stream {
    queue: VecDeque<f32>,
    /// When it last sent something, unless it has paused since.
    heard: Option<Instant>,
}

impl Stream {
    fn is_running(&self, now: Instant) -> bool {
        self.heard
            .is_some_and(|heard| now.saturating_duration_since(heard) < PATIENCE)
    }
}

/// The streams of one app, by any number that tells them apart.
#[derive(Default)]
pub(crate) struct Mixer {
    streams: HashMap<u32, Stream>,
    /// What closed streams had left.
    left: Vec<VecDeque<f32>>,
}

impl Mixer {
    /// Takes a block of `stream`, of any size.
    pub(crate) fn push(&mut self, stream: u32, block: &[f32], now: Instant) {
        if block.is_empty() {
            return;
        }
        let stream = self.streams.entry(stream).or_default();
        stream.queue.extend(block);
        stream.heard = Some(now);
    }

    /// `stream` was paused. It is not waited for until it sends something.
    pub(crate) fn pause(&mut self, stream: u32) {
        if let Some(stream) = self.streams.get_mut(&stream) {
            stream.heard = None;
        }
    }

    /// `stream` is gone. What it sent is still played.
    pub(crate) fn close(&mut self, stream: u32) {
        if let Some(stream) = self.streams.remove(&stream) {
            self.left.push(stream.queue);
        }
    }

    /// Whether some stream marks the time.
    pub(crate) fn is_running(&self, now: Instant) -> bool {
        self.streams.values().any(|stream| stream.is_running(now))
    }

    /// Puts in `mixed` what every running stream has sent, or all that is left if
    /// none runs.
    pub(crate) fn take(&mut self, mixed: &mut Vec<f32>, now: Instant) {
        let running = self
            .streams
            .values()
            .filter(|stream| stream.is_running(now));
        let ready = running.map(|stream| stream.queue.len()).min();
        let queues = self.streams.values_mut().map(|stream| &mut stream.queue);
        let mut queues: Vec<_> = queues.chain(&mut self.left).collect();
        let longest = queues.iter().map(|queue| queue.len()).max();
        let ready = ready.or(longest).unwrap_or(0);

        mixed.clear();
        mixed.resize(ready, 0.0);
        for queue in &mut queues {
            let taken = queue.len().min(ready);
            for (mixed, sample) in mixed.iter_mut().zip(queue.drain(..taken)) {
                *mixed += sample;
            }
        }
        self.left.retain(|queue| !queue.is_empty());
        // Two outputs run on two clocks, so one stream can get ever further ahead
        // of the other.
        for stream in self.streams.values_mut() {
            let excess = stream.queue.len().saturating_sub(MAX_QUEUE);
            stream.queue.drain(..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// A mixer and what has left it, as each level and for how many ms.
    struct Rig {
        mixer: Mixer,
        start: Instant,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                mixer: Mixer::default(),
                start: Instant::now(),
            }
        }

        fn push(&mut self, stream: u32, ms: usize, level: f32, at: u32) {
            let block = vec![level; samples_in(ms)];
            self.mixer.push(stream, &block, self.start + at * MS);
        }

        fn taken(&mut self, at: u32) -> Vec<(f32, usize)> {
            let mut mixed = vec![f32::NAN];
            self.mixer.take(&mut mixed, self.start + at * MS);
            let levels = mixed.chunk_by(|one, next| one == next);
            levels
                .map(|level| (level[0], level.len() / samples_in(1)))
                .collect()
        }

        fn is_running(&self, at: u32) -> bool {
            self.mixer.is_running(self.start + at * MS)
        }
    }

    #[test]
    fn one_stream_leaves_as_it_came_and_whole() {
        let mut mixer = Mixer::default();
        let now = Instant::now();
        let block: Vec<f32> = (0..30_000).map(|n| n as f32).collect();
        for part in block.chunks(700) {
            mixer.push(1, part, now);
        }
        let mut mixed = Vec::new();
        mixer.take(&mut mixed, now);
        assert_eq!(mixed, block, "also more than 100 ms, after a late wake");
        mixer.take(&mut mixed, now);
        assert!(mixed.is_empty());
    }

    #[test]
    fn nothing_leaves_a_mixer_without_streams() {
        let mut rig = Rig::new();
        assert_eq!(rig.taken(0), []);
        assert!(!rig.is_running(0));
        rig.mixer.push(1, &[], rig.start);
        assert!(!rig.is_running(0));
    }

    #[test]
    fn running_streams_are_added_up_and_wait_for_each_other() {
        let mut rig = Rig::new();
        rig.push(1, 30, 0.1, 0);
        rig.push(2, 10, 0.2, 0);
        assert_eq!(rig.taken(0), [(0.1 + 0.2, 10)]);
        assert_eq!(rig.taken(0), []);
        rig.push(2, 15, 0.2, 20);
        assert_eq!(rig.taken(20), [(0.1 + 0.2, 15)]);
    }

    #[test]
    fn a_stream_that_sent_nothing_yet_is_not_waited_for() {
        let mut rig = Rig::new();
        rig.push(1, 10, 0.1, 0);
        rig.mixer.pause(2);
        assert_eq!(rig.taken(0), [(0.1, 10)]);
    }

    #[test]
    fn a_silent_stream_is_waited_for_no_longer_than_100_ms() {
        let mut rig = Rig::new();
        rig.push(2, 10, 0.2, 0);
        for at in (0..100).step_by(20) {
            rig.push(1, 20, 0.1, at);
        }
        assert_eq!(rig.taken(80), [(0.1 + 0.2, 10)]);
        assert_eq!(rig.taken(99), []);
        assert_eq!(rig.taken(100), [(0.1, 90)]);
        // It counts again from its next block on.
        rig.push(2, 5, 0.2, 110);
        rig.push(1, 10, 0.1, 110);
        assert_eq!(rig.taken(110), [(0.1 + 0.2, 5)]);
        assert_eq!(rig.taken(110), []);
    }

    #[test]
    fn a_paused_or_closed_stream_is_not_waited_for_and_loses_nothing() {
        for ends in [Mixer::pause, Mixer::close] {
            let mut rig = Rig::new();
            rig.push(1, 5, 0.1, 0);
            rig.push(2, 20, 0.2, 0);
            assert_eq!(rig.taken(0), [(0.1 + 0.2, 5)]);
            ends(&mut rig.mixer, 2);
            rig.push(1, 20, 0.1, 5);
            assert_eq!(rig.taken(5), [(0.1 + 0.2, 15), (0.1, 5)]);
        }
    }

    #[test]
    fn what_the_last_streams_had_left_leaves_whole() {
        for ends in [Mixer::pause, Mixer::close] {
            let mut rig = Rig::new();
            rig.push(1, 15, 0.1, 0);
            rig.push(2, 5, 0.2, 0);
            ends(&mut rig.mixer, 1);
            ends(&mut rig.mixer, 2);
            assert!(!rig.is_running(0));
            assert_eq!(rig.taken(0), [(0.1 + 0.2, 5), (0.1, 10)]);
            assert_eq!(rig.taken(0), []);
        }
    }

    #[test]
    fn a_paused_stream_that_sends_again_runs_again() {
        let mut rig = Rig::new();
        rig.push(1, 10, 0.1, 0);
        rig.mixer.pause(1);
        rig.push(1, 10, 0.1, 5);
        assert!(rig.is_running(5));
        assert!(!rig.is_running(105));
    }

    #[test]
    fn a_stream_that_runs_ahead_is_cut_at_100_ms_and_keeps_the_newest() {
        let mut rig = Rig::new();
        rig.push(1, 50, 0.1, 0);
        rig.push(1, 100, 0.3, 0);
        rig.push(2, 5, 0.2, 0);
        assert_eq!(rig.taken(0), [(0.1 + 0.2, 5)]);
        rig.mixer.close(2);
        assert_eq!(rig.taken(0), [(0.3, 100)]);
    }
}
