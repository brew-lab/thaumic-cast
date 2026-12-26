//! Tries on a real sound server what the rules cannot show. No sound card, no
//! speaker and no microphone is involved.
//!
//! `live/linux.sh` starts a server of its own and names it in
//! `THAUMIC_TEST_PULSE_SERVER`. Without that name nothing here connects to
//! anything, and the tests fail, so none can reach the sound of a desktop:
//!
//! ```text
//! live/linux.sh wireplumber /tmp/new-folder \
//!     cargo test -p thaumic-capture --lib -- --ignored --test-threads=1 ::live::
//! ```
//!
//! Each player is a process of its own that plays a square wave, whose samples
//! all have one level. So every single sample tells who played it.

use std::cell::Cell;
use std::io::{BufRead, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::channelmap::{Map, MapDef};
use libpulse_binding::context::introspect::ClientInfo;
use libpulse_binding::context::subscribe::InterestMaskSet;
use libpulse_binding::context::{Context, FlagSet, State as ContextState};
use libpulse_binding::mainloop::standard::Mainloop;
use libpulse_binding::proplist::properties::APPLICATION_PROCESS_ID;
use libpulse_binding::proplist::Proplist;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{FlagSet as StreamFlags, SeekMode, State as StreamState, Stream};
use libpulse_binding::time::MicroSeconds;
use tokio::sync::mpsc::error::TryRecvError;

use thaumic_core::capture::{AudioSink, AudioSource, BufferFlags, CaptureError, CaptureHandle};

use super::capture::{App, Guard, PulseSource, Recording};
use super::link::System;
use super::server::{Event, Server};

const SERVER: &str = "THAUMIC_TEST_PULSE_SERVER";
/// Set where the session manager is known to fall back to the microphone.
const FALLS_BACK: &str = "THAUMIC_TEST_FALLS_BACK";
/// The file that takes the orders for the server, see `live/linux.sh`.
const ORDERS: &str = "THAUMIC_TEST_SERVER_ORDERS";
/// What a process of ours is to play on. Only players have it.
pub(crate) const PLAYER: &str = "THAUMIC_TEST_PLAYER";
/// What a player's streams say of themselves, as "key=value" with ";" between.
pub(crate) const CLAIMS: &str = "THAUMIC_TEST_CLAIMS";

pub(crate) const OUTPUT: &str = "thaumic-output";
const OTHER_OUTPUT: &str = "thaumic-other-output";
/// Its monitor is the default source, and so stands in for the microphone.
const ROOM: &str = "thaumic-room";

/// The levels of the app that is cast, of another app, and of the microphone.
/// Far apart, so that no two of them add up to a third.
pub(crate) const CHOSEN: f32 = 0.1;
pub(crate) const OTHER: f32 = 0.4;
const MICROPHONE: f32 = 0.8;

pub(crate) const MS: Duration = Duration::from_millis(1);

/// The private server's name.
pub(crate) fn server_name() -> String {
    std::env::var(SERVER)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| panic!("{SERVER} names no server. Run this through live/linux.sh."))
}

/// Has `live/linux.sh` do something with the server.
pub(crate) fn order(what: &str) {
    let orders = std::env::var(ORDERS).expect("live/linux.sh names the file");
    std::fs::write(orders, format!("{what}\n")).unwrap();
}

/// The server stands still while there is this.
pub(crate) struct Held(());

impl Held {
    pub(crate) fn now() -> Self {
        order("hold");
        // It is told by a file, so it does not say when it is done.
        std::thread::sleep(200 * MS);
        Self(())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        order("go on");
    }
}

/// Asks until there is an answer. The limit only ends a test that has failed.
pub(crate) fn eventually<T>(what: &str, mut ask: impl FnMut() -> Option<T>) -> T {
    let began = Instant::now();
    loop {
        if let Some(answer) = ask() {
            return answer;
        }
        assert!(began.elapsed() < Duration::from_secs(10), "never: {what}");
        std::thread::sleep(5 * MS);
    }
}

// ─── The players ────────────────────────────────────────────────────────────

