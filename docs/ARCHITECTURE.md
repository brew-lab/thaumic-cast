# Thaumic Cast Architecture

Thaumic Cast plays the audio of a browser tab, of an app on a computer, or of an Android
phone, on Sonos speakers. A companion process serves the audio as an HTTP stream and tells the
speakers to play that stream: over UPnP, or over the speakers' own connection when the household has
UPnP switched off. For a tab, a browser extension captures the audio and sends it to a companion on
the local network. For an app, the desktop app is the companion and does the capture itself. The
Android app is both halves at once, on the phone.

This document is a map: what the parts are, where each lives and why it is shaped the way it is. The
details are in the module documentation (`//!` comments) of the files named here. Paths are relative
to the repository root unless they start with a module name, in which case they are relative to
`packages/thaumic-core/src/`.

## Components

| Path                       | What it is                                                                                                                 |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `apps/extension`           | Chrome MV3 extension (Preact). The client: captures tab audio, encodes it, sends it, and shows the popup and options page. |
| `packages/thaumic-core`    | Rust library. The whole companion: HTTP and WebSocket API, stream serving, Sonos control, speaker monitor.                 |
| `apps/desktop`             | Desktop shell: a Tauri app (Rust in `src-tauri`, Preact window in `src`) around `thaumic-core`.                            |
| `apps/server`              | Headless shell: a single binary around `thaumic-core`, configured by file, flags and environment.                          |
| `apps/android`             | Android app (Kotlin, Compose) with `thaumic-core` embedded over JNI: client and companion in one.                          |
| `packages/thaumic-capture` | For the desktop shell: the running apps, their capture and mute, on Windows, macOS and Linux.                              |
| `apps/wasapi-capture`      | A diagnostic CLI over `thaumic-capture`. Not part of the product.                                                          |
| `packages/protocol`        | TypeScript types and Zod schemas for the WebSocket messages and events. Its `fixtures/` are also read by core's tests.     |
| `packages/shared`          | TypeScript utilities (the logger).                                                                                         |
| `packages/ui`              | Shared Preact components and the theme CSS.                                                                                |

"The companion" means whichever shell is running: the desktop app, the server, or the core inside
the Android app. All run the same core; they differ in how they are configured, what they show and
which clients they serve.

## How audio flows

