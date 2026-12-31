//! What is missing between the packets of a capture, by their own times.
//!
//! Windows can leave time out without a word, for instance as an app that was
//! silent starts to play: no flag is set, and the device position of a process
//! loopback is always 0. Only the time each packet was recorded at shows it. How
//! late a packet is read does not change that time, so audio that is only late
//! is not taken for lost.

use std::time::{Duration, Instant};

/// Units of 100 ns in a second, as Windows tells the time of a packet.
const TICKS_PER_SECOND: u64 = 10_000_000;

/// Follows the times of a capture's packets.
pub(crate) struct PacketTimes {
    sample_rate: u32,
    /// When the next packet begins if nothing is missing, in units of 100 ns.
    next: Option<u64>,
    /// Whether the last time was far too early.
    was_early: bool,
}

impl PacketTimes {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            next: None,
            was_early: false,
        }
    }

    /// The frames missing before a packet of `frames`, which was recorded from
    /// `time` on, in units of 100 ns. What is missing before a packet whose time
    /// is not known is told with the next one that has a time.
    ///
    /// It counts from the packet before and never from the start: the clocks of
    /// the audio and of the computer run apart. Less than half a packet is a time
    /// that is a little off, and no loss. A time that is too early by more is
    /// not believed until the next one is as well.
    pub(crate) fn lost_before(&mut self, frames: u32, time: Option<u64>) -> u32 {
        let Some(due) = self.next.or(time) else {
            return 0;
        };
        let time = time.unwrap_or(due);
        let length = u64::from(frames) * TICKS_PER_SECOND / u64::from(self.sample_rate);
        let is_early = due.saturating_sub(time) >= length / 2;
        let began = if is_early && !self.was_early {
            due
        } else {
            time
        };
        self.was_early = is_early;
        self.next = Some(began.saturating_add(length));

        let missing = began.saturating_sub(due);
        if missing < length / 2 {
            return 0;
        }
        let lost = missing.saturating_mul(u64::from(self.sample_rate)) / TICKS_PER_SECOND;
        u32::try_from(lost).unwrap_or(u32::MAX)
    }
}

/// Counts losses for the log, which a run of them must not flood.
#[derive(Default)]
pub(crate) struct LossLog {
    /// The losses and their frames since the last line.
    waiting: (u64, u64),
    last_line: Option<Instant>,
}

impl LossLog {
    pub(crate) fn note(&mut self, lost_frames: u32) {
        self.waiting.0 += 1;
        self.waiting.1 += u64::from(lost_frames);
    }

