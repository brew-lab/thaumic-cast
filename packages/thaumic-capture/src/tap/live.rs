//! Tries the capture and the mute on a real Mac, with real apps that play test
//! tones. `live/macos.sh` prepares one of GitHub's runners and runs each test
//! in a process of its own: the list of open apps does not move on in a program
//! whose main thread runs no loop, so apps are opened before it is first read.
//!
//! They change the sound output and depend on a permission that is written into
//! the system, so they refuse to run on anybody's own Mac.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use objc2_core_audio::*;
use objc2_foundation::{NSArray, NSString, NSUUID};
use thaumic_core::capture::{AudioSink, BufferFlags, CaptureError, CaptureHandle, MuteStanding};
use tokio_util::sync::CancellationToken;

use super::ring::Ring;
use super::sys::{
    audio_processes, create_device, dictionary, objects, set, set_rate, text, Io, Tap, STARTED,
};
use super::tone::{assert_holds, gaps, holds, wav};
use crate::steady::Steady;
use crate::{this_mac, ThisComputer};

/// An output that gives back what it is given, as its own input.
const BLACKHOLE: &str = "BlackHole 2ch";
/// Names the app to the process that is to be killed.
const HOLDS: &str = "THAUMIC_TEST_HOLDS";

const SECOND: Duration = Duration::from_secs(1);
/// What a change may take until all of it is heard.
const SETTLED: Duration = SECOND;
/// More than any app here needs to start and to play.
const PATIENCE: Duration = Duration::from_secs(40);

/// `GITHUB_ACTIONS` alone would let a self-hosted runner through, which is on
/// somebody's Mac.
fn refuse_elsewhere() {
    for (name, wanted) in [
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
        ("RUNNER_OS", "macOS"),
        ("HOME", "/Users/runner"),
    ] {
        let is = std::env::var(name);
        let is = is.as_deref().unwrap_or_default();
        assert_eq!(is, wanted, "{name}: this runs on GitHub's own Macs only");
    }
}

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let began = Instant::now();
    while !is_so() {
        assert!(began.elapsed() < PATIENCE, "in vain: {what}");
        sleep(Duration::from_millis(50));
    }
}

fn run(program: &str, args: &[&str]) {
    let status = Command::new(program).args(args).status().unwrap();
    assert!(status.success(), "{program} {args:?}: {status}");
}

/// A Mac whose output is BlackHole, and the apps that play on it.
struct Stage {
    dir: PathBuf,
    output: AudioObjectID,
}

