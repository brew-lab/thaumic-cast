//! The outputs of Linux, as the sound server tells them.
//!
//! An output is a sink with the port it plays on, as speakers and headphones on
//! one sound card are: the server keeps a mute for each port.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::introspect::SinkInfo;
use libpulse_binding::context::subscribe::InterestMaskSet;
use libpulse_binding::context::Context;
use libpulse_binding::def::SinkState;
use libpulse_binding::operation::Operation;

use thaumic_core::capture::CaptureError;

use super::rules::{Copy, Created, Muter, Outputs, Record};
use super::{Ask, ComputerMute, FILE};
use crate::apps::read_process;
use crate::pulse::{failed, Answer, Event, Server, System};

/// How long after the server has gone it is looked for again. libpulse can wait
/// for one by itself, but not where its address is given, and without a session
/// bus it would wait for ever. A server is back about that soon, and to try costs
/// next to nothing.
const AGAIN_AFTER: Duration = Duration::from_secs(1);

/// How long after another program has connected we do so again.
///
/// While one connects, PipeWire tells the others nothing of a change of the
/// output in use, and never makes up for it: see `metadata_property` in its
/// `module-metadata`, in every version up to now. A connection that is made
/// afterwards is told right. It lasts until the session manager has answered,
/// which takes milliseconds, but longer while that is busy with a new output.
const JOINED_AFTER: Duration = Duration::from_secs(1);

/// How long a change of the mute may take to show. Shorter than
/// [`super::ANSWER_WITHIN`], so that whoever waits is told.
const SHOWN_WITHIN: Duration = Duration::from_millis(500);

/// How long an output has to have been awake before it is certain that no earlier
/// mute of it will come. With PipeWire one comes when the output first plays, or
/// when the session manager brings back what it had saved. Both were seen within
/// 0.2 s, and at a login all is slower. Too long only means that a mute by the
/// user in that time is undone, if we owed one.
const SETTLED_AFTER: Duration = Duration::from_secs(5);

/// How long after an unmute WirePlumber has surely saved it. It takes about a
/// second: stopped after 0.5 s it had not, and after 1.5 s it had.
const SAVED_AFTER: Duration = Duration::from_secs(2);

/// Between a sink's name and its port's. Neither has one.
const PORT: char = '\t';

/// Starts the mute's thread. Once the server at `address` answers, or the user's
/// own if that is `None`, it undoes what an earlier run left, and says so to
/// `answered`.
pub(crate) fn start(
    app_data_dir: &Path,
    address: Option<String>,
    answered: Sender<()>,
) -> Result<ComputerMute, CaptureError> {
    let path = app_data_dir.join(FILE);
    ComputerMute::start(move |look, shown| {
        let me = Copy {
            pid: std::process::id(),
            created: created(std::process::id()).unwrap_or(Created::At(0)),
        };
        let is_running = |copy: &Copy| created(copy.pid).as_ref() == Some(&copy.created);
        let outputs = LinuxOutputs::open(address, look);
        let muter = Muter::new(outputs, Record::new(path, me), is_running, shown);
        // Nobody may be waiting for it.
        let _ = answered.send(());
        Ok(muter)
    })
}

/// When the process `pid` was created. `None` for one that has ended, also
/// before its parent has asked how: only its program is gone then.
fn created(pid: u32) -> Option<Created> {
    let process = read_process(pid).filter(|process| process.path.is_some())?;
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let created = format!("{} {}", boot.trim(), process.started);
    Some(Created::After(created))
}

pub(super) struct LinuxOutputs {
    /// Where the sound server is. The user's own if that is `None`.
    address: Option<String>,
    /// The connection, if there was ever one. It may have ended.
    server: RefCell<Option<Server>>,
    /// What the server was when the output in use was last asked for.
    system: Cell<System>,
    /// Which run of the sound system that was. PipeWire's lasts when only the part
    /// that answers us is started again.
    run: Cell<u32>,
    /// The outputs that were looked at, by their names.
    known: RefCell<HashMap<String, Known>>,
    notices: Notices,
    /// Has something as soon as anything has changed.
    news: Receiver<()>,
}

/// What is known of the mute of an output.
struct Known {
    /// Which sink it was, as another can have its name later: the run of the
    /// sound system, and the sink's number in that.
    sink: (u32, u32),
    mute: Mute,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mute {
    /// One may still come: it was asked for, or an earlier sink of that name had
    /// one. Since when the sink is awake, if it is.
    MayCome(Option<Instant>),
    /// It is what it shows.
    Settled,
}

/// A sink as it is now.
struct Sink {
    index: u32,
    /// Its name with that of its port.
    output: String,
    is_muted: bool,
    is_suspended: bool,
}

impl Sink {
    fn read(info: &SinkInfo) -> Self {
        let name = info.name.as_deref().unwrap_or_default();
        let port = info
            .active_port
            .as_ref()
            .and_then(|port| port.name.as_deref());
        Self {
            index: info.index,
            output: port.map_or_else(|| name.to_owned(), |port| format!("{name}{PORT}{port}")),
            is_muted: info.mute,
            is_suspended: info.state == SinkState::Suspended,
        }
    }
}

/// The name of the sink of `output`.
fn sink_name(output: &str) -> &str {
    output.split_once(PORT).map_or(output, |(name, _)| name)
}

impl LinuxOutputs {
    /// Returns once a server has answered, however long that takes.
    fn open(address: Option<String>, look: Sender<Ask>) -> Self {
        let (tell, news) = sync_channel(1);
        let this = Self {
            address,
            server: RefCell::new(None),
            system: Cell::new(System::Unknown),
            run: Cell::new(0),
            known: RefCell::default(),
            notices: Notices {
                look,
                tell,
                again: Arc::new(AtomicBool::new(true)),
                joined: Arc::default(),
            },
            news,
        };
        while this.in_use().is_err() {
            // It cannot fail: the other end is in `notices`.
            let _ = this.news.recv();
        }
        this
    }

