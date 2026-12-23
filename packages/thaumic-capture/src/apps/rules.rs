//! Which process stands for an app.
//!
//! Process loopback takes a process and its children, so the one to capture
//! must be an ancestor of whatever sounds, and of as little else as possible.
//! It is the nearest one with a window: a browser sounds in a child, but its
//! window belongs to the parent, and a game started by a launcher has a window
//! of its own.

use std::collections::{BTreeMap, HashMap, HashSet};

use thaumic_core::capture::CastableApp;

/// A running process.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProcessInfo {
    /// The id of the process that started it, which may have been reused.
    pub parent: u32,
    /// When it was created, if that may be known.
    pub created: Option<u64>,
    /// Its executable, if that may be known.
    pub path: Option<String>,
    /// The id of its app, if it is one that was installed as a package.
    pub package: Option<String>,
}

/// The process that runs the packaged app `package`. Of several it is the
/// oldest, which started the others.
pub(crate) fn process_of(processes: &HashMap<u32, ProcessInfo>, package: &str) -> Option<u32> {
    let runs_it = |info: &ProcessInfo| {
        let its = info.package.as_deref();
        its.is_some_and(|its| its.eq_ignore_ascii_case(package))
    };
    processes
        .iter()
        .filter(|(_, info)| runs_it(info))
        .filter_map(|(pid, info)| Some((info.created?, *pid)))
        .min()
        .map(|(_, pid)| pid)
}

/// What runs on the computer.
#[derive(Debug, Default)]
pub(crate) struct Running {
    pub processes: HashMap<u32, ProcessInfo>,
    /// The process and the title of each window a user can see, topmost first.
    pub windows: Vec<(u32, String)>,
    /// The process of each audio session.
    pub sessions: Vec<u32>,
    /// The process of the desktop and the taskbar. It is the parent of nearly
    /// everything, so taking it would be taking nearly the whole computer.
    pub shell: Option<u32>,
    /// This process.
    pub me: u32,
    /// The processes that are being captured.
    pub captured: HashSet<u32>,
}

impl Running {
    /// The apps with a window or an audio session, by the process that stands
    /// for each, with the title of its topmost window.
    pub fn apps(&self) -> BTreeMap<u32, Option<String>> {
        let mut apps: BTreeMap<u32, Option<String>> = BTreeMap::new();
        // One being captured stays, should it have lost both.
        for pid in &self.captured {
            if self.processes.contains_key(pid) {
                apps.entry(*pid).or_default();
            }
        }
        let windows = self.windows.iter().map(|(pid, _)| pid);
        for pid in self.sessions.iter().chain(windows) {
            if let Some(app) = self.app_of(*pid) {
                apps.entry(app).or_default();
            }
        }
        self.fold_into_windowless(&mut apps);
        for (pid, title) in &self.windows {
            // Itself, or the one it was folded into.
            let app = self.app_of(*pid);
            let app = app.and_then(|app| self.lineage(app).find(|pid| apps.contains_key(pid)));
            if let Some(shown) = app.and_then(|app| apps.get_mut(&app)) {
                shown.get_or_insert_with(|| title.clone());
            }
        }
        apps
    }

    /// The process that stands for the app `pid` belongs to. `None` for the
    /// shell, for us and for what we started ourselves.
    fn app_of(&self, pid: u32) -> Option<u32> {
        let path = &self.processes.get(&pid)?.path;
        let mut topmost = None;
        for at in self.lineage(pid) {
            if self.shell == Some(at) {
                break;
            }
            if at == self.me {
                return None;
            }
            // One being captured stands for itself, or an app that hides its
            // window meanwhile would come back as another.
            if self.captured.contains(&at) || self.has_window(at) {
                return Some(at);
            }
            if at == pid || (path.is_some() && self.processes[&at].path == *path) {
                topmost = Some(at);
            }
        }
        topmost
    }

    /// `pid` and its ancestors. One counts only if it was created before its
    /// child: the id of a parent that has exited can be another's by now. That
    /// also ends it, whatever the ids say.
    fn lineage(&self, pid: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(Some(pid), |pid| {
            let child = self.processes.get(pid)?;
            let parent = self.processes.get(&child.parent)?;
            (parent.created? < child.created?).then_some(child.parent)
        })
    }

    fn has_window(&self, pid: u32) -> bool {
        self.windows.iter().any(|(owner, _)| *owner == pid)
    }

    /// Folds an app into an ancestor in the list that has no window and is the
    /// same program, so that one that shows its window from a child is listed
    /// once.
    fn fold_into_windowless(&self, apps: &mut BTreeMap<u32, Option<String>>) {
        let folded: Vec<u32> = apps
            .keys()
            .copied()
            .filter(|pid| !self.captured.contains(pid))
            .filter(|pid| {
                let path = &self.processes[pid].path;
                path.is_some()
                    && self.lineage(*pid).skip(1).any(|above| {
                        apps.contains_key(&above)
                            && !self.has_window(above)
                            && self.processes[&above].path == *path
                    })
            })
            .collect();
        for pid in folded {
            apps.remove(&pid);
        }
    }
}

