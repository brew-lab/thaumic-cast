//! Browser process discovery for WASAPI process-tree capture.

use std::collections::HashMap;

use thaumic_core::capture::CaptureError;

use crate::process::{running_processes, Listed};

/// Maximum parent-walk depth to prevent cycles from PID reuse.
const MAX_WALK_DEPTH: usize = 10;

/// Finds the root process of `browser`, an executable name in lower case.
///
/// The root is the topmost process with that name, which
/// `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE` needs to capture the entire tree, Audio
/// Service utility process included. With several running, the lowest PID (the oldest) is chosen.
///
/// # Errors
///
/// [`CaptureError::BrowserNotRunning`] when no process has that name.
pub fn find_browser_pid(browser: &'static str) -> Result<u32, CaptureError> {
    let processes = running_processes()?;

    processes
        .iter()
        .filter(|(_, info)| info.exe_name.eq_ignore_ascii_case(browser))
        .map(|(pid, _)| walk_to_root(*pid, browser, &processes))
        .min()
        .ok_or(CaptureError::BrowserNotRunning(browser))
}

/// Walk up the parent chain to find the topmost process with the same executable name.
fn walk_to_root(start_pid: u32, exe_name: &str, processes: &HashMap<u32, Listed>) -> u32 {
    let mut current = start_pid;

    for _ in 0..MAX_WALK_DEPTH {
        let Some(info) = processes.get(&current) else {
            break;
        };

        let parent = info.parent;
        if parent == 0 || parent == current {
            break;
        }

        // Verify parent has the same executable name
        let Some(parent_info) = processes.get(&parent) else {
            break;
        };

        if !parent_info.exe_name.eq_ignore_ascii_case(exe_name) {
            break;
        }

        current = parent;
    }

    current
}
