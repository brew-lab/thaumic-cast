//! Tries the mute on a real sound server. It really mutes, so it runs as
//! `pulse::live` does: on the private server that `live/linux.sh` starts and
//! names, and on no other.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;

use libpulse_binding::context::subscribe::InterestMaskSet;
use tempfile::TempDir;
use thaumic_core::capture::{CaptureError, MuteStanding, OutputMute};
use tokio_util::sync::CancellationToken;

use super::{linux, ComputerMute, FILE};
use crate::pulse::live::{
    eventually, load_output, order, server_name, unload, Cast, Held, Player, Stage, CHOSEN, MS,
    OTHER, OUTPUT, STEREO_MAP,
};
use crate::pulse::{Event, Server};
use crate::{offer_when_there_is_sound, ThisComputer};

/// Set where an output that has not played is known to be muted only when it does.
const MUTES_LATE: &str = "THAUMIC_TEST_MUTES_LATE";
/// Set where [`TWO_PORTS`] is there.
const PORTS_MODULE: &str = "THAUMIC_TEST_PORTS_MODULE";
/// The data folder of [`a_muting_app`]. Only that has it.
const MUTING_APP: &str = "THAUMIC_TEST_MUTING_APP";

/// An output that is there again after the server was restarted.
const LASTING: &str = "thaumic-lasting";
/// An output with the ports "speakers" and "headphones".
const TWO_PORTS: &str = "thaumic-two-ports";

/// The private server, and a data folder for the app.
struct Rig {
    server: Server,
    data: TempDir,
}

impl Rig {
    /// Has `output` in use, and not muted.
    fn with(output: &str) -> Self {
        let _ = env_logger::builder().is_test(true).try_init();
        let rig = Self {
            server: connect().unwrap(),
            data: tempfile::tempdir().unwrap(),
        };
        rig.use_output(output);
        rig.press(output, false);
        rig
    }

    fn use_output(&self, output: &str) {
        // PipeWire takes no default before the session manager has started. A
        // connection of its own each time, as an older one may miss the change.
        eventually("the output is in use", || {
            let server = connect().ok()?;
            let set = server.ask(|context, answer| {
                context.set_default_sink(output, move |done| answer.give(done))
            });
            let in_use = server.ask(|context, answer| {
                context.introspect().get_server_info(move |info| {
                    answer.give(info.default_sink_name.as_deref().map(str::to_owned));
                })
            });
            (set.unwrap() && in_use.unwrap().as_deref() == Some(output)).then_some(())
        });
    }

    /// Mutes or unmutes as the user does, and waits until it shows.
    fn press(&self, output: &str, muted: bool) {
        let done = self.server.ask(|context, answer| {
            context.introspect().set_sink_mute_by_name(
                output,
                muted,
                Some(Box::new(move |done| answer.give(done))),
            )
        });
        assert!(done.unwrap());
        self.wait_until(output, muted);
    }

    fn change_port(&self, port: &str) {
        let done = self.server.ask(|context, answer| {
            context.introspect().set_sink_port_by_name(
                TWO_PORTS,
                port,
                Some(Box::new(move |done| answer.give(done))),
            )
        });
        assert!(done.unwrap());
    }

    /// As this connection sees it. PipeWire tells each connection by itself, so
    /// one may know before another.
    fn is_muted(&self, output: &str) -> bool {
        is_muted(&self.server, output).unwrap()
    }

    fn wait_until(&self, output: &str, muted: bool) {
        eventually(&format!("{output} is muted: {muted}"), || {
            (self.is_muted(output) == muted).then_some(())
        });
    }

    /// Starts the mute, and returns once it has looked at the server.
    fn start(&self) -> ComputerMute {
        let (answered, answer) = channel();
        let mute = linux::start(self.data.path(), Some(server_name()), answered).unwrap();
        answer.recv_timeout(10_000 * MS).unwrap();
        mute
    }

    /// What is owed, as it is on the disk.
    fn owed(&self) -> String {
        std::fs::read_to_string(self.data.path().join(FILE)).unwrap_or_default()
    }

