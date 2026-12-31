//! What the thread of one cast does with its tap, whatever makes it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use thaumic_core::capture::{AudioSink, CaptureError};

use super::wish::Member;
use crate::steady::{Steady, CHANNELS};

/// The blocks that must stay out before the device counts as stopped: one or
/// two are late now and then on a busy Mac.
const BLOCKS_UNTIL_IDLE: u32 = 3;

/// The longest that the owners of the processes go unlooked at. Core Audio
/// tells of its own processes only. Whose they are also hangs on which apps are
/// open and in the Dock, what started a process, and what else is being cast,
/// and macOS has no notice for all of that. So up to this much of another app
/// can be heard, and a look, which asks about some hundred processes, stays rare.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// How long a cast goes on without a tap, and how often it tries for one. Core
/// Audio can be restarted, and is back after some seconds with its drivers.
const WITHOUT_TAP: Duration = Duration::from_secs(5);
const TRY_AGAIN: Duration = Duration::from_millis(250);

/// How long an app that plays may give nothing but zeros before its tap counts
/// as lost. Shorter and each rest in the music would count, longer and a loss is
/// a longer hole.
const LOST_AFTER: Duration = Duration::from_millis(250);
/// How long a tap that comes back by itself may give no whole block, be it
/// silence or blocks with their ends cut off, should it not come back after all.
/// The longest silence measured there was about 1 s, and a revival can cost
/// sound, so it must not come before that is over.
const LOST_FOR_GOOD_AFTER: Duration = Duration::from_secs(3);

/// A tap that is being lost gives blocks whose ends are zeros. This many within
/// this time are no longer the end of a sound. That state was seen to last for
/// two seconds and more, so it is not left to turn into silence by itself where
/// the tap would then stay silent.
const CUT_BLOCKS: usize = 3;
const CUT_WITHIN: Duration = Duration::from_millis(150);

/// The least time from one revival to the next, doubled while they bring
/// nothing, up to the most: an app may play silence for hours. Each cuts some
/// 35 ms out of a tap that works, and may disturb other casts: on macOS 26 one
/// had a flaw in 5 of 1300 seconds with a revival, and in none of 1300 without.
const REVIVE_AGAIN: Duration = Duration::from_secs(1);
const REVIVE_AGAIN_MOST: Duration = Duration::from_secs(8);

/// The taps on one app, as the system makes them.
pub(super) trait Taps {
    type Tap;

    /// Whether that copy of the app still runs.
    fn is_running(&self) -> bool;

    /// The Core Audio numbers of the app's processes, in order. None at all is
    /// an app that has not sounded yet.
    fn processes(&self) -> Result<Vec<u32>, CaptureError>;

    /// Whether any of `processes` has an output running.
    fn are_playing(&self, processes: &[u32]) -> bool;

    /// Makes a tap on exactly `processes` and starts it. Blocking, for as long
    /// as macOS asks the user for permission.
    fn open(&self, processes: &[u32], muted: bool) -> Result<Self::Tap, CaptureError>;

    /// Changes whom a running tap hears.
    fn set_processes(&self, tap: &Self::Tap, processes: &[u32]) -> Result<(), CaptureError>;

    /// Changes whether a running tap mutes the app on this Mac.
    fn set_muted(&self, tap: &Self::Tap, muted: bool) -> Result<(), CaptureError>;

    /// Whether a tap that has gone silent stays so until it is revived.
    fn stay_silent(&self) -> bool;

    /// Brings the sound of a tap back that has gone silent while its app plays.
    fn revive(&self, tap: &Self::Tap) -> Result<(), CaptureError>;

    /// How long one block lasts.
    fn block(&self, tap: &Self::Tap) -> Duration;

    /// Whether the tap can give no more sound. Asked only while none comes.
    fn is_dead(&self, tap: &Self::Tap) -> bool;

    /// Gives `each` every block that has come: its samples, the position of its
    /// first frame by the device's count, and when it came.
    fn read(&mut self, tap: &Self::Tap, each: impl FnMut(&[f32], Option<u64>, Instant));
}

/// What the system has told of since the last look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Told {
    /// Processes began or ceased to use Core Audio.
    pub processes: bool,
    /// Another output became the default.
    pub output: bool,
}

/// One running cast.
pub(super) struct Cast<T: Taps> {
    taps: T,
    tap: Result<T::Tap, Closed>,
    /// The processes that the tap hears.
    processes: Vec<u32>,
    /// When it was last looked up which those are.
    looked_up: Instant,
    mute: Member,
    hearing: Hearing,
}

/// There is no tap for now.
#[derive(Clone, Copy)]
struct Closed {
    since: Instant,
    tried: Instant,
}

