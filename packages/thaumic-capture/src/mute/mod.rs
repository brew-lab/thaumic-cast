//! Mutes this computer while its apps are cast.
//!
//! It is the output device that is muted, never an app in the volume mixer:
//! on Windows that would silence the capture too, and Windows remembers it for
//! the app's next run.
//!
//! One thread does all of it and works through a queue, to which the system's
//! notices are posted as well. It knows nothing of casts.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(target_os = "linux", test))]
mod live;
mod rules;
#[cfg(windows)]
mod windows;

use std::sync::mpsc;
use std::time::Duration;

use thaumic_core::capture::{CaptureError, MuteStanding, OutputMute};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

#[cfg(target_os = "linux")]
pub(crate) use linux::start;
use rules::{Muter, Outputs};
#[cfg(windows)]
pub(crate) use windows::start;

/// The debts of the mute, in the app's data folder.
#[cfg(any(windows, target_os = "linux"))]
const FILE: &str = "pc-mute.json";

/// How long a change of the mute is waited for. With PipeWire 1.4 the mute of an
/// output that sleeps takes half a second, and the disk has its part in it too.
const ANSWER_WITHIN: Duration = Duration::from_secs(2);

/// How long all that was asked for is waited for, and until the system has saved
/// it, which it can take two seconds to do. For quitting.
const SETTLES_WITHIN: Duration = Duration::from_secs(3);

/// What the thread is asked to do.
enum Ask {
    /// See [`OutputMute::set`].
    Set {
        muted: bool,
        /// Cancelled once it is not to be carried out any more.
        over: CancellationToken,
        done: mpsc::SyncSender<Result<(), CaptureError>>,
    },
    PutBack,
    /// Say that everything before it is done, and saved by the system.
    Settle(mpsc::SyncSender<Result<(), CaptureError>>),
    /// Something about the outputs has changed.
    Look,
    /// End the thread, which keeps a sender itself for its notices. What is still
    /// owed stays on the disk.
    End,
}

/// This computer's mute.
pub(crate) struct ComputerMute {
    asks: mpsc::Sender<Ask>,
    standing: watch::Receiver<MuteStanding>,
}

impl ComputerMute {
    /// Starts the thread. `open` makes the outputs' side of it there, and is
    /// given where to post [`Ask::Look`].
    fn start<O: Outputs>(
        open: impl FnOnce(mpsc::Sender<Ask>, watch::Sender<MuteStanding>) -> Result<Muter<O>, CaptureError>
            + Send
            + 'static,
    ) -> Result<Self, CaptureError> {
        let (asks, asked) = mpsc::channel();
        let (shown, standing) = watch::channel(MuteStanding::Off);
        let look = asks.clone();
        std::thread::Builder::new()
            .name("computer-mute".into())
            .spawn(move || match open(look, shown) {
                Ok(muter) => serve(muter, &asked),
                Err(e) => log::error!("[Mute] This computer cannot be muted: {e}"),
            })
            .map_err(|e| CaptureError::ThreadSpawn(e.to_string()))?;
        Ok(Self { asks, standing })
    }

    /// Asks the thread something and waits for the answer. Without its thread
    /// this fails at once.
    fn ask(
        &self,
        ask: impl FnOnce(mpsc::SyncSender<Result<(), CaptureError>>) -> Ask,
        within: Duration,
    ) -> Result<(), CaptureError> {
        let (done, answer) = mpsc::sync_channel(1);
        let _ = self.asks.send(ask(done));
        answer
            .recv_timeout(within)
            .unwrap_or_else(|e| Err(CaptureError::Platform(format!("the mute thread: {e}"))))
    }
}

impl Drop for ComputerMute {
    fn drop(&mut self) {
        let _ = self.asks.send(Ask::End);
    }
}

fn serve<O: Outputs>(mut muter: Muter<O>, asked: &mpsc::Receiver<Ask>) {
    let mut next = None;
    loop {
        let ask = match (next.take(), muter.unsaved_for()) {
            (Some(ask), _) => ask,
            (None, Some(left)) => match asked.recv_timeout(left) {
                Ok(ask) => ask,
                Err(_) => {
                    muter.forget_saved();
                    continue;
                }
            },
            (None, None) => match asked.recv() {
                Ok(ask) => ask,
                Err(_) => return,
            },
        };
        if matches!(ask, Ask::Look) {
            // One look sees what all the notices in a row tell of.
            next = asked.try_iter().find(|ask| !matches!(ask, Ask::Look));
        }
        match ask {
            Ask::Set { muted, over, done } => {
                let result = if over.is_cancelled() {
                    Ok(())
                } else if muted {
                    muter.mute()
                } else {
                    muter.undo()
                };
                // Nobody may be waiting any more.
                let _ = done.send(result);
            }
            Ask::PutBack => {
                if let Err(e) = muter.undo() {
                    log::warn!("[Mute] Could not unmute this computer: {e}");
                }
            }
            Ask::Settle(done) => {
                while let Some(left) = muter.unsaved_for() {
                    std::thread::sleep(left);
                    muter.forget_saved();
                }
                let _ = done.send(Ok(()));
            }
            Ask::Look => muter.look(),
            Ask::End => return,
        }
    }
}

impl OutputMute for ComputerMute {
    fn set(&self, muted: bool, period: &CancellationToken) -> Result<(), CaptureError> {
        let over = period.child_token();
        let set = |done| Ask::Set {
            muted,
            over: over.clone(),
            done,
        };
        let result = self.ask(set, ANSWER_WITHIN);
        if muted && result.is_err() {
            // It may be that it only takes longer: it is not to come after the
            // user was told that it failed. If it is under way, it is undone.
            over.cancel();
            self.put_back();
        }
        result
    }