impl Stage {
    fn new() -> Self {
        refuse_elsewhere();
        let _ = env_logger::builder()
            .filter_module("thaumic_capture", log::LevelFilter::Debug)
            .format_timestamp_millis()
            .try_init();
        let output = blackhole();
        set_rate(output, 48_000.0).unwrap();
        set_default_output(output);
        let dir = std::env::temp_dir().join(format!("thaumic-tap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir, output }
    }

    /// A command that plays `hz`.
    fn tone(&self, hz: u32, seconds: u32) -> String {
        let file = self.dir.join(format!("{hz}-{seconds}.wav"));
        std::fs::write(&file, wav(hz, seconds)).unwrap();
        format!("/usr/bin/afplay {}", file.display())
    }

    /// Opens a real app that runs `commands`. So its sound is always a
    /// helper's.
    fn app(&self, name: &str, commands: &str) {
        let app = self.dir.join(format!("{name}.app"));
        let app = app.to_str().unwrap();
        let script = format!("do shell script \"{commands}\"");
        run("/usr/bin/osacompile", &["-o", app, "-e", &script]);
        // Not with `open`: it would count as an app of its own for macOS, and so
        // be asked about the microphone, as BlackHole has an input too. Nobody
        // answers, and until then nothing sounds.
        // And from a shell that ends, or it would be a child of ours, which the
        // list leaves out.
        run(
            "/bin/sh",
            &["-c", &format!("{app}/Contents/MacOS/applet &")],
        );
        // The list of open apps is read once, so the app must be in it by then.
        let folder = self.dir.file_name().unwrap().to_str().unwrap();
        let its_path = format!("{folder}/{name}.app");
        until("the app among the open ones", || {
            let open = Command::new("/usr/bin/lsappinfo").arg("list").output();
            String::from_utf8_lossy(&open.unwrap().stdout).contains(&its_path)
        });
    }

    /// Holds up what plays `hz` for 50 ms, as a busy Mac does.
    fn hold_up(&self, hz: u32) {
        let player = format!("afplay {}/{hz}-", self.dir.display());
        run("/usr/bin/pkill", &["-STOP", "-f", &player]);
        sleep(SECOND / 20);
        run("/usr/bin/pkill", &["-CONT", "-f", &player]);
    }

    /// Ends the app `name` as a crash would. What it runs goes on.
    fn quit(&self, name: &str) {
        let app = self.dir.join(format!("{name}.app"));
        run("/usr/bin/pkill", &["-KILL", "-f", app.to_str().unwrap()]);
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // The apps and the players have this folder in their command line.
        let dir = self.dir.to_str().unwrap();
        let _ = Command::new("/usr/bin/pkill").args(["-f", dir]).status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// BlackHole's number, which is another one each time Core Audio starts.
fn blackhole() -> AudioObjectID {
    let mut found = None;
    // Core Audio may have just been started, and loads its drivers.
    until("BlackHole", || {
        let devices = objects(kAudioHardwarePropertyDevices).unwrap_or_default();
        found = devices.into_iter().find(|device| {
            text(*device, kAudioObjectPropertyName).is_ok_and(|name| name == BLACKHOLE)
        });
        found.is_some()
    });
    found.unwrap()
}

fn set_default_output(device: AudioObjectID) {
    let system = kAudioObjectSystemObject as AudioObjectID;
    // SAFETY: this property is one AudioObjectID.
    unsafe { set(system, kAudioHardwarePropertyDefaultOutputDevice, &device) }.unwrap();
}

/// What came since it was last asked.
#[derive(Default)]
struct Heard(Mutex<Vec<f32>>);

impl AudioSink for Heard {
    fn push_audio(&self, data: &[f32], frames: u32, channels: u16, _: BufferFlags) {
        assert_eq!((data.len(), frames, channels), (960, 480, 2));
        self.0.lock().unwrap().extend_from_slice(data);
    }
}

impl Heard {
    fn take(&self) -> Vec<f32> {
        std::mem::take(&mut self.0.lock().unwrap())
    }

    /// Whether the next bit of it holds `hz`.
    fn holds(&self, hz: u32) -> bool {
        self.take();
        sleep(SECOND / 5);
        holds(&self.take(), hz)
    }
}

/// Fails where much of `hz` is missing, which can leave the tone audible. A
/// tap that was lost gives none, or blocks with their ends cut off.
///
/// On a slow runner the player itself stutters now and then, and Core Audio
/// stands still for a second. So what is missing on the Mac as well does not
/// count.
fn assert_whole(what: &str, cast: &[f32], hz: u32, on_the_mac: &[f32]) {
    let (all, missing) = gaps(cast, hz);
    let there = gaps(on_the_mac, hz);
    println!("{what}: {hz} Hz is missing in {missing} of {all} bits, on the Mac in {there:?}");
    let ours = missing.saturating_sub(there.1);
    assert!(ours * 10 < all, "{what}: more than a tenth is missing");
}

/// Listens to all of `heard` for the same seconds.
fn listen<const N: usize>(heard: [&Heard; N], seconds: u32) -> [Vec<f32>; N] {
    sleep(SETTLED);
    for heard in heard {
        heard.take();
    }
    // A bit more, for whole seconds of it.
    sleep(SECOND * seconds + SECOND / 5);
    heard.map(Heard::take)
}

/// What is heard on the Mac: all that its output is given, or all that some
/// apps play. Where nothing comes there is silence, as in a cast, so that the
/// two can be compared.
struct Loudspeaker {
    heard: Arc<Heard>,
    over: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Loudspeaker {
    fn of(stage: &Stage) -> Self {
        Self::on(stage.output)
    }

    fn on(output: AudioObjectID) -> Self {
        Self::hearing(move || {
            let sound = Arc::<Ring>::default();
            let io = Io::start(output, Arc::clone(&sound)).unwrap();
            (sound, io)
        })
    }

    /// All that plays now, muted or not, through a tap that no cast knows of.
    fn before_any_mute() -> Self {
        let playing = audio_processes().unwrap().into_iter();
        let playing = playing.filter(|process| process.sounds);
        let playing: Vec<_> = playing.map(|process| process.object).collect();
        Self::hearing(move || {
            let tap = Tap::open(&playing, false).unwrap();
            (Arc::clone(&tap.sound), tap)
        })
    }

    /// Listens to what `open` gives, for as long as the other thing it gives is
    /// kept. The sound wakes the thread that opens it.
    fn hearing<T>(open: impl FnOnce() -> (Arc<Ring>, T) + Send + 'static) -> Self {
        let (heard, over) = (Arc::<Heard>::default(), Arc::<AtomicBool>::default());
        let (into, ends) = (Arc::clone(&heard), Arc::clone(&over));
        let thread = std::thread::spawn(move || {
            let (sound, _open) = open();
            let mut came = Instant::now();
            let mut steady = Steady::new(into, came);
            let mut buffer = Vec::new();
            while !ends.load(Ordering::SeqCst) {
                std::thread::park_timeout(SECOND / 20);
                sound.read(&mut buffer, |data, position, at| {
                    steady.audio(data, position, at);
                    came = at;
                });
                if came.elapsed() > SECOND / 20 {
                    steady.idle(Instant::now());
                }
            }
        });
        Self {
            heard,
            over,
            thread: Some(thread),
        }
    }

    fn waits_for(&self, hz: u32) {
        until(&format!("{hz} Hz on the Mac"), || self.heard.holds(hz));
    }

    /// Waits for a whole second without it: a player on a slow runner stutters,
    /// which is not its end.
    fn waits_for_the_end_of(&self, hz: u32) {
        until(&format!("no {hz} Hz on the Mac"), || {
            (0..5).all(|_| !self.heard.holds(hz))
        });
    }
}

impl Drop for Loudspeaker {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        let _ = self.thread.take().unwrap().join();
    }
}

struct Cast {
    heard: Arc<Heard>,
    handle: CaptureHandle,
}

impl Cast {
    /// Captures the app `name`, as the desktop app does.
    fn of(mac: &ThisComputer, name: &str) -> Self {
        Self::try_of(mac, name).unwrap()
    }

    fn try_of(mac: &ThisComputer, name: &str) -> Result<Self, CaptureError> {
        let apps = mac.apps.list().unwrap();
        let me = format!("{}:", std::process::id());
        assert!(!apps.iter().any(|app| app.id.starts_with(&me)));
        let app = apps.iter().find(|app| app.name == name);
        let app = app.unwrap_or_else(|| panic!("no {name} in {apps:#?}"));
        let heard = Arc::<Heard>::default();
        let source = mac.apps.open(&app.id)?;
        let handle = source.start(Arc::clone(&heard) as _)?;
        Ok(Self { heard, handle })
    }

    /// Why it ended, if it has.
    fn ended(&mut self) -> Option<CaptureError> {
        self.handle.errors.as_mut().unwrap().try_recv().ok()
    }
}

fn mac() -> ThisComputer {
    this_mac().expect("a Mac that can tap apps")
}

/// Without any tap, so that a failure of the stage is told from one of ours.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_tone_is_heard_on_the_mac() {
    let stage = Stage::new();
    let tone = stage.tone(1000, 60);
    let (program, file) = tone.split_once(' ').unwrap();
    // It ends with the stage, as every player does.
    let mut player = Command::new(program).arg(file).spawn().unwrap();
    Loudspeaker::of(&stage).waits_for(1000);
    drop(stage);
    let _ = player.wait();
}

#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn each_cast_hears_its_app_alone_until_that_quits() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 120));
    stage.app("Two", &stage.tone(1700, 120));
    let speaker = Loudspeaker::of(&stage);
    speaker.waits_for(1000);
    speaker.waits_for(1700);

    let mac = mac();
    let (mut one, mut two) = (Cast::of(&mac, "One"), Cast::of(&mac, "Two"));
    let [first, second, all] = listen([&one.heard, &two.heard, &speaker.heard], 5);
    // The second cast also shows that the first could have heard its app.
    assert_holds("the first cast", &first, &[1000]);
    assert_holds("the second cast", &second, &[1700]);
    assert_holds("the Mac", &all, &[1000, 1700]);
    assert_whole("the first cast", &first, 1000, &all);
    assert_whole("the second cast", &second, 1700, &all);

    stage.quit("One");
    let mut why = None;
    until("the end of the first cast", || {
        why = one.ended();
        why.is_some()
    });
    assert!(matches!(why, Some(CaptureError::ProcessExited)), "{why:?}");
    let [second] = listen([&two.heard], 2);
    assert_holds("the second cast alone", &second, &[1700]);
    assert!(two.ended().is_none());
}

#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn helpers_come_and_go() {
    let stage = Stage::new();
    let (first, next) = (stage.tone(1000, 25), stage.tone(1400, 60));
    stage.app("One", &format!("{first}; sleep 6; {next}"));
    stage.app("Two", &stage.tone(1700, 120));
    let speaker = Loudspeaker::of(&stage);
    speaker.waits_for(1000);
    speaker.waits_for(1700);

    let mac = mac();
    let mut one = Cast::of(&mac, "One");
    let [cast, all] = listen([&one.heard, &speaker.heard], 2);
    assert_holds("the cast", &cast, &[1000]);
    assert_holds("the Mac", &all, &[1000, 1700]);

    speaker.waits_for_the_end_of(1000);
    let [cast, all] = listen([&one.heard, &speaker.heard], 2);
    assert_holds("the cast between helpers", &cast, &[]);
    assert_holds("the Mac between helpers", &all, &[1700]);

    speaker.waits_for(1400);
    let [cast, all] = listen([&one.heard, &speaker.heard], 3);
    assert_holds("the cast of the new helper", &cast, &[1400]);
    assert_holds("the Mac with the new helper", &all, &[1400, 1700]);
    assert!(one.ended().is_none());
}

/// Wants a packet of silence every 10 ms, whatever the device does.
fn assert_goes_on_silently(cast: &Cast) {
    sleep(SETTLED);
    let began = Instant::now();
    cast.heard.take();
    sleep(5 * SECOND);
    let heard = cast.heard.take();
    // As measured: a busy Mac sleeps for longer than it is told. A cast hands
    // its silence on every 100 ms at least, so that much is on its way, and on
    // a slow runner its thread wakes as much later again.
    let due = began.elapsed().as_millis() as usize / 10;
    let packets = heard.len() / 960;
    assert!(packets.abs_diff(due) <= 25, "{packets} packets, not {due}");
    assert_holds("the quiet cast", &heard, &[]);
}

/// The blocks went on while nothing played, where this was measured. So it is
/// [`a_cast_goes_on_while_its_device_stands_still`] that tries the silence of
/// our own.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_cast_that_begins_in_silence_goes_on() {
    let stage = Stage::new();
    stage.app("One", &format!("sleep 15; {}", stage.tone(1000, 60)));
    let mac = mac();
    let mut one = Cast::of(&mac, "One");
    assert_goes_on_silently(&one);
    until("the first sound", || one.heard.holds(1000));
    let [cast] = listen([&one.heard], 3);
    assert_holds("the cast", &cast, &[1000]);
    assert!(one.ended().is_none());
}

