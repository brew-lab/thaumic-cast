//! Thaumic Cast's core, embedded in the Android app.
//!
//! The Kotlin side is `com.thaumiccast.android.core.NativeCore`. Every entry
//! point runs inside [`EnvUnowned::with_env`], which catches a Rust panic and,
//! with [`ThrowRuntimeExAndDefault`], turns it into a
//! `java.lang.RuntimeException`. That needs `panic = "unwind"`, so the library
//! is built with the workspace's `android` or `android-dev` profile, never
//! `release`.
//!
//! Core runs as the headless server does (see `apps/server/src/main.rs`), on
//! a fresh tokio runtime per start, with one difference: [`AppState`] carries
//! the per-launch access token the app generated, which locks `/ws` and the
//! stream routes to the app itself (see `AppState::access_token`).

use std::path::Path;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JString};
use jni::strings::JNIString;
use jni::sys::jint;
use jni::{jni_mangle, jni_str, EnvUnowned};
use parking_lot::{Mutex, RwLock};
use thaumic_core::{
    add_manual_speaker, bootstrap_services_with_network, start_server, AppInfo, AppState, AppType,
    ArtworkConfig, BootstrappedServices, Config, ErrorCode, LocalIpDetector, ManualSpeakerConfig,
    NetworkContext, ServerError,
};
use tokio::task::JoinHandle;

static INIT: Once = Once::new();
/// The running core, if any.
static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

/// How long [`start`] waits for the server to bind before giving up.
const BIND_TIMEOUT: Duration = Duration::from_secs(3);

/// How long [`Engine::stop`] gives the runtime's tasks to finish.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// Installs the logger (logcat tag `thaumic`, Android only) and a panic hook,
/// once per process.
///
/// The hook sees every panic, on JNI threads and on core's own worker threads
/// alike, and is what carries the message to logcat: the JNI error policy only
/// keeps a panic's text when it is a string literal.
pub fn init() {
    INIT.call_once(|| {
        #[cfg(target_os = "android")]
        android_logger::init_once(
            android_logger::Config::default()
                .with_tag("thaumic")
                .with_max_level(log::LevelFilter::Info),
        );
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            log::error!(
                "Rust panic on thread '{}': {info}",
                thread.name().unwrap_or("<unnamed>")
            );
            previous(info);
        }));
    });
}

/// One running core: its runtime, its services and its HTTP server task.
struct Engine {
    rt: tokio::runtime::Runtime,
    services: BootstrappedServices,
    /// What the stream routes read once per speaker connection.
    config: Arc<RwLock<Config>>,
    server: JoinHandle<Result<(), ServerError>>,
}