    fn assert_nothing_owed(&self) {
        // There is no file before the first mute.
        eventually("nothing is owed", || {
            matches!(self.owed().as_str(), "" | "[]").then_some(())
        });
    }

    fn stop_server(&self) {
        self.stop("stop");
    }

    fn stop(&self, what: &str) {
        order(what);
        eventually("the server goes", || self.server.is_lost().then_some(()));
    }

    fn start_server(&mut self) {
        self.start_again("start");
    }

    /// Has [`LASTING`] in use as an output that has not played yet, and not muted.
    fn renew(&mut self) {
        // WirePlumber saves a change only after a second. Without this the mutes of
        // the test before would be there again.
        std::thread::sleep(1500 * MS);
        self.stop("stop all");
        self.start_again("start all");
        self.use_output(LASTING);
        self.press(LASTING, false);
    }

    /// Whether the mute that was asked for is still to come.
    fn is_late(&self, output: &str) -> bool {
        std::thread::sleep(500 * MS);
        let is_late = !self.is_muted(output);
        println!("comes late: {is_late}");
        assert!(is_late || std::env::var_os(MUTES_LATE).is_none());
        is_late
    }

    /// Fails unless the mute has come to its end, also if it comes late.
    fn assert_all_undone(&self, mute: &ComputerMute, output: &str) {
        self.assert_nothing_owed();
        wait_for(mute, MuteStanding::Off);
        std::thread::sleep(500 * MS);
        assert!(!self.is_muted(output), "it stays so");
        // It works as before.
        set(mute, true).unwrap();
        self.wait_until(output, true);
        set(mute, false).unwrap();
        self.wait_until(output, false);
        self.assert_nothing_owed();
    }

    fn start_again(&mut self, what: &str) {
        order(what);
        self.server = eventually("the server comes", || connect().ok());
        eventually("the output is back", || is_muted(&self.server, LASTING));
    }
}

/// A connection that has been answered.
fn connect() -> Result<Server, CaptureError> {
    let server = Server::connect(Some(&server_name()), InterestMaskSet::NULL, |_| ())?;
    server.sink_inputs(|_| ())?;
    Ok(server)
}

fn is_muted(server: &Server, output: &str) -> Option<bool> {
    let sinks = server.ask(|context, answer| {
        let (output, mut muted) = (output.to_owned(), None);
        context
            .introspect()
            .get_sink_info_list(move |item| match item {
                libpulse_binding::callbacks::ListResult::Item(sink) => {
                    if sink.name.as_deref() == Some(&output) {
                        muted = Some(sink.mute);
                    }
                }
                _ => answer.give(muted),
            })
    });
    sinks.unwrap()
}

/// Asks for the mute or its end, as a cast does.
fn set(mute: &ComputerMute, muted: bool) -> Result<(), CaptureError> {
    mute.set(muted, &CancellationToken::new())
}

fn standing(mute: &ComputerMute) -> MuteStanding {
    *mute.standing().borrow()
}

fn wait_for(mute: &ComputerMute, wanted: MuteStanding) {
    eventually(&format!("the mute is {wanted:?}"), || {
        (standing(mute) == wanted).then_some(())
    });
}

/// Not a test, but an app that mutes the private server's output, unmutes it when
/// it is told to, and is killed, see [`muting_app`].
#[test]
#[ignore = "an app for the live tests"]
fn a_muting_app() {
    let Some(data) = std::env::var_os(MUTING_APP) else {
        return;
    };
    let (answered, answer) = channel();
    let mute = linux::start(data.as_ref(), Some(server_name()), answered).unwrap();
    answer.recv().unwrap();
    set(&mute, true).unwrap();
    println!("\nmuted");
    let _ = std::io::stdin().read_line(&mut String::new());
    set(&mute, false).unwrap();
    println!("unmuted");
    let _ = std::io::stdin().read_line(&mut String::new());
}