    /// Connects again if it is time to: there is no connection, or this one may
    /// have missed something, which one to PulseAudio does not.
    fn reconnect(&self) {
        if !self.notices.again.swap(false, Ordering::AcqRel) {
            return;
        }
        let is_there = |server: &Server| !server.is_lost();
        if self.system.get() == System::PulseAudio
            && self.server.borrow().as_ref().is_some_and(is_there)
        {
            return;
        }
        // Gone before the next one comes, or it would tell of that as of another
        // program's, and so on for ever.
        drop(self.server.take());
        let notices = self.notices.clone();
        // A port is the card's, and older versions of PipeWire tell only of that.
        let interest = InterestMaskSet::SINK
            | InterestMaskSet::SERVER
            | InterestMaskSet::CARD
            | InterestMaskSet::CLIENT;
        let server = Server::connect(self.address.as_deref(), interest, move |event| {
            notices.heard(event);
        });
        match server {
            Ok(server) => *self.server.borrow_mut() = Some(server),
            Err(e) => {
                log::debug!("[Mute] {e}");
                self.notices.heard(Event::Lost);
            }
        }
    }

    fn ask<T: Send + 'static, P: ?Sized>(
        &self,
        ask: impl FnOnce(&mut Context, Answer<T>) -> Operation<P>,
    ) -> Result<T, CaptureError> {
        match &*self.server.borrow() {
            Some(server) => server.ask(ask),
            None => Err(failed("there is none")),
        }
    }

    /// The sink of that name, if there is one.
    fn sink(&self, name: &str) -> Result<Option<Sink>, CaptureError> {
        self.ask(|context, answer| {
            let mut sink = None;
            context
                .introspect()
                .get_sink_info_by_name(name, move |item| match item {
                    ListResult::Item(info) => sink = Some(Sink::read(info)),
                    ListResult::End => answer.give(sink.take()),
                    // There is none of that name. A server that has gone or does
                    // not answer does not come here, see `Server::ask`.
                    ListResult::Error => answer.give(None),
                })
        })
    }

    /// The sink of `output`, which has to be on that port now.
    fn present(&self, output: &str) -> Result<Sink, CaptureError> {
        self.sink(sink_name(output))?
            .filter(|sink| sink.output == output)
            .ok_or_else(|| failed("the output is not there"))
    }

    /// The same, and keeps [`Self::known`] right.
    fn look_at(&self, output: &str) -> Result<Sink, CaptureError> {
        let sink = self.present(output)?;
        let id = (self.run.get(), sink.index);
        let mut known = self.known.borrow_mut();
        let mute = known
            .get(output)
            .filter(|known| known.sink == id)
            .map_or(Mute::MayCome(None), |known| known.mute);
        // PulseAudio does all at once, and has what it saved before it shows a sink.
        let is_certain = sink.is_muted || self.system.get() == System::PulseAudio;
        let mute = match mute {
            _ if is_certain => Mute::Settled,
            Mute::MayCome(None) if !sink.is_suspended => {
                let now = Instant::now();
                self.notices.after(SETTLED_AFTER, || ());
                Mute::MayCome(Some(now))
            }
            Mute::MayCome(Some(awake)) if awake.elapsed() >= SETTLED_AFTER => Mute::Settled,
            mute => mute,
        };
        known.insert(output.to_owned(), Known { sink: id, mute });
        Ok(sink)
    }
}

impl Outputs for LinuxOutputs {
    /// Every look begins with this, so this is where a lost server is replaced.
    fn in_use(&self) -> Result<Option<String>, CaptureError> {
        self.reconnect();
        let (system, run, name) = self.ask(|context, answer| {
            context.introspect().get_server_info(move |info| {
                let name = info.default_sink_name.as_deref().map(str::to_owned);
                let system = System::of(info.server_name.as_deref());
                answer.give((system, info.cookie, name));
            })
        })?;
        self.system.set(system);
        self.run.set(run);
        let sink = name.map(|name| self.sink(&name)).transpose()?.flatten();
        Ok(sink.map(|sink| sink.output))
    }

    fn is_muted(&self, output: &str) -> Result<bool, CaptureError> {
        Ok(self.look_at(output)?.is_muted)
    }