This is the path of a browser tab, in a household on UPnP. An app of this computer joins it at the
stream (below), and a phone at the WebSocket: see [The shells](#the-shells).

```mermaid
graph TD
    subgraph Extension
        Tab[Browser tab] -->|chrome.tabCapture| Offscreen[Offscreen document]
        Offscreen --> Worker[Worker: encode and send]
    end

    subgraph Companion["Companion (thaumic-core)"]
        WS["/ws handler (api/ws.rs)"] -->|push_frame| State["StreamState: ring + broadcast (stream/manager.rs)"]
        State -->|subscribe| HTTP["/stream/{id}/live* handler (api/stream.rs)"]
        Coordinator["StreamCoordinator (services)"] -->|SOAP| Speaker
        Monitor["SpeakerMonitor (services)"] -->|GetPositionInfo| Speaker
    end

    Worker -->|WebSocket: binary frames + control| WS
    WS --> Coordinator
    HTTP -->|HTTP body| Speaker[Sonos speaker]
    Speaker -->|GENA NOTIFY| Gena["/sonos/gena to gena_event_processor (services)"]
```

1. **Capture.** The background service worker gets a tab's stream id with `chrome.tabCapture`
   (`apps/extension/src/background/handlers/cast.ts`) and hands it to the offscreen document, which
   owns one `StreamSession` per cast (`offscreen/stream-session.ts`).
2. **Encode and send.** Each session runs a worker that owns the cast's WebSocket. A PCM tab cast
   reads `AudioData` from a `MediaStreamTrackProcessor` and sends 16-bit frames
   (`offscreen/audio-relay.worker.ts`). AAC and FLAC go through an `AudioWorklet`
   (`offscreen/pcm-processor.ts`), a `SharedArrayBuffer` ring (`offscreen/ring-buffer.ts`) and a
   WebCodecs encoder (`offscreen/audio-consumer.worker.ts`, `offscreen/encoders/`). The
   socket code both workers share is `offscreen/worker-base.ts`.
3. **Handshake.** The worker sends `HANDSHAKE` with its encoder config. `api/ws.rs` validates it,
   creates a stream through `StreamCoordinator::create_stream` and binds it to the connection; the
   stream is removed when the connection goes away. Core encodes nothing: what arrives is what is
   served.
4. **Ingest.** Every binary WebSocket message is one frame. `StreamState::push_frame`
   (`stream/manager.rs`) stamps it with its arrival time, appends it to a bounded ring and sends it
   on a broadcast channel, both under one lock so that `subscribe()` never sees a frame twice.
5. **Start playback.** On the first frame the client is sent `STREAM_READY` and answers with
   `START_PLAYBACK` naming the speakers. If it carries a `startVolume`, each room of each speaker
   is first turned down to the limit or set to the level chosen by hand for that room, keyed by
   its player UUID (`services/start_volume.rs`). `StreamCoordinator` (`services/stream_coordinator.rs`) then
   gives each speaker the stream's URL (`SetAVTransportURI`, `Play`) through the `sonos` module.
   Speaker commands run on a per-connection control worker in `api/ws.rs`, so a slow SOAP call
   never holds up frame ingest.
6. **Serve.** The speaker fetches the URL. `api/stream.rs` subscribes to the stream, getting the
   ring's contents (the prefill) and a live receiver, and builds the response body from them. This
   is where PCM and the compressed codecs part ways (see below).
7. **Watch.** The first real frame a speaker's connection serves starts that speaker's playback
   epoch and registers the connection with the speaker monitor, which then polls the speaker.

Besides the per-cast sockets, the extension keeps one control WebSocket
(`offscreen/control-connection.ts`) for state, events, volume and mute. One companion serves several
extensions; `api/ws_connection.rs` records which connection created which stream, so a client sees
its own sessions in full and other clients' only as busy speakers.

On Windows the desktop app can also capture the whole browser itself (`START_BROWSER_CAPTURE`). The
extension then sends no audio: a WASAPI source from `thaumic-capture`, reached through the traits in
`capture/`, pushes PCM into the stream (`StreamCoordinator::start_capture_stream`). It records only
the browser the extension names, which must be Chrome, Edge or Brave and running. It is offered
only to clients on the companion's own machine, and needs Windows build 20348 or later (Windows 11, or
Windows Server 2022) for process loopback; no Windows 10 release reaches that build.

The desktop app can also cast apps of its own computer, several at once and each to its own rooms, with
no client involved. `AppCasts` (`app_cast.rs`) runs one task per cast: it opens the app through the
`AppAudio` trait, captures it into a stream, starts the rooms through `StreamCoordinator`, looks at
their sessions once a second and tears everything down. The computer's mute (`OutputMute`) is shared:
the first cast that plays carries it out, and the end of the last gives the sound back. These streams
are claimed for the app itself (`WsConnectionManager::claim_for_this_app`), so every client sees them
as another's. `AppCasts` is not among the bootstrapped services on purpose: only the shell's own
window may choose an app to capture, so nothing in `api` can reach it.

Both traits come from `thaumic_capture::this_computer`. It offers them when the system can do it, which
may be after the window opened: by the first `app-casts-changed` the window knows, and the Cast page
appears.

On Windows an app is the process whose window the user sees, captured with its children
(`apps/rules.rs`). The mute is the output device's, never an app's in the volume mixer, which would
silence the capture too. What was muted is written to `pc-mute.json` in the app's data folder first, so
that the next start undoes it after a crash (`mute/rules.rs`).

On macOS 15 or later a cast is a Core Audio process tap (`tap/`) on exactly the processes that belong to
the app (`apps/audio_processes.rs`), and only the apps being cast are muted, by their own taps
(`tap/wish.rs`). Nothing of that outlives our process, so nothing is written down. Until the app is
signed with a certificate, macOS may ask for the permission again after an update.

On Linux everything goes through the PulseAudio protocol, which PipeWire speaks too (`pulse/`). An app
is what has a stream on the sound server (`apps/linux.rs`). Its streams are recorded and mixed, and
nothing is used before the server confirms that a recording is linked to that stream and not to the
microphone. The mute is the output's, as on Windows, with the same record in `pc-mute.json`.

