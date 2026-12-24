//! The capture of one app: a recording of each stream it plays.
//!
//! Each recording hears one stream and leaves it as it is, so the app goes on
//! playing as before. The streams are mixed, and pauses filled with silence.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::introspect::{ClientInfo, SinkInputInfo};
use libpulse_binding::context::subscribe::{Facility, InterestMaskSet, Operation as Change};
use libpulse_binding::context::{Context, FlagSet, State as ContextState};
use libpulse_binding::def::{BufferAttr, INVALID_INDEX};
use libpulse_binding::error::Code;
use libpulse_binding::mainloop::standard::Mainloop;
use libpulse_binding::proplist::Proplist;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{FlagSet as StreamFlags, PeekResult, State as StreamState, Stream};
use libpulse_binding::time::MicroSeconds;
use tokio_util::sync::CancellationToken;

use thaumic_core::capture::{AudioSink, AudioSource, CaptureError, CaptureHandle};
use thaumic_core::stream::AudioFormat;

use super::link::{Failures, Link, Monitor, System};
use super::mix::Mixer;
use super::server::{failed, ANSWERS_WITHIN, CLIENT_NAME};
use crate::steady::{Steady, CHANNELS, SAMPLE_RATE};
use crate::thread;

/// The blocks a recording asks for. About PipeWire's usual cycle, so the
/// server does not have to work harder than it does without us.
const FRAGMENT: Duration = Duration::from_millis(20);

const BYTES_PER_SAMPLE: usize = size_of::<f32>();

/// The app of a cast.
pub(crate) trait App: Send + Sync {
    /// Whether the app plays the streams of this connection to the server. Asked
    /// again when a stream changes, and a no then ends its recording.
    ///
    /// The connection is all there is to ask about: what a stream says of itself
    /// can be anything.
    fn plays(&self, client: &ClientInfo) -> bool;

    /// Whether it has closed, so that nothing more will come of it. Asked many
    /// times a second.
    fn has_exited(&self) -> bool;

    /// The connection that the app is, if no more is known of it. It ends with
    /// that.
    fn connection(&self) -> Option<u32> {
        None
    }
}

/// Captures one app through the sound server. Single use, as each
/// [`AudioSource`] is.
pub(crate) struct PulseSource {
    server: Option<String>,
    app: Arc<dyn App>,
    started: AtomicBool,
}

impl PulseSource {
    /// A source that captures `app` at `server`, or at the user's own if that
    /// is `None`.
    pub(crate) fn new(server: Option<String>, app: Arc<dyn App>) -> Self {
        Self {
            server,
            app,
            started: AtomicBool::new(false),
        }
    }
}

impl AudioSource for PulseSource {
    fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError> {
        if self.started.swap(true, Ordering::SeqCst) {
            return Err(CaptureError::AlreadyStarted);
        }

        let (server, app) = (self.server.clone(), Arc::clone(&self.app));
        // Begins once the server answers, and ends by itself if it does not.
        let ((), handle) = thread::start("pulse-capture", move |cancel, began| {
            Cast::connect(server, app, sink)?.run(cancel, began)
        })?;
        Ok(handle)
    }

    fn name(&self) -> &str {
        "PulseAudio Stream Recording"
    }

    fn format(&self) -> AudioFormat {
        AudioFormat::new(SAMPLE_RATE, CHANNELS, 32)
    }
}

/// What the server told the cast, to be looked at after it has told it.
enum News {
    /// The name it gives itself.
    System(System),
    /// A stream came or changed: ask what it is now.
    Changed(u32),
    /// A stream of the app, as it is now.
    Plays {
        index: u32,
        sink: Option<u32>,
        corked: bool,
    },
    /// This stream is no more, or not the app's.
    Gone(u32),
    /// This connection is no more.
    Closed(u32),
}

type Inbox = Rc<RefCell<Vec<News>>>;

/// A stream of the app.
#[derive(Default)]
struct Played {
    recording: Option<Recording>,
    failures: Failures,
}

impl Played {
    /// Whether it is recorded, or that is being tried.
    fn is_recorded(&self) -> bool {
        self.recording.is_some()
    }
}

/// One cast, on its thread.
struct Cast {
    // In the order they are to go in: a connection before its loop.
    streams: HashMap<u32, Played>,
    watch: Context,
    mainloop: Mainloop,
    server: Option<String>,
    app: Arc<dyn App>,
    /// Known before any stream is.
    system: System,
    /// Until when the server is to say what it is, if it has not yet.
    answer_by: Option<Instant>,
    inbox: Inbox,
    mixer: Mixer,
    /// What leaves the mixer at one time. Kept for its memory only.
    mixed: Vec<f32>,
    /// When a block last came.
    heard: Instant,
    steady: Steady,
}