/// Has this very program run as a player.
pub(crate) const AS_PLAYER: [&str; 4] = [
    "--exact",
    "pulse::live::a_player",
    "--ignored",
    "--nocapture",
];

/// A process that plays, and is killed when it is dropped.
pub(crate) struct Player(Child);

impl Player {
    /// Starts this very program again, see [`AS_PLAYER`].
    pub(crate) fn start(level: f32, output: &str) -> Self {
        Self::start_with(&level.to_string(), output)
    }

    /// The same, with any order for the first.
    fn start_with(order: &str, output: &str) -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(AS_PLAYER)
            .env(PLAYER, output)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut player = Self(child);
        player.tell(order);
        player
    }

    /// As [`Self::start`], but waits until it plays.
    ///
    /// Just after the server starts, WirePlumber 0.4 refuses streams until it has an
    /// output ready, and nothing tells when that is. A refused stream stays refused,
    /// so the player is started again.
    pub(crate) fn playing(server: &Server, level: f32, output: &str) -> Self {
        let mut player = Self::start(level, output);
        eventually("the player plays", || {
            if player.0.try_wait().unwrap().is_some() {
                player = Self::start(level, output);
            }
            player.stream(server)
        });
        player
    }

    /// Its stream, if that plays on an output.
    fn stream(&self, server: &Server) -> Option<u32> {
        let pid = self.pid();
        let streams = server.sink_inputs(move |stream| {
            (process_of(&stream.proplist) == Some(pid) && stream.sink != u32::MAX)
                .then_some(stream.index)
        });
        streams.unwrap().into_iter().flatten().next()
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    fn play(&mut self, level: f32) {
        self.tell(&level.to_string());
    }

    fn tell(&mut self, what: &str) {
        let stdin = self.0.stdin.as_mut().unwrap();
        writeln!(stdin, "{what}").unwrap();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The channel map of an output for headphones.
pub(crate) const STEREO_MAP: &str = "front-left,front-right";

/// The channels of a stream, as how loud each is.
const STEREO: &[f32] = &[1.0, 1.0];
/// 5.1 in PulseAudio's own order, with speech only: all of it in the centre.
const FILM: &[f32] = &[0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// Not a test, but the program of a [`Player`]. Each line it reads is a level
/// to play in one more stream, with "film " before it for a [`FILM`], or "pause",
/// "resume" or "stop" for all of them. "launch <level> <program>" starts another
/// player that is its child. It ends with its input, and that with it, and when the
/// server refuses a stream.
#[test]
#[ignore = "a player for the live tests"]
fn a_player() {
    let Ok(output) = std::env::var(PLAYER) else {
        return;
    };
    let (orders_tx, orders) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = orders_tx.send(line);
        }
        std::process::exit(0);
    });

    let mut mainloop = Mainloop::new().unwrap();
    let mut context = Context::new(&mainloop, "Player").unwrap();
    let server = server_name();
    context
        .connect(Some(&server), FlagSet::NOAUTOSPAWN, None)
        .unwrap();
    let mut streams: Vec<(Stream, &[f32], f32, usize)> = Vec::new();
    let mut launched = Vec::new();
    loop {
        mainloop.prepare(Some(MicroSeconds(5_000))).unwrap();
        mainloop.poll().unwrap();
        mainloop.dispatch().unwrap();
        match context.get_state() {
            ContextState::Ready => {}
            ContextState::Failed | ContextState::Terminated => {
                eprintln!("The player lost its server: {}", context.errno());
                return;
            }
            _ => continue,
        }
        if streams
            .iter()
            .any(|(stream, ..)| stream.get_state() == StreamState::Failed)
        {
            eprintln!("The server refused the player: {}", context.errno());
            return;
        }
        // The binding panics when a stream is paused that is not there yet.
        let are_ready = streams
            .iter()
            .all(|(stream, ..)| stream.get_state() == StreamState::Ready);
        let order = are_ready.then(|| orders.try_recv().ok()).flatten();
        match order.as_deref() {
            None => {}
            Some(order @ ("pause" | "resume")) => {
                for (stream, ..) in &mut streams {
                    stream.set_corked_state(order == "pause", None);
                }
            }
            Some("stop") => streams.clear(),
            Some(order) if order.starts_with("launch ") => {
                let (level, program) = order["launch ".len()..].split_once(' ').unwrap();
                let mut command = Command::new(program);
                let mut child = command
                    .args(AS_PLAYER)
                    .stdin(Stdio::piped())
                    .spawn()
                    .unwrap();
                writeln!(child.stdin.as_mut().unwrap(), "{level}").unwrap();
                launched.push(child);
            }
            Some(order) => {
                let (channels, level) = match order.strip_prefix("film ") {
                    Some(level) => (FILM, level),
                    None => (STEREO, order),
                };
                let stream = open_player(&mut context, &output, channels.len() as u8);
                streams.push((stream, channels, level.parse().unwrap(), 0));
            }
        }
        for (stream, channels, level, played) in &mut streams {
            if stream.get_state() != StreamState::Ready {
                continue;
            }
            let frames = stream.writable_size().unwrap_or(0) / (4 * channels.len());
            let wave: Vec<u8> = (*played..*played + frames)
                // 1 kHz.
                .map(|frame| if frame % 48 < 24 { *level } else { -*level })
                .flat_map(|sample| channels.iter().map(move |loud| sample * loud))
                .flat_map(f32::to_ne_bytes)
                .collect();
            if !wave.is_empty() {
                stream.write_copy(&wave, 0, SeekMode::Relative).unwrap();
            }
            *played += frames;
        }
    }
}

