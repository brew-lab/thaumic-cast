//! Which app a stream of the sound server belongs to.
//!
//! A stream belongs to a connection, and that says which process it is of. It
//! is only a claim: the server checks none of it, and a program in a sandbox
//! gives the id that its process has in there. So the claim counts only if that
//! process runs the program that the connection names. If not, the connection
//! is an app by itself: it may be listed twice then, but no app is ever given
//! the sound of another because of a wrong id.
//!
//! What is not caught is a program that names both the id and the program of
//! another. That can only add its own sound to the other's.
//!
//! PipeWire names the Flatpak app of a connection. That is not used, as any
//! program can name one for itself, and the server does not correct it.

use std::collections::BTreeMap;

use thaumic_core::capture::CastableApp;

use super::{id, lineage};

/// What Linux adds to the path of a program that was replaced while it ran, as
/// by an update.
const DELETED: &str = " (deleted)";

/// The programs that run others, by how their file names begin. Each app on one of
/// them has the same path.
const RUNNERS: [&str; 11] = [
    "dotnet", "electron", "gjs", "java", "mono", "node", "perl", "pypy", "python", "ruby", "wine",
];

/// Electron's helpers all have this argument, and the apps on it do not.
const HELPER: &str = "--type=";

/// A connection to the sound server, by what it says of itself.
#[derive(Debug, Clone, Default)]
pub(crate) struct Client {
    /// The server's own number for it, not used again while the server runs.
    pub index: u32,
    /// The process that it says it is of.
    pub pid: Option<u32>,
    /// The file name of the program that it says it is of.
    pub program: Option<String>,
    /// What it calls itself.
    pub name: Option<String>,
}

/// A stream that plays or is paused.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stream {
    /// Its connection. A module of the server has none.
    pub client: Option<u32>,
    /// A sound of the desktop, such as that of a message.
    pub is_event: bool,
}

/// A running process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProcessInfo {
    pub parent: u32,
    /// When it was started, in the steps that Linux counts in.
    pub started: u64,
    /// The path of its program, if that may be known.
    pub path: Option<String>,
    /// Its command line as it is, if its program is one that [runs others](RUNNERS).
    pub command: Option<String>,
}

impl ProcessInfo {
    /// From `/proc/<pid>/stat`, and where `/proc/<pid>/exe` leads. The command
    /// line is left out.
    pub fn read(stat: &str, exe: Option<&str>) -> Option<Self> {
        // The name before that is the program's own choice, brackets and all.
        let (_, fields) = stat.rsplit_once(')')?;
        let mut fields = fields.split_whitespace();
        Some(Self {
            parent: fields.nth(1)?.parse().ok()?,
            started: fields.nth(17)?.parse().ok()?,
            path: exe.map(|path| without_deleted(path).to_owned()),
            command: None,
        })
    }

    /// Whether its program says nothing of which app it is.
    pub fn runs_another(&self) -> bool {
        let program = self.path.as_deref().map(file_name);
        program.is_some_and(|name| RUNNERS.iter().any(|runner| name.starts_with(runner)))
    }

    /// Whether this is the same app as `parent`, which started it. If in doubt it
    /// is not: an app that is listed twice is better than two that are one.
    fn is_part_of(&self, parent: &Self) -> bool {
        let is_helper = |command: &String| command.contains(HELPER);
        self.path.is_some()
            && self.path == parent.path
            && (!self.runs_another()
                || self.command.as_ref().is_some_and(is_helper)
                || (self.command.is_some() && self.command == parent.command))
    }
}

/// One running copy of an app.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RunningCopy {
    /// A process and those below it that are the same app.
    Process { pid: u32, started: u64 },
    /// One connection. The rest is what it says of itself: after a restart of
    /// the server its number can be another's.
    Client {
        index: u32,
        pid: Option<u32>,
        program: Option<String>,
    },
}

