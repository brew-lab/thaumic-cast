//! The mute on macOS: a wish that every tap carries out for itself.
//!
//! macOS silences an app only while a tap that asks for it is read. So there is
//! no output to follow and nothing to undo after a crash: the mute goes with
//! the tap, and the tap with our process.
//!
//! Each cast's thread changes its own tap. Here is only what they are to do,
//! and how far they are.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::Thread;
use std::time::Duration;

use thaumic_core::capture::{CaptureError, MuteStanding, OutputMute};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// How long the taps are waited for: what [`OutputMute`] allows.
const ANSWER_WITHIN: Duration = Duration::from_secs(1);

/// Whether the captured apps are to be muted on this Mac, shared by all casts.
#[derive(Clone, Default)]
pub(crate) struct Wish(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// Told of each change of the state.
    changed: Condvar,
    standing: watch::Sender<MuteStanding>,
}

#[derive(Default)]
struct State {
    muted: bool,
    /// A tap refused, which ended the wish.
    refused: bool,
    /// Taps stayed muted for longer than they were waited for.
    late: bool,
    taps: HashMap<u64, Tap>,
    /// How many taps there have been, to name the next.
    joined: u64,
}

struct Tap {
    /// The thread that carries the wish out.
    thread: Thread,
    /// Whether it is muted, `None` while its thread changes that.
    muted: Option<bool>,
    /// Whether a sound has come through it.
    has_sounded: bool,
}

impl State {
    /// Whether `tap` is to be muted. One that hears nothing would silence the app
    /// on the Mac and in the room, so only one that is known to hear its app is.
    fn wants(&self, tap: &Tap) -> bool {
        self.muted && tap.has_sounded
    }

    fn is_carried_out(&self) -> bool {
        self.taps
            .values()
            .all(|tap| tap.muted == Some(self.wants(tap)))
    }

    /// `None` while it is on its way from one to the other.
    fn standing(&self) -> Option<MuteStanding> {
        match (self.is_carried_out(), self.muted) {
            _ if self.refused => Some(MuteStanding::Refused),
            (true, true) => Some(MuteStanding::Kept),
            (true, false) => Some(MuteStanding::Off),
            (false, false) if self.late => Some(MuteStanding::StillMuted),
            _ => None,
        }
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state and tells everyone.
    fn change(&self, mut state: MutexGuard<'_, State>, change: impl FnOnce(&mut State)) {
        change(&mut state);
        if state.is_carried_out() {
            state.late = false;
        }
        if let Some(standing) = state.standing() {
            self.standing
                .send_if_modified(|shown| std::mem::replace(shown, standing) != standing);
        }
        for tap in state.taps.values() {
            if tap.muted != Some(state.wants(tap)) {
                tap.thread.unpark();
            }
        }
        self.changed.notify_all();
    }

    /// Asks for a new wish.
    fn ask(&self, state: MutexGuard<'_, State>, muted: bool) {
        self.change(state, |state| {
            (state.muted, state.refused) = (muted, false);
        });
    }

    /// Waits until the taps have done what is wished by then. Returns whether
    /// they have.
    fn wait(&self) -> bool {
        let waiting = |state: &mut State| !state.is_carried_out();
        let waited = self
            .changed
            .wait_timeout_while(self.state(), ANSWER_WITHIN, waiting);
        !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
    }
}

impl Wish {
    /// Takes in a tap that this thread is about to open, unmuted.
    pub(super) fn join(&self) -> Member {
        let mut state = self.0.state();
        state.joined += 1;
        let id = state.joined;
        self.0.change(state, |state| {
            let tap = Tap {
                thread: std::thread::current(),
                muted: Some(false),
                has_sounded: false,
            };
            state.taps.insert(id, tap);
        });
        Member {
            shared: Arc::clone(&self.0),
            id,
        }
    }
}

/// Why a [`Member`] is always found.
const JOINED: &str = "in it until dropped";

/// The part in the wish of one cast's tap, and of any it is replaced by.
pub(super) struct Member {
    shared: Arc<Shared>,
    id: u64,
}

impl Member {
    /// What the tap is to be changed to, if it is not so yet. It counts as on
    /// its way there until [`Self::is_now`].
    pub fn due(&self) -> Option<bool> {
        let state = self.shared.state();
        let tap = &state.taps[&self.id];
        let wanted = state.wants(tap);
        if tap.muted == Some(wanted) {
            return None;
        }
        self.start(state);
        Some(wanted)
    }

