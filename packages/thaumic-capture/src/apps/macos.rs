//! The apps that run on macOS.

use std::collections::{HashMap, HashSet};
use std::mem::{size_of, MaybeUninit};
use std::sync::Arc;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use thaumic_core::capture::{AppAudio, AudioSource, CaptureError, CastableApp};

use super::audio_processes::Mac;
use super::{id, pid_of, tell_apart, Captured};
use crate::tap::{audio_processes, responsible_for, TapSource, Wish};

/// The apps that run now.
pub(crate) struct RunningApps {
    captured: Captured<App>,
    /// Whether what is captured is to be muted on this Mac.
    wish: Wish,
}

/// One running copy of an app. An id alone can be another's by now.
pub(crate) struct App {
    pid: u32,
    created: u64,
    /// With the other casts': each must see the same owners.
    captured: Captured<App>,
}

impl App {
    pub(crate) fn is_running(&self) -> bool {
        process(self.pid).is_some_and(|(_, created)| created == self.created)
    }

    /// The Core Audio numbers of its processes, its helpers' too.
    pub(crate) fn sound(&self) -> Result<Vec<u32>, CaptureError> {
        Ok(look(&self.captured)?.sound_of(self.pid))
    }
}

impl RunningApps {
    pub(crate) fn new(wish: Wish) -> Self {
        Self {
            captured: Captured::default(),
            wish,
        }
    }

    fn listed(&self) -> Result<Vec<CastableApp>, CaptureError> {
        let mac = look(&self.captured)?;
        let apps = mac.apps().into_iter().filter_map(|pid| {
            let (_, created) = *mac.processes.get(&pid)?;
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32);
            let app = app.as_deref();
            let name = app.and_then(|app| app.localizedName());
            let name = name.map(|name| name.to_string());
            let bundle = app.and_then(|app| app.bundleIdentifier());
            let bundle = bundle.map(|bundle| bundle.to_string());
            let path = path(pid);
            let file = path.rsplit('/').next().unwrap_or_default().to_owned();
            let app = CastableApp {
                id: id(pid, Some(created)),
                remember_key: bundle.unwrap_or(path),
                name: name.unwrap_or(file),
                window_title: None,
                icon: None,
                blocked: false,
            };
            // Two copies of one app have nothing else that a user could see.
            Some((app, Some(pid.to_string())))
        });
        Ok(tell_apart(apps.collect()))
    }
}

impl AppAudio for RunningApps {
    fn list(&self) -> Result<Vec<CastableApp>, CaptureError> {
        // Threads that are not Cocoa's have no pool, and would keep all of it.
        autoreleasepool(|_| self.listed())
    }

    fn open(&self, id: &str) -> Result<Arc<dyn AudioSource>, CaptureError> {
        let pid = pid_of(id).ok_or(CaptureError::AppGone)?;
        let (_, created) = process(pid).ok_or(CaptureError::AppGone)?;
        if super::id(pid, Some(created)) != id {
            return Err(CaptureError::AppGone);
        }
        let captured = self.captured.clone();
        let app = Arc::new(App {
            pid,
            created,
            captured,
        });
        self.captured.add(&app);
        Ok(Arc::new(TapSource::new(app, self.wish.clone())))
    }
}

/// What runs on this Mac, and the apps that the system lists. Each cast asks
/// this every second, so no app is asked for more than is needed there. To be
/// called with a pool.
fn look(captured: &Captured<App>) -> Result<Mac, CaptureError> {
    let began = std::time::Instant::now();
    let open = open_apps();
    let listed = began.elapsed();
    let audio = audio_processes()?;
    let sounding = began.elapsed() - listed;
    let me = std::process::id();
    let mut mac = Mac {
        me,
        captured: captured.all().iter().map(|app| app.pid).collect(),
        ..Mac::default()
    };
    let asked = open.keys().chain(&mac.captured).copied();
    let asked = asked.chain(audio.iter().map(|process| process.pid));
    for pid in asked.chain([me]).collect::<HashSet<_>>() {
        if let Some(responsible) = responsible_for(pid) {
            mac.responsible.insert(pid, responsible);
        }
        let mut above = pid;
        while !mac.processes.contains_key(&above) {
            let Some(info) = process(above) else { break };
            mac.processes.insert(above, info);
            above = info.0;
        }
    }
    (mac.open, mac.audio) = (open, audio);
    let all = began.elapsed();
    if all.as_millis() > 80 {
        log::info!("PROBE look {all:.1?}: open apps {listed:.1?}, core audio {sounding:.1?}");
    }
    Ok(mac)
}

/// The processes that the system lists as apps, with whether each is in the
/// Dock. The list only moves on while the main thread runs its loop, as that of
/// the desktop app does.
fn open_apps() -> HashMap<u32, bool> {
    let mut open = HashMap::new();
    for app in &NSWorkspace::sharedWorkspace().runningApplications() {
        let in_dock = match app.activationPolicy() {
            NSApplicationActivationPolicy::Regular => true,
            NSApplicationActivationPolicy::Accessory => false,
            _ => continue,
        };
        // -1 is one that has exited.
        let Ok(pid) = u32::try_from(app.processIdentifier()) else {
            continue;
        };
        open.insert(pid, in_dock);
    }
    open
}

/// The parent of a process, and when it was created, in microseconds. `None`
/// for one that has exited, and for those of other users, as the system's.
fn process(pid: u32) -> Option<(u32, u64)> {
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: the buffer is what this question is answered with, and its size
    // is given. Only a whole answer is read.
    let info = unsafe {
        let buffer = info.as_mut_ptr().cast();
        let got = libc::proc_pidinfo(pid as i32, libc::PROC_PIDTBSDINFO, 0, buffer, size);
        (got == size).then(|| info.assume_init())?
    };
    let created = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec;
    Some((info.pbi_ppid, created))
}

/// The executable of a process, empty if it cannot be read.
fn path(pid: u32) -> String {
    let mut buffer = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer and its size belong together.
    let length = unsafe {
        let start = buffer.as_mut_ptr().cast();
        libc::proc_pidpath(pid as i32, start, buffer.len() as u32)
    };
    String::from_utf8_lossy(&buffer[..length.max(0) as usize]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates no tap, so nobody is asked anything.
    #[test]
    fn only_the_very_process_that_was_listed_is_opened() {
        let apps = RunningApps::new(Wish::default());
        let pid = std::process::id();
        let (_, created) = process(pid).unwrap();
        let source = apps.open(&id(pid, Some(created))).unwrap();
        assert_eq!(apps.captured.all().len(), 1);
        drop(source);
        assert!(apps.captured.all().is_empty());

        for gone in [
            format!("{pid}:1"),
            "4000000000:1".into(),
            "x".into(),
            String::new(),
        ] {
            let opened = apps.open(&gone);
            assert!(matches!(opened, Err(CaptureError::AppGone)), "{gone}");
        }
    }

    #[test]
    fn a_process_that_has_exited_is_not_running() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let pid = child.id();
        let (parent, created) = process(pid).unwrap();
        assert_eq!(parent, std::process::id());
        let app = App {
            pid,
            created,
            captured: Captured::default(),
        };
        assert!(app.is_running());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!app.is_running());
    }
}
