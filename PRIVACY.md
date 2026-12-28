# Privacy Policy

Thaumic Cast is designed to be self-hosted and local-first. The extension runs in your browser and talks to the Thaumic
Cast companion app (Desktop app or headless server) that you run. The Android app needs no companion: it carries its
own, and runs it on your phone.

Thaumic Cast is made by Brew Studio Pte. Ltd. ([thisisbrew.com](https://thisisbrew.com/)). This policy covers the browser
extension, the desktop app, the headless server and the Android app.

## The short version

We are not interested in your data. We would not know where to put it if we had it.

Thaumic Cast does not send your audio or usage data to any servers we operate. The extension sends your audio only to
the Thaumic Cast companion app you run, and the companion serves it to the Sonos devices on your local network. The
extension also loads the artwork a page shows, from the address the page gives. The desktop app
can also cast an app on your computer by itself, and serves that audio in the same way. The Android app
stays on your local network, where your Sonos devices are.

There is no cloud. If you see one, it is probably weather.

## What data the extension processes

To provide its single purpose (streaming tab audio to Sonos via your local companion app), the extension processes:

- Tab audio you choose to cast (captured through the browser’s tab capture API).
- The audio of the whole browser, every tab included, if you turn on “Browser-wide capture”. The desktop app then takes
  the sound from Windows, on the same computer, for as long as the cast runs.
- Basic tab information used for display and media identification (for example: tab URL/hostname, page title, favicon
  URL).
- Media metadata from the page when available (for example: track title/artist) to show in the extension UI, in the
  desktop app's window and on Sonos.
  The extension reads this on the pages you open whether or not you cast them. It sends it to your companion only for a
  tab you cast.

If you turn on “Video sync”, your browser asks whether the extension may have access to every site. Video sync works
inside each site’s own player, where it changes when the sound is played. It is off until you turn it on, and you can
take the permission back in your browser’s settings.

## What data the extension stores

The extension stores settings and state to function across sessions, such as:

- Your configured local server URL (for example, a different port).
- The rooms you last cast to, the sets of rooms you save, with the names you give them, and onboarding progress.
- Audio quality settings and codec capability cache.
- The video sync adjustment you set for each speaker.
- The notices you have dismissed.
- Until you close the browser: what your open tabs say they are playing, your speakers and what they are doing, the
  last few things that happened to your casts, and the colours worked out from artwork.

This data is stored locally on your device in the browser’s extension storage.

## Where data goes

- The extension connects only to your companion app: by default on your machine (`http://localhost`), or, if you
  point it at a companion elsewhere on your network, only at the address you entered and explicitly allowed through
  your browser's permission prompt.
- The extension streams audio and related control/metadata messages to that companion app over a local connection.
- From there, the audio and the title, artist and site of what is playing go to your Sonos speakers on your local
  network. This policy does not cover what Sonos does with them.
- The desktop app shows the title, artist and site of every cast in its window, to whoever uses that computer.
- To show and colour the tab or cast in the popup, the extension loads the artwork the page itself gives (for example,
  the cover a music site displays, or the site’s icon), from the address the page gave it. Whoever runs that address
  sees a request for a picture, as they do when the page loads it.
- The audio, and the names of what is playing, are not encrypted on their way across your network. Cast on a network
  you trust.

In plain terms, your audio does not go to us. It goes from your tab or app to your machine to your speakers, and
stays inside your local network.

## The desktop app and Thaumic Cast Server

On Windows 11, macOS 15 or later, and Linux, the desktop app can cast an app on the same computer, without the
extension. To do that, it processes:

- The names, icons and window titles of the apps that are open or playing, so that you can choose one.
- The audio of the app you choose, from every window and tab it has and from anything it runs, from when you press Cast
  until the cast ends. It does not use the microphone. macOS asks for this under “Screen & System Audio Recording”;
  only the sound is taken, never the screen.
- The name of that app, to show in the window, on Sonos, and in the extension in a browser on the same computer.

The server cannot do this.

The companion holds the audio in memory only for as long as it takes to play, and does not record it. It keeps, on the
computer it runs on:

- Its settings, any speakers you added by their address, and the addresses of the speakers it last found.
- In the desktop app: the app and the rooms you last cast, and “Start no louder than”. If you choose “Mute this computer
  while casting”, also which sound output it muted, until it has given the sound back.
- A log of its own work, to help when something goes wrong. It includes the names and addresses of your speakers, the
  name of the computer it runs on, and the addresses of computers that connect to it or cast to the same speakers. It
  can name your browser, or an app that could not be cast, but not what you play. Of anything else that takes over a
  speaker, it notes at most the kind, such as Spotify or the TV. The desktop app keeps the log in a few files of limited
  size and deletes the oldest; files from earlier versions may still name what you cast. The server writes it to its
  output, and the system it runs on decides how long that is kept. Set to debug or trace, the server's log does name
  what you cast and what takes over a speaker.

The companion does not send us the log, or anything else.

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

- Its settings ("Start no louder than", "Mute this phone while casting" and the speaker head start).
- Whether it muted the phone, until it has given the sound back.
- The sets of rooms you save, with the names you give them.
- The rooms you last cast to, so the next cast and the Quick Settings tile can use them.
- Any speakers you added by their address, and the addresses of the speakers it last found, so it can find them again
  when the network is slow to answer.
- Which first-run steps, offers and permission questions you have already answered.

Your settings, saved sets and added speakers stay until you change or remove them; the rest is replaced as you use the
app. Clearing the app's storage or uninstalling it deletes all of it. The app turns off Android backup, so none of this
is copied to a cloud backup or to a new phone.

The app also writes a log of its own work to Android's system log, which Android clears as it fills up. It includes the
names and addresses of your speakers, but not what you play.

## What data we collect

We do not operate a cloud service for Thaumic Cast. We do not collect or receive your audio, browsing history, or media
metadata on our servers.

The extension, the desktop app, the server and the Android app:

- Have no accounts, no ads and no trackers: no analytics or advertising code of any kind.
- Do not sell user data.
- Do not transmit your data to third-party services, or to us.

The extension connects only to the companion app you run, and to the address of the artwork a page gives. The companion
and the Android app connect only to your local network, to find your speakers and play on them.

## Contact

For privacy questions or requests, write to [support@thaumiccast.com](mailto:support@thaumiccast.com). GitHub Issues work
too, but they are public: https://github.com/brew-lab/thaumic-cast/issues

For security vulnerabilities, see `SECURITY.md`.

## Changes

If this policy changes, we will update this file in the repository.