/// What becomes of the sound.
struct Hearing {
    steady: Steady,
    /// When the last block came.
    came: Instant,
    /// Whether anything but silence has come.
    has_sounded: bool,
    health: Health,
}

/// Whether the tap still gives what its app plays. On macOS 26 it can go silent
/// for good while its blocks go on, once the app was held up for some
/// milliseconds.
struct Health {
    /// When sound last came, or the app was last seen not to play. A new tap
    /// has until its first block, whenever that comes.
    well: Option<Instant>,
    /// The same, but for sound whose end was not cut off.
    whole: Option<Instant>,
    /// When the last blocks with their ends cut off came.
    cut: Vec<Instant>,
    /// When it was last revived, and how long to leave it alone after that if
    /// no whole block has come since.
    revived: Option<Instant>,
    rest: Duration,
}

impl<T: Taps> Cast<T> {
    /// Opens the first tap. It is not muted: that waits for a sound.
    pub fn begin(taps: T, mute: Member, sink: Arc<dyn AudioSink>) -> Result<Self, CaptureError> {
        let processes = taps.processes()?;
        let tap = taps.open(&processes, false)?;
        let now = Instant::now();
        Ok(Self {
            taps,
            tap: Ok(tap),
            processes,
            looked_up: now,
            mute,
            hearing: Hearing {
                steady: Steady::new(sink, now),
                came: now,
                has_sounded: false,
                health: Health::new(),
            },
        })
    }

    /// Passes on the sound that has come, and does what has become due. To be
    /// called when any has come, and every 100 ms at least.
    pub fn look(mut self, told: Told, now: Instant) -> Result<Self, CaptureError> {
        if !self.taps.is_running() {
            return Err(CaptureError::ProcessExited);
        }
        let tap = match &self.tap {
            Ok(tap) => tap,
            Err(closed) => {
                self.hearing.steady.idle(now);
                // Nothing is muted without a tap. The next opens as is wished.
                if let Some(muted) = self.mute.due() {
                    self.mute.is_now(muted);
                }
                if now.saturating_duration_since(closed.tried) < TRY_AGAIN {
                    return Ok(self);
                }
                return self.open_again(now);
            }
        };
        let hearing = &mut self.hearing;
        let had_sounded = hearing.has_sounded;
        self.taps
            .read(tap, |data, at, came| hearing.block(data, at, came));
        if hearing.has_sounded && !had_sounded {
            self.mute.has_sounded();
        }
        // On GitHub's Macs the blocks go on while nothing plays. Nothing
        // promises that, and core wants its packets whatever the device does.
        let without = now.saturating_duration_since(hearing.came);
        let is_idle = without > self.taps.block(tap) * BLOCKS_UNTIL_IDLE;
        if is_idle {
            hearing.steady.idle(now);
        }

        if told.output || (is_idle && self.taps.is_dead(tap)) {
            log::info!("[Tap] The output has changed, opening the tap anew");
            return self.open_again(now);
        }
        if told.processes || now.saturating_duration_since(self.looked_up) >= LOOK_AGAIN {
            self.looked_up = now;
            match self.taps.processes() {
                Ok(processes) if processes != self.processes => {
                    log::debug!("[Tap] The app now sounds in {processes:?}");
                    if let Err(e) = self.taps.set_processes(tap, &processes) {
                        log::warn!("[Tap] Opening the tap anew, it keeps its processes: {e}");
                        return self.open_again(now);
                    }
                    self.processes = processes;
                }
                Ok(_) => {}
                // The tap goes on, and is found dead if that is why.
                Err(e) => log::warn!("[Tap] No list of the app's processes: {e}"),
            }
        }
        self.carry_out_mute(now)?.revive(now)
    }

    /// Revives the tap if it is lost, also before its first sound: an app that
    /// is held up while it is silent loses its tap too, and nothing but the
    /// silence shows it. Of such casts on macOS 26, 0 of 12 ever heard their app
    /// when left alone, and 16 of 16 did when revived. On macOS 15 none was lost
    /// so, but 1 tap of 1175 was silent from its start, and why is not known.
    fn revive(mut self, now: Instant) -> Result<Self, CaptureError> {
        let Ok(tap) = &self.tap else {
            return Ok(self);
        };
        let health = &mut self.hearing.health;
        if !health.is_lost(now, self.taps.stay_silent()) {
            return Ok(self);
        }
        if !self.taps.are_playing(&self.processes) {
            health.is_well(now);
            return Ok(self);
        }
        let cut = health.cut.len();
        health.is_revived(now);
        let began = Instant::now();
        let revived = self.taps.revive(tap);
        log::info!(
            "[Tap] The app plays, but silence or {cut} cut blocks came: revived the tap in {:?}",
            began.elapsed()
        );
        match revived {
            Ok(()) => Ok(self),
            Err(e) => {
                log::warn!("[Tap] Opening the tap anew, it is not revived: {e}");
                self.open_again(now)
            }
        }
    }