impl Cast {
    fn connect(
        server: Option<String>,
        app: Arc<dyn App>,
        sink: Arc<dyn AudioSink>,
    ) -> Result<Self, CaptureError> {
        let mainloop = Mainloop::new().ok_or_else(|| failed("no loop for it"))?;
        let watch = connect(&mainloop, server.as_deref())?;
        let now = Instant::now();
        Ok(Self {
            streams: HashMap::new(),
            watch,
            mainloop,
            server,
            app,
            system: System::Unknown,
            answer_by: Some(now + ANSWERS_WITHIN),
            inbox: Inbox::default(),
            mixer: Mixer::default(),
            mixed: Vec::new(),
            heard: now,
            steady: Steady::new(sink, now),
        })
    }

    /// Captures until `cancel`, or until it can no more.
    fn run(
        mut self,
        cancel: &CancellationToken,
        ready: std::sync::mpsc::Sender<()>,
    ) -> Result<(), CaptureError> {
        let mut ready = Some(ready);
        while !cancel.is_cancelled() {
            if self.app.has_exited() {
                return Err(CaptureError::ProcessExited);
            }
            self.wait()?;
            match self.watch.get_state() {
                ContextState::Ready => {
                    if let Some(ready) = ready.take() {
                        self.look_around();
                        let _ = ready.send(());
                    }
                }
                ContextState::Failed | ContextState::Terminated => {
                    return Err(failed(self.watch.errno()))
                }
                _ => continue,
            }
            self.read_news()?;
            self.listen();
            self.play();
        }
        Ok(())
    }

    /// Lets libpulse work until something happened, or for as long as a block
    /// lasts: silence is to go out as steadily as sound, and a cancel to be
    /// seen soon.
    fn wait(&mut self) -> Result<(), CaptureError> {
        let longest = MicroSeconds(FRAGMENT.as_micros() as u64);
        self.mainloop.prepare(Some(longest)).map_err(failed)?;
        self.mainloop.poll().map_err(failed)?;
        // Before libpulse can come to the same, see `ANSWERS_WITHIN`.
        if self.answer_by.is_some_and(|by| Instant::now() >= by) {
            return Err(failed("it does not answer"));
        }
        self.mainloop.dispatch().map_err(failed)?;
        // The later questions can take that. But they were answered as if the
        // stream had gone, and the cast would go on without it.
        if self.watch.errno() == Code::Timeout.into() {
            return Err(failed("it has stopped answering"));
        }
        Ok(())
    }

    /// Asks for the streams there are, and to be told of changes.
    fn look_around(&mut self) {
        let inbox = Rc::clone(&self.inbox);
        self.watch
            .set_subscribe_callback(Some(Box::new(move |facility, change, index| {
                let is_gone = change == Some(Change::Removed);
                inbox.borrow_mut().push(match facility {
                    Some(Facility::Client) if is_gone => News::Closed(index),
                    Some(Facility::Client) => return,
                    _ if is_gone => News::Gone(index),
                    _ => News::Changed(index),
                });
            })));
        let introspect = self.watch.introspect();
        let connection = self.app.connection();
        let mut interest = InterestMaskSet::SINK_INPUT;
        if connection.is_some() {
            interest |= InterestMaskSet::CLIENT;
        }
        self.watch.subscribe(interest, |_| ());

        // It may have gone before the server was asked to tell.
        if let Some(connection) = connection {
            let (app, inbox) = (Arc::clone(&self.app), Rc::clone(&self.inbox));
            introspect.get_client_info(connection, move |item| {
                let is_there = match item {
                    ListResult::Item(client) => app.plays(client),
                    ListResult::Error => false,
                    ListResult::End => return,
                };
                if !is_there {
                    inbox.borrow_mut().push(News::Closed(connection));
                }
            });
        }

        let inbox = Rc::clone(&self.inbox);
        introspect.get_server_info(move |server| {
            let system = System::of(server.server_name.as_deref());
            inbox.borrow_mut().push(News::System(system));
        });
        let mut note = self.note_taker();
        introspect.get_sink_input_info_list(move |item| {
            if let ListResult::Item(stream) = item {
                note(stream);
            }
        });
    }

