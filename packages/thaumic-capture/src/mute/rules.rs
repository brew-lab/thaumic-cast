//! When this computer's output is muted, and what is owed for it.
//!
//! Every device we have muted is owed its sound back until that is done. The
//! debts are on disk before the device is muted, because nothing else is left
//! after a crash: release builds abort on a panic, and Windows keeps a
//! device's mute.
//!
//! Whatever happens, [`Muter::look`] compares the computer with what it should
//! be and does what is missing, so a notice that is late, doubled or our own
//! does no harm.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thaumic_core::capture::{CaptureError, MuteStanding};
use tokio::sync::watch;

/// The computer's audio outputs. Each is named by an id that lasts.
pub(crate) trait Outputs {
    /// The output in use, if there is one.
    fn in_use(&self) -> Result<Option<String>, CaptureError>;
    /// Whether an output is muted. Fails for one that is not present.
    fn is_muted(&self, output: &str) -> Result<bool, CaptureError>;
    fn set_muted(&self, output: &str, muted: bool) -> Result<(), CaptureError>;
    /// Has a change of this output's mute told of, and no longer another's.
    /// Every change of its volume is told of too, dozens a second as it is
    /// dragged.
    fn watch(&mut self, output: Option<&str>);
}

/// A running copy of this app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Copy {
    pub pid: u32,
    /// When it was created: its id can be another's later.
    pub created: u64,
}

/// What one copy owes.
#[derive(Debug, Serialize, Deserialize)]
struct Debts {
    #[serde(flatten)]
    copy: Copy,
    outputs: Vec<String>,
}

/// The debts on disk, those of every copy of this app.
pub(crate) struct Record {
    path: PathBuf,
    me: Copy,
}

impl Record {
    pub fn new(path: PathBuf, me: Copy) -> Self {
        Self { path, me }
    }

    /// Takes on the debts of the copies that are no longer running.
    fn take_over(&self, is_running: impl Fn(&Copy) -> bool) -> Vec<String> {
        let (running, gone): (Vec<_>, Vec<_>) = self
            .read()
            .into_iter()
            .partition(|debts| is_running(&debts.copy));
        let mut outputs: Vec<String> = gone.into_iter().flat_map(|debts| debts.outputs).collect();
        outputs.sort();
        outputs.dedup();
        if !outputs.is_empty() {
            log::info!("[Mute] An earlier run may have left {outputs:?} muted");
            if let Err(e) = self.replace(running, &outputs) {
                log::warn!("[Mute] Could not take over what is still muted: {e}");
            }
        }
        outputs
    }

    /// Records that we owe `outputs`.
    fn write(&self, outputs: &[String]) -> io::Result<()> {
        let mut others = self.read();
        others.retain(|debts| debts.copy != self.me);
        self.replace(others, outputs)
    }

    fn read(&self) -> Vec<Debts> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("[Mute] Could not read {}: {e}", self.path.display());
                }
                return Vec::new();
            }
        };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            log::warn!("[Mute] {} is not valid: {e}", self.path.display());
            Vec::new()
        })
    }

    /// Replaces the file in one step, and has it on the disk when it returns.
    fn replace(&self, mut debts: Vec<Debts>, outputs: &[String]) -> io::Result<()> {
        if !outputs.is_empty() {
            debts.push(Debts {
                copy: self.me.clone(),
                outputs: outputs.to_vec(),
            });
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let new = self.path.with_extension("json.tmp");
        let mut file = fs::File::create(&new)?;
        serde_json::to_writer(&mut file, &debts)?;
        file.sync_all()?;
        fs::rename(&new, &self.path)
    }
}

/// Mutes the output in use, follows it, and undoes only its own.
pub(crate) struct Muter<O> {
    outputs: O,
    record: Record,
    /// The output in use, as last seen.
    in_use: Option<String>,
    /// The outputs we have muted and not unmuted.
    owed: Vec<String>,
    /// While the mute is kept, the output in use is followed.
    kept: bool,
    /// How the mute stands, as it is after each look.
    standing: watch::Sender<MuteStanding>,
}

impl<O: Outputs> Muter<O> {
    /// Pays what an earlier run of this app still owes.
    pub fn new(
        outputs: O,
        record: Record,
        is_running: impl Fn(&Copy) -> bool,
        standing: watch::Sender<MuteStanding>,
    ) -> Self {
        let owed = record.take_over(is_running);
        let mut this = Self {
            outputs,
            record,
            in_use: None,
            owed,
            kept: false,
            standing,
        };
        this.look();
        this
    }