    fn may_come(&self, output: &str) -> bool {
        let known = self.known.borrow();
        known
            .get(output)
            .is_some_and(|known| known.mute != Mute::Settled)
    }

    /// PulseAudio saves as it stops.
    fn saves_within(&self) -> Duration {
        if self.system.get() == System::PulseAudio {
            Duration::ZERO
        } else {
            SAVED_AFTER
        }
    }

    fn appearance(&self, output: &str) -> Result<(u32, u32), CaptureError> {
        // This also learns which run of the sound system it is.
        self.in_use()?;
        Ok((self.run.get(), self.present(output)?.index))
    }

    /// PipeWire says that this is done before it is. For a sound card another
    /// program does it, and version 1.4 mutes an output that has not played yet
    /// only when it does. So it is waited for until it shows.
    fn set_muted(&self, output: &str, muted: bool) -> Result<(), CaptureError> {
        self.look_at(output)?;
        if muted {
            // Whatever the answer is, or if there is none.
            if let Some(known) = self.known.borrow_mut().get_mut(output) {
                known.mute = Mute::MayCome(None);
            }
        }
        let gone = |_| CaptureError::DeviceDisconnected;
        let is_accepted = self
            .ask(|context, answer| {
                context.introspect().set_sink_mute_by_name(
                    sink_name(output),
                    muted,
                    Some(Box::new(move |done| answer.give(done))),
                )
            })
            .map_err(gone)?;
        if !is_accepted {
            return Err(failed("it refused"));
        }
        let asked = Instant::now();
        loop {
            // On another port by now, that one may be muted instead.
            let sink = self.look_at(output).map_err(gone)?;
            if sink.is_muted == muted {
                return Ok(());
            }
            let left = SHOWN_WITHIN.saturating_sub(asked.elapsed());
            if self.news.recv_timeout(left).is_err() {
                // Nothing sounds there until it is muted.
                let is_kept = muted && sink.is_suspended;
                return is_kept
                    .then_some(())
                    .ok_or(CaptureError::DeviceDisconnected);
            }
        }
    }

    /// Only PulseAudio: with PipeWire the session manager gives a port the mute it
    /// last had, or none.
    fn carries(&self, from: &str, to: &str) -> bool {
        self.system.get() == System::PulseAudio && from != to && sink_name(from) == sink_name(to)
    }

    /// Every output's changes are told of all the while. A change of the port is
    /// one, and so is the return of an output that we owe.
    fn watch(&mut self, _output: Option<&str>) {}
}

/// The programs that have connected since we did.
#[derive(Default, PartialEq, Eq)]
enum Joined {
    #[default]
    None,
    /// We connect again soon.
    Some,
    /// So we do, and once more after that, for those that came meanwhile.
    More,
}

/// Passes on what the server tells. Only posts, from any thread.
#[derive(Clone)]
struct Notices {
    look: Sender<Ask>,
    tell: SyncSender<()>,
    /// Whether it is time to connect.
    again: Arc<AtomicBool>,
    joined: Arc<Mutex<Joined>>,
}

impl Notices {
    fn heard(&self, event: Event) {
        match event {
            Event::Ready | Event::Changed => self.post(),
            Event::Joined => self.joined(),
            Event::Lost => {
                let again = Arc::clone(&self.again);
                self.after(AGAIN_AFTER, move || again.store(true, Ordering::Release));
            }
        }
    }

    /// However many come, we connect again once in [`JOINED_AFTER`].
    fn joined(&self) {
        {
            let mut joined = self.lock_joined();
            if *joined != Joined::None {
                *joined = Joined::More;
                return;
            }
            *joined = Joined::Some;
        }
        let this = self.clone();
        self.after(JOINED_AFTER, move || {
            this.again.store(true, Ordering::Release);
            let before = std::mem::take(&mut *this.lock_joined());
            if before == Joined::More {
                this.joined();
            }
        });
    }

    fn lock_joined(&self) -> MutexGuard<'_, Joined> {
        self.joined.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has the outputs looked at in a while, once `first` is done.
    fn after(&self, time: Duration, first: impl Fn() + Clone + Send + 'static) {
        let (this, then) = (self.clone(), first.clone());
        let later = std::thread::Builder::new().spawn(move || {
            std::thread::sleep(time);
            then();
            this.post();
        });
        if later.is_err() {
            // Then whatever is asked for next looks.
            first();
        }
    }

    fn post(&self) {
        let _ = self.look.send(Ask::Look);
        // Full if there is news already.
        let _ = self.tell.try_send(());
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    #[test]
    fn a_copy_of_the_app_is_known_until_it_ends() {
        let me = created(std::process::id());
        assert!(me.is_some());
        assert_eq!(created(std::process::id()), me);
        let mut other = Command::new("cat").stdin(Stdio::piped()).spawn().unwrap();
        assert!(created(other.id()).is_some());
        // It has ended, and nobody has asked how.
        other.kill().unwrap();
        let began = Instant::now();
        while created(other.id()).is_some() {
            assert!(began.elapsed() < Duration::from_secs(10));
        }
        assert!(read_process(other.id()).is_some());
        other.wait().unwrap();
    }
}