/// Has another process mute the output in use, and unmute it too if it `unmutes`,
/// and kills it then.
fn muting_app(rig: &Rig, unmutes: bool) {
    let mut app: Child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "mute::live::a_muting_app",
            "--ignored",
            "--nocapture",
        ])
        .env(MUTING_APP, rig.data.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(app.stdout.take().unwrap()).lines();
    assert!(said.any(|line| line.unwrap() == "muted"));
    if unmutes {
        // WirePlumber is to have saved the mute.
        std::thread::sleep(2_000 * MS);
        app.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
        assert!(said.any(|line| line.unwrap() == "unmuted"));
    }
    app.kill().unwrap();
    app.wait().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_output_in_use_is_muted_and_put_back() {
    let rig = Rig::with(LASTING);
    let _player = Player::start(CHOSEN, LASTING);
    let mute = rig.start();
    // Often, as each looks again at once after what was asked for.
    for _ in 0..50 {
        set(&mute, true).unwrap();
        rig.wait_until(LASTING, true);
        assert!(rig.owed().contains(LASTING));
        mute.settle().unwrap();
        assert_eq!(standing(&mute), MuteStanding::Kept);
        set(&mute, false).unwrap();
        rig.wait_until(LASTING, false);
        assert_eq!(standing(&mute), MuteStanding::Off);
    }
    mute.settle().unwrap();
    assert_eq!(rig.owed(), "[]");
    assert!(!rig.is_muted(LASTING), "it stays so");
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn what_the_user_mutes_and_unmutes_is_left_alone() {
    let rig = Rig::with(LASTING);
    let _player = Player::start(CHOSEN, LASTING);
    let mute = rig.start();
    rig.press(LASTING, true);
    set(&mute, true).unwrap();
    set(&mute, false).unwrap();
    rig.wait_until(LASTING, true);

    rig.press(LASTING, false);
    // PipeWire tells the mute's own connection of that by itself.
    std::thread::sleep(300 * MS);
    set(&mute, true).unwrap();
    assert!(rig.owed().contains(LASTING));
    rig.wait_until(LASTING, true);
    rig.press(LASTING, false);
    wait_for(&mute, MuteStanding::Unmuted);
    rig.assert_nothing_owed();
    rig.press(LASTING, true);
    set(&mute, false).unwrap();
    rig.wait_until(LASTING, true);
    rig.press(LASTING, false);
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_mute_follows_to_another_output() {
    let rig = Rig::with(LASTING);
    let other = load_output(&rig.server, OUTPUT, STEREO_MAP);
    let _players = [LASTING, OUTPUT].map(|output| Player::start(CHOSEN, output));
    let mute = rig.start();
    set(&mute, true).unwrap();
    rig.use_output(OUTPUT);
    rig.wait_until(OUTPUT, true);
    rig.wait_until(LASTING, false);
    assert_eq!(standing(&mute), MuteStanding::Kept);
    set(&mute, false).unwrap();
    rig.wait_until(OUTPUT, false);
    rig.wait_until(LASTING, false);
    rig.assert_nothing_owed();
    rig.use_output(LASTING);
    unload(&rig.server, other);
}

/// PipeWire keeps a change of the output from us while another program connects.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_mute_follows_while_programs_connect() {
    let rig = Rig::with(LASTING);
    let other = load_output(&rig.server, OUTPUT, STEREO_MAP);
    let _players = [LASTING, OUTPUT].map(|output| Player::start(CHOSEN, output));
    let mute = rig.start();
    set(&mute, true).unwrap();
    let is_over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while !is_over.load(Ordering::Relaxed) {
                    let _ = connect();
                }
            });
        }
        // Ends them also when this fails, or it would wait for them for ever.
        let _over = Sets(&is_over);
        for _ in 0..5 {
            for (from, to) in [(LASTING, OUTPUT), (OUTPUT, LASTING)] {
                rig.use_output(to);
                rig.wait_until(to, true);
                rig.wait_until(from, false);
            }
        }
    });
    set(&mute, false).unwrap();
    rig.wait_until(LASTING, false);
    rig.assert_nothing_owed();
    unload(&rig.server, other);
}