    /// Mutes the output in use and follows it from now on.
    pub fn mute(&mut self) -> Result<(), CaptureError> {
        let muted = self.outputs.in_use().and_then(|output| {
            let output =
                output.ok_or_else(|| CaptureError::Platform("there is no audio output".into()))?;
            self.mute_output(&output)?;
            self.in_use = Some(output);
            Ok(())
        });
        self.stand(match muted {
            Ok(()) => MuteStanding::Kept,
            Err(_) => MuteStanding::Off,
        });
        self.kept = muted.is_ok();
        self.look();
        muted
    }

    /// Undoes what is ours. An output someone else muted stays muted, and one
    /// that is not present is unmuted once it is back.
    pub fn undo(&mut self) -> Result<(), CaptureError> {
        self.kept = false;
        self.look();
        if self.still_muted().is_some() {
            return Err(CaptureError::Platform("the output stays muted".into()));
        }
        self.stand(MuteStanding::Off);
        Ok(())
    }

    /// Looks at the outputs and does what is missing: follows to a new output,
    /// heeds an unmute by someone else, and pays what is no longer needed.
    pub fn look(&mut self) {
        match self.outputs.in_use() {
            Ok(in_use) => {
                if self.kept {
                    // First, so that no change after the look is missed.
                    self.outputs.watch(in_use.as_deref());
                }
                let moved = in_use != self.in_use;
                self.in_use = in_use;
                if self.kept && !self.follow(moved) {
                    // It moved on once more, and that is told of too.
                    self.in_use = None;
                    return;
                }
            }
            Err(e) => {
                log::warn!("[Mute] Could not find the output in use: {e}");
                // With nothing to keep, what is owed can be paid all the same.
                if self.kept {
                    return;
                }
            }
        }
        for output in self.owed.clone() {
            if !self.kept || self.in_use.as_ref() != Some(&output) {
                self.pay(&output);
            }
        }
        if self.kept {
            return;
        }
        let left = self.still_muted().cloned();
        let was = *self.standing.borrow();
        if left.is_some() {
            self.stand(MuteStanding::StillMuted);
        } else if was == MuteStanding::StillMuted {
            self.stand(MuteStanding::Off);
        }
        // Someone else may unmute the output that we could not. What is owed
        // elsewhere waits for a change of the outputs, which is always told of.
        self.outputs.watch(left.as_deref());
    }

    /// The output in use, if we owe it its sound.
    fn still_muted(&self) -> Option<&String> {
        self.in_use
            .as_ref()
            .filter(|output| self.owed.contains(output))
    }

    fn stand(&self, standing: MuteStanding) {
        self.standing.send_replace(standing);
    }

    /// Keeps the output in use muted, `moved` there or not. Returns whether it
    /// is still the one in use.
    fn follow(&mut self, moved: bool) -> bool {
        // With none in use, the next one is waited for.
        let Some(output) = self.in_use.clone() else {
            return true;
        };
        if !moved {
            if matches!(self.outputs.is_muted(&output), Ok(false)) {
                log::info!("[Mute] Someone else unmuted the output");
                self.kept = false;
                self.stand(MuteStanding::Unmuted);
            }
            return true;
        }
        let Err(e) = self.mute_output(&output) else {
            return true;
        };
        if self
            .outputs
            .in_use()
            .is_ok_and(|now| now.as_ref() != Some(&output))
        {
            return false;
        }
        log::warn!("[Mute] Could not mute the new output: {e}");
        self.kept = false;
        self.stand(MuteStanding::Refused);
        true
    }

    /// Mutes `output` unless it is, with the debt on disk first.
    fn mute_output(&mut self, output: &str) -> Result<(), CaptureError> {
        if self.outputs.is_muted(output)? {
            return Ok(());
        }
        let owed = self.owed.clone();
        if !self.owed.iter().any(|owed| owed == output) {
            self.owed.push(output.to_owned());
        }
        let muted = self
            .record
            .write(&self.owed)
            .map_err(|e| CaptureError::Platform(format!("the mute could not be recorded: {e}")))
            .and_then(|()| self.outputs.set_muted(output, true));
        if muted.is_err() {
            self.owe(owed);
        }
        muted
    }

    /// Gives `output` its sound back, or keeps owing it.
    fn pay(&mut self, output: &str) {
        let paid = match self.outputs.is_muted(output) {
            Ok(true) => self.outputs.set_muted(output, false),
            // Unmuted by someone else. A mute of theirs after that is theirs.
            Ok(false) => Ok(()),
            Err(e) => Err(e),
        };
        match paid {
            Ok(()) => {
                let mut owed = self.owed.clone();
                owed.retain(|owed| owed != output);
                self.owe(owed);
            }
            Err(e) => log::info!("[Mute] {output} is still to be unmuted: {e}"),
        }
    }