    fn carry_out_mute(self, now: Instant) -> Result<Self, CaptureError> {
        let (Ok(tap), Some(muted)) = (&self.tap, self.mute.due()) else {
            return Ok(self);
        };
        match self.taps.set_muted(tap, muted) {
            Ok(()) => {
                self.mute.is_now(muted);
                Ok(self)
            }
            Err(e) => {
                log::warn!("[Tap] Opening the tap anew, it keeps its mute: {e}");
                self.open_again(now)
            }
        }
    }

    /// Opens a new tap in place of this one, muted if that is wished. If macOS
    /// makes none that mutes, the cast goes on without. If it makes none at all,
    /// this is tried again for a while.
    fn open_again(mut self, now: Instant) -> Result<Self, CaptureError> {
        let since = self.tap.as_ref().err().map_or(now, |closed| closed.since);
        // Closes the old one first, so that the app is never heard by two.
        self.tap = Err(Closed { since, tried: now });
        match self.open_tap() {
            Ok(tap) => {
                self.tap = Ok(tap);
                // The new device counts from a new start.
                self.hearing.steady.idle(now);
                self.hearing.health.is_new();
                self.looked_up = now;
                Ok(self)
            }
            Err(CaptureError::NotPermitted) => Err(CaptureError::NotPermitted),
            Err(e) if now.saturating_duration_since(since) < WITHOUT_TAP => {
                log::warn!("[Tap] No new tap yet: {e}");
                Ok(self)
            }
            Err(e) => {
                log::error!("[Tap] No new tap: {e}");
                Err(CaptureError::DeviceDisconnected)
            }
        }
    }

    fn open_tap(&mut self) -> Result<T::Tap, CaptureError> {
        self.processes = self.taps.processes()?;
        let mut muted = self.mute.for_a_new_tap();
        let mut opened = self.taps.open(&self.processes, muted);
        match &opened {
            // That is no matter of the mute.
            Err(CaptureError::NotPermitted) => {}
            Err(e) if muted => {
                log::warn!("[Tap] No tap that mutes the app: {e}");
                muted = false;
                opened = self.taps.open(&self.processes, false);
                // Only now is it known that the mute was to blame.
                if opened.is_ok() {
                    self.mute.is_refused();
                }
            }
            _ => {}
        }
        if opened.is_ok() {
            self.mute.is_now(muted);
        }
        opened
    }
}

impl Hearing {
    fn block(&mut self, data: &[f32], position: Option<u64>, came: Instant) {
        self.came = came;
        self.health.well.get_or_insert(came);
        self.health.whole.get_or_insert(came);
        let sounds = data.iter().any(|sample| *sample != 0.0);
        self.has_sounded = self.has_sounded || sounds;
        if sounds {
            self.health.has_heard(data, came);
        }
        self.steady.audio(data, position, came);
    }
}

impl Health {
    fn new() -> Self {
        Self {
            well: None,
            whole: None,
            cut: Vec::new(),
            revived: None,
            rest: Duration::ZERO,
        }
    }

    fn is_new(&mut self) {
        (self.well, self.whole, self.cut) = (None, None, Vec::new());
    }

    /// Takes in a block that is not all zeros.
    fn has_heard(&mut self, data: &[f32], came: Instant) {
        self.well = Some(came);
        // One frame of zeros can be the music's own.
        let end = &data[data.len().saturating_sub(2 * usize::from(CHANNELS))..];
        if end.iter().any(|sample| *sample != 0.0) {
            self.whole = Some(came);
            self.rest = Duration::ZERO;
            return;
        }
        self.cut
            .retain(|cut| came.saturating_duration_since(*cut) <= CUT_WITHIN);
        self.cut.push(came);
    }

    /// `stays_silent`: such a tap does not come back by itself.
    fn is_lost(&self, now: Instant, stays_silent: bool) -> bool {
        let since = |then: Instant| now.saturating_duration_since(then);
        let rest = self.rest.max(REVIVE_AGAIN);
        if self.revived.is_some_and(|revived| since(revived) < rest) {
            return false;
        }
        if !stays_silent {
            return self
                .whole
                .is_some_and(|whole| since(whole) >= LOST_FOR_GOOD_AFTER);
        }
        let is_silent = self.well.is_some_and(|well| since(well) >= LOST_AFTER);
        // Cut blocks from before whole ones came again say nothing any more.
        let cut = self.cut.iter().filter(|cut| since(**cut) <= CUT_WITHIN);
        is_silent || cut.count() >= CUT_BLOCKS
    }

    fn is_well(&mut self, now: Instant) {
        (self.well, self.whole) = (Some(now), Some(now));
        self.cut.clear();
    }