impl RunningCopy {
    /// The copy that `client` belongs to. `None` for `me`, which is us, and for
    /// what we started. `known` tells what is known of a process.
    pub fn of(
        client: &Client,
        known: impl Fn(u32) -> Option<ProcessInfo>,
        me: u32,
    ) -> Option<Self> {
        let itself = || Self::Client {
            index: client.index,
            pid: client.pid,
            program: client.program.clone(),
        };
        let Some((pid, info)) = client.pid.and_then(|pid| Some((pid, known(pid)?))) else {
            return Some(itself());
        };
        let age = |pid| known(pid).map(|info| (info.parent, info.started));
        let line: Vec<u32> = lineage(age, pid).collect();
        if line.contains(&me) {
            return None;
        }
        if info.path.is_none() || info.path.as_deref().map(file_name) != client.program.as_deref() {
            return Some(itself());
        }
        // A browser sounds in a child of the process that the user started. Ends
        // at the first other program: a game is not its launcher, nor is a second
        // player that was started from a terminal the first.
        let (mut top, mut top_info) = (pid, info);
        for parent in line.into_iter().skip(1) {
            match known(parent).filter(|parent| top_info.is_part_of(parent)) {
                Some(info) => (top, top_info) = (parent, info),
                None => break,
            }
        }
        Some(Self::Process {
            pid: top,
            started: top_info.started,
        })
    }

    /// Names it in the list, and never another copy.
    pub fn id(&self) -> String {
        match self {
            Self::Process { pid, started } => id(*pid, Some(*started)),
            Self::Client {
                index,
                pid,
                program,
            } => {
                let program = program.as_deref().unwrap_or_default();
                format!("client:{index}:{}:{program}", pid.unwrap_or_default())
            }
        }
    }

    /// Tells it from another copy of the same name.
    pub fn title(&self) -> String {
        match self {
            Self::Process { pid, .. } => pid.to_string(),
            Self::Client { index, .. } => format!("#{index}"),
        }
    }
}

/// The apps that have a stream.
pub(crate) fn sounding(
    streams: &[Stream],
    clients: &[Client],
    known: impl Fn(u32) -> Option<ProcessInfo>,
    me: u32,
) -> BTreeMap<RunningCopy, CastableApp> {
    let mut apps = BTreeMap::new();
    // The oldest first, so that an app with several keeps its name.
    let mut clients: Vec<&Client> = clients.iter().collect();
    clients.sort_by_key(|client| client.index);
    for client in clients {
        let sounds = |stream: &Stream| stream.client == Some(client.index) && !stream.is_event;
        if !streams.iter().any(sounds) {
            continue;
        }
        let Some(copy) = RunningCopy::of(client, &known, me) else {
            continue;
        };
        let name = shown_name(client);
        let path = match copy {
            RunningCopy::Process { pid, .. } => known(pid).and_then(|info| info.path),
            RunningCopy::Client { .. } => None,
        };
        let app = CastableApp {
            id: copy.id(),
            // The name of a connection is a claim, so it is never taken for a path.
            remember_key: path.unwrap_or_else(|| format!("client:{name}")),
            name,
            window_title: None,
            icon: None,
            blocked: false,
        };
        apps.entry(copy).or_insert(app);
    }
    apps
}

/// What `client` calls itself, and its program where that says something else:
/// many give the name of a library, such as "Chromium" or "SDL Application".
fn shown_name(client: &Client) -> String {
    let name = client
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty());
    match (name, client.program.as_deref()) {
        (Some(name), Some(program)) => {
            let (low, its) = (name.to_lowercase(), program.to_lowercase());
            if low.contains(&its) || its.contains(&low) {
                name.to_owned()
            } else {
                format!("{name} ({program})")
            }
        }
        (Some(name), None) | (None, Some(name)) => name.to_owned(),
        (None, None) => format!("#{}", client.index),
    }
}

