//! The apps that run on Windows.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use base64::prelude::{Engine, BASE64_STANDARD};
use thaumic_core::capture::{AppAudio, AudioSource, CaptureError, CastableApp};
use windows::core::{w, Interface, Owned, Result, BOOL, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, S_OK};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWM_CLOAKED_SHELL};
use windows::Win32::Graphics::Gdi::HPALETTE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::Media::Audio::{
    eRender, AudioSessionStateExpired, IAudioSessionControl, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription};
use windows::Win32::System::Com::{
    CoCreateInstance, CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STATFLAG_NONAME,
    STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    IShellItem2, IShellItemImageFactory, IVirtualDesktopManager, SHCreateItemFromParsingName,
    SHCreateMemStream, VirtualDesktopManager, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetClassNameW, GetShellWindow, GetWindowLongPtrW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

use super::rules::{process_of, ProcessInfo, Running};
use super::{id, pid_of, tell_apart, Captured};
use crate::process::{
    from_wide, running_processes, take_string, Com, Listed, Process, LONGEST_NAME,
};
use crate::wasapi::WasapiSource;

/// The class of the window that frames a Store app. The app is in a child,
/// except while it is minimized.
const STORE_FRAME: &str = "ApplicationFrameWindow";
const STORE_APP: PCWSTR = w!("Windows.UI.Core.CoreWindow");

/// The width and height of an icon, in pixels.
const ICON_SIZE: i32 = 64;

/// `E_PENDING`: the shell is still loading what was asked for. The crate keeps it
/// with URL monikers, a whole feature for one number.
const STILL_LOADING: HRESULT = HRESULT(0x8000_000A_u32 as i32);

/// The apps that run now. Each is a process, pinned as it is opened.
#[derive(Default)]
pub(crate) struct RunningApps {
    /// Those being captured: a capture keeps its process open.
    captured: Captured<Process>,
    /// The program of each process in the last list, by its id and when it was
    /// created.
    programs: Mutex<HashMap<(u32, u64), Program>>,
    /// The name and icon of each program seen so far.
    looks: Mutex<HashMap<String, Look>>,
}

/// What a process runs, which never changes.
#[derive(Clone, Default)]
struct Program {
    path: Option<String>,
    package: Option<String>,
}

/// How a program shows itself.
#[derive(Clone)]
struct Look {
    name: Option<String>,
    icon: Option<String>,
}

impl AppAudio for RunningApps {
    fn list(&self) -> std::result::Result<Vec<CastableApp>, CaptureError> {
        // The shell's icons want this kind of apartment. A thread that is in
        // the other kind can still ask, only more slowly.
        let _com = Com::join(COINIT_APARTMENTTHREADED).ok();
        let listed = running_processes()?;
        let processes = self.processes(&listed);
        let running = Running {
            windows: windows_in_sight(&processes)
                .map_err(|e| CaptureError::Platform(format!("Window enumeration failed: {e}")))?,
            sessions: sessions()
                .map_err(|e| CaptureError::Platform(format!("Session enumeration failed: {e}")))?,
            shell: owner(unsafe { GetShellWindow() }),
            me: std::process::id(),
            captured: self.captured.all().iter().map(|p| p.pid).collect(),
            processes,
        };
        let apps = running.apps().into_iter().filter_map(|(pid, title)| {
            let blocked = match Process::pin(pid) {
                Ok(_) => false,
                Err(CaptureError::AccessDenied) => true,
                // It has exited meanwhile.
                Err(_) => return None,
            };
            let ProcessInfo {
                created,
                path,
                package,
                ..
            } = &running.processes[&pid];
            let exe_name = &listed[&pid].exe_name;
            let look = self.look(package.as_deref(), path.as_deref());
            let app = CastableApp {
                id: id(pid, *created),
                remember_key: package.clone().unwrap_or_else(|| exe_name.to_lowercase()),
                name: look.name.unwrap_or_else(|| exe_name.clone()),
                window_title: None,
                icon: look.icon,
                blocked,
            };
            Some((app, title))
        });
        Ok(tell_apart(apps.collect()))
    }

    fn open(&self, id: &str) -> std::result::Result<Arc<dyn AudioSource>, CaptureError> {
        let pid = pid_of(id).ok_or(CaptureError::AppGone)?;
        let process = Arc::new(Process::pin(pid)?);
        if super::id(process.pid, process.created()) != id {
            return Err(CaptureError::AppGone);
        }
        self.captured.add(&process);
        Ok(Arc::new(WasapiSource::of(process)))
    }
}

impl RunningApps {
    /// What is known of the processes in `listed`. The program of each is asked
    /// for once: the list is read every 2 s, and few are new.
    fn processes(&self, listed: &HashMap<u32, Listed>) -> HashMap<u32, ProcessInfo> {
        let mut known = lock(&self.programs);
        let mut still = HashMap::with_capacity(listed.len());
        let mut buffer = vec![0; LONGEST_NAME];
        let mut processes = HashMap::with_capacity(listed.len());
        for (&pid, listed) in listed {
            let process = Process::look(pid);
            let created = process.as_ref().and_then(Process::created);
            // Its id alone can be another's by now.
            let copy = created.map(|created| (pid, created));
            let program = copy.and_then(|copy| known.remove(&copy));
            let program = program.unwrap_or_else(|| Program {
                path: process.as_ref().and_then(|p| p.path(&mut buffer)),
                package: process.as_ref().and_then(|p| p.package_app(&mut buffer)),
            });
            if let Some(copy) = copy {
                still.insert(copy, program.clone());
            }
            let info = ProcessInfo {
                parent: listed.parent,
                created,
                path: program.path,
                package: program.package,
            };
            processes.insert(pid, info);
        }
        *known = still;
        processes
    }

    /// The name and icon of a program, asked for until the shell has them.
    fn look(&self, package: Option<&str>, path: Option<&str>) -> Look {
        let Some(program) = package.or(path) else {
            return Look {
                name: None,
                icon: None,
            };
        };
        if let Some(look) = lock(&self.looks).get(program) {
            return look.clone();
        }
        let packaged = package.and_then(|id| shell_item(&format!("shell:AppsFolder\\{id}")));
        let item = packaged.clone().or_else(|| shell_item(path?));
        let name = match (&packaged, &item) {
            (Some(item), _) => unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok(),
            (None, Some(item)) => unsafe { item.GetString(&PKEY_FileDescription) }.ok(),
            (None, None) => None,
        };
        let name = name.map(|name| unsafe { take_string(name) });
        let mut is_loading = false;
        let icon = item.and_then(|item| {
            icon(&item)
                .inspect_err(|e| {
                    is_loading = e.code() == STILL_LOADING;
                    log::debug!("[Apps] No icon for {program}: {e}");
                })
                .ok()
        });
        let look = Look {
            name: name.filter(|name| !name.trim().is_empty()),
            icon,
        };
        // The next list asks again for what the shell is still loading.
        if !is_loading {
            lock(&self.looks).insert(program.to_owned(), look.clone());
        }
        look
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The process of a window.
fn owner(window: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// The process and title of each window a user can see, topmost first.
fn windows_in_sight(processes: &HashMap<u32, ProcessInfo>) -> Result<Vec<(u32, String)>> {
    unsafe extern "system" fn note(window: HWND, windows: LPARAM) -> BOOL {
        // SAFETY: `EnumWindows` below passes the vector, and returns after the
        // last call.
        unsafe { &mut *(windows.0 as *mut Vec<HWND>) }.push(window);
        true.into()
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(note), LPARAM(&raw mut windows as isize))? };
    let desktops: Option<IVirtualDesktopManager> =
        unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER) }
            .inspect_err(|e| log::debug!("[Apps] The virtual desktops cannot be asked: {e}"))
            .ok();
    Ok(windows
        .into_iter()
        .filter_map(|window| in_sight(window, desktops.as_ref(), processes))
        .collect())
}

/// Whether a window is on a virtual desktop other than the one shown. One that
/// is on none, as that of a suspended app, is not.
fn is_on_another_desktop(desktops: &IVirtualDesktopManager, window: HWND) -> bool {
    unsafe {
        let on = desktops.GetWindowDesktopId(window);
        let shown = desktops.IsWindowOnCurrentVirtualDesktop(window);
        on.is_ok_and(|desktop| desktop != GUID::zeroed())
            && shown.is_ok_and(|shown| !shown.as_bool())
    }
}

/// The id of the packaged app that a window belongs to.
fn package_of(window: HWND) -> Result<String> {
    let id = unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window)?;
        store.GetValue(&PKEY_AppUserModel_ID)?
    };
    Ok(id.to_string())
}