    /// Whether a new tap is to be muted from its start. It counts as on its way
    /// until [`Self::is_now`].
    pub fn for_a_new_tap(&self) -> bool {
        let state = self.shared.state();
        let wanted = state.wants(&state.taps[&self.id]);
        self.start(state);
        wanted
    }

    fn start(&self, mut state: MutexGuard<'_, State>) {
        state.taps.get_mut(&self.id).expect(JOINED).muted = None;
    }

    /// Notes that a sound has come through the tap. That stays so for one that
    /// replaces it, which is checked for the permission again.
    pub fn has_sounded(&self) {
        self.note(|tap| tap.has_sounded = true);
    }

    /// Notes how the tap is now.
    pub fn is_now(&self, muted: bool) {
        self.note(|tap| tap.muted = Some(muted));
    }

    /// Notes that macOS would not mute the app, which ends the wish for all.
    pub fn is_refused(&self) {
        self.shared.change(self.shared.state(), |state| {
            (state.muted, state.refused) = (false, true);
        });
    }

    fn note(&self, change: impl FnOnce(&mut Tap)) {
        self.shared.change(self.shared.state(), |state| {
            change(state.taps.get_mut(&self.id).expect(JOINED));
        });
    }
}

impl Drop for Member {
    fn drop(&mut self) {
        self.shared.change(self.shared.state(), |state| {
            state.taps.remove(&self.id);
        });
    }
}

impl OutputMute for Wish {
    fn set(&self, muted: bool, period: &CancellationToken) -> Result<(), CaptureError> {
        let shared = &self.0;
        let state = shared.state();
        // Looked at under the lock: what undoes it comes after the end of its
        // period, and so after this.
        if period.is_cancelled() {
            return Ok(());
        }
        shared.ask(state, muted);
        let done = shared.wait();
        let state = shared.state();
        if state.refused {
            return Err(CaptureError::Platform("macOS would not mute it".into()));
        }
        if done {
            return Ok(());
        }
        if state.muted {
            // Not to come after the user was told that it failed.
            shared.ask(state, false);
        } else {
            shared.change(state, |state| state.late = true);
        }
        Err(CaptureError::Platform("a tap does not answer".into()))
    }

    fn put_back(&self) {
        self.0.ask(self.0.state(), false);
    }

    fn settle(&self) -> Result<(), CaptureError> {
        if self.0.wait() {
            return Ok(());
        }
        Err(CaptureError::Platform("a tap does not answer".into()))
    }

    fn standing(&self) -> watch::Receiver<MuteStanding> {
        self.0.standing.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// A thread that carries out what is due, as a cast's does.
    struct FakeTap {
        over: Arc<AtomicBool>,
        muted: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    /// How a fake tap takes a change.
    #[derive(Clone, Copy, PartialEq)]
    enum Takes {
        It,
        Never,
        Refuses,
    }

    impl FakeTap {
        fn new(wish: &Wish, takes: Takes, has_sounded: bool) -> Self {
            let (over, muted) = (Arc::<AtomicBool>::default(), Arc::<AtomicBool>::default());
            let (wish, ends, is_muted) = (wish.clone(), Arc::clone(&over), Arc::clone(&muted));
            let (joined, ready) = std::sync::mpsc::channel();
            let thread = std::thread::spawn(move || {
                let member = wish.join();
                if has_sounded {
                    member.has_sounded();
                }
                joined.send(()).unwrap();
                while !ends.load(Ordering::SeqCst) {
                    match member.due() {
                        Some(true) if takes == Takes::Refuses => {
                            member.is_refused();
                            member.is_now(false);
                        }
                        Some(now) if takes != Takes::Never => {
                            is_muted.store(now, Ordering::SeqCst);
                            member.is_now(now);
                        }
                        _ => std::thread::park(),
                    }
                }
            });
            ready.recv().unwrap();
            Self {
                over,
                muted,
                thread: Some(thread),
            }
        }

        fn is_muted(&self) -> bool {
            self.muted.load(Ordering::SeqCst)
        }
    }

    impl Drop for FakeTap {
        fn drop(&mut self) {
            self.over.store(true, Ordering::SeqCst);
            let thread = self.thread.take().unwrap();
            thread.thread().unpark();
            thread.join().unwrap();
        }
    }

    #[test]
    fn every_tap_is_changed_before_set_returns() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let taps = [(); 2].map(|()| FakeTap::new(&wish, Takes::It, true));
        for muted in [true, false, true] {
            wish.set(muted, &period).unwrap();
            assert!(taps.iter().all(|tap| tap.is_muted() == muted));
            let standing = [MuteStanding::Off, MuteStanding::Kept][usize::from(muted)];
            assert_eq!(*wish.standing().borrow(), standing);
        }
        wish.put_back();
        wish.settle().unwrap();
        assert!(taps.iter().all(|tap| !tap.is_muted()));
        assert_eq!(*wish.standing().borrow(), MuteStanding::Off);
    }

    #[test]
    fn a_tap_is_muted_only_once_it_has_sounded() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let member = wish.join();
        wish.set(true, &period).unwrap();
        assert_eq!(*wish.standing().borrow(), MuteStanding::Kept);
        assert_eq!(member.due(), None);
        member.has_sounded();
        assert_eq!(member.due(), Some(true));
        assert_eq!(*wish.standing().borrow(), MuteStanding::Kept);
        member.is_now(true);
        assert_eq!(member.due(), None);
    }

