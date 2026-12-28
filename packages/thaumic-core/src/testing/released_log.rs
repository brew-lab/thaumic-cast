//! The log as a released build writes it: every line at `info` and above.

use parking_lot::{Mutex, MutexGuard};

/// The lines written since the running [`ReleasedLog`] began.
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Held by the running [`ReleasedLog`].
static RUNNING: Mutex<()> = Mutex::new(());

struct Recorder;

impl log::Log for Recorder {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let line = record.args().to_string();
        LINES.lock().push(line);
    }

    fn flush(&self) {}
}

/// Records the log of the whole process for as long as it lives, whichever
/// thread writes it. That includes the tests running beside this one, so look
/// for words that no other test uses.
pub(crate) struct ReleasedLog {
    _running: MutexGuard<'static, ()>,
}

impl ReleasedLog {
    /// Starts recording, once no other test does.
    pub fn record() -> Self {
        let running = RUNNING.lock();
        // Refused if it is set already, by an earlier test.
        let _ = log::set_logger(&Recorder);
        LINES.lock().clear();
        log::set_max_level(log::LevelFilter::Info);
        Self { _running: running }
    }

    /// The lines so far that contain `text`, in any case.
    pub fn lines_with(&self, text: &str) -> Vec<String> {
        let text = text.to_lowercase();
        let lines = LINES.lock();
        lines
            .iter()
            .filter(|line| line.to_lowercase().contains(&text))
            .cloned()
            .collect()
    }
}

impl Drop for ReleasedLog {
    fn drop(&mut self) {
        log::set_max_level(log::LevelFilter::Off);
    }
}