## Core's modules

| Module               | Holds                                                                                                                                                                |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `api`                | The Axum router and server start (`mod.rs`), REST handlers (`http.rs`), the WebSocket handler (`ws.rs`, `ws_connection.rs`), the stream handler (`stream.rs`)        |
| `services`           | Orchestration: `stream_coordinator` (with `continuation`), `speaker_monitor`, `topology_monitor`, `discovery_service`, `gena_event_processor`, sync groups           |
| `stream`             | The data plane: stream state, codec facts, the PCM cadence and playout, delivery tracking, framing, the TCP link probe, URLs                                         |
| `sonos`              | Both ways to control the speakers: UPnP (SOAP, GENA) and, in `lan/`, the local Control API; `routed` picks between them. Also zone topology, SSDP and mDNS discovery |
| `events`             | The event types sent to clients, the `EventEmitter` trait and the bridge to the WebSocket broadcast channel                                                          |
| `model`              | Small value types shared by all of the above: drift mode, head start and monitor settings, speaker notice, playout timeline, topology change                         |
| `state`              | `Config`, `StreamingConfig`, `SonosState` (groups and transport states), manual speakers                                                                             |
| `app_cast`           | The casts of this computer's apps, started from the desktop app's own window: one task per cast, and the mute they share                                             |
| `companion_settings` | Resolves the three speaker settings from flag, environment, file and default, once at start-up                                                                       |
| `context`            | `NetworkContext`: the port, the advertised address, URL building                                                                                                     |
| `bootstrap`          | The composition root: builds every service and wires them together                                                                                                   |
| `streaming_runtime`  | A separate Tokio runtime on high-priority threads, for the HTTP server                                                                                               |
| `capture`            | Traits for a platform audio source and sink, and capture diagnostics                                                                                                 |
| others               | `protocol_constants`, `error`, `artwork`, `runtime` (task spawner), `mdns_advertise`, `utils`                                                                        |

### Layering

From the top down: `api`, then `services`, then `stream` and `sonos`, then `model` and
`protocol_constants`.

- **`api`** is the top. Handlers are thin and call services. Nothing outside `api` imports it,
  except `bootstrap`, which constructs the `WsConnectionManager`, and through it `app_cast`.
- **`app_cast`** stands beside `api`: like it, a caller of the services. Nothing in core imports it.
- **`services`** imports `stream`, `sonos`, `events`, `state`, `context` and `model`. It never
  imports `api`.
- **`stream`** imports `model`, `protocol_constants`, the `EventEmitter` trait and `LinkQuality`
  from `events`, `StreamingConfig` from `state`, and `utils`. It never imports `services`, `sonos`
  or `api`. What the services need to tell a connection, or learn from it, goes through types that
  `stream` owns: `ConnectionTap`, `MonitorRegistrar`, `RateControl`, `PlayoutEvents`.
- **`sonos`** imports the value types that describe a stream (`AudioCodec`, `AudioFormat`,
  `StreamMetadata`, `same_stream`) and nothing from `services`, `events`, `state` or `api`.
- **`events`** imports `model` and `sonos` (`SonosEvent` is defined in `sonos::gena` and re-exported
  here). `CompanionAudio::from_config` also reads `state::Config`.
- **`model`** is a leaf. Its rule, stated in `model/mod.rs`: only `std`, `serde`, `log` and
  `protocol_constants`. Types moved here are still re-exported from the modules they came from, so
  older paths resolve.
- **`capture`** imports only `AudioFormat` from `stream`.

`companion_settings` takes the environment variable names and value parsers for its settings from
`model`, so it imports nothing above it. It and `state` name each other: it writes the resolved
values into `state::Config`, and `Config` records where each came from as
`companion_settings::SettingOrigins`.

### Per-codec decisions

Everything the server decides from a stream's codec alone is one table, `AudioCodec::facts()` in
`stream/codec.rs`: MIME type, the URL form a speaker is given, ICY support, container header size,
teardown order, and `paced`, which selects the PCM serving path. Code that needs to branch on the
codec reads the fact named for its reason.

## The PCM path