/// The mute connects again after another program has, but not after itself.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_mute_is_not_taken_for_another_program() {
    let rig = Rig::with(LASTING);
    let _mute = rig.start();
    let (tell, events) = channel();
    let _watch = Server::connect(
        Some(&server_name()),
        InterestMaskSet::CLIENT,
        move |event| {
            let _ = tell.send(event);
        },
    )
    .unwrap();
    // It connects again for each of those above.
    std::thread::sleep(3500 * MS);
    let earlier = events.try_iter().filter(|event| *event == Event::Joined);
    println!("connected again: {}", earlier.count());
    std::thread::sleep(3500 * MS);
    assert!(!events.try_iter().any(|event| event == Event::Joined));
}

/// Sets the flag when it is dropped.
struct Sets<'a>(&'a AtomicBool);

impl Drop for Sets<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_cast_sounds_as_before_while_the_computer_is_muted() {
    let stage = Stage::set();
    let rig = Rig::with(OUTPUT);
    let chosen = Player::start(CHOSEN, OUTPUT);
    let mute = rig.start();
    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 3000 * MS);
    set(&mute, true).unwrap();
    std::thread::sleep(3000 * MS);
    rig.wait_until(OUTPUT, true);
    set(&mute, false).unwrap();
    std::thread::sleep(500 * MS);
    // From before the mute to after it, with no frame lost or changed.
    ear.assert_whole(5000 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.end().unwrap();
    rig.use_output(LASTING);
}

/// The server ends the casts with it, so that the mute is to be put back while
/// there is nobody to ask.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_sound_comes_back_with_a_server_that_went_in_a_cast() {
    let mut rig = Rig::with(LASTING);
    let _player = Player::playing(&rig.server, CHOSEN, LASTING);
    let mute = rig.start();
    set(&mute, true).unwrap();
    rig.stop_server();
    mute.put_back();
    mute.settle().unwrap();
    assert_eq!(standing(&mute), MuteStanding::StillMuted);
    assert!(rig.owed().contains(LASTING));
    // Longer than it is until the first try to connect again.
    std::thread::sleep(1500 * MS);

    rig.start_server();
    rig.wait_until(LASTING, false);
    wait_for(&mute, MuteStanding::Off);
    rig.assert_nothing_owed();
    // It works as before.
    set(&mute, true).unwrap();
    rig.wait_until(LASTING, true);
    set(&mute, false).unwrap();
}

/// PipeWire's session manager brings the mute back, though only after the output is
/// there, or once it plays.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_sound_comes_back_after_all_of_the_sound_system_was_restarted() {
    let mut rig = Rig::with(LASTING);
    let mute = rig.start();
    for _ in 0..3 {
        let player = Player::start(CHOSEN, LASTING);
        set(&mute, true).unwrap();
        rig.wait_until(LASTING, true);
        // It is saved some time after it has changed.
        std::thread::sleep(1500 * MS);
        rig.stop("stop all");
        drop(player);
        mute.put_back();
        rig.start_again("start all");
        rig.use_output(LASTING);
        std::thread::sleep(1500 * MS);
        let _player = Player::playing(&rig.server, CHOSEN, LASTING);
        rig.assert_all_undone(&mute, LASTING);
    }
}

/// libpulse gives up a question after 30 s, which is not to be seen.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_sound_comes_back_after_the_server_stood_still() {
    let rig = Rig::with(LASTING);
    let _player = Player::start(CHOSEN, LASTING);
    let mute = rig.start();
    set(&mute, true).unwrap();
    rig.wait_until(LASTING, true);
    // Until it has looked at that. The first question of the next look is the one
    // whose failure the binding cannot take.
    std::thread::sleep(500 * MS);
    let held = Held::now();
    mute.put_back();
    std::thread::sleep(40_000 * MS);
    // It is owed, and whoever asks is told.
    assert!(rig.owed().contains(LASTING));
    assert!(set(&mute, false).is_err());
    drop(held);
    // By a new connection, as the last may have been given up here too.
    let rig = Rig {
        server: eventually("the server answers", || connect().ok()),
        data: rig.data,
    };
    rig.assert_all_undone(&mute, LASTING);
}

