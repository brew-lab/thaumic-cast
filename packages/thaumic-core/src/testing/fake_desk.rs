//! The computer whose apps are cast, faked: its running apps, the capture of
//! each and the mute of its output.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use crate::app_cast::AppCasts;
use crate::capture::{
    AppAudio, AudioSink, AudioSource, BufferFlags, CaptureError, CaptureHandle,
    CaptureSourceFactory, CastableApp, MuteStanding, OutputMute,
};
use crate::stream::AudioFormat;

use super::fake_sonos::FakeSonosSystem;
use super::harness::TestSystem;

/// Apps to cast: two copies of one among them, and one that cannot be.
pub(crate) const APPS: &[&str] = &[
    "Spotify",
    "VLC",
    "Firefox: News",
    "Firefox: Music",
    "Admin tool",
];

/// What an app sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Sound {
    /// Packets the system flags as silent, with stale bytes in them.
    Flagged,
    /// Packets of zeros.
    Zeros,
    /// Something to hear.
    Loud,
}

/// What was done on the computer, each with the number of the next speaker
/// call, so the two logs can be put in order.
struct Log {
    fake: Arc<FakeSonosSystem>,
    done: Mutex<Vec<(usize, String)>>,
}

impl Log {
    fn note(&self, what: impl Into<String>) {
        self.done.lock().push((self.fake.next_seq(), what.into()));
    }
}