/// The app plays all the while, so silence shows that no block comes, and that
/// the cast has not opened another tap.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_cast_goes_on_while_its_device_stands_still() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 120));
    let mac = mac();
    let mut one = Cast::of(&mac, "One");
    until("the first sound", || one.heard.holds(1000));
    let (device, callback) = STARTED.lock().unwrap().expect("a running device");
    // SAFETY: the cast is running, so both are still there.
    assert_eq!(unsafe { AudioDeviceStop(device, callback) }, 0);
    assert_goes_on_silently(&one);
    // SAFETY: as before.
    assert_eq!(unsafe { AudioDeviceStart(device, callback) }, 0);
    until("the sound again", || one.heard.holds(1000));
    let [cast] = listen([&one.heard], 3);
    assert_holds("the cast", &cast, &[1000]);
    assert!(one.ended().is_none());
}

#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn only_the_apps_that_are_cast_are_muted() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 120));
    stage.app("Two", &stage.tone(1400, 120));
    stage.app("Other", &stage.tone(1700, 120));
    let speaker = Loudspeaker::of(&stage);
    for hz in [1000, 1400, 1700] {
        speaker.waits_for(hz);
    }

    let mac = mac();
    let period = CancellationToken::new();
    let (one, two) = (Cast::of(&mac, "One"), Cast::of(&mac, "Two"));
    let on_the_mac = |what: &str, wanted: &[u32]| {
        let [first, second, all] = listen([&one.heard, &two.heard, &speaker.heard], 2);
        assert_holds(&format!("the Mac, {what}"), &all, wanted);
        assert_holds(&format!("the first cast, {what}"), &first, &[1000]);
        assert_holds(&format!("the second cast, {what}"), &second, &[1400]);
    };
    on_the_mac("not muted", &[1000, 1400, 1700]);
    mac.output.set(true, &period).unwrap();
    assert_eq!(*mac.output.standing().borrow(), MuteStanding::Kept);
    on_the_mac("muted", &[1700]);
    mac.output.set(false, &period).unwrap();
    assert_eq!(*mac.output.standing().borrow(), MuteStanding::Off);
    on_the_mac("not muted any more", &[1000, 1400, 1700]);
    mac.output.set(true, &period).unwrap();

    one.handle.stop_and_wait();
    let [second, all] = listen([&two.heard, &speaker.heard], 2);
    assert_holds("the Mac, one cast left", &all, &[1000, 1700]);
    assert_holds("the cast that is left", &second, &[1400]);
    two.handle.stop_and_wait();
    mac.output.put_back();
    mac.output.settle().unwrap();
    assert_eq!(*mac.output.standing().borrow(), MuteStanding::Off);
    let [all] = listen([&speaker.heard], 2);
    assert_holds("the Mac, no cast left", &all, &[1000, 1400, 1700]);
}

