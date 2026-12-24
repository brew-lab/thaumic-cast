//! One connection to the sound server that answers questions.
//!
//! For what is asked now and then, such as the list of apps and the mute. A
//! cast has connections of its own.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::introspect::{ClientInfo, SinkInputInfo};
use libpulse_binding::context::subscribe::{Facility, InterestMaskSet, Operation as Change};
use libpulse_binding::context::{Context, FlagSet, State};
use libpulse_binding::mainloop::threaded::Mainloop;
use libpulse_binding::operation::Operation;

use thaumic_core::capture::CaptureError;

/// Our name in the volume mixers of the desktops.
pub(crate) const CLIENT_NAME: &str = "Thaumic Cast";

/// How long the server may take to answer. A working one takes milliseconds, and
/// somebody waits for it.
///
/// It has to be well under the 30 s after which libpulse gives up a question,
/// though not the connection. The binding cannot take that: its
/// `get_server_info` then panics where nothing may, and the app would abort. So
/// a connection with a question that old is ended, which drops the question.
pub(super) const ANSWERS_WITHIN: Duration = Duration::from_secs(5);

/// What a [`Server`] tells without being asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// The server answered, and can be asked now.
    Ready,
    /// Something of a kind that was asked for has come, changed or gone.
    Changed,
    /// Another program has connected.
    Joined,
    /// The connection has ended. This one stays that way.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    Waiting,
    Ready,
    Lost,
}

/// Where a question waits for the thread that hears the server.
struct Desk {
    standing: Mutex<Standing>,
    news: Condvar,
}

impl Desk {
    fn is(&self, standing: Standing) -> bool {
        *locked(&self.standing) == standing
    }

    /// Waits for news until `take` finds what it wants. `None` if it has not by
    /// `end`.
    fn wait<T>(&self, end: Instant, mut take: impl FnMut(Standing) -> Option<T>) -> Option<T> {
        let mut standing = locked(&self.standing);
        loop {
            if let Some(found) = take(*standing) {
                return Some(found);
            }
            let left = end.checked_duration_since(Instant::now())?;
            (standing, _) = self
                .news
                .wait_timeout(standing, left)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn tell(&self, change: impl FnOnce(&mut Standing)) {
        change(&mut locked(&self.standing));
        self.news.notify_all();
    }
}

/// Takes the answer to one question.
pub(crate) struct Answer<T> {
    desk: Arc<Desk>,
    slot: Arc<Mutex<Option<T>>>,
}

impl<T> Answer<T> {
    pub(crate) fn give(&self, answer: T) {
        *locked(&self.slot) = Some(answer);
        // Told under the lock that the question looks under, or it could miss it.
        self.desk.tell(|_| ());
    }
}

/// A connection to the sound server, on a thread of libpulse's own.
///
/// Its methods block until the server answers, and end the connection if it does
/// not within [`ANSWERS_WITHIN`]. Never ask from the closure that takes the
/// events, which mostly runs on that thread, nor drop it there.
pub(crate) struct Server {
    context: Arc<Mutex<Context>>,
    mainloop: Mutex<Loop>,
    desk: Arc<Desk>,
    on_event: Arc<Mutex<dyn FnMut(Event) + Send>>,
}

struct Loop(Mainloop);

// SAFETY: libpulse's own rule for this type is that any thread may use it that
// holds its lock, or is the last to use it. The binding is not `Send` because
// of the `Rc` within, of which there is this one: a `Context` keeps none.
unsafe impl Send for Loop {}

/// The loop's lock, without which nothing of the connection may be touched.
struct Held<'a>(MutexGuard<'a, Loop>);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0 .0.unlock();
    }
}

impl Server {
    /// Connects to `server`, or to the user's own if that is `None`. Returns at
    /// once. `on_event` is told when it answers, or that it is not there, and of
    /// the changes in `interest`, on another thread.
    ///
    /// # Errors
    ///
    /// When it is already clear that there is none. Nothing is told then.
    pub(crate) fn connect(
        server: Option<&str>,
        interest: InterestMaskSet,
        on_event: impl FnMut(Event) + Send + 'static,
    ) -> Result<Self, CaptureError> {
        let mainloop = Mainloop::new().ok_or_else(|| failed("no thread for it"))?;
        let context =
            Context::new(&mainloop, CLIENT_NAME).ok_or_else(|| failed("libpulse is too old"))?;
        let this = Self {
            context: Arc::new(Mutex::new(context)),
            mainloop: Mutex::new(Loop(mainloop)),
            desk: Arc::new(Desk {
                standing: Mutex::new(Standing::Waiting),
                news: Condvar::new(),
            }),
            on_event: Arc::new(Mutex::new(on_event)),
        };

        // Nothing runs yet, so nothing needs the loop's lock.
        this.watch(interest);
        locked(&this.context)
            // Never starts a PulseAudio that the user keeps off. `NOFAIL` would
            // wait for one that is still to come, but without a session bus for
            // ever and in silence.
            .connect(server, FlagSet::NOAUTOSPAWN, None)
            .map_err(failed)?;
        locked(&this.mainloop).0.start().map_err(failed)?;
        Ok(this)
    }