A Sonos speaker treats a WAV stream as a file that must keep arriving and holds very little of it
ahead of its playhead. Most of the stream code exists to keep that small reserve from running out.
The stream handler in `api/stream.rs` is a sequence of named phases (`admit`, `fetch_framing`,
`route_segment`, the first-connection wait, `subscribe()`, `connection_guard`, `playout_stats`,
`playback_hooks`, `body_pipeline`, `assemble_response`); the order of the wait, the resume `Play`
and `subscribe()` is deliberate and field-proven.

- **Admission.** `admit` finds the stream and decides what the peer is to it (`StreamAccess`): a
  speaker the stream is playing on, this machine, or an unlisted reader, which is served on a budget
  or refused under `strict_stream_access`. Only a speaker is monitored; a speaker or a player on
  this machine is tracked as playback (an epoch, resumes); an unlisted reader is neither.
- **Listen route.** `/stream/{id}/listen` (also `.wav` and `.flac`, like the live routes) is for a
  player that only hears the cast, such as VLC or a browser on this machine. `listen_audio` reuses
  the phases above with the access `Listener`, so a listener gets no epoch, tap, playout chain,
  continuation, link probe, events, resume or SOAP, and its cadence leaves the stream's shared
  receive window and ingest-gap notice alone. PCM is one endless WAV per fetch, chunked, from the
  live edge; a `Range` is ignored and answered 200 with `Accept-Ranges: none`. Every fetch is its
  own connection, so listeners never share or retire a playout, which is what readers of
  `live.wav` on this machine do. Other codecs are served as to any extra reader. This machine is
  always served; any other peer follows the unlisted-reader rules (budget, or refused under
  `strict_stream_access`), a speaker's address included.
- **First-connection wait.** A new PCM connection is held until the stream is old enough for the
  ring to contain the jitter buffer plus the head start (`pcm_prefill_delay`). A resume, meaning the
  same address has already started an epoch on this stream, skips the wait.
- **Connect burst (speaker head start).** `CadenceConfig::new` (`stream/cadence.rs`) trims the
  prefill to the newest head start plus jitter buffer. The newest jitter buffer's worth is queued;
  everything older is the connect burst, sent as fast as the socket takes it before pacing starts,
  so the speaker begins with that much audio in hand. The setting is `Config::pcm_connect_burst_ms`
  (`model/head_start.rs`).
- **Cadence.** `create_wav_stream_with_cadence` emits one frame per tick of the stream's frame
  duration, whatever the input does: a queued frame if there is one, otherwise silence, with a
  short crossfade into and out of it. After an underrun it holds until the queue refills to the
  jitter buffer depth. Smoothing 0 (off) queues nothing and never holds: a late frame is silence
  until it arrives, and the frames behind it are kept, so the delay grows only by the silence
  played. The queue's cap never drops below 300 ms of frames, so a speaker stall's backlog still
  replays. `stream/ingest_gaps.rs` decides when repeated gaps in arrival are worth telling the
  client about.
- **Delivery tracking.** `stream/delivery.rs` holds the per-connection guard
  (`LoggingStreamGuard`) that logs a connection's lifecycle and summary for every codec, the watch
  over the first-connection wait, and the `EpochHook`. `stream/framing.rs` names how a body is
  delimited and what ended it. `stream/link.rs` reads the kernel's TCP statistics for the
  connection (retransmissions, round trip, unacknowledged bytes) and judges the link.
- **HTTP framing.** A PCM body is sent chunked with no `Content-Length` (`stream/pcm_http.rs`).
  The same file has the environment switches used for field experiments; they are not settings.
- **Playout chain and segments.** A speaker plays a WAV item to the length its header declares, and
  that length cannot exceed 4 GiB, so a long cast is served as consecutive segments, each under its
  own URL (`stream/uri.rs`: `live.wav`, then `live/{n}.wav`). One `PlayoutChain` per stream and
  speaker (`stream/playout.rs`) owns the cadence and outlives the connections that carry it: a
  `SegmentBody` polls the cadence while a connection is served, splits the frame that crosses the
  segment's end, and a park pump keeps the cadence drained between connections.
  `PlayoutRegistry::route` decides what each fetch is: a continuation of the playout, a side fetch that must not disturb it,
  an unsatisfiable range, or a new playout from the live edge.