/// As when a cast goes on, or the next begins while the server is away.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_mute_that_is_kept_outlasts_the_server() {
    let mut rig = Rig::with(LASTING);
    let _player = Player::playing(&rig.server, CHOSEN, LASTING);
    let mute = rig.start();
    set(&mute, true).unwrap();
    rig.stop_server();
    rig.start_server();
    eventually("the mute has its server again", || set(&mute, true).ok());
    rig.wait_until(LASTING, true);
    assert!(rig.owed().contains(LASTING));
    set(&mute, false).unwrap();
    rig.wait_until(LASTING, false);
    rig.assert_nothing_owed();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn an_app_that_was_killed_undoes_its_mute_at_the_next_start() {
    let rig = Rig::with(LASTING);
    let _player = Player::start(CHOSEN, LASTING);
    muting_app(&rig, false);
    std::thread::sleep(300 * MS);
    assert!(rig.is_muted(LASTING), "nobody is left to undo it");
    assert!(rig.owed().contains(LASTING));

    let mute = rig.start();
    assert_eq!(standing(&mute), MuteStanding::Off);
    rig.wait_until(LASTING, false);
    rig.assert_nothing_owed();
}

/// As when the computer shuts down in a cast: WirePlumber saves an unmute only a
/// second later, so the output is muted again at the next start.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn an_unmute_that_was_not_saved_is_done_again_at_the_next_start() {
    let mut rig = Rig::with(LASTING);
    let player = Player::start(CHOSEN, LASTING);
    muting_app(&rig, true);
    assert!(!rig.is_muted(LASTING));
    rig.stop("stop all");
    drop(player);
    rig.start_again("start all");
    rig.use_output(LASTING);
    let _player = Player::playing(&rig.server, CHOSEN, LASTING);
    std::thread::sleep(500 * MS);
    println!("muted again: {}", rig.is_muted(LASTING));

    let _mute = rig.start();
    rig.wait_until(LASTING, false);
    rig.assert_nothing_owed();
    std::thread::sleep(500 * MS);
    assert!(!rig.is_muted(LASTING), "it stays so");
}

/// PipeWire 1.4 mutes an output that has not played yet only when it plays. By
/// then the mute may be unwanted.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_mute_that_comes_late_is_undone_when_it_does() {
    let rig = Rig::with(LASTING);
    let new = load_output(&rig.server, OUTPUT, STEREO_MAP);
    rig.use_output(OUTPUT);
    let mute = rig.start();
    // Nothing plays, so the server lets it sleep.
    std::thread::sleep(500 * MS);
    set(&mute, true).unwrap();
    let comes_late = rig.is_late(OUTPUT);
    assert_eq!(standing(&mute), MuteStanding::Kept);
    assert_eq!(set(&mute, false).is_err(), comes_late);

    let _player = Player::start(CHOSEN, OUTPUT);
    std::thread::sleep(1000 * MS);
    rig.wait_until(OUTPUT, false);
    rig.assert_nothing_owed();
    wait_for(&mute, MuteStanding::Off);
    // And it is kept if it is still wanted.
    set(&mute, true).unwrap();
    rig.wait_until(OUTPUT, true);
    set(&mute, false).unwrap();
    rig.use_output(LASTING);
    unload(&rig.server, new);
}

/// With PipeWire the mute is still to come after what answers us was restarted.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_mute_that_comes_after_a_restart_of_the_server_is_undone() {
    let mut rig = Rig::with(LASTING);
    rig.renew();
    let mute = rig.start();
    set(&mute, true).unwrap();
    rig.is_late(LASTING);
    rig.stop_server();
    mute.put_back();
    rig.start_server();
    std::thread::sleep(1500 * MS);
    let _player = Player::start(CHOSEN, LASTING);
    rig.assert_all_undone(&mute, LASTING);
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_mute_that_comes_after_the_app_was_killed_is_undone() {
    let mut rig = Rig::with(LASTING);
    rig.renew();
    muting_app(&rig, false);
    rig.is_late(LASTING);
    let mute = rig.start();
    std::thread::sleep(500 * MS);
    let _player = Player::start(CHOSEN, LASTING);
    rig.assert_all_undone(&mute, LASTING);
}

