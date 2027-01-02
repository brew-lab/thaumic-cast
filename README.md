<p align="center">
  <a href="https://www.thaumiccast.com/download/">Download</a> · <a href="https://www.thaumiccast.com/docs/">Docs</a> · <a href="#quick-start">Quick start</a> · <a href="#development">Development</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/mark-dark.svg" />
    <img src="docs/assets/mark-light.svg" width="160" alt="Thaumic Cast logo" />
  </picture>
</p>

<h1 align="center">Thaumic Cast</h1>

<h3 align="center">
  Plays a browser tab, an app or an Android phone on your Sonos speakers, over your own network. Private,
  local, and entirely your problem.
</h3>

| What you want to hear    | What it takes                     | Start here                                                                                     |
| ------------------------ | --------------------------------- | ---------------------------------------------------------------------------------------------- |
| A **browser tab**        | The desktop app and the extension | [Cast a browser tab](#cast-a-browser-tab)                                                      |
| An **app on a computer** | The desktop app alone             | [Cast an app](#cast-an-app-from-a-computer)                                                    |
| An **Android phone**     | One app, and no computer          | [Get it on Google Play](https://play.google.com/store/apps/details?id=com.thaumiccast.android) |

A Sonos speaker will play almost anything, provided fetching it was the speaker's idea. Thaumic Cast arranges for your
audio to be the speaker's idea. It does so over your own network and nobody else's. There is no account, because there
is nobody to have an account with.

## Quick start

### Cast a browser tab

For Chrome, Edge, Brave and others built on Chrome, on Windows, macOS or Linux.

1. Download and run the **desktop app** from the [download page](https://www.thaumiccast.com/download/). It finds the
   speakers and serves them the audio.
2. Install the **extension** from the [Chrome Web Store](https://chromewebstore.google.com/detail/thaumic-cast/hpemmkbecklfacogdidaoncjmfadgedm),
   or load the zip from the [download page](https://www.thaumiccast.com/download/#step-ext) via `chrome://extensions` →
   Developer mode → **Load unpacked**.
3. Open a tab that is playing something, click the extension, and choose a room or several under **Cast to**. Then
   press the button, which counts them: **Cast to 2 rooms**.[^1]

For the sort of computer that is kept in a cupboard and visited twice a year, run
[Thaumic Cast Server](https://www.thaumiccast.com/docs/run-thaumic-cast-server/) in place of the desktop app: the same
machinery with the window taken off. It runs on Linux, a NAS included, or in a Docker image you build yourself.

### Cast an app from a computer

The desktop app does this alone, with no extension, on Windows 11, macOS 15 or later, or Linux.

1. Download and run the **desktop app** from the [download page](https://www.thaumiccast.com/download/), and open its
   **Cast** page.
2. Press play in the app, pick it from **Choose an app**, and choose a room or several under **Cast to**. Then press the
   button. The rooms hear everything the app plays; a browser goes with all its tabs.

The computer plays along, a little ahead of the rooms. A switch on the **Cast** page stops that. On a Mac it
silences only the apps being cast; elsewhere, every other program too. The first time, a Mac asks whether Thaumic Cast
may record system audio, and the answer is yes. Some apps do not let their sound be taken; those cannot be cast.

> [!NOTE]
> The speakers fetch the audio from your computer, so its firewall has to let them in: see
> [Firewall and ports](https://www.thaumiccast.com/docs/firewall-and-ports/). The desktop app is not signed yet, and
> macOS and Windows will each say so in their own way. Check that your copy came from the download page, then let it
> through. Windows 11 with Smart App Control on blocks it outright.

### Cast an Android phone

For Android 10 or later.

1. Install the app from
   [Google Play](https://play.google.com/store/apps/details?id=com.thaumiccast.android). The same app is an **APK** on
   the [download page](https://www.thaumiccast.com/download/#android); for that one, Android asks you to allow
   installs from your browser first.
2. Open the app, choose a room or several under **Cast to**, and tap the button. Android asks at every cast whether
   the app may share the screen; only the sound is sent. The first time, it also asks about the microphone, which the
   app never listens to. The phone is muted while it casts, unless you turn that off in **Settings**.

[Install on Android](https://www.thaumiccast.com/docs/install-on-android/) has the rest.

## What it does

- Sends different tabs and apps to different rooms: jazz in the kitchen, “focus noise” in the office, and neither
  room need know about the other.
- Keeps the audio in the house. It goes from your computer or phone to your speakers, and that is the whole of the
  journey.
- Works with whatever plays: YouTube Music, the Spotify web player, Bandcamp, web radio, or any app that lets
  its sound be taken. Thaumic Cast is not particular about what the audio is, only about where it is going.
- Plays with less of a delay if you ask, for watching video. **Low delay (experimental)** is off until you turn it on
  in Settings. The price is that the speakers cut out more easily when the Wi-Fi stalls.
- Works with the Sonos app's **UPnP** switch on or off. Two things still need it on: FLAC casts, and speakers with
  Sonos's **Authentication** switched on.

## Documentation

- [Docs](https://www.thaumiccast.com/docs/) and [Privacy policy](PRIVACY.md)
- [Architecture overview](docs/ARCHITECTURE.md), [Core library](packages/thaumic-core/README.md)
- [Thaumic Cast Server](apps/server/README.md), [Android app](apps/android/README.md)

## Development

You need [Rust](https://rustup.rs/) (latest stable) and [Bun](https://bun.sh/) 1.0+. The Android app needs a JDK,
the Android SDK and NDK, and cargo-ndk as well.

```bash
bun install                                    # install dependencies
bun run dev:desktop                            # run the desktop app in development
bun run build:extension                        # build the extension
cargo build --release -p thaumic-server        # build Thaumic Cast Server
(cd apps/android && ./gradlew assembleDebug)   # build the Android app
```

| Package                    | Description                                             |
| -------------------------- | ------------------------------------------------------- |
| `apps/desktop`             | Tauri + Rust + Preact desktop application               |
| `apps/extension`           | Chrome Extension (MV3) with AudioWorklet + WebCodecs    |
| `apps/server`              | Thaumic Cast Server, for NAS/Docker                     |
| `apps/android`             | Kotlin + Compose Android app, with the core embedded    |
| `packages/thaumic-core`    | Core Rust library shared by desktop, server and Android |
| `packages/thaumic-capture` | Audio capture on the computer, for the desktop app      |
| `apps/wasapi-capture`      | Diagnostic CLI for `thaumic-capture`, not shipped       |
| `packages/protocol`        | TypeScript types for WebSocket protocol                 |
| `packages/shared`          | Shared TypeScript utilities (logger)                    |
| `packages/ui`              | Shared Preact components and design system              |

## License

This project is licensed under the [GNU Affero General Public License v3.0](LICENSE).

[^1]: The speakers play a little behind whatever you cast. Songs do not mind. Films mind very much, which is what video sync is for, in a browser tab.