    fn watch(&self, interest: InterestMaskSet) {
        let mut context = locked(&self.context);

        let changed = Arc::clone(&self.on_event);
        context.set_subscribe_callback(Some(Box::new(move |kind, change, _| {
            let is_program = kind == Some(Facility::Client) && change == Some(Change::New);
            locked(&changed)(if is_program {
                Event::Joined
            } else {
                Event::Changed
            });
        })));

        let weak = Arc::downgrade(&self.context);
        let desk = Arc::clone(&self.desk);
        let on_event = Arc::clone(&self.on_event);
        context.set_state_callback(Some(Box::new(move || {
            // libpulse calls this from inside `connect` and `disconnect` too,
            // where the context is in use. Neither has news then.
            let Some(context) = weak.upgrade() else {
                return;
            };
            let Ok(mut context) = context.try_lock() else {
                return;
            };
            let (standing, event) = match context.get_state() {
                State::Ready => {
                    context.subscribe(interest, |_| ());
                    (Standing::Ready, Event::Ready)
                }
                State::Failed | State::Terminated => {
                    // Said once, and not each time that it is looked for.
                    if desk.is(Standing::Ready) {
                        log::warn!("The sound server has gone: {}", context.errno());
                    }
                    (Standing::Lost, Event::Lost)
                }
                _ => return,
            };
            drop(context);
            desk.tell(|now| *now = standing);
            locked(&on_event)(event);
        })));
    }

    fn hold(&self) -> Held<'_> {
        let mut mainloop = locked(&self.mainloop);
        mainloop.0.lock();
        Held(mainloop)
    }

    /// Asks one question and waits for its answer. `ask` puts it to the
    /// server, and has the answer given when it comes.
    ///
    /// # Errors
    ///
    /// When there is no server, or it goes before it answers, or does not answer.
    pub(crate) fn ask<T: Send + 'static, P: ?Sized>(
        &self,
        ask: impl FnOnce(&mut Context, Answer<T>) -> Operation<P>,
    ) -> Result<T, CaptureError> {
        let end = Instant::now() + ANSWERS_WITHIN;
        self.desk
            .wait(end, |standing| {
                (standing != Standing::Waiting).then_some(())
            })
            .ok_or_else(|| self.give_up())?;
        let slot = Arc::new(Mutex::new(None));
        let answer = Answer {
            desk: Arc::clone(&self.desk),
            slot: Arc::clone(&slot),
        };
        {
            let _held = self.hold();
            let mut context = locked(&self.context);
            // The binding panics when it is asked without a connection.
            if context.get_state() != State::Ready {
                return Err(failed("it is not there"));
            }
            ask(&mut context, answer);
        }

        let answer = self.desk.wait(end, |standing| {
            let answer = locked(&slot).take().map(Ok);
            let gone = || Err(failed("it went before it answered"));
            answer.or_else(|| (standing == Standing::Lost).then(gone))
        });
        answer.unwrap_or_else(|| Err(self.give_up()))
    }

    /// Ends the connection to a server that does not answer. No question that is
    /// still out is answered after this, and it is lost as if the server had gone.
    fn give_up(&self) -> CaptureError {
        {
            let _held = self.hold();
            let mut context = locked(&self.context);
            // Another question may have ended it already, or the server itself.
            if !self.desk.is(Standing::Lost) {
                if self.desk.is(Standing::Ready) {
                    log::warn!("The sound server has stopped answering");
                }
                context.disconnect();
                drop(context);
                self.desk.tell(|now| *now = Standing::Lost);
                locked(&self.on_event)(Event::Lost);
            }
        }
        failed("it does not answer")
    }

    /// Whether the connection has ended, which this one never undoes.
    pub(crate) fn is_lost(&self) -> bool {
        self.desk.is(Standing::Lost)
    }

    /// Every stream that plays or is paused, as `read` makes of it.
    ///
    /// # Errors
    ///
    /// When there is no server, or it does not answer.
    pub(crate) fn sink_inputs<T: Send + 'static>(
        &self,
        mut read: impl FnMut(&SinkInputInfo) -> T + Send + 'static,
    ) -> Result<Vec<T>, CaptureError> {
        self.ask(|context, answer| {
            let mut inputs = Vec::new();
            context
                .introspect()
                .get_sink_input_info_list(move |item| match item {
                    ListResult::Item(input) => inputs.push(read(input)),
                    ListResult::End => answer.give(Some(std::mem::take(&mut inputs))),
                    ListResult::Error => answer.give(None),
                })
        })?
        .ok_or_else(|| failed("it did not list what plays"))
    }

    /// Every connection to the server, as `read` makes of it.
    ///
    /// # Errors
    ///
    /// When there is no server, or it does not answer.
    pub(crate) fn clients<T: Send + 'static>(
        &self,
        mut read: impl FnMut(&ClientInfo) -> T + Send + 'static,
    ) -> Result<Vec<T>, CaptureError> {
        self.ask(|context, answer| {
            let mut clients = Vec::new();
            context
                .introspect()
                .get_client_info_list(move |item| match item {
                    ListResult::Item(client) => clients.push(read(client)),
                    ListResult::End => answer.give(Some(std::mem::take(&mut clients))),
                    ListResult::Error => answer.give(None),
                })
        })?
        .ok_or_else(|| failed("it did not list its clients"))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        {
            let _held = self.hold();
            let mut context = locked(&self.context);
            context.set_state_callback(None);
            context.set_subscribe_callback(None);
            context.disconnect();
        }
        // Its thread has ended after this, so the rest needs no lock.
        locked(&self.mainloop).0.stop();
    }
}

/// An error of the sound server.
pub(crate) fn failed(why: impl std::fmt::Display) -> CaptureError {
    CaptureError::Platform(format!("The sound server failed: {why}"))
}

fn locked<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