    #[test]
    fn a_wish_of_a_period_that_is_over_does_nothing() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let tap = FakeTap::new(&wish, Takes::It, true);
        wish.put_back();
        period.cancel();
        wish.set(true, &period).unwrap();
        wish.settle().unwrap();
        assert!(!tap.is_muted());
        assert_eq!(*wish.standing().borrow(), MuteStanding::Off);
    }

    /// One tap is just being muted as another refuses.
    #[test]
    fn a_change_on_its_way_is_waited_for() {
        let wish = Wish::default();
        let member = wish.join();
        member.has_sounded();
        wish.0.ask(wish.0.state(), true);
        assert_eq!(member.due(), Some(true));
        wish.put_back();
        assert!(wish.settle().is_err());
        member.is_now(true);
        assert_eq!(member.due(), Some(false));
        member.is_now(false);
        wish.settle().unwrap();
    }

    #[test]
    fn one_refusal_ends_the_wish_for_all() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let good = FakeTap::new(&wish, Takes::It, true);
        let bad = FakeTap::new(&wish, Takes::Refuses, true);
        assert!(wish.set(true, &period).is_err());
        wish.settle().unwrap();
        assert!(!good.is_muted() && !bad.is_muted());
        assert_eq!(*wish.standing().borrow(), MuteStanding::Refused);
        // Asked again, it is tried again.
        drop(bad);
        wish.set(true, &period).unwrap();
        assert!(good.is_muted());
        assert_eq!(*wish.standing().borrow(), MuteStanding::Kept);
    }

    /// Its caller has told the user that it failed.
    #[test]
    fn a_mute_that_took_too_long_is_void() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let member = wish.join();
        member.has_sounded();
        assert!(wish.set(true, &period).is_err());
        assert_eq!(member.due(), None);
        assert_eq!(*wish.standing().borrow(), MuteStanding::Off);
    }

    #[test]
    fn an_unmute_that_takes_too_long_shows_until_it_is_done() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let member = wish.join();
        member.has_sounded();
        member.is_now(true);
        assert!(wish.set(false, &period).is_err());
        assert_eq!(*wish.standing().borrow(), MuteStanding::StillMuted);
        assert!(wish.settle().is_err());
        member.is_now(false);
        assert_eq!(*wish.standing().borrow(), MuteStanding::Off);
    }

    #[test]
    fn a_tap_that_goes_is_not_waited_for() {
        let (wish, period) = (Wish::default(), CancellationToken::new());
        let stuck = FakeTap::new(&wish, Takes::Never, true);
        drop(stuck);
        wish.set(true, &period).unwrap();
        wish.set(false, &period).unwrap();
    }

    #[test]
    fn an_undoing_on_its_way_is_not_shown_as_left_behind() {
        let wish = Wish::default();
        let member = wish.join();
        member.has_sounded();
        wish.0.ask(wish.0.state(), true);
        member.is_now(true);
        wish.put_back();
        assert_eq!(*wish.standing().borrow(), MuteStanding::Kept);
        drop(member);
        assert_eq!(*wish.standing().borrow(), MuteStanding::Off);
    }
}