- **Segment continuation.** Getting the speaker to fetch the next segment is the services' job
  (`services/stream_coordinator/continuation.rs`), driven by the `PlayoutEvents` the playout raises
  and by the speaker's GENA transport states. By default the next segment is queued as the
  speaker's next item (`SetNextAVTransportURI`) for a gapless switch; a speaker that does not
  follow is restarted on the next segment once it has stopped. For the length of the handoff, the
  transport states that are only the switch are kept from clients (`SonosState::hold_transport`).
- **Drift correction.** A speaker's sample clock differs from the companion's by tens of ppm, which
  slowly drains or fills its reserve. With correction on, the cadence passes every frame through a
  `RateAdapter` (`stream/rate_adapter.rs`), a fractional resampler that follows the rate left in the
  connection's `RateControl`. The rate comes from the `DriftController` in
  `services/speaker_monitor/control.rs`, a PI loop on the monitor's reserve estimates, bounded to
  ±150 ppm. Whether a connection gets an adapter is decided once, in `playback_hooks`
  (`connection_rate_control`); without one the captured buffers go out untouched.

### How compressed codecs differ

AAC, MP3 and FLAC connections are not paced. `body_pipeline` chains the whole prefill and then the
live receiver, as frames arrive, with no silence injection (zeros would corrupt the bitstream), no
first-connection wait, no head start, no segments and no drift correction. AAC and MP3 are given to
the speaker under `x-rincon-mp3radio://` and can carry ICY metadata (`stream/icy.rs`); FLAC is plain
HTTP with a `.flac` extension. The speaker monitor still watches these connections, but their
delivered bytes do not convert exactly to playback time, so they get no reserve estimate
(`ConnectionTap::measurable()` and `steerable()` in `stream/tap.rs` name that distinction).

## The speaker monitor

`services/speaker_monitor/` watches every speaker that fetches a stream. Monitoring follows the data
plane: the stream handler creates a `ConnectionTap` (`stream/tap.rs`) for a speaker's connection and
the epoch hook registers it with the monitor on the first frame served. Grouped members and
home-theatre satellites, which never fetch, are never polled.

What it measures, from `GetPositionInfo` polls every two to three seconds:

- **Reserve**: audio delivered to the speaker minus audio it has played. One poll bounds it to
  about a second; a window of dithered polls narrows that to tens of milliseconds
  (`bounds.rs`, `reserve.rs`). The low alarm uses the audio the speaker has acknowledged at the
  TCP level rather than what was handed to the socket (`tracker.rs`).
- **Clock rate**: the speaker's playback rate against the companion's clock (`clock_fit.rs`).
- **Latency**: stream time minus the speaker's position, for video sync
  (`session/video_sync.rs`). A client that asks for video sync in `START_PLAYBACK` gets latency
  events whatever the monitor setting says.

`monitor.rs` owns the I/O: the loop, the polls and their timeouts. `session.rs` and its children
hold what is kept per speaker and write the 30-second `[SpeakerMonitor]` report line
(`session/report.rs`). The modules beside them are pure and tested without I/O: `segment.rs` decides
when measurements stop being continuous, `transport_gate.rs` whether the speaker is playing,
`topology_diff.rs` what changed in the household.

**Notices are decided in one place**, `services/speaker_monitor/notice.rs`. Each report hands
`NoticeState::update` what it found, and the resulting `SpeakerNotice` (the type is in
`model/notice.rs`) rides the `speakerHealth` event (`session/health.rs`). Clients only choose words
and remember dismissals: `apps/extension/src/lib/speaker-notices.ts` and
`apps/desktop/src/lib/speaker-notices.ts`. The one notice decided elsewhere is audio reaching the
companion late, which concerns the stream rather than a speaker: `stream/ingest_gaps.rs`, sent as
the `ingestGaps` stream event.

## Sonos control and events