    fn owe(&mut self, owed: Vec<String>) {
        self.owed = owed;
        if let Err(e) = self.record.write(&self.owed) {
            log::warn!("[Mute] Could not record what is still muted: {e}");
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::Duration;

    use tempfile::TempDir;
    use MuteStanding::{Kept, Off, Refused, StillMuted, Unmuted};

    use super::*;

    /// The outputs of a fake computer, and what is done to them.
    #[derive(Default)]
    pub struct Desk {
        pub in_use: Option<String>,
        /// Those present, and whether each is muted.
        pub muted: BTreeMap<String, bool>,
        /// Muting and unmuting fail.
        pub refuses: bool,
        /// How long muting and unmuting take.
        pub takes: Duration,
        /// Which output is in use cannot be asked.
        in_use_unknown: bool,
        /// Becomes the output in use as soon as another is muted.
        overtakes: Option<String>,
        watched: Option<String>,
        /// How often the output in use was asked for.
        pub looks: usize,
        /// What the file held each time an output was muted.
        recorded: Vec<String>,
        file: PathBuf,
    }

    #[derive(Clone, Default)]
    pub struct FakeOutputs(pub Arc<Mutex<Desk>>);

    impl FakeOutputs {
        pub fn desk(&self) -> MutexGuard<'_, Desk> {
            self.0.lock().unwrap()
        }

        /// Plugs in outputs that are not muted, and uses the first.
        pub fn with(outputs: &[&str]) -> Self {
            let this = Self::default();
            for output in outputs {
                this.desk().muted.insert(output.to_string(), false);
            }
            this.use_output(outputs[0]);
            this
        }

        fn use_output(&self, output: &str) {
            self.desk().in_use = Some(output.into());
        }

        /// Someone else, or Windows, mutes or unmutes an output.
        pub fn press(&self, output: &str, muted: bool) {
            self.desk().muted.insert(output.into(), muted);
        }

        fn is(&self, output: &str) -> bool {
            self.desk().muted[output]
        }
    }

    impl Outputs for FakeOutputs {
        fn in_use(&self) -> Result<Option<String>, CaptureError> {
            let mut desk = self.desk();
            desk.looks += 1;
            if desk.in_use_unknown {
                return Err(CaptureError::Platform("no answer".into()));
            }
            Ok(desk.in_use.clone())
        }

        fn is_muted(&self, output: &str) -> Result<bool, CaptureError> {
            let muted = self.desk().muted.get(output).copied();
            muted.ok_or_else(|| CaptureError::Platform("not present".into()))
        }

        fn set_muted(&self, output: &str, muted: bool) -> Result<(), CaptureError> {
            let takes = self.desk().takes;
            std::thread::sleep(takes);
            let mut desk = self.desk();
            if let Some(next) = desk.overtakes.take() {
                desk.in_use = Some(next);
            }
            if desk.refuses || !desk.muted.contains_key(output) {
                return Err(CaptureError::Platform("refused".into()));
            }
            if muted {
                let recorded = fs::read_to_string(&desk.file).unwrap_or_default();
                desk.recorded.push(recorded);
            }
            desk.muted.insert(output.into(), muted);
            Ok(())
        }

        fn watch(&mut self, output: Option<&str>) {
            self.desk().watched = output.map(Into::into);
        }
    }

    /// One computer with this app on it, which can crash and start again.
    struct Rig {
        dir: TempDir,
        outputs: FakeOutputs,
    }

    impl Rig {
        fn new(outputs: &[&str]) -> Self {
            let (dir, outputs) = (TempDir::new().unwrap(), FakeOutputs::with(outputs));
            outputs.desk().file = dir.path().join("pc-mute.json");
            Self { dir, outputs }
        }

        fn record(&self, pid: u32) -> Record {
            Record::new(self.dir.path().join("pc-mute.json"), copy(pid))
        }

        /// Starts the copy `pid` of this app, with those in `running` beside it.
        fn start(&self, pid: u32, running: &[u32]) -> Muter<FakeOutputs> {
            let running = |copy: &Copy| running.contains(&copy.pid);
            let outputs = self.outputs.clone();
            Muter::new(outputs, self.record(pid), running, watch::Sender::default())
        }

        fn owed_on_disk(&self) -> Vec<String> {
            let debts = self.record(0).read().into_iter();
            debts.flat_map(|debts| debts.outputs).collect()
        }
    }

    fn standing(muter: &Muter<FakeOutputs>) -> MuteStanding {
        *muter.standing.borrow()
    }

    pub fn copy(pid: u32) -> Copy {
        Copy { pid, created: 7 }
    }

    #[test]
    fn mutes_with_the_debt_on_disk_first_and_undoes_it() {
        let rig = Rig::new(&["speakers"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        assert!(rig.outputs.is("speakers"));
        assert_eq!(standing(&muter), Kept);
        assert!(rig.outputs.desk().recorded[0].contains("speakers"));
        muter.look();
        muter.undo().unwrap();
        assert!(!rig.outputs.is("speakers"));
        assert_eq!(standing(&muter), Off);
        assert_eq!(rig.owed_on_disk(), [""; 0]);
    }

    #[test]
    fn an_output_already_muted_is_not_ours_to_unmute() {
        let rig = Rig::new(&["speakers"]);
        rig.outputs.press("speakers", true);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        assert_eq!(standing(&muter), Kept);
        muter.undo().unwrap();
        assert!(rig.outputs.is("speakers"));
    }

    #[test]
    fn an_unmute_by_someone_else_ends_it() {
        let rig = Rig::new(&["speakers", "headphones"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.press("speakers", false);
        muter.look();
        assert!(rig.owed_on_disk().is_empty());
        assert_eq!(standing(&muter), Unmuted);
        // Not muted again by a change of output, and a later mute is theirs.
        rig.outputs.use_output("headphones");
        muter.look();
        assert!(!rig.outputs.is("headphones"));
        assert_eq!(standing(&muter), Unmuted, "until the next is asked for");
        rig.outputs.press("speakers", true);
        muter.undo().unwrap();
        assert!(rig.outputs.is("speakers"));
    }

    #[test]
    fn the_output_is_watched_only_while_it_is_kept_muted() {
        let rig = Rig::new(&["speakers"]);
        let watched = || rig.outputs.desk().watched.clone();
        let mut muter = rig.start(1, &[]);
        assert_eq!(watched(), None);
        muter.mute().unwrap();
        assert_eq!(watched().as_deref(), Some("speakers"));
        rig.outputs.desk().in_use_unknown = true;
        muter.undo().unwrap();
        assert_eq!(watched(), None);

        rig.outputs.desk().in_use_unknown = false;
        muter.mute().unwrap();
        rig.outputs.press("speakers", false);
        muter.look();
        assert_eq!(standing(&muter), Unmuted);
        assert_eq!(watched(), None);
    }

    #[test]
    fn follows_to_a_new_output() {
        let rig = Rig::new(&["speakers", "headphones"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.use_output("headphones");
        muter.look();
        assert!(rig.outputs.is("headphones") && !rig.outputs.is("speakers"));
        assert_eq!(rig.outputs.desk().watched.as_deref(), Some("headphones"));
        assert_eq!(rig.owed_on_disk(), ["headphones"]);
        assert_eq!(standing(&muter), Kept);
        muter.undo().unwrap();
        assert!(!rig.outputs.is("headphones"));
    }

    #[test]
    fn an_output_unplugged_while_muted_is_unmuted_once_back() {
        let rig = Rig::new(&["headset", "speakers"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.desk().muted.remove("headset");
        rig.outputs.use_output("speakers");
        muter.look();
        assert!(rig.outputs.is("speakers"));
        muter.undo().unwrap();
        assert_eq!(rig.owed_on_disk(), ["headset"]);
        rig.outputs.press("headset", true);
        muter.look();
        assert!(!rig.outputs.is("headset"));
        assert!(rig.owed_on_disk().is_empty());
    }

    #[test]
    fn with_no_output_left_the_next_one_is_muted() {
        let rig = Rig::new(&["headset"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.desk().muted.remove("headset");
        rig.outputs.desk().in_use = None;
        muter.look();
        assert_eq!(standing(&muter), Kept, "between two outputs");
        rig.outputs.press("speakers", false);
        rig.outputs.use_output("speakers");
        muter.look();
        assert!(rig.outputs.is("speakers"));
    }

    #[test]
    fn an_output_replaced_as_it_is_muted_is_not_a_refusal() {
        let rig = Rig::new(&["a", "b", "c"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.use_output("b");
        rig.outputs.desk().overtakes = Some("c".into());
        rig.outputs.desk().refuses = true;
        muter.look();
        assert_eq!(standing(&muter), Kept);
        rig.outputs.desk().refuses = false;
        muter.look();
        assert!(rig.outputs.is("c") && !rig.outputs.is("a") && !rig.outputs.is("b"));
    }

    #[test]
    fn a_refusal_is_told_and_owes_nothing() {
        let rig = Rig::new(&["speakers", "headphones"]);
        let mut muter = rig.start(1, &[]);
        rig.outputs.desk().refuses = true;
        assert!(muter.mute().is_err());
        assert!(rig.owed_on_disk().is_empty());
        assert_eq!(standing(&muter), Off);

        rig.outputs.desk().refuses = false;
        muter.mute().unwrap();
        rig.outputs.desk().refuses = true;
        assert!(muter.undo().is_err());
        assert_eq!(rig.owed_on_disk(), ["speakers"], "still to be done");
        assert_eq!(standing(&muter), StillMuted);
        // Asked again, and it works.
        rig.outputs.desk().refuses = false;
        muter.undo().unwrap();
        assert!(!rig.outputs.is("speakers"));
        assert_eq!(standing(&muter), Off);

        // Refused again, and someone else does it, which is told of.
        muter.mute().unwrap();
        rig.outputs.desk().refuses = true;
        assert!(muter.undo().is_err());
        assert_eq!(rig.outputs.desk().watched.as_deref(), Some("speakers"));
        rig.outputs.press("speakers", false);
        muter.look();
        assert_eq!(standing(&muter), Off);
        assert_eq!(rig.outputs.desk().watched, None);
        rig.outputs.desk().refuses = false;

        muter.mute().unwrap();
        rig.outputs.use_output("headphones");
        rig.outputs.desk().refuses = true;
        muter.look();
        muter.look();
        assert_eq!(standing(&muter), Refused, "until the next is asked for");
    }

    #[test]
    fn without_an_output_or_a_record_nothing_is_muted() {
        let rig = Rig::new(&["speakers"]);
        let mut muter = rig.start(1, &[]);
        rig.outputs.desk().in_use = None;
        assert!(muter.mute().is_err());

        rig.outputs.use_output("speakers");
        fs::create_dir(rig.dir.path().join("pc-mute.json")).unwrap();
        assert!(muter.mute().is_err());
        assert!(!rig.outputs.is("speakers"));
    }

    #[test]
    fn a_crash_while_muted_is_put_right_at_the_next_start() {
        let rig = Rig::new(&["speakers", "headphones"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.use_output("headphones");
        muter.look();
        drop(muter);
        assert!(rig.outputs.is("headphones"));
        rig.start(2, &[]);
        assert!(!rig.outputs.is("headphones"));
        assert!(rig.owed_on_disk().is_empty());
    }

    /// What is owed names its output, so the one in use need not be known.
    #[test]
    fn the_sound_comes_back_whatever_output_is_in_use() {
        let rig = Rig::new(&["speakers"]);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.desk().in_use_unknown = true;
        muter.undo().unwrap();
        assert!(!rig.outputs.is("speakers") && rig.owed_on_disk().is_empty());

        rig.outputs.desk().in_use_unknown = false;
        muter.mute().unwrap();
        rig.outputs.desk().in_use_unknown = true;
        muter.look();
        assert!(rig.outputs.is("speakers"), "still wanted");
        drop(muter);
        rig.start(2, &[]);
        assert!(!rig.outputs.is("speakers"), "after a crash");
    }

    #[test]
    fn a_crash_between_the_record_and_the_mute_does_no_harm() {
        let rig = Rig::new(&["speakers"]);
        rig.record(1).write(&["speakers".into()]).unwrap();
        rig.start(2, &[]);
        assert!(!rig.outputs.is("speakers") && rig.owed_on_disk().is_empty());
    }

    #[test]
    fn a_crash_after_an_unmute_only_unmutes_again() {
        let rig = Rig::new(&["speakers"]);
        rig.start(1, &[]).mute().unwrap();
        rig.outputs.press("speakers", false);
        rig.start(2, &[]);
        assert!(!rig.outputs.is("speakers") && rig.owed_on_disk().is_empty());
    }

    #[test]
    fn the_debts_of_a_copy_that_runs_are_left_alone() {
        let rig = Rig::new(&["speakers"]);
        let mut first = rig.start(1, &[]);
        first.mute().unwrap();
        let mut second = rig.start(2, &[1]);
        assert!(rig.outputs.is("speakers"));
        second.mute().unwrap();
        second.undo().unwrap();
        assert!(rig.outputs.is("speakers"), "the first one's");
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
        first.undo().unwrap();
        assert!(!rig.outputs.is("speakers"));
    }

    #[test]
    fn a_damaged_record_is_no_record() {
        let rig = Rig::new(&["speakers"]);
        fs::write(rig.dir.path().join("pc-mute.json"), "[{").unwrap();
        rig.start(1, &[]).mute().unwrap();
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
    }
}
