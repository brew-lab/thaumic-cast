//! Tries on a real sound server which app a stream is given to, from the list to
//! the sound. Runs as `pulse::live` does, and with its players.
//!
//! What this process starts is never listed, so these players are given away
//! first: the shell that starts one ends at once.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Arc;

use thaumic_core::capture::{AppAudio, AudioSink, BufferFlags, CaptureError, CastableApp};

use super::linux::RunningApps;
use crate::pulse::live::{
    eventually, server_name, Ear, Held, Stage, AS_PLAYER, CHOSEN, CLAIMS, MS, OTHER, OUTPUT, PLAYER,
};

/// Quieter than [`CHOSEN`], for what may be heard beside it or alone.
const QUIET: f32 = 0.03;

/// Takes the sound of a cast that is not to begin.
struct Deaf;

impl AudioSink for Deaf {
    fn push_audio(&self, _: &[f32], _: u32, _: u16, _: BufferFlags) {}
}

/// Copies of this program under other names, which the players run.
struct Programs(tempfile::TempDir);

impl Programs {
    fn new() -> Self {
        // Beside this one, or it could not be linked.
        let me = std::env::current_exe().unwrap();
        Self(tempfile::tempdir_in(me.parent().unwrap()).unwrap())
    }

    fn get(&self, name: &str) -> PathBuf {
        let path = self.0.path().join(name);
        if !path.exists() {
            std::fs::hard_link(std::env::current_exe().unwrap(), &path).unwrap();
        }
        path
    }
}

/// A player that is not ours. It ends when this is dropped.
struct Stranger {
    orders: ChildStdin,
    pid: u32,
}

impl Stranger {
    fn start(program: &Path) -> Self {
        Self::start_with(program, &[])
    }

    /// The same, with more in its environment.
    fn start_with(program: &Path, environment: &[(&str, &str)]) -> Self {
        let mut shell = Command::new("bash")
            .args([
                "-c",
                r#"exec 3<&0; "$0" "$@" <&3 3<&- >/dev/null & echo $!"#,
            ])
            .arg(program)
            .args(AS_PLAYER)
            .env(PLAYER, OUTPUT)
            .envs(environment.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pid = String::new();
        let said = shell.stdout.take().unwrap();
        BufReader::new(said).read_line(&mut pid).unwrap();
        let orders = shell.stdin.take().unwrap();
        shell.wait().unwrap();
        Self {
            orders,
            pid: pid.trim().parse().unwrap(),
        }
    }

    fn tell(&mut self, what: &str) {
        writeln!(self.orders, "{what}").unwrap();
    }

    fn playing(mut self, level: f32) -> Self {
        self.tell(&level.to_string());
        self
    }
}

fn running_apps() -> RunningApps {
    let apps = RunningApps::new(Some(server_name()));
    eventually("there is a list", || apps.list().ok());
    apps
}

/// The list once it has `count` apps, by their names.
fn listed(apps: &RunningApps, count: usize) -> Vec<CastableApp> {
    let mut last = Vec::new();
    let began = std::time::Instant::now();
    while began.elapsed() < 10_000 * MS {
        last = apps.list().unwrap();
        if last.len() == count {
            last.sort_by(|a, b| (&a.name, &a.window_title).cmp(&(&b.name, &b.window_title)));
            return last;
        }
        std::thread::sleep(20 * MS);
    }
    panic!("not {count} apps: {last:#?}");
}

fn names(list: &[CastableApp]) -> Vec<&str> {
    list.iter().map(|app| app.name.as_str()).collect()
}

/// Fails unless `app` is heard, and nothing louder than `level`.
fn assert_hears_only(apps: &RunningApps, app: &CastableApp, level: f32) {
    let mut ear = Ear::on(&*apps.open(&app.id).unwrap());
    ear.wait_for(level, 1000 * MS);
    ear.assert_only_up_to(level);
    ear.end().unwrap();
}

/// The players of the stage are ours, and they play all the while.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn each_app_is_listed_once_and_ours_never() {
    let stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    assert_eq!(apps.list().unwrap(), []);

    let mut one = Stranger::start(&programs.get("one")).playing(CHOSEN);
    one.tell(&QUIET.to_string());
    let _other = Stranger::start(&programs.get("other")).playing(OTHER);
    let event = [(CLAIMS, "media.role=event")];
    let _message = Stranger::start_with(&programs.get("message"), &event).playing(OTHER);
    eventually("all of them play", || {
        let streams = stage.server.sink_inputs(|_| ()).unwrap();
        (streams.len() == 6).then_some(())
    });

