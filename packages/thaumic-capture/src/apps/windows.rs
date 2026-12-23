//! The apps that run on Windows.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use base64::prelude::{Engine, BASE64_STANDARD};
use thaumic_core::capture::{AppAudio, AudioSource, CaptureError, CastableApp};
use windows::core::{w, Interface, Owned, Result, BOOL, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, S_OK};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWM_CLOAKED_SHELL};
use windows::Win32::Graphics::Gdi::HPALETTE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::Media::Audio::{
    eRender, AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2,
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

use super::rules::{process_of, tell_apart, ProcessInfo, Running};
use crate::process::{from_wide, running_processes, take_string, Com, Listed, Process};
use crate::wasapi::WasapiSource;

/// The class of the window that frames a Store app. The app is in a child,
/// except while it is minimized.
const STORE_FRAME: &str = "ApplicationFrameWindow";
const STORE_APP: PCWSTR = w!("Windows.UI.Core.CoreWindow");

/// The width and height of an icon, in pixels.
const ICON_SIZE: i32 = 64;

/// The apps that run now. Each is a process, pinned as it is opened.
#[derive(Default)]
pub(crate) struct RunningApps {
    /// Those being captured: a capture keeps its process open.
    captured: Mutex<Vec<Weak<Process>>>,
    /// The name and icon of each program seen so far.
    looks: Mutex<HashMap<String, Look>>,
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
        let processes = listed
            .iter()
            .map(|(pid, p)| (*pid, info(*pid, p)))
            .collect();
        let running = Running {
            windows: windows_in_sight(&processes)
                .map_err(|e| CaptureError::Platform(format!("Window enumeration failed: {e}")))?,
            sessions: sessions()
                .map_err(|e| CaptureError::Platform(format!("Session enumeration failed: {e}")))?,
            shell: owner(unsafe { GetShellWindow() }),
            me: std::process::id(),
            captured: self.captured(),
            processes,
        };
        let apps = running.apps().into_iter().filter_map(|(pid, found)| {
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
                sounding: found.sounding,
                blocked,
            };
            Some((app, found.title))
        });
        Ok(tell_apart(apps.collect()))
    }

    fn open(&self, id: &str) -> std::result::Result<Arc<dyn AudioSource>, CaptureError> {
        let pid = id.split(':').next().and_then(|pid| pid.parse().ok());
        let process = Arc::new(Process::pin(pid.ok_or(CaptureError::AppGone)?)?);
        if self::id(process.pid, process.created()) != id {
            return Err(CaptureError::AppGone);
        }
        let mut captured = lock(&self.captured);
        captured.retain(|process| process.strong_count() > 0);
        captured.push(Arc::downgrade(&process));
        Ok(Arc::new(WasapiSource::of(process)))
    }
}

impl RunningApps {
    fn captured(&self) -> HashSet<u32> {
        let captured = lock(&self.captured);
        captured
            .iter()
            .filter_map(|p| Some(p.upgrade()?.pid))
            .collect()
    }

    /// The name and icon of a program, asked for once.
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
        let icon = item.and_then(|item| {
            icon(&item)
                .inspect_err(|e| log::debug!("[Apps] No icon for {program}: {e}"))
                .ok()
        });
        let look = Look {
            name: name.filter(|name| !name.trim().is_empty()),
            icon,
        };
        lock(&self.looks).insert(program.to_owned(), look.clone());
        look
    }
}

/// Names one running copy of an app. A process whose age may not be known
/// cannot be opened either.
fn id(pid: u32, created: Option<u64>) -> String {
    format!("{pid}:{}", created.unwrap_or_default())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn info(pid: u32, listed: &Listed) -> ProcessInfo {
    let process = Process::look(pid);
    ProcessInfo {
        parent: listed.parent,
        created: process.as_ref().and_then(Process::created),
        path: process.as_ref().and_then(Process::path),
        package: process.as_ref().and_then(Process::package_app),
    }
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

/// The process of each audio session, and whether it is active.
fn sessions() -> Result<Vec<(u32, bool)>> {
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

unsafe fn sessions_of(output: &IMMDevice) -> Result<Vec<(u32, bool)>> {
    let mut found = Vec::new();
    unsafe {
        let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for at in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(at)?.cast()?;
            let state = session.GetState()?;
            if state == AudioSessionStateExpired || session.IsSystemSoundsSession() == S_OK {
                continue;
            }
            found.push((session.GetProcessId()?, state == AudioSessionStateActive));
        }
    }
    Ok(found)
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
        let look = apps.look(None, Some(&format!("{windows}\\explorer.exe")));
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
        assert_eq!(apps.captured(), HashSet::from([me]));
        drop(source);
        assert!(apps.captured().is_empty());

        for gone in [id(me, None), format!("{me}:1"), "x".into(), String::new()] {
            assert!(
                matches!(apps.open(&gone), Err(CaptureError::AppGone)),
                "{gone}"
            );
        }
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
