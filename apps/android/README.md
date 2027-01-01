# Thaumic Cast for Android

Casts the whole phone's audio to a room, with no computer involved: the app runs `thaumic-core`
itself, over JNI, and the speakers fetch the stream from the phone.

- **Capture:** `MediaProjection` with `AudioPlaybackCapture`, excluding the app's own audio, in a
  foreground service (`cast/CaptureService.kt`). Android asks for consent at every cast.
- **Core:** `native/` builds `libthaumic_android.so` with cargo-ndk. `core/CoreHost.kt` starts it
  while a screen shows or a cast runs, and stops it soon after the last one goes: once the
  speakers have had time for their last reports of a cast, and while Android still lets it tell them.
- **Cast:** the app sends 20 ms PCM frames to core's `/ws` on loopback (`cast/StreamSender.kt`),
  locked to the app by a per-launch token.
- **UI:** one Compose screen (`ui/`) and a Quick Settings tile. Before a cast, the room picker
  chooses any number of rooms (as the extension's checkbox rows do), each with a slider for the
  level it starts at, kept for that cast only (`cast/StartLevels.kt`). The line above Cast says
  what the cast does to its rooms (`rooms/CastPlan.kt`), and Cast reads "Cast to 2 rooms". With
  low delay turned on in Settings, a bolt joined to Cast chooses it for each cast
  (`ui/LowDelayButton.kt`); the last choice is kept, and the tile's casts have it too. A room
  is "In use" while something other than this phone's cast plays there, once that has held for half a
  second (`rooms/TransportStates.kt`). During a cast, the cast's rooms as the extension's
  open cast tile shows them (`ui/GroupVolume.kt`): one room is its volume line (mute, slider and
  level); two or more are a master line for the whole cast, then a fold of the rooms, each with
  its own line and Remove (with Undo). "Add a room" adds the other rooms, which show "Joining…"
  until they play. The tile casts to the last set of rooms.
- **Several rooms:** one cast, one stream: core plays the rooms as one Sonos group of their own.
  A room joins with another `START_PLAYBACK` naming it and leaves with `STOP_PLAYBACK_SPEAKER`;
  each call's own answer says which rooms joined (`cast/RoomSet.kt`). A room that stops playing
  leaves the cast, which carries on until its last room stops. With the app out of sight, a quiet
  notification says a room left (`cast/RoomLeftNotice.kt`), if notifications are allowed: the
  app never asks for them.
- **The phone while it casts:** muted from the first room that plays until the cast ends, with a
  switch in Settings (`cast/PhoneMute.kt`). Only our own mute is undone, and a phone turned up
  during the cast stays so. Until a cast has captured any sound, the screen says there is none:
  nothing is playing, or its app does not allow capture.
- **System controls:** the cast's own notification is its media card (`cast/CastMediaSession.kt`),
  naming the rooms, with Stop. The volume keys and the volume panel move the cast's level, 2 a
  press, once core has reported it: the room's own Sonos level, or with several rooms the mean of
  theirs, set as one Sonos group. A level change from any of them unmutes, as the screen's line
  does (`cast/CastVolume.kt`, which the lines and their mutes share). The rooms are media routes
  (`routes/RoomRouteProvider.kt`) in Thaumic's own output switcher, opened from the card during a
  cast: each of the cast's rooms has its own volume, and tapping another room plays the cast
  there only. From Android 14 the switcher also adds rooms to the cast and removes them. A cast
  starts from the screen or the tile (a long press on the tile opens the screen to choose rooms).
  Android lists the rooms in no other app's switcher.

The package and application id are `com.thaumiccast.android`. Requires Android 10 (API 29) or
later.

## Generated sources

Do not edit these by hand. Change the source, run the script, and commit the output.

| Output                                                                      | Source                                                                          | Script                       |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------- | ---------------------------- |
| `ui/theme/Tokens.kt`, `res/values*/ds_colors.xml`, `res/font/`, the licence | `packages/ui/scripts/tokens.table.ts`                                           | `scripts/compose-tokens.ts`  |
| `Words.kt`, `res/values/words.xml`                                          | the extension's and desktop app's `src/locales` (listed keys), `locales/` (all) | `scripts/android-strings.ts` |

```sh
bun apps/android/scripts/compose-tokens.ts     # needs fontTools with brotli, for the font
bun apps/android/scripts/android-strings.ts
bun apps/android/scripts/compose-tokens.ts --check && bun apps/android/scripts/android-strings.ts --check
bun test apps/android/scripts
```

A word the phone shares with the extension is listed in `SHARED_KEYS` in `android-strings.ts`, and
one it shares with the desktop app in `DESKTOP_KEYS`; a word only the phone says goes in
`locales/en.json`. `--check` also fails when a word is used
nowhere in the app.

## Build

You need JDK 17 or later, the Android SDK (platform 37.1) and NDK `30.0.16248370`, Rust with the
`aarch64-linux-android` target, and cargo-ndk.

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
export ANDROID_HOME=~/Android/Sdk   # or put sdk.dir in apps/android/local.properties

cd apps/android
./gradlew assembleDebug             # app/build/outputs/apk/debug/app-debug.apk
./gradlew lint testDebugUnitTest
./gradlew assembleRelease           # minified with R8; signing: CONTRIBUTING.md, Building
```

The Gradle build runs cargo-ndk itself, with the workspace's `android-dev` profile (debug) or
`android` profile (release); both unwind, so a Rust panic becomes a Java exception. The APK
carries arm64-v8a only; `-Pthaumic.abis=arm64-v8a,x86_64` adds the emulator's ABI.

Core and the Gradle build are heavy: on a small machine, cap them, for example
`systemd-run --user --scope -p MemoryMax=10G -- ./gradlew --max-workers=4 assembleDebug`.

## Run

```sh
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb logcat -s Thaumic thaumic   # the app's log, and core's
```

Open Thaumic Cast, allow Local network (Android 17), choose one or more rooms and press Cast. The phone and
the speakers must be on the same Wi-Fi, with no VPN routing the speakers' subnet.
