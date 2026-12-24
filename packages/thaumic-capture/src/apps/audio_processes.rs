//! Which app the sound of a process belongs to, on macOS.
//!
//! A tap takes exactly the processes it is given, so an app's helpers must be
//! found, and nobody else's. Most are its descendants. Safari's sound comes
//! from a process that macOS itself starts, and is known only by the process
//! that macOS holds responsible for it. What fits no app, or more than one, is
//! given to none: silence is better than the sound of another app.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::lineage;

/// A process that uses Core Audio.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AudioProcess {
    /// Its number in Core Audio.
    pub object: u32,
    pub pid: u32,
    /// Whether it plays anything now.
    pub sounds: bool,
}

/// What runs on the Mac.
#[derive(Debug, Default)]
pub(crate) struct Mac {
    /// The parent of each process, and when it was created.
    pub processes: HashMap<u32, (u32, u64)>,
    /// The process that macOS holds responsible for each, if that may be known.
    pub responsible: HashMap<u32, u32>,
    /// The processes the system lists as apps, and whether each is in the Dock.
    /// The others are menu bar apps, and helpers of other apps.
    pub open: HashMap<u32, bool>,
    pub audio: Vec<AudioProcess>,
    /// This process.
    pub me: u32,
    /// The apps that are being captured.
    pub captured: HashSet<u32>,
}

impl Mac {
    /// The apps to choose from: those in the Dock, and the menu bar apps that
    /// sound. One being captured stays while it is quiet.
    pub fn apps(&self) -> BTreeSet<u32> {
        let sounding = self.audio.iter().filter(|process| process.sounds);
        let sounding = sounding.filter_map(|process| self.app_of(process.pid));
        let in_dock = self.open.iter().filter(|(_, in_dock)| **in_dock);
        let in_dock = in_dock.map(|(pid, _)| *pid);
        in_dock
            .chain(self.captured.iter().copied())
            .filter(|pid| self.processes.contains_key(pid) && !self.is_ours(*pid))
            .chain(sounding)
            .collect()
    }

    /// The Core Audio numbers of the processes of `app`, sounding or not, in
    /// order.
    pub fn sound_of(&self, app: u32) -> Vec<u32> {
        let its = |process: &&AudioProcess| self.app_of(process.pid) == Some(app);
        let mut objects: Vec<_> = self.audio.iter().filter(its).map(|p| p.object).collect();
        objects.sort_unstable();
        objects
    }

    /// The app that the sound of `pid` belongs to. `None` for us, for what is
    /// part of us, and where it is not certain.
    fn app_of(&self, pid: u32) -> Option<u32> {
        if self.is_ours(pid) {
            return None;
        }
        self.lineage(pid)
            .find(|above| self.is_app(*above))
            .or_else(|| self.app_responsible_for(pid))
    }

    /// The app that is itself responsible for `pid`, unless it is for another
    /// app too: all that was started from one terminal shares the terminal's,
    /// us included. An app that only shares the responsible process with `pid`
    /// tells nothing. The same tool can have started both.
    fn app_responsible_for(&self, pid: u32) -> Option<u32> {
        let responsible = *self.responsible.get(&pid)?;
        // As in a lineage: a later process has the id of one that has exited.
        let created = |pid| self.processes.get(&pid).map(|(_, created)| *created);
        if !self.is_app(responsible) || created(responsible)? >= created(pid)? {
            return None;
        }
        let mut known = self.open.keys().chain(&self.captured).chain([&self.me]);
        let is_shared = known.any(|app| {
            *app != responsible
                && self.is_app(*app)
                && self.responsible.get(app) == Some(&responsible)
        });
        (!is_shared).then_some(responsible)
    }

    /// Whether `pid` stands for an app. A helper can be in the system's list
    /// as a menu bar app can. macOS holds the app it helps responsible for it,
    /// and an app for itself.
    fn is_app(&self, pid: u32) -> bool {
        pid == self.me
            || self.captured.contains(&pid)
            || match self.open.get(&pid) {
                Some(true) => true,
                Some(false) => self.responsible.get(&pid) == Some(&pid),
                None => false,
            }
    }

    /// Whether `pid` is this process or part of it: the web engine of our
    /// window is no descendant of ours, but we are responsible for it.
    fn is_ours(&self, pid: u32) -> bool {
        self.responsible.get(&pid) == Some(&self.me)
            || self.lineage(pid).any(|above| above == self.me)
    }