    /// Asks whose a stream is, and notes it if it is the app's.
    fn note_taker(&self) -> impl FnMut(&SinkInputInfo) + 'static {
        let (app, inbox) = (Arc::clone(&self.app), Rc::clone(&self.inbox));
        let introspect = self.watch.introspect();
        move |stream| {
            let index = stream.index;
            // A module's, so no app's.
            let Some(client) = stream.client else {
                inbox.borrow_mut().push(News::Gone(index));
                return;
            };
            let sink = (stream.sink != INVALID_INDEX).then_some(stream.sink);
            let corked = stream.corked;
            let (app, inbox) = (Arc::clone(&app), Rc::clone(&inbox));
            introspect.get_client_info(client, move |item| {
                let is_the_apps = match item {
                    ListResult::Item(client) => app.plays(client),
                    ListResult::Error => false,
                    ListResult::End => return,
                };
                inbox.borrow_mut().push(if is_the_apps {
                    News::Plays {
                        index,
                        sink,
                        corked,
                    }
                } else {
                    News::Gone(index)
                });
            });
        }
    }

    /// Asks what a stream is now.
    fn look_at(&self, index: u32) {
        let mut note = self.note_taker();
        let inbox = Rc::clone(&self.inbox);
        self.watch
            .introspect()
            .get_sink_input_info(index, move |item| match item {
                ListResult::Item(stream) => note(stream),
                ListResult::Error => inbox.borrow_mut().push(News::Gone(index)),
                ListResult::End => {}
            });
    }

    fn read_news(&mut self) -> Result<(), CaptureError> {
        let news = self.inbox.take();
        for news in news {
            match news {
                News::System(system) => {
                    self.system = system;
                    self.answer_by = None;
                }
                News::Changed(index) => self.look_at(index),
                News::Plays {
                    index,
                    sink,
                    corked,
                } => {
                    if corked {
                        self.mixer.pause(index);
                    }
                    self.record(index, sink, corked)?;
                }
                News::Gone(index) => self.forget(index),
                News::Closed(connection) => {
                    if self.app.connection() == Some(connection) {
                        return Err(CaptureError::ProcessExited);
                    }
                }
            }
        }
        Ok(())
    }

    /// Records a stream that is not recorded where it plays now.
    fn record(&mut self, index: u32, sink: Option<u32>, corked: bool) -> Result<(), CaptureError> {
        let stream = self.streams.entry(index).or_default();
        // Without a sink it is between two, or not on its first one yet. The
        // server tells when that changes.
        let Some(sink) = sink else {
            return Ok(());
        };
        // When an app moves to another output, `pipewire-media-session` takes
        // our link away with the app's, and tells nobody. PulseAudio ends the
        // recording. Elsewhere it would go on, but nothing shows which it is.
        if let Some(recording) = &stream.recording {
            if recording.sink == sink && (recording.is_confirmed() || !corked) {
                return Ok(());
            }
            stream.recording = None;
            self.mixer.close(index);
        }
        // PipeWire links no recording to a paused stream, and libpulse gives up
        // on it after 30 s, which would count as a failure. The server tells
        // when the stream goes on.
        if corked {
            return Ok(());
        }
        if stream.failures.are_too_many() {
            // The rest of the app is still heard. When that ends, this is looked
            // at again.
            if self.streams.values().any(Played::is_recorded) {
                log::warn!("Stream {index} of the app cannot be recorded");
                return Ok(());
            }
            return Err(failed("it does not let the app be recorded"));
        }
        let server = self.server.as_deref();
        stream.recording = Some(Recording::start(&self.mainloop, server, index, sink)?);
        Ok(())
    }

    /// Forgets a stream that has gone.
    fn forget(&mut self, index: u32) {
        self.streams.remove(&index);
        self.mixer.close(index);
        if !self.streams.values().any(Played::is_recorded) {
            let given_up = |stream: &Played| stream.failures.are_too_many();
            let given_up = self.streams.iter().filter(|(_, stream)| given_up(stream));
            let news = given_up.map(|(&index, _)| News::Changed(index));
            self.inbox.borrow_mut().extend(news);
        }
    }

    /// Takes what the recordings have heard.
    fn listen(&mut self) {
        let now = Instant::now();
        for (&index, stream) in &mut self.streams {
            let Some(recording) = &mut stream.recording else {
                continue;
            };
            let step = recording.step(self.system, |block| {
                self.mixer.push(index, block, now);
                self.heard = now;
            });
            if let Err(why) = step {
                log::debug!("The recording of stream {index} ended: {why}");
                stream.failures.count(recording.is_confirmed());
                stream.recording = None;
                self.mixer.close(index);
                // Mostly the stream itself has ended. If not, it is recorded
                // anew when the server says so.
                self.inbox.borrow_mut().push(News::Changed(index));
            }
        }
    }

    /// Hands on what is mixed, and silence while nothing plays.
    fn play(&mut self) {
        let now = Instant::now();
        self.mixer.take(&mut self.mixed, now);
        // As of the last block: what a stream that ended had left is older than
        // now.
        self.steady.audio(&self.mixed, None, self.heard);
        if !self.mixer.is_running(now) {
            self.steady.idle(now);
        }
    }
}

