//! A companion for checking the built desktop frontend in a real browser,
//! without Tauri and without speakers: the real router and services against
//! the fake household (the real-extension companion's, pump included), with
//! the desktop's IPC served over HTTP.
//!
//! On the control port (127.0.0.1:49499), besides the real-extension
//! companion's control API:
//!
//! - `POST /ipc/{command}` takes the command's arguments as a JSON object and
//!   answers its result as JSON, or a 400 with `{ code, message }` as a
//!   failed Tauri command rejects. Each of the desktop's commands
//!   (`generate_handler!` in `apps/desktop/src-tauri/src/lib.rs`) has an arm
//!   below that calls the same services the Tauri command calls. What only
//!   the operating system or the Tauri app can do is a stub, marked "Stub"
//!   (launch at login is kept in memory, the platform is `REALAPP_PLATFORM`,
//!   showing the window and restarting the app do nothing, saved settings
//!   live in memory). `apps/desktop/real-app/run.sh` fails when a command
//!   has no arm.
//! - `GET /ipc/events` streams the frontend's events as server-sent events,
//!   each `{ event, payload }`, mapped by core's `frontend_event` as the
//!   Tauri emitter maps them.
//! - `POST /cast?rooms=Kitchen,Office&codec=pcm|aac` starts a cast to the
//!   rooms as one Sonos group, as the extension's start does, and answers
//!   its stream id. Nothing feeds it audio. `title=`, `artist=` and `source=`
//!   are what it says it plays; `browser=whole` makes it a whole browser's.
//!   With `blocked=<ms>` the rooms
//!   cannot reach the companion, as behind a firewall, and give up after it.
//! - `POST /health?room=&reserve=&floor=&target=` sends one speaker-health
//!   reading for the room's cast. Injected: the fake speakers have no
//!   playout clock, so the monitor never measures a reserve here.
//! - `POST /desk?app=Spotify:1&do=exit|run|fail|loud|silent|hold|release` is
//!   what an app of the fake computer does ([`super::fake_desk`]): it exits,
//!   runs again, its capture fails, it makes a sound or none, or opening it
//!   takes until it is released. `do=mute|unmute|refuse|accept` with no app is
//!   the computer's mute: its key, and whether the system lets us change it.
//!   `do=withhold|offer` is whether its apps can be cast at all, as where the
//!   system is ready for it only after the app started. They can at first.
//! - `GET /ipc/calls` lists the stubs called so far, one per line.
//!
//! Ignored, so it never runs with the suite. `apps/desktop/real-app/run.sh`
//! starts it; by hand:
//! `cargo test -p thaumic-core --lib real_desktop_companion -- --ignored --nocapture`.

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::Json;
use futures::Stream;
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::watch;
use tokio_stream::wrappers::{BroadcastStream, WatchStream};
use tokio_stream::StreamExt;

use super::fake_desk::{FakeDesk, Sound, APPS};
use super::harness::TestSystem;
use super::real_ext_companion::{control_routes, param, serve_control, start_companion};
use crate::api::AppType;
use crate::app_cast::{AppCastRequest, AppCasts};
use crate::capture::CaptureError;
use crate::error::ErrorCode;
use crate::events::{frontend_event, EventEmitter, NetworkEvent, SpeakerHealthState};
use crate::services::DriftMode;
use crate::stream::{AudioCodec, AudioFormat, StreamMetadata};
use crate::utils::now_millis;

type Sys = State<Arc<TestSystem>>;
type Params = Query<HashMap<String, String>>;
type IpcResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

/// What the stubs keep between calls.
struct Desk {
    autostart: bool,
    manual_ips: Vec<String>,
    calls: Vec<String>,
}

static DESK: LazyLock<Mutex<Desk>> = LazyLock::new(|| {
    Mutex::new(Desk {
        autostart: true,
        manual_ips: Vec::new(),
        calls: Vec::new(),
    })
});

/// Whether the computer's apps can be cast.
static OFFERED: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::Sender::new(true));

/// The computer whose apps are cast, and its casts.
static COMPUTER: OnceLock<(Arc<FakeDesk>, Arc<AppCasts>)> = OnceLock::new();