`sonos/` controls the speakers. Its capabilities are traits in `sonos/traits.rs` (`SonosPlayback`,
`SonosTopology`, `SonosDiscovery`, `SonosVolumeControl`, and the combinations `SonosTopologyClient`
and `SonosClient`), implemented by `SonosClientImpl` over UPnP. `LanClient` does the same work over port
1443, and `RoutedClient`, which the services hold, sends each call to one of the two. Services can be
tested against fakes.
Speakers are found by SSDP and mDNS (`sonos/discovery/`) or added by IP address.
`services/topology_monitor.rs` refreshes the
zone topology and manages GENA subscriptions; speakers post their notifications to `/sonos/gena`,
and `services/gena_event_processor.rs` turns them into `SonosState` updates and events.
A subscription lasts 5 minutes and is renewed while the companion runs. Speakers go on reporting to
one that was never ended, and their reports to everyone else then come late, so a room is also asked
what it is doing once a cast leaves it (`SyncGroupManager::read_once_left`). A report that finds nobody
there holds up the rest too, so a shutdown gives the speakers a second after a cast before it ends its
subscriptions (`SyncGroupManager::last_reports`).

### With UPnP switched off

A household whose UPnP is switched off in the Sonos app refuses control on port 1400. It is then
controlled over the speakers' local Control API, a WebSocket with TLS on port 1443 (`sonos/lan/`).

- **The route** (`sonos/routed.rs`) is one value for the household: `Upnp`, `Lan` or `None`. Every
  topology refresh tries UPnP first and moves to port 1443 only when UPnP is refused for being off.
  A live cast on port 1443 holds the route there, so that no cast is split across the two. `None`
  means that both refuse, as they do with Authentication switched on, and clients show the notice to
  switch UPnP on.
- **Playback** (`sonos/lan/playback.rs`) of PCM names a queue on the companion instead of a stream URL
  (`sonos/lan/queue.rs`). The speaker reads it at `/cq/…` on the same HTTP server
  (`api/cloud_queue.rs`), which answers only the speakers of that cast. Each item is one PCM segment
  at the URL that a UPnP cast would use, so the audio is served the same way. AAC and MP3 are loaded
  by their stream URL. FLAC does not play over this connection, and a FLAC cast is refused.
- **Commands for a group** name the group's id, which is taken only from the group's leader
  (`LanClient::group_led_by`). A group keeps its id when its leader leaves it, so an id from another
  speaker's old list would send the command to the room that leads that group now.
- **Events** come over the same WebSocket and are handed on in GENA's form (`sonos/lan/events.rs`).
- **UPnP switched off during a cast**: the casts are started again on port 1443
  (`StreamCoordinator::rehome_casts`). One that cannot be (FLAC, or paused) ends and says why.

The topology arrives as Sonos groups. Bonded devices (a home theatre's satellites, the second
speaker of a stereo pair) are sent marked `invisible`, and `roomsOf()` in `packages/protocol`
folds the groups into rooms, named by the primary's player UUID; core folds the same way
(`services/start_volume.rs`), and `fixtures/rooms.json` holds the two to it. The extension casts to
rooms, planned by `planCast()` in `packages/protocol` in the popup and the background alike.

### Regrouping

A companion whose `/health` says `regroup: true` plays exactly the chosen rooms as one Sonos group.
`START_PLAYBACK` names them in `rooms` (primary UUIDs), with each room's own IP in `speakerIps` in
the same order, and a `callId` that `PLAYBACK_RESULTS` and `PLAYBACK_ERROR` echo, so a late reply is
never taken for a retry's. Results come back one per room, keyed by its own IP.

- **The plan** (`services/regroup.rs`, pure): an exact Sonos group plays through its coordinator and
  nothing moves; a running cast keeps its coordinator (an add or a resume); otherwise a group made
  only of chosen rooms leads, then a chosen member, then the first chosen room. Satellites fold into
  their room and are never named. Each moved room records its old group (`OldGroup`) on its
  playback session, in memory only.
- **The engine** (`StreamCoordinator::start_rooms`) holds one companion-wide regroup lock
  (`SyncGroupManager`), reads the grouping fresh from a speaker rather than trusting the GENA cache,
  and starts the coordinator first (standalone if it must leave its group, then its start level,
  then play). Every other room goes standalone, gets its start level, then joins with
  `x-rincon:`, so no coordinator that still has members is ever told to join. A room whose join
  fails is put back at once; the others play on.