fn in_sight(
    window: HWND,
    desktops: Option<&IVirtualDesktopManager>,
    processes: &HashMap<u32, ProcessInfo>,
) -> Option<(u32, String)> {
    let mut text = [0u16; 512];
    unsafe {
        let is_tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if is_tool || !IsWindowVisible(window).as_bool() {
            return None;
        }
        // Kept by Windows for an app that is suspended, or on another desktop,
        // where the user has it open all the same.
        let mut cloaked = 0u32;
        let size = std::mem::size_of_val(&cloaked) as u32;
        let asked = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size);
        if asked.is_ok()
            && cloaked != 0
            && !(cloaked == DWM_CLOAKED_SHELL
                && desktops.is_some_and(|desktops| is_on_another_desktop(desktops, window)))
        {
            return None;
        }
        GetWindowTextW(window, &mut text);
        let title = from_wide(&text);
        if title.trim().is_empty() {
            return None;
        }
        text.fill(0);
        GetClassNameW(window, &mut text);
        let app = if from_wide(&text) != STORE_FRAME {
            owner(window)?
        } else if let Ok(app) = FindWindowExW(Some(window), None, STORE_APP, None) {
            owner(app)?
        } else {
            process_of(processes, &package_of(window).ok()?)?
        };
        Some((app, title))
    }
}