fn computer() -> &'static (Arc<FakeDesk>, Arc<AppCasts>) {
    COMPUTER.get().expect("set as the companion starts")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a long-running companion for the real-desktop check, started by hand"]
async fn real_desktop_companion() {
    let system = start_companion(AppType::Desktop).await;
    let desk = FakeDesk::new(&system.fake, APPS);
    let casts = desk.app_casts(&system);
    assert!(COMPUTER.set((desk, casts)).is_ok(), "one companion");
    let app = control_routes()
        .route("/ipc/events", get(events))
        .route("/ipc/calls", get(|| async { DESK.lock().calls.join("\n") }))
        .route("/ipc/{command}", post(ipc))
        .route("/cast", post(cast))
        .route("/health", post(health))
        .route("/desk", post(desk_does))
        .with_state(system);
    serve_control(app, "REALAPP").await;
}

/// A failed command, as `CommandError` serializes.
fn fail(code: &str, message: impl Into<String>) -> (StatusCode, Json<Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "code": code, "message": message.into() })),
    )
}

/// A string argument.
fn arg_str(args: &Value, name: &str) -> String {
    args.get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// An argument of any shape, a missing one as `null`.
fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, (StatusCode, Json<Value>)> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| fail("bad_argument", format!("{name}: {e}")))
}

/// A failed command that has a code of its own.
fn refuse(error: impl ErrorCode + std::fmt::Display) -> (StatusCode, Json<Value>) {
    fail(error.code(), error.to_string())
}

/// Records a stub call for `GET /ipc/calls`.
fn record(command: &str, args: &Value) {
    DESK.lock().calls.push(format!("{command} {args}"));
}

/// The setting shapes the Settings view reads, as `commands.rs` builds them
/// (no environment override here).
fn speaker_monitor(sys: &TestSystem) -> Value {
    json!({ "enabled": sys.app_state.config.read().speaker_monitor, "envOverride": null, "origin": "file" })
}

fn head_start(sys: &TestSystem) -> Value {
    json!({ "ms": sys.app_state.config.read().pcm_connect_burst_ms, "envOverride": null })
}

fn drift(sys: &TestSystem) -> Value {
    json!({ "mode": sys.app_state.config.read().drift_compensation, "envOverride": null })
}