- **Where a room is, it says itself**: a room knows of its own move at once, while another speaker
  can list it where it was for many seconds (13 s, 2026-12-30). So before the plan is made, the
  chosen rooms and the rooms listed with one are asked too, all at once, and each is placed where it
  says it is (`as_rooms_say`). One that does not answer within 0.5 s stays where the list has it,
  unless a room that did says the two moved together. Over port 1443 a room's word does not count
  when the leader it names denies it: there a room can say it is in a group whose leader does not
  have it, and then plays nothing. A known limit: when that room answers the first read, the list is
  its own, so it is still taken to be there and is shown as playing. Removing, stopping and taking in
  a room go by the same rule.
- **The guarded restore** (Stop, Remove, a failed join; `plan_restore`) reads the grouping again and
  sends a room back to its old partners' current coordinator with `rejoin_group`
  (`SetAVTransportURI` without Play, which the hardware plays on its own). Stop and Remove put back
  only a room that is still in the cast's group; a follower that the read has elsewhere is asked
  itself. It is taken to be where a move of ours in the last 5 s put it only if it does not answer,
  if it is still with rooms of its cast and one of those leads (its leader was taken out in the
  app), or if Sonos moved it along in that time as the cast changed leader: it was told nothing, so
  it can trail that itself. A failed join asks no room, and no restore asks the old partners: they
  are taken to be where the read has them. Two whole groups merged for a cast are rebuilt from a
  fixed anchor. Nothing is put back after a source change or a takeover, and restores at shutdown
  get 3 s in all.
- **Regroups in the Sonos app**: a room reporting a track other than the one its session expects
  is a source change, and its session (with its followers') ends, unless the track still plays the
  cast: the cast's own stream, while playing (it leads its group now, as when the leader leaves or
  two rooms swap), or `x-rincon:` naming another room of the cast (it follows that one now). Then
  `SyncGroupManager::follow_regroup` rewrites the sessions to the new grouping, moving the old
  leader's followers with it, and the cast plays on with no event to clients. The old leader
  follows the new one if the topology puts it in its group; otherwise it left, and its session ends
  quietly (its own Stopped report reaches clients). A leader that joins a group outside the cast
  (`x-rincon:` naming another room) ends alone: Sonos hands the stream to a room it led, which
  reports it once the topology refresh subscribes it as a coordinator.
  The room given the stream plays on at the group's pace and asks for it from the byte after the
  audio it holds, so its connect burst is as long as it is behind the old leader
  (`handover_catch_up_ms` in `api/stream.rs`); the usual head start would leave it short for good.
- **A room added or taken out in the Sonos app**: after each topology read,
  `StreamCoordinator::follow_household` looks for rooms in a cast leader's group that the cast has no
  session for, and for rooms of a cast that the read has elsewhere. A second later each is asked
  where it is, as above; one that does not answer within 0.5 s waits for the next topology read. One
  that is in the group becomes a room of the cast, and clients hear `playbackStarted` for it. So a
  room the companion has just removed stays out, though its old leader can go on listing it. Nothing
  is sent to the room, and when the cast stops it stays in the group. A cast by an older client,
  which names a speaker for its whole group, gains no rooms. One that is elsewhere leaves the cast if
  it has stopped, as its own report may name no track, or if it follows a room outside the cast, as
  it reports nothing then. So a room that has just joined stays, though others list it where it was.
  Within 5 s of a move of ours one answer is not enough: the grouping is read again, and the room
  leaves only if it says so a second time, as its last STOPPED may be from the switch itself.
- **The extension**: the plan names the chosen rooms that leave their groups (`leaving`) and the
  unchosen rooms whose playing group's coordinator is chosen, whose music Sonos restarts from the
  top (`restarting`); the CastBar says both before Cast. `ADD_ROOMS` sends the new rooms the same
  way, and the master moves the cast's group by its volume.
- **An older companion** (no `regroup`) gets the chosen rooms' coordinators, each playing the stream
  on its own, so a chosen room plays with its whole group. Sending it a member's own IP would pull
  the member out of its group with nothing to put it back. An older extension's `syncSpeakers`
  request goes through the same engine, with the restore.

The extension keeps its own record of the casts for the popup. `lib/room-sets.ts` keeps Last cast
(the rooms the user cast to, with those added and without those removed) and the saved sets in
`chrome.storage.local` (never synced). `background/away-log.ts` keeps what happened while the
popup was shut in `chrome.storage.session`, and `background/toolbar-badge.ts` shows "!" on the
toolbar button for what needs a look.