/// The process of each audio session.
fn sessions() -> Result<Vec<u32>> {
    let mut sessions = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for at in 0..outputs.GetCount()? {
            // An output can go while it is asked.
            let asked = outputs.Item(at).and_then(|output| sessions_of(&output));
            match asked {
                Ok(found) => sessions.extend(found),
                Err(e) => log::debug!("[Apps] An output does not tell its sessions: {e}"),
            }
        }
    }
    Ok(sessions)
}

unsafe fn sessions_of(output: &IMMDevice) -> Result<Vec<u32>> {
    let mut found = Vec::new();
    unsafe {
        let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for at in 0..sessions.GetCount()? {
            // A session can go while it is asked; the others still count.
            match sessions
                .GetSession(at)
                .and_then(|session| player_of(&session))
            {
                Ok(pid) => found.extend(pid),
                Err(e) => log::debug!("[Apps] A session does not tell its process: {e}"),
            }
        }
    }
    Ok(found)
}

/// The process of a session that is still in use and an app's.
unsafe fn player_of(session: &IAudioSessionControl) -> Result<Option<u32>> {
    unsafe {
        let session: IAudioSessionControl2 = session.cast()?;
        if session.GetState()? == AudioSessionStateExpired
            || session.IsSystemSoundsSession() == S_OK
        {
            return Ok(None);
        }
        session.GetProcessId().map(Some)
    }
}

fn shell_item(name: &str) -> Option<IShellItem2> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(name), None) }
        .inspect_err(|e| log::debug!("[Apps] The shell does not know {name}: {e}"))
        .ok()
}