/// One desktop command. The arms follow `generate_handler!` in order.
async fn ipc(State(sys): Sys, Path(command): Path<String>, body: Bytes) -> IpcResult {
    let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let services = &sys.services;
    let casts = &computer().1;
    let value = match command.as_str() {
        // Stub: the real command runs SSDP and mDNS discovery; the household's
        // topology names the same speakers.
        "get_speakers" => {
            let groups = services.sonos_state.groups.read().clone();
            let speakers: Vec<Value> = groups
                .iter()
                .flat_map(|g| g.members.iter())
                .map(|m| json!({ "uuid": m.uuid, "name": m.zone_name, "model": m.model, "ip": m.ip }))
                .collect();
            json!(speakers)
        }
        "get_groups" => json!(services.sonos_state.groups.read().clone()),
        "get_stats" => json!({
            "connectionCount": services.ws_manager.connection_count(),
            "subscriptionCount": services.discovery_service.gena_manager().subscription_count(),
            "streamCount": services.stream_coordinator.stream_count(),
            "localIp": services.network.get_local_ip(),
            "port": services.network.get_port(),
            "maxStreams": sys.app_state.config.read().streaming.max_concurrent_streams,
        }),
        "get_transport_states" => {
            let states: HashMap<String, String> = services
                .sonos_state
                .shown_transport_states()
                .into_iter()
                .map(|(ip, state)| (ip, state.to_string()))
                .collect();
            json!(states)
        }
        "get_playback_sessions" => json!(services.stream_coordinator.get_all_sessions()),
        "speaker_settings_wait" => {
            let config = sys.app_state.config.read();
            json!(services.stream_coordinator.speaker_settings_wait(&config))
        }
        "get_now_playing" => json!(services.stream_coordinator.now_playing()),
        "get_network_health" => {
            let health = services
                .discovery_service
                .topology_monitor()
                .get_network_health();
            json!({ "health": health.health, "reason": health.reason })
        }
        // Stub: the operating system the app was built for.
        "get_platform" => json!(std::env::var("REALAPP_PLATFORM").unwrap_or("linux".into())),
        "start_playback" => {
            let artwork = sys.artwork_url();
            services
                .stream_coordinator
                .start_playback(
                    &arg_str(&args, "ip"),
                    &arg_str(&args, "streamId"),
                    None,
                    &artwork,
                )
                .await
                .map_err(|e| fail(e.code(), e.to_string()))?;
            Value::Null
        }
        "get_server_port" => json!(services.network.get_port()),
        // The harness started every service already.
        "start_network_services" => Value::Null,
        // The real command wakes the topology monitor, which the harness does
        // not run; do what it would, after the command has answered.
        "refresh_topology" => {
            let sys = Arc::clone(&sys);
            tokio::spawn(async move { sys.refresh_topology().await });
            Value::Null
        }
        // Stub: restarting would end this process.
        "restart_server" => {
            record(&command, &args);
            Value::Null
        }
        "clear_all_streams" => {
            let host_ip = services.network.get_local_ip().parse().ok();
            json!(casts.stop_all(host_ip).await)
        }
        "clear_all_connections" => json!(services.ws_manager.close_all()),
        // Stub: launch at login, in memory.
        "get_autostart_enabled" => json!(DESK.lock().autostart),
        "set_autostart_enabled" => {
            DESK.lock().autostart = args.get("enabled").and_then(Value::as_bool) == Some(true);
            Value::Null
        }
        // Stub (the saving): the settings file is the app's; the value goes
        // into the companion's config as the app applies it.
        "get_speaker_monitor" => speaker_monitor(&sys),
        "set_speaker_monitor" => {
            sys.app_state.config.write().speaker_monitor =
                args.get("enabled").and_then(Value::as_bool) == Some(true);
            speaker_monitor(&sys)
        }
        "get_pcm_connect_burst_ms" => head_start(&sys),
        "set_pcm_connect_burst_ms" => {
            sys.app_state.config.write().pcm_connect_burst_ms =
                args.get("ms").and_then(Value::as_u64).unwrap_or(0);
            head_start(&sys)
        }
        "get_drift_compensation" => drift(&sys),
        "set_drift_compensation" => {
            let mode = DriftMode::parse(&arg_str(&args, "mode"))
                .ok_or_else(|| fail("invalid_drift_compensation", "expected on, observe or off"))?;
            sys.app_state.config.write().drift_compensation = mode;
            drift(&sys)
        }
        "get_speaker_setting_defaults" => {
            let core = crate::Config::default();
            json!({
                "speakerMonitor": core.speaker_monitor,
                "pcmConnectBurstMs": core.pcm_connect_burst_ms,
                "driftCompensation": core.drift_compensation,
            })
        }
        // Stub: the real probe asks port 1400, where no fake speaker listens;
        // a fake speaker's address answers with its room, anything else is
        // unreachable.
        "probe_speaker_ip" => {
            let ip = arg_str(&args, "ip");
            let found = sys.fake.speakers().iter().find(|s| s.ip_string() == ip);
            match found {
                Some(s) => {
                    json!({ "ip": ip, "name": s.name, "uuid": s.uuid, "modelName": "Sonos One" })
                }
                None => return Err(fail("ip_unreachable", format!("{ip} did not answer"))),
            }
        }
        // Stub: the manual speakers file is the app's; kept in memory.
        "add_manual_speaker_ip" => {
            let ip = arg_str(&args, "ip");
            let mut desk = DESK.lock();
            if !desk.manual_ips.contains(&ip) {
                desk.manual_ips.push(ip);
            }
            Value::Null
        }
        "remove_manual_speaker_ip" => {
            let ip = arg_str(&args, "ip");
            DESK.lock().manual_ips.retain(|i| *i != ip);
            Value::Null
        }
        "get_manual_speaker_ips" => json!(DESK.lock().manual_ips.clone()),
        // Stub: there is no window to show.
        "show_main_window" => Value::Null,
        // Stub: WASAPI capture is Windows-only; the fake computer's apps can
        // be cast anywhere.
        "get_capture_capabilities" => {
            json!({ "wasapiAvailable": false, "canCastApps": *OFFERED.borrow() })
        }
        "list_castable_apps" => json!(casts.list().await.map_err(refuse)?),
        "get_app_casts" => json!(casts.watch().borrow().clone()),
        "start_app_cast" => {
            let request = AppCastRequest {
                app_id: arg(&args, "appId")?,
                rooms: arg(&args, "rooms")?,
                start_volume: arg(&args, "startVolume")?,
                artwork_url: sys.artwork_url(),
                low_delay: arg(&args, "lowDelay")?,
            };
            json!(casts.start(request).await.map_err(refuse)?)
        }
        "stop_app_cast" => {
            casts.stop(&arg_str(&args, "castId")).await;
            Value::Null
        }
        "add_app_cast_rooms" => {
            let rooms: Vec<_> = arg(&args, "rooms")?;
            let start_volume: Option<_> = arg(&args, "startVolume")?;
            let (cast_id, artwork) = (arg_str(&args, "castId"), sys.artwork_url());
            let added = casts.add_rooms(&cast_id, &rooms, start_volume.as_ref(), &artwork);
            json!(added.await.map_err(refuse)?)
        }
        "remove_app_cast_room" => {
            let (cast_id, ip) = (arg_str(&args, "castId"), arg_str(&args, "speakerIp"));
            let removed = casts.remove_room(&cast_id, &ip).await;
            json!(removed.map_err(refuse)?)
        }
        "set_app_cast_mute" => {
            casts.set_mute(arg(&args, "muted")?).await;
            Value::Null
        }
        "get_room_volume" => {
            let volume = services.room_volume(&arg_str(&args, "speakerIp")).await;
            json!(volume.map_err(|e| fail(e.code(), e.to_string()))?)
        }
        "set_room_volume" => {
            let (ip, volume) = (arg_str(&args, "speakerIp"), arg(&args, "volume")?);
            let set = services.set_room_volume(&ip, volume, arg(&args, "group")?);
            json!(set.await.map_err(|e| fail(e.code(), e.to_string()))?)
        }
        "set_room_mute" => {
            let (ip, muted) = (arg_str(&args, "speakerIp"), arg(&args, "muted")?);
            let set = services.set_room_mute(&ip, muted, arg(&args, "group")?);
            json!(set.await.map_err(|e| fail(e.code(), e.to_string()))?)
        }
        _ => return Err(fail("unknown_command", format!("no arm for {command}"))),
    };
    Ok(Json(value))
}

