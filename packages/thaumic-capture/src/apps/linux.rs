//! The apps that sound on Linux, as the sound server and `/proc` tell them.

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use libpulse_binding::context::introspect::ClientInfo;
use libpulse_binding::context::subscribe::InterestMaskSet;
use libpulse_binding::proplist::properties::{
    APPLICATION_NAME, APPLICATION_PROCESS_BINARY, APPLICATION_PROCESS_ID, MEDIA_ROLE,
};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::io::Errno;
use rustix::process::{pidfd_open, Pid, PidfdFlags};

use thaumic_core::capture::{AppAudio, AudioSource, CaptureError, CastableApp};

use super::streams::{sounding, without_deleted, Client, ProcessInfo, RunningCopy, Stream};
use super::{tell_apart, Captured};
use crate::pulse::{App, PulseSource, Server};

/// The apps that play or have paused, and those being cast.
pub(crate) struct RunningApps {
    /// Where the sound server is. The user's own if that is `None`.
    address: Option<String>,
    /// The connection, if there was ever one. It may have ended.
    server: Mutex<Option<Arc<Server>>>,
    /// The last list, by the ids it gave.
    listed: Mutex<HashMap<String, (RunningCopy, CastableApp)>>,
    captured: Captured<Pinned>,
}

impl RunningApps {
    /// Asks the server at `address`, or the user's own if that is `None`, once
    /// there is something to ask.
    pub(crate) fn new(address: Option<String>) -> Self {
        Self {
            address,
            server: Mutex::default(),
            listed: Mutex::default(),
            captured: Captured::default(),
        }
    }

    /// Asks the server, on a new connection if the last one has ended.
    fn ask<T>(
        &self,
        ask: impl FnOnce(&Server) -> Result<T, CaptureError>,
    ) -> Result<T, CaptureError> {
        let server = {
            let mut server = lock(&self.server);
            match &mut *server {
                Some(server) if !server.is_lost() => Arc::clone(server),
                // A connection that only answers: each list asks anew.
                none => {
                    let new =
                        Server::connect(self.address.as_deref(), InterestMaskSet::NULL, |_| ())?;
                    Arc::clone(none.insert(Arc::new(new)))
                }
            }
        };
        // Not under the lock: with a server that does not answer, each would wait
        // for all before it.
        ask(&server)
    }
}

impl AppAudio for RunningApps {
    fn list(&self) -> Result<Vec<CastableApp>, CaptureError> {
        let (streams, clients) = self.ask(|server| {
            let streams = server.sink_inputs(|stream| Stream {
                client: stream.client,
                is_event: stream.proplist.get_str(MEDIA_ROLE).as_deref() == Some("event"),
            })?;
            Ok((streams, server.clients(read_client)?))
        })?;
        let me = std::process::id();
        let mut apps = sounding(&streams, &clients, read_process, me);
        // One being cast stays while it has no stream, and keeps its name.
        for app in self.captured.all() {
            if app.is_among(&clients) {
                apps.insert(app.copy.clone(), app.shown.clone());
            }
        }

        let titled = apps.iter().map(|(copy, app)| {
            let title = Some(copy.title());
            (app.clone(), title)
        });
        let list = tell_apart(titled.collect());
        *lock(&self.listed) = apps
            .into_iter()
            .map(|(copy, app)| (copy.id(), (copy, app)))
            .collect();
        Ok(list)
    }

    fn open(&self, id: &str) -> Result<Arc<dyn AudioSource>, CaptureError> {
        let listed = lock(&self.listed).get(id).cloned();
        let (copy, shown) = listed.ok_or(CaptureError::AppGone)?;
        let app = Arc::new(Pinned::pin(copy, shown)?);
        // A process is held already. Of a connection only the server knows.
        if app.process.is_none() && !app.is_among(&self.ask(|server| server.clients(read_client))?)
        {
            return Err(CaptureError::AppGone);
        }
        self.captured.add(&app);
        Ok(Arc::new(PulseSource::new(self.address.clone(), app)))
    }
}

/// An app that is cast.
struct Pinned {
    copy: RunningCopy,
    /// How it was listed.
    shown: CastableApp,
    /// Its process, if it is one. This stays with it after its id is another's.
    process: Option<OwnedFd>,
}

impl Pinned {
    fn pin(copy: RunningCopy, shown: CastableApp) -> Result<Self, CaptureError> {
        let process = match copy {
            RunningCopy::Process { pid, started } => Some(open_process(pid, started)?),
            RunningCopy::Client { .. } => None,
        };
        Ok(Self {
            copy,
            shown,
            process,
        })
    }