    let list = listed(&apps, 2);
    assert_eq!(names(&list), ["Player (one)", "Player (other)"]);
    let path = programs.get("one");
    assert_eq!(Some(list[0].remember_key.as_str()), path.to_str());
    assert!(list.iter().all(|app| app.window_title.is_none()));
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for_both(CHOSEN, QUIET, 1000 * MS);
    ear.assert_only_up_to(CHOSEN + QUIET);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_game_is_not_heard_with_the_launcher_that_is_cast() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let mut launcher = Stranger::start(&programs.get("launcher")).playing(CHOSEN);
    let list = listed(&apps, 1);
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for(CHOSEN, 300 * MS);

    // Started while its launcher is being cast.
    let game = programs.get("game");
    launcher.tell(&format!("launch {OTHER} {}", game.display()));
    let list = listed(&apps, 2);
    assert_eq!(names(&list), ["Player (game)", "Player (launcher)"]);
    let heard = ear.time_of(CHOSEN);
    ear.wait_for(CHOSEN, heard + 1000 * MS);
    ear.assert_only_up_to(CHOSEN);

    assert_hears_only(&apps, &list[0], OTHER);
    ear.end().unwrap();
}

/// As two apps in Python, of which one started the other.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_game_on_the_runner_of_its_launcher_is_not_heard_with_it() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let mut launcher = Stranger::start(&programs.get("python3")).playing(CHOSEN);
    let list = listed(&apps, 1);
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for(CHOSEN, 300 * MS);

    // The same program, with another command line.
    let game = programs.0.path().join("./python3");
    launcher.tell(&format!("launch {OTHER} {}", game.display()));
    let list = listed(&apps, 2);
    let title = Some(launcher.pid.to_string());
    let game = list.iter().find(|app| app.window_title != title).unwrap();
    assert_hears_only(&apps, game, OTHER);
    ear.assert_only_up_to(CHOSEN);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_helper_of_the_same_program_is_heard_with_it() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let browser = programs.get("browser");
    let mut main = Stranger::start(&browser).playing(QUIET);
    let list = listed(&apps, 1);
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for(QUIET, 300 * MS);

    main.tell(&format!("launch {CHOSEN} {}", browser.display()));
    ear.wait_for_both(CHOSEN, QUIET, 300 * MS);
    assert_eq!(listed(&apps, 1), list);
    ear.assert_only_up_to(CHOSEN + QUIET);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn two_copies_of_a_program_are_told_apart() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let program = programs.get("twice");
    let copies = [CHOSEN, OTHER].map(|level| (Stranger::start(&program).playing(level), level));

    let list = listed(&apps, 2);
    assert_eq!(names(&list), ["Player (twice)"; 2]);
    assert_eq!(list[0].remember_key, list[1].remember_key);
    for (copy, level) in &copies {
        let title = Some(copy.pid.to_string());
        let app = list.iter().find(|app| app.window_title == title);
        assert_hears_only(&apps, app.unwrap(), *level);
    }
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_program_that_claims_to_be_another_is_not_heard_with_it() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let victim = Stranger::start(&programs.get("victim")).playing(CHOSEN);
    let list = listed(&apps, 1);
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for(CHOSEN, 300 * MS);

    // One whose streams claim it all, and one whose connection does so, but for
    // the program. libpulse itself takes the claims in this variable.
    let pid = format!("application.process.id={}", victim.pid);
    let streams = format!("{pid};application.process.binary=victim;application.name=Player");
    let connection = format!("{pid} pipewire.access.portal.app_id=org.example.Victim");
    let by_stream = Stranger::start_with(&programs.get("streams"), &[(CLAIMS, &streams)]);
    let by_connection =
        Stranger::start_with(&programs.get("connection"), &[("PULSE_PROP", &connection)]);
    let _by_stream = by_stream.playing(OTHER);
    let by_connection = by_connection.playing(OTHER);

    let list = listed(&apps, 3);
    assert_eq!(
        names(&list),
        ["Player (connection)", "Player (streams)", "Player (victim)"]
    );
    let heard = ear.time_of(CHOSEN);
    ear.wait_for(CHOSEN, heard + 1000 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.end().unwrap();

    // What is known by its connection alone is cast by that, and ends with it.
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for(OTHER, 1000 * MS);
    drop(by_connection);
    let ended = ear.wait_for_end();
    assert!(
        matches!(ended, Some(CaptureError::ProcessExited)),
        "{ended:?}"
    );
    let again = apps.open(&list[0].id);
    assert!(matches!(again, Err(CaptureError::AppGone)));
}