    fn put_back(&self) {
        let _ = self.asks.send(Ask::PutBack);
    }

    fn settle(&self) -> Result<(), CaptureError> {
        self.ask(Ask::Settle, SETTLES_WITHIN)
    }

    fn standing(&self) -> watch::Receiver<MuteStanding> {
        self.standing.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::rules::tests::{copy, FakeOutputs};
    use super::rules::Record;
    use super::*;

    fn start(outputs: &FakeOutputs, dir: &tempfile::TempDir) -> ComputerMute {
        let (outputs, record) = (
            outputs.clone(),
            Record::new(dir.path().join("pc-mute.json"), copy(1)),
        );
        ComputerMute::start(move |_, shown| Ok(Muter::new(outputs, record, |_| false, shown)))
            .unwrap()
    }

    #[test]
    fn it_settles_once_the_unmute_is_saved() {
        let (outputs, dir) = (
            FakeOutputs::with(&["speakers"]),
            tempfile::tempdir().unwrap(),
        );
        outputs.desk().saves_within = Duration::from_millis(100);
        let file = dir.path().join("pc-mute.json");
        let on_disk = || std::fs::read_to_string(&file).unwrap();
        let mute = start(&outputs, &dir);
        let period = CancellationToken::new();
        mute.set(true, &period).unwrap();
        mute.set(false, &period).unwrap();
        assert!(on_disk().contains("speakers"));
        mute.settle().unwrap();
        assert_eq!(on_disk(), "[]");
        // Without that too, a little later.
        mute.set(true, &period).unwrap();
        mute.set(false, &period).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(on_disk(), "[]");
    }

    #[test]
    fn a_change_shows_before_set_returns() {
        let (outputs, dir) = (
            FakeOutputs::with(&["speakers"]),
            tempfile::tempdir().unwrap(),
        );
        let mute = start(&outputs, &dir);
        let period = CancellationToken::new();
        mute.set(true, &period).unwrap();
        assert_eq!(*mute.standing().borrow(), MuteStanding::Kept);
        assert!(outputs.desk().muted["speakers"]);
        mute.set(false, &period).unwrap();
        assert_eq!(*mute.standing().borrow(), MuteStanding::Off);
        assert!(!outputs.desk().muted["speakers"]);
    }

    #[test]
    fn a_change_asked_for_in_a_period_that_is_over_does_nothing() {
        let (outputs, dir) = (
            FakeOutputs::with(&["speakers"]),
            tempfile::tempdir().unwrap(),
        );
        let mute = start(&outputs, &dir);
        let period = CancellationToken::new();
        mute.set(true, &period).unwrap();
        mute.put_back();
        period.cancel();
        mute.set(true, &period).unwrap();
        mute.settle().unwrap();
        assert!(!outputs.desk().muted["speakers"]);
    }

    /// Its caller has told the user that it failed.
    #[test]
    fn a_mute_that_took_too_long_is_void() {
        let (outputs, dir) = (
            FakeOutputs::with(&["speakers"]),
            tempfile::tempdir().unwrap(),
        );
        let mute = start(&outputs, &dir);
        let period = CancellationToken::new();
        outputs.desk().takes = ANSWER_WITHIN * 3 / 2;
        // The first is being carried out by then, and the second is in line.
        assert!(mute.set(true, &period).is_err());
        assert!(mute.set(true, &period).is_err());
        assert!(!period.is_cancelled());
        outputs.desk().takes = Duration::ZERO;
        std::thread::sleep(ANSWER_WITHIN * 2);
        assert!(!outputs.desk().muted["speakers"]);
        mute.set(true, &period).unwrap();
        assert!(outputs.desk().muted["speakers"], "asked again");
    }

    #[test]
    fn a_notice_is_looked_into() {
        let (outputs, dir) = (
            FakeOutputs::with(&["speakers"]),
            tempfile::tempdir().unwrap(),
        );
        let mute = start(&outputs, &dir);
        mute.set(true, &CancellationToken::new()).unwrap();
        outputs.press("speakers", false);
        mute.asks.send(Ask::Look).unwrap();
        mute.settle().unwrap();
        assert_eq!(*mute.standing().borrow(), MuteStanding::Unmuted);
    }

    #[test]
    fn notices_in_a_row_are_looked_into_once() {
        let (outputs, dir) = (
            FakeOutputs::with(&["speakers"]),
            tempfile::tempdir().unwrap(),
        );
        let record = Record::new(dir.path().join("pc-mute.json"), copy(1));
        let muter = Muter::new(outputs.clone(), record, |_| false, watch::Sender::default());
        let before = outputs.desk().looks;
        let (asks, asked) = mpsc::channel();
        let (done, answer) = mpsc::sync_channel(1);
        for ask in [
            Ask::Look,
            Ask::Look,
            Ask::Look,
            Ask::Settle(done),
            Ask::Look,
            Ask::Look,
        ] {
            asks.send(ask).unwrap();
        }
        drop(asks);
        serve(muter, &asked);
        assert_eq!(outputs.desk().looks - before, 2);
        answer.recv().unwrap().unwrap();
    }

    #[test]
    fn a_thread_that_could_not_start_refuses() {
        let mute = ComputerMute::start::<FakeOutputs>(|_, _| {
            Err(CaptureError::Platform("no outputs".into()))
        })
        .unwrap();
        assert!(mute.set(true, &CancellationToken::new()).is_err());
        assert!(mute.settle().is_err());
        mute.put_back();
    }
}
