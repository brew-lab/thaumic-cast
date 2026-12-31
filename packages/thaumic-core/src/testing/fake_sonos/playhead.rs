//! What a fake speaker that plays in time plays, and when.
//!
//! Any other takes a stream as fast as it comes and always says it is at
//! 0:00:05, so nothing can be measured of it. This one waits until it holds
//! [`STARTS_WITH_MS`], plays what it was sent by the clock, and waits again
//! when it has run dry. How much it holds is therefore never set, it follows
//! from what it was sent and when.
//!
//! As a Play:1 does, it gives its position in whole seconds, ahead of the
//! audio on the item it was told to play, and counted from the audio on an
//! item it moved on to by itself.
//!
//! It also notes when it plays a mark: a loud sound after quiet. A page that
//! plays one every second shows how late the speaker is.
//!
//! 16-bit stereo PCM over UPnP only. Times are in ms by the wall clock, which
//! a page has too.

use serde::Serialize;

use crate::stream::tap::WAV_HEADER_BYTES;

/// How much audio it waits for: far more than low delay leaves it.
const STARTS_WITH_MS: f64 = 415.0;
/// How far ahead of the audio it reports its position on the item it was told
/// to play.
const REPORTS_AHEAD_MS: f64 = 210.0;
/// How loud a sample is that begins a mark.
const LOUD: u16 = 10_000;
/// How long it has to have been quiet for the next one to begin another.
const QUIET_MS: f64 = 300.0;

/// What it has played of its latest stream.
#[derive(Debug, Serialize)]
pub(crate) struct Heard {
    /// How much audio it holds now, in ms.
    holds_ms: f64,
    /// How often it has run dry.
    ran_dry: u32,
    /// When it plays each mark, those it still holds included.
    marks: Vec<f64>,
}

/// Its place in the stream it was last told to play.
#[derive(Default)]
pub(super) struct Playhead {
    /// The items: the URL of each, and the audio before it, in ms.
    items: Vec<(String, f64)>,
    /// The sample rate of the last one, once its header has come.
    rate: Option<f64>,
    /// What has come of it and makes no whole header or sample yet.
    unread: Vec<u8>,
    /// Audio of all items received and played, in ms.
    received_ms: f64,
    played_ms: f64,
    /// When it would have played the stream's beginning, had it never waited;
    /// `None` while it waits.
    zero_at: Option<f64>,
    ran_dry: u32,
    /// The place of the last loud sample, in ms.
    loud_ms: f64,
    marks: Vec<f64>,
}

impl Playhead {
    /// It is told to play the stream at `uri`.
    pub fn play(&mut self, uri: &str) {
        *self = Self::default();
        self.move_on(uri);
    }

    /// The item it receives has ended, and the one at `uri` follows it.
    pub fn move_on(&mut self, uri: &str) {
        self.items.push((uri.to_string(), self.received_ms));
        self.rate = None;
        self.unread.clear();
    }

    /// More of the item has come.
    pub fn receive(&mut self, body: &[u8], now: f64) {
        self.play_to(now);
        self.unread.extend_from_slice(body);
        if self.rate.is_none() && self.unread.len() >= WAV_HEADER_BYTES as usize {
            let header: Vec<u8> = self.unread.drain(..WAV_HEADER_BYTES as usize).collect();
            let rate = [header[24], header[25], header[26], header[27]];
            self.rate = Some(f64::from(u32::from_le_bytes(rate)));
        }
        let Some(rate) = self.rate else {
            return;
        };
        let whole = self.unread.len() / 4 * 4;
        for sample in self.unread.drain(..whole).as_slice().chunks_exact(4) {
            self.received_ms += 1000.0 / rate;
            if i16::from_le_bytes([sample[0], sample[1]]).unsigned_abs() < LOUD {
                continue;
            }
            if self.received_ms - self.loud_ms > QUIET_MS {
                self.marks
                    .extend(self.zero_at.map(|zero_at| zero_at + self.received_ms));
            }
            self.loud_ms = self.received_ms;
        }
        if self.zero_at.is_none() && self.received_ms - self.played_ms >= STARTS_WITH_MS {
            self.zero_at = Some(now - self.played_ms);
        }
    }

    /// The item it plays, and its position there in whole seconds, as it
    /// reports them. `None` before the first stream.
    pub fn position(&mut self, now: f64) -> Option<(String, u64)> {
        self.play_to(now);
        let on = self
            .items
            .iter()
            .rposition(|(_, from_ms)| *from_ms <= self.played_ms)?;
        let (uri, from_ms) = &self.items[on];
        let ahead_ms = if on == 0 { REPORTS_AHEAD_MS } else { 0.0 };
        let at_ms = self.played_ms - from_ms + ahead_ms;
        Some((uri.clone(), (at_ms / 1000.0) as u64))
    }

    /// What it has played.
    pub fn heard(&mut self, now: f64) -> Heard {
        self.play_to(now);
        Heard {
            holds_ms: self.received_ms - self.played_ms,
            ran_dry: self.ran_dry,
            marks: self.marks.clone(),
        }
    }

    /// Plays on until `now`, or until it has run dry.
    fn play_to(&mut self, now: f64) {
        let Some(zero_at) = self.zero_at else {
            return;
        };
        self.played_ms = now - zero_at;
        if self.played_ms > self.received_ms {
            self.played_ms = self.received_ms;
            self.zero_at = None;
            self.ran_dry += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::create_wav_header;

    #[test]
    fn plays_what_it_was_sent_by_the_clock() {
        let ten_ms = |loud: bool| {
            let sample: i16 = if loud { 20_000 } else { 300 };
            sample.to_le_bytes().repeat(2 * 480)
        };
        let mut speaker = Playhead::default();
        // Two items of 2 s each, as they come, with a mark at 1 s and at 3 s.
        for i in 0..400 {
            let now = f64::from(i * 10);
            match i {
                0 => speaker.play("first"),
                200 => speaker.move_on("second"),
                _ => {}
            }
            let mut body = ten_ms(matches!(i, 100..=105 | 300..=305));
            if i % 200 == 0 {
                body.splice(..0, create_wav_header(48_000, 2, 16));
            }
            // In pieces that end within the header, and within a sample.
            for piece in body.chunks(21) {
                speaker.receive(piece, now);
            }
            // It began 410 ms in, and reports ahead on the first item only.
            let reports = match i {
                119 => ("first", 0),
                121 => ("first", 1),
                240 => ("first", 2),
                242 => ("second", 0),
                342 => ("second", 1),
                _ => continue,
            };
            let position = speaker.position(now).expect("a stream");
            assert_eq!((position.0.as_str(), position.1), reports, "at {now} ms");
        }
        let heard = speaker.heard(3990.0);
        assert!((heard.holds_ms - 420.0).abs() < 0.1, "{heard:?}");
        assert_eq!((heard.ran_dry, heard.marks.len()), (0, 2));
        for (mark, at) in heard.marks.iter().zip([1410.0, 3410.0]) {
            assert!((mark - at).abs() < 0.1, "{heard:?}");
        }

        // With nothing more to play it stops, and waits for as much again.
        assert_eq!(speaker.heard(9000.0).ran_dry, 1);
        speaker.receive(&ten_ms(false), 9000.0);
        let heard = speaker.heard(9100.0);
        assert!((heard.holds_ms - 10.0).abs() < 0.1, "{heard:?}");
    }
}
