//! Browser process discovery for WASAPI process-tree capture.
//!
//! Enumerates processes via `CreateToolhelp32Snapshot` and finds the root
//! browser PID for process-tree loopback capture.

use std::collections::HashMap;

use thaumic_core::capture::CaptureError;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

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
    let processes = enumerate_processes()
        .map_err(|e| CaptureError::Platform(format!("Process enumeration failed: {}", e)))?;

    processes
        .iter()
        .filter(|(_, info)| info.exe_name_lower == browser)
        .map(|(pid, _)| walk_to_root(*pid, browser, &processes))
        .min()
        .ok_or(CaptureError::BrowserNotRunning(browser))
}

struct ProcessInfo {
    /// Lowercased exe name (for comparisons — normalized once at enumeration).
    exe_name_lower: String,
    parent_pid: u32,
}

/// Walk up the parent chain to find the topmost process with the same executable name.
/// `exe_name_lower` must already be lowercased.
fn walk_to_root(
    start_pid: u32,
    exe_name_lower: &str,
    processes: &HashMap<u32, ProcessInfo>,
) -> u32 {
    let mut current = start_pid;

    for _ in 0..MAX_WALK_DEPTH {
        let Some(info) = processes.get(&current) else {
            break;
        };

        let parent = info.parent_pid;
        if parent == 0 || parent == current {
            break;
        }

        // Verify parent has the same executable name
        let Some(parent_info) = processes.get(&parent) else {
            break;
        };

        if parent_info.exe_name_lower != exe_name_lower {
            break;
        }

        current = parent;
    }

    current
}

/// RAII wrapper for a Windows HANDLE that calls CloseHandle on drop.
struct HandleGuard(windows::Win32::Foundation::HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Enumerate all running processes via CreateToolhelp32Snapshot.
fn enumerate_processes() -> Result<HashMap<u32, ProcessInfo>, String> {
    let snapshot = HandleGuard(
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
            .map_err(|e| format!("CreateToolhelp32Snapshot failed: {}", e))?,
    );

    let mut result = HashMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let ok = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    if ok.is_err() {
        return Err("Process32First failed".to_string());
    }

    loop {
        let exe_name = String::from_utf16_lossy(
            &entry.szExeFile[..entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len())],
        );

        let exe_name_lower = exe_name.to_lowercase();
        result.insert(
            entry.th32ProcessID,
            ProcessInfo {
                exe_name_lower,
                parent_pid: entry.th32ParentProcessID,
            },
        );

        if unsafe { Process32NextW(snapshot.0, &mut entry) }.is_err() {
            break;
        }
    }

    Ok(result)
}