fn open_player(context: &mut Context, output: &str, channels: u8) -> Stream {
    let spec = Spec {
        format: Format::FLOAT32NE,
        rate: 48_000,
        channels,
    };
    let mut map = Map::default();
    map.init_auto(channels, MapDef::WAVEEx).unwrap();
    let mut properties = Proplist::new().unwrap();
    let claims = std::env::var(CLAIMS).unwrap_or_default();
    for (key, value) in claims.split(';').filter_map(|claim| claim.split_once('=')) {
        properties.set_str(key, value).unwrap();
    }
    let mut stream =
        Stream::new_with_proplist(context, "Square", &spec, Some(&map), &mut properties).unwrap();
    stream
        .connect_playback(Some(output), None, StreamFlags::NOFLAGS, None, None)
        .unwrap();
    stream
}

// ─── The stage ──────────────────────────────────────────────────────────────

/// The private server, with an output on which another app plays, and a
/// microphone that hears its own sound.
pub(crate) struct Stage {
    pub(crate) server: Server,
    name: String,
    system: System,
    modules: [u32; 2],
    _others: [Player; 2],
}

impl Stage {
    pub(crate) fn set() -> Self {
        let _ = env_logger::builder().is_test(true).try_init();
        let name = server_name();
        let (events_tx, events) = std::sync::mpsc::channel();
        let server = Server::connect(Some(&name), InterestMaskSet::NULL, move |event| {
            let _ = events_tx.send(event);
        })
        .unwrap();
        assert_eq!(events.recv(), Ok(Event::Ready));

        let system = server.ask(|context, answer| {
            context
                .introspect()
                .get_server_info(move |info| answer.give(System::of(info.server_name.as_deref())))
        });
        let modules = [OUTPUT, ROOM].map(|output| load_output(&server, output, STEREO_MAP));
        // PipeWire takes no default before the session manager has started.
        eventually("the microphone is the default source", || {
            let microphone = format!("{ROOM}.monitor");
            server
                .ask(|context, answer| {
                    context.set_default_source(&microphone, move |done| answer.give(done))
                })
                .unwrap()
                .then_some(())
        });
        let others = [(OTHER, OUTPUT), (MICROPHONE, ROOM)]
            .map(|(level, output)| Player::playing(&server, level, output));
        Self {
            server,
            name,
            system: system.unwrap(),
            modules,
            _others: others,
        }
    }

    /// The stream of `player`, once it plays on an output.
    fn stream_of(&self, player: &Player) -> u32 {
        eventually("the player plays", || player.stream(&self.server))
    }