/// On macOS 26 a tap goes silent for good after some of these, up to 18 where
/// that was measured, and the log then tells of its revival. Two casts, as the
/// revival of one could disturb the other.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn casts_survive_apps_that_are_held_up() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 240));
    stage.app("Two", &stage.tone(1700, 240));
    let mac = mac();
    let (mut one, mut two) = (Cast::of(&mac, "One"), Cast::of(&mac, "Two"));
    until("the first sound", || one.heard.holds(1000));
    until("the second sound", || two.heard.holds(1700));
    for muted in [false, true] {
        mac.output.set(muted, &CancellationToken::new()).unwrap();
        for _ in 0..25 {
            for hz in [1000, 1700] {
                stage.hold_up(hz);
                sleep(SECOND / 2);
            }
        }
        until("both casts, after the last", || {
            one.heard.holds(1000) && two.heard.holds(1700)
        });
        // Only now, or its own tap could be lost too. It is not revived.
        let players = Loudspeaker::before_any_mute();
        let [first, second, all] = listen([&one.heard, &two.heard, &players.heard], 5);
        assert_holds("the players", &all, &[1000, 1700]);
        assert_holds(&format!("the first cast, muted: {muted}"), &first, &[1000]);
        assert_holds(&format!("the second, muted: {muted}"), &second, &[1700]);
        assert_whole("the first", &first, 1000, &all);
        assert_whole("the second", &second, 1700, &all);
    }
    assert!(one.ended().is_none() && two.ended().is_none());
}