    fn is_revived(&mut self, now: Instant) {
        self.rest = (self.rest * 2).clamp(REVIVE_AGAIN, REVIVE_AGAIN_MOST);
        self.revived = Some(now);
        self.cut.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::sync::Mutex;

    use thaumic_core::capture::{BufferFlags, MuteStanding, OutputMute};
    use tokio_util::sync::CancellationToken;

    use super::super::wish::Wish;
    use super::*;

    const MS: Duration = Duration::from_millis(1);
    const FRAMES: usize = 480;

    /// How the fake system behaves, and what it was asked.
    #[derive(Default)]
    struct Mac {
        has_exited: bool,
        processes: Vec<u32>,
        /// Core Audio does not tell them.
        no_list: bool,
        /// How often it was asked for them.
        looked_up: usize,
        blocks: VecDeque<(Vec<f32>, Option<u64>, Instant)>,
        is_dead: bool,
        /// Its processes have an output running.
        plays: bool,
        /// Its taps come back by themselves.
        recovers: bool,
        /// A running tap takes no change.
        keeps: bool,
        /// Why no tap that mutes can be opened, and why none at all.
        no_muted: Option<CaptureError>,
        no_tap: Option<CaptureError>,
        open: usize,
        /// The processes and the mute of each tap opened, and of each change.
        asked: Vec<(&'static str, Vec<u32>, bool)>,
    }

    #[derive(Clone)]
    struct FakeTaps(Rc<RefCell<Mac>>);

    struct FakeTap(Rc<RefCell<Mac>>);

    impl Drop for FakeTap {
        fn drop(&mut self) {
            self.0.borrow_mut().open -= 1;
        }
    }

    impl Taps for FakeTaps {
        type Tap = FakeTap;

        fn is_running(&self) -> bool {
            !self.0.borrow().has_exited
        }

        fn processes(&self) -> Result<Vec<u32>, CaptureError> {
            let mut mac = self.0.borrow_mut();
            mac.looked_up += 1;
            if mac.no_list {
                return Err(refusal());
            }
            Ok(mac.processes.clone())
        }

        fn are_playing(&self, _: &[u32]) -> bool {
            self.0.borrow().plays
        }

        fn open(&self, processes: &[u32], muted: bool) -> Result<FakeTap, CaptureError> {
            let mut mac = self.0.borrow_mut();
            mac.asked.push(("open", processes.to_vec(), muted));
            let refusal = mac.no_muted.clone().filter(|_| muted);
            if let Some(e) = refusal.or(mac.no_tap.clone()) {
                return Err(e);
            }
            assert_eq!(mac.open, 0, "the one before is closed first");
            mac.open += 1;
            mac.is_dead = false;
            Ok(FakeTap(Rc::clone(&self.0)))
        }

        fn set_processes(&self, _: &FakeTap, processes: &[u32]) -> Result<(), CaptureError> {
            let mut mac = self.0.borrow_mut();
            mac.asked.push(("hear", processes.to_vec(), false));
            mac.takes()
        }

        fn set_muted(&self, _: &FakeTap, muted: bool) -> Result<(), CaptureError> {
            let mut mac = self.0.borrow_mut();
            mac.asked.push(("mute", Vec::new(), muted));
            mac.takes()
        }

        fn stay_silent(&self) -> bool {
            !self.0.borrow().recovers
        }

        fn revive(&self, _: &FakeTap) -> Result<(), CaptureError> {
            let mut mac = self.0.borrow_mut();
            mac.asked.push(("revive", Vec::new(), false));
            mac.takes()
        }

        fn block(&self, _: &FakeTap) -> Duration {
            10 * MS
        }

        fn is_dead(&self, _: &FakeTap) -> bool {
            self.0.borrow().is_dead
        }

        fn read(&mut self, _: &FakeTap, mut each: impl FnMut(&[f32], Option<u64>, Instant)) {
            for (data, position, came) in self.0.borrow_mut().blocks.drain(..) {
                each(&data, position, came);
            }
        }
    }

    impl Mac {
        fn takes(&self) -> Result<(), CaptureError> {
            if self.keeps {
                return Err(refusal());
            }
            Ok(())
        }
    }

    fn refusal() -> CaptureError {
        CaptureError::Platform("no".into())
    }

    /// Whether each packet was silent, and the frames lost before it.
    #[derive(Default)]
    struct Sink(Mutex<Vec<(bool, u32)>>);

    impl AudioSink for Sink {
        fn push_audio(&self, _: &[f32], _: u32, _: u16, flags: BufferFlags) {
            let packet = (flags.silent, flags.lost_frames);
            self.0.lock().unwrap().push(packet);
        }
    }

    struct Rig {
        mac: Rc<RefCell<Mac>>,
        cast: Option<Cast<FakeTaps>>,
        wish: Wish,
        sink: Arc<Sink>,
        now: Instant,
    }

    impl Rig {
        fn new() -> Self {
            Self::with(Mac {
                processes: vec![1],
                ..Mac::default()
            })
            .unwrap()
        }

        fn with(mac: Mac) -> Result<Self, CaptureError> {
            let (mac, wish) = (Rc::new(RefCell::new(mac)), Wish::default());
            let sink = Arc::new(Sink::default());
            let taps = FakeTaps(Rc::clone(&mac));
            let cast = Cast::begin(taps, wish.join(), Arc::clone(&sink) as _)?;
            let now = cast.hearing.came;
            Ok(Self {
                mac,
                cast: Some(cast),
                wish,
                sink,
                now,
            })
        }

        /// Looks `after` the last time.
        fn look(&mut self, after: Duration, told: Told) -> Result<(), CaptureError> {
            self.now += after;
            let cast = self.cast.take().unwrap().look(told, self.now)?;
            self.cast = Some(cast);
            Ok(())
        }

        /// A block of `sample` that comes 10 ms after the last look, and a look.
        fn block(&mut self, sample: f32, position: Option<u64>) {
            self.block_of(vec![sample; 2 * FRAMES], position);
        }

        fn block_of(&mut self, data: Vec<f32>, position: Option<u64>) {
            let block = (data, position, self.now + 10 * MS);
            self.mac.borrow_mut().blocks.push_back(block);
            self.look(10 * MS, Told::default()).unwrap();
        }

        fn pushed(&self) -> Vec<(bool, u32)> {
            std::mem::take(&mut self.sink.0.lock().unwrap())
        }

        fn asked(&self) -> Vec<(&'static str, Vec<u32>, bool)> {
            std::mem::take(&mut self.mac.borrow_mut().asked)
        }

        /// Wishes for the mute, or for its end. Only this thread carries it
        /// out, so it is not waited for.
        fn wish(&self, muted: bool) {
            if muted {
                // Before any sound there is nothing to wait for.
                self.wish.set(true, &CancellationToken::new()).unwrap();
            } else {
                self.wish.put_back();
            }
        }

        fn standing(&self) -> MuteStanding {
            *self.wish.standing().borrow()
        }
    }

    const PROCESSES: Told = Told {
        processes: true,
        output: false,
    };
    const OUTPUT: Told = Told {
        processes: false,
        output: true,
    };

    #[test]
    fn a_tap_that_is_not_permitted_starts_nothing() {
        let mac = Mac {
            no_tap: Some(CaptureError::NotPermitted),
            ..Mac::default()
        };
        let refused = Rig::with(mac);
        assert!(matches!(refused.err(), Some(CaptureError::NotPermitted)));
    }

    #[test]
    fn sound_is_passed_on_and_a_pause_is_silence() {
        let mut rig = Rig::new();
        for n in 0..3 {
            rig.block(0.5, Some(n * 480));
        }
        assert_eq!(rig.pushed(), [(false, 0); 3]);
        rig.look(30 * MS, Told::default()).unwrap();
        assert_eq!(rig.pushed(), [], "three blocks may be late");
        for _ in 0..10 {
            rig.look(30 * MS, Told::default()).unwrap();
        }
        // 330 ms, and the last 10 are left to a block that may come now.
        let pushed = rig.pushed();
        assert_eq!(pushed[0], (false, 0), "it fades out");
        assert_eq!(pushed[1..], [(true, 0); 31]);
        // The device's count ran on, and that time is not told as lost too.
        rig.block(0.5, Some(100_000));
        assert_eq!(rig.pushed().last(), Some(&(false, 0)));
    }

    #[test]
    fn the_cast_ends_with_its_app() {
        let mut rig = Rig::new();
        rig.mac.borrow_mut().has_exited = true;
        let ended = rig.look(10 * MS, Told::default());
        assert!(matches!(ended, Err(CaptureError::ProcessExited)));
        assert_eq!(rig.mac.borrow().open, 0);
    }

    #[test]
    fn a_helper_joins_the_running_tap() {
        let mut rig = Rig::new();
        assert_eq!(rig.asked(), [("open", vec![1], false)]);
        rig.look(10 * MS, PROCESSES).unwrap();
        assert_eq!(rig.asked(), [], "nothing of it is the app's");
        for processes in [vec![1, 2], vec![2], vec![]] {
            rig.mac.borrow_mut().processes.clone_from(&processes);
            rig.look(10 * MS, PROCESSES).unwrap();
            assert_eq!(rig.asked(), [("hear", processes, false)]);
        }
    }

    /// As when an app that another started is listed as one only after it
    /// began to play. Core Audio's list is the same then.
    #[test]
    fn a_process_that_turns_out_to_be_anothers_leaves_untold() {
        let mut rig = Rig::with(Mac {
            processes: vec![1, 2],
            ..Mac::default()
        })
        .unwrap();
        rig.asked();
        rig.mac.borrow_mut().processes = vec![1];
        for _ in 0..150 {
            rig.block(0.5, None);
        }
        assert_eq!(rig.asked(), [("hear", vec![1], false)]);
        // At the start and after a second: it is some work.
        assert_eq!(rig.mac.borrow().looked_up, 2);
    }

    #[test]
    fn a_tap_that_keeps_its_processes_is_replaced() {
        let mut rig = Rig::new();
        rig.mac.borrow_mut().keeps = true;
        rig.mac.borrow_mut().processes = vec![1, 2];
        rig.asked();
        rig.look(10 * MS, PROCESSES).unwrap();
        let asked = [("hear", vec![1, 2], false), ("open", vec![1, 2], false)];
        assert_eq!(rig.asked(), asked);
        rig.look(10 * MS, PROCESSES).unwrap();
        assert_eq!(rig.asked(), []);
    }

    #[test]
    fn a_new_output_and_a_dead_tap_get_a_new_one() {
        let mut rig = Rig::new();
        rig.asked();
        rig.look(10 * MS, OUTPUT).unwrap();
        assert_eq!(rig.asked(), [("open", vec![1], false)]);
        rig.mac.borrow_mut().is_dead = true;
        rig.block(0.5, Some(0));
        assert_eq!(rig.asked(), [], "not asked while sound comes");
        rig.look(31 * MS, Told::default()).unwrap();
        assert_eq!(rig.asked(), [("open", vec![1], false)]);
        // Its device counts from its own start.
        rig.pushed();
        rig.block(0.5, Some(9_000));
        assert_eq!(rig.pushed().last(), Some(&(false, 0)));
        // Also where that could be a block lost.
        rig.look(10 * MS, OUTPUT).unwrap();
        rig.block(0.5, Some(9_960));
        assert_eq!(rig.pushed().last(), Some(&(false, 0)));
    }

    /// As when Core Audio is restarted.
    #[test]
    fn a_cast_goes_on_for_a_while_without_a_tap() {
        let mut rig = Rig::new();
        rig.block(0.5, None);
        rig.mac.borrow_mut().no_tap = Some(refusal());
        rig.look(10 * MS, OUTPUT).unwrap();
        rig.asked();
        rig.pushed();
        for _ in 0..40 {
            rig.look(100 * MS, Told::default()).unwrap();
        }
        assert_eq!(rig.asked().len(), 13, "every 300 ms");
        assert!(rig.pushed().len() > 390, "core gets its silence");
        rig.mac.borrow_mut().no_tap = None;
        rig.look(300 * MS, Told::default()).unwrap();
        assert_eq!(rig.asked(), [("open", vec![1], false)]);
        rig.pushed();
        rig.block(0.5, Some(0));
        assert_eq!(rig.pushed().last(), Some(&(false, 0)));
    }

    #[test]
    fn without_a_new_tap_the_cast_ends() {
        let mut rig = Rig::new();
        rig.mac.borrow_mut().no_tap = Some(CaptureError::NotPermitted);
        let ended = rig.look(10 * MS, OUTPUT);
        assert!(matches!(ended, Err(CaptureError::NotPermitted)));

        let mut rig = Rig::new();
        rig.mac.borrow_mut().no_tap = Some(refusal());
        rig.look(10 * MS, OUTPUT).unwrap();
        rig.look(4900 * MS, Told::default()).unwrap();
        let ended = rig.look(300 * MS, Told::default());
        assert!(matches!(ended, Err(CaptureError::DeviceDisconnected)));
    }

    #[test]
    fn a_tap_whose_processes_are_not_told_goes_on() {
        let mut rig = Rig::new();
        rig.asked();
        rig.mac.borrow_mut().no_list = true;
        rig.look(10 * MS, PROCESSES).unwrap();
        rig.block(0.5, None);
        assert_eq!(rig.asked(), []);
        // And is found dead if Core Audio is gone.
        rig.mac.borrow_mut().is_dead = true;
        rig.look(40 * MS, Told::default()).unwrap();
        assert_eq!((rig.asked(), rig.mac.borrow().open), (vec![], 0));
        rig.mac.borrow_mut().no_list = false;
        rig.look(300 * MS, Told::default()).unwrap();
        assert_eq!(rig.asked(), [("open", vec![1], false)]);
    }

    /// Then the mute was not what failed, and is not waited for.
    #[test]
    fn a_cast_that_gets_no_tap_at_all_leaves_the_mute_to_the_others() {
        let mut rig = Rig::new();
        rig.wish(true);
        rig.block(0.1, None);
        let other = rig.wish.join();
        other.has_sounded();
        other.is_now(true);
        rig.mac.borrow_mut().no_tap = Some(refusal());
        rig.look(10 * MS, OUTPUT).unwrap();
        assert_eq!(rig.standing(), MuteStanding::Kept);
        assert_eq!(other.due(), None);
        rig.look(10 * MS, Told::default()).unwrap();
        rig.wish.settle().unwrap();
        rig.mac.borrow_mut().no_tap = None;
        rig.asked();
        rig.look(300 * MS, Told::default()).unwrap();
        assert_eq!(rig.asked(), [("open", vec![1], true)]);
    }

    /// A tap that hears nothing would silence the app on the Mac and in the room.
    #[test]
    fn the_app_is_muted_only_after_its_first_sound() {
        let mut rig = Rig::new();
        rig.wish(true);
        rig.asked();
        rig.block(0.0, None);
        assert_eq!(rig.asked(), []);
        rig.block(0.1, None);
        assert_eq!(rig.asked(), [("mute", vec![], true)]);
        assert_eq!(rig.standing(), MuteStanding::Kept);
        rig.block(0.0, None);
        assert_eq!(rig.asked(), [], "a pause does not undo it");
        rig.wish(false);
        rig.look(10 * MS, Told::default()).unwrap();
        assert_eq!(rig.asked(), [("mute", vec![], false)]);
        assert_eq!(rig.standing(), MuteStanding::Off);
    }

    #[test]
    fn a_tap_that_replaces_a_muted_one_is_muted_from_its_start() {
        let mut rig = Rig::new();
        rig.wish(true);
        rig.block(0.1, None);
        rig.asked();
        rig.look(10 * MS, OUTPUT).unwrap();
        assert_eq!(rig.asked(), [("open", vec![1], true)]);
        assert_eq!(rig.standing(), MuteStanding::Kept);
    }

    #[test]
    fn a_tap_that_keeps_its_mute_is_replaced() {
        let mut rig = Rig::new();
        rig.wish(true);
        rig.mac.borrow_mut().keeps = true;
        rig.asked();
        rig.block(0.1, None);
        let asked = [("mute", vec![], true), ("open", vec![1], true)];
        assert_eq!(rig.asked(), asked);
        assert_eq!(rig.standing(), MuteStanding::Kept);
        rig.wish(false);
        rig.look(10 * MS, Told::default()).unwrap();
        let asked = [("mute", vec![], false), ("open", vec![1], false)];
        assert_eq!(rig.asked(), asked);
        assert_eq!(rig.standing(), MuteStanding::Off);
    }

    #[test]
    fn a_mute_that_macos_refuses_ends_the_wish_and_not_the_cast() {
        let mut rig = Rig::new();
        rig.wish(true);
        rig.mac.borrow_mut().keeps = true;
        rig.mac.borrow_mut().no_muted = Some(refusal());
        rig.block(0.1, None);
        assert_eq!(rig.standing(), MuteStanding::Refused);
        assert_eq!(rig.asked().last(), Some(&("open", vec![1], false)));
        rig.block(0.1, None);
        assert_eq!(rig.asked(), []);
        assert_eq!(rig.mac.borrow().open, 1);
    }

    /// How often the tap was revived, and that nothing else was asked.
    fn revived(rig: &Rig) -> usize {
        let asked = rig.asked();
        assert!(
            asked.iter().all(|(what, ..)| *what == "revive"),
            "{asked:?}"
        );
        asked.len()
    }

    /// A cast of an app that plays and has been heard.
    fn playing() -> Rig {
        let mut rig = Rig::new();
        rig.mac.borrow_mut().plays = true;
        rig.block(0.5, None);
        rig.asked();
        rig
    }

    #[test]
    fn a_tap_that_is_lost_is_revived() {
        let mut rig = playing();
        for _ in 0..24 {
            rig.block(0.0, None);
        }
        assert_eq!(revived(&rig), 0, "a rest in the music");
        rig.block(0.0, None);
        assert_eq!(revived(&rig), 1);
    }

    #[test]
    fn a_tap_that_comes_back_by_itself_is_revived_only_if_it_does_not() {
        let mut cut = vec![0.5; 2 * FRAMES];
        cut[2 * FRAMES - 4..].fill(0.0);
        // Cut blocks alone, silence alone, and the one turning into the other.
        for cut_blocks in [300, 0, 20] {
            let mut rig = playing();
            rig.mac.borrow_mut().recovers = true;
            for n in 1..=300 {
                assert_eq!(revived(&rig), 0, "{cut_blocks}, before {n}");
                if n <= cut_blocks {
                    rig.block_of(cut.clone(), None);
                } else {
                    rig.block(0.0, None);
                }
            }
            assert_eq!(revived(&rig), 1, "{cut_blocks}");
        }
        // Whole blocks in between show that it has come back.
        let mut rig = playing();
        rig.mac.borrow_mut().recovers = true;
        for _ in 0..4 {
            for _ in 0..200 {
                rig.block_of(cut.clone(), None);
            }
            rig.block(0.5, None);
        }
        assert_eq!(revived(&rig), 0);
    }

    #[test]
    fn an_app_that_plays_silence_is_revived_ever_more_rarely() {
        let mut rig = playing();
        let mut at = Vec::new();
        for n in 0..4000 {
            rig.block(0.0, None);
            if revived(&rig) > 0 {
                at.push(n);
            }
        }
        let after: Vec<_> = at.windows(2).map(|two| two[1] - two[0]).collect();
        assert_eq!(after, [100, 200, 400, 800, 800, 800, 800]);
        // Sound ends that, and the next loss is not left for as long.
        rig.block(0.5, None);
        for _ in 0..100 {
            rig.block(0.0, None);
        }
        assert_eq!(revived(&rig), 1);
    }

    /// The app is muted only once it is known to be heard.
    #[test]
    fn a_tap_that_is_lost_before_its_first_sound_is_revived() {
        // The first block only shows that there is a tap.
        for (recovers, blocks) in [(false, 26), (true, 301)] {
            let mut rig = Rig::new();
            rig.mac.borrow_mut().plays = true;
            rig.mac.borrow_mut().recovers = recovers;
            rig.wish(true);
            rig.asked();
            for _ in 1..blocks {
                rig.block(0.0, None);
            }
            assert_eq!(revived(&rig), 0, "{recovers}");
            rig.block(0.0, None);
            assert_eq!(revived(&rig), 1, "{recovers}");
            rig.block(0.5, None);
            assert_eq!(rig.asked(), [("mute", vec![], true)], "{recovers}");
        }
    }

    #[test]
    fn an_app_that_does_not_play_is_left_alone() {
        for mut rig in [playing(), Rig::new()] {
            rig.mac.borrow_mut().plays = false;
            rig.asked();
            for _ in 0..200 {
                rig.block(0.0, None);
            }
            assert_eq!(revived(&rig), 0);
        }
    }

    #[test]
    fn blocks_that_are_cut_off_again_and_again_are_a_loss() {
        let mut cut = vec![0.5; 2 * FRAMES];
        cut[2 * FRAMES - 4..].fill(0.0);
        let mut rig = playing();
        // As at the end of a sound, now and then.
        for _ in 0..5 {
            rig.block_of(cut.clone(), None);
            for _ in 0..20 {
                rig.block(0.5, None);
            }
        }
        assert_eq!(revived(&rig), 0);
        for _ in 0..3 {
            rig.block(0.5, None);
            rig.block_of(cut.clone(), None);
        }
        assert_eq!(revived(&rig), 1);
        // Where that is how the app's sound comes, it is soon left alone.
        let mut count = 0;
        for _ in 0..1600 {
            rig.block_of(cut.clone(), None);
            count += revived(&rig);
        }
        assert_eq!(count, 4, "after 1, 2, 4 and 8 s");
    }

    /// They came while the tap rested from its last revival.
    #[test]
    fn cut_blocks_from_before_whole_ones_are_forgotten() {
        let mut cut = vec![0.5; 2 * FRAMES];
        cut[2 * FRAMES - 4..].fill(0.0);
        let mut rig = playing();
        for _ in 0..6 {
            rig.block_of(cut.clone(), None);
        }
        assert_eq!(revived(&rig), 1);
        for _ in 0..200 {
            rig.block(0.5, None);
        }
        assert_eq!(revived(&rig), 0);
    }

    /// Its device takes its time to start.
    #[test]
    fn a_new_tap_is_not_lost_before_its_first_block() {
        let mut rig = playing();
        rig.look(10 * MS, OUTPUT).unwrap();
        rig.asked();
        for _ in 0..20 {
            rig.look(30 * MS, Told::default()).unwrap();
        }
        assert_eq!(revived(&rig), 0);
        for _ in 0..25 {
            rig.block(0.0, None);
        }
        assert_eq!(revived(&rig), 0);
        rig.block(0.0, None);
        assert_eq!(revived(&rig), 1);
    }

    #[test]
    fn a_tap_that_cannot_be_revived_is_replaced() {
        let mut rig = playing();
        rig.mac.borrow_mut().keeps = true;
        for _ in 0..25 {
            rig.block(0.0, None);
        }
        let asked = [("revive", vec![], false), ("open", vec![1], false)];
        assert_eq!(rig.asked(), asked);
    }
}
