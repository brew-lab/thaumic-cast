# Privacy Policy

Thaumic Cast is designed to be self-hosted and local-first. The extension runs in your browser and talks to the Thaumic
Cast companion app (Desktop app or headless server) that you run. The Android app needs no companion: it carries its
own, and runs it on your phone.

Thaumic Cast is made by Brew Studio Pte. Ltd. ([thisisbrew.com](https://thisisbrew.com/)). This policy covers the browser
extension, the desktop app, the headless server and the Android app.

## The short version

We are not interested in your data. We would not know where to put it if we had it.

Thaumic Cast does not send your audio or usage data to any servers we operate. The extension talks only to the local
Thaumic Cast companion app on your machine and the Sonos devices on your local network. The Android app stays on your
local network, where your Sonos devices are.

There is no cloud. If you see one, it is probably weather.

## What data the extension processes

To provide its single purpose (streaming tab audio to Sonos via your local companion app), the extension processes:

- Tab audio you choose to cast (captured through the browser’s tab capture API).
- Basic tab information used for display and media identification (for example: tab URL/hostname, page title, favicon
  URL).
- Media metadata from the page when available (for example: track title/artist) to show in the extension UI and on Sonos.

## What data the extension stores

The extension stores settings and state to function across sessions, such as:

- Your configured local server URL (for example, a different port).
- Speaker/group selection and onboarding progress.
- Audio quality settings and codec capability cache.

This data is stored locally on your device in the browser’s extension storage.

## Where data goes

- The extension connects only to your companion app: by default on your machine (`http://localhost`), or, if you
  point it at a companion elsewhere on your network, only at the address you entered and explicitly allowed through
  your browser's permission prompt.
- The extension streams audio and related control/metadata messages to that companion app over a local connection.
- From there, audio is streamed to your Sonos speakers on your local network.
- To colour the cast card in the popup, the extension loads the artwork the page itself shows (for example, the cover
  a music site displays), from the address the page gave it. It sends nothing of yours with that request, and keeps
  only the colour it works out, on your device.

In plain terms, your audio does not go to us. It goes from your tab to your machine to your speakers, and stays inside
your local network.

## The Android app

The Android app casts the sound your phone is playing to your Sonos speakers. To do that, it asks for:

- **Audio capture.** When you start a cast, Android asks whether the app may capture what your phone plays (the
  system's screen-capture prompt; the app takes only the sound, never the screen). It captures what other apps play,
  such as music, videos and games, for as long as the cast runs, even with the app in the background. It does not
  capture calls, alarms, its own sounds or apps that ask not to be captured. Android also requires the microphone
  permission for this kind of capture; the app never listens to the microphone.
- **Local network** (Android 17 and later). To find your speakers and reach them on your Wi-Fi.

It does not ask for permission to send notifications. While you cast, Android shows the cast's media controls, which name
the rooms and have a Stop button. If notifications are on for the app, it also tells you when a room leaves a cast while
the app is out of sight. Android 13 and later leave them off until you turn them on in Android's settings.

Where your audio goes: the app runs the companion on your phone, and your speakers fetch the audio from it over your
local network. It goes from your phone to your speakers and nowhere else. The app does not record it: the audio is held in
memory only for as long as it takes to play.

Sonos speakers fetch the audio over plain HTTP, so it is not encrypted on its way across your network. Cast on a network
you trust.

What the app keeps, on your phone only:

- Its settings ("Start no louder than" and the speaker head start).
- The sets of rooms you save, with the names you give them.
- The rooms you last cast to, so the next cast and the Quick Settings tile can use them.
- Any speakers you added by their address, and the addresses of the speakers it last found, so it can find them again
  when the network is slow to answer.
- Which first-run steps, offers and permission questions you have already answered.

Your settings, saved sets and added speakers stay until you change or remove them; the rest is replaced as you use the
app. Clearing the app's storage or uninstalling it deletes all of it. The app turns off Android backup, so none of this
is copied to a cloud backup or to a new phone.

## What data we collect

We do not operate a cloud service for Thaumic Cast. We do not collect or receive your audio, browsing history, or media
metadata on our servers.

The extension and the Android app:

- Have no accounts, no ads and no trackers: no analytics or advertising code of any kind.
- Do not sell user data.
- Do not transmit your data to third-party services, or to us.

The extension connects only to the companion app you run, and to the address of artwork the page you cast is already
showing. The Android app connects only to your local network, to find your speakers and play on them.

## Contact

For privacy questions or requests, write to [support@thaumiccast.com](mailto:support@thaumiccast.com). GitHub Issues work
too, but they are public: https://github.com/brew-lab/thaumic-cast/issues

For security vulnerabilities, see `SECURITY.md`.

## Changes

If this policy changes, we will update this file in the repository.