/// The tap of the one cast there is, by its UID.
fn tap_uid() -> Option<String> {
    let taps = objects(kAudioHardwarePropertyTapList).unwrap();
    let uids = taps.into_iter().map(|tap| text(tap, kAudioTapPropertyUID));
    // While one replaces another, there may be none, or one half gone.
    let uids: Vec<_> = uids.collect::<Result<_, _>>().ok()?;
    let [uid] = <[String; 1]>::try_from(uids).ok()?;
    Some(uid)
}

/// The new output is another device around BlackHole, so what the Mac plays is
/// still heard. A tap is tied to no output, so the old one may go on hearing
/// the app: only its UID shows that there is a new one.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_new_output_is_followed_and_stays_muted() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 120));
    stage.app("Other", &stage.tone(1700, 120));
    let speaker = Loudspeaker::of(&stage);
    speaker.waits_for(1000);
    speaker.waits_for(1700);
    let mac = mac();
    let mut one = Cast::of(&mac, "One");
    mac.output.set(true, &CancellationToken::new()).unwrap();

    let uid = text(stage.output, kAudioDevicePropertyDeviceUID).unwrap();
    let inner = dictionary(&[(kAudioSubDeviceUIDKey, &NSString::from_str(&uid))]);
    let description = dictionary(&[
        (
            kAudioAggregateDeviceNameKey,
            &NSString::from_str("Another output"),
        ),
        (kAudioAggregateDeviceUIDKey, &NSUUID::new().UUIDString()),
        (
            kAudioAggregateDeviceSubDeviceListKey,
            &NSArray::from_retained_slice(&[inner]),
        ),
    ]);
    let another = create_device(&description).unwrap();
    for (what, output) in [("another", another), ("the first", stage.output)] {
        let before = tap_uid().expect("the tap of the cast");
        set_default_output(output);
        until(&format!("a new tap for {what} output"), || {
            tap_uid().is_some_and(|uid| uid != before)
        });
        let [cast, all] = listen([&one.heard, &speaker.heard], 3);
        assert_holds(&format!("the cast, on {what} output"), &cast, &[1000]);
        assert_holds(&format!("the Mac, on {what} output"), &all, &[1700]);
    }
    // SAFETY: it is ours, and no longer in use.
    unsafe { AudioHardwareDestroyAggregateDevice(another) };
    assert!(one.ended().is_none());
}