    /// The output that a stream plays on, while there is one.
    fn sink_of(&self, stream: u32) -> Option<u32> {
        let streams = self.server.sink_inputs(|input| (input.index, input.sink));
        let mut streams = streams.unwrap().into_iter();
        streams.find_map(|(index, sink)| (index == stream).then_some(sink))
    }

    fn move_to_other_output(&self, stream: u32) {
        let moved = self.server.ask(|context, answer| {
            context.introspect().move_sink_input_by_name(
                stream,
                OTHER_OUTPUT,
                Some(Box::new(move |done| answer.give(done))),
            )
        });
        assert!(moved.unwrap());
    }

    /// How many recordings the server has. Only casts record here.
    fn recordings(&self) -> usize {
        let count = Cell::new(0);
        let recordings = self.server.ask(|context, answer| {
            context
                .introspect()
                .get_source_output_info_list(move |item| match item {
                    ListResult::Item(_) => count.set(count.get() + 1),
                    ListResult::End | ListResult::Error => answer.give(count.get()),
                })
        });
        recordings.unwrap()
    }

    /// Casts the players that are in `cast`.
    pub(crate) fn cast(&self, cast: &Arc<Cast>) -> Ear {
        let source = PulseSource::new(Some(self.name.clone()), Arc::clone(cast) as _);
        Ear::on(&source)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        for &module in &self.modules {
            unload(&self.server, module);
        }
    }
}

pub(crate) fn load_output(server: &Server, name: &str, map: &str) -> u32 {
    let channels = map.split(',').count();
    let arguments = format!(
        "sink_name={name} format=float32le rate=48000 channels={channels} channel_map={map}"
    );
    let module = server
        .ask(|context, answer| {
            let mut introspect = context.introspect();
            introspect.load_module("module-null-sink", &arguments, move |module| {
                answer.give(module)
            })
        })
        .unwrap();
    assert_ne!(module, u32::MAX, "{name}");
    module
}

pub(crate) fn unload(server: &Server, module: u32) {
    let _ = server.ask(|context, answer| {
        context
            .introspect()
            .unload_module(module, move |done| answer.give(done))
    });
}

fn process_of(properties: &Proplist) -> Option<u32> {
    let id = properties.get_str(APPLICATION_PROCESS_ID)?;
    id.parse().ok()
}

/// The app that is cast: the players it has, by their process ids.
#[derive(Default)]
pub(crate) struct Cast {
    players: Mutex<Vec<u32>>,
    /// Those that die in the moment that they are found.
    doomed: Mutex<Vec<Player>>,
    has_exited: AtomicBool,
}

impl Cast {
    pub(crate) fn of(player: &Player) -> Arc<Self> {
        let cast = Arc::new(Self::default());
        cast.add(player);
        cast
    }

    fn add(&self, player: &Player) {
        self.players.lock().unwrap().push(player.pid());
    }
}

impl App for Cast {
    fn plays(&self, client: &ClientInfo) -> bool {
        let process = process_of(&client.proplist);
        // Dropped, and so killed, before the recording is asked for.
        self.doomed
            .lock()
            .unwrap()
            .retain(|player| process != Some(player.pid()));
        process.is_some_and(|pid| self.players.lock().unwrap().contains(&pid))
    }

    fn has_exited(&self) -> bool {
        self.has_exited.load(Ordering::Relaxed)
    }
}

// ─── What was heard ─────────────────────────────────────────────────────────

/// Keeps every sample.
#[derive(Default)]
struct Heard(Mutex<Vec<f32>>);

impl AudioSink for Heard {
    fn push_audio(&self, data: &[f32], frames: u32, channels: u16, flags: BufferFlags) {
        assert_eq!((data.len(), frames, channels), (960, 480, 2));
        assert_eq!(flags.lost_frames, 0);
        self.0.lock().unwrap().extend(data);
    }
}

/// A running capture.
pub(crate) struct Ear {
    heard: Arc<Heard>,
    began: Instant,
    errors: tokio::sync::mpsc::Receiver<CaptureError>,
    handle: Option<CaptureHandle>,
}