impl Drop for Cast {
    fn drop(&mut self) {
        self.streams.clear();
        // Dropping it is not enough: a question that is still out holds on to it.
        self.watch.disconnect();
    }
}

/// An answer that has come, or not yet. `Some(None)` is that there is none.
type Awaited<T> = Rc<RefCell<Option<Option<T>>>>;

/// Gives `answer` what the server says of one thing, as `read` makes of it.
fn give<I, T>(answer: &Awaited<T>, item: ListResult<&I>, read: impl FnOnce(&I) -> T) {
    let given = match item {
        ListResult::Item(item) => Some(read(item)),
        ListResult::Error => None,
        ListResult::End => return,
    };
    *answer.borrow_mut() = Some(given);
}

/// How far a recording has come.
enum Stage {
    Connecting,
    /// Asked for the recording, and which source carries the sink that the
    /// stream plays on.
    Linking {
        monitor: Awaited<Monitor>,
        stream: Stream,
    },
    /// Asked what the recording hears.
    Checking {
        monitor: Awaited<Monitor>,
        stream: Stream,
        source: Awaited<u32>,
    },
    /// It hears the app's stream and nothing else. Not looked at again: when the
    /// session manager restarts, the link can go without a word, though it seldom
    /// does, and then the cast is silent until it is started anew.
    Confirmed {
        stream: Stream,
        block: Vec<f32>,
    },
    /// Only while it goes from one to the next, and after an error.
    Ended,
}

/// What keeps a recording from hearing something else than its stream.
///
/// Always both. Only the live tests that show why leave one out.
#[derive(Debug, Clone, Copy)]
pub(super) struct Guard {
    /// Tells the session manager not to look for another source. The older ones
    /// do not know this.
    pub(super) asks: bool,
    /// Uses nothing before the server has confirmed the link.
    pub(super) checks: bool,
}

/// A recording of one stream.
pub(super) struct Recording {
    // Before the context: a stream is to go first.
    stage: Stage,
    context: Context,
    /// The stream it records.
    of: u32,
    /// The sink that the stream played on when this began.
    sink: u32,
    pub(super) guard: Guard,
}

impl Recording {
    /// Begins to record the stream `of`, which plays on `sink`.
    pub(super) fn start(
        mainloop: &Mainloop,
        server: Option<&str>,
        of: u32,
        sink: u32,
    ) -> Result<Self, CaptureError> {
        Ok(Self {
            stage: Stage::Connecting,
            // A connection of its own: one answer that libpulse cannot read
            // ends the connection it came by.
            context: connect(mainloop, server)?,
            of,
            sink,
            guard: Guard {
                asks: true,
                checks: true,
            },
        })
    }

    fn is_confirmed(&self) -> bool {
        matches!(self.stage, Stage::Confirmed { .. })
    }

    /// Goes as far as the server's answers let it, and gives `heard` what a
    /// confirmed one has heard. Every sample before that is thrown away.
    pub(super) fn step(
        &mut self,
        system: System,
        heard: impl FnMut(&[f32]),
    ) -> Result<(), CaptureError> {
        match self.context.get_state() {
            ContextState::Ready => {}
            ContextState::Failed | ContextState::Terminated => {
                return Err(failed(self.context.errno()))
            }
            _ => return Ok(()),
        }

        if let Stage::Confirmed { stream, block } = &mut self.stage {
            return read(stream, block, heard);
        }
        self.stage = match std::mem::replace(&mut self.stage, Stage::Ended) {
            Stage::Connecting => Stage::Linking {
                monitor: self.ask_monitor(),
                stream: self.open()?,
            },
            Stage::Linking { monitor, stream } => match stream.get_state() {
                StreamState::Ready if self.guard.checks => Stage::Checking {
                    source: self.ask_source(&stream),
                    monitor,
                    stream,
                },
                StreamState::Ready => confirmed(stream),
                StreamState::Failed | StreamState::Terminated => {
                    return Err(failed(self.context.errno()))
                }
                _ => Stage::Linking { monitor, stream },
            },
            Stage::Checking {
                monitor,
                mut stream,
                source,
            } => {
                read(&mut stream, &mut Vec::new(), |_| ())?;
                if monitor.borrow().is_none() || source.borrow().is_none() {
                    self.stage = Stage::Checking {
                        monitor,
                        stream,
                        source,
                    };
                    return Ok(());
                }
                let monitor = monitor.take().flatten();
                let monitor = monitor.ok_or_else(|| failed("the app's output has gone"))?;
                let source = source.take().flatten();
                let source = source.ok_or_else(|| failed("it does not know the recording"))?;
                let link = Link {
                    device: stream.get_device_name().map(Into::into),
                    source: (source != INVALID_INDEX).then_some(source),
                };
                if !link.is_to_stream(system, &monitor) {
                    return Err(failed(format!(
                        "it linked the recording to {link:?} and not to {monitor:?}"
                    )));
                }
                confirmed(stream)
            }
            stage @ (Stage::Confirmed { .. } | Stage::Ended) => stage,
        };
        Ok(())
    }