/// Core Audio is restarted by macOS after a crash, and by people who have no
/// sound. What the app does then is its own matter: here it plays anew.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_cast_survives_a_restart_of_core_audio() {
    let stage = Stage::new();
    let tone = stage.tone(1000, 120);
    stage.app("One", &format!("while :; do {tone}; sleep 1; done"));
    let mac = mac();
    let mut one = Cast::of(&mac, "One");
    until("the first sound", || one.heard.holds(1000));
    run("/usr/bin/sudo", &["-n", "/usr/bin/killall", "coreaudiod"]);
    sleep(SECOND * 3);
    let player = format!("afplay {}", stage.dir.display());
    // It may have ended by itself.
    let _ = Command::new("/usr/bin/pkill")
        .args(["-KILL", "-f", &format!("^/usr/bin/{player}")])
        .status();
    until("the sound again", || {
        if let Some(why) = one.ended() {
            panic!("the cast ended: {why}");
        }
        one.heard.holds(1000)
    });
    let speaker = Loudspeaker::on(blackhole());
    let [cast, all] = listen([&one.heard, &speaker.heard], 3);
    assert_whole("the cast", &cast, 1000, &all);
    assert!(one.ended().is_none());
}

#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_crash_gives_the_sound_back() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 120));
    let speaker = Loudspeaker::of(&stage);
    speaker.waits_for(1000);
    let mut holder = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "tap::live::holds_a_muted_app"])
        .env(HOLDS, "One")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    speaker.waits_for_the_end_of(1000);
    let [all] = listen([&speaker.heard], 1);
    assert_holds("the Mac, muted", &all, &[]);
    // It cannot clean up after itself.
    holder.kill().unwrap();
    holder.wait().unwrap();
    let [all] = listen([&speaker.heard], 1);
    assert_holds("the Mac, after the crash", &all, &[1000]);
}

/// Is killed by [`a_crash_gives_the_sound_back`], and does nothing on its own.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn holds_a_muted_app() {
    let Ok(name) = std::env::var(HOLDS) else {
        return;
    };
    refuse_elsewhere();
    let mac = mac();
    let _cast = Cast::of(&mac, &name);
    mac.output.set(true, &CancellationToken::new()).unwrap();
    sleep(PATIENCE * 2);
}

/// `live/macos.sh` has Safari play 1200 Hz meanwhile. That comes from a process
/// that is no descendant of Safari's.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn safaris_sound_is_found() {
    let stage = Stage::new();
    stage.app("Other", &stage.tone(1700, 120));
    let speaker = Loudspeaker::of(&stage);
    speaker.waits_for(1200);
    speaker.waits_for(1700);
    let mac = mac();
    let safari = Cast::of(&mac, "Safari");
    let [cast, all] = listen([&safari.heard, &speaker.heard], 3);
    assert_holds("the cast", &cast, &[1200]);
    assert_holds("the Mac", &all, &[1200, 1700]);
    assert_whole("the cast", &cast, 1200, &all);
}

/// `live/macos.sh` has written a refusal into the system.
#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn a_refusal_is_told_at_once() {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, 60));
    let speaker = Loudspeaker::of(&stage);
    speaker.waits_for(1000);
    let mac = mac();
    let asked = Instant::now();
    let refused = Cast::try_of(&mac, "One").err();
    assert!(
        matches!(refused, Some(CaptureError::NotPermitted)),
        "{refused:?}"
    );
    assert!(asked.elapsed() < 5 * SECOND, "{:?}", asked.elapsed());
    let [all] = listen([&speaker.heard], 1);
    assert_holds("the Mac, after the refusal", &all, &[1000]);
}

