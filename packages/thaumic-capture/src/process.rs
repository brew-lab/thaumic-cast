//! Processes of Windows.

use std::collections::HashMap;

use thaumic_core::capture::CaptureError;
use windows::core::{Error, Owned, PWSTR};
use windows::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, E_ACCESSDENIED, FILETIME, HANDLE, STILL_ACTIVE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
    WaitForSingleObject, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

/// The most characters a path or an app id can have: the length of a buffer
/// for one.
pub(crate) const LONGEST_NAME: usize = 32_768;

/// An open process. Windows does not give its id to another while it is open.
pub(crate) struct Process {
    pub pid: u32,
    handle: Owned<HANDLE>,
}

// SAFETY: a process handle is a reference to a kernel object, which any thread
// may use. It is closed once, when the last owner drops it.
unsafe impl Send for Process {}
unsafe impl Sync for Process {}

impl Process {
    /// Opens a process to capture it and to be told of its exit.
    ///
    /// # Errors
    ///
    /// [`CaptureError::AppGone`] when no process has that id, and
    /// [`CaptureError::AccessDenied`] for one that runs as administrator while
    /// we do not.
    pub fn pin(pid: u32) -> Result<Self, CaptureError> {
        let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        let process = Self::open(pid, access).map_err(|e| refusal(&e))?;
        // One that has exited can still be opened while anyone else has it open.
        if process.has_exited() {
            return Err(CaptureError::AppGone);
        }
        Ok(process)
    }

    /// Opens a process only to ask what it is, which Windows refuses for fewer.
    pub fn look(pid: u32) -> Option<Self> {
        Self::open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()
    }

    fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<Self, Error> {
        let handle = unsafe { Owned::new(OpenProcess(access, false, pid)?) };
        Ok(Self { pid, handle })
    }

    /// Whether it has exited. For a process that was pinned.
    pub fn has_exited(&self) -> bool {
        unsafe { WaitForSingleObject(*self.handle, 0) == WAIT_OBJECT_0 }
    }

    /// When it was created, which with its id names it for good. `None` once
    /// it has exited.
    pub fn created(&self) -> Option<u64> {
        let mut code = 0;
        // Its times do not tell: that of the exit is undefined until then.
        unsafe { GetExitCodeProcess(*self.handle, &mut code) }.ok()?;
        if code != STILL_ACTIVE.0 as u32 {
            return None;
        }
        let mut created = FILETIME::default();
        let [mut exited, mut kernel, mut user] = [FILETIME::default(); 3];
        unsafe {
            GetProcessTimes(
                *self.handle,
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        }
        .ok()?;
        Some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
    }

    /// The full path of its executable, read into `buffer`.
    pub fn path(&self, buffer: &mut [u16]) -> Option<String> {
        let mut length = buffer.len() as u32;
        let start = PWSTR(buffer.as_mut_ptr());
        unsafe { QueryFullProcessImageNameW(*self.handle, PROCESS_NAME_WIN32, start, &mut length) }
            .ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }

    /// The id of its app, read into `buffer`, if it is one that was installed as
    /// a package.
    pub fn package_app(&self, buffer: &mut [u16]) -> Option<String> {
        let mut length = buffer.len() as u32;
        let start = PWSTR(buffer.as_mut_ptr());
        unsafe { GetApplicationUserModelId(*self.handle, &mut length, Some(start)) }
            .ok()
            .ok()?;
        Some(from_wide(&buffer[..length as usize]))
    }
}

/// Why a process could not be opened.
fn refusal(error: &Error) -> CaptureError {
    match error.code() {
        E_ACCESSDENIED => CaptureError::AccessDenied,
        code if code == ERROR_INVALID_PARAMETER.to_hresult() => CaptureError::AppGone,
        _ => CaptureError::Platform(format!("OpenProcess failed: {error}")),
    }
}

/// A process in the list of those that run.
pub(crate) struct Listed {
    /// The file name of its executable.
    pub exe_name: String,
    pub parent: u32,
}

/// Every running process, by id.
pub(crate) fn running_processes() -> Result<HashMap<u32, Listed>, CaptureError> {
    let failed = |e| CaptureError::Platform(format!("Process enumeration failed: {e}"));
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(|list| Owned::new(list)) }
            .map_err(failed)?;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut processes = HashMap::new();
    let mut next = unsafe { Process32FirstW(*snapshot, &mut entry) };
    next.clone().map_err(failed)?;
    while next.is_ok() {
        let listed = Listed {
            exe_name: from_wide(&entry.szExeFile),
            parent: entry.th32ParentProcessID,
        };
        processes.insert(entry.th32ProcessID, listed);
        next = unsafe { Process32NextW(*snapshot, &mut entry) };
    }
    Ok(processes)
}

/// The text in a buffer, up to its first zero.
pub(crate) fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// Takes a text that COM allocated for the caller to free.
///
/// # Safety
///
/// `text` must be such a text, and is not to be used again.
pub(crate) unsafe fn take_string(text: PWSTR) -> String {
    unsafe {
        let taken = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        taken
    }
}

/// COM on this thread, until it is dropped.
pub(crate) struct Com;

impl Com {
    pub fn join(apartment: COINIT) -> Result<Self, Error> {
        unsafe { CoInitializeEx(None, apartment) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_OUTOFMEMORY;

    use super::*;

    #[test]
    fn this_process_is_found_and_named() {
        let me = Process::pin(std::process::id()).unwrap();
        assert!(!me.has_exited());
        assert!(me.created().is_some());
        let mut buffer = vec![0; LONGEST_NAME];
        let path = me.path(&mut buffer).unwrap();
        let running = running_processes().unwrap();
        assert!(path.ends_with(&running[&me.pid].exe_name), "{path}");
        assert_eq!(me.package_app(&mut buffer), None);
    }

    #[test]
    fn a_process_that_has_gone_is_told_apart() {
        // Ids are multiples of four.
        assert!(matches!(
            Process::pin(3_999_999_999),
            Err(CaptureError::AppGone)
        ));

        let mut child = std::process::Command::new("cmd.exe")
            .args(["/c", "exit"])
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        // `child` still has it open, so its id is still its own.
        assert!(matches!(Process::pin(pid), Err(CaptureError::AppGone)));
        assert_eq!(Process::look(pid).and_then(|gone| gone.created()), None);
    }

    /// No process refuses an administrator, as whom the tests may run, so only
    /// what Windows then says is told apart here.
    #[test]
    fn a_refusal_is_not_an_absence() {
        assert!(matches!(
            refusal(&E_ACCESSDENIED.into()),
            CaptureError::AccessDenied
        ));
        assert!(matches!(
            refusal(&E_OUTOFMEMORY.into()),
            CaptureError::Platform(_)
        ));
    }
}