/// Gives the apps that share a name the titles of their windows.
pub(crate) fn tell_apart(apps: Vec<(CastableApp, Option<String>)>) -> Vec<CastableApp> {
    let mut named: HashMap<String, usize> = HashMap::new();
    for (app, _) in &apps {
        *named.entry(app.name.clone()).or_default() += 1;
    }
    apps.into_iter()
        .map(|(app, title)| CastableApp {
            window_title: title.filter(|_| named[&app.name] > 1),
            ..app
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: u32 = 10;
    const ME: u32 = 20;

    /// A computer with the shell and this app, whose window is open.
    fn computer() -> Running {
        let mut computer = Running {
            shell: Some(SHELL),
            me: ME,
            ..Running::default()
        };
        computer
            .runs(SHELL, 0, "explorer.exe")
            .shows(SHELL, "Desktop");
        computer
            .runs(ME, SHELL, "thaumic.exe")
            .shows(ME, "Thaumic Cast");
        computer
    }

    impl Running {
        /// Starts a process. A higher id is a later one.
        fn runs(&mut self, pid: u32, parent: u32, path: &str) -> &mut Self {
            let info = ProcessInfo {
                parent,
                created: Some(pid.into()),
                path: Some(path.into()),
                package: None,
            };
            self.processes.insert(pid, info);
            self
        }

        fn shows(&mut self, pid: u32, title: &str) -> &mut Self {
            self.windows.push((pid, title.into()));
            self
        }

        fn sounds(&mut self, pid: u32) -> &mut Self {
            self.sessions.push(pid);
            self
        }

        fn created(&mut self, pid: u32, created: Option<u64>) -> &mut Self {
            self.processes.get_mut(&pid).unwrap().created = created;
            self
        }

        /// Each app's process and title.
        fn listed(&self) -> Vec<(u32, String)> {
            let apps = self.apps().into_iter();
            apps.map(|(pid, title)| (pid, title.unwrap_or_default()))
                .collect()
        }
    }

    fn app(pid: u32, title: &str) -> (u32, String) {
        (pid, title.into())
    }

    #[test]
    fn a_packaged_app_is_its_oldest_process() {
        let mut computer = computer();
        for pid in [102, 100, 101] {
            computer.runs(pid, SHELL, "player.exe");
            computer.processes.get_mut(&pid).unwrap().package = Some("Player_1!App".into());
        }
        computer.created(101, None);
        assert_eq!(process_of(&computer.processes, "player_1!App"), Some(100));
        assert_eq!(process_of(&computer.processes, "Other_1!App"), None);
    }

    #[test]
    fn a_browser_that_sounds_in_a_child_is_its_windows_process() {
        let mut computer = computer();
        computer
            .runs(100, SHELL, "browser.exe")
            .runs(101, 100, "browser.exe")
            .runs(102, 100, "browser.exe");
        computer.shows(100, "News").shows(100, "Music").sounds(102);
        assert_eq!(computer.listed(), [app(100, "News")]);
    }

    #[test]
    fn a_paused_app_is_listed_by_its_window() {
        let mut computer = computer();
        computer.runs(100, SHELL, "player.exe").shows(100, "Song");
        assert_eq!(computer.listed(), [app(100, "Song")]);
        computer.sounds(100);
        assert_eq!(computer.listed(), [app(100, "Song")]);
    }

    #[test]
    fn a_web_view_is_its_host() {
        let mut computer = computer();
        computer.runs(100, SHELL, "host.exe").shows(100, "Host");
        computer
            .runs(101, 100, "view.exe")
            .runs(102, 101, "view.exe");
        computer.sounds(102);
        assert_eq!(computer.listed(), [app(100, "Host")]);
    }

    #[test]
    fn a_game_is_not_its_launcher() {
        let mut computer = computer();
        computer.runs(100, SHELL, "launcher.exe").shows(100, "Shop");
        computer.runs(101, 100, "game.exe").shows(101, "Game");
        computer.sounds(101);
        let both = [app(100, "Shop"), app(101, "Game")];
        assert_eq!(computer.listed(), both);
    }

    #[test]
    fn a_player_in_a_terminal_is_the_terminal() {
        let mut computer = computer();
        computer.runs(100, SHELL, "terminal.exe").shows(100, "~");
        computer
            .runs(101, 100, "sh.exe")
            .runs(102, 101, "player.exe");
        computer.sounds(102);
        assert_eq!(computer.listed(), [app(100, "~")]);
    }

    #[test]
    fn an_app_with_no_window_is_the_topmost_of_its_program() {
        let mut computer = computer();
        computer
            .runs(100, SHELL, "tray.exe")
            .runs(101, 100, "tray.exe")
            .runs(102, 101, "tray.exe");
        assert_eq!(computer.listed(), [], "nothing tells of it");
        computer.sounds(102);
        assert_eq!(computer.listed(), [app(100, "")]);
    }

    #[test]
    fn another_program_above_an_app_with_no_window_is_left_out() {
        let mut computer = computer();
        computer.runs(100, SHELL, "service.exe");
        computer.runs(101, 100, "tray.exe").sounds(101);
        assert_eq!(computer.listed(), [app(101, "")]);
    }

    #[test]
    fn neither_the_shell_nor_this_app_is_listed() {
        let mut computer = computer();
        computer.sounds(SHELL).sounds(ME);
        // Our own view, with our window open and hidden.
        computer.runs(21, ME, "view.exe").runs(22, 21, "view.exe");
        computer.sounds(22);
        assert_eq!(computer.listed(), []);
        computer.windows.retain(|(pid, _)| *pid != ME);
        assert_eq!(computer.listed(), []);
    }

    #[test]
    fn what_started_this_app_does_not_get_its_title() {
        let mut computer = computer();
        computer
            .runs(15, SHELL, "terminal.exe")
            .runs(ME, 15, "thaumic.exe");
        computer.shows(15, "~");
        assert_eq!(computer.listed(), [app(15, "~")]);
    }

    #[test]
    fn an_app_with_a_window_that_we_started_is_listed() {
        let mut computer = computer();
        computer.runs(100, ME, "browser.exe").shows(100, "Help");
        assert_eq!(computer.listed(), [app(100, "Help")]);
    }

    #[test]
    fn a_reused_parent_id_is_not_followed() {
        let mut computer = computer();
        computer.runs(100, SHELL, "other.exe").shows(100, "Other");
        computer.runs(101, 100, "tray.exe").sounds(101);
        computer.created(100, Some(500));
        assert!(computer.listed().contains(&app(101, "")));
    }

    #[test]
    fn an_unknown_age_ends_the_climb() {
        for unknown in [100, 101] {
            let mut computer = computer();
            computer.runs(100, SHELL, "host.exe").shows(100, "Host");
            computer.runs(101, 100, "child.exe").sounds(101);
            computer.created(unknown, None);
            assert!(computer.listed().contains(&app(101, "")));
        }
    }

    #[test]
    fn processes_that_name_each_other_end_the_climb() {
        let mut computer = computer();
        computer.runs(100, 101, "a.exe").runs(101, 100, "b.exe");
        computer.created(100, Some(1)).created(101, Some(1));
        computer.runs(102, 102, "c.exe");
        computer.sounds(100).sounds(102);
        assert_eq!(computer.listed(), [app(100, ""), app(102, "")]);
    }

    #[test]
    fn unreadable_programs_are_not_taken_for_one() {
        let mut computer = computer();
        computer.runs(100, SHELL, "").runs(101, 100, "").sounds(101);
        for pid in [100, 101] {
            computer.processes.get_mut(&pid).unwrap().path = None;
        }
        assert_eq!(computer.listed(), [app(101, "")]);
    }

    #[test]
    fn a_session_whose_process_has_gone_is_nothing() {
        let mut computer = computer();
        computer.sounds(999);
        assert_eq!(computer.listed(), []);
    }

    #[test]
    fn an_app_whose_window_is_a_childs_is_listed_once() {
        let mut computer = computer();
        computer.runs(100, SHELL, "app.exe").sounds(100);
        computer.runs(101, 100, "app.exe").shows(101, "Window");
        assert_eq!(computer.listed(), [app(100, "Window")]);
        // Another program with a window stays.
        computer.runs(102, 100, "game.exe").shows(102, "Game");
        let both = [app(100, "Window"), app(102, "Game")];
        assert_eq!(computer.listed(), both);
    }

    #[test]
    fn a_captured_app_stays_the_same_when_its_window_goes() {
        let mut computer = computer();
        computer
            .runs(100, SHELL, "app.exe")
            .runs(101, 100, "app.exe");
        computer.runs(102, 101, "app.exe").sounds(102);
        computer.captured.insert(101);
        assert_eq!(computer.listed(), [app(101, "")]);
        computer.sessions.clear();
        assert_eq!(computer.listed(), [app(101, "")]);
        computer.shows(102, "Back");
        assert_eq!(computer.listed(), [app(101, "Back")]);
        computer.processes.remove(&101);
        assert!(!computer.listed().iter().any(|(pid, _)| *pid == 101));
    }

    #[test]
    fn only_apps_that_share_a_name_get_a_title() {
        let app = |id: &str, name: &str| CastableApp {
            id: id.into(),
            remember_key: String::new(),
            name: name.into(),
            window_title: None,
            icon: None,
            blocked: false,
        };
        let apps = tell_apart(vec![
            (app("1", "Browser"), Some("News".into())),
            (app("2", "Player"), Some("Song".into())),
            (app("3", "Browser"), None),
        ]);
        let titles: Vec<_> = apps.iter().map(|app| app.window_title.as_deref()).collect();
        assert_eq!(titles, [Some("News"), None, None]);
    }
}