    fn ask_monitor(&self) -> Awaited<Monitor> {
        let answer = Awaited::default();
        let given = Rc::clone(&answer);
        self.context
            .introspect()
            .get_sink_info_by_index(self.sink, move |item| {
                give(&given, item, |sink| Monitor {
                    index: sink.monitor_source,
                    name: sink.monitor_source_name.clone().unwrap_or_default().into(),
                });
            });
        answer
    }

    /// The source the server names, which can be none ([`INVALID_INDEX`]).
    fn ask_source(&self, stream: &Stream) -> Awaited<u32> {
        let answer = Awaited::default();
        let given = Rc::clone(&answer);
        let recording = stream.get_index().unwrap_or(INVALID_INDEX);
        self.context
            .introspect()
            .get_source_output_info(recording, move |item| {
                give(&given, item, |recording| recording.source);
            });
        answer
    }

    fn open(&mut self) -> Result<Stream, CaptureError> {
        // Stereo, whatever the output has: the servers mix the app's channels
        // down by their positions. An output whose channels have none, such as a
        // "Pro Audio" profile, is the exception. PipeWire 1 records only the first
        // two of the app's channels there, so the centre of a film is missing.
        let spec = Spec {
            format: Format::FLOAT32NE,
            rate: SAMPLE_RATE,
            channels: CHANNELS as u8,
        };
        let mut properties = Proplist::new().ok_or_else(|| failed("out of memory"))?;
        if self.guard.asks {
            // WirePlumber 0.5 falls back to the microphone without it.
            let _ = properties.set_str("node.dont-fallback", "true");
        }
        let mut stream =
            Stream::new_with_proplist(&mut self.context, "Cast", &spec, None, &mut properties)
                .ok_or_else(|| failed(self.context.errno()))?;
        stream.set_monitor_stream(self.of).map_err(failed)?;
        let block = FRAGMENT.as_millis() as usize * SAMPLE_RATE as usize / 1000
            * CHANNELS as usize
            * BYTES_PER_SAMPLE;
        let buffer = BufferAttr {
            maxlength: u32::MAX,
            fragsize: block as u32,
            ..Default::default()
        };
        // It must never go to another source by itself. And without the second
        // flag PulseAudio delivers as rarely as the app's own player lets it.
        let flags = StreamFlags::DONT_MOVE | StreamFlags::ADJUST_LATENCY;
        stream
            .connect_record(None, Some(&buffer), flags)
            .map_err(failed)?;
        Ok(stream)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stage = Stage::Ended;
        self.context.disconnect();
    }
}

fn confirmed(stream: Stream) -> Stage {
    Stage::Confirmed {
        stream,
        block: Vec::new(),
    }
}

/// Gives `heard` all that `stream` has, block by block. `block` is kept for
/// its memory only.
fn read(
    stream: &mut Stream,
    block: &mut Vec<f32>,
    mut heard: impl FnMut(&[f32]),
) -> Result<(), CaptureError> {
    if !stream.get_state().is_good() {
        return Err(failed("it ended the recording"));
    }
    loop {
        block.clear();
        match stream.peek().map_err(failed)? {
            PeekResult::Empty => return Ok(()),
            PeekResult::Data(bytes) => {
                let (samples, _) = bytes.as_chunks();
                block.extend(samples.iter().copied().map(f32::from_ne_bytes));
            }
            PeekResult::Hole(bytes) => block.resize(bytes / BYTES_PER_SAMPLE, 0.0),
        }
        heard(block);
        stream.discard().map_err(failed)?;
    }
}

fn connect(mainloop: &Mainloop, server: Option<&str>) -> Result<Context, CaptureError> {
    let mut context =
        Context::new(mainloop, CLIENT_NAME).ok_or_else(|| failed("libpulse is too old"))?;
    // Never starts a PulseAudio that the user keeps off.
    context
        .connect(server, FlagSet::NOAUTOSPAWN, None)
        .map_err(failed)?;
    Ok(context)
}
