//! When this computer's output is muted, and what is owed for it.
//!
//! Every device we have muted is owed its sound back until that is done. The
//! debts are on disk before the device is muted, because nothing else is left
//! after a crash: release builds abort on a panic, and the system keeps a
//! device's mute.
//!
//! Whatever happens, [`Muter::look`] compares the computer with what it should
//! be and does what is missing, so a notice that is late, doubled or our own
//! does no harm.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thaumic_core::capture::{CaptureError, MuteStanding};
use tokio::sync::watch;

/// The computer's audio outputs. Each is named by an id that lasts.
pub(crate) trait Outputs {
    /// The output in use, if there is one.
    fn in_use(&self) -> Result<Option<String>, CaptureError>;
    /// Whether an output is muted. Fails for one that is not present.
    fn is_muted(&self, output: &str) -> Result<bool, CaptureError>;
    /// Fails with [`CaptureError::DeviceDisconnected`] if the output went before
    /// it said whether this was done: a mute may still be owed then. After any
    /// other error it was not done.
    fn set_muted(&self, output: &str, muted: bool) -> Result<(), CaptureError>;
    /// Whether an earlier mute of an output may still come, though it is not muted
    /// now. PipeWire can carry one out late, and bring one back after a restart.
    fn may_come(&self, _output: &str) -> bool {
        false
    }
    /// How long the system takes to save an unmute. If it ends before that, the
    /// output is muted again after its next start, as WirePlumber saves only
    /// after a second.
    fn saves_within(&self) -> Duration {
        Duration::ZERO
    }
    /// Which appearance of `output` is there now. Another one, after its system or
    /// the device was started again, can be muted as was last saved.
    fn appearance(&self, _output: &str) -> Result<(u32, u32), CaptureError> {
        Ok((0, 0))
    }
    /// Whether a mute of `from` comes along to `to`. PulseAudio does so when the
    /// port of one device changes, as when headphones are plugged in.
    fn carries(&self, _from: &str, _to: &str) -> bool {
        false
    }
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
    pub created: Created,
}

/// When a process was created, as its system tells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Created {
    /// A time.
    At(u64),
    /// Which start of the computer it was in, and how long after it. Linux only
    /// knows that, and a time made of it would move when the clock is set.
    After(String),
}

/// What one copy owes.
#[derive(Debug, Serialize, Deserialize)]
struct Debts {
    #[serde(flatten)]
    copy: Copy,
    outputs: Vec<String>,
    /// See [`Muter::seen`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seen: Vec<String>,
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

    /// Takes on the debts of the copies that are no longer running, and what
    /// they had seen.
    fn take_over(&self, is_running: impl Fn(&Copy) -> bool) -> (Vec<String>, Vec<String>) {
        let (running, gone): (Vec<_>, Vec<_>) = self
            .read()
            .into_iter()
            .partition(|debts| is_running(&debts.copy));
        let (mut outputs, mut seen) = (Vec::new(), Vec::new());
        for debts in gone {
            outputs.extend(debts.outputs);
            seen.extend(debts.seen);
        }
        outputs.sort();
        outputs.dedup();
        if !outputs.is_empty() {
            log::info!("[Mute] An earlier run may have left {outputs:?} muted");
            if let Err(e) = self.replace(running, &outputs, &seen) {
                log::warn!("[Mute] Could not take over what is still muted: {e}");
            }
        }
        (outputs, seen)
    }