    fn lineage(&self, pid: u32) -> impl Iterator<Item = u32> + '_ {
        lineage(|pid| self.processes.get(&pid).copied(), pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAUNCHD: u32 = 1;
    const ME: u32 = 20;

    /// A Mac with this app, whose window is open.
    fn mac() -> Mac {
        let mut mac = Mac {
            me: ME,
            ..Mac::default()
        };
        mac.runs(LAUNCHD, 0, LAUNCHD).opens(ME, true);
        mac
    }

    impl Mac {
        /// Starts a process. A higher id is a later one.
        fn runs(&mut self, pid: u32, parent: u32, responsible: u32) -> &mut Self {
            self.processes.insert(pid, (parent, pid.into()));
            self.responsible.insert(pid, responsible);
            self
        }

        /// Starts an app as the Finder does.
        fn opens(&mut self, pid: u32, in_dock: bool) -> &mut Self {
            self.open.insert(pid, in_dock);
            self.runs(pid, LAUNCHD, pid)
        }

        /// Has a process play. Its number in Core Audio is its id and 1000.
        fn sounds(&mut self, pid: u32) -> &mut Self {
            self.uses_audio(pid, true)
        }

        fn uses_audio(&mut self, pid: u32, sounds: bool) -> &mut Self {
            let object = pid + 1000;
            self.audio.push(AudioProcess {
                object,
                pid,
                sounds,
            });
            self
        }

        fn listed(&self) -> Vec<u32> {
            self.apps().into_iter().collect()
        }
    }

    #[test]
    fn apps_in_the_dock_are_listed_sounding_or_not() {
        let mut mac = mac();
        mac.opens(100, true).opens(101, true).sounds(101);
        assert_eq!(mac.listed(), [100, 101]);
        assert_eq!(mac.sound_of(100), [0; 0]);
        assert_eq!(mac.sound_of(101), [1101]);
    }

    #[test]
    fn a_menu_bar_app_is_listed_while_it_sounds() {
        let mut mac = mac();
        mac.opens(100, false).uses_audio(100, false);
        assert_eq!(mac.listed(), [0; 0]);
        mac.audio[0].sounds = true;
        assert_eq!(mac.listed(), [100]);
    }

    #[test]
    fn a_captured_app_stays_while_it_is_quiet() {
        let mut mac = mac();
        mac.opens(100, false).uses_audio(100, false);
        mac.captured.insert(100);
        assert_eq!(mac.listed(), [100]);
        // It has left the system's list, as one that hides does.
        mac.open.remove(&100);
        assert_eq!(mac.listed(), [100]);
        assert_eq!(mac.sound_of(100), [1100]);
        mac.processes.remove(&100);
        assert_eq!(mac.listed(), [0; 0]);
    }

    /// Chrome and all that is built on Electron.
    #[test]
    fn a_browsers_helper_is_the_browser_also_when_quiet() {
        let mut mac = mac();
        mac.opens(100, true).runs(101, 100, 100).runs(102, 101, 100);
        // The system lists some of them, as it does menu bar apps.
        mac.open.insert(101, false);
        mac.uses_audio(102, true).uses_audio(101, false);
        assert_eq!(mac.listed(), [100]);
        assert_eq!(mac.sound_of(100), [1101, 1102]);
    }

    #[test]
    fn safaris_helper_is_found_by_its_responsible_process() {
        let mut mac = mac();
        mac.opens(100, true).opens(200, true);
        mac.runs(101, LAUNCHD, 100).sounds(101);
        mac.open.insert(101, false);
        assert_eq!(mac.listed(), [100, 200]);
        assert_eq!(mac.sound_of(100), [1101]);
        assert_eq!(mac.sound_of(200), [0; 0]);
    }

    /// Something else has started Safari, and macOS holds that responsible.
    #[test]
    fn a_helper_of_an_app_that_is_not_its_own_is_found_too() {
        let mut mac = mac();
        mac.opens(100, true).runs(100, LAUNCHD, 90);
        mac.runs(101, LAUNCHD, 100).sounds(101);
        assert_eq!(mac.sound_of(100), [1101]);
    }

    #[test]
    fn a_helper_of_unknown_origin_is_nobodys() {
        let mut mac = mac();
        mac.opens(100, true).runs(101, LAUNCHD, 100).sounds(101);
        mac.responsible.clear();
        assert_eq!(mac.sound_of(100), [0; 0]);
        // Nor when all are unknown alike.
        assert_eq!(mac.listed(), [100]);
    }

    #[test]
    fn a_helper_two_apps_could_have_is_neithers() {
        let mut mac = mac();
        // An app that was started from a terminal, and its helper.
        mac.opens(100, true).runs(101, 100, 100);
        mac.open.insert(101, true);
        mac.runs(102, LAUNCHD, 100).sounds(102);
        assert_eq!(mac.sound_of(100), [0; 0]);
        assert_eq!(mac.sound_of(101), [0; 0]);
    }

    /// Something that is no app has started both, as a tool for hotkeys does.
    #[test]
    fn what_was_started_beside_an_app_is_not_the_apps() {
        for in_menu_bar in [false, true] {
            let mut mac = mac();
            mac.runs(50, LAUNCHD, 50).runs(101, 50, 50).sounds(101);
            assert_eq!(mac.listed(), [0; 0]);
            mac.opens(100, true).runs(100, 50, 50);
            if in_menu_bar {
                mac.open.insert(101, false);
            }
            assert_eq!(mac.sound_of(100), [0; 0], "menu bar: {in_menu_bar}");
        }
    }

    #[test]
    fn a_player_in_a_terminal_is_the_terminal() {
        let mut mac = mac();
        // The login between them is the system's own, and tells nothing.
        mac.opens(100, true).runs(102, 101, 100).sounds(102);
        assert_eq!(mac.sound_of(100), [1102]);
    }

    #[test]
    fn an_app_started_by_another_is_its_own() {
        let mut mac = mac();
        mac.opens(100, true).runs(101, 100, 100).sounds(101);
        mac.open.insert(101, true);
        assert_eq!(mac.listed(), [100, 101]);
        assert_eq!(mac.sound_of(100), [0; 0]);
        assert_eq!(mac.sound_of(101), [1101]);
    }

    #[test]
    fn neither_this_app_nor_its_parts_are_listed_or_heard() {
        let mut mac = mac();
        mac.sounds(ME);
        // Something we started, an app that we started, and our web engine.
        mac.runs(30, ME, ME).sounds(30);
        mac.runs(31, ME, 31).sounds(31);
        mac.open.insert(31, true);
        mac.runs(32, LAUNCHD, ME).sounds(32);
        mac.open.insert(32, true);
        assert_eq!(mac.listed(), [0; 0]);
        for app in [ME, 30, 31, 32] {
            assert_eq!(mac.sound_of(app), [0; 0], "{app}");
        }
    }

    /// Then the terminal is responsible for us and for our web engine.
    #[test]
    fn our_web_engine_is_not_the_terminal_we_were_started_from() {
        let mut mac = mac();
        mac.opens(10, true);
        for listed in [true, false] {
            mac.runs(ME, 10, 10).runs(30, LAUNCHD, 10).sounds(30);
            if !listed {
                mac.open.remove(&ME);
            }
            assert_eq!(mac.listed(), [10]);
            assert_eq!(mac.sound_of(10), [0; 0], "listed: {listed}");
        }
    }

    #[test]
    fn a_reused_parent_id_is_not_followed() {
        let mut mac = mac();
        mac.opens(100, true).runs(101, 100, 101).sounds(101);
        mac.processes.get_mut(&100).unwrap().1 = 500;
        assert_eq!(mac.sound_of(100), [0; 0]);
    }

    /// A helper that outlived its app, whose id is another app's by now.
    #[test]
    fn a_reused_responsible_id_is_not_followed() {
        let mut mac = mac();
        mac.opens(100, true).runs(101, LAUNCHD, 100).sounds(101);
        assert_eq!(mac.sound_of(100), [1101]);
        mac.processes.get_mut(&100).unwrap().1 = 500;
        assert_eq!(mac.sound_of(100), [0; 0]);
    }

    /// One that has left the Dock would be its starter's, if that did not know.
    #[test]
    fn two_captured_apps_never_share_a_sound() {
        let mut mac = mac();
        mac.opens(100, true).runs(101, 100, 100).sounds(101);
        mac.captured.extend([100, 101]);
        assert_eq!(mac.sound_of(100), [0; 0]);
        assert_eq!(mac.sound_of(101), [1101]);
    }

    #[test]
    fn a_process_that_has_gone_is_nothing() {
        let mut mac = mac();
        mac.sounds(999);
        mac.open.insert(998, true);
        assert_eq!(mac.listed(), [0; 0]);
    }
}