impl Ear {
    /// Starts the capture of `source`.
    pub(crate) fn on(source: &dyn AudioSource) -> Self {
        let heard = Arc::new(Heard::default());
        let began = Instant::now();
        let mut handle = source.start(Arc::clone(&heard) as _).unwrap();
        Self {
            heard,
            began,
            errors: handle.errors.take().unwrap(),
            handle: Some(handle),
        }
    }

    fn samples(&self) -> MutexGuard<'_, Vec<f32>> {
        self.heard.0.lock().unwrap()
    }

    /// Forgets what it heard.
    pub(crate) fn forget(&mut self) {
        self.samples().clear();
        self.began = Instant::now();
    }

    /// How long `level` sounded.
    pub(crate) fn time_of(&self, level: f32) -> Duration {
        let samples = self.samples();
        let count = samples.iter().filter(|s| is_level(**s, level)).count();
        Duration::from_micros(count as u64 * 1_000_000 / 96_000)
    }

    pub(crate) fn wait_for(&self, level: f32, time: Duration) {
        eventually(&format!("{level} sounds for {time:?}"), || {
            (self.time_of(level) >= time).then_some(())
        });
    }

    /// Waits until two waves have sounded together. Where they agree they add up,
    /// and elsewhere they take away. How much is which is chance: one that starts
    /// half a wave after the other never adds up.
    pub(crate) fn wait_for_both(&self, one: f32, other: f32, time: Duration) {
        eventually(&format!("{one} and {other} sound for {time:?}"), || {
            let both = self.time_of(one + other) + self.time_of(one - other);
            (both >= time).then_some(())
        });
    }

    /// Fails for a single sample of the other app or of the microphone. Both are
    /// louder than `loudest`, the loudest that the app itself plays. A quieter
    /// one is the app's: where its sound stops, it is faded out.
    pub(crate) fn assert_only_up_to(&self, loudest: f32) {
        let samples = self.samples();
        if let Some(at) = samples.iter().position(|s| s.abs() > loudest + 1e-3) {
            let around = &samples[at.saturating_sub(4)..(at + 8).min(samples.len())];
            panic!("{} at {at} of {}: {around:?}", samples[at], samples.len());
        }
    }

    /// Fails unless it was given as much sound and silence as time has passed.
    /// `starts` is how many streams began meanwhile.
    fn assert_steady(&self, starts: u32) {
        let given = Duration::from_micros(self.samples().len() as u64 * 1_000_000 / 96_000);
        let passed = self.began.elapsed();
        // A block that is under way, the 100 ms that a stream is waited for,
        // and as much again for a busy computer.
        let slack = 250 * MS;
        // PipeWire 0.3.48 stops for a moment after the first block of a stream:
        // 43 ms were lost at each start on one computer, and 54 ms on GitHub's.
        // That is too short to tell from a block that is late. Core plays silence
        // for it once it has used up what it holds. And PulseAudio 15 begins
        // with some 3 ms more than has passed.
        let (more, less) = (starts * 5 * MS, starts * 60 * MS);
        println!("given {given:?} in {passed:?}");
        assert!(
            given < passed + slack + more && passed < given + slack + less,
            "{given:?} in {passed:?}"
        );
    }

    /// Fails unless each half of the wave in the last `time` is whole, so that no
    /// frame was lost, doubled or changed.
    pub(crate) fn assert_whole(&self, time: Duration) {
        let samples = self.samples();
        let frames = time.as_millis() as usize * 48;
        let left: Vec<bool> = samples[samples.len() - 2 * frames..]
            .chunks(2)
            .map(|frame| frame[0] > 0.0)
            .collect();
        let halves: Vec<usize> = left.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
        let broken = halves[1..halves.len() - 1].iter().filter(|&&n| n != 24);
        assert_eq!(broken.count(), 0, "of {}: {halves:?}", halves.len());
    }

    /// Waits for the end that the cast comes to by itself.
    pub(crate) fn wait_for_end(&mut self) -> Option<CaptureError> {
        eventually("the cast ends", || match self.errors.try_recv() {
            Ok(error) => Some(Some(error)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        })
    }

    pub(crate) fn end(&mut self) -> Result<(), CaptureError> {
        self.handle.take().unwrap().stop_and_wait();
        self.errors.try_recv().map_or(Ok(()), Err)
    }
}