impl Engine {
    /// Waits for the server to bind and returns its port, or the reason it
    /// could not.
    fn wait_for_port(&mut self) -> anyhow::Result<u16> {
        let deadline = Instant::now() + BIND_TIMEOUT;
        loop {
            let port = self.services.network.get_port();
            if port != 0 {
                return Ok(port);
            }
            if self.server.is_finished() {
                return match self.rt.block_on(&mut self.server) {
                    Ok(Ok(())) => bail!("the HTTP server stopped before it bound a port"),
                    Ok(Err(e)) => Err(e).context("the HTTP server did not start"),
                    Err(e) => Err(e).context("the HTTP server task failed"),
                };
            }
            if Instant::now() >= deadline {
                bail!("the HTTP server did not bind a port within {BIND_TIMEOUT:?}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Ends every cast, stops the services and the server, and shuts the
    /// runtimes down. Blocks: never call it on the Android main thread.
    fn stop(self) {
        let Engine {
            rt,
            services,
            server,
            ..
        } = self;
        rt.block_on(async {
            services.clear_all_streams().await;
            services.shutdown().await;
        });
        server.abort();
        // The last Arc to the streaming runtime: dropping it joins that
        // runtime's thread, which ends the server's connection tasks.
        drop(services);
        rt.shutdown_timeout(SHUTDOWN_TIMEOUT);
        log::info!("[Android] Core stopped");
    }
}

/// Starts core with the per-launch `token`, keeping manual speakers in
/// `data_dir`, and returns the port it serves on (49400-49410). Stops a
/// running core first, so a repeat start is a restart.
///
/// # Errors
///
/// Fails if the token is empty, this machine's address cannot be found, the
/// services cannot start, or no port in the range is free.
pub fn start(token: &str, data_dir: &Path) -> anyhow::Result<u16> {
    if token.is_empty() {
        bail!("the access token is empty");
    }
    let mut slot = ENGINE.lock();
    if let Some(running) = slot.take() {
        running.stop();
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("thaumic-core")
        .enable_all()
        .build()
        .context("could not build the tokio runtime")?;
    let (services, config, server) = {
        let _entered = rt.enter();
        // The default preferred port is 0: start_server takes the first free
        // port in 49400-49410.
        let config = Config::default();
        let network = NetworkContext::auto_detect(0, LocalIpDetector::arc())
            .context("could not work out this phone's address")?;
        log::info!("[Android] Local IP {}", network.get_local_ip());
        let services = bootstrap_services_with_network(&config, network, rt.handle().clone())
            .context("the services did not start")?;
        services.discovery_service.set_app_data_dir(data_dir);
        services.start_background_tasks();
        let config = Arc::new(RwLock::new(config));
        let mut state = AppState::new(
            &services,
            Arc::clone(&config),
            ArtworkConfig::default(),
            // Deliberately `Server`: the phone's core is a headless companion that only this
            // app's token can drive, and it never advertises over mDNS. The type reaches only
            // `/health`, the token-gated handshake ack (where it picks the extension's update
            // prompt) and the "listening" log line. An `Android` variant would be a protocol
            // change that buys nothing until something other than this app talks to the phone.
            AppInfo::new(env!("CARGO_PKG_VERSION"), AppType::Server),
        );
        state.access_token = Some(token.into());
        let server = services.streaming_runtime.spawn(start_server(state));
        (services, config, server)
    };

    let mut engine = Engine {
        rt,
        services,
        config,
        server,
    };
    match engine.wait_for_port() {
        Ok(port) => {
            *slot = Some(engine);
            Ok(port)
        }
        Err(e) => {
            engine.stop();
            Err(e)
        }
    }
}

/// Stops core if it is running: ends every cast, then the server. Blocks
/// for up to a few seconds; never call it on the Android main thread.
pub fn stop() {
    if let Some(engine) = ENGINE.lock().take() {
        engine.stop();
    }
}

/// Has a running core check this phone's address and read the groups now,
/// rather than at its next refresh.
pub fn refresh() {
    if let Some(engine) = ENGINE.lock().as_ref() {
        engine.services.discovery_service.trigger_refresh();
    }
}

/// Sets a running core's speaker head start. Each speaker takes it from its
/// next connection, and core holds it to its own maximum.
pub fn set_head_start(ms: u64) {
    if let Some(engine) = ENGINE.lock().as_ref() {
        engine.config.write().pcm_connect_burst_ms = ms;
        log::info!("[Android] Speaker head start {ms} ms");
    }
}

/// Keeps the speaker at the address `typed` in `data_dir`, once a Sonos speaker
/// answers there, and has core read the rooms again. Blocks until the speaker
/// answers or the request times out.
///
/// # Errors
///
/// Core's code for what is wrong (`thaumic_core::AddSpeakerError`), or `core_not_running`.
pub fn add_speaker(typed: &str, data_dir: &Path) -> Result<(), &'static str> {
    // Cloned out of the lock, so a start or stop never waits for the speaker.
    let (runtime, client) = {
        let engine = ENGINE.lock();
        let engine = engine.as_ref().ok_or("core_not_running")?;
        (
            engine.rt.handle().clone(),
            engine.services.http_client().clone(),
        )
    };
    runtime
        .block_on(add_manual_speaker(&client, data_dir, typed))
        .map_err(|e| {
            log::info!("[Android] Speaker not added: {e}");
            e.code()
        })?;
    refresh();
    Ok(())
}

/// Takes the speaker at `ip` off those kept in `data_dir`, and has a running
/// core read the rooms again.
///
/// # Errors
///
/// Fails if the list cannot be written.
pub fn remove_speaker(ip: &str, data_dir: &Path) -> std::io::Result<()> {
    ManualSpeakerConfig::remove_ip_atomic(data_dir, ip)?;
    refresh();
    Ok(())
}

/// `NativeCore.nativeStart(token, dataDir)`: starts core and returns its port.
/// A failure throws `IllegalStateException` with the error chain; a panic
/// throws `RuntimeException`.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeStart<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    token: JString<'l>,
    data_dir: JString<'l>,
) -> jint {
    env.with_env(|env| -> jni::errors::Result<jint> {
        init();
        let data_dir = data_dir.try_to_string(env)?;
        let token = token.try_to_string(env)?;
        match start(&token, Path::new(&data_dir)) {
            Ok(port) => Ok(jint::from(port)),
            Err(e) => {
                log::error!("[Android] Core did not start: {e:#}");
                env.throw_new(
                    jni_str!("java/lang/IllegalStateException"),
                    JNIString::from(format!("{e:#}")),
                )?;
                Ok(-1)
            }
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `NativeCore.nativeStop()`: stops core. Idempotent.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeStop<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>) {
    env.with_env(|_| -> jni::errors::Result<()> {
        stop();
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `NativeCore.nativeRefresh()`: see [`refresh`]. Does nothing without a core.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeRefresh<'l>(mut env: EnvUnowned<'l>, _class: JClass<'l>) {
    env.with_env(|_| -> jni::errors::Result<()> {
        refresh();
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `NativeCore.nativeSetHeadStart(ms)`: see [`set_head_start`]. Does nothing
/// without a core.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeSetHeadStart<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    ms: jint,
) {
    env.with_env(|_| -> jni::errors::Result<()> {
        set_head_start(u64::try_from(ms).unwrap_or(0));
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `NativeCore.nativeAddSpeaker(typed, dataDir)`: see [`add_speaker`]. A
/// failure throws `IllegalArgumentException` with the code as its message.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeAddSpeaker<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    typed: JString<'l>,
    data_dir: JString<'l>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let typed = typed.try_to_string(env)?;
        let data_dir = data_dir.try_to_string(env)?;
        if let Err(code) = add_speaker(&typed, Path::new(&data_dir)) {
            env.throw_new(
                jni_str!("java/lang/IllegalArgumentException"),
                JNIString::from(code),
            )?;
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `NativeCore.nativeRemoveSpeaker(ip, dataDir)`: see [`remove_speaker`]. A
/// failure throws `IllegalStateException`.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeRemoveSpeaker<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    ip: JString<'l>,
    data_dir: JString<'l>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let ip = ip.try_to_string(env)?;
        let data_dir = data_dir.try_to_string(env)?;
        if let Err(e) = remove_speaker(&ip, Path::new(&data_dir)) {
            env.throw_new(
                jni_str!("java/lang/IllegalStateException"),
                JNIString::from(e.to_string()),
            )?;
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `NativeCore.nativeSpeakers(dataDir)`: the addresses kept, one to a line.
#[jni_mangle("com.thaumiccast.android.core.NativeCore")]
pub extern "system" fn nativeSpeakers<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    data_dir: JString<'l>,
) -> JString<'l> {
    env.with_env(|env| -> jni::errors::Result<JString<'l>> {
        let data_dir = data_dir.try_to_string(env)?;
        let kept = ManualSpeakerConfig::load(Path::new(&data_dir)).speaker_ips;
        env.new_string(kept.join("\n"))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn a_speaker_is_not_added_without_a_core() {
        let data_dir = tempfile::tempdir().expect("temp data dir");
        assert_eq!(
            add_speaker("192.168.1.100", data_dir.path()),
            Err("core_not_running")
        );
        let kept = ManualSpeakerConfig::load(data_dir.path()).speaker_ips;
        assert!(kept.is_empty(), "{kept:?}");
    }

    #[test]
    fn a_speaker_is_removed_without_a_core() {
        let data_dir = tempfile::tempdir().expect("temp data dir");
        for ip in ["192.168.1.100", "192.168.1.101"] {
            ManualSpeakerConfig::add_ip_atomic(data_dir.path(), ip.into()).expect("add");
        }
        remove_speaker("192.168.1.100", data_dir.path()).expect("remove");
        let kept = ManualSpeakerConfig::load(data_dir.path()).speaker_ips;
        assert_eq!(kept, ["192.168.1.101"]);
    }

    /// How many threads this process has, from `/proc/self/task`.
    fn thread_count() -> usize {
        std::fs::read_dir("/proc/self/task")
            .expect("read /proc/self/task")
            .count()
    }

    /// Sends `GET path` with `extra` header lines to the local port and
    /// returns the status line.
    fn status(port: u16, path: &str, extra: &str) -> String {
        let mut conn = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        conn.set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        write!(conn, "GET {path} HTTP/1.1\r\nHost: x\r\n{extra}\r\n").expect("send");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n") && conn.read(&mut byte).expect("read") == 1 {
            head.push(byte[0]);
        }
        String::from_utf8_lossy(&head).trim_end().to_string()
    }

    /// How long each cycle runs before it is stopped.
    const DISCOVERY_SETTLE: Duration = Duration::from_secs(3);

    fn upgrade_with(token: &str) -> String {
        format!(
            "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {token}\r\n"
        )
    }

    #[test]
    fn an_empty_token_is_refused_before_anything_starts() {
        let data_dir = tempfile::tempdir().expect("temp data dir");
        let err = start("", data_dir.path()).expect_err("an empty token");
        assert!(err.to_string().contains("empty"), "{err:#}");
    }

    /// Start, stop, start, as the app does, in one process: each start serves
    /// with its own token, an old token is refused, and stopping leaves no
    /// threads behind. Ignored by default: it binds 49400-49410 on every
    /// address and runs real SSDP and mDNS discovery on this machine's
    /// network. Run it with `cargo test -p thaumic-android -- --ignored`.
    #[test]
    #[ignore = "binds real ports and runs real discovery on the local network"]
    fn core_starts_stops_and_starts_again_in_one_process() {
        let data_dir = tempfile::tempdir().expect("temp data dir");
        let mut previous: Option<String> = None;
        let mut counts = Vec::new();
        for cycle in 0..3 {
            let token = format!("{:032x}", 0xfeed_0000_u128 + cycle);
            let port = start(&token, data_dir.path()).expect("start");
            assert!((49400..=49410).contains(&port), "port {port}");

            assert!(status(port, "/health", "").contains(" 200 "));
            assert!(status(port, "/api/speakers", "").contains(" 404 "));
            if let Some(old) = &previous {
                assert!(status(port, "/ws", &upgrade_with(old)).contains(" 401 "));
            }
            assert!(status(port, "/ws", &upgrade_with(&token)).contains(" 101 "));

            // Let the topology monitor's first discovery (SSDP and the mDNS
            // browse daemon) get going, so stopping has something to stop.
            std::thread::sleep(DISCOVERY_SETTLE);
            stop();
            let after = thread_count();
            eprintln!("cycle {cycle}: port {port}, {after} threads after stop");
            counts.push(after);
            previous = Some(token);
        }
        // The first cycle may start process-wide helpers that stay; after
        // that, each cycle must give back every thread it started.
        let growth = counts[2].abs_diff(counts[0]);
        assert!(growth <= 2, "threads after each stop: {counts:?}");
    }
}