/// The icon of a program, as a PNG data URL.
fn icon(item: &IShellItem2) -> Result<String> {
    let size = SIZE {
        cx: ICON_SIZE,
        cy: ICON_SIZE,
    };
    let mut png;
    unsafe {
        let images: IShellItemImageFactory = item.cast()?;
        let bitmap = Owned::new(images.GetImage(size, SIIGBF_ICONONLY)?);
        let imaging: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = imaging.CreateBitmapFromHBITMAP(
            *bitmap,
            HPALETTE::default(),
            WICBitmapUsePremultipliedAlpha,
        )?;
        let stream = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(None)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;

        let mut about = STATSTG::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        png = vec![0u8; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        stream
            .Read(png.as_mut_ptr().cast(), png.len() as u32, None)
            .ok()?;
    }
    Ok(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(&png)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_has_a_name_and_an_icon() {
        let _com = Com::join(COINIT_APARTMENTTHREADED).unwrap();
        let apps = RunningApps::default();
        let windows = std::env::var("SystemRoot").unwrap();
        let path = format!("{windows}\\explorer.exe");
        let mut look = apps.look(None, Some(&path));
        // The shell may still be loading it, which is not to be remembered.
        for _ in 0..100 {
            if look.icon.is_some() {
                break;
            }
            assert!(apps.looks.lock().unwrap().is_empty());
            std::thread::sleep(std::time::Duration::from_millis(50));
            look = apps.look(None, Some(&path));
        }
        assert!(look.name.is_some_and(|name| name != "explorer.exe"));
        let icon = look.icon.expect("an icon");
        let png = BASE64_STANDARD.decode(icon.strip_prefix("data:image/png;base64,").unwrap());
        let png = png.unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((size(16), size(20)), (ICON_SIZE as u32, ICON_SIZE as u32));
        assert_eq!(apps.looks.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_program_the_shell_does_not_know_has_neither() {
        let apps = RunningApps::default();
        for (package, path) in [(None, None), (None, Some("C:\\no\\such.exe"))] {
            let look = apps.look(package, path);
            assert!(look.name.is_none() && look.icon.is_none());
        }
    }

    #[test]
    fn only_the_very_process_that_was_listed_is_opened() {
        let apps = RunningApps::default();
        let me = std::process::id();
        let listed = id(me, Process::look(me).unwrap().created());
        let source = apps.open(&listed).unwrap();
        assert_eq!(apps.captured.all()[0].pid, me);
        drop(source);
        assert!(apps.captured.all().is_empty());

        for gone in [id(me, None), format!("{me}:1"), "x".into(), String::new()] {
            assert!(
                matches!(apps.open(&gone), Err(CaptureError::AppGone)),
                "{gone}"
            );
        }
    }

    #[test]
    fn the_program_of_a_process_is_kept_while_that_process_is_listed() {
        let apps = RunningApps::default();
        let me = std::process::id();
        let mut listed = running_processes().unwrap();
        listed.retain(|pid, _| *pid == me);
        let path = apps.processes(&listed)[&me].path.clone().unwrap();
        assert!(path.ends_with(&listed[&me].exe_name), "{path}");

        // Kept: it is not asked for again.
        let created = Process::look(me).unwrap().created().unwrap();
        let known = |copy, path: &str| {
            let program = Program {
                path: Some(path.into()),
                package: None,
            };
            apps.programs.lock().unwrap().insert(copy, program);
        };
        known((me, created), "kept");
        // One that had the same id before.
        known((me, created - 1), "gone");
        for _ in 0..2 {
            assert_eq!(apps.processes(&listed)[&me].path.as_deref(), Some("kept"));
            assert_eq!(apps.programs.lock().unwrap().len(), 1);
        }
        assert!(apps.processes(&HashMap::new()).is_empty());
        assert!(apps.programs.lock().unwrap().is_empty());
    }

    /// Windows does not say when the idle process, 0, was created.
    #[test]
    fn a_process_of_unknown_age_is_not_kept() {
        let apps = RunningApps::default();
        let mut listed = running_processes().unwrap();
        listed.retain(|pid, _| *pid == 0);
        assert_eq!(listed.len(), 1);
        assert_eq!(apps.processes(&listed)[&0].created, None);
        assert!(apps.programs.lock().unwrap().is_empty());
    }

    /// Reads only. What it finds depends on who runs it: over SSH or from WSL
    /// there are no windows.
    #[test]
    fn the_list_can_be_read_and_leaves_this_process_out() {
        let me = format!("{}:", std::process::id());
        match RunningApps::default().list() {
            Ok(apps) => assert!(!apps.iter().any(|app| app.id.starts_with(&me))),
            // A computer with no audio service, as one that only builds.
            Err(e) => eprintln!("no list: {e}"),
        }
    }
}