/// Exact but for the rounding of a server that works with 16 bits.
fn is_level(sample: f32, level: f32) -> bool {
    (sample.abs() - level).abs() < 1e-3
}

// ─── The tests ──────────────────────────────────────────────────────────────

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn only_the_chosen_app_is_heard() {
    let stage = Stage::set();
    let chosen = Player::start(CHOSEN, OUTPUT);
    stage.stream_of(&chosen);

    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 5000 * MS);
    ear.assert_whole(4000 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(1);
    ear.end().unwrap();
}

/// A whole cast. It passes without the [`Guard`] too, as a cast lets go of a
/// recording as soon as the server says that its stream has gone, mostly before
/// it is linked. What the guard does for the rest, the next tests show.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_microphone_is_never_heard_when_players_are_killed() {
    let stage = Stage::set();
    let cast = Arc::new(Cast::default());
    let mut ear = stage.cast(&cast);
    // Any numbers that are spread well do. The servers bring the chance.
    let mut random = 1u32;
    for number in 0..400 {
        let player = Player::start(CHOSEN, OUTPUT);
        cast.add(&player);
        // Every other one dies between the finding and the link, and the rest at
        // any moment while they start, are found and linked, and a little after.
        let mut player = Some(player);
        if number % 2 == 0 {
            cast.doomed.lock().unwrap().extend(player.take());
        }
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        std::thread::sleep(MS * ((random >> 16) % 300));
    }
    // A recording that went elsewhere has time to be heard.
    std::thread::sleep(500 * MS);

    // Some of them were heard, or this shows nothing.
    let heard = ear.time_of(CHOSEN);
    println!("{heard:?} of the players");
    assert!(heard > 500 * MS, "{heard:?}");
    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(400);
    ear.end().unwrap();
}

