//! Captures one app on macOS with a Core Audio process tap, and mutes it there.
//!
//! One thread per cast opens the tap and does all that follows. Core Audio's
//! own threads only hand over the sound ([`ring`]) and tell of changes.

mod cast;
#[cfg(all(target_os = "macos", test))]
mod live;
mod ring;
mod status;
#[cfg(target_os = "macos")]
mod sys;
#[cfg(test)]
mod tone;
mod wish;

#[cfg(target_os = "macos")]
pub(crate) use macos::TapSource;
#[cfg(target_os = "macos")]
pub(crate) use sys::{audio_processes, is_available, responsible_for};
#[cfg(target_os = "macos")]
pub(crate) use wish::Wish;

#[cfg(target_os = "macos")]
mod macos {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    use objc2::rc::autoreleasepool;
    use thaumic_core::capture::{AudioSink, AudioSource, CaptureError, CaptureHandle};
    use thaumic_core::stream::AudioFormat;
    use tokio_util::sync::CancellationToken;

    use super::cast::{Cast, Taps};
    use super::sys::{self, Notices, Tap};
    use super::Wish;
    use crate::apps::App;
    use crate::steady::{CHANNELS, SAMPLE_RATE};
    use crate::thread;

    /// The longest a cast sleeps with nothing to wake it: as long as the three
    /// blocks that must stay out before silence is played in their place. A
    /// stop is seen by then too.
    const LONGEST_SLEEP: Duration = Duration::from_millis(30);

    /// The milliseconds for which the threads of casts slept on although they
    /// were to wake, past what [`Steady`](crate::steady::Steady) makes up for.
    /// For the live tests: that is the computer's doing.
    #[cfg(test)]
    pub(super) static OVERSLEPT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);

    /// The capture of one app. For one use.
    pub(crate) struct TapSource {
        app: Arc<App>,
        wish: Wish,
        started: AtomicBool,
    }

    impl TapSource {
        pub(crate) fn new(app: Arc<App>, wish: Wish) -> Self {
            Self {
                app,
                wish,
                started: AtomicBool::new(false),
            }
        }
    }

    impl AudioSource for TapSource {
        fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError> {
            if self.started.swap(true, Ordering::SeqCst) {
                return Err(CaptureError::AlreadyStarted);
            }
            let (app, wish) = (Arc::clone(&self.app), self.wish.clone());
            let ((), handle) = thread::start("tap-capture", move |cancel, opened| {
                capture(app, &wish, sink, cancel, opened)
            })?;
            Ok(handle)
        }

        fn name(&self) -> &str {
            "Core Audio process tap"
        }

        fn format(&self) -> AudioFormat {
            AudioFormat::new(SAMPLE_RATE, CHANNELS, 32)
        }
    }

    fn capture(
        app: Arc<App>,
        wish: &Wish,
        sink: Arc<dyn AudioSink>,
        cancel: &CancellationToken,
        opened: mpsc::Sender<()>,
    ) -> Result<(), CaptureError> {
        // First, so that no change after the first look is missed.
        let notices = Notices::listen()?;
        let taps = AppTaps {
            app,
            buffer: Vec::new(),
        };
        // This thread is not Cocoa's: without a pool it would keep all that
        // Cocoa hands out.
        let mut cast = autoreleasepool(|_| Cast::begin(taps, wish.join(), sink))?;
        let _ = opened.send(());
        while !cancel.is_cancelled() {
            #[cfg(test)]
            let asleep = Instant::now();
            std::thread::park_timeout(LONGEST_SLEEP);
            #[cfg(test)]
            {
                let made_up_for = LONGEST_SLEEP + crate::steady::MAX_FILL;
                let too_long = asleep.elapsed().saturating_sub(made_up_for);
                OVERSLEPT.fetch_add(too_long.as_millis() as u64, Ordering::SeqCst);
            }
            cast = autoreleasepool(|_| cast.look(notices.take(), Instant::now()))?;
        }
        Ok(())
    }

    /// The real taps on an app.
    struct AppTaps {
        app: Arc<App>,
        buffer: Vec<f32>,
    }

    impl Taps for AppTaps {
        type Tap = Tap;

        fn is_running(&self) -> bool {
            self.app.is_running()
        }

        fn processes(&self) -> Result<Vec<u32>, CaptureError> {
            self.app.sound()
        }

        fn are_playing(&self, processes: &[u32]) -> bool {
            processes.iter().any(|process| sys::has_output(*process))
        }

        fn open(&self, processes: &[u32], muted: bool) -> Result<Tap, CaptureError> {
            Tap::open(processes, muted)
        }

        fn set_processes(&self, tap: &Tap, processes: &[u32]) -> Result<(), CaptureError> {
            Ok(tap.set_processes(processes)?)
        }

        fn set_muted(&self, tap: &Tap, muted: bool) -> Result<(), CaptureError> {
            Ok(tap.set_muted(muted)?)
        }

        fn stay_silent(&self) -> bool {
            sys::taps_stay_silent()
        }

        fn revive(&self, tap: &Tap) -> Result<(), CaptureError> {
            Ok(tap.revive()?)
        }

        fn block(&self, tap: &Tap) -> Duration {
            tap.block
        }

        fn is_dead(&self, tap: &Tap) -> bool {
            tap.is_dead()
        }

        fn read(&mut self, tap: &Tap, each: impl FnMut(&[f32], Option<u64>, Instant)) {
            tap.sound.read(&mut self.buffer, each);
        }
    }
}