Services emit through the `EventEmitter` trait. `BroadcastEventBridge` (`events/bridge.rs`) puts
events on the broadcast channel every WebSocket connection reads, and forwards them to an optional
external emitter, which the desktop shell uses for its window.

## Settings ownership

| Owner     | Settings                                                                                                                                 | Where they live                                                                                                  | When they take effect             |
| --------- | ---------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| Per cast  | Codec, bitrate, sample rate, channels, bit depth, smoothing (jitter buffer), low delay, frame size; rooms, video sync, start level limit | Stored by the extension, resolved by `lib/audio-resolver.ts`, sent in `HANDSHAKE` and `START_PLAYBACK`           | The cast they are sent with       |
| Companion | Speaker monitor, speaker head start, drift correction                                                                                    | `core::Config`, resolved by `companion_settings.rs`                                                              | Each speaker's next connection    |
| Companion | Port, advertised address, topology refresh, artwork, data directory, strict stream access                                                | The server's config (`apps/server/src/config.rs`); the desktop app uses core's defaults                          | Start-up                          |
| Client    | Companion address, theme, language, capture mode, keep tab audible, whether video sync controls show, dismissed notices                  | `chrome.storage.local` in the extension (`lib/settings.ts`); the desktop window keeps its theme in local storage | Immediately, for that client only |

Low delay is a setting of each app that adds a choice beside Cast, and the app keeps the last one. The
popup sends it with `START_CAST`, the desktop window with `start_app_cast`, and the Android app in
`HANDSHAKE`. Core decides once, as it creates the stream, whether the cast gets it; rooms added later
join that stream.

The three speaker settings can each come from a flag (server only), an environment variable, a file
or the default, in that order. `CompanionSettings::load` settles them once at start-up, records
where each came from and writes the result into `Config`; `admit` in `api/stream.rs` reads `Config`
once per connection. The companion tells clients what is in force (`companionAudio` in
`INITIAL_STATE`, then `companionAudioChanged`), and clients display it but cannot change it over the
WebSocket.

## The shells

Every shell calls `bootstrap_services*`, builds an `api::AppState` from the result, starts the
background tasks (GENA renewal, topology monitor, speaker monitor) on the general runtime and spawns
`start_server` on the `StreamingRuntime`, so the stream handler and its cadence run on the
high-priority threads.

**Desktop** (`apps/desktop/src-tauri/src/`). `lib.rs` builds the Tauri app, the log targets and the
tray. `api/mod.rs` wraps the bootstrapped services in its own `AppState`, installs
`TauriEventEmitter` (`tauri_emitter.rs`) as the bridge's external emitter and, on Windows, supplies
the WASAPI capture factory. Network services start only when the window calls
`start_network_services`, after the firewall notice in onboarding. `api/commands.rs` has the Tauri
commands the window calls, and `api/app_casts.rs` those that cast this computer's apps, whose
`AppCasts` the same `AppState` holds. `settings.rs` persists the three speaker settings as `settings.json` in
the app data directory; changing one applies it to `Config` and broadcasts `companionAudioChanged`.
The network address is auto-detected. The window (`apps/desktop/src/`) is Preact: views for
casting this computer's apps (only where that is offered), speakers, server and settings.

**Server** (`apps/server/src/`). `main.rs` parses flags and environment with clap, loads the YAML
config (`config.rs`), resolves the speaker settings, bootstraps with a `NetworkContext` built from
the configured address (or a detected one when none is set) and runs until a shutdown signal or
the HTTP server stops. It has no capture factory, so browser-wide capture is not offered.
Deployment files (Dockerfile, systemd unit, install scripts) sit beside it in `apps/server/`.

**Android** (`apps/android/`). `native/` builds the core as a library that `core/CoreHost.kt` starts
over JNI while a screen shows or a cast runs. It is set up as the server is, with one difference: a
token made at each launch locks `/ws` and the stream routes to the app itself. The app is the only
client. It captures what the phone plays (`cast/CaptureService.kt`) and sends PCM frames to `/ws` on
loopback (`cast/StreamSender.kt`); the speakers fetch the stream from the phone. Its README has the
rest.