/// The path or name of a program, also when it was replaced while it ran.
pub(crate) fn without_deleted(path: &str) -> &str {
    path.strip_suffix(DELETED).unwrap_or(path)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const ME: u32 = 20;

    /// A computer with the desktop's session, a terminal and this app.
    #[derive(Default)]
    struct Computer {
        processes: HashMap<u32, ProcessInfo>,
        clients: Vec<Client>,
        streams: Vec<Stream>,
    }

    impl Computer {
        fn new() -> Self {
            let mut computer = Self::default();
            computer
                .runs(1, 0, "/usr/lib/systemd/systemd")
                .runs(10, 1, "/usr/bin/bash")
                .runs(ME, 1, "/usr/bin/thaumic-cast");
            computer
        }

        /// Starts a process. A higher id is a later one.
        fn runs(&mut self, pid: u32, parent: u32, path: &str) -> &mut Self {
            let info = ProcessInfo {
                parent,
                started: pid.into(),
                path: Some(path.into()),
                command: None,
            };
            self.processes.insert(pid, info);
            self
        }

        /// The same, with a command line.
        fn runs_with(&mut self, pid: u32, parent: u32, path: &str, command: &str) -> &mut Self {
            self.runs(pid, parent, path);
            self.processes.get_mut(&pid).unwrap().command = Some(command.into());
            self
        }

        /// One more connection with a stream, whose number is returned.
        fn connects(&mut self, pid: u32, program: &str, name: &str) -> u32 {
            let index = self.clients.len() as u32 + 100;
            self.clients.push(Client {
                index,
                pid: Some(pid),
                program: Some(program.into()),
                name: Some(name.into()),
            });
            self.streams.push(Stream {
                client: Some(index),
                is_event: false,
            });
            index
        }

        fn apps(&self) -> Vec<(RunningCopy, CastableApp)> {
            let known = |pid| self.processes.get(&pid).cloned();
            let apps = sounding(&self.streams, &self.clients, known, ME);
            apps.into_iter().collect()
        }

        /// The id, name and lasting key of each app.
        fn listed(&self) -> Vec<(String, String, String)> {
            let apps = self.apps().into_iter();
            apps.map(|(_, app)| (app.id, app.name, app.remember_key))
                .collect()
        }
    }

    fn app(id: &str, name: &str, key: &str) -> (String, String, String) {
        (id.into(), name.into(), key.into())
    }

    #[test]
    fn a_browser_that_sounds_in_a_child_is_the_process_the_user_started() {
        let mut computer = Computer::new();
        computer
            .runs(100, 1, "/opt/chrome/chrome")
            .runs(101, 100, "/opt/chrome/chrome")
            .runs(102, 101, "/opt/chrome/chrome");
        computer.connects(102, "chrome", "Google Chrome");
        computer.connects(100, "chrome", "Google Chrome input");
        let chrome = app("100:100", "Google Chrome", "/opt/chrome/chrome");
        assert_eq!(computer.listed(), [chrome]);
    }

    #[test]
    fn a_game_is_not_its_launcher() {
        let mut computer = Computer::new();
        computer
            .runs(100, 1, "/usr/bin/steam")
            .runs(101, 100, "/usr/bin/steam")
            .runs(102, 101, "/usr/bin/sh")
            .runs(103, 102, "/games/portal");
        let shop = app("100:100", "Steam", "/usr/bin/steam");
        let game = app("103:103", "Portal", "/games/portal");
        computer.connects(103, "portal", "Portal");
        assert_eq!(computer.listed(), std::slice::from_ref(&game));
        computer.connects(101, "steam", "Steam");
        assert_eq!(computer.listed(), [shop, game]);
    }

    #[test]
    fn an_app_is_not_what_it_started_on_the_same_runner() {
        for (path, launcher, game) in [
            (
                "/usr/bin/python3.12",
                "python3\0/opt/launcher.py",
                "python3\0/opt/game.py",
            ),
            (
                "/usr/lib/jvm/java-21/bin/java",
                "java\0-jar\0/opt/launcher.jar",
                "java\0-Xmx2G\0-cp\0/opt/game\0Main",
            ),
            (
                "/usr/lib/electron33/electron",
                "electron\0/usr/lib/launcher/app.asar",
                "electron\0/usr/lib/game/app.asar",
            ),
        ] {
            let mut computer = Computer::new();
            computer
                .runs_with(100, 1, path, launcher)
                .runs_with(101, 100, path, game);
            computer.connects(100, file_name(path), "Launcher");
            computer.connects(101, file_name(path), "Game");
            let ids: Vec<_> = computer.listed().into_iter().map(|(id, ..)| id).collect();
            assert_eq!(ids, ["100:100", "101:101"], "{path}");

            // Nothing is known of what it runs, as after it has ended.
            for process in computer.processes.values_mut() {
                process.command = None;
            }
            assert_eq!(computer.listed().len(), 2, "{path}");
        }
    }

    #[test]
    fn a_helper_on_a_runner_is_its_app() {
        let electron = "/usr/lib/electron33/electron";
        let python = "/usr/bin/python3.12";
        let mut computer = Computer::new();
        computer
            .runs_with(100, 1, electron, "electron\0/usr/lib/chat/app.asar")
            // Those that Chromium forks have it all in one.
            .runs_with(101, 100, electron, "electron --type=zygote --no-sandbox")
            .runs_with(102, 101, electron, "electron\0--type=utility\0--lang=en")
            .runs_with(200, 1, python, "python3\0/opt/player.py")
            .runs_with(201, 200, python, "python3\0/opt/player.py");
        computer.connects(102, "electron", "Chat");
        computer.connects(201, "python3.12", "Player");
        let ids: Vec<_> = computer.listed().into_iter().map(|(id, ..)| id).collect();
        assert_eq!(ids, ["100:100", "200:200"]);
    }

    #[test]
    fn two_copies_of_a_program_are_two_apps() {
        let mut computer = Computer::new();
        computer
            .runs(100, 10, "/usr/bin/mpv")
            .runs(101, 10, "/usr/bin/mpv");
        // From a shell that the second one has open.
        computer
            .runs(102, 101, "/usr/bin/bash")
            .runs(103, 102, "/usr/bin/mpv");
        for pid in [100, 101, 103] {
            computer.connects(pid, "mpv", "mpv");
        }
        let apps = computer.apps();
        let titles: Vec<_> = apps.iter().map(|(copy, _)| copy.title()).collect();
        assert_eq!(titles, ["100", "101", "103"]);
        assert!(apps
            .iter()
            .all(|(_, app)| app.remember_key == "/usr/bin/mpv"));
    }

    #[test]
    fn neither_this_app_nor_what_it_started_is_listed() {
        let mut computer = Computer::new();
        computer
            .runs(21, ME, "/usr/lib/webkit/WebKitWebProcess")
            .runs(22, 21, "/usr/bin/helper");
        computer.connects(ME, "thaumic-cast", "Thaumic Cast");
        computer.connects(21, "WebKitWebProcess", "Thaumic Cast");
        computer.connects(22, "helper", "Helper");
        // It has replaced itself, and its connection does not know it.
        computer.connects(22, "earlier", "Helper");
        assert_eq!(computer.listed(), []);
    }

    #[test]
    fn what_started_this_app_is_not_this_app() {
        let mut computer = Computer::new();
        computer
            .runs(15, 1, "/usr/bin/launcher")
            .runs(ME, 15, "/usr/bin/thaumic-cast");
        computer.connects(15, "launcher", "Launcher");
        assert_eq!(computer.listed().len(), 1);
    }

    #[test]
    fn a_false_process_id_makes_an_app_of_its_own() {
        let mut computer = Computer::new();
        computer
            .runs(100, 1, "/usr/bin/spotify")
            .runs(101, 1, "/usr/bin/liar");
        computer.connects(100, "spotify", "Spotify");
        computer.connects(100, "liar", "Spotify");
        let honest = app("100:100", "Spotify", "/usr/bin/spotify");
        let liar = app(
            "client:101:100:liar",
            "Spotify (liar)",
            "client:Spotify (liar)",
        );
        assert_eq!(computer.listed(), [honest, liar]);
    }

    #[test]
    fn a_false_name_shows_the_program() {
        let mut computer = Computer::new();
        computer.runs(100, 1, "/usr/bin/liar");
        computer.connects(100, "liar", "Spotify");
        let liar = app("100:100", "Spotify (liar)", "/usr/bin/liar");
        assert_eq!(computer.listed(), [liar]);
    }

    #[test]
    fn a_reused_process_id_is_another_copy() {
        let mut computer = Computer::new();
        computer.runs(100, 1, "/usr/bin/mpv");
        computer.connects(100, "mpv", "mpv");
        let before = computer.apps().remove(0).0;
        computer.processes.get_mut(&100).unwrap().started = 500;
        let after = computer.apps().remove(0).0;
        assert_ne!(before, after);
        assert_ne!(before.id(), after.id());

        // Another program has it now, and the connection was left behind.
        computer.runs(100, 1, "/usr/bin/vlc");
        assert_eq!(computer.listed()[0].0, "client:100:100:mpv");
    }

    #[test]
    fn a_flatpak_is_its_connection() {
        let mut computer = Computer::new();
        // The process ids are those in each sandbox. Outside, 2 is the kernel's.
        computer.runs(2, 0, "");
        computer.processes.get_mut(&2).unwrap().path = None;
        computer.connects(2, "spotify", "Spotify");
        computer.connects(2, "spotify", "Spotify");
        computer.connects(77, "vlc", "VLC media player");
        let one = app("client:100:2:spotify", "Spotify", "client:Spotify");
        let other = app("client:101:2:spotify", "Spotify", "client:Spotify");
        let vlc = app(
            "client:102:77:vlc",
            "VLC media player",
            "client:VLC media player",
        );
        assert_eq!(computer.listed(), [one, other, vlc]);
    }

    #[test]
    fn a_connection_that_says_nothing_of_itself_is_an_app() {
        let mut computer = Computer::new();
        let index = computer.connects(0, "", "");
        computer.clients[0] = Client {
            index,
            ..Client::default()
        };
        let nameless = app("client:100:0:", "#100", "client:#100");
        assert_eq!(computer.listed(), [nameless]);
    }

    #[test]
    fn a_program_replaced_by_an_update_is_the_same() {
        let stat = "100 (firefox) S 1 1 1 0 -1 4194560 1 0 0 0 1 2 3 4 20 0 1 0 100 9 9";
        let info = ProcessInfo::read(stat, Some("/usr/lib/firefox (deleted)")).unwrap();
        let mut computer = Computer::new();
        computer.processes.insert(100, info);
        // This child began after the update.
        computer.runs(101, 100, "/usr/lib/firefox");
        computer.connects(101, "firefox", "Firefox");
        let firefox = app("100:100", "Firefox", "/usr/lib/firefox");
        assert_eq!(computer.listed(), [firefox]);
    }

    #[test]
    fn a_process_is_read_past_any_name() {
        let stat = "7 (a) S 9 (b c)) R 42 7 7 0 -1 4194304 1 0 0 0 1 2 3 4 20 0 1 0 1234 9 9\n";
        let info = ProcessInfo::read(stat, None);
        let expected = ProcessInfo {
            parent: 42,
            started: 1234,
            path: None,
            command: None,
        };
        assert_eq!(info, Some(expected));
        assert_eq!(ProcessInfo::read("", None), None);
        assert_eq!(ProcessInfo::read("7 (a) S 1", None), None);
    }

    #[test]
    fn a_module_an_event_and_a_silent_connection_are_no_apps() {
        let mut computer = Computer::new();
        computer.runs(100, 1, "/usr/bin/chat");
        computer.connects(100, "chat", "Chat");
        computer.streams = vec![Stream {
            client: None,
            is_event: false,
        }];
        assert_eq!(computer.listed(), []);
        let mut message = Stream {
            client: Some(100),
            is_event: true,
        };
        computer.streams.push(message);
        assert_eq!(computer.listed(), []);
        message.is_event = false;
        computer.streams.push(message);
        assert_eq!(computer.listed().len(), 1);
    }

    #[test]
    fn the_program_is_shown_only_where_the_name_does_not_tell_it() {
        let shown = |name: &str, program: &str| {
            shown_name(&Client {
                name: Some(name.into()),
                program: Some(program.into()),
                ..Client::default()
            })
        };
        assert_eq!(
            shown("VLC media player (LibVLC 3)", "vlc"),
            "VLC media player (LibVLC 3)"
        );
        assert_eq!(shown("Firefox", "firefox-esr"), "Firefox");
        assert_eq!(shown("Chromium", "Discord"), "Chromium (Discord)");
        assert_eq!(shown(" ", "mpv"), "mpv");
    }
}