    /// Whether it still runs, going by the connections there are.
    fn is_among(&self, clients: &[Client]) -> bool {
        match self.process {
            Some(_) => !self.has_exited(),
            None => clients.iter().any(|client| self.has(client)),
        }
    }

    fn has(&self, client: &Client) -> bool {
        RunningCopy::of(client, read_process, std::process::id()).as_ref() == Some(&self.copy)
    }
}

impl App for Pinned {
    fn plays(&self, client: &ClientInfo) -> bool {
        self.has(&read_client(client))
    }

    fn has_exited(&self) -> bool {
        self.process.as_ref().is_some_and(has_ended)
    }

    fn connection(&self) -> Option<u32> {
        match self.copy {
            RunningCopy::Process { .. } => None,
            RunningCopy::Client { index, .. } => Some(index),
        }
    }
}

/// Opens the process `pid` if it is still the one that was started at `started`.
fn open_process(pid: u32, started: u64) -> Result<OwnedFd, CaptureError> {
    let id = i32::try_from(pid).ok().and_then(Pid::from_raw);
    let process = pidfd_open(id.ok_or(CaptureError::AppGone)?, PidfdFlags::empty());
    let process = process.map_err(|e| match e {
        Errno::SRCH => CaptureError::AppGone,
        e => CaptureError::Platform(format!("Process {pid} cannot be watched: {e}")),
    })?;
    // Looked at after it was opened, so it is the opened one that is looked at.
    // One that has ended is still there until its parent has asked how.
    let is_the_same = read_process(pid).is_some_and(|now| now.started == started);
    if !is_the_same || has_ended(&process) {
        return Err(CaptureError::AppGone);
    }
    Ok(process)
}

/// One system call, which waits for nothing.
fn has_ended(process: &OwnedFd) -> bool {
    let mut ended = [PollFd::new(process, PollFlags::IN)];
    poll(&mut ended, Some(&Timespec::default())).is_ok_and(|ended| ended > 0)
}

/// What is known of the process `pid`.
pub(crate) fn read_process(pid: u32) -> Option<ProcessInfo> {
    // The name in it can be anything.
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    let exe = exe.as_ref().map(|path| path.to_string_lossy());
    let mut info = ProcessInfo::read(&String::from_utf8_lossy(&stat), exe.as_deref())?;
    if info.runs_another() {
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).ok();
        // A process that is ending has none.
        info.command = command
            .filter(|command| !command.is_empty())
            .map(|command| String::from_utf8_lossy(&command).into_owned());
    }
    Some(info)
}

fn read_client(client: &ClientInfo) -> Client {
    let said = |key| client.proplist.get_str(key);
    Client {
        index: client.index,
        pid: said(APPLICATION_PROCESS_ID).and_then(|pid| pid.parse().ok()),
        program: said(APPLICATION_PROCESS_BINARY).map(|name| without_deleted(&name).to_owned()),
        name: said(APPLICATION_NAME),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    fn pinned(pid: u32) -> Pinned {
        let started = read_process(pid).unwrap().started;
        let shown = CastableApp {
            id: String::new(),
            remember_key: String::new(),
            name: String::new(),
            window_title: None,
            icon: None,
            blocked: false,
        };
        Pinned::pin(RunningCopy::Process { pid, started }, shown).unwrap()
    }

    #[test]
    fn this_process_is_read() {
        let me = read_process(std::process::id()).unwrap();
        assert_eq!(me.parent, std::os::unix::process::parent_id());
        let exe = std::env::current_exe().unwrap();
        assert_eq!(me.path.as_deref(), exe.to_str());
    }

    #[test]
    fn a_process_is_seen_to_exit_before_anyone_waits_for_it() {
        let mut child = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
        let app = pinned(child.id());
        assert!(!app.has_exited());
        drop(child.stdin.take());
        let began = Instant::now();
        while !app.has_exited() {
            assert!(began.elapsed() < Duration::from_secs(10));
        }
        let RunningCopy::Process { pid, started } = app.copy else {
            unreachable!()
        };
        let gone = open_process(pid, started);
        assert!(matches!(gone, Err(CaptureError::AppGone)));
        child.wait().unwrap();
        assert!(app.has_exited());
        let gone = open_process(pid, started);
        assert!(matches!(gone, Err(CaptureError::AppGone)));
    }

    #[test]
    fn a_process_with_a_reused_id_is_not_opened() {
        let me = std::process::id();
        let started = read_process(me).unwrap().started;
        assert!(open_process(me, started).is_ok());
        let reused = open_process(me, started - 1);
        assert!(matches!(reused, Err(CaptureError::AppGone)));
    }
}