    /// The losses and their frames to write a line about at `now`: the first at
    /// once, and what follows within a second when that is over. Ask it on every
    /// wake, also without a loss, so that the end of a run is told too.
    pub(crate) fn due(&mut self, now: Instant) -> Option<(u64, u64)> {
        let is_soon = |last| now.saturating_duration_since(last) < Duration::from_secs(1);
        if self.waiting.0 == 0 || self.last_line.is_some_and(is_soon) {
            return None;
        }
        self.last_line = Some(now);
        Some(std::mem::take(&mut self.waiting))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = TICKS_PER_SECOND / 1000;
    /// Any time after the computer's start.
    const START: u64 = 7_024_915_963_465;

    /// What is lost before each packet of 10 ms, by the times they have in ms.
    fn lost(times: &[Option<u64>]) -> Vec<u32> {
        let mut packets = PacketTimes::new(48_000);
        let times = times.iter().map(|time| time.map(|ms| START + ms * MS));
        times.map(|time| packets.lost_before(480, time)).collect()
    }

    #[test]
    fn packets_that_follow_on_lose_nothing() {
        assert_eq!(lost(&[Some(0), Some(10), Some(20), Some(30)]), [0; 4]);
    }

    #[test]
    fn time_without_packets_is_lost_before_the_next_one() {
        // 220 ms from one packet to the next, and 10 of them are the first's.
        assert_eq!(lost(&[Some(0), Some(220), Some(230)]), [0, 10_080, 0]);
        assert_eq!(lost(&[Some(0), Some(20), Some(30)]), [0, 480, 0]);
    }

    #[test]
    fn a_time_that_is_a_little_off_loses_nothing() {
        let mut packets = PacketTimes::new(48_000);
        for packet in 0..1000 {
            // Up to 1 ms early and late by turns.
            let off = [0, 2 * MS, MS, 2 * MS][packet as usize % 4];
            let time = START + packet * 10 * MS + off;
            assert_eq!(packets.lost_before(480, Some(time)), 0, "{packet}");
        }
    }

    #[test]
    fn an_hour_of_clocks_that_run_apart_loses_nothing() {
        for ticks in [99_990, 100_010] {
            let mut packets = PacketTimes::new(48_000);
            let lost = (0..360_000).map(|n| packets.lost_before(480, Some(START + n * ticks)));
            assert_eq!(lost.sum::<u32>(), 0, "{ticks}");
        }
    }

    #[test]
    fn a_loss_at_a_time_not_known_is_told_with_the_next_packet() {
        assert_eq!(lost(&[None, Some(0), Some(10)]), [0; 3]);
        assert_eq!(lost(&[Some(0), None, Some(20)]), [0; 3]);
        assert_eq!(lost(&[Some(0), None, Some(120)]), [0, 0, 4800]);
    }

    #[test]
    fn a_single_time_far_too_early_loses_nothing() {
        assert_eq!(lost(&[Some(0), Some(0), Some(20)]), [0; 3]);
        let times = [900, 910, 0, 930, 0, 950, 960].map(Some);
        assert_eq!(lost(&times), [0; 7]);
        // Also when time is missing right after it.
        assert_eq!(lost(&[Some(900), Some(0), Some(1020)]), [0, 0, 4800]);
    }

    #[test]
    fn times_that_go_on_from_an_earlier_one_are_followed() {
        let times = [900, 0, 10, 20, 130].map(Some);
        assert_eq!(lost(&times), [0, 0, 0, 0, 4800]);
        assert_eq!(lost(&[Some(0); 5]), [0; 5]);
    }

    /// What is lost after a packet is counted from its own time, or from when it
    /// was due.
    #[test]
    fn a_time_is_far_too_early_from_half_a_packet_on() {
        let half = 5 * MS;
        for (early, next) in [(half - 1, 15 * MS + 1), (half, 20 * MS)] {
            let mut packets = PacketTimes::new(48_000);
            packets.lost_before(480, Some(START));
            let time = START + 10 * MS - early;
            assert_eq!(packets.lost_before(480, Some(time)), 0, "{early}");
            let time = START + next + 100 * MS;
            assert_eq!(packets.lost_before(480, Some(time)), 4800, "{early}");
        }
    }

    #[test]
    fn a_time_far_ahead_is_the_most_that_can_be_told() {
        let mut packets = PacketTimes::new(48_000);
        packets.lost_before(480, Some(START));
        assert_eq!(packets.lost_before(480, Some(u64::MAX)), u32::MAX);
        assert_eq!(packets.lost_before(480, Some(u64::MAX)), 0);
    }

    #[test]
    fn frames_are_counted_at_the_rate_of_the_capture() {
        let mut packets = PacketTimes::new(44_100);
        packets.lost_before(441, Some(START));
        assert_eq!(packets.lost_before(441, Some(START + 110 * MS)), 4410);
    }

    #[test]
    fn a_run_of_losses_is_a_line_a_second_that_leaves_none_out() {
        let (mut log, start) = (LossLog::default(), Instant::now());
        let mut lines = Vec::new();
        // One every 10 ms for 1.5 s, then none.
        for at in (0..300).map(|packet| packet * 10) {
            if at < 1500 {
                log.note(480);
            }
            let line = log.due(start + Duration::from_millis(at));
            lines.extend(line.map(|line| (at, line)));
        }
        let told = [(0, (1, 480)), (1000, (100, 48_000)), (2000, (49, 23_520))];
        assert_eq!(lines, told);
        // A flag without a loss, long after.
        log.note(0);
        assert_eq!(log.due(start + Duration::from_secs(60)), Some((1, 0)));
    }
}