/// What a recording of a stream that has just gone hears in half a second, with
/// another guard than casts have if there is one in `guard`.
fn heard_of_a_gone_stream(stage: &Stage, guard: Option<Guard>) -> Vec<f32> {
    let player = Player::start(CHOSEN, OUTPUT);
    let stream = stage.stream_of(&player);
    let sink = stage.sink_of(stream).unwrap();
    drop(player);
    eventually("the stream goes", || {
        stage.sink_of(stream).is_none().then_some(())
    });

    let mut mainloop = Mainloop::new().unwrap();
    let mut recording = Recording::start(&mainloop, Some(&stage.name), stream, sink).unwrap();
    match guard {
        Some(guard) => recording.guard = guard,
        // Of a cast's own guard the check alone would hide that this is missing.
        None => assert!(recording.guard.asks),
    }
    let mut heard = Vec::new();
    let began = Instant::now();
    while began.elapsed() < 500 * MS {
        mainloop.prepare(Some(MicroSeconds(5_000))).unwrap();
        mainloop.poll().unwrap();
        mainloop.dispatch().unwrap();
        let step = recording.step(stage.system, |block| heard.extend_from_slice(block));
        if let Err(why) = step {
            println!("{:?}: {why}", recording.guard);
            break;
        }
    }
    heard
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_recording_of_a_gone_stream_hears_nothing() {
    let stage = Stage::set();
    // As in a cast. And the check has to do alone too: older session managers
    // do not listen.
    let check_alone = Guard {
        asks: false,
        checks: true,
    };
    for guard in [None, Some(check_alone)] {
        for _ in 0..10 {
            let heard = heard_of_a_gone_stream(&stage, guard);
            assert!(heard.is_empty(), "{guard:?}: {:?}", &heard[..8]);
        }
    }
}

/// Shows that the test above can fail, where the session manager falls back.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_recording_of_a_gone_stream_hears_the_microphone_without_the_guard() {
    if std::env::var_os(FALLS_BACK).is_none() {
        println!("{FALLS_BACK} is not set: this one is not known to fall back");
        return;
    }
    let stage = Stage::set();
    let guard = Guard {
        asks: false,
        checks: false,
    };
    let heard = heard_of_a_gone_stream(&stage, Some(guard));
    let of_the_microphone = heard.iter().filter(|s| is_level(**s, MICROPHONE)).count();
    println!("{of_the_microphone} of {} samples", heard.len());
    assert!(of_the_microphone > 0, "the guard was not needed");
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn each_of_many_short_players_is_heard() {
    let stage = Stage::set();
    let cast = Arc::new(Cast::default());
    let mut ear = stage.cast(&cast);
    // PulseAudio hands a recording nothing before the output has played what
    // was mixed for it already. The other app lets it mix up to 2 s ahead.
    let first = Player::start(CHOSEN, OUTPUT);
    cast.add(&first);
    ear.wait_for(CHOSEN, 100 * MS);
    drop(first);
    ear.forget();

    let levels: Vec<f32> = (1..=30).map(|n| n as f32 / 100.0).collect();
    for &level in &levels {
        let player = Player::start(level, OUTPUT);
        cast.add(&player);
        stage.stream_of(&player);
        std::thread::sleep(600 * MS);
    }
    std::thread::sleep(200 * MS);

    let heard: Vec<_> = levels.iter().map(|&level| ear.time_of(level)).collect();
    println!("{heard:?}");
    assert!(heard.iter().all(|&heard| heard > 100 * MS));
    ear.assert_only_up_to(0.3);
    ear.assert_steady(31);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_pause_is_silence_and_the_sound_comes_back() {
    let stage = Stage::set();
    let mut chosen = Player::start(CHOSEN, OUTPUT);
    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 300 * MS);

    chosen.tell("pause");
    // What was under way.
    std::thread::sleep(500 * MS);
    ear.forget();
    std::thread::sleep(1000 * MS);
    ear.assert_only_up_to(0.0);
    ear.assert_steady(1);

    chosen.tell("resume");
    ear.wait_for(CHOSEN, 500 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(1);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_player_that_is_paused_when_the_cast_begins_is_heard_later() {
    let stage = Stage::set();
    let mut chosen = Player::start(CHOSEN, OUTPUT);
    stage.stream_of(&chosen);
    chosen.tell("pause");
    std::thread::sleep(500 * MS);

    let mut ear = stage.cast(&Cast::of(&chosen));
    std::thread::sleep(1000 * MS);
    ear.assert_only_up_to(0.0);
    // PipeWire would not finish it, and after 90 s of that the cast would end.
    assert_eq!(stage.recordings(), 0, "it records a paused stream");
    chosen.tell("resume");
    ear.wait_for(CHOSEN, 500 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(1);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_player_is_followed_to_another_output() {
    let stage = Stage::set();
    let other = load_output(&stage.server, OTHER_OUTPUT, STEREO_MAP);
    let chosen = Player::start(CHOSEN, OUTPUT);
    let stream = stage.stream_of(&chosen);
    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 300 * MS);

    stage.move_to_other_output(stream);
    std::thread::sleep(500 * MS);
    let before = ear.time_of(CHOSEN);
    ear.wait_for(CHOSEN, before + 500 * MS);

    // The output goes, as a headset does, and the server moves the player.
    unload(&stage.server, other);
    std::thread::sleep(500 * MS);
    let before = ear.time_of(CHOSEN);
    ear.wait_for(CHOSEN, before + 500 * MS);

    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(3);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_player_that_is_moved_while_it_is_paused_is_heard_later() {
    let stage = Stage::set();
    let other = load_output(&stage.server, OTHER_OUTPUT, STEREO_MAP);
    let mut chosen = Player::start(CHOSEN, OUTPUT);
    let stream = stage.stream_of(&chosen);
    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 300 * MS);

    chosen.tell("pause");
    std::thread::sleep(500 * MS);
    stage.move_to_other_output(stream);
    std::thread::sleep(500 * MS);
    ear.forget();
    chosen.tell("resume");
    ear.wait_for(CHOSEN, 500 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(1);
    ear.end().unwrap();
    unload(&stage.server, other);
}

/// What says no is the app rule, for a stream that goes on playing.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_stream_that_is_no_longer_the_apps_is_let_go() {
    let stage = Stage::set();
    let mut chosen = Player::start(CHOSEN, OUTPUT);
    let cast = Cast::of(&chosen);
    let mut ear = stage.cast(&cast);
    ear.wait_for(CHOSEN, 300 * MS);

    cast.players.lock().unwrap().clear();
    // The rule is asked again when the stream changes.
    chosen.tell("pause");
    std::thread::sleep(300 * MS);
    chosen.tell("resume");
    std::thread::sleep(500 * MS);
    ear.forget();
    std::thread::sleep(1000 * MS);
    ear.assert_only_up_to(0.0);
    ear.assert_steady(1);
    ear.end().unwrap();
}

/// In films that is the speech.
#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn the_centre_of_a_film_is_heard_on_a_surround_output() {
    let stage = Stage::set();
    // In the order of ALSA's 5.1 outputs.
    let map = "front-left,front-right,rear-left,rear-right,front-center,lfe";
    let surround = load_output(&stage.server, OTHER_OUTPUT, map);
    let film = Player::start_with("film 0.3", OTHER_OUTPUT);
    stage.stream_of(&film);
    let mut ear = stage.cast(&Cast::of(&film));

    // Each server mixes it down to a level of its own, from 0.09 to 0.21.
    eventually("the centre is heard on both sides", || {
        let samples = ear.samples();
        let loud = samples
            .chunks(2)
            .filter(|frame| frame.iter().all(|s| s.abs() > 0.05));
        (loud.count() > 48_000).then_some(())
    });
    ear.assert_only_up_to(0.3);
    ear.end().unwrap();
    unload(&stage.server, surround);
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn two_streams_of_the_app_are_mixed() {
    let second = 0.03;
    let stage = Stage::set();
    let mut chosen = Player::start(CHOSEN, OUTPUT);
    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 300 * MS);
    chosen.play(second);

    ear.wait_for_both(CHOSEN, second, 200 * MS);
    std::thread::sleep(300 * MS);
    ear.assert_only_up_to(CHOSEN + second);
    ear.assert_steady(2);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_muted_output_is_heard_as_before() {
    let stage = Stage::set();
    let chosen = Player::start(CHOSEN, OUTPUT);
    let mut ear = stage.cast(&Cast::of(&chosen));
    ear.wait_for(CHOSEN, 300 * MS);

    let muted = stage.server.ask(|context, answer| {
        context.introspect().set_sink_mute_by_name(
            OUTPUT,
            true,
            Some(Box::new(move |done| answer.give(done))),
        )
    });
    assert!(muted.unwrap());
    std::thread::sleep(500 * MS);
    ear.forget();
    ear.wait_for(CHOSEN, 1000 * MS);
    ear.assert_only_up_to(CHOSEN);
    ear.assert_steady(1);
    ear.end().unwrap();
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_cast_ends_with_its_app() {
    let stage = Stage::set();
    let chosen = Player::start(CHOSEN, OUTPUT);
    let cast = Cast::of(&chosen);
    let mut ear = stage.cast(&cast);
    ear.wait_for(CHOSEN, 100 * MS);
    cast.has_exited.store(true, Ordering::Relaxed);
    let ended = ear.wait_for_end();
    assert!(
        matches!(ended, Some(CaptureError::ProcessExited)),
        "{ended:?}"
    );
}

#[test]
#[ignore = "needs a sound server of its own: live/linux.sh"]
fn a_cast_without_a_server_is_refused_at_once() {
    // Beside the private one, where nothing listens.
    let name = format!("{}-not-there", server_name());
    let source = PulseSource::new(Some(name), Arc::new(Cast::default()));
    let started = source.start(Arc::new(Heard::default()));
    assert!(matches!(started, Err(CaptureError::Platform(_))));
}