/// The frontend's events, as server-sent events.
async fn events(State(sys): Sys) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let event = |name: &str, payload: Value| {
        let data = json!({ "event": name, "payload": payload }).to_string();
        Ok(Event::default().data(data))
    };
    let core = BroadcastStream::new(sys.services.broadcast_tx.subscribe()).filter_map(move |e| {
        let (name, payload) = frontend_event(&e.ok()?)?;
        Some(event(name, payload))
    });
    let casts = WatchStream::from_changes(computer().1.watch())
        .map(move |state| event("app-casts-changed", json!(state)));
    let offered = WatchStream::from_changes(OFFERED.subscribe())
        .filter(|offered| *offered)
        .map(move |_| event("app-casts-changed", json!(*computer().1.watch().borrow())));
    let coordinator = Arc::clone(sys.coordinator());
    let titles = WatchStream::from_changes(coordinator.watch_now_playing())
        .map(move |()| event("now-playing-changed", json!(coordinator.now_playing())));
    let stream = core.merge(casts).merge(offered).merge(titles);
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Starts a cast to `rooms` (comma-separated) as one Sonos group.
async fn cast(State(sys): Sys, Query(q): Params) -> Result<String, (StatusCode, String)> {
    let codec = match param(&q, "codec") {
        "aac" => AudioCodec::Aac,
        "flac" => AudioCodec::Flac,
        _ => AudioCodec::Pcm,
    };
    let names: Vec<&str> = param(&q, "rooms")
        .split(',')
        .filter(|n| !n.is_empty())
        .collect();
    let blocked = param(&q, "blocked").parse().ok();
    for name in &names {
        match blocked {
            Some(ms) => sys.fake.firewall(name, Duration::from_millis(ms)),
            None => sys.fake.lift_firewall(name).await,
        }
    }
    let stream_id = sys
        .coordinator()
        .create_stream(codec, AudioFormat::default(), 200, 20, false)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let given = |name: &str| Some(param(&q, name).to_string()).filter(|s| !s.is_empty());
    sys.coordinator().update_metadata(
        &stream_id,
        StreamMetadata {
            title: given("title"),
            artist: given("artist"),
            source: given("source"),
        },
    );
    if param(&q, "browser") == "whole" {
        let stream = sys.coordinator().get_stream(&stream_id);
        stream.expect("just made").mark_whole_browser();
    }
    let results = sys.start_rooms(&stream_id, &names, None).await;
    if let Some(failed) = results.iter().find(|r| !r.success) {
        return Err((StatusCode::BAD_REQUEST, format!("{failed:?}")));
    }
    Ok(format!("{stream_id}\n"))
}