/// Waits in a blocking call while `held` is set.
fn wait_while(held: &AtomicBool) {
    let give_up = Instant::now() + Duration::from_secs(20);
    while held.load(Ordering::SeqCst) && Instant::now() < give_up {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The fake computer.
pub(crate) struct FakeDesk {
    log: Arc<Log>,
    apps: Vec<Arc<FakeApp>>,
    muted: AtomicBool,
    standing: watch::Sender<MuteStanding>,
    /// The mute is ours to undo.
    ours: AtomicBool,
    /// Muting is refused.
    pub mute_refused: AtomicBool,
    /// While set, muting and unmuting do not get to the output.
    pub hold_mute: AtomicBool,
}

impl FakeDesk {
    /// A computer that runs the apps called `names`, each with its window's
    /// title after a colon if it has one. The first word is the program: two
    /// that share it are two running copies. One of a program called `Admin`
    /// cannot be captured.
    pub fn new(fake: &Arc<FakeSonosSystem>, names: &[&str]) -> Arc<Self> {
        let log = Arc::new(Log {
            fake: Arc::clone(fake),
            done: Mutex::default(),
        });
        let program = |name: &str| {
            let word = name.split([' ', ':']).next();
            word.unwrap_or_default().to_string()
        };
        let app = |(at, name): (usize, &&str)| {
            let program_name = program(name);
            let copies = names[..=at].iter().filter(|n| program(n) == program_name);
            let blocked = program_name == "Admin";
            let (name, window_title) = match name.split_once(": ") {
                Some((name, title)) => (name, Some(title.to_string())),
                None => (*name, None),
            };
            let listed = CastableApp {
                id: format!("{program_name}:{}", copies.count()),
                remember_key: format!("{}.exe", program_name.to_lowercase()),
                name: name.to_string(),
                window_title,
                icon: None,
                blocked,
            };
            Arc::new_cyclic(|this| FakeApp {
                this: this.clone(),
                listed,
                log: Arc::clone(&log),
                refusal: Mutex::default(),
                hold_open: AtomicBool::new(false),
                opened: AtomicUsize::new(0),
                hold_start: AtomicBool::new(false),
                started: AtomicUsize::new(0),
                sound: AtomicU8::new(Sound::Loud as u8),
                errors: Mutex::default(),
                capturing: AtomicBool::new(false),
            })
        };
        Arc::new(Self {
            apps: names.iter().enumerate().map(app).collect(),
            log,
            muted: AtomicBool::new(false),
            standing: watch::Sender::default(),
            ours: AtomicBool::new(false),
            mute_refused: AtomicBool::new(false),
            hold_mute: AtomicBool::new(false),
        })
    }

    /// The casts of `sys`, with this computer to cast from.
    pub fn app_casts(self: &Arc<Self>, sys: &TestSystem) -> Arc<AppCasts> {
        AppCasts::new(
            &sys.services,
            Arc::clone(&sys.app_state.config),
            Arc::clone(self) as _,
            Arc::clone(self) as _,
        )
    }

    /// The app listed under `id`, such as `Spotify:1`.
    pub fn app(&self, id: &str) -> &Arc<FakeApp> {
        let app = self.apps.iter().find(|app| app.listed.id == id);
        app.expect("an app of this computer")
    }

    /// Whether any app is being captured.
    pub fn is_capturing(&self) -> bool {
        self.apps.iter().any(|app| app.is_capturing())
    }

    /// Someone mutes or unmutes the computer by hand.
    pub fn press_mute_key(&self, muted: bool) {
        self.ours.store(false, Ordering::SeqCst);
        self.muted.store(muted, Ordering::SeqCst);
        if !muted {
            self.end_mute(MuteStanding::Unmuted);
        }
    }

    /// The output changes to one that will not be muted.
    pub fn use_unmutable_output(&self) {
        self.ours.store(false, Ordering::SeqCst);
        self.muted.store(false, Ordering::SeqCst);
        self.end_mute(MuteStanding::Refused);
    }

    fn end_mute(&self, how: MuteStanding) {
        self.standing.send_if_modified(|standing| {
            let kept = *standing == MuteStanding::Kept;
            if kept {
                *standing = how;
            }
            kept
        });
    }

    fn undo_mute(&self) {
        if self.mute_refused.load(Ordering::SeqCst) && self.ours.load(Ordering::SeqCst) {
            self.standing.send_replace(MuteStanding::StillMuted);
            return;
        }
        if self.ours.swap(false, Ordering::SeqCst) {
            self.muted.store(false, Ordering::SeqCst);
        }
        self.standing.send_replace(MuteStanding::Off);
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::SeqCst)
    }

    /// The number of the next speaker call when `what` was first done here.
    pub fn first(&self, what: &str) -> Option<usize> {
        let done = self.log.done.lock();
        done.iter().find(|(_, did)| did == what).map(|(at, _)| *at)
    }

    /// Everything done here, in order.
    pub fn done(&self) -> Vec<String> {
        let done = self.log.done.lock();
        done.iter().map(|(_, did)| did.clone()).collect()
    }

    /// What was done to the mute, in order.
    pub fn mute_calls(&self) -> Vec<String> {
        let mut done = self.done();
        done.retain(|did| ["muted", "unmuted", "put back"].contains(&did.as_str()));
        done
    }
}

impl AppAudio for FakeDesk {
    fn list(&self) -> Result<Vec<CastableApp>, CaptureError> {
        let running = self.apps.iter().filter(|app| !app.has_exited());
        Ok(running.map(|app| app.listed.clone()).collect())
    }

    fn open(&self, id: &str) -> Result<Arc<dyn AudioSource>, CaptureError> {
        let app = self.app(id);
        app.opened.fetch_add(1, Ordering::SeqCst);
        wait_while(&app.hold_open);
        if app.listed.blocked {
            return Err(CaptureError::AccessDenied);
        }
        match app.refusal.lock().clone() {
            Some(error) => Err(error),
            None => Ok(Arc::clone(app) as _),
        }
    }
}

impl OutputMute for FakeDesk {
    fn set(&self, muted: bool, period: &CancellationToken) -> Result<(), CaptureError> {
        wait_while(&self.hold_mute);
        if period.is_cancelled() {
            return Ok(());
        }
        if self.mute_refused.load(Ordering::SeqCst) {
            if !muted {
                self.undo_mute();
            }
            return Err(CaptureError::Platform("refused".into()));
        }
        self.log.note(if muted { "muted" } else { "unmuted" });
        if !muted {
            self.undo_mute();
        } else {
            if !self.muted.swap(true, Ordering::SeqCst) {
                self.ours.store(true, Ordering::SeqCst);
            }
            self.standing.send_replace(MuteStanding::Kept);
        }
        Ok(())
    }

    fn put_back(&self) {
        self.log.note("put back");
        self.undo_mute();
    }

    fn settle(&self) -> Result<(), CaptureError> {
        self.log.note("settled");
        Ok(())
    }

    fn standing(&self) -> watch::Receiver<MuteStanding> {
        self.standing.subscribe()
    }
}

/// One of the computer's apps.
pub(crate) struct FakeApp {
    this: Weak<Self>,
    listed: CastableApp,
    log: Arc<Log>,
    /// What opening it answers instead of a source.
    refusal: Mutex<Option<CaptureError>>,
    /// While set, opening it does not return.
    pub hold_open: AtomicBool,
    /// How many times it was opened.
    pub opened: AtomicUsize,
    /// While set, starting its capture does not return.
    pub hold_start: AtomicBool,
    /// How many times its capture was started.
    pub started: AtomicUsize,
    sound: AtomicU8,
    errors: Mutex<Option<mpsc::Sender<CaptureError>>>,
    capturing: AtomicBool,
}

impl FakeApp {
    pub fn play(&self, sound: Sound) {
        self.sound.store(sound as u8, Ordering::SeqCst);
    }

    pub fn refuse_open(&self, error: CaptureError) {
        *self.refusal.lock() = Some(error);
    }

    /// Ends the capture under way as `error`, or without a word.
    pub fn end_capture(&self, error: Option<CaptureError>) {
        let sender = self.errors.lock().take().expect("a capture under way");
        if let Some(error) = error {
            sender.try_send(error).expect("room for one error");
        }
    }

    /// The app's process exits: its capture ends and it cannot be opened.
    pub fn exit(&self) {
        self.refuse_open(CaptureError::AppGone);
        self.end_capture(Some(CaptureError::ProcessExited));
    }

    fn has_exited(&self) -> bool {
        matches!(*self.refusal.lock(), Some(CaptureError::AppGone))
    }

    /// A copy of the app that has exited runs again.
    pub fn run_again(&self) {
        *self.refusal.lock() = None;
    }

    pub fn is_capturing(&self) -> bool {
        self.capturing.load(Ordering::SeqCst)
    }
}

impl AudioSource for FakeApp {
    fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError> {
        self.started.fetch_add(1, Ordering::SeqCst);
        wait_while(&self.hold_start);
        let (errors, error_rx) = mpsc::channel(1);
        *self.errors.lock() = Some(errors);
        self.capturing.store(true, Ordering::SeqCst);
        let cancel = CancellationToken::new();
        let (app, stop) = (self.this.upgrade().expect("the app"), cancel.clone());
        let thread = std::thread::spawn(move || {
            // 10 ms of stereo at 48 kHz.
            let (loud, zeros) = ([0.25; 960], [0.0; 960]);
            while !stop.is_cancelled() {
                let sound = app.sound.load(Ordering::SeqCst);
                let flags = BufferFlags {
                    silent: sound == Sound::Flagged as u8,
                    ..BufferFlags::default()
                };
                let zero = sound == Sound::Zeros as u8;
                sink.push_audio(if zero { &zeros } else { &loud }, 480, 2, flags);
                std::thread::sleep(Duration::from_millis(10));
            }
            app.log.note(format!("{} stopped", app.listed.name));
            app.capturing.store(false, Ordering::SeqCst);
        });
        Ok(CaptureHandle::new(error_rx, cancel, thread))
    }

    fn name(&self) -> &str {
        "Fake app capture"
    }

    fn format(&self) -> AudioFormat {
        AudioFormat::new(48_000, 2, 32)
    }
}

/// The app as the browser that a client has captured whole.
impl CaptureSourceFactory for FakeApp {
    fn available(&self) -> bool {
        true
    }

    fn create_source(&self, _browser: &'static str) -> Result<Arc<dyn AudioSource>, CaptureError> {
        Ok(self.this.upgrade().expect("the app"))
    }
}