/// As headphones that connect again. Their mute went with them, or is there again.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn an_output_that_was_replaced_before_its_mute_came_works_again() {
    let rig = Rig::with(LASTING);
    let old = load_output(&rig.server, OUTPUT, STEREO_MAP);
    rig.use_output(OUTPUT);
    let mute = rig.start();
    std::thread::sleep(500 * MS);
    set(&mute, true).unwrap();
    let is_late = rig.is_late(OUTPUT);
    assert_eq!(set(&mute, false).is_err(), is_late);
    unload(&rig.server, old);
    std::thread::sleep(300 * MS);
    let new = load_output(&rig.server, OUTPUT, STEREO_MAP);
    rig.use_output(OUTPUT);
    let _player = Player::start(CHOSEN, OUTPUT);
    rig.assert_all_undone(&mute, OUTPUT);
    rig.use_output(LASTING);
    unload(&rig.server, new);
}

/// The two that `live/module-two-ports.c` gives an output of PulseAudio, which is
/// what makes a mute come along.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_mute_that_comes_along_to_another_port_is_undone_on_both() {
    if std::env::var_os(PORTS_MODULE).is_none_or(|module| module.is_empty()) {
        println!("{PORTS_MODULE} is not set: no output has ports here");
        return;
    }
    let rig = Rig::with(TWO_PORTS);
    let mute = rig.start();
    set(&mute, true).unwrap();
    rig.change_port("headphones");
    assert!(rig.is_muted(TWO_PORTS), "it came along");
    eventually("both are owed", || {
        rig.owed().contains("headphones").then_some(())
    });
    assert!(rig.owed().contains("speakers"));
    assert_eq!(standing(&mute), MuteStanding::Kept);

    set(&mute, false).unwrap();
    rig.wait_until(TWO_PORTS, false);
    // The speakers are owed until they are back. The user's own mute stays.
    rig.press(TWO_PORTS, true);
    std::thread::sleep(300 * MS);
    rig.wait_until(TWO_PORTS, true);
    assert!(rig.owed().contains("speakers"));
    rig.change_port("speakers");
    rig.wait_until(TWO_PORTS, false);
    rig.assert_nothing_owed();

    // Changed at the very end of the cast, and while the app is not running.
    rig.change_port("headphones");
    rig.press(TWO_PORTS, false);
    rig.change_port("speakers");
    set(&mute, true).unwrap();
    rig.change_port("headphones");
    let _ = set(&mute, false);
    rig.wait_until(TWO_PORTS, false);
    rig.change_port("speakers");
    rig.wait_until(TWO_PORTS, false);
    rig.assert_nothing_owed();
    drop(mute);
    muting_app(&rig, false);
    rig.change_port("headphones");
    let _mute = rig.start();
    rig.wait_until(TWO_PORTS, false);
    rig.change_port("speakers");
    rig.wait_until(TWO_PORTS, false);
    rig.assert_nothing_owed();
    rig.use_output(LASTING);
}

/// All of the way that the app will take, but for the address. The app was
/// killed while muted, and is there again before the server is.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_apps_are_offered_once_the_server_comes() {
    let mut rig = Rig::with(LASTING);
    let player = Player::start(CHOSEN, LASTING);
    muting_app(&rig, false);
    rig.stop_server();
    drop(player);

    let (offers, offered) = channel();
    let offer = move |computer: ThisComputer| offers.send(computer).unwrap();
    offer_when_there_is_sound(Some(server_name()), rig.data.path(), offer).unwrap();
    assert!(
        offered.recv_timeout(2500 * MS).is_err(),
        "there is no server"
    );

    rig.start_server();
    let computer = offered.recv_timeout(10_000 * MS).unwrap();
    rig.wait_until(LASTING, false);
    rig.assert_nothing_owed();
    // What this process starts is never listed.
    assert_eq!(computer.apps.list().unwrap(), []);
    let _player = Player::start(OTHER, LASTING);
    let output: Arc<dyn OutputMute> = computer.output;
    std::thread::sleep(500 * MS);
    output.set(true, &CancellationToken::new()).unwrap();
    rig.wait_until(LASTING, true);
    output.set(false, &CancellationToken::new()).unwrap();
    rig.wait_until(LASTING, false);
    assert!(offered.try_recv().is_err(), "only once");
}