    /// Records that we owe `outputs`, and have `seen` those.
    fn write(&self, outputs: &[String], seen: &[String]) -> io::Result<()> {
        let mut others = self.read();
        others.retain(|debts| debts.copy != self.me);
        self.replace(others, outputs, seen)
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
    fn replace(
        &self,
        mut debts: Vec<Debts>,
        outputs: &[String],
        seen: &[String],
    ) -> io::Result<()> {
        if !outputs.is_empty() {
            debts.push(Debts {
                copy: self.me.clone(),
                outputs: outputs.to_vec(),
                seen: seen.to_vec(),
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

/// An unmute that the system has not saved yet.
#[derive(Clone)]
struct Unsaved {
    output: String,
    /// When it will have.
    until: Instant,
    /// The [appearance](Outputs::appearance) that was unmuted, which has to last
    /// until then.
    of: Option<(u32, u32)>,
}

/// Mutes the output in use, follows it, and undoes only its own.
pub(crate) struct Muter<O> {
    outputs: O,
    record: Record,
    /// The output in use, as last seen.
    in_use: Option<String>,
    /// The outputs we have muted and not unmuted.
    owed: Vec<String>,
    /// Those we do not owe, though a mute that we do owe could have come along
    /// to them: the last one seen in use of each device. A mute that appears
    /// there now is someone else's.
    seen: Vec<String>,
    /// The outputs unmuted since that the system has not saved so yet. They stay
    /// on the disk that long, and nowhere else: a mute that comes meanwhile is
    /// someone else's.
    unsaved: Vec<Unsaved>,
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
        let (owed, seen) = record.take_over(is_running);
        let mut this = Self {
            outputs,
            record,
            in_use: None,
            owed,
            seen,
            unsaved: Vec::new(),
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
        let mut is_known = false;
        match self.outputs.in_use() {
            Ok(in_use) => {
                if self.kept {
                    // First, so that no change after the look is missed.
                    self.outputs.watch(in_use.as_deref());
                }
                let moved = in_use != self.in_use;
                self.in_use = in_use;
                is_known = self.take_on_carried();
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
        if is_known {
            self.remember_seen();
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

    /// Owes the output in use too, if a mute that we owe has come along to it.
    /// Someone else may have muted that very output before: nothing tells the
    /// two apart, and then theirs is undone with ours. To leave a computer silent
    /// would be worse. Returns whether it is known what is owed there.
    fn take_on_carried(&mut self) -> bool {
        let Some(output) = &self.in_use else {
            return false;
        };
        let comes_from = |other: &String| self.outputs.carries(other, output);
        let was_seen = |seen: &String| seen == output || comes_from(seen);
        if self.owed.contains(output)
            || !self.owed.iter().any(comes_from)
            || self.seen.iter().any(was_seen)
        {
            return true;
        }
        match self.outputs.is_muted(output) {
            Ok(true) => {
                log::info!("[Mute] The mute came along to {output}");
                let mut owed = self.owed.clone();
                owed.push(output.clone());
                self.owe(owed);
                true
            }
            Ok(false) => true,
            Err(_) => false,
        }
    }

    /// Keeps [`Self::seen`] right, once it is settled what the output in use is
    /// owed.
    fn remember_seen(&mut self) {
        let Some(output) = &self.in_use else {
            return;
        };
        let carries = |from: &String, to: &String| self.outputs.carries(from, to);
        let mut seen = self.seen.clone();
        seen.retain(|seen| seen != output && !carries(seen, output));
        if !self.owed.contains(output) {
            seen.push(output.clone());
        }
        seen.retain(|seen| self.owed.iter().any(|owed| carries(owed, seen)));
        if seen != self.seen {
            self.seen = seen;
            self.owe(self.owed.clone());
        }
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
            if matches!(self.outputs.is_muted(&output), Ok(false))
                && !self.outputs.may_come(&output)
            {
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
        let (owed, seen) = (self.owed.clone(), self.seen.clone());
        let unsaved = self.unsaved.clone();
        if !self.owed.iter().any(|owed| owed == output) {
            self.owed.push(output.to_owned());
        }
        // From here on a mute there is ours, and can come along to the next port.
        self.seen.retain(|seen| seen != output);
        let muted = self
            .write()
            .map_err(|e| CaptureError::Platform(format!("the mute could not be recorded: {e}")))
            .and_then(|()| self.outputs.set_muted(output, true));
        if !matches!(muted, Ok(()) | Err(CaptureError::DeviceDisconnected)) {
            self.seen = seen;
            self.unsaved = unsaved;
            self.owe(owed);
        }
        muted
    }

    /// Gives `output` its sound back, or keeps owing it.
    fn pay(&mut self, output: &str) {
        let paid = match self.outputs.is_muted(output) {
            Ok(true) => self.outputs.set_muted(output, false),
            // Forgotten now, it would never be undone.
            Ok(false) if self.outputs.may_come(output) => {
                Err(CaptureError::Platform("its mute may still come".into()))
            }
            // Unmuted by someone else, or by us and it took long to show. A mute
            // after that is someone else's.
            Ok(false) => Ok(()),
            Err(e) => Err(e),
        };
        match paid {
            Ok(()) => {
                let mut owed = self.owed.clone();
                owed.retain(|owed| owed != output);
                let saves_within = self.outputs.saves_within();
                if !saves_within.is_zero() {
                    self.unsaved.push(Unsaved {
                        output: output.to_owned(),
                        until: Instant::now() + saves_within,
                        of: self.outputs.appearance(output).ok(),
                    });
                }
                self.owe(owed);
            }
            Err(e) => log::info!("[Mute] {output} is still to be unmuted: {e}"),
        }
    }

    fn owe(&mut self, owed: Vec<String>) {
        self.owed = owed;
        if let Err(e) = self.write() {
            log::warn!("[Mute] Could not record what is still muted: {e}");
        }
    }

    /// Records what is owed, and what would be again if the system ended now.
    fn write(&mut self) -> io::Result<()> {
        self.unsaved
            .retain(|unsaved| !self.owed.contains(&unsaved.output));
        let unsaved = self.unsaved.iter().map(|unsaved| unsaved.output.clone());
        let owed: Vec<_> = self.owed.iter().cloned().chain(unsaved).collect();
        self.record.write(&owed, &self.seen)
    }

    /// How long until the next unmute is saved, if one is not yet. Then
    /// [`Self::forget_saved`] is to be called.
    pub fn unsaved_for(&self) -> Option<Duration> {
        let next = self.unsaved.iter().map(|unsaved| unsaved.until).min()?;
        Some(next.saturating_duration_since(Instant::now()))
    }

    /// Takes the unmutes off the disk that are saved by now. If the output went
    /// before it was, it may come back muted, so then it is owed again.
    pub fn forget_saved(&mut self) {
        let now = Instant::now();
        let (due, rest) = std::mem::take(&mut self.unsaved)
            .into_iter()
            .partition::<Vec<_>, _>(|unsaved| unsaved.until <= now);
        self.unsaved = rest;
        let mut owed = self.owed.clone();
        for Unsaved { output, of, .. } in due {
            let is_saved = of.is_some() && self.outputs.appearance(&output).ok() == of;
            if !is_saved && !owed.contains(&output) {
                log::info!("[Mute] The unmute of {output} may not have been saved");
                owed.push(output);
            }
        }
        let is_owed_again = owed.len() > self.owed.len();
        self.owe(owed);
        if is_owed_again {
            self.look();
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
        /// The output goes as it is muted, and the mute is done or not.
        goes_as_muted: Option<bool>,
        /// Whether a mute comes along when a port changes, as with PulseAudio.
        carries: bool,
        /// Those whose mute may still come.
        to_come: Vec<String>,
        /// How each port was when it was last changed by hand, which it is again
        /// when it is back.
        saved: BTreeMap<String, bool>,
        /// How long an unmute takes to be saved.
        pub saves_within: Duration,
        /// How often the system was started again.
        starts: u32,
        /// How often the output in use was asked for.
        pub looks: usize,
        /// What the file held each time an output was muted.
        recorded: Vec<String>,
        file: PathBuf,
    }

    impl Desk {
        fn press(&mut self, output: &str, muted: bool) {
            self.muted.insert(output.into(), muted);
            self.saved.insert(output.into(), muted);
        }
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

        /// Someone else, or the system, mutes or unmutes an output.
        pub fn press(&self, output: &str, muted: bool) {
            self.desk().press(output, muted);
        }

        /// Changes the port in use of the one device there is.
        fn change_port(&self, to: &str) {
            let mut desk = self.desk();
            let from = desk.in_use.replace(to.into()).unwrap();
            let carried = desk.muted.remove(&from).unwrap() && desk.carries;
            let muted = desk.saved.get(to).copied().unwrap_or(carried);
            desk.muted.insert(to.into(), muted);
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
            if let Some(is_done) = desk.goes_as_muted.take() {
                if is_done {
                    desk.saved.insert(output.into(), muted);
                }
                desk.muted.remove(output);
                return Err(CaptureError::DeviceDisconnected);
            }
            desk.press(output, muted);
            Ok(())
        }

        fn saves_within(&self) -> Duration {
            self.desk().saves_within
        }

        fn appearance(&self, output: &str) -> Result<(u32, u32), CaptureError> {
            self.is_muted(output)?;
            Ok((self.desk().starts, 0))
        }

        fn may_come(&self, output: &str) -> bool {
            self.desk().to_come.iter().any(|other| other == output)
        }

        fn carries(&self, from: &str, to: &str) -> bool {
            let device = |output: &str| output.split_once(':').map(|(device, _)| device.to_owned());
            self.desk().carries
                && from != to
                && device(from).is_some()
                && device(from) == device(to)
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
        Copy {
            pid,
            created: Created::At(7),
        }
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
    fn an_unmute_stays_on_disk_until_the_system_has_saved_it() {
        let rig = Rig::new(&["speakers"]);
        rig.outputs.desk().saves_within = Duration::from_millis(50);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        muter.undo().unwrap();
        assert_eq!(standing(&muter), Off);
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
        // The user's own mute is left alone all the while.
        rig.outputs.press("speakers", true);
        muter.look();
        assert!(rig.outputs.is("speakers"));

        std::thread::sleep(muter.unsaved_for().unwrap());
        muter.forget_saved();
        assert_eq!(rig.owed_on_disk(), [""; 0]);
        assert!(muter.unsaved_for().is_none());
    }

    #[test]
    fn an_unmute_that_was_never_saved_is_done_again_at_the_next_start() {
        let rig = Rig::new(&["speakers"]);
        rig.outputs.desk().saves_within = Duration::from_secs(60);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        muter.undo().unwrap();
        // The computer shuts down at once, and brings back what it had saved.
        drop(muter);
        rig.outputs.press("speakers", true);
        rig.start(2, &[]);
        assert!(!rig.outputs.is("speakers"));
    }

    /// A mute, undone at once, of a system that takes 50 ms to save that.
    fn unsaved(rig: &Rig) -> Muter<FakeOutputs> {
        rig.outputs.desk().saves_within = Duration::from_millis(50);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        muter.undo().unwrap();
        muter
    }

    #[test]
    fn an_unmute_stays_owed_if_the_system_ends_before_it_is_saved() {
        let rig = Rig::new(&["speakers"]);
        let mut muter = unsaved(&rig);
        rig.outputs.desk().muted.clear();
        std::thread::sleep(muter.unsaved_for().unwrap());
        muter.forget_saved();
        assert!(muter.unsaved_for().is_none(), "nothing is waited for");
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
    }

    #[test]
    fn an_unmute_that_a_restart_of_the_system_forgot_is_done_again() {
        let rig = Rig::new(&["speakers"]);
        let mut muter = unsaved(&rig);
        rig.outputs.desk().starts += 1;
        rig.outputs.press("speakers", true);
        std::thread::sleep(muter.unsaved_for().unwrap());
        muter.forget_saved();
        assert!(!rig.outputs.is("speakers"));
        assert_eq!(standing(&muter), Off);
        // That one takes as long to be saved.
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
    }

    #[test]
    fn an_unmute_by_the_user_is_to_be_saved_too() {
        let rig = Rig::new(&["speakers"]);
        rig.outputs.desk().saves_within = Duration::from_secs(60);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.press("speakers", false);
        muter.look();
        assert_eq!(standing(&muter), Unmuted);
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
    }

    #[test]
    fn a_refused_mute_leaves_an_unsaved_unmute_on_disk() {
        let rig = Rig::new(&["speakers"]);
        let mut muter = unsaved(&rig);
        rig.outputs.desk().refuses = true;
        muter.mute().unwrap_err();
        assert_eq!(rig.owed_on_disk(), ["speakers"]);
        assert!(muter.unsaved_for().is_some());
    }

    #[test]
    fn an_output_muted_again_before_that_is_owed_once() {
        let rig = Rig::new(&["speakers"]);
        rig.outputs.desk().saves_within = Duration::from_secs(60);
        let mut muter = rig.start(1, &[]);
        for _ in 0..2 {
            muter.mute().unwrap();
            assert_eq!(rig.owed_on_disk(), ["speakers"]);
            assert!(muter.unsaved_for().is_none());
            muter.undo().unwrap();
            assert_eq!(rig.owed_on_disk(), ["speakers"]);
        }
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
        rig.record(1).write(&["speakers".into()], &[]).unwrap();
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

    /// What released versions have written, and still have to read.
    #[test]
    fn the_file_is_the_one_that_windows_has_had() {
        let rig = Rig::new(&["speakers"]);
        let file = rig.dir.path().join("pc-mute.json");
        let old = r#"[{"pid":1,"created":134109216000000000,"outputs":["speakers"]}]"#;
        fs::write(&file, old).unwrap();
        let created = Created::At(134_109_216_000_000_000);
        assert_eq!(rig.record(0).read()[0].copy, Copy { pid: 1, created });
        rig.outputs.press("speakers", true);
        let mut muter = rig.start(2, &[]);
        assert!(!rig.outputs.is("speakers"));
        muter.mute().unwrap();
        let new = r#"[{"pid":2,"created":7,"outputs":["speakers"]}]"#;
        assert_eq!(fs::read_to_string(&file).unwrap(), new);
    }

    #[test]
    fn a_copy_on_linux_is_told_by_the_start_of_the_computer_too() {
        let rig = Rig::new(&["speakers"]);
        let created = Created::After("a-boot 123".into());
        let copy = Copy { pid: 1, created };
        let record = Record::new(rig.dir.path().join("pc-mute.json"), copy.clone());
        record.write(&["speakers".into()], &[]).unwrap();
        assert_eq!(record.read()[0].copy, copy);
    }

    /// It is not known whether it was done, so it is owed.
    #[test]
    fn an_output_that_goes_as_it_is_muted_is_owed() {
        for is_done in [true, false] {
            let rig = Rig::new(&["speakers"]);
            let mut muter = rig.start(1, &[]);
            rig.outputs.desk().goes_as_muted = Some(is_done);
            assert!(muter.mute().is_err());
            assert_eq!(rig.owed_on_disk(), ["speakers"]);
            muter.look();
            assert_eq!(rig.owed_on_disk(), ["speakers"]);

            // It is back as the system kept it.
            let saved = rig.outputs.desk().saved.get("speakers").copied();
            rig.outputs.press("speakers", saved.unwrap_or_default());
            muter.look();
            assert!(!rig.outputs.is("speakers"));
            assert!(rig.owed_on_disk().is_empty());
            assert_eq!(standing(&muter), Off);
        }
    }

    /// As after a restart of PipeWire, or if it mutes only what plays.
    #[test]
    fn a_mute_that_may_still_come_is_owed_until_it_is_settled() {
        for comes in [true, false] {
            let rig = Rig::new(&["speakers"]);
            rig.start(1, &[]).mute().unwrap();
            rig.outputs.press("speakers", false);
            rig.outputs.desk().to_come = vec!["speakers".into()];
            let mut muter = rig.start(2, &[]);
            assert_eq!(rig.owed_on_disk(), ["speakers"]);
            assert_eq!(standing(&muter), StillMuted);

            // Wanted again, it is no unmute by the user that it does not show.
            muter.mute().unwrap();
            rig.outputs.press("speakers", false);
            muter.look();
            assert_eq!(standing(&muter), Kept);
            assert!(muter.undo().is_err());

            rig.outputs.press("speakers", comes);
            rig.outputs.desk().to_come.clear();
            muter.look();
            assert!(!rig.outputs.is("speakers"));
            assert!(rig.owed_on_disk().is_empty());
            assert_eq!(standing(&muter), Off);
        }
    }

    // ─── Ports ──────────────────────────────────────────────────────────────

    /// One device that plays on its speakers, and whose mute goes along with a
    /// change of its port.
    fn rig_with_ports() -> Rig {
        let rig = Rig::new(&["card:speakers"]);
        rig.outputs.desk().carries = true;
        rig
    }

    #[test]
    fn a_mute_that_came_along_to_another_port_is_undone_there_too() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.look();
        assert_eq!(standing(&muter), Kept);
        assert_eq!(rig.owed_on_disk(), ["card:speakers", "card:headphones"]);
        muter.undo().unwrap();
        assert!(!rig.outputs.is("card:headphones"));
        assert_eq!(standing(&muter), Off);
        assert_eq!(rig.owed_on_disk(), ["card:speakers"]);

        rig.outputs.change_port("card:speakers");
        assert!(rig.outputs.is("card:speakers"), "the system kept it");
        muter.look();
        assert!(!rig.outputs.is("card:speakers"));
        assert!(rig.owed_on_disk().is_empty());
    }

    /// The notice of the change comes only after the casts have ended.
    #[test]
    fn a_port_that_changes_as_the_mute_is_undone_is_unmuted() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.undo().unwrap();
        assert!(!rig.outputs.is("card:headphones"));
    }

    #[test]
    fn a_port_that_changes_while_the_app_is_not_running_is_unmuted() {
        let rig = rig_with_ports();
        rig.start(1, &[]).mute().unwrap();
        rig.outputs.change_port("card:headphones");
        rig.start(2, &[]);
        assert!(!rig.outputs.is("card:headphones"));
    }

    /// The device was not the one in use when its port changed.
    #[test]
    fn a_mute_that_came_along_unnoticed_is_undone_once_it_is_in_use() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        rig.outputs.press("other", false);
        rig.outputs.use_output("other");
        muter.look();
        muter.undo().unwrap();
        assert!(rig.outputs.is("card:headphones"));
        rig.outputs.use_output("card:headphones");
        muter.look();
        assert!(!rig.outputs.is("card:headphones"));
    }

    /// Whether it is muted could not be asked at first.
    #[test]
    fn a_mute_that_came_along_is_found_at_the_next_look() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        let muted = rig.outputs.desk().muted.remove("card:headphones").unwrap();
        muter.look();
        rig.outputs
            .desk()
            .muted
            .insert("card:headphones".into(), muted);
        muter.undo().unwrap();
        assert!(!rig.outputs.is("card:headphones"));
    }

    /// The speakers are still owed all that time.
    #[test]
    fn a_mute_by_the_user_on_the_new_port_is_theirs() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.undo().unwrap();
        rig.outputs.press("card:headphones", true);
        muter.look();
        assert!(rig.outputs.is("card:headphones"));

        // Nor in the next cast, or in one that ends while another device is used.
        muter.mute().unwrap();
        rig.outputs.press("other", false);
        rig.outputs.use_output("other");
        muter.look();
        rig.outputs.use_output("card:headphones");
        muter.look();
        muter.undo().unwrap();
        assert!(rig.outputs.is("card:headphones"));

        // Nor after a restart of the app.
        drop(muter);
        let mut muter = rig.start(2, &[]);
        assert!(rig.outputs.is("card:headphones"));

        // The speakers are paid when they are back, and all is forgotten.
        rig.outputs.change_port("card:speakers");
        muter.look();
        assert!(!rig.outputs.is("card:speakers"));
        assert!(rig.owed_on_disk().is_empty() && muter.seen.is_empty());
        rig.outputs.change_port("card:headphones");
        muter.look();
        assert!(rig.outputs.is("card:headphones"));
    }

    /// The headphones were the user's to mute until we muted them.
    #[test]
    fn a_mute_that_goes_on_to_a_third_port_before_a_look_is_undone_there_too() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.undo().unwrap();
        assert_eq!(muter.seen, ["card:headphones"]);

        muter.mute_output("card:headphones").unwrap();
        rig.outputs.change_port("card:line");
        muter.look();
        muter.undo().unwrap();
        assert!(!rig.outputs.is("card:line"));
        assert_eq!(rig.owed_on_disk(), ["card:speakers", "card:headphones"]);
    }

    #[test]
    fn a_refused_mute_leaves_what_was_seen() {
        let rig = rig_with_ports();
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.undo().unwrap();
        rig.outputs.desk().refuses = true;
        assert!(muter.mute_output("card:headphones").is_err());
        assert_eq!(muter.seen, ["card:headphones"]);
    }

    #[test]
    fn a_mute_of_the_users_that_comes_along_stays() {
        let rig = rig_with_ports();
        rig.outputs.press("card:speakers", true);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.look();
        muter.undo().unwrap();
        assert!(rig.outputs.is("card:headphones"));
    }

    /// The price of not knowing: this one the user had muted before.
    #[test]
    fn a_port_that_was_muted_before_is_unmuted_with_ours() {
        let rig = rig_with_ports();
        rig.outputs
            .desk()
            .saved
            .insert("card:headphones".into(), true);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.look();
        muter.undo().unwrap();
        assert!(!rig.outputs.is("card:headphones"));
    }

    /// As with PipeWire, whose session manager gives each port its own mute.
    #[test]
    fn where_no_mute_comes_along_a_muted_port_is_the_users() {
        let rig = rig_with_ports();
        rig.outputs.desk().carries = false;
        rig.outputs
            .desk()
            .saved
            .insert("card:headphones".into(), true);
        let mut muter = rig.start(1, &[]);
        muter.mute().unwrap();
        rig.outputs.change_port("card:headphones");
        muter.look();
        muter.undo().unwrap();
        assert!(rig.outputs.is("card:headphones"));
    }
}