/// Sends one speaker-health reading for the room's cast.
async fn health(State(sys): Sys, Query(q): Params) -> Result<&'static str, (StatusCode, String)> {
    let ip = sys.ip(param(&q, "room"));
    let session = sys
        .sessions()
        .into_iter()
        .find(|s| s.speaker_ip == ip)
        .ok_or((
            StatusCode::BAD_REQUEST,
            "that room is not casting".to_string(),
        ))?;
    let number = |name: &str| param(&q, name).parse::<i32>().ok();
    let floor = number("floor").and_then(|v| u32::try_from(v).ok());
    sys.services
        .event_bridge
        .emit_network(NetworkEvent::SpeakerHealth {
            stream_id: session.stream_id,
            speaker_ip: ip,
            epoch_id: 1,
            state: SpeakerHealthState::Ok,
            reserve_ms: number("reserve"),
            reserve_precision_ms: Some(20),
            reserve_min_ms: number("reserve"),
            reserve_p10_ms: number("reserve"),
            reserve_acked: true,
            target_ms: number("target"),
            head_start_ms: None,
            head_start_configured_ms: None,
            floor_ms: floor,
            stall_ms: None,
            clock_ppm: None,
            clock_se_ppm: None,
            time_to_floor_s: None,
            drift_mode: None,
            command_ppm: None,
            net_inserted_ms: None,
            notice: None,
            timestamp: now_millis(),
        });
    Ok("ok\n")
}

/// Something an app of the fake computer does, or happens to its mute.
async fn desk_does(Query(q): Params) -> Result<&'static str, (StatusCode, String)> {
    let desk = &computer().0;
    let app = || desk.app(param(&q, "app"));
    let refuse_mute = |refused| desk.mute_refused.store(refused, Ordering::SeqCst);
    let hold = |held| app().hold_open.store(held, Ordering::SeqCst);
    match param(&q, "do") {
        "exit" if app().is_capturing() => app().exit(),
        "exit" => app().refuse_open(CaptureError::AppGone),
        "run" => app().run_again(),
        "fail" if app().is_capturing() => app().end_capture(None),
        "loud" => app().play(Sound::Loud),
        "silent" => app().play(Sound::Zeros),
        "hold" => hold(true),
        "release" => hold(false),
        "mute" => desk.press_mute_key(true),
        "unmute" => desk.press_mute_key(false),
        "refuse" => refuse_mute(true),
        "accept" => refuse_mute(false),
        "withhold" => drop(OFFERED.send_replace(false)),
        "offer" => drop(OFFERED.send_replace(true)),
        other => return Err((StatusCode::BAD_REQUEST, format!("cannot do '{other}' now"))),
    }
    Ok("ok\n")
}