#[test]
#[ignore = "changes the Mac: live/macos.sh runs it on GitHub's"]
fn probe() {
    let minutes: u32 = std::env::var("PROBE_MINUTES").unwrap().parse().unwrap();
    if std::env::var("PROBE").unwrap() == "silence" {
        probe_silence(minutes);
    } else {
        probe_reference(minutes);
    }
}

fn probe_silence(minutes: u32) {
    let stage = Stage::new();
    stage.app("One", &stage.tone(1000, minutes * 60 + 300));
    let mac = mac();
    let one = Cast::of(&mac, "One");
    until("the first sound", || one.heard.holds(1000));
    std::thread::spawn(|| loop {
        let began = Instant::now();
        sleep(Duration::from_millis(30));
        if began.elapsed().as_millis() > 130 {
            log::info!("PROBE another thread slept {:.1?}", began.elapsed());
        }
    });
    let (device, callback) = STARTED.lock().unwrap().expect("a running device");
    let began = Instant::now();
    while began.elapsed() < SECOND * 60 * minutes {
        assert_eq!(unsafe { AudioDeviceStop(device, callback) }, 0);
        for _ in 0..8 {
            sleep(SETTLED);
            let began = Instant::now();
            one.heard.take();
            sleep(5 * SECOND);
            let heard = one.heard.take();
            let due = began.elapsed().as_millis() as usize / 10;
            let packets = heard.len() / 960;
            let right = packets.abs_diff(due) <= 25;
            log::info!("PROBE window {packets} packets of {due}, right={right}");
        }
        assert_eq!(unsafe { AudioDeviceStart(device, callback) }, 0);
        until("the sound again", || one.heard.holds(1000));
        log::info!("PROBE playing");
        sleep(10 * SECOND);
        log::info!("PROBE stopped again");
    }
}

fn probe_reference(minutes: u32) {
    let stage = Stage::new();
    for (name, hz) in [("One", 1000), ("Two", 1700), ("Free", 1400)] {
        stage.app(name, &stage.tone(hz, minutes * 60 + 300));
    }
    let speaker = Loudspeaker::of(&stage);
    for hz in [1000, 1400, 1700] {
        speaker.waits_for(hz);
    }
    let mac = mac();
    let (mut one, mut two) = (Cast::of(&mac, "One"), Cast::of(&mac, "Two"));
    let (device, callback) = STARTED.lock().unwrap().expect("a running device");
    let began = Instant::now();
    let mut round = 0;
    while began.elapsed() < SECOND * 60 * minutes {
        let muted = round % 2 == 1;
        round += 1;
        mac.output.set(muted, &CancellationToken::new()).unwrap();
        for _ in 0..5 {
            for hz in [1000, 1700] {
                stage.hold_up(hz);
                sleep(SECOND / 2);
            }
        }
        until("both casts, after the last", || {
            one.heard.holds(1000) && two.heard.holds(1700)
        });
        let players = Loudspeaker::before_any_mute();
        for window in 0..8 {
            // A loss of the second cast's own.
            let hole = window % 4 == 3;
            let holes = std::thread::spawn(move || {
                if hole {
                    sleep(SECOND * 3);
                    assert_eq!(unsafe { AudioDeviceStop(device, callback) }, 0);
                    sleep(Duration::from_millis(800));
                    assert_eq!(unsafe { AudioDeviceStart(device, callback) }, 0);
                }
            });
            let [first, second, all, out] =
                listen([&one.heard, &two.heard, &players.heard, &speaker.heard], 5);
            holes.join().unwrap();
            let holds = std::panic::catch_unwind(|| {
                assert_holds("one", &first, &[1000]);
                assert_holds("two", &second, &[1700]);
                assert_holds("players", &all, &[1000, 1400, 1700]);
            });
            for (cast, hz) in [(&first, 1000), (&second, 1700)] {
                let ((bits, missing), there) = (gaps(cast, hz), gaps(&all, hz));
                let old = missing * 10 < bits;
                let new = std::panic::catch_unwind(|| assert_whole("it", cast, hz, &all)).is_ok();
                println!(
                    "PROBE round {round} muted={muted} hole={} {hz}: cast {missing}/{bits} players {there:?} free {:?} old={old} new={new} holds={}",
                    hole && hz == 1700,
                    gaps(&out, 1400),
                    holds.is_ok()
                );
            }
        }
    }
    assert!(one.ended().is_none() && two.ended().is_none());
}
