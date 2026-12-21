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
  Plays what your browser or phone is playing on your Sonos speakers, over your own network. Private, local, and
  entirely your problem.
</h3>

A Sonos speaker will play almost anything, provided fetching it was the speaker's idea. Thaumic Cast arranges for your
audio to be the speaker's idea. It does so over your own network and nobody else's. There is no account, because there
is nobody to have an account with.

## Quick start

There are two ways in. On a computer, the extension lives in your browser (Chrome, Edge, Brave and others built on
Chrome) and is where you press Cast, and the desktop app finds the speakers and serves them the audio. On an Android
phone, one app does all of it, and no computer need be involved or even switched on.

**On a computer**

1. Download and run the **desktop app** from the [download page](https://www.thaumiccast.com/download/). For the sort
   of computer that is kept in a cupboard and visited twice a year, run
   [Thaumic Cast Server](https://www.thaumiccast.com/docs/run-thaumic-cast-server/) instead: the same machinery with
   the window taken off.
2. Install the **extension** from the [Chrome Web Store](https://chromewebstore.google.com/detail/thaumic-cast/hpemmkbecklfacogdidaoncjmfadgedm),
   or load the zip from the [download page](https://www.thaumiccast.com/download/#step-ext) via `chrome://extensions` →
   Developer mode → **Load unpacked**.
3. Open a tab that is playing something, click the extension, choose a room or several, and press **Cast**.[^1]

**On an Android phone** (Android 10 or later)

1. Download the **APK** from the [download page](https://www.thaumiccast.com/download/) and install it. It comes
   from there rather than the Play Store, so Android asks you to allow installs from your browser first.
2. Open the app, choose a room or several, and tap **Cast**. Android asks at every cast whether the app may share
   the screen; only the sound is sent.

Some apps refuse to be captured, and Android takes their side.
[Install on Android](https://www.thaumiccast.com/docs/install-on-android/) has the rest.

> [!NOTE]
> The speakers fetch the audio from your computer, so its firewall has to let them in: see
> [Firewall and ports](https://www.thaumiccast.com/docs/firewall-and-ports/). The desktop app is not signed yet, and
> macOS and Windows will each say so in their own way. Check that your copy came from the download page, then let it
> through.

## What it does

- Casts a browser tab, or what an Android phone is playing, to Sonos speakers on your own network.
- Sends different tabs to different rooms: jazz in the kitchen, “focus noise” in the office, and neither room need
  know about the other.
- Keeps the audio in the house. It goes from your computer or phone to your speakers, and that is the whole of the
  journey.
- Runs as the desktop app, as Thaumic Cast Server on a NAS or in Docker, or as the Android app, which needs no
  computer at all.
- Works with whatever plays: YouTube Music, the Spotify web player, Bandcamp, web radio, or any app on the phone
  that allows it. Thaumic Cast is not particular about what the audio is, only about where it is going.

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

| Package                 | Description                                             |
| ----------------------- | ------------------------------------------------------- |
| `apps/desktop`          | Tauri + Rust + Preact desktop application               |
| `apps/extension`        | Chrome Extension (MV3) with AudioWorklet + WebCodecs    |
| `apps/server`           | Thaumic Cast Server, for NAS/Docker                     |
| `apps/android`          | Kotlin + Compose Android app, with the core embedded    |
| `packages/thaumic-core` | Core Rust library shared by desktop, server and Android |
| `packages/protocol`     | TypeScript types for WebSocket protocol                 |
| `packages/shared`       | Shared TypeScript utilities (logger)                    |
| `packages/ui`           | Shared Preact components and design system              |

## License

This project is licensed under the [GNU Affero General Public License v3.0](LICENSE).

[^1]: The speakers play a little behind the browser. Songs do not mind. Films mind very much, which is what video sync is for.
