# Thaumic Cast for Android

Casts the whole phone's audio to a room, with no computer involved: the app runs `thaumic-core`
itself, over JNI, and the speakers fetch the stream from the phone.

- **Capture:** `MediaProjection` with `AudioPlaybackCapture`, excluding the app's own audio, in a
  foreground service (`cast/CaptureService.kt`). Android asks for consent at every cast.
- **Core:** `native/` builds `libthaumic_android.so` with cargo-ndk. `core/CoreHost.kt` starts it
  while a screen shows or a cast runs, and stops it 10 s after the last one goes.
- **Cast:** the app sends 20 ms PCM frames to core's `/ws` on loopback (`cast/StreamSender.kt`),
  locked to the app by a per-launch token.
- **UI:** one Compose screen (`ui/`), with the room picker, Cast or Stop, and during a cast the
  room's volume line (mute, slider and level, as the extension's), and a Quick Settings tile.
  One room at a time for now.
- **System controls:** the cast's one notification is its media card (`cast/CastMediaSession.kt`),
  with Stop. The volume keys and the volume panel move the room's Sonos level, 2 a press, once
  core has reported it, and a level change from any of them unmutes a muted room, as the screen's
  line does (`cast/CastVolume.kt`, which the line and its mute share). The rooms are media routes
  (`routes/RoomRouteProvider.kt`) in Thaumic's own output switcher, opened from the card during a
  cast: choosing a room moves the cast there. A cast starts from the screen or the tile (a long
  press on the tile opens the screen to choose a room). Android lists the rooms in no other
  app's switcher.

The package and application id are `com.thaumiccast.android`. Requires Android 10 (API 29) or
later.

## Generated sources

Do not edit these by hand. Change the source, run the script, and commit the output.

| Output                                                                      | Source                                                       | Script                       |
| --------------------------------------------------------------------------- | ------------------------------------------------------------ | ---------------------------- |
| `ui/theme/Tokens.kt`, `res/values*/ds_colors.xml`, `res/font/`, the licence | `packages/ui/scripts/tokens.table.ts`                        | `scripts/compose-tokens.ts`  |
| `Words.kt`, `res/values/words.xml`                                          | `apps/extension/src/locales` (listed keys), `locales/` (all) | `scripts/android-strings.ts` |

```sh
bun apps/android/scripts/compose-tokens.ts     # needs fontTools with brotli, for the font
bun apps/android/scripts/android-strings.ts
bun apps/android/scripts/compose-tokens.ts --check && bun apps/android/scripts/android-strings.ts --check
bun test apps/android/scripts
```

A word the phone shares with the extension is listed in `SHARED_KEYS` in `android-strings.ts`; a
word only the phone says goes in `locales/en.json`. `--check` also fails when a word is used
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

Open Thaumic Cast, allow Local network (Android 17), choose a room and press Cast. The phone and
the speakers must be on the same Wi-Fi, with no VPN routing the speakers' subnet.