/// Two in sandboxes that name one Flatpak app. Any program can do so, so that
/// joins nothing.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_connection_ends_the_cast_that_began_after_it_had_gone() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    // As from a sandbox: this id is nothing outside.
    let sandboxed = "application.process.id=999999999 \
                     pipewire.access.portal.app_id=org.example.App";
    let start = |name: &str| {
        Stranger::start_with(&programs.get(name), &[("PULSE_PROP", sandboxed)]).playing(CHOSEN)
    };
    let one = start("sandboxed");
    let _other = start("sandboxed");
    let list = listed(&apps, 2);
    assert_ne!(list[0].window_title, list[1].window_title);

    // Which of the two `one` is, only its end shows.
    let sources = [&list[0], &list[1]].map(|app| (app, apps.open(&app.id).unwrap()));
    drop(one);
    let left = listed(&apps, 1);
    let (_, gone) = sources
        .iter()
        .find(|(app, _)| app.id != left[0].id)
        .unwrap();
    let ended = Ear::on(&**gone).wait_for_end();
    assert!(
        matches!(ended, Some(CaptureError::ProcessExited)),
        "{ended:?}"
    );
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn an_app_that_is_cast_stays_listed_until_it_closes() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let mut player = Stranger::start(&programs.get("player")).playing(CHOSEN);
    let list = listed(&apps, 1);
    let mut ear = Ear::on(&*apps.open(&list[0].id).unwrap());
    ear.wait_for(CHOSEN, 300 * MS);

    player.tell("stop");
    std::thread::sleep(500 * MS);
    assert_eq!(apps.list().unwrap(), list, "it has no stream now");
    ear.forget();
    player.tell(&QUIET.to_string());
    ear.wait_for(QUIET, 300 * MS);
    ear.assert_only_up_to(QUIET);

    drop(player);
    let ended = ear.wait_for_end();
    assert!(
        matches!(ended, Some(CaptureError::ProcessExited)),
        "{ended:?}"
    );
    let again = apps.open(&list[0].id);
    assert!(matches!(again, Err(CaptureError::AppGone)));
    listed(&apps, 0);
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_list_comes_back_after_its_connection_is_lost() {
    let stage = Stage::set();
    let ours = || {
        let ours = stage.server.clients(|client| {
            (client.name.as_deref() == Some("Thaumic Cast")).then_some(client.index)
        });
        ours.unwrap().into_iter().flatten().collect::<Vec<_>>()
    };
    let before = ours();
    let apps = running_apps();
    let new = ours().into_iter().find(|index| !before.contains(index));
    let new = new.unwrap();

    let killed = stage.server.ask(|context, answer| {
        let mut introspect = context.introspect();
        introspect.kill_client(new, move |done| answer.give(done))
    });
    assert!(killed.unwrap());
    eventually("the connection goes", || {
        (!ours().contains(&new)).then_some(())
    });
    eventually("there is a list again", || apps.list().ok());
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_server_that_does_not_answer_holds_nobody_up() {
    let _stage = Stage::set();
    let programs = Programs::new();
    let apps = running_apps();
    let _player = Stranger::start(&programs.get("player")).playing(CHOSEN);
    let list = listed(&apps, 1);
    let source = apps.open(&list[0].id).unwrap();

    let held = Held::now();
    let began = std::time::Instant::now();
    std::thread::scope(|all| {
        for _ in 0..3 {
            all.spawn(|| assert!(apps.list().is_err()));
        }
        all.spawn(|| assert!(source.start(Arc::new(Deaf)).is_err()));
    });
    // Each at once, and none after the other.
    let took = began.elapsed();
    assert!(took < 8000 * MS, "{took:?}");
    assert!(apps.list().is_err(), "nor on a new connection");

    drop(held);
    assert_eq!(listed(&apps, 1), list);
    assert_hears_only(&apps, &list[0], CHOSEN);
}
