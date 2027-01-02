# @thaumic-cast/desktop

## 0.16.0

### Minor Changes

- [#563](https://github.com/brew-lab/thaumic-cast/pull/563) [`bf1ec89`](https://github.com/brew-lab/thaumic-cast/commit/bf1ec89e53f001a7f535c2195f339ef67361eac5) Thanks [@skezo](https://github.com/skezo)! - feat(extension): try casts with less delay

  You can now cast with less delay, so that when you watch video, the sound keeps closer to the picture. Turn on Low delay (experimental) in the extension's settings under Finer points, or in the desktop app's settings under Casting. It is off until you do.

  There is then a button with a lightning bolt at the end of Cast. While it is filled, the next cast has low delay; press it before you cast music. The line above Cast says it too, and the bolt stays with the cast while it plays. Your last choice is kept.

  - The price: speakers cut out more easily when the Wi-Fi stalls, and there may be a short skip or pause in the first minute. The warnings about a speaker about to cut out do not cover these casts.
  - It needs a stereo PCM cast, which is what Luxurious sends, and the desktop app or server from this release with clock drift correction on.
  - It works together with video sync. The sound is late for about the first minute, until the popup says "In step". Fine-tune is kept apart for low-delay casts and starts at no adjustment.
  - It has been tried on a Play:1, a stereo pair, a group and a Playbar. If you try it on something else, tell us how it went.

- [#534](https://github.com/brew-lab/thaumic-cast/pull/534) [`ebc3f2f`](https://github.com/brew-lab/thaumic-cast/commit/ebc3f2fad29121832f2ef5091504aac427e2c819) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): show what is casting where

  - Each casting room on the Rooms page now shows what plays there: the title, artist and site of a browser's cast, or the name and icon of an app.
  - On the Cast page, a room already in use names the cast that has it.
  - The popup now names an app that this computer is casting to a room. Browsers on other devices are not told which app it is.
  - If you take the only room of a cast, both apps say "The cast in Kitchen ends."

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - feat(ui): always say above Cast what the cast will do

  - Once a room is chosen there is always a line above the Cast button, and above Add. It says "Plays in Kitchen." when there is nothing else to say. The line used to come and go as other people used the speakers, and the button could move just as you pressed it.
  - The Android app now warns you when a room will stop what it is playing, and when music in another room will start again from the top.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - feat(ui): keep the room list still, and show whole room names

  - The list of rooms no longer jumps when someone else starts or stops playing on a speaker. Each room has a line under its name that is always there. It shows how loud the room is now, and "In use" when something else is playing in it.
  - Long room names are no longer cut off after one line. They wrap, up to three lines.
  - Once you choose a room, its line also shows the volume the cast will start it at when that is not the volume it has now: "41 → 30". In the extension and the desktop app, the arrow at the end of the row changes it.
  - A room in one of your casts says "Casting:" and what is playing. A room that somebody else is casting to now says "In use", like any other music.

### Patch Changes

- [#580](https://github.com/brew-lab/thaumic-cast/pull/580) [`b12afc3`](https://github.com/brew-lab/thaumic-cast/commit/b12afc39c810f4cf4191494d3e6025bd306b0310) Thanks [@skezo](https://github.com/skezo)! - fix(core): put a room back into its group after a short cast

  - When a cast took a room out of a group you had made in the Sonos app and you stopped it soon after, the room could stay by itself. It now goes back to its group: the rooms it left are asked themselves who leads them.

- [#570](https://github.com/brew-lab/thaumic-cast/pull/570) [`e8cd4fc`](https://github.com/brew-lab/thaumic-cast/commit/e8cd4fc997b728c1f26e77a251ca5dbe0fd618d0) Thanks [@skezo](https://github.com/skezo)! - fix: draw the line over the popup's Cast bar, and a greyed-out slider's handle in one colour

- [#584](https://github.com/brew-lab/thaumic-cast/pull/584) [`7659c6b`](https://github.com/brew-lab/thaumic-cast/commit/7659c6b834f91bc514268b4c2e2d2becf4a77b83) Thanks [@skezo](https://github.com/skezo)! - fix: draw buttons at their true size on a scaled display, as tall as the controls beside them

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - fix(ui): make the rooms of a running cast easier to read

  - Long room names are shown whole here too, with "Joining…" or "May cut out" in plain words beside them.
  - A room that did not join says so once, on the line with Try again, and no longer beside its name as well.
  - The heading over the rooms lists their volumes only while the rooms are hidden.

- [#579](https://github.com/brew-lab/thaumic-cast/pull/579) [`6715601`](https://github.com/brew-lab/thaumic-cast/commit/67156013cb5ce781a065e2211b5f981c076d96c1) Thanks [@skezo](https://github.com/skezo)! - feat: make Cancel beside Cast and Add an X

  Cancel is now an X in an outlined box, which leaves more room for what Cast and Add say.

- [#529](https://github.com/brew-lab/thaumic-cast/pull/529) [`3941005`](https://github.com/brew-lab/thaumic-cast/commit/3941005dd73aeda9898ce2388f471a64303316a4) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show what is casting first when several tabs cast

  - While other tabs are casting, the popup opens on their casts, with the tab you are on in one short card under them. Press Cast this tab to choose its rooms.
  - A room that another tab is casting to now names that cast in the room list.
  - The popup now names the rooms a cast affects: "Kitchen leaves its cast." or "Kitchen stops what it is playing." It used to say that the whole cast would end, although it plays on in its other rooms.
  - Go to tab now brings the tab's window forward when the tab is in another window.
  - Cancel is off while a cast is starting, in the popup and in the desktop app, because it would not stop the cast.
  - A double-click now acts on one button only, in the popup and in the desktop app. Its second click could start a cast or tick a room that had just appeared under the pointer.
  - When a cast fails to start while Add a room is open, the desktop app now says so.
  - The line above Cast now also says that a room stops what it is playing when music in another room starts again.

- [#591](https://github.com/brew-lab/thaumic-cast/pull/591) [`c95c243`](https://github.com/brew-lab/thaumic-cast/commit/c95c24328b8d8b6df8071720c1e55d91ff8c5e8e) Thanks [@skezo](https://github.com/skezo)! - fix: in a Windows contrast theme, grey out the low delay button with Cast, and keep the list still when you choose a saved set

- [#599](https://github.com/brew-lab/thaumic-cast/pull/599) [`33708f3`](https://github.com/brew-lab/thaumic-cast/commit/33708f36a53a1454d20a299d9e3a1735351b4481) Thanks [@skezo](https://github.com/skezo)! - fix: in a Windows contrast theme, draw an edge round a dialog and an open list, so you can see where they end

- [#595](https://github.com/brew-lab/thaumic-cast/pull/595) [`ea3a2e2`](https://github.com/brew-lab/thaumic-cast/commit/ea3a2e28482aa7d1fe74cb03818002aa1b748997) Thanks [@skezo](https://github.com/skezo)! - fix: in a Windows contrast theme, show clearly what is on, off, ticked, busy or disabled, and draw a slider's track

- [#571](https://github.com/brew-lab/thaumic-cast/pull/571) [`67ecd6b`](https://github.com/brew-lab/thaumic-cast/commit/67ecd6ba32e2727e71045e0ae9a8a53d47be7348) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): remember the rooms you add to a cast

  - Last cast now keeps the rooms you add while a cast plays, and drops the ones you remove. It used to keep the rooms you had started with, also after a restart.
  - A room that did not join is no longer part of Last cast, unless it joins after all.
  - A room said not to have joined loses that note once it plays.

- [#564](https://github.com/brew-lab/thaumic-cast/pull/564) [`cd6e93e`](https://github.com/brew-lab/thaumic-cast/commit/cd6e93eadb8a61cd1c306f64feb307ba56d6791b) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): say when a change waits for the next cast

  Change Speaker monitoring, Speaker head start or Clock drift correction while a cast plays, and Settings now says that the cast keeps its settings and the change applies from the next one. The line goes once the settings match again, or the cast ends.

- [#605](https://github.com/brew-lab/thaumic-cast/pull/605) [`d9f2eea`](https://github.com/brew-lab/thaumic-cast/commit/d9f2eea9afe7f58bd0065f6f6db141f728efd547) Thanks [@skezo](https://github.com/skezo)! - fix: keep a dialog's two buttons side by side, except in a very narrow window

- [#590](https://github.com/brew-lab/thaumic-cast/pull/590) [`c386024`](https://github.com/brew-lab/thaumic-cast/commit/c386024c5b643b281a2bac4ba8dc213f730709df) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep playing when the leading room leaves and the speakers' message is lost

  With UPnP off, an AAC or MP3 cast to several rooms could go silent when you took its leading room out of the group in the Sonos app. It took a connection fault at that moment: the speakers' message about the change was lost, and the app then either looked up the rooms again first or could not reach the room that had taken over. The cast now plays on in the rooms that are left. So does a PCM cast whose leading room you took out while the app had lost its network.

- [#579](https://github.com/brew-lab/thaumic-cast/pull/579) [`7678b10`](https://github.com/brew-lab/thaumic-cast/commit/7678b1079738e1073f718e9656587846e55f2ef5) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep a hint with its button while the page scrolls

  On macOS 12 to 14, a hint that was open stayed where it was when the page scrolled under it.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`3569d96`](https://github.com/brew-lab/thaumic-cast/commit/3569d96ebd19f1364db95d231ae8a5149faed70c) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep a room "In use" from one track to the next

  When a speaker went on to its next track, the desktop app's Cast page and the Android app could show its room as free for a moment, and then as in use again. They now wait half a second before they believe it, as the extension does.

- [#576](https://github.com/brew-lab/thaumic-cast/pull/576) [`7922346`](https://github.com/brew-lab/thaumic-cast/commit/7922346aa42865d32b38b990051de710a356ce28) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep the start level you set for a room you add

  When you set a start level for a room in "Add a room", the level was forgotten as the cast ended, so the next cast could start that room quieter than you wanted. The room now comes back with its level, as the rooms you started with do.

- [#612](https://github.com/brew-lab/thaumic-cast/pull/612) [`eb0cad3`](https://github.com/brew-lab/thaumic-cast/commit/eb0cad348cbf8a410b45765ac2295a9d2de207ef) Thanks [@skezo](https://github.com/skezo)! - fix(core): leave a room alone that has just left the cast

  Stopping a cast just after a room had left it could silence what that room was playing, or pull it out of its new group, if the room had joined the cast only seconds before. The app now asks the room where it is first.

- [#607](https://github.com/brew-lab/thaumic-cast/pull/607) [`eefc604`](https://github.com/brew-lab/thaumic-cast/commit/eefc6040d3b06bf284cc625e235aff556cec463a) Thanks [@skezo](https://github.com/skezo)! - fix(core): drop a room that leaves a cast right after joining it

  A room that left a cast within five seconds of joining it could stay listed in the cast for up to half a minute. It now goes within a few seconds.

- [#556](https://github.com/brew-lab/thaumic-cast/pull/556) [`31d35af`](https://github.com/brew-lab/thaumic-cast/commit/31d35afc67fa40112ffcd24e9f67bdddc123592e) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop removing sound about six hours into a long cast

  A long uncompressed (PCM) cast is sent in parts of about six hours. When the speakers went on to the second part, the app could take a jump in the position they report for extra sound. It then slowly removed that much real sound, and with video sync on the picture went out of step. This could happen with speakers grouped before the cast, and now and then with any speaker while video sync was on.

- [#600](https://github.com/brew-lab/thaumic-cast/pull/600) [`5c7fa67`](https://github.com/brew-lab/thaumic-cast/commit/5c7fa67294f60e555bd989df99b598efb972a5ed) Thanks [@skezo](https://github.com/skezo)! - fix(core): notice a leading room that is lost before it starts to play

  A cast to several rooms could go silent and never end when its leading room lost power just before it began to play: right after the cast started, or right after Sonos gave it the lead because you took the old leading room out. Another room now takes the cast on, and with no room left the cast ends. It also ends, and says so, when the app loses its network at that moment. And with UPnP off, a room you have just taken out of the group in the Sonos app no longer gets the cast back when the room that took over is lost or removed.

- [#609](https://github.com/brew-lab/thaumic-cast/pull/609) [`2364ee5`](https://github.com/brew-lab/thaumic-cast/commit/2364ee58ba2648100bce45f7b19134a9db82f92e) Thanks [@skezo](https://github.com/skezo)! - fix(core): play on when the leading room is lost while paused

  If the leading room of a cast lost power while the cast was paused, pressing Play in the browser tab did nothing in any room. Another room now takes the cast on and plays it, and with no room left the cast ends and says so. And if you turn UPnP off during a cast and its room can't connect to this computer again, the cast now ends and says so, where before it stayed silent and looked as if it was still playing.

- [#568](https://github.com/brew-lab/thaumic-cast/pull/568) [`70d05d8`](https://github.com/brew-lab/thaumic-cast/commit/70d05d8d7e4987ff2c30b209923534a9e29e4045) Thanks [@skezo](https://github.com/skezo)! - fix: show in every part of Settings that a change waits for the next cast

  Change a setting while a cast plays, and the line that says it applies from the next cast now stays at the bottom of the window, whichever setting you changed.

  - In the extension it used to sit at the top of Audio, often well out of sight. It now speaks up for Video sync and Keep the tab awake as well.
  - In the desktop app, Casting now says that its settings are for apps cast from that window. The browser extension has settings of its own.

- [#524](https://github.com/brew-lab/thaumic-cast/pull/524) [`114151f`](https://github.com/brew-lab/thaumic-cast/commit/114151fbfae059cfebb274a8c10946ee4798bd65) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep what you cast out of the log

  The log named the title, artist and site of everything you cast, and the track or station of anything else that took over a speaker. It no longer does, unless you set the server's log to debug or trace. An app on your computer is named only when it could not be cast.

- [#582](https://github.com/brew-lab/thaumic-cast/pull/582) [`4a8bb9a`](https://github.com/brew-lab/thaumic-cast/commit/4a8bb9addb1f2ab931c06d7c3b5ba5cb3b416843) Thanks [@skezo](https://github.com/skezo)! - fix(core): show a room as free as soon as its cast stops

  - A room could go on reading "In use" for a minute or more after you stopped a cast to it, in every app. The speakers were late to say that they had stopped, as they were still trying to reach a Thaumic Cast app that had been closed. Each room is now asked itself once its cast ends.
  - The Android app now says goodbye to the speakers as soon as you leave it with no cast running. Android used to take it off the network first.
  - An app that closes just as its cast ends now hears the speakers out first. A report that found nobody there held up their reports to every other app.
  - An app that ends without a goodbye, in a crash or on a computer that goes to sleep, is forgotten by the speakers after 5 minutes instead of an hour.

- [#559](https://github.com/brew-lab/thaumic-cast/pull/559) [`42d9c71`](https://github.com/brew-lab/thaumic-cast/commit/42d9c712a6893c2e3650fc6d7fbcae9ba43f5a08) Thanks [@skezo](https://github.com/skezo)! - fix(core): play in every chosen room when you cast again at once

  - When you stopped a cast to several rooms and started it again within a few seconds, a room could stay silent although it was shown as playing. The speakers take a while to tell each other that a room has moved, so each room is now asked itself where it is.
  - A room you take off a cast no longer comes back by itself.
  - Rooms that were not grouped before a cast are no longer left grouped after it.
  - Pressing play in the tab soon after you cast no longer takes out a room that is playing.

- [#569](https://github.com/brew-lab/thaumic-cast/pull/569) [`b3ae3fe`](https://github.com/brew-lab/thaumic-cast/commit/b3ae3fef6a89bac014a747cb3af98872f0de8dad) Thanks [@skezo](https://github.com/skezo)! - fix: show in Settings when one setting stops another

  - **Extension:** Video sync is greyed out, and says why, when it cannot work: with browser-wide capture on, or with a Quality that is not PCM. Browser-wide capture now sits above the settings it switches off.
  - **Extension:** the note on Low delay also names speaker monitoring, which it needs as much as clock drift correction.
  - **Desktop app:** Speaker head start is a slider, as on Android, in steps of 250 ms. It is saved when you let go.
  - **Desktop app:** Check for updates is a row like the others in About.
  - **Both:** About links to the privacy policy.
  - "Start no louder than" in the extension is now saved when you let go as well, and not at every step on the way.

- [#562](https://github.com/brew-lab/thaumic-cast/pull/562) [`b4d59a6`](https://github.com/brew-lab/thaumic-cast/commit/b4d59a65d96da07f0b354f26963cf8da07dcdb68) Thanks [@skezo](https://github.com/skezo)! - fix(core): bring back the sound of an app that was silent at first on macOS 26

  On macOS 26, if you cast an app that was still silent and it stuttered, the cast could stay silent, even once the app played. The desktop app now brings the sound back, as it already did when a cast lost its sound partway through.

- [#523](https://github.com/brew-lab/thaumic-cast/pull/523) [`0734309`](https://github.com/brew-lab/thaumic-cast/commit/07343095a32c79dc5d78e4b177242f715e182057) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop reading a speaker's reply that is far too large

  The apps and the server now give up on a reply larger than 1 MB when they ask a speaker something. Something else on the network that answers in a speaker's place could otherwise make them run out of memory. A real speaker's replies are far smaller.

- [#518](https://github.com/brew-lab/thaumic-cast/pull/518) [`11ba694`](https://github.com/brew-lab/thaumic-cast/commit/11ba694c068065aac9d1c0e1b02eee3cefd129d3) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop cutting short holes into an app's sound on macOS 15

  When an app stuttered while it was being cast, the desktop app reset its capture to bring the sound back. macOS 26 needs that, but macOS 15 recovers without it, and most resets cost another moment of sound there. On macOS 15 it is now reset only if the sound has not recovered after three seconds.

- [#557](https://github.com/brew-lab/thaumic-cast/pull/557) [`4886d16`](https://github.com/brew-lab/thaumic-cast/commit/4886d167c0a750905910a8e13e6031fed52f2b21) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop): say no speaker answered only once the search has ended

  While the desktop app was still looking for speakers, for 5 to 8 seconds after its first start, the popup and the Rooms page already said that no speaker had answered, and told you to check them. They now say "Asking for rooms…" until the search has ended. The extension's introduction did the same, and it now also names the setting to switch on when the speakers refuse because Sonos UPnP is off. When speakers were found but do not reply, the desktop's Cast page no longer goes on asking, and its Rooms page no longer says that none were found.

- [#558](https://github.com/brew-lab/thaumic-cast/pull/558) [`beb289b`](https://github.com/brew-lab/thaumic-cast/commit/beb289b6bc74fdedf889506aed0c9e29543c7c3f) Thanks [@skezo](https://github.com/skezo)! - fix(core): tell the extension when "Stop all casts" ends its cast

  "Stop all casts" cut off every browser extension before it stopped the casts, so the popup could not say what had happened to yours. The extension now stays connected and says that the cast was stopped from the app. It says the same when you quit the app during a cast, and when a cast of the whole browser is stopped before it has begun.

- [#585](https://github.com/brew-lab/thaumic-cast/pull/585) [`1cec3d6`](https://github.com/brew-lab/thaumic-cast/commit/1cec3d6639350639c1397de164f152b6eacce6ce) Thanks [@skezo](https://github.com/skezo)! - fix: keep even space round a switch's thumb on a scaled display, and keep the thumb still when you press it with animations off

- [#560](https://github.com/brew-lab/thaumic-cast/pull/560) [`049d883`](https://github.com/brew-lab/thaumic-cast/commit/049d883fe9f736f90c337ad2d19daa2ed2fcb444) Thanks [@skezo](https://github.com/skezo)! - fix(core): make up for the time that Windows leaves out when an app starts to play

  On Windows, when an app or a browser that had been quiet started to play, up to a fifth of a second was missing from the cast. The rooms then had that much less sound in hand, and some time later a small hiccup could stop the sound for a moment. The desktop app now puts silence where the time is missing, so the rooms keep their reserve.

- [#521](https://github.com/brew-lab/thaumic-cast/pull/521) [`4e09055`](https://github.com/brew-lab/thaumic-cast/commit/4e0905503ec5c6ac226aa6c118411cb8ec9a84ef) Thanks [@skezo](https://github.com/skezo)! - fix(core): refuse oversized messages from a client

  The app and the server now close a connection that sends a message larger than 1 MB. One huge message could otherwise use over a gigabyte of memory. Nothing the extension sends comes close to the limit.

- Updated dependencies [[`e8cd4fc`](https://github.com/brew-lab/thaumic-cast/commit/e8cd4fc997b728c1f26e77a251ca5dbe0fd618d0), [`7659c6b`](https://github.com/brew-lab/thaumic-cast/commit/7659c6b834f91bc514268b4c2e2d2becf4a77b83), [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016), [`6715601`](https://github.com/brew-lab/thaumic-cast/commit/67156013cb5ce781a065e2211b5f981c076d96c1), [`bf1ec89`](https://github.com/brew-lab/thaumic-cast/commit/bf1ec89e53f001a7f535c2195f339ef67361eac5), [`3941005`](https://github.com/brew-lab/thaumic-cast/commit/3941005dd73aeda9898ce2388f471a64303316a4), [`c95c243`](https://github.com/brew-lab/thaumic-cast/commit/c95c24328b8d8b6df8071720c1e55d91ff8c5e8e), [`33708f3`](https://github.com/brew-lab/thaumic-cast/commit/33708f36a53a1454d20a299d9e3a1735351b4481), [`ea3a2e2`](https://github.com/brew-lab/thaumic-cast/commit/ea3a2e28482aa7d1fe74cb03818002aa1b748997), [`d9f2eea`](https://github.com/brew-lab/thaumic-cast/commit/d9f2eea9afe7f58bd0065f6f6db141f728efd547), [`7678b10`](https://github.com/brew-lab/thaumic-cast/commit/7678b1079738e1073f718e9656587846e55f2ef5), [`3569d96`](https://github.com/brew-lab/thaumic-cast/commit/3569d96ebd19f1364db95d231ae8a5149faed70c), [`8b6c21c`](https://github.com/brew-lab/thaumic-cast/commit/8b6c21c7e9cb29fdee28da18d27c3cdd871911e7), [`70d05d8`](https://github.com/brew-lab/thaumic-cast/commit/70d05d8d7e4987ff2c30b209923534a9e29e4045), [`ebc3f2f`](https://github.com/brew-lab/thaumic-cast/commit/ebc3f2fad29121832f2ef5091504aac427e2c819), [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016), [`b3ae3fe`](https://github.com/brew-lab/thaumic-cast/commit/b3ae3fef6a89bac014a747cb3af98872f0de8dad), [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016), [`beb289b`](https://github.com/brew-lab/thaumic-cast/commit/beb289b6bc74fdedf889506aed0c9e29543c7c3f), [`1cec3d6`](https://github.com/brew-lab/thaumic-cast/commit/1cec3d6639350639c1397de164f152b6eacce6ce)]:
  - @thaumic-cast/ui@6.0.0
  - @thaumic-cast/protocol@0.8.0

## 0.15.1

### Patch Changes

- Updated dependencies [[`db827f1`](https://github.com/brew-lab/thaumic-cast/commit/db827f1a785fb6812942ba9aa650bf46e086ca87)]:
  - @thaumic-cast/shared@0.1.1
  - @thaumic-cast/ui@5.0.1

## 0.15.0

### Minor Changes

- [#500](https://github.com/brew-lab/thaumic-cast/pull/500) [`db34dc3`](https://github.com/brew-lab/thaumic-cast/commit/db34dc327d2db9ba3a558fd7996a925cf8f254a9) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): cast the sound of an app on a Mac and on Linux

  The desktop app can cast this computer's apps on macOS 15 or later and on Linux too. macOS asks whether Thaumic Cast may record system audio, and may need asking again after an update until the app is signed with an Apple certificate. The mute there silences only the apps being cast; on Linux it mutes the whole computer, as on Windows.

- [#494](https://github.com/brew-lab/thaumic-cast/pull/494) [`46d98bd`](https://github.com/brew-lab/thaumic-cast/commit/46d98bde87bab8ba96acfe94313ac7a04a8fb80a) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): cast the sound of an app on this computer

  On Windows 11 the desktop app can cast a single app, such as a music or video player, without the browser extension. Several apps can be cast at once, each to its own rooms, beside casts from the browser. This computer can be muted while its apps are cast, so that only the rooms are heard, and gets its sound back when the last of them ends.

- [#285](https://github.com/brew-lab/thaumic-cast/pull/285) [`cb017c9`](https://github.com/brew-lab/thaumic-cast/commit/cb017c919b2b5a2eead2ecc594300edf8de15616) Thanks [@skezo](https://github.com/skezo)! - feat: cast to Sonos speakers with UPnP switched off

  When the Sonos app's Account > Privacy & Security > Connection Security > UPnP switch is off, Thaumic Cast now
  controls the speakers over their own local connection (port 1443) instead of refusing to cast. UPnP stays the main
  route, and is used again as soon as the switch is back on and nothing is playing over the other one.

  PCM, AAC and MP3 casts, long PCM casts carried on past each segment with no gap, rooms grouped and put back
  afterwards, start levels, volume and mute, drift correction, video sync, and the "taken over" and "stopped" notices
  work as they do over UPnP. One thing differs: FLAC
  cannot play over that connection, so a FLAC cast there says so and suggests PCM or AAC.

  If UPnP is switched off during a cast, the cast moves across with a short skip and the popup, or the Android app, says it moved; a cast
  that cannot move (FLAC, or one that is paused) is stopped and says why. With the Sonos app's Authentication switched
  on, the speakers refuse both routes: the existing notice to switch UPnP on is shown, and a cast that was playing can
  still be stopped.

### Patch Changes

- [#494](https://github.com/brew-lab/thaumic-cast/pull/494) [`46d98bd`](https://github.com/brew-lab/thaumic-cast/commit/46d98bde87bab8ba96acfe94313ac7a04a8fb80a) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): end browser-wide capture when Windows stops it, and say why

  A browser that runs as administrator cannot be captured. The desktop app now refuses it at once instead of starting a cast that ended a moment later. When Windows' audio service stops during a cast, the cast now ends instead of sending silence for as long as it was left running.

- [#457](https://github.com/brew-lab/thaumic-cast/pull/457) [`32337b4`](https://github.com/brew-lab/thaumic-cast/commit/32337b4064ff42560fe070263cd3c1e076235d46) Thanks [@skezo](https://github.com/skezo)! - fix: browser-wide capture records only the browser that asked for it

  The desktop app accepted any program's name for browser-wide capture, and when the program was not running it captured whichever supported browser had started first. It now captures only Chrome, Edge or Brave, and only the one the extension names. Anything else is refused, and the extension says why. An extension too old to name its browser needs updating to use browser-wide capture.

- [#494](https://github.com/brew-lab/thaumic-cast/pull/494) [`b083335`](https://github.com/brew-lab/thaumic-cast/commit/b083335f2e6ec6f80a65a8a922a2d672b2b82185) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep casts that run side by side out of each other's rooms

  A room that left its Sonos group for a cast went back to it when the cast stopped, even if the room it rejoined was by then in another cast, and then played that one. It now stays on its own. A cast stopped while it waited for another to start no longer takes a room from the cast that plays there, and two casts started at the same moment can no longer both take the last place the companion has.

- [#483](https://github.com/brew-lab/thaumic-cast/pull/483) [`64fcc43`](https://github.com/brew-lab/thaumic-cast/commit/64fcc432cbda8936a34ebc0dc4ecceb7c699ca06) Thanks [@skezo](https://github.com/skezo)! - fix(core): send the extension only groupings that have been checked

  Just after rooms were regrouped, some of them could vanish from the extension for a moment, because it was sent the speakers' first report before the app had checked it. It now gets only the checked list.

  Right after a regroup, the speakers can give an unfinished answer about which rooms are together, or none at all. The app now asks again after a few seconds, up to three times, so the room list catches up sooner instead of up to half a minute later.

- [#494](https://github.com/brew-lab/thaumic-cast/pull/494) [`fa09af5`](https://github.com/brew-lab/thaumic-cast/commit/fa09af5bbe97abc5732f4d801065dc226562350b) Thanks [@skezo](https://github.com/skezo)! - fix(ui): keep long names, focus rings and tooltips out of the way

  Where an app can be cast, the desktop window opens on a new Cast page, and Settings has a Casting section with "Start no louder than". In a narrow window, the names shown beside the icons on the left no longer cover the icon above, which took the first click on it.

  In the extension and the desktop app, a long name in a list or a notice stays inside its box, and the focus rings of "Add a room" and of a cast's title are drawn whole.

- [#486](https://github.com/brew-lab/thaumic-cast/pull/486) [`b726abc`](https://github.com/brew-lab/thaumic-cast/commit/b726abcfe8fe61b2d3a1e3fb4efb0fc5542d1664) Thanks [@skezo](https://github.com/skezo)! - fix(core): move every room the right way when the whole cast's volume changes

  Turning a cast of several rooms up could make one room jump and turn another down, if a room's own volume had been changed just before. Sonos shared the change out from the rooms' old volumes. It is now told to look at them again first, so the balance between the rooms is kept.

- [#493](https://github.com/brew-lab/thaumic-cast/pull/493) [`16ed4df`](https://github.com/brew-lab/thaumic-cast/commit/16ed4df4583d2fee2699b22ff0cea11e13917429) Thanks [@skezo](https://github.com/skezo)! - fix(core): show a group's own volume again after a cast with UPnP off

  With UPnP switched off, a group could go on showing its leading room's volume as the group's after a cast ended, until the volume was next changed.

- [#466](https://github.com/brew-lab/thaumic-cast/pull/466) [`c20eba5`](https://github.com/brew-lab/thaumic-cast/commit/c20eba5444d2ac043dacc43e638c07f5f8e245e0) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room moved into another group in the Sonos app leave the cast

  A room moved in the Sonos app from a cast straight into another room's group stayed listed in the cast. The speaker sends no report of its own for such a move, and the cast waited for one. The room now leaves the cast once the household's grouping has shown it with the other room twice, and the cast plays on in its other rooms.

- [#485](https://github.com/brew-lab/thaumic-cast/pull/485) [`71dc7c1`](https://github.com/brew-lab/thaumic-cast/commit/71dc7c1cf90ca4ae67e2bc21cdf8df54a22940cd) Thanks [@skezo](https://github.com/skezo)! - fix: keep a paused cast paused when its leading room is removed

  Removing the room that leads a paused cast started the cast playing in the next room. The other rooms now keep the
  cast, paused, until it is played again. If none of them can take it over, it ends without a sound.

- [#492](https://github.com/brew-lab/thaumic-cast/pull/492) [`295ab8e`](https://github.com/brew-lab/thaumic-cast/commit/295ab8e14a346abaa5b34ebeacb822256251f60c) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep a paused AAC or MP3 cast when UPnP is off

  With UPnP switched off, a paused AAC or MP3 cast ended when its leading room was removed or the connection to its speaker dropped for a moment. It now stays paused, and plays when told to.

- [#481](https://github.com/brew-lab/thaumic-cast/pull/481) [`f99e68e`](https://github.com/brew-lab/thaumic-cast/commit/f99e68e6b3e9d6d34d821f859fd5192c03c02d22) Thanks [@skezo](https://github.com/skezo)! - fix: keep a paused cast of several rooms quiet when UPnP is switched off

  With a cast paused in more than one room, switching Sonos UPnP off could start it playing in one of them. It now
  ends in every room and says why, as a cast paused in one room does.

- [#490](https://github.com/brew-lab/thaumic-cast/pull/490) [`6c5964b`](https://github.com/brew-lab/thaumic-cast/commit/6c5964b847c3a4e0c7b5ccb0f958b7e1d0d693cf) Thanks [@skezo](https://github.com/skezo)! - fix: stop AAC and MP3 casts without a ten second wait

  Stopping an AAC or MP3 cast could take about 10 seconds, and the next cast had to wait for it. It now stops at once.

- [#485](https://github.com/brew-lab/thaumic-cast/pull/485) [`c53dc26`](https://github.com/brew-lab/thaumic-cast/commit/c53dc269a736890b04323773ea8dec1ce04f4d98) Thanks [@skezo](https://github.com/skezo)! - fix: treat a paused AAC or MP3 cast as paused, not stopped

  Pausing an AAC or MP3 cast in the Sonos app made the extension take its leading room out of the cast, and end the cast
  if it was the only room. The cast now stays, paused, until it is played again.

- [#506](https://github.com/brew-lab/thaumic-cast/pull/506) [`db9174e`](https://github.com/brew-lab/thaumic-cast/commit/db9174e3b94496678f4195472e47de8dc4454afc) Thanks [@skezo](https://github.com/skezo)! - fix(core): cast right after a start with Sonos UPnP off

  With UPnP switched off in the Sonos app, a cast started just after the app was opened, or from the phone's Quick Settings tile, could fail and say that UPnP is off. The speakers it knows are now found without waiting for a search of the network, so the cast plays.

- [#489](https://github.com/brew-lab/thaumic-cast/pull/489) [`5f2a3fc`](https://github.com/brew-lab/thaumic-cast/commit/5f2a3fc19e6e46d0766784b13f7ed33333d668e8) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop blaming a firewall when a cast is stopped

  Stopping a cast could log that the speaker never requested the stream and that a firewall or VPN was the usual cause, although it had been playing. Only a speaker that was just told to play is now expected to request the stream, and a stop by the companion no longer counts as the speaker giving up.

- [#507](https://github.com/brew-lab/thaumic-cast/pull/507) [`3af4d39`](https://github.com/brew-lab/thaumic-cast/commit/3af4d39d6bb0ff65585306acdda554d0bd1ad05b) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep a switch's size when the pointer comes to it

  On a Mac with an older Safari, the track of a switch shrank for a moment on hover, and the thumb hung out of it.

- [#495](https://github.com/brew-lab/thaumic-cast/pull/495) [`18d5c52`](https://github.com/brew-lab/thaumic-cast/commit/18d5c52349b2b91804e8a2f5198e37b1808f12bf) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): introduce the app as it is, now that it casts apps

  The desktop app's introduction no longer says that all sound comes from the browser. On Windows 11 the extension is offered as optional, for casting one browser tab, and nothing is waited for. The last step keeps what is still to be known and drops what the steps before it have said.

  In the introduction of both apps, each step now opens at its top, and a screen reader hears the title of every step.

- Updated dependencies [[`cb017c9`](https://github.com/brew-lab/thaumic-cast/commit/cb017c919b2b5a2eead2ecc594300edf8de15616)]:
  - @thaumic-cast/protocol@0.7.0
  - @thaumic-cast/ui@5.0.0

## 0.14.2

### Patch Changes

- [#471](https://github.com/brew-lab/thaumic-cast/pull/471) [`6cbd1d7`](https://github.com/brew-lab/thaumic-cast/commit/6cbd1d7f18607d9a9550216a2d044a3cab74c40c) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): show every room of a cast as casting

  When you cast to several rooms, the desktop app could show only one of them as casting and the others as stopped, though all of them were playing. Each room in a group now shows what its group is playing.

- [#463](https://github.com/brew-lab/thaumic-cast/pull/463) [`079cd48`](https://github.com/brew-lab/thaumic-cast/commit/079cd48e9ec5761130965f6b72619d06efc0eba8) Thanks [@skezo](https://github.com/skezo)! - fix(core): remove a cast's leading room without silence in the others

  Removing the room that leads a cast left about 0.7 seconds of silence in the rooms that played on. Sonos now hands an uncompressed cast to the next room itself, and it plays on without a stop. If the speakers do not manage it, the cast is started again in the next room, as before.

- [#470](https://github.com/brew-lab/thaumic-cast/pull/470) [`2ca38b1`](https://github.com/brew-lab/thaumic-cast/commit/2ca38b18a0e9ce31c3063ddd7fdadec566063eb7) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep a cast going when speakers disagree about their group

  Removing the room that led a cast could stop the music in every room. It happened when a speaker reported a group with no leader, because the app then lost track of the rooms in it. The app now remembers them, so the cast carries on in the rooms that are left.

- [#474](https://github.com/brew-lab/thaumic-cast/pull/474) [`fd8df69`](https://github.com/brew-lab/thaumic-cast/commit/fd8df692d741ad89a6863d625ead788eca13034e) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep rooms listed while speakers catch up after a regroup

  For a while after rooms are grouped or ungrouped, a speaker can list a group without saying which room leads it. Its rooms no longer disappear from the apps meanwhile, and stopping a cast no longer pulls a room out of a group it has since been moved to.

- [#467](https://github.com/brew-lab/thaumic-cast/pull/467) [`ec85ca5`](https://github.com/brew-lab/thaumic-cast/commit/ec85ca526c573b0f9821e8d93c027b5c1102af5b) Thanks [@skezo](https://github.com/skezo)! - fix(core): say which room did not answer when a cast cannot start

  A cast to a speaker that is switched off, or has just been plugged in, ended with "No speaker began playing". The extension and the Android app now name the room that is not answering, and suggest giving it a minute if it has just been plugged in.

- [#473](https://github.com/brew-lab/thaumic-cast/pull/473) [`ba58e76`](https://github.com/brew-lab/thaumic-cast/commit/ba58e76d06960ea2ac1e47da5b0e9590d8bb9bdd) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep every room in a cast that plays for more than six hours

  About six hours into a cast to several rooms, a room could be dropped while it was still playing, because the app went by an old report that it had stopped. The app now ignores such old reports.

- [#478](https://github.com/brew-lab/thaumic-cast/pull/478) [`edf9d30`](https://github.com/brew-lab/thaumic-cast/commit/edf9d309e81f39be5b8aff19749a41cc87d8d8fa) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep a room in the cast when it takes over the lead

  When the leading room was taken out of a cast in the Sonos app, the room that took over could be dropped from the cast while it was still playing, because the app went by an old report that it had stopped. The app now ignores reports from before the room was in the cast.

- Updated dependencies [[`ec85ca5`](https://github.com/brew-lab/thaumic-cast/commit/ec85ca526c573b0f9821e8d93c027b5c1102af5b)]:
  - @thaumic-cast/protocol@0.6.3
  - @thaumic-cast/ui@4.0.3

## 0.14.1

### Patch Changes

- [#440](https://github.com/brew-lab/thaumic-cast/pull/440) [`15dd013`](https://github.com/brew-lab/thaumic-cast/commit/15dd0139adf1f71f236698748cbf7db8817c833b) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room added to a cast wait for a leader that is still starting up

  When the room leading a cast has just restarted, other rooms do not list it for a few seconds (13 s on a device test), though it already lists itself as a group of its own, and they refuse to join it in that time. Adding a room to the cast failed with "the cast's group has changed", or the room refused to join with fault 800, and the add had to be tried again by hand until the household settled.

  An add now waits, for about 20 s, while the room being added does not list a leader that answers, whatever the leader says of itself, and fails with "The room leading the cast is still starting up" if it is still not listed by then. A room that refuses a join with fault 800 is told again as soon as it lists a leader it had not heard of, or once more after 3 s if it had, within about 8 s. A leader that does not answer, or that was moved into another group, still fails the add at once.

- [#441](https://github.com/brew-lab/thaumic-cast/pull/441) [`31c7ac5`](https://github.com/brew-lab/thaumic-cast/commit/31c7ac52c8ecaf8a2db871c45fb7bc3fb9e71e6a) Thanks [@skezo](https://github.com/skezo)! - fix(core): put a cast's new leader back when the cast stops just after it took over

  When a cast's leading room is removed, another room of the cast takes over and plays the stream. If the cast was stopped within a few seconds of that, Sonos could still show the rooms grouped as they were before, with no group led by the new leader. The room was taken for one regrouped in the Sonos app and left standing alone, instead of going back to the group it was in before the cast.

  A room that has just taken over a cast is now known to lead its own group until Sonos shows it, for up to 5 s, as rooms just moved into a group already are. Rooms put back as a cast stops also go to the room that leads their old group now, even when Sonos has not shown that move yet.

- [#442](https://github.com/brew-lab/thaumic-cast/pull/442) [`2b8539c`](https://github.com/brew-lab/thaumic-cast/commit/2b8539ccca7f43b54c90e743dac060898dc2ba8f) Thanks [@skezo](https://github.com/skezo)! - fix(core): start the leading room again if it comes back on the next part of the cast and stays silent

  When the phone or computer casting lost its Wi-Fi, the room leading the cast could move on to the next part of the cast, which it could not fetch while the Wi-Fi was off. Once the Wi-Fi was back, it said it was playing but played nothing until it fetched that part by itself, about 4 s later. Those few seconds are the speaker reconnecting, and they stay. A room that never fetched, though, could be left silent with nothing to start it again. Now a room that has not fetched within 8 s is started again from the live edge, and the cast's other rooms come back with it. A room that does fetch by itself is left alone, so it is not interrupted a second time.

- [#460](https://github.com/brew-lab/thaumic-cast/pull/460) [`b256b48`](https://github.com/brew-lab/thaumic-cast/commit/b256b48d736892ba97549651c82517192263a575) Thanks [@skezo](https://github.com/skezo)! - fix(core): say when a speaker never fetched the audio, and why

  A firewall or VPN can stop a speaker reaching the computer that sends the audio, although every command to the speaker succeeds. The cast then looked as if it was playing, in silence. It now ends once the speaker has given up, usually within about 10 seconds, and the extension and the desktop app name the room and the usual cause. The log also gives the address and port the speaker must be able to reach.

- [#439](https://github.com/brew-lab/thaumic-cast/pull/439) [`dc4437c`](https://github.com/brew-lab/thaumic-cast/commit/dc4437c72c97b3c9b4f22f0548582ce99e42cddf) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep one volume subscription on a room that joins a cast as it is being subscribed

  A room is listened to for volume in one of two ways: by its own volume while it is in a cast, or by its group's volume otherwise. If a room joined a cast just as its group's volume subscription was being made, that subscription arrived after the cast had cleared it away, so the room was listened to both ways. A room leading a group was put right at the next check of the household, but a room following another kept both for the rest of the cast. The group's volume subscription is now dropped as soon as it arrives if the room has joined a cast in the meantime.

- [#446](https://github.com/brew-lab/thaumic-cast/pull/446) [`f101f9b`](https://github.com/brew-lab/thaumic-cast/commit/f101f9bb009f4127d9493b71febf40d4ebbf5306) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room that lost power join the cast again when it is added

  A room that lost power while it followed a cast could come back standing alone before the cast had let it go. Adding it back then failed with "Regrouped outside the cast", and it stayed out. Adding a room now ends whatever session it has left over and joins it to the cast. Resuming a cast still leaves alone a room someone moved to another group in the Sonos app.

- [#458](https://github.com/brew-lab/thaumic-cast/pull/458) [`8a8edd7`](https://github.com/brew-lab/thaumic-cast/commit/8a8edd7b7a5e369383abba8ab08f76ae00d949ce) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep trying to start when no port is free, and say so

  The desktop app needs a port from 49400 to 49410. If none was free when it started, it gave up without a word: the port showed as 0, no extension could connect, and only a restart put it right. Windows can reserve those ports for a while around sign-in. The app now tries again every 5 seconds, and says what is wrong until it succeeds.

- [#462](https://github.com/brew-lab/thaumic-cast/pull/462) [`02a6173`](https://github.com/brew-lab/thaumic-cast/commit/02a617375ac9a096081d7ea64bff27f2d6881a98) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep a room that is playing when the speaker is late to say so

  A new cast could end after about 5 seconds although the room was playing it, when the speaker's report that it had started came late. When the room leading a cast reports that it has stopped, the speaker is now asked whether it has, and the cast goes on if it is playing.

## 0.14.0

### Minor Changes

- [#351](https://github.com/brew-lab/thaumic-cast/pull/351) [`ded2721`](https://github.com/brew-lab/thaumic-cast/commit/ded2721bc4e1276f5191f50e4be27ab675ddc6fb) Thanks [@skezo](https://github.com/skezo)! - feat(core): a room added to a cast in the Sonos app becomes part of the cast

  Adding a room to a cast's group in the Sonos app always made it play the cast, but Thaumic Cast did not know about it: the room was not listed, had no volume, and if the room the cast started in then left the group, the whole cast ended. Now the room joins the cast. The extension and the Android app list it with its own volume and can remove it, and it carries the cast on if the other rooms leave. When the cast stops, the rooms stay grouped as you left them in the Sonos app.

### Patch Changes

- [#359](https://github.com/brew-lab/thaumic-cast/pull/359) [`550a8b9`](https://github.com/brew-lab/thaumic-cast/commit/550a8b97588e70faae5008bf90301cf352a7cde3) Thanks [@skezo](https://github.com/skezo)! - fix(core): drop the VPN warning as soon as the speakers answer

  After a VPN was switched off, your rooms came back at once, but the warning that nothing was getting back from the speakers could stay for half a minute. It now goes as soon as a speaker answers.

- [#304](https://github.com/brew-lab/thaumic-cast/pull/304) [`3eaa09d`](https://github.com/brew-lab/thaumic-cast/commit/3eaa09da7f5a13f87b44ad20a94aaadef377861a) Thanks [@skezo](https://github.com/skezo)! - Cover art and site icons that load very quickly, such as a cached cover when a cast starts, now show instead of staying
  on the placeholder. A picture that failed is tried again when it comes back.

- [#361](https://github.com/brew-lab/thaumic-cast/pull/361) [`82f5c20`](https://github.com/brew-lab/thaumic-cast/commit/82f5c201901501fab974c566e03f65d01d51bace) Thanks [@skezo](https://github.com/skezo)! - fix(core): do not take a cut-off answer for another device

  Adding a speaker by IP address while the network was settling could say the device there was not a Sonos speaker. It now says nothing answered.

- [#399](https://github.com/brew-lab/thaumic-cast/pull/399) [`2618883`](https://github.com/brew-lab/thaumic-cast/commit/2618883794c78e95754985f4b444e08440eb60fb) Thanks [@skezo](https://github.com/skezo)! - feat(ui): every Clacks on screen walks in step

  When two or more Clacks show at once (a room's "Joining…" badge beside "Starting…", or a busy button beside the search for rooms), they now walk together, in step, and one that appears joins the walk where it is rather than starting it again. Each step is a touch slower, 133 ms, so it lands on whole frames at 60, 90 and 120 Hz.

- [#347](https://github.com/brew-lab/thaumic-cast/pull/347) [`9b8d4f8`](https://github.com/brew-lab/thaumic-cast/commit/9b8d4f893ecc559c9a9c44105bbb9a80979b403d) Thanks [@skezo](https://github.com/skezo)! - fix(core): a cast plays on when its rooms are regrouped in the Sonos app

  Taking the room that leads a cast's group out of the group in the Sonos app used to end the whole cast, even though Sonos handed the cast to the room left behind and it kept playing. The same happened when two rooms of a cast swapped which one leads. Now a room that takes over the cast's own stream, or that follows another room of the same cast, is a regroup within the cast: the cast carries on in its rooms with the new grouping. The room that left drops out of the cast, and rooms added later join the room that plays the cast now. The room that takes over is sent all the audio it is behind by, so its sound carries on instead of breaking up. A leader moved into a group outside the cast leaves the cast alone, and the rooms it led carry it on. A room that switches to anything else, such as another app, still leaves the cast as before.

- [#338](https://github.com/brew-lab/thaumic-cast/pull/338) [`2bc79db`](https://github.com/brew-lab/thaumic-cast/commit/2bc79db5ee27343752148113de34e423cc3d692c) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop promptly while a start is still trying a room, and keep a room switched between casts

  Stopping a cast while it was still trying to start in a room that doesn't answer (for example one that is unplugged) used to wait for every retry, about 45 s, before the cast's other rooms stopped. The start now gives up after the speaker call already in progress, so a stop waits for at most that one call (up to about 10 s) rather than for every retry. A cast moved straight from one stream to another in the same room is no longer ended by the room's late report of the stream it was taken off. A start for a cast that has already ended no longer changes the room's volume before it is refused.

- [#398](https://github.com/brew-lab/thaumic-cast/pull/398) [`cbba272`](https://github.com/brew-lab/thaumic-cast/commit/cbba272cb8aa00e85bc466315666aef093832750) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep rooms in a cast while Sonos is slow to show a regroup

  Sonos can take several seconds to show that a room's group has changed. Three things went wrong while it caught up:
  - A room just added to a cast could be dropped from it, as if someone had moved it out in the Sonos app. When the cast then stopped, the room stayed grouped. A room only leaves the cast now if it reports stopping after it joined. A room that really is taken out of the group in the Sonos app still leaves the cast.
  - Adding a room could fail with "The cast's group has changed" just after the cast's leader left a group. When the added room's view disagrees, the leader is now asked whether it still leads a group, and its answer decides. If the leader does not answer, the added room's view decides as before.
  - Removing the room that leads a cast could end the whole cast. The room that takes over reports stopping for a moment while it switches over, and that report was passed on. It is now held back until the room plays, for up to 5 s. A room that reports stopping in that time and never plays still ends the cast.

  When a room fails to join, the Android app's log now gives the reason.

- [#334](https://github.com/brew-lab/thaumic-cast/pull/334) [`d0a3618`](https://github.com/brew-lab/thaumic-cast/commit/d0a361861d265e1df63c33b436ce473453d1161b) Thanks [@skezo](https://github.com/skezo)! - fix(core): shut down faster, and stop the mDNS browser with discovery

  When Thaumic Cast quits, it no longer waits up to 10 s for speakers that don't answer its unsubscribe requests: it gives up after 2 s, and the speakers drop the subscriptions on their own when they expire. Stopping speaker discovery now also stops its mDNS browser, which used to keep a thread running.

- [#402](https://github.com/brew-lab/thaumic-cast/pull/402) [`ace2a94`](https://github.com/brew-lab/thaumic-cast/commit/ace2a94c1f233608a2f350cade59ed3473627465) Thanks [@skezo](https://github.com/skezo)! - fix(core): treat a room just put into a group as a follower while Sonos is slow to show it

  When a room is added to a cast, or put back into its group as a cast stops, Sonos can take seconds to show the move, and some speakers lag behind others. A read in that time still showed the room leading a group of its own, so the room was listened to as a group's leader while it really followed another room. What it reported then was its group's playback, and a client could take that for the room's own: removing a cast's leading room could end the whole cast.

  A room just moved is now not taken for a group's leader until a read shows the move, or for up to 5 s. A room that really is taken out of its group in the Sonos app is still followed: at once if a read has already shown the move, else once the 5 s are up.

- [#326](https://github.com/brew-lab/thaumic-cast/pull/326) [`5051f2e`](https://github.com/brew-lab/thaumic-cast/commit/5051f2e0602682853bccb00e48b9454933ec593f) Thanks [@skezo](https://github.com/skezo)! - build(ci): make the Linux `.deb` depend on `libayatana-appindicator3-1`

  The release now builds against Ayatana's appindicator and tells the Tauri bundler so, so the `.deb` names the tray library that Debian and Ubuntu actually install, and the AppImage bundles the same one.

- [#320](https://github.com/brew-lab/thaumic-cast/pull/320) [`a83c3c7`](https://github.com/brew-lab/thaumic-cast/commit/a83c3c78222ec625456f47648e986fac6bb4a36e) Thanks [@skezo](https://github.com/skezo)! - chore(deps): update the Rust dependencies, including the windows crates to 0.101

  Takes the Rust updates dependabot proposed in [#319](https://github.com/brew-lab/thaumic-cast/issues/319) (mdns-sd 0.22, uuid, bytes, log, anyhow, tauri-plugin-shell 2.6, tauri-plugin-log and others), and moves all of the windows-rs crates that we use to 0.101 together: `windows`, `windows-sys`, `windows-core` and `windows-version`. Browser-wide capture's COM objects need `windows-core` and `windows` to match, so they move as one, and dependabot no longer holds `windows-core` and `windows-version` back.

- [#349](https://github.com/brew-lab/thaumic-cast/pull/349) [`11255a1`](https://github.com/brew-lab/thaumic-cast/commit/11255a108da276a18e1458a690ce84fc7ca424cc) Thanks [@skezo](https://github.com/skezo)! - fix(android): the cast keeps its media card while Sonos regroups its rooms

  When the room leading a cast leaves its group in the Sonos app, Sonos leaves the room that takes over out of its room list for a moment, and the app ended the cast's media card and switcher entry and made new ones. They now stay. They also appear as soon as a cast starts playing, instead of waiting until every speaker in the house is found.

  A room that takes over a long way behind, as it can after a pause, is now sent as much audio as is held for it, so it no longer starts close to running dry.

- [#375](https://github.com/brew-lab/thaumic-cast/pull/375) [`406b248`](https://github.com/brew-lab/thaumic-cast/commit/406b248e98b9a1bba174f20168cdbe2b8c0cc38a) Thanks [@skezo](https://github.com/skezo)! - fix(core): try once more when a speaker refuses to join a cast just started

  A room added at the start of a cast, or moved to a new leading speaker when the old one was removed, was sometimes refused by Sonos and left out. It is now asked once more once the leading speaker is playing.

- [#358](https://github.com/brew-lab/thaumic-cast/pull/358) [`5cf0a4b`](https://github.com/brew-lab/thaumic-cast/commit/5cf0a4bf34664ac2bbf3c7cc61ce01d6f568f731) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep the rooms when a search for speakers misses them

  Thaumic Cast looks for speakers every half a minute. If one search found no rooms, say because the Wi-Fi dropped for a moment, they all disappeared. It now checks with the speakers it already knows first, and only clears the rooms if none of them answer. A search that finds only some of your speakers no longer makes it forget what the others were doing. After the network has been away, the rooms are back several seconds sooner.

- [#370](https://github.com/brew-lab/thaumic-cast/pull/370) [`68816ad`](https://github.com/brew-lab/thaumic-cast/commit/68816ad45bee22e60fde1d491299d0e07488cdc2) Thanks [@skezo](https://github.com/skezo)! - fix(core): hand a cast on when its leading speaker stops answering

  When the speaker leading a cast to several rooms was unplugged or lost power, the other rooms fell silent and stayed that way. Now another room of the cast takes the lead within seconds and carries on, and you are told which room dropped out. A cast to one room whose speaker stops answering, or whose rooms all do, now ends with a message saying so, instead of staying on in silence until you stop it. Removing a speaker that has stopped answering no longer stalls for a quarter of a minute, and a cast stopped mid-handover is no longer handed to a room.

- [#367](https://github.com/brew-lab/thaumic-cast/pull/367) [`f18092b`](https://github.com/brew-lab/thaumic-cast/commit/f18092bb9eb5f0b1936a4559c3e244b6d1bf6e5c) Thanks [@skezo](https://github.com/skezo)! - fix(core): hear from a speaker again after it loses power

  A speaker that had been unplugged stopped telling Thaumic Cast anything. If it was the one listened to for group changes, rooms you grouped in the Sonos app could be missed, and a cast could stop. Thaumic Cast now listens to it again once it is back, and to another room while it is gone.

- [#335](https://github.com/brew-lab/thaumic-cast/pull/335) [`219b3f2`](https://github.com/brew-lab/thaumic-cast/commit/219b3f231a815f5fa534baf21847d801641d098f) Thanks [@skezo](https://github.com/skezo)! - The desktop app opens on macOS 12 again. Its window needs the web engine from Safari 16.4 or later, and Monterey
  reaches it through Safari updates (up to Safari 17.6), so the app now checks the engine itself instead of asking
  for macOS 13. A Mac whose Safari has not been updated, on macOS 12 or 13, now shows a page saying to install the
  macOS and Safari updates Software Update offers, instead of a window drawn wrong.

  On Safari 16, Escape no longer throws an error while a toast is showing.

- [#385](https://github.com/brew-lab/thaumic-cast/pull/385) [`9853b21`](https://github.com/brew-lab/thaumic-cast/commit/9853b21b6b12e4d28fb7d056b10e638e2bcee3ad) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep the macOS tray icon a template when it changes

  On macOS the menu-bar icon follows light and dark mode again, and shows whether a cast is playing, instead of turning solid purple. Since 0.13.0, changing the icon when a cast starts or stops dropped its template flag, so macOS drew the tinted image in full colour.

- [#304](https://github.com/brew-lab/thaumic-cast/pull/304) [`4f1e029`](https://github.com/brew-lab/thaumic-cast/commit/4f1e0295e86e4d55a5c7ed7e7c3fef307ea4a82d) Thanks [@skezo](https://github.com/skezo)! - The onboarding step's header is now the same height as the popup's header, so it no longer looks cramped.

- [#374](https://github.com/brew-lab/thaumic-cast/pull/374) [`237ade1`](https://github.com/brew-lab/thaumic-cast/commit/237ade15419f5f7d1763380140c18e8bb48364b1) Thanks [@skezo](https://github.com/skezo)! - fix(core): never give a cast a second leader when a room is added

  Adding a room to a cast whose speaker had only just come back on could start that room as a second, unsynced copy of the cast. An added room now joins the cast's leader, or the add fails with a message if the leader can't be found.

- [#361](https://github.com/brew-lab/thaumic-cast/pull/361) [`45b2727`](https://github.com/brew-lab/thaumic-cast/commit/45b27272c2e2e0a1271a2e1e8bab5f09e9513a20) Thanks [@skezo](https://github.com/skezo)! - refactor(core): read a speaker's typed address in one place

  The desktop app's reading of a typed or pasted address now lives in core. The server's speaker API takes a pasted address such as `http://192.168.1.100:1400/` too.

- [#359](https://github.com/brew-lab/thaumic-cast/pull/359) [`ceaafb8`](https://github.com/brew-lab/thaumic-cast/commit/ceaafb819ffa5bc24a71d29fa3476a597eb629cb) Thanks [@skezo](https://github.com/skezo)! - fix(core): do not wait long for a speaker that has gone

  When the first speaker Thaumic Cast asked had been switched off, learning how your rooms are grouped could take ten seconds longer than it should. It now moves on after three.

- [#368](https://github.com/brew-lab/thaumic-cast/pull/368) [`ca8fdfe`](https://github.com/brew-lab/thaumic-cast/commit/ca8fdfe0a0d8eecbfb23fbde5724da5fdf002fde) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room go that is removed just after the cast changes leader

  Removing a room just after removing the room leading the cast could leave it in the cast, playing. Sonos can show a room where it was for a moment after Thaumic Cast moves it, and the room was then taken for one regrouped in the Sonos app. It now leaves as asked.

- [#356](https://github.com/brew-lab/thaumic-cast/pull/356) [`9214cef`](https://github.com/brew-lab/thaumic-cast/commit/9214cef18d7b022d3c322353be7245d4a001165d) Thanks [@skezo](https://github.com/skezo)! - fix(core): show the rooms as they are right after a start

  Each time Thaumic Cast started, it spent about five seconds looking for speakers before it knew how your rooms were grouped. On a phone, that also happened when you came back from the Sonos app. It now remembers the speakers it saw last and asks them straight away.

- [#364](https://github.com/brew-lab/thaumic-cast/pull/364) [`3084a95`](https://github.com/brew-lab/thaumic-cast/commit/3084a95d11dc11b0822d29bf384c319499c2b766) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop waiting long for a speaker that is switched off

  Casting to a room that was switched off took about 45 seconds to fail, and adding a speaker by an address with nothing at it took about 20. They now take about 8 and 4.

- [#430](https://github.com/brew-lab/thaumic-cast/pull/430) [`4b7ae00`](https://github.com/brew-lab/thaumic-cast/commit/4b7ae006cbc81a12cf97d9a936938d78c67e63d7) Thanks [@skezo](https://github.com/skezo)! - The message at the bottom of the window is a little taller, with its icon and X on its first line however long the words are.

- [#353](https://github.com/brew-lab/thaumic-cast/pull/353) [`ef91884`](https://github.com/brew-lab/thaumic-cast/commit/ef91884803a94ec5a81ad6bcf361b8edf04bbf52) Thanks [@skezo](https://github.com/skezo)! - fix(core): notice a regroup in the Sonos app while looking for speakers

  Every 30 seconds Thaumic Cast spends about five seconds looking for speakers. If you changed a group in the Sonos app during that time, it only noticed once the search was over, so a room you added took several seconds to show up in the cast. It now notices straight away.

- [#354](https://github.com/brew-lab/thaumic-cast/pull/354) [`b08d0a2`](https://github.com/brew-lab/thaumic-cast/commit/b08d0a2fcc19000b45435c131d9b1f4cc330390e) Thanks [@skezo](https://github.com/skezo)! - fix(core): hear about group changes from a room, not from a Sonos Boost or Bridge

  With a Sonos Boost or Bridge in the house, Thaumic Cast could end up listening to it for group changes. It reports few of them, so a change made in the Sonos app could take up to 35 seconds to show. Thaumic Cast now listens to one of your rooms instead.

- [#336](https://github.com/brew-lab/thaumic-cast/pull/336) [`fd238f5`](https://github.com/brew-lab/thaumic-cast/commit/fd238f5f5d5803d515ef8955abaa97b1284d71bf) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep watching the speakers when the server starts quickly

  If the server bound its port before the speaker monitor started waiting for it, the monitor never started: no topology refreshes and no event subscriptions for that run, so volume and group changes made elsewhere (in the Sonos app, say) never showed. It now notices a bind that already happened.

- [#377](https://github.com/brew-lab/thaumic-cast/pull/377) [`6e38229`](https://github.com/brew-lab/thaumic-cast/commit/6e3822914b43219cbcc4617c33cdca689e61c171) Thanks [@skezo](https://github.com/skezo)! - fix(core): a cast plays on after the Wi-Fi drops for a moment

  When the phone or computer casting lost its Wi-Fi for a few seconds, the room leading the cast ran out of audio and stopped, and the cast ended, or its other rooms went silent with it. Now that room is started again once the Wi-Fi is back, and the cast carries on in every room. If the Wi-Fi stays off for two minutes, or the room will not start again, the cast ends and says that the network was lost, rather than that the room stopped playing.

- Updated dependencies [[`09a27d3`](https://github.com/brew-lab/thaumic-cast/commit/09a27d3866dba6b8b8b6769bd624a0786abdeab9), [`6e38229`](https://github.com/brew-lab/thaumic-cast/commit/6e3822914b43219cbcc4617c33cdca689e61c171)]:
  - @thaumic-cast/protocol@0.6.2
  - @thaumic-cast/ui@4.0.2

## 0.13.2

### Patch Changes

- [#280](https://github.com/brew-lab/thaumic-cast/pull/280) [`9d33db5`](https://github.com/brew-lab/thaumic-cast/commit/9d33db56f1ec42072583fce9cf14a83d6f5ac224) Thanks [@skezo](https://github.com/skezo)! - Artwork with transparent areas no longer shows the default music glyph through it. The glyph holds the space while the
  image loads, then fades out as the image fades in; if the image fails, it stays.

- [#281](https://github.com/brew-lab/thaumic-cast/pull/281) [`ee542ae`](https://github.com/brew-lab/thaumic-cast/commit/ee542aea542bd61caccac76a7d384ae316c33d27) Thanks [@skezo](https://github.com/skezo)! - Every HTTP response now carries `X-Clacks-Overhead: GNU Terry Pratchett`, keeping his name moving in the clacks.

- [#283](https://github.com/brew-lab/thaumic-cast/pull/283) [`46aa05f`](https://github.com/brew-lab/thaumic-cast/commit/46aa05f5fa096c0e34bfa8c5abe489fe3192408d) Thanks [@skezo](https://github.com/skezo)! - Download and Check for updates now open the download page on thaumiccast.com, which picks the right file for your
  computer, instead of the GitHub releases page.

- [#282](https://github.com/brew-lab/thaumic-cast/pull/282) [`432be3a`](https://github.com/brew-lab/thaumic-cast/commit/432be3a02a3f3be95748f2cf8ea3f796ddf77e11) Thanks [@skezo](https://github.com/skezo)! - Preact is now 10.28.4, which fixes a security advisory (GHSA-36hm-qxxp-pg3m) in 10.28.0.

- [#277](https://github.com/brew-lab/thaumic-cast/pull/277) [`fc333a1`](https://github.com/brew-lab/thaumic-cast/commit/fc333a101af92d4dd89bd9ded6827cf79ac9f9eb) Thanks [@skezo](https://github.com/skezo)! - feat(extension,desktop): tell the user to switch Sonos UPnP back on

  When the Sonos app's UPnP switch is off, the popup's banner, the toolbar badge and the desktop app now say so and name
  the setting (Account > Privacy & Security > Connection Security > UPnP), instead of blaming a VPN or a firewall. A cast
  the speakers turn away for the same reason says the same.

- Updated dependencies [[`fc333a1`](https://github.com/brew-lab/thaumic-cast/commit/fc333a101af92d4dd89bd9ded6827cf79ac9f9eb)]:
  - @thaumic-cast/protocol@0.6.1
  - @thaumic-cast/ui@4.0.1

## 0.13.1

## 0.13.0

### Minor Changes

- [#235](https://github.com/brew-lab/thaumic-cast/pull/235) [`aa16e97`](https://github.com/brew-lab/thaumic-cast/commit/aa16e9734156a630366037fd69dcb5f5ebc857dd) Thanks [@skezo](https://github.com/skezo)! - feat(ui): build the extension and the desktop app from the design system's atoms

  The design system's 23 basic parts (buttons, icon buttons, text fields, switches, checkboxes, radio buttons, the
  theme picker, dropdowns, sliders, status badges and dots, the busy indicator, artwork, tooltips, chips, headings,
  navigation items, the brand mark, the step dots and the reserve meter) are built, each drawn in every state in light
  and dark on the catalogue page and checked for accessibility. The extension's popup and settings page and the
  desktop app now use them, so both apps take the new look: the purple palette, Geist headings, the bevelled shape on
  hover and focus, a clearer focus ring, and Stop shown as a square with the word "Stop" rather than a cross. The
  theme in Settings is now a three-way switch (Auto, Light, Dark), the on/off settings are switches, and the desktop's
  sidebar narrows below a smaller window width. Results such as "Copied" are read out by screen readers once, from one
  place per screen. Nothing changes in how casting works.

- [#237](https://github.com/brew-lab/thaumic-cast/pull/237) [`be8288c`](https://github.com/brew-lab/thaumic-cast/commit/be8288c8a819b6169e8451dd157aa2c959d1ab9e) Thanks [@skezo](https://github.com/skezo)! - feat(ui): build the settings pages and the notices from the design system's molecules

  The design system's shared molecules are built and drawn on the catalogue page in every state, in light and
  dark: fields, settings rows, choice groups, copy and address fields, readouts, folds, empty states, notices,
  toasts, page titles, wizard steps and cards. The extension's settings page and the desktop app's Speakers,
  Server and Settings views now use them: settings sit in rows with their help beside or under them, choices
  flow into columns, and every page has one large title. The server address and speaker address tests are one
  control that only shows busy on its button, says "Try again" when nothing answers, and now says straight away
  when a server address cannot be right. Copy buttons say "Copied" for a moment after a copy, and
  the Server page's copy button has a name at last. Every warning keeps its place but is read out by screen
  readers once, from one place per screen, instead of interrupting. Nothing changes in how casting works.

  Controls are now compact by default: buttons, fields and dropdowns are 32 px tall everywhere, and only the action a
  screen exists for (Stop all casts and Ask again, the setup steps, Cast) stays large. On the desktop app and under touch
  every control still answers a press across 44 px, so nothing got harder to hit on a touchscreen. Addresses you copy
  are shown as plain text with a small Copy button beside them, the theme switch is the same height as everything
  else, and the popup's Mute and Remove buttons are a little larger.

- [#242](https://github.com/brew-lab/thaumic-cast/pull/242) [`8b5579f`](https://github.com/brew-lab/thaumic-cast/commit/8b5579f77bde5164366a21eb6ee31eecee0b00f5) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): rebuild the window and confirm Stop all casts

  The Speakers page shows one card per room, with the rooms that are casting first. A grouped room
  says which rooms it is grouped with, and says Casting, not "In use", when the Sonos app groups it
  with a room that is casting. A speaker's name is never squeezed beside its status. "Stop all casts"
  only shows while something is casting, and now asks first. Afterwards a message says how many casts
  stopped, and how many of them were started on another computer. On the Server page the three action
  buttons are one width, Stop is greyed out while nothing casts, and "Disconnect" asks first too. In
  the tray, "Stop all casts" is greyed out while nothing casts.

  Settings gains "Show diagnostics", which puts each casting speaker's reserve on its card (it needs
  speaker monitoring). Setup counts rooms rather than speakers, and lists each room with its group.
  Its Carry on button stays in view on a step taller than the window. A page that does not exist now
  says so with a way back to Speakers. The window opens a little taller.

- [#263](https://github.com/brew-lab/thaumic-cast/pull/263) [`32a78a6`](https://github.com/brew-lab/thaumic-cast/commit/32a78a60219db6d07f99bbfa4eb4138babc895df) Thanks [@skezo](https://github.com/skezo)! - feat: reset all settings to their defaults

  The extension's options page and the desktop app's Settings end with a Reset section: "Reset all settings" asks
  first, then puts every setting back to its default. The connection stays as it is, so a reset never disconnects: the
  extension keeps the companion's address and how it is found, and the desktop keeps the server's address and ports
  and the speakers added by IP address. Saved sets, one-time notices and onboarding are not settings and are left
  alone. Each setting is saved as it is when changed by hand, so the theme changes at once, the desktop's launch at
  login is turned off through the system, and the speaker and audio settings apply from the next connection or cast.
  Reset is disabled while every setting is already at its default.

### Patch Changes

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(core): say which members of a Sonos group are bonded

  A home theatre's sub and surrounds, and the second speaker of a stereo pair, now arrive marked `invisible` in the speaker groups the companion sends, so the extension can show each room once, as the Sonos app does. The flag is sent only when set; an extension that does not know it ignores it, and a newer extension talking to an older companion folds such speakers by room name instead.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`facaa7e`](https://github.com/brew-lab/thaumic-cast/commit/facaa7ee2f296c3183ba51439e18aeb09b228c44) Thanks [@skezo](https://github.com/skezo)! - fix(extension): capture the browser that is casting, not the one that started first

  Browser-wide capture attaches to one browser's process tree, and the extension never said which browser it was, so
  the companion captured whichever supported browser had the lowest process id. On a machine where another browser sat
  in the background that was the wrong one, and the result was a perfectly timed stream of silence. The extension now
  names its own browser, using the client-hint brands where the user agent string would disguise it, and the companion
  falls back to auto-detection with a warning if that browser is not found, logging every candidate when it has to guess.

- [#243](https://github.com/brew-lab/thaumic-cast/pull/243) [`dbb5c5e`](https://github.com/brew-lab/thaumic-cast/commit/dbb5c5e82dd5cb848ca657d70b3f9d1b3a967fb0) Thanks [@skezo](https://github.com/skezo)! - fix(core): cap how much a stream's ring buffer can reserve

  A stream's ring buffer is reserved in full when the stream starts. Its size was already bounded in practice (the frame length a client asks for is clamped to 5–150 ms), but nothing capped it at the point of allocation. It is now capped at the ring the shortest allowed frame needs (600 frames), and the server refuses a configured ring larger than that.

- [#207](https://github.com/brew-lab/thaumic-cast/pull/207) [`44b237d`](https://github.com/brew-lab/thaumic-cast/commit/44b237db820faf85e1bf5eaea043888888e64386) Thanks [@skezo](https://github.com/skezo)! - fix(extension,core): disable capture, keep-awake and video sync controls where they cannot act

  The companion now says whether it can capture the whole browser for the extension asking, and the Settings page uses
  the answer. Against a server, or a desktop app on another machine, Browser-wide capture can no longer be turned on and
  says why. If it is already on, it stays visible and can always be unticked, with a line saying a cast will not start
  until it is. It is hidden only when it is off and the companion is a server. With no companion connected, or one too
  old to say, the control is as it was.

  Keep the tab awake is disabled under browser-wide capture, where it does nothing, and says so; the choice is kept.

  Video sync controls appear in the popup only on a cast that was started with Video sync turned on. Turning
  the setting on during a cast used to show controls that never locked; the setting now says a change applies from the
  next cast.

  Choosing "Enter the address" for the companion without a saved address now shows a line saying no address is saved and
  that the extension is still looking on this machine, instead of nothing.

  No stored setting or default has changed.

- [#215](https://github.com/brew-lab/thaumic-cast/pull/215) [`6b69f4b`](https://github.com/brew-lab/thaumic-cast/commit/6b69f4b5b54f03793932aa2c36348e35d06b872d) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): stop a console window flashing on Windows

  To tell the extension whether browser-wide capture can work, the desktop app checked the Windows version by running `reg.exe`, and it did so on every request the extension made to `/health`. Each run flashed a console window for a moment. The version is now read inside the app, so no program starts and nothing flashes. Machines where a policy blocks registry tools now get the right answer too, where before capture was reported as unavailable.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`d8ff2b9`](https://github.com/brew-lab/thaumic-cast/commit/d8ff2b951513c2d16b0078bce7bf51b54ba6f688) Thanks [@skezo](https://github.com/skezo)! - feat(core): measure what captured audio contains and allow tapping it to disk

  Every captured packet is now inspected and a summary is logged every five seconds: peak, level, packets with holes of
  silence inside audio, packets identical to the one before, silent packets and clipping, with a warning when the audio
  has holes in it. Timing counters cannot see this; a source that starves still delivers the right number of samples on
  time. Setting `THAUMIC_CAPTURE_TAP_DIR` writes everything pushed into the pipeline to a WAV file per stream so a failed
  session can be listened to afterwards, and setting `THAUMIC_NO_PRIORITY_BOOST` leaves the process and its audio threads
  at default scheduling, to test whether the boost is starving the browser being captured on a small machine.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`921110c`](https://github.com/brew-lab/thaumic-cast/commit/921110c2c05b2d2af9689de4d10279848e4d538d) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop speakers when browser capture ends, and match the capture format

  Ending a browser-audio cast dropped the stream without telling the speakers, so they kept playing, grouped members
  stayed joined, and no stopped event was sent. The same teardown the socket-close path uses now runs first. Browser
  capture also built the stream from the encoder settings the extension sent, while the audio came from the capture
  device, so a non-default audio mode produced a stream header that did not describe the audio. The codec is now always
  PCM and the sample rate and channel count come from the format the capture device negotiated.

- [#228](https://github.com/brew-lab/thaumic-cast/pull/228) [`0a76a54`](https://github.com/brew-lab/thaumic-cast/commit/0a76a54f81b7f33a1469aac28b9a5bf344954d79) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): copy a running cast's URL from its speaker card

  A casting speaker's card in the Speakers view now has a "Copy URL" button, shown while the cast runs. The URL opens the cast in VLC or a browser, on this computer or another device on your network, through the listen route. It is built afresh from this computer's current address each time, so it stays right after an IP change, and it carries `.wav` for PCM casts and `.flac` for FLAC. The copy starts inside the click, so the macOS and Linux webviews allow it. A note says the player does not keep time with the speakers, and for a PCM cast on Windows a second note warns that with browser-wide capture the browser would cast it back. If the clipboard refuses the URL, it is shown selected for copying by hand.

- [#233](https://github.com/brew-lab/thaumic-cast/pull/233) [`6bb6bd8`](https://github.com/brew-lab/thaumic-cast/commit/6bb6bd8c4d2f57701edf82c7a37eca6ed8b5d9dd) Thanks [@skezo](https://github.com/skezo)! - feat(core): start every cast at a safe volume

  A cast used to start at whatever level the room was left at, so after a party it could start at 80 or more. Now a cast starts no louder than 30. A room that is louder is turned down to 30 just before the cast plays; a quieter room is left where it is, so Thaumic Cast never turns a room up to start. In a Sonos group each room is set on its own, so a quiet room stays quiet. If a room's level cannot be read, it starts at 30. The limit is in Settings, under "Start no louder than", where it can be changed or turned off.

  Before you cast, the volume slider for each speaker no longer changes the speaker straight away, so you can no longer turn up someone else's music by accident. It now sets the level the cast will start at, and shows the room's level now beside it, for example "Now 72; starts at 30". A level you set here is used for this cast only, and can be above the limit.

  A speaker shows "…" until it has reported its level, instead of a made-up 50. A speaker with a fixed line-level output, such as a Port, shows "Fixed" instead of a slider, and its volume is never changed.

  The start level is set by the desktop app or server, so both behave the same. An older desktop app or server ignores it and starts casts at the room's level, as before.

- [#249](https://github.com/brew-lab/thaumic-cast/pull/249) [`a645ab2`](https://github.com/brew-lab/thaumic-cast/commit/a645ab2a0dde33b914f409631defd0092c5c305f) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): name no product in the Copy URL help

  The lines under a casting speaker's Copy URL named VLC. They now read "Opens in a media player or a
  browser while the cast lasts. It does not keep time with the speakers." and, with browser-wide
  capture, "With browser-wide capture, this browser would cast it again, so open it in a media player."

- [#210](https://github.com/brew-lab/thaumic-cast/pull/210) [`c1a1b2d`](https://github.com/brew-lab/thaumic-cast/commit/c1a1b2dae603e3d92d0954ae336a8568fdcba508) Thanks [@skezo](https://github.com/skezo)! - feat(core): read the three speaker settings once at start-up, and say where each came from

  **Behaviour change.** Speaker monitoring, the speaker head start and clock drift correction are now settled once, when
  the app starts. Before, `THAUMIC_SPEAKER_MONITOR`, `THAUMIC_PCM_CONNECT_BURST_MS` and `THAUMIC_DRIFT_COMPENSATION` were
  read again each time a speaker connected, and there they beat both the flag and the file.
  - **Server:** a flag now beats an environment variable, which beats `config.yaml`, which beats the default, for these
    three settings as for every other. If you set both a flag and its variable, the flag is what you get.
  - **Desktop app:** an environment variable still beats the setting saved in Settings > Speakers, and the control still
    shows the variable's value and stays locked. A setting you change in the app applies from each speaker's next
    connection, as before.
  - **Both:** restart to apply a changed variable. Changing one while the app runs no longer does anything.
  - The log says, once at start-up, what each of the three is and where it came from, for example
    `pcm_connect_burst_ms = 500 ms (default)` or `speaker_monitor = off (--speaker-monitor)`.
  - `THAUMIC_SPEAKER_DIAGNOSTICS` still works, and still turns speaker monitoring on over everything else, an explicit
    off included. It now warns at start-up that `THAUMIC_SPEAKER_MONITOR=on` replaces it, and the desktop checkbox shows
    ticked and locked while it is set, where it used to show unticked.

  No setting, flag or variable is renamed, and no default changes.

- [#193](https://github.com/brew-lab/thaumic-cast/pull/193) [`644a955`](https://github.com/brew-lab/thaumic-cast/commit/644a955100483f155176286cf74fa0bb2627a400) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop reporting a compressed cast's speaker as still locking

  A speaker's buffer can only be measured on a PCM stream. For AAC and FLAC the companion nevertheless reported the speaker
  as "locking" (still measuring) for the whole cast, as if a reading were on its way. It now reports "unmeasured" for those
  streams, in its log and to the extension and desktop app, and still says when such a speaker is paused, not answering or
  playing something else. PCM casts are reported exactly as before.

- [#211](https://github.com/brew-lab/thaumic-cast/pull/211) [`87f28da`](https://github.com/brew-lab/thaumic-cast/commit/87f28da7d36d38fb73a3d7164eddba62066b704b) Thanks [@skezo](https://github.com/skezo)! - fix(server,desktop): warn about a key that is not read, and keep the good settings when one is bad

  A key in the server's config file that the server does not read, a misspelt one included, used to be dropped without
  a word. Each one now gets a warning in the log naming the key and the file, and when it is close to a real key
  (`bind_prot`, `pcmConnectBurstMs`) and the file does not have the real key as well, the warning names it and says the
  line did not set it. A file whose keys cannot be checked, because one the server does not read is written twice, gets
  one line saying so. The server still starts. A bad value for a real key still stops it, as before.

  In the desktop app, one unusable value in `settings.json` used to reset all three settings to their defaults. Each
  setting is now read on its own: the unusable one takes its default, the others keep their values, and the log says
  which one it was and that the next save of any setting replaces it in the file. A key the app does not read is warned
  about and ignored, and is gone from the file the next time a setting is saved. A setting written twice in the file
  used to count as an unusable file; the later value is now the one used.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`c43fad6`](https://github.com/brew-lab/thaumic-cast/commit/c43fad67014504b3cb9854c5bbd2d87a9066ded2) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep drift correction steady across a PCM segment switch

  Six hours into a cast, when the Playbar moved gaplessly onto the next PCM segment, its reserve seemed to jump from
  about 495 ms to about 615 ms, though nothing was heard. A speaker reports its position on the first item it was told to
  play slightly ahead of the audio (about 110 ms on a Playbar, 210 ms on a Play:1), and on an item it moves on to by
  itself from the audio. Drift correction took the jump for surplus audio, removed it for most of an hour, and dragged its
  learned clock rate from +20 to +11 ppm, which would have taken hours to win back.
  - **The step is measured and absorbed.** At a switch the monitor measures the reserve on the new segment on its own,
    compares it with the reserve just before, and takes a difference of up to 400 ms off the new segment's readings, so
    the reserve carries on where it was. The log says how big the step was. A bigger step is treated as an underrun, as
    before, and a speaker restarted onto a segment is measured as it always was. A switch that follows an underrun by a
    few minutes is not measured, so the underrun is still reported.
  - **Later switches absorb nothing.** Only the first switch after the speaker was told to play has an offset. Later
    switches are still measured, and a step over 150 ms is still an underrun, but a smaller one is logged as steady and
    left alone: absorbing each one's measuring error had added up and drifted the reading. In the field the later
    switches all read slightly negative (-5 to -17 ms); whether that is real or how the speaker reports is not yet
    known. This only matters with short test segments.
  - **Drift correction carries on meanwhile, without the step.** Until the new segment is measured (about six minutes),
    drift correction steers by the reserve from before the switch, carried on along the speaker's clock, which has none
    of the step in it; the log shows `cmd=...(carried)`. Whenever the reserve has jumped in a way that may be an
    underrun, it holds at the clock rate it has learned, at once, and learns nothing from the jump
    (`cmd=...(settle)`). Notices stand as they were during the measurement. On a link too poor to measure the new
    segment within 15 minutes, the reserve is reported as read again, and drift correction holds until the step is
    measured. With 10-minute test segments, where a switch is being measured six minutes in every ten, drift
    correction now holds a slow speaker's reserve within about 30 ms (RMS) of its level from 100 minutes on in
    simulation, where holding through every measurement had left it hundreds of milliseconds off after hours.
  - **Short segments keep an accurate clock.** The clock estimate no longer starts over at every later switch, which
    with 10-minute segments had left it tens of ppm off after hours. A first switch measured before the clock is known
    is corrected once it is, which takes out about 17 ms of average error on a 45 ppm speaker.
  - **A first rough clock estimate no longer moves the reserve.** In the first minutes of a cast the clock rate was
    estimated at -465±161 ppm for a +19 ppm speaker, and even discounted it pushed the reserve up 24 ms and drift
    correction briefly removed audio. The clock rate now only moves the reserve estimate once its error is within 50 ppm.

- [#249](https://github.com/brew-lab/thaumic-cast/pull/249) [`0ef01c6`](https://github.com/brew-lab/thaumic-cast/commit/0ef01c6d353057b2c11f41c4bbf51ddd3df27e43) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep the Server's address as it is shown when copying it

  Pressing Copy address on the Server page changed the address shown from `192.168.2.169:49400` to
  `http://192.168.2.169:49400`. The shown address now stays as it was; the clipboard still gets the
  `http://` address, which a browser or a player can open.

- [#195](https://github.com/brew-lab/thaumic-cast/pull/195) [`e606ab8`](https://github.com/brew-lab/thaumic-cast/commit/e606ab8a9f181dbf50c39477013c8b0a9009cef1) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop): show a proper message where a code or the wrong text showed

  A few messages appeared as an internal code, such as `error_offscreen_unavailable`, when a cast failed to start. They
  now read as sentences. Adding a speaker by IP address in the desktop app always gave the same vague line; it now says
  whether the address could not be reached, is not a Sonos speaker, or is not an IP address at all.

  On Mac and Linux the extension no longer recommends browser-wide capture when audio is dropping, since that setting
  only exists on Windows, and the desktop app's first-run screens no longer flash the Windows wording before showing
  your platform's. When a speaker cut out because its head start had already been used up, the notice no longer claims
  the Wi-Fi delay was longer than the head start.

  Counts now read correctly for one: "1 speaker", "+1 other", "late 1 time". The button on a connection error reads
  "Try again" when nothing was found and "Reconnect" only when a connection was lost. The tray tooltip after Stop All
  Streams is two plain sentences, and appears only when a cast from another machine was stopped. A settings or
  codec-detection failure in the extension now shows its translated message, not the raw error.

- [#203](https://github.com/brew-lab/thaumic-cast/pull/203) [`6d543d8`](https://github.com/brew-lab/thaumic-cast/commit/6d543d84fdc1860e532368b457e6e5d62aab218a) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop,server): give four messages the facts they were missing

  When Chrome refuses to let a tab be cast, the extension now shows the reason Chrome gave, where it gave one. Before, it
  could only say that no reason was written down.

  When one speaker drops out of a cast that is still playing on others, the extension now says the cast carries on
  without it. It used to show the same line as when the whole cast ended, which for some reasons told you to cast again
  while the cast was still running.

  In the desktop app, a notice that tells you to turn on clock drift correction now has the "Open Settings" button, as
  the notices about the speaker head start already did. With the button there, those notices no longer spell out where
  in Settings to look.

  Thaumic Cast Server now prints the address to enter in the extension once it is listening, for example "Listening on
  port 49400. The extension wants http://192.168.1.20:49400".

- [#199](https://github.com/brew-lab/thaumic-cast/pull/199) [`b2d3fd5`](https://github.com/brew-lab/thaumic-cast/commit/b2d3fd546d88fe4be39c0b289ff5dcd4502bd0bb) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): rewrite the Speakers and Server views, the first-run tour and the tray menu

  The desktop app's Speakers and Server views, its first-run tour and its tray menu have been rewritten. Ending casts
  says "Stop all casts" everywhere, the scan button says "Ask again", and each Server action now says what it will
  cost, such as "Closes Thaumic Cast and opens it again, which ends every cast on the way." Adding a speaker by IP
  address explains what went wrong and what to check. The Settings view is unchanged.

- [#197](https://github.com/brew-lab/thaumic-cast/pull/197) [`0853a4d`](https://github.com/brew-lab/thaumic-cast/commit/0853a4d580f8166865ce519afba5d7318c88644b) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop): reword the speaker notices and the late-audio notice

  The notices that appear when a speaker cuts out, nearly cuts out, runs low or has a fast clock now say what happened
  first, with the figures, and end on what to set: "Kitchen cut out: the Wi-Fi stalled for 600 ms, and a 500 ms head
  start lasts 500 ms. Set it to 750 ms." The notice for audio reaching the companion late is reworded the same way. The
  unplayed audio at a speaker is called its reserve throughout, and both buttons now read "Open Settings". Nothing about
  when a notice appears has changed.

- [#213](https://github.com/brew-lab/thaumic-cast/pull/213) [`8c2e81c`](https://github.com/brew-lab/thaumic-cast/commit/8c2e81cf40eabc3930705052d24154113999212a) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop): reword the settings pages

  Every label and line of help on the extension's Settings page and in the desktop app's Settings view has been
  rewritten. Each line of help now says what the setting does and when a change takes effect: the extension's audio,
  video sync, keep-awake, speaker and capture settings from the next cast you start, and the desktop app's speaker
  settings when a speaker next connects.

  The settings use the same words as the notices: reserve, speaker head start, smoothing and clock drift correction.

  Some labels have changed, so here is where things went:
  - Extension: "Server" is now "Companion", with "Find it automatically" and "Enter the address". "Audio Quality" is
    "Audio". "Here Be Dragons" is "Finer points". "Video sync controls" is "Video sync". "Synchronize speakers" is "Play
    speakers as one group".
  - Desktop app: "Keep an eye on speakers" is "Speaker monitoring". "Hand-added" is "Added by IP address", and its
    button says "Remove speaker".

  The Quality names (Economical, Sensible, Luxurious, Bespoke) are the same. No setting behaves differently.

  The server's install script now prints "Server address", the name of the field the address goes in.

- [#137](https://github.com/brew-lab/thaumic-cast/pull/137) [`0342009`](https://github.com/brew-lab/thaumic-cast/commit/0342009aabfdc4848dd44e49363793d8e0040e98) Thanks [@skezo](https://github.com/skezo)! - fix(core): recover audio quality after stalls instead of skipping until restart

  After any underrun the cadence stream resumed on the very first frame, leaving the jitter buffer empty; with browser
  (WASAPI) capture delivering exactly one packet per tick it could never refill, so every later hiccup was an audible
  skip until the app was restarted. Playback is now held on silence until the queue is back at the configured jitter
  depth, with a timeout of twice that depth counted from when frames resume, and frames that arrived just before a
  tick no longer count as an underrun. On Windows, audio the engine discarded (`DATA_DISCONTINUITY`, measured from the
  device position and bounded by wall-clock time) is backfilled with the same duration of silence starting with a
  fade-out, packets flagged silent are zero-filled, and the first packet after a loss is faded in. Stream summaries now
  report `rebuffers`.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(core): echo the playback call id and say the companion regroups

  The desktop app and server now copy a `START_PLAYBACK` request's `callId` onto the `PLAYBACK_RESULTS` or
  `PLAYBACK_ERROR` that answers it, so the extension can ignore a late reply to an earlier request instead of taking it
  for the answer to a retry. `/health` now says `regroup: true`, which tells the extension that this companion plays the
  rooms it names as one Sonos group and puts moved rooms back afterwards. An older extension ignores both.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(core): join rooms added to a running cast to its group

  A room added to a cast that is already playing now joins the cast's Sonos group, so it plays in step with the rest,
  instead of playing its own copy of the stream. It is set to its start level first. If it led a Sonos group of other
  rooms, it hands that group on (their music starts again from the top) and goes back to it when it is removed from the
  cast or the cast stops. Asking a cast to play its own rooms again, as a resume does, changes no volume and moves
  nothing; a room someone has since moved to another group in the Sonos app is left there, and the cast stops counting
  it.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(core): put rooms back into their Sonos groups when a cast stops

  When a cast stops, or a room is removed from it, each room that left a Sonos group for the cast goes back into that
  group, under whoever leads it now: if the group's old leader left for the cast, the room joins the speaker Sonos
  promoted in its place. A room is only put back if nothing else has regrouped it since: a room someone moved in the
  Sonos app, or took for other music, is left where it is. Rooms that were already grouped with the room leading the
  cast stay grouped. Two groups merged for a cast come back as two groups. A room is put back without a Play command,
  so it picks up whatever its group is playing, and a group the household paused stays paused. A room that left its
  group but then could not join the cast is put back at once. When the cast's leading room is removed, another room
  takes the cast over and the removed room goes back to its own group. A room that cannot leave the cast stays where
  it is, and the room it still follows is not put back, so no room is ever told to join while another follows it. When
  the room leading the cast switches to other music, the rooms following it play that music with it, so the cast lets
  them go too and Stop leaves them alone. A room the companion is itself stopping, handing on or putting back is never
  taken for one switched to other music, so removing the leading room cannot end the cast, and a Stop reports its rooms
  as stopped, not taken. A Stop that comes while a cast is still joining rooms waits for it, so every room it joined goes
  back. At shutdown, and on Stop all casts, stopping and putting rooms back gets a few seconds in all, across every
  cast, counted once any cast still joining rooms has finished. This replaces a restore that never ran for casts started
  from the popup.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(core): cast to rooms as one Sonos group

  A cast can now name the rooms it plays, and the desktop app or server plays exactly those rooms as one Sonos group.
  Rooms you did not pick keep playing whatever they were playing. If the rooms you picked are already one Sonos group,
  nothing is regrouped. Otherwise the cast is led by a group made only of rooms you picked, if there is one, and each
  other room leaves its Sonos group, is set to its start level, and then joins the cast. A room that led a group of
  rooms you did not pick hands that group on first, and the music there starts again from the top. A home theatre or
  stereo pair counts as one room, and its satellites are never sent anything. If the room leading the cast cannot
  play, no other room is touched; if one room cannot join, the others still play and that room is reported on its own.
  Only one regroup runs at a time, and each one reads the grouping fresh from a speaker before it starts, asking the
  chosen rooms first; if no speaker answers, the cast moves nothing and every room is reported, rather than planning
  from a grouping that may be out of date. Rooms added to a cast whose leading room someone else has regrouped are
  refused rather than given a second leader.

  A cast that takes a room from another running cast leaves that cast playing in the rooms it keeps. When the room
  taken leads the other cast, the other cast is handed on to one of its remaining rooms first, as Remove does, rather
  than stopped with it or left for Sonos to hand on unseen, which ended it. A room taken that only follows the other
  cast leaves its group and is never sent a Stop, which belongs to its whole group.

  A cast to a single room now reads and follows that room's own level as a cast to several rooms does. A room that
  left its Sonos group to play alone has no level of its own on record, and a room standing alone could have lost its
  first report, so such a room showed "…" in place of its level for as long as it played.
  A room's level is asked for once more if the first read as it joins fails. A room switched to other music leaves the
  cast's level following even when no room follows it, so a later cast reads its level afresh.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - refactor(core): retire the old speaker-sync join, keeping older extensions working

  An older extension with "Play speakers as one group" on still gets one Sonos group, but it is now formed the new
  way: every room of the speakers it names plays together, no speaker that leads other rooms is told to join another
  group while those rooms still follow it, and the rooms go back into their groups when the cast stops. The extension
  hears only about the speakers it named, so it shows no extra rows, and removing one of them takes the rest of its
  group along, as before. With the setting off, each speaker still plays its own copy of the stream, as before.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`bfdf4ea`](https://github.com/brew-lab/thaumic-cast/commit/bfdf4ea18645fd0fdd8fac7a0fa5e30a2abe1b10) Thanks [@skezo](https://github.com/skezo)! - fix(core): treat a connection's declared end as an end, not a stall

  Each PCM connection now knows where the speaker takes it to end (the WAV header plus its data size, or less with a
  declared length or a test cap). From 2 s before that end until the connection closes, the speaker monitor samples no
  acknowledgement lag, measures no stall, decides no notice (head start ran out or close, running low, drift) and warns
  of nothing, the link verdict is not judged, and drift correction holds; the report line says `end=declared`. An end
  there is logged as `HTTP stream ended normally at its declared end` with the declared length, not as a stall, and the
  monitor's connection summary says the same. A speaker still reading a minute past its declared end is not honouring
  it, and is measured as before. This guards the segment ends the continuation work adds, and fixes the end line of a
  cast to a Playbar that reached the 4 GiB WAV length after 6h12m: it read on about 9 s past the length, hung up, and
  was logged as `(stalled)`.

  It does not remove the `head_start_ran_out` notice ("Wi-Fi held back 505 ms") raised in that cast. That came from a
  report about 8 s before the end: a single 88 ms acknowledgement lag on a reserve drift had drained to 83 ms, on a
  link judged poor, which the notice read as Wi-Fi holding back the whole head start. It is a separate problem.

- [#225](https://github.com/brew-lab/thaumic-cast/pull/225) [`88566a8`](https://github.com/brew-lab/thaumic-cast/commit/88566a8909eadea004760bf0551dd211991a199e) Thanks [@skezo](https://github.com/skezo)! - chore(deps): update the Rust dependencies, including quick-xml 0.42 and Tauri 2.12

  Takes the Rust updates dependabot proposed in [#188](https://github.com/brew-lab/thaumic-cast/issues/188) (tokio, reqwest, serde_json, mdns-sd 0.21, uuid, thiserror, Tauri 2.12 and its plugins, and others), and moves the Sonos XML parsing to quick-xml 0.42, which reads element names, attributes and text as UTF-8 strings rather than bytes. The parsed results are the same; the only difference is that a speaker reply that is not valid UTF-8 is now rejected rather than read with replacement characters. `windows-core` stays at 0.62 to match the `windows` crate.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`cd68ff2`](https://github.com/brew-lab/thaumic-cast/commit/cd68ff2463150a62dbb722ec0ca9cc37f7aa20b0) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): add the speaker head start setting and show speaker notices

  Settings > Speakers gains a speaker head start select (Off, 250, 500, 750, 1000, 1500 or 2000 ms; a value set by hand
  in settings.json shows as Custom), saved with the other desktop settings and applied from each speaker's next
  connection. When `THAUMIC_PCM_CONNECT_BURST_MS` is set, the select shows its value, is disabled, and says why. The
  "Speaker monitoring" description now says what the monitor measures and that turning it off also turns off
  speaker notices. The Speakers view shows the speaker notices the core decides for each speaker playing a stream,
  worded as in the extension, with an Open settings button for head-start advice. A notice shows only while its speaker
  plays the stream it is about, and the notices clear when speaker monitoring is turned off. A dismissed notice stays
  dismissed while it is repeated, and the same head-start advice for the same speaker stays dismissed for 24 hours or
  until the app quits, whichever comes first. The onboarding note on expectations now says audio reaches the speakers
  about a second after it plays.

- [#226](https://github.com/brew-lab/thaumic-cast/pull/226) [`a96e3b3`](https://github.com/brew-lab/thaumic-cast/commit/a96e3b38ecb5e4f0753d779daf156665c9ddbf23) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): say a speaker is in use when something else is playing on it

  A speaker card read "Playing" whenever the speaker played anything, so a speaker playing from another app looked the same as one playing a cast of ours. It now reads "In use", in an amber badge, when something else is playing on it. "Loading", "Paused" and "Not playing" are unchanged, and a speaker with one of our casts still reads "Casting".

- [#261](https://github.com/brew-lab/thaumic-cast/pull/261) [`c688195`](https://github.com/brew-lab/thaumic-cast/commit/c688195ac71f07f503e3d2d44c20ec8ac0c5edd0) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): name the browser plainly in the extension step of onboarding

  The extension step said the extension "lives in Chrome", though it works in Edge, Brave and other
  browsers built on Chrome too. It now says "The half that lives in your browser", lists the
  browsers, and its store button reads "Install from the Chrome Web Store".

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`0a7c6b6`](https://github.com/brew-lab/thaumic-cast/commit/0a7c6b67299c159410efc4eaa8d27a1c922d653e) Thanks [@skezo](https://github.com/skezo)! - feat(core): drive clock drift correction from the speaker monitor

  No two clocks agree exactly: a Sonos Playbar in the field plays about 20 ppm faster than audio arrives, so its reserve
  drains about 1.2 ms a minute and a 500 ms speaker head start reaches the low floor after roughly five hours. The core
  now has a controller that holds each speaker's reserve at the level its head start settled at, by commanding the PCM
  rate adapter to stretch or squeeze the audio by at most 150 ppm. It steps on every 30 s reserve estimate: a
  proportional term beyond a deadband that follows the estimate's half-width, a gentler damping term inside it, and an
  integral that learns the speaker's clock, is kept across reconnects and casts (by speaker UUID where the topology
  knows it), never winds up against the cap, and is frozen on held or unlocked estimates. The command holds while the
  estimate is unlocked and ramps to 0 after 30 minutes unlocked or 10 without answers; it is refreshed every 500 ms, so
  if the monitor stops the cadence's watchdog drops it to 0 within 30 s. The reserve estimate and the time to the floor
  use the net rate (the clock less the correction applied), video sync counts the audio inserted, and the 30 s
  `[SpeakerMonitor]` line shows `cmd` (or `would_cmd`), the integral and `ins`. Speaker health reports carry `driftMode`,
  `commandPpm` and `netInsertedMs`; a `drift_saturated` notice says when correction is pinned at its cap and the speaker
  will still run low, and an uncorrected drift notice now adds that turning correction on keeps the speaker topped up.

  The mode is `on`, `observe` or `off`, read per connection and `off` whenever speaker monitoring is. With `observe`
  the controller works out and logs what it would command while the audio goes out byte for byte as captured; the
  default is set in the `drift-default-on` changeset. The desktop app offers an On/Off toggle under Settings > Speakers (Off keeps observing), disabled while
  "Speaker monitoring" is off; the server takes `drift_compensation` in its config or `--drift-compensation`, and warns at startup
  when it is set but the speaker monitor is off. `THAUMIC_DRIFT_COMPENSATION` outranks both.

- [#196](https://github.com/brew-lab/thaumic-cast/pull/196) [`a759d82`](https://github.com/brew-lab/thaumic-cast/commit/a759d821816821449dc51129d2cef7d7336deecb) Thanks [@skezo](https://github.com/skezo)! - feat(core): turn clock drift correction on by default

  No two clocks agree exactly, so over a long cast a speaker slowly uses up its head start and eventually cuts out.
  Clock drift correction stretches or squeezes the audio by a tiny amount (at most 150 parts per million, far too little
  to hear) to keep each speaker topped up. It is now on unless you say otherwise. In long runs on a Playbar and a Play:1
  (3 and 9.4 hours) it held each speaker's reserve within a few milliseconds of where it started, where an uncorrected
  speaker lost about 85 ms in the first hour.
  - **Desktop app:** "Clock drift correction" under Settings > Speakers starts ticked. A setting already saved in
    the settings file is kept; no released version has one, so this only affects builds made from the main branch since
    the option was added, where saving any speaker setting also stored the old `observe`. Unticking it leaves the audio exactly as captured and keeps logging what correction would do.
  - **Server:** a config file without `drift_compensation` now gets `on`. A config file that sets it keeps its value;
    write `drift_compensation: observe` (or `off`) to go back.
  - `THAUMIC_DRIFT_COMPENSATION` still outranks both.
  - Correction needs speaker monitoring ("Speaker monitoring" / `speaker_monitor`), which is also on by default.
    With monitoring off, correction is off, as before.
  - PCM casts only, as before.
  - With correction on, a PCM cast that has to restart at a segment boundary keeps up to 2 s of the pause as extra delay
    and pays it back gradually, instead of rejoining with only its head start.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`ec00cd8`](https://github.com/brew-lab/thaumic-cast/commit/ec00cd86d07b0811bd08cdb3740caa5520a49434) Thanks [@skezo](https://github.com/skezo)! - fix(core): let drift correction learn a speaker's clock from its measured rate

  Drift correction learned how fast a speaker's clock runs from the reserve alone, slowly: on the Playbar (+19 ppm) it had
  learned +6.7 ppm after half an hour and +12.9 after an hour, and reached about +18.4 at 93 minutes and +20.4 at 103.
  Meanwhile the reserve sat off its level (on a Play:1 about 45 ppm slow, 80-100 ms high) and the correction was busier
  than it needed to be. The monitor measures the same clock rate directly, and after 35-45 minutes of an unbroken cast it
  claims a standard error under 10 ppm.

  From then on each reserve estimate also draws the learned rate a little way towards the measured one, never more than
  0.5 ppm at a time, so a 20 ppm gap takes about 20 minutes to close: the more precise the measurement and the less the
  correction has learned about the speaker yet, the further. The measured rate's standard error says how much it
  scatters, not how far off it is, and late in a cast it claims too little (the Playbar's claimed ±0.5 ppm while it moved
  by 3.5), so it counts as no better than ±3 ppm. A measurement over less than 30 minutes draws nothing. The monitor line
  shows how long the correction has learned the speaker and how far the measurement drew it on each report
  (`I=+17.7 taught=93m pull=+0.12ppm`).

  In simulation, over casts to speakers from 60 ppm fast to 45 ppm slow, the learned rate is a median 3.2 ppm off an hour
  in, where it was 10.8, and the reserve settles within 40 ms of its level about 20 minutes sooner. On the speakers that
  drift, it overshoots its level after the first half hour by a median 4.2 ms where it did by 10.2 (90th percentile 13
  where 19). Not every cast gains: about 5% of casts to a new speaker overshoot a little more than they did, by up to
  9 ms, and about 10% of those to a speaker the correction has partly learned already, by up to 10 ms. A speaker the
  correction has learned during an earlier cast is barely moved. With 10-minute test segments the measurement is precise
  by the hour and the same holds.

  A switch away from the item the speaker was told to play now always restarts the clock measurement, as it did only
  after an item of three minutes or more: after a two-minute first item the reporting step left in the measurement put it
  a mean 10-12 ppm off at 40 minutes in simulation, just as it starts to draw the learned rate.

- [#238](https://github.com/brew-lab/thaumic-cast/pull/238) [`08418b9`](https://github.com/brew-lab/thaumic-cast/commit/08418b9126a375f446369a34f2dfc2a4faa1bede) Thanks [@skezo](https://github.com/skezo)! - fix(ui): make the design system hold up on every browser the apps support

  On the desktop app's older WebKit (macOS 13 and Linux), cards keep their edge, fields and lists keep their
  fill, headings and warning glyphs keep their colour, and "Casting now" no longer disappears. The desktop app
  now needs macOS 13 or later with its Safari updates, and the extension Chrome 125 or later; both are written
  into the builds.

  Settings line up: every setting's control ends in one column and its help starts at one edge, and the note
  under a switch keeps clear of it. Pages no longer shift sideways when a scrollbar appears on Windows, and the
  page titles and spacing follow the width of the column rather than the window. Notices and toasts arrive with a
  short fade instead of jumping in, folds open and shut smoothly where the browser can, and a speaker's address
  field grows with the address. Pressing a button on the desktop app no longer changes its corner where the
  browser cannot draw the full shape, numbers that update keep their place, and the popup's setup screens are as
  tall as their content. Nothing changes in how casting works.

  A review pass on top: a pressed or open dropdown keeps showing its value, the theme switch no longer
  covers its label in a narrow settings card, and on/off settings read like every other setting, with
  their help in the same place and size. A paused speaker on the desktop reads "Paused", never the raw
  state, and the badge sits beside the speaker's name. Numbers on the Server page line up with the text
  beside them, a toast's message is never cut short, Undo can show that it is working or that it failed,
  pressing Esc to hide a tooltip no longer dismisses a toast, controls inside a disabled group look
  disabled, a click anywhere in a text field's box puts the cursor in it, and the popup's room list no
  longer scrolls inside itself. "Start no louder than" shows its level.

  After the owner's review: status colours are one set throughout, so every red, amber and green
  matches its swatch, and "Stop all casts" uses the same red as the rest. Buttons keep their shape
  when pressed, "Stop" and "Stop all casts" respond to hover, focus and press like every other
  button, and a button that shows "Working…", "Done" or "Try again" fades between them without
  changing size. Ticking a checkbox is one smooth movement, the Appearance switch fades between
  choices, and the dropdown's options take the shape instead of its box. Folds open and shut
  smoothly and the fold's heading stays still when pressed. The speaker reserve reading on the
  desktop is a name and a value over a full-width bar, status dots line up with their words, the
  busy badge is evenly spaced, the radio dot is centred, and the logo sits level with the name in
  the desktop sidebar.

  A last motion pass: a button's old words leave before its new ones arrive, so they never overlap,
  and a button with an icon keeps its words centred. A button that is working keeps its shape under
  the pointer. The Appearance switch's words change colour ahead of their fill, a switch no longer
  stretches when pressed if reduced motion is on, and on macOS and Linux a fold's content fades in
  with its arrow. A fold's heading now shows its hover and press layer.

  The shape follows the press: buttons, switches, checkboxes and the other controls only change
  colour when the pointer passes over them, and take their angled shape when focused from the
  keyboard or pressed. A quick click, a tap, Enter or Space plays the whole change and back, even
  on a button that starts working from that click, and nothing shrinks when pressed. With reduced
  motion on, the shape changes at once. A list opened with the mouse no longer outlines its chosen
  option.

  The Copy button beside an address or a cast's URL changes to "Copied" and back in one smooth
  movement, without a jump at either end, and is no longer a little too narrow for its words. On
  Windows, the dropdown's open list no longer leaves an empty strip down its edge.

- [#245](https://github.com/brew-lab/thaumic-cast/pull/245) [`def918c`](https://github.com/brew-lab/thaumic-cast/commit/def918c1c5eac007d1de2cdcc583fdc5bf038b68) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop): apply the voice pass to the new strings

  Some of the wording added with the new popup, settings page and desktop app is plainer now. With
  no room chosen, the cast bar says "Choose a room to cast to." The notices for the cast limit, a
  cast already running, an old companion, a speaker that dropped off and an address that gave
  nothing usable say what happened in fewer words. A saved set with a missing room reads "Kitchen is
  not answering, so only Den plays." The popup's setup counts rooms, as the desktop's does. The
  desktop's copy field says "Copying did not work" when the clipboard refuses. Every "Try again"
  button now uses one string per app.

- [#136](https://github.com/brew-lab/thaumic-cast/pull/136) [`bb3da36`](https://github.com/brew-lab/thaumic-cast/commit/bb3da36f91ad14ad55e23e5f35bddd419146cf04) Thanks [@skezo](https://github.com/skezo)! - feat(extension): ask for permission to reach a companion on another machine

  When you enter a custom server URL and click Connect (previously "Test"), Chrome now prompts once to allow that address, scoped to that
  origin only. This replaces the companion's CORS layer, which trusted every installed browser extension and wrapped the
  API in middleware; the HTTP API no longer sends CORS headers.

- [#134](https://github.com/brew-lab/thaumic-cast/pull/134) [`e4121e2`](https://github.com/brew-lab/thaumic-cast/commit/e4121e2f3bfb5e701b6e0d2ef704d565bfee2329) Thanks [@skezo](https://github.com/skezo)! - fix(core): allow the extension to reach a companion on another machine

  The extension only has host permission for `localhost`, so every request to a remote headless server was blocked by
  CORS. The HTTP API now answers CORS for `chrome-extension://` and `moz-extension://` origins only; regular web pages
  remain unable to read responses.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`2449f4b`](https://github.com/brew-lab/thaumic-cast/commit/2449f4b2f4158b5ebb49c322198430bbf9a6d549) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop blaming the first-connection wait when a speaker rejects the stream at once

  When a speaker's first connection ended within 100 ms of its first bytes, the log still said the first-connection wait
  was not survived and suggested a shorter speaker head start. A speaker that hangs up that soon has already sat through
  the wait, so the warning now says the speaker ended the connection right after the stream started, which can mean it
  rejected the stream (for example an invalid WAV header), unless the cast was stopped. An end later than that keeps the
  wait-specific warning.

- [#192](https://github.com/brew-lab/thaumic-cast/pull/192) [`0102d46`](https://github.com/brew-lab/thaumic-cast/commit/0102d468dde27a1ce38cb00835fafbd6b6d51d56) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep a very long track title from corrupting an AAC stream

  The title sent to a speaker inside an AAC stream has a size limit of about 4,000 bytes. A longer title (or a shorter one
  with many apostrophes, each of which takes three bytes once sent) overflowed the size marker, so the speaker read the
  title text as audio. A title over the limit is now shortened to fit, without splitting a character.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`0b9769b`](https://github.com/brew-lab/thaumic-cast/commit/0b9769b84fc3aacb3abd6c52e27720eaf17756a9) Thanks [@skezo](https://github.com/skezo)! - fix(core): log a grouped member's grace ending at debug when it still plays

  After every grouped gapless switch the log said a speaker joined to the coordinator "did not report PLAYING within
  5000 ms". Members report nothing at all through a gapless switch and their recorded state stays PLAYING, so that is
  the normal path: it is now logged at debug, and at info only when the state clients are then shown is not PLAYING
  (STOPPED after a restart, say). The line names that state. The member is released after the grace as before.

- [#251](https://github.com/brew-lab/thaumic-cast/pull/251) [`4e71196`](https://github.com/brew-lab/thaumic-cast/commit/4e71196eebc76772e05504ab1cc2761a080002c4) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): use the new mark for the app and tray icons

  The app icon is now the new mark, the broadcast arcs round an octagon, in purple on a clear background, as
  large as the icons of the apps beside it. All four arcs show at every size, and the smallest sizes are drawn to
  the pixel so they stay sharp. On macOS the mark sits on a deep purple rounded square shaped like other Mac
  apps' icons, so macOS does not put it on a grey tile. The tray icon draws the octagon as an outline while idle
  and fills it while something casts; its sizes, colours and light and dark variants are as before.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`8dd0624`](https://github.com/brew-lab/thaumic-cast/commit/8dd06246e7bb9d46cd97738c3a707b68ff199ed1) Thanks [@skezo](https://github.com/skezo)! - fix(core): blame the clock, not Wi-Fi, when drift drained a speaker that then ran out

  Six hours into a cast the Playbar's clock (+19.3 ppm) had drained its reserve from about 510 ms to about 83 ms. One
  acknowledgement lag of about 88 ms on its always-poor link then put the acknowledged reserve at -5 ms, and the speaker
  was told "Wi-Fi trouble held back 505 ms of audio" with a 750 ms head start as the fix. Both were wrong: 505 ms was the
  head start less the minimum, most of it taken by the clock over hours, and a longer head start drains the same way.
  - **Drift first.** A speaker whose clock drained at least half of what its reserve lost before a stall came, by the
    rule running low's drift cause uses and judged from the reserve's median rather than a minimum the stall pulled down,
    gets no head-start notice for a stall that runs it out, whether or not the reserve was below the floor yet. Running
    low, with `cause: "drift"`, says what happened and offers drift correction and a restart. An underrun seen only as
    an offset step is judged the same way from the window before the break, when that was already running low.
  - **Unless the stall alone was too much.** A stall that would have run the speaker out from a full reserve too (more
    than the head start less its floor) is still a head-start notice, and on a drift-drained speaker it reports the
    stall measured, never the head start less the minimum.
  - **A poor link no longer hides the drift.** Running low's drift cause no longer requires a good link: a speaker whose
    link is always lossy drifts like any other, and a poor link alone never turns a drift-drained reserve into a Wi-Fi
    notice.

  A thin reserve hit by a loss burst the clock does not explain (the 2026-09-28 Playbar underrun) is a head-start notice
  as before.

  A standing notice that gains its cause in place is now logged, under the same id.

- [#270](https://github.com/brew-lab/thaumic-cast/pull/270) [`bd66bc3`](https://github.com/brew-lab/thaumic-cast/commit/bd66bc345411b58c290a2167cf8b0e7fe9fbefe9) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep the onboarding's buttons at the bottom of the window

  The onboarding's footer (Skip, Back and Carry on) sat straight under each step, so it moved up
  and down from one step to the next and left empty space below it. It now sits at the bottom of
  the window on every step and at every window size, with the step top-aligned above it. A step
  taller than the window scrolls above the footer, which stays in the same place.

- [#236](https://github.com/brew-lab/thaumic-cast/pull/236) [`a1f4b8a`](https://github.com/brew-lab/thaumic-cast/commit/a1f4b8a8ab6f702d4c896ebe8987da2ac051ba84) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): say "Paused" on a paused speaker's card

  A paused speaker's card in the Speakers view showed the raw state name "PAUSED_PLAYBACK" instead of "Paused". It now says "Paused", and a test checks that every state a speaker can report has a label.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`82ee895`](https://github.com/brew-lab/thaumic-cast/commit/82ee89570e9835f8d656cfc082a7230441e6637e) Thanks [@skezo](https://github.com/skezo)! - fix(core): serve PCM streams chunked so a cast to a Playbar no longer stops after 3h06m

  A PCM cast to a Sonos Playbar stopped after 3h06m, exactly 2^31 bytes at 48 kHz stereo: PCM declared a
  `Content-Length` of 4294967295, and the Playbar caps a declared length at 2^31. PCM is now served like every other
  codec, with no `Content-Length`: chunked to an HTTP/1.1 client, and to an HTTP/1.0 client as an HTTP/1.0 response that
  ends only when the connection closes. The WAV header still declares 0xFFFFFFFF in both size fields, and with no length declared
  the Playbar played on past the 2^31 boundary in a field test with its reserve intact. A run then stopped at exactly
  2^32 bytes (6h12m50s): the header's 0xFFFFFFFF is a length the Playbar obeys, so a cast now stops after 6h12m instead;
  continuing past it is a follow-up. The fixed length was first added because Sonos was thought to stutter on chunked WAV; that
  stutter was the speaker's thin reserve, which the speaker head start fixed. `THAUMIC_PCM_HTTP_FRAMING=length` still
  serves the old 4294967295-byte length for comparison, and `close` stays available, both experimental. The speaker
  monitor's acknowledged-bytes lag counts the chunk framing, so it stays right on a chunked PCM connection.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`e9e0686`](https://github.com/brew-lab/thaumic-cast/commit/e9e0686602428ca431ff8a3ed98803cce17c6c0f) Thanks [@skezo](https://github.com/skezo)! - feat(core): send each speaker a burst of audio when it starts fetching a PCM stream

  A PCM (WAV) stream was paced at real time from its very first frame, so a speaker never held more than a few tens of
  milliseconds of audio ahead of its playhead, and a Wi-Fi loss burst longer than that was heard as a stutter. Raising the
  network buffer only deepened the server's own queue. When a speaker's fetch starts, including a reconnect or resume, the
  server now sends it up to 500 ms of already-captured audio as fast as the connection takes it, then paces the rest
  exactly as before, with the full jitter buffer still queued on the server. A speaker's first connection waits, before
  the response starts, until the stream holds the burst as well as the jitter buffer (700 ms at the defaults, counted from
  the stream's first frame), so a fresh cast gets the whole burst. That wait is not capped, so a large burst adds as much
  to it; it is logged, and so is whether the speaker kept its connection through it, which shows whether a speaker accepts
  a long one. A resume is never delayed and bursts only what the stream holds beyond the jitter buffer, never padding with
  silence. End-to-end latency grows by the burst; the playback epoch is anchored to the first burst frame, so video sync
  and the speaker monitor's reserve account for it. A PCM stream's ring now holds the largest burst plus the largest
  jitter buffer, which also fixes jitter buffers above 500 ms being silently capped at 500 ms. Compressed codecs are
  unaffected. The burst, called the speaker head start in the apps, is set in the desktop app under Settings > Speakers
  (Off, or 250 to 2000 ms), with `pcm_connect_burst_ms` in the server's config.yaml, or with
  `THAUMIC_PCM_CONNECT_BURST_MS`, which outranks both (0 turns it off, at most 2000). It applies from each speaker's next
  connection, to PCM casts only.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`b52baa9`](https://github.com/brew-lab/thaumic-cast/commit/b52baa9d349a1a334e9d923374e38ad914daf1f1) Thanks [@skezo](https://github.com/skezo)! - feat(core): queue the next PCM segment for a gapless handoff

  A PCM cast now moves from one segment to the next with no audible switch. Ten seconds after the coordinator reports
  PLAYING on a segment, the server queues the next one as its next item (`SetNextAVTransportURI`, with the same
  broadcast DIDL-Lite the cast starts with). A Sonos speaker fetches it the moment the current segment's body ends, plays
  out what it holds and switches with no STOPPED: in a hardware probe on S2 86.10 a Playbar switched about 1.2 s after the
  server's end and a Play:1 group about 3.8 s after, three boundaries out of three each, and the switch could not be
  heard. The playout carries on sample for sample, so nothing is skipped or repeated.
  - **Never two ahead.** Only the segment after the one the speaker reports playing is queued, never the one after that
    while the next is still pending (the probe skipped a segment doing that during a pause). A queue that an event shows
    cleared, by a `SetAVTransportURI` or a resume, is queued again; the new `NextAVTransportURI` field of the GENA
    transport event says what is queued. Sonos shows a queue cleared by `SetAVTransportURI` only on the STOPPED or
    TRANSITIONING after it, so that event drops the queued segment and the PLAYING after it queues it again. Nothing is queued while paused, during a switch, or with less than 15 s of the
    segment left (a Play:1 fetches a queued item at once and holds that fetch about 10 s; it is served just the header
    and takes no audio).
  - **Restart as the fallback.** A speaker that stops on the old segment although the next was queued is restarted exactly
    as before, with every guard: a STOPPED that lasted a second and is confirmed by asking, never while the speaker still
    plays or is paused, and not at all once it fetched the next segment itself. `Continuation fallback` is logged with
    `reason=stopped_on_previous` or `no_fetch`, and the speaker (by UUID) is restarted at every later boundary until the
    server restarts, without queueing. A speaker that refuses the queued item twice is treated the same way
    (`reason=soap_error(…)`).
  - **The switch stays invisible.** From 2 s before a segment's end until the speaker plays the next one, its transport
    state and that of every speaker joined to it are held from clients, as for a restart. A handoff now ends only on
    PLAYING on the segment the speaker fetched, not on a late PLAYING on the old one while it plays out what it holds.

  `THAUMIC_PCM_CONTINUATION` takes `auto` (the new default: queue, and restart a speaker that does not follow), `next`
  (queue every time, still restarting a boundary that is missed), `restart` (never queue) or `off`. The plan was to keep
  `restart` as the default until a field test proved the queued handover; the probe already did on a Playbar and on a
  Play:1 group, so `auto` is the default now rather than in a later change. `THAUMIC_PCM_SEGMENT_DIDL=track` describes a
  queued segment as an `object.item.audioItem.musicTrack` with its duration and size, for comparison only: a Playbar then
  fetches it early and past its end, and Sonos ignores the duration anyway. Each boundary logs `Continuation armed`,
  `Continuation fetch`, `Continuation joined` and `Continuation playing` with `mode=next` and `stops_seen`, the number of
  STOPPED events the switch showed (0 when gapless).
  `audible_gap_ms` in `Continuation playing` is 0 for a switch with no STOPPED and no restart, however long the speaker
  took to report PLAYING on the next segment (a group's coordinator takes about 3.8 s while it plays out what it holds);
  it is measured only from a STOPPED, or for a restart without one, from when the speaker's reserve should have run out.

  With a segment queued, the Sonos app may show a next item and enable its skip button. A skip there jumps the cast to the
  live edge, as any skip does, and the segment after is queued as usual.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`f833ba4`](https://github.com/brew-lab/thaumic-cast/commit/f833ba45fb46cddcc4802af40fc3977b907a50fa) Thanks [@skezo](https://github.com/skezo)! - feat(core): restart a PCM cast at the segment boundary

  A PCM cast no longer ends after its first segment (6h12m49s at 48 kHz stereo). A Sonos speaker plays a segment to the
  length its WAV header declares, plays out what it holds and reports STOPPED, about 1.2 s after the server's end on
  S2 86.10, without fetching anything more. Once it has stayed STOPPED on that segment for a second, and asking it
  (`GetTransportInfo`, `GetPositionInfo`) confirms it, the server tells it to play the next segment itself, which carries
  on the playout from where the last one ended: a short pause, with nothing for the user to do. The expected gap is the
  1 s confirmation, two SOAP polls, `SetAVTransportURI` and `Play`, and the speaker's start-up, probably 2-3 s once
  its reserve has run out; the field test will set the figure.
  - **Never early, never twice.** `SetAVTransportURI` throws away whatever the speaker still holds, so nothing is sent
    while the speaker is still playing or paused, or after a STOPPED that does not last. With no word from GENA the
    speaker is asked once its reserve should have played out, and again every 500 ms while it says PLAYING; a STOPPED
    found that way must also last a second and be confirmed again, and a speaker stopped with no media at all is left
    to end the cast as before. The restart
    goes out under the speaker's start lock, and not at all if the speaker fetched the next segment itself meanwhile or
    a new playout took over.
  - **No false alarms.** From 2 s before a segment's end until the speaker plays the next one, a STOPPED or
    TRANSITIONING from the coordinator or any speaker joined to it is recorded as usual but neither broadcast nor shown in
    snapshots (the desktop app's transport view included), so the extension (current builds included) never takes the
    switch for the speaker giving up. Once the coordinator plays the next segment it is released; each joined speaker
    stays held until it reports PLAYING or PAUSED itself, or for 5 s at most, since a joined speaker's own events can
    lag the coordinator's by seconds and the STOPPED it recorded at the segment's end is not news. A pause or a
    skip in that window ends the hold, and the Sonos TV input or another app taking a speaker over still ends the cast.
  - **No lasting latency.** The audio produced while the speaker stopped and restarted is not all sent: unless drift
    correction is steering the speaker, it rejoins with just its head start, the oldest audio dropped inside the pause
    and the rest faded in, so latency does not grow by the length of the pause every segment. With drift correction on, up
    to 2 s is kept sample for sample and paid back, and `Continuation debt repaid` is logged when it has been.
  - **A gentle end if it cannot continue.** A speaker that does not play the next segment within 10 s is told once more;
    after that the cast ends on it with the new stop reason `continuation_failed`, which the extension shows as a gentle
    "cast again to carry on" message instead of the speaker having wandered off. Older extensions show their generic
    stop message.

  The test switch `THAUMIC_PCM_CONTINUATION` (`restart`, the default, or `off`, where a cast ends after its first
  segment as before) is reported on the `[Stream] PCM HTTP switches` line. Each boundary logs `Handoff`, `Continuation
restart` (with its trigger and rejoin policy), `Continuation joined` (with `dropped_ms` and `latency_debt_ms`) and
  `Continuation playing` (with the audible gap). The handoff's watch runs on the main runtime, keeping its SOAP calls
  off the streaming runtime.

- [#205](https://github.com/brew-lab/thaumic-cast/pull/205) [`96fa854`](https://github.com/brew-lab/thaumic-cast/commit/96fa854a3ed9afd3cb8cb66a8f93402ec8ac0d78) Thanks [@skezo](https://github.com/skezo)! - fix(extension,core): a PCM cast declares the rate it was captured at

  A PCM cast now tells the companion the sample rate Chrome really captured the tab at. It used to be able to state a
  rate left over in the settings from another codec, and since PCM is not resampled the cast then played at the wrong
  speed. The extension waits up to 300 ms for the tab's first audio and declares the rate of that. If Chrome captures at
  a rate that cannot be sent, the cast does not start and the popup says which rate it was and how to choose another
  codec under Settings. The other codecs are unchanged.

  A tab that is silent or paused may deliver no audio in that time, and a cast from one still starts as before: it
  declares the rate Chrome reports for the tab, or 48 kHz if that is not a rate it can send, and never the rate in the
  settings. If the audio then arrives at a different rate, the cast stops and the popup gives both rates and says to
  cast again while the tab is playing, or to choose another codec when the rate is one PCM cannot be sent at. A cast
  whose capture changes rate partway through now stops with the same message; it used to stop without one.

  The companion now refuses a cast that declares a sample rate of zero, or one it cannot serve, with a message naming
  the rate; a rate of zero used to crash that connection. Its log line for a new stream also records the bitrate, the
  connection, the address it came from and the client id, and it logs when an older client uses the `codec` or
  `speakerIp` fields, saying which connection it was.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`9210ec5`](https://github.com/brew-lab/thaumic-cast/commit/9210ec5e020380a85406e0decddf9621dc3613f4) Thanks [@skezo](https://github.com/skezo)! - feat(core): add test switches for how a PCM stream is framed over HTTP

  A PCM cast to a Playbar stopped after exactly 2^31 bytes, and the speaker may be obeying the declared `Content-Length`,
  the size fields in the WAV header, or a counter of its own. Four environment variables, read again for each speaker
  connection, let a field experiment change one of these at a time without a rebuild. `THAUMIC_PCM_HTTP_FRAMING` picks
  `length`, `chunked` (no length) or `close` (an HTTP/1.0 response with `Connection: close`, ended only by closing the
  connection). `THAUMIC_PCM_CONTENT_LENGTH` sets the length declared with `length` framing. `THAUMIC_PCM_WAV_DATA_SIZE`
  sets the WAV header's data size (0 to 4294967295), with the RIFF size to match. `THAUMIC_PCM_END_AFTER_BYTES` ends each
  body cleanly from our side after that many bytes, logged as `ended_by=server_cap`; it is refused with `length` framing,
  where ending early would abort the connection. A connection served with any of them set logs a `[Stream] PCM HTTP
switches` line, and an invalid value (including one that is not valid UTF-8), or one that does not apply to the chosen
  framing, is ignored with a warning. These switches are for field experiments only; the WAV header keeps 0xFFFFFFFF in
  both size fields (a 4 GiB length, not an unbounded marker) unless one says otherwise, and every stream response keeps its headers in the same order as before. The
  experiments found the 3h06m stop, and PCM is now chunked by default (see the change that serves PCM chunked). The
  speaker monitor's acknowledged-bytes lag already counts chunk framing, so it stays right on a chunked PCM connection.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`3df26cb`](https://github.com/brew-lab/thaumic-cast/commit/3df26cb7bfcdde5bf249eee75565ca80be4b3e75) Thanks [@skezo](https://github.com/skezo)! - feat(core): carry a PCM playout across segment connections

  A PCM cast is now served in segments. Each connection's WAV header declares 4294901760 data bytes (6h12m49.28s at
  48 kHz stereo, safely under the 4 GiB a Playbar obeys), and its body ends exactly there. One playout per stream and
  speaker owns the cadence and outlives its connections, so segment `n + 1` (`/stream/{id}/live/{n+1}.wav`) starts at
  the sample right after segment `n`'s last one, however long the speaker takes to fetch it. Between segments a park
  pump keeps the cadence polled into a backlog, so nothing is lost while no connection is open, and it keeps polling
  while the next connection drains that backlog. A parked playout is kept at least 60 s from the later of its last
  connection closing and the speaker reporting STOPPED.

  How a fetch continues the playout is decided before anything treats it as a new connection or a resume, so a
  continuation waits for no prefill, starts no new epoch and sends no resume `Play`. The rules follow what Sonos
  speakers were seen to do on S2 86.10:
  - A fetch of the next segment while the current one is still being served (a Play:1 coordinator makes one as soon
    as the next item is queued) gets the header at once and audio only from the moment the current segment ends. If
    the speaker closes it before then, as it does after about 10 s, it has taken nothing.
  - A second plain fetch of the segment being served (a Playbar makes one right after it switches) gets just the
    header and never disturbs the connection the speaker plays from. A range past the segment's end gets `416`.
  - A speaker resuming after a pause fetches its segment again with `Range: bytes=X-`. It is answered `206` with
    exactly the rest of that segment from the live edge, so the segment still ends at its declared size and the next
    one stays aligned.
  - A segment is replayed from its first byte only when the speaker provably played none of it. Pressing Next in the
    Sonos app starts the next segment at the first byte not yet sent, and a segment fetched again after it ended
    carries on with new audio, never repeating any.

  The speaker monitor, the connection summaries and the pipeline timeline now report on the playout. Delivered audio
  runs on across segments with every header excluded, acknowledgement lag is read from whichever connection is being
  served, each connection's summary covers only its own share, and the monitor maps a later segment's URL and RelTime
  onto the playout's, so a segment switch is neither a track change nor RelTime going backwards. The 15 s after each
  boundary are treated like a declared end: no stall and no notice.

  Nothing moves a speaker on to the next segment yet, so a cast still ends after the first (now 64 KiB short of 4 GiB).
  Restarting at the boundary and queueing the next segment for a gapless handover follow. The new test switch
  `THAUMIC_PCM_SEGMENT_BYTES` shortens segments (1048576 up to the default, rounded down to whole 10 ms frames;
  `10485760` gives 54.61 s at 48 kHz stereo). It is ignored while a switch that fixes a connection's end is set, and
  those serve PCM on one connection as before.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`63c6637`](https://github.com/brew-lab/thaumic-cast/commit/63c663751923cbfce0ba577bfaa73c6e5cd77261) Thanks [@skezo](https://github.com/skezo)! - fix(core): log how each speaker fetch is framed and why it ended

  A speaker's fetch was logged as "ended normally" whether the speaker hung up, hyper stopped at the declared
  `Content-Length`, or the cast was stopped, so a PCM cast that stopped after hours could not be explained from the log.
  The `[Stream] New connection` line now gives the request's HTTP version (`http=`), how the body is delimited
  (`framing=length|chunked|close`) and the length it declares (`declared_len=`), and a Range request gets the same line at
  info level with its range instead of a debug line. Both `HTTP stream ended` lines now give the payload handed over
  (`bytes_sent=`), the bytes that put on the wire including chunk framing (`wire_bytes=`), and who ended it (`ended_by=`):
  `client` when the speaker went away, `length` when hyper wrote the whole declared length, `server_shutdown` when the
  stream ended on our side, `error` when the body failed, and `server_cap` for a test cap that a later field experiment
  adds. These are diagnostics for field experiments; they do not change what is served. The speaker monitor's
  acknowledged-bytes lag is now counted against the bytes on the wire, which only differs on a chunked body: counted
  against the payload, the chunk framing let the acknowledged count overtake it within minutes and the lag read zero.

- [#230](https://github.com/brew-lab/thaumic-cast/pull/230) [`b36848b`](https://github.com/brew-lab/thaumic-cast/commit/b36848b0eeaa0d4b0c9f902debd9e55b9143a4e7) Thanks [@skezo](https://github.com/skezo)! - feat(core): tell video sync how long a PCM cast's audio takes to reach the speaker's playhead

  With video sync on, the companion now sends an estimate with each latency update of how long audio takes from
  reaching it to being played by the speaker: the time it waits in the companion's queue plus the speaker's reserve, the
  audio it has been sent and not played yet. Until the reserve is measured, which takes a minute or three, the estimate
  uses the head start the speaker was sent plus where that speaker settled on its past casts. The estimate carries a
  number that changes only when the figure may have jumped (a new connection, the switch from the head start guess to
  the measured reserve, or a break in the measurements), so the extension can tell a real step from everyday wobble.
  After a break it goes back to the head start guess until the reserve is measured again.
  It is sent only for PCM casts, the only ones whose reserve is measured. The extension does not use it yet.

  The latency figure video sync already received was one network round trip too low, about 5 to 50 ms, because half
  the round trip was added to the wrong side. It is now right, which raises that figure and the cushion line in the log
  for compressed casts by the same amount. With debug logging on, video sync casts also log the estimate every 30
  seconds under `[VideoSync]`; the `[SpeakerMonitor]` lines do not change.

- [#255](https://github.com/brew-lab/thaumic-cast/pull/255) [`e193897`](https://github.com/brew-lab/thaumic-cast/commit/e193897c27e5c995fab9c804c77f30a129bb741f) Thanks [@skezo](https://github.com/skezo)! - fix(ui): make the settings readouts easier to read

  The list of settings under "For the next tab cast", and About in the extension and the desktop
  app, read as a cramped block of bold values that started wherever the longest name ended. Each
  setting now sits on its own ruled row, its name at the start and its value at the end, where the
  controls above it end. A value moves under its name only when the two do not fit side by side.
  The list also gives the format first and the timing after, with Falling behind last.

- [#191](https://github.com/brew-lab/thaumic-cast/pull/191) [`ca7f19d`](https://github.com/brew-lab/thaumic-cast/commit/ca7f19dfa1385c2a4bd7cb1d18074a8d9f5215ad) Thanks [@skezo](https://github.com/skezo)! - fix: refuse a codec the companion cannot stream, and say so

  If the extension asked for a codec the companion has no stream for, the companion quietly treated the audio as PCM, so
  the speaker was handed something it could not play. The companion now refuses the cast and names the codec. Its refusals
  also reach the extension: they were sent in a shape the extension discarded, so a refused cast only ever showed a
  connection close code. The reason the companion gives is now what the failed cast reports, including from a companion
  that has not been updated yet.

  Ogg Vorbis is no longer offered, because the companion never had a stream for it. A custom quality setting saved with
  Ogg Vorbis becomes AAC-LC, keeping its bitrate where AAC-LC has the same one.

  Starting playback of a stream that has already gone now fails with "Stream not found" for each speaker, where it used
  to send the speakers an AAC address on a guess.

- [#268](https://github.com/brew-lab/thaumic-cast/pull/268) [`3f59d0c`](https://github.com/brew-lab/thaumic-cast/commit/3f59d0ce82964f7ab2af03d1b5a214b41f16f86d) Thanks [@skezo](https://github.com/skezo)! - feat(desktop): show the onboarding again from Settings

  Settings › About has a new row, "Introduction", with a "Show again" button. It starts the
  onboarding at once, from its first step, and finishing or skipping it ends on Rooms, as on a
  first run. Settings and the speakers added by IP address are left as they are.

- [#264](https://github.com/brew-lab/thaumic-cast/pull/264) [`1a4034d`](https://github.com/brew-lab/thaumic-cast/commit/1a4034daf7ea4c8a561deb0d211669115db2705f) Thanks [@skezo](https://github.com/skezo)! - fix(desktop,extension): call what you cast to rooms in both apps

  The extension called the places you cast to rooms and the desktop app called them speakers. Both
  now say rooms: the desktop's first page is Rooms, and its Not found page goes Back to Rooms. In the
  popup the list loads with "Asking for rooms…", and choosing a room that is busy says "Whatever the
  room is playing will stop." or "The cast already in this room will end."

  "Speakers" stays where it means the devices themselves: Settings › Speakers in the desktop app
  (speaker monitoring, the speaker head start, clock drift correction and adding one by its IP
  address), finding speakers on the network, and the notices about a speaker that has stopped
  answering or is running out of audio.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`67f86db`](https://github.com/brew-lab/thaumic-cast/commit/67f86db9a81fc1c9ed6850af9a3c91a66c0d350d) Thanks [@skezo](https://github.com/skezo)! - feat(core): say when clock drift made a speaker run low

  On a long cast the drift notice came first and running low then replaced it for the rest of the cast, saying only
  how much audio the speaker had left: the cause and the remedy were gone. A running-low notice now carries
  `cause: "drift"` when the speaker's clock is measurably draining the reserve, net of any correction, by at least
  5 ppm, has drained at least half of what the reserve lost since it settled, and no stall or poor link explains the
  loss. The popup and the dashboard then add that the speaker plays slightly faster than the audio
  arrives, offer clock drift correction where it is not on (as the drift notice does), and keep the restart advice.

- [#133](https://github.com/brew-lab/thaumic-cast/pull/133) [`0ccd8a9`](https://github.com/brew-lab/thaumic-cast/commit/0ccd8a98ef72eac1fa34e9379198d0858a598e49) Thanks [@dependabot](https://github.com/apps/dependabot)! - build(deps): update Rust dependencies

  Bumps 26 crates, notably quick-xml 0.39 → 0.41, mdns-sd 0.19 → 0.20 and tower-http 0.6 → 0.7, and adapts the XML
  text readers to quick-xml's new `BytesText` return type. No behaviour change.

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`832fa75`](https://github.com/brew-lab/thaumic-cast/commit/832fa751e116c86fc942892adf8d5e091bd2d182) Thanks [@skezo](https://github.com/skezo)! - refactor(core): match stream URIs by stream id so segment URLs stay one session

  A WAV header can declare at most 4 GiB, so the continuation work serves a long PCM cast as consecutive segments,
  each under its own URL: segment 0 is the `/stream/{id}/live.wav` every PCM cast has always used, and segment `n` is
  the new `/stream/{id}/live/{n}.wav`. The server now answers that route (through the same per-stream access check;
  anything but a canonical `{n}.wav` on a PCM stream is a 404), and names the segment in the new-connection line.
  Until segments are carried across connections, a segment is served from the live edge like `live.wav`.

  A speaker moving on to a later segment must not look like a new source. The GENA source-change check compared the
  speaker's `CurrentTrackURI` with the session's URL exactly, so the first segment switch would have ended the cast as
  `SourceChanged`. It now compares host and stream id, so every segment of a cast is one session, while another app,
  another client's cast or the Sonos TV input taking a Playbar over still ends it. Sessions keep the stream's base URL
  for their whole life, so a coordinator promoted mid-cast starts on segment 0 and its later segments match too.
  Redaction of other clients' stream URLs in Sonos events covers segment URLs as well.

- [#258](https://github.com/brew-lab/thaumic-cast/pull/258) [`18947a9`](https://github.com/brew-lab/thaumic-cast/commit/18947a9a9b62e644f213168a8a72b2f7a73f6ea7) Thanks [@skezo](https://github.com/skezo)! - fix(ui): end every setting's help on the same line, whatever its control

  On the extension's settings page, the help under "When the connection falls behind" ran the full width of the
  card, while the help under Smoothing and Frame size beside it stopped before the column of controls. A setting
  with a wide control now keeps its help in the same column as every other setting, so all the help in a section
  ends on one line. When such a control has to move under the setting's name, it stays at the end of the line,
  where every other control ends. Theme, in the extension and the desktop app, follows the same rule.

- [#209](https://github.com/brew-lab/thaumic-cast/pull/209) [`6a5f60c`](https://github.com/brew-lab/thaumic-cast/commit/6a5f60cfcfcbaf3fab0a01e37a2186e76e7fe993) Thanks [@skezo](https://github.com/skezo)! - feat(extension,desktop): hide the language pickers until there is a second language

  The Language section in the extension's options and in the desktop app's Settings offered one choice, English. Both are
  now hidden, and come back by themselves when a second language ships. Nothing else on either page moves.

  The extension used to store English as your language even though you never picked it, which would have kept you on
  English after a translation for your browser's language arrived. The stored language can now be "auto", meaning follow
  the browser, and that is the default. A stored English is changed to "auto" once, when this version first loads the
  settings. After that, English picked in the Language section is your choice and is kept. Every other setting is
  unchanged.

- [#262](https://github.com/brew-lab/thaumic-cast/pull/262) [`540f9a3`](https://github.com/brew-lab/thaumic-cast/commit/540f9a39756d199c5b9f41194babe50ba75d69d0) Thanks [@skezo](https://github.com/skezo)! - feat(extension): let smoothing be off

  Smoothing now has an Off step below 100 ms, for anyone who wants the least delay. With it off the companion holds no
  audio back: each piece plays as soon as it arrives, and a late one is a moment of silence instead. Nothing behind a late
  piece is thrown away, so the delay then grows by that silence and settles at what the connection needs. The added delay
  in the Audio readout is then the speaker head start alone. If audio arrives late twice in a minute, the popup suggests
  the smoothing that would have covered it, as before. The default stays 200 ms, and a stored setting is never turned off
  by the settings migration. The companion's queue keeps room for at least 300 ms of audio whatever the smoothing, so
  with smoothing off a speaker's Wi-Fi stall still replays the audio it held up rather than silence; every smoothing from
  100 ms up behaves as before.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`09d86b0`](https://github.com/brew-lab/thaumic-cast/commit/09d86b033f9b2db0408d7066839a25a9a158db1d) Thanks [@skezo](https://github.com/skezo)! - feat(core): report each monitored speaker's buffer health to the client casting to it

  The speaker monitor measured how much audio each fetching speaker held ahead of its playhead, how fast its clock
  drained that, and when the reserve ran low, but only the log could see it. The server now sends a speakerHealth
  network event with the state (locking, ok, draining, low, paused, stale or dormant), the reserve and its precision,
  the lowest and 10th-percentile acknowledged reserve over the window, the level the reserve settled at, the speaker
  head start the connection was sent and configured, the floor the low state is judged against, the window's stall, the
  clock rate and the projected time to the floor. It goes out with every 30 s report and at once when the state changes,
  only while the speaker is monitored, and only to the client that owns the stream while it is live. The desktop app
  relays it to its frontend as a speaker-health event. Drift compensation is not built yet, so the event carries no
  compensation fields; they can be added later without breaking older clients.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`37ebc3a`](https://github.com/brew-lab/thaumic-cast/commit/37ebc3a4d7b451197adad3be41f29d763291ccf1) Thanks [@skezo](https://github.com/skezo)! - feat(core): keep an eye on every speaker that fetches a stream, with a setting to turn it off

  Speakers were only asked for their playback position when a client wanted video sync, so a speaker slowly running out
  of audio during an ordinary cast left nothing in the log until it could be heard. Monitoring now follows the stream
  itself: whichever speaker actually fetches the audio is polled with a quiet GetPositionInfo every two to three
  seconds, however the cast was started, and never more than 120 times a minute across the whole server. Grouped
  speakers and home-theatre satellites, which never fetch, are never polled. A speaker that reports another track is
  left alone until it fetches the stream again, a poll taken while it is known to be paused is not counted, and GENA's
  transport state is only believed once it has been heard since the speaker was first watched, with GetTransportInfo
  every 30 seconds standing in when it has not. Monitoring is on by default. It can be switched off in the desktop
  Settings view, with `speaker_monitor: false` in the server's config.yaml, or with `THAUMIC_SPEAKER_MONITOR=off`, which
  restores the old behaviour of polling only video-sync casts; video sync works either way, and a change applies from
  each speaker's next connection.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`386d633`](https://github.com/brew-lab/thaumic-cast/commit/386d633180038c77fafaad514545ffce48a0fd49) Thanks [@skezo](https://github.com/skezo)! - feat(core): decide speaker notices in the core and drop the jitter-buffer suggestion

  The server told clients about every change in a speaker link's quality and suggested a larger jitter buffer, which
  cannot help: the jitter buffer only evens out how audio reaches this machine, not how it reaches the speaker. That
  event and its suggestion are gone. Instead the speaker monitor decides, at each 30-second report, whether there is
  anything to tell the user about a speaker, and the speakerHealth event carries it as `notice`: the speaker head start
  ran out (it cut out, and a Wi-Fi stall or a poor link caused it), came close, or ran out when no length would have
  been enough; the reserve itself is running low; or the speaker's clock is draining it with less than half an hour to
  go. Head-start notices suggest the smallest of 250, 500, 750, 1000, 1500 and 2000 ms above the current setting that
  would have covered the stall, and stand for the rest of the cast unless the speaker reconnects with a longer head
  start. Each episode keeps its `noticeId` while it is repeated, so a client can dismiss
  it once, and gets a new one only on a new episode or an escalation; the same kind starts a new episode at most once
  every ten minutes, and advice to restart the cast is only given when a restart would refill the speaker. Separately,
  a PCM stream whose smoothing runs dry twice in a minute, which gives every speaker a gap at once, raises an
  ingestGaps stream event for its owner, at most once every ten minutes, with the smoothing step that would have
  covered the worst gap, or none when no step would. A companionAudioChanged event tells every client the speaker head
  start and speaker monitor setting whenever they change; the desktop app sends it when speaker monitoring or the head
  start is changed.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(core): key hand-set start levels by room

  A start level set by hand before Cast now belongs to one room, named by its player UUID, rather than to every room the cast's speaker plays in. In a Sonos group, the room you set starts at your level and its grouped partners start no louder than the limit, so setting the Kitchen to 45 no longer sets the Patio beside it to 45 too. `START_PLAYBACK`'s `startVolume` carries `rooms` in place of `speakers`; neither was in a release.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`f760cf6`](https://github.com/brew-lab/thaumic-cast/commit/f760cf667b511e5bae7458d8eeb9875920fb9659) Thanks [@skezo](https://github.com/skezo)! - fix(core): advertise the speakers' LAN address from the first discovery

  At launch nothing has been discovered, so the advertised address is chosen from the interface list alone, and on a
  machine whose default route runs through a VPN adapter the name filter does not recognise (Cloudflare WARP on Windows)
  it is the tunnel's. Detection only ran again at the top of the next refresh, so the first round of GENA subscriptions,
  and any cast started in the meantime, were built on an address no speaker could reach. Detection now re-runs against
  the speakers as soon as discovery finds them, before the groups are published or anything is subscribed. Playback
  also moves the address onto the target speakers' subnet when it is on none of them and a detected address is, and a
  SUBSCRIBE rejected with 412 is retried once with a corrected callback. An explicitly configured address is never
  changed, and with no speakers known the launch choice is unchanged.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`602c9ee`](https://github.com/brew-lab/thaumic-cast/commit/602c9ee2ff71b41f4added085bda4a48c1d1154c) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): show how many machines a stop-all affects

  Stopping all streams from the tray ends casts for every connected browser, including ones on other machines, and said
  nothing about it. The connection manager now reports distinct remote machines with their connections and streams, so a
  browser holding several sockets counts once, and the action warns when more than this machine is affected. A browser
  on the same machine reached through its network address is treated as local, so a single user still gets one quiet
  click.

- [#248](https://github.com/brew-lab/thaumic-cast/pull/248) [`db0ca78`](https://github.com/brew-lab/thaumic-cast/commit/db0ca78f0f162fc898f60d199d7bad654a9880c8) Thanks [@skezo](https://github.com/skezo)! - chore(desktop): bring the Tauri JavaScript packages up to the Rust crates' versions

  The desktop app's `@tauri-apps/api` and its shell, log and autostart plugin packages had fallen a few minor versions behind the Rust crates they talk to (for example the API at 2.9 against Tauri 2.12). They now match: API 2.12, shell 2.5, autostart 2.7, log 2.10, and the CLI 2.12.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`d431658`](https://github.com/brew-lab/thaumic-cast/commit/d431658c04d5d66ca4c6106ec762129e29d14551) Thanks [@skezo](https://github.com/skezo)! - feat(core): diff zone topology and report satellite and radio changes

  A home-theatre satellite dropping off, a device rebooting or a radio changing channel could explain a stutter the
  speaker's buffer does not, but the topology log only ever said "N group(s)", because satellites were folded into their
  room. Each GetZoneGroupState answer is now also read as a household that keeps satellites under their primary, zone
  bridges, BootSeq, the radio fields and the vanished devices, and compared with the previous answer. A satellite still
  in the channel map but no longer listed is reported missing, and returned (with how long it was gone) when it comes
  back; reboots, radio changes, newly vanished devices and group joins and leaves are reported too. Each change is
  logged, at warn when it points at trouble and with the stream when a speaker it concerns is casting, sent to clients
  as a memberChanged topology event, and listed on the next speaker monitor line for that speaker, whose connection
  summary counts them. The first answer reports satellites already missing. GENA bodies are never compared, since they
  can be stale; their log line now describes the household's shape instead of counting groups.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`a8b9c7e`](https://github.com/brew-lab/thaumic-cast/commit/a8b9c7eb726234e71a5f58888d05e0fd051b106d) Thanks [@skezo](https://github.com/skezo)! - fix(ui): restore button group spacing and let the theme change without a reload

  Two faults, both a class name that never resolved. The button group built its spacing and alignment class names from
  its props, but the build exports only camel-case keys while the stylesheet uses hyphenated names, so those lookups
  found nothing and were dropped, leaving every wizard screen without spacing or alignment. The sidebar brand icon had
  the same fault. Separately, the page wrote an inline colour scheme before painting, which outranks the stylesheet that
  maps the theme attribute, so once written it never changed and choosing a theme had no visible effect until a reload.
  The attribute alone is enough, because the style block on the same page already maps it.

  Closes [#110](https://github.com/brew-lab/thaumic-cast/issues/110)
  Closes [#114](https://github.com/brew-lab/thaumic-cast/issues/114)

- [#187](https://github.com/brew-lab/thaumic-cast/pull/187) [`a0819ed`](https://github.com/brew-lab/thaumic-cast/commit/a0819ed6b51d2a833538858ba85154c4a3073ef9) Thanks [@skezo](https://github.com/skezo)! - fix(core): never advertise the Cloudflare WARP address at launch

  With Cloudflare WARP connected on Windows, the desktop app started up advertising WARP's tunnel address
  (100.96.x.x) and corrected it to the LAN address only once the first discovery found the speakers, about 5 s
  later. Nothing was cast in that window, but the address was announced over mDNS and shown on the Server
  page, the log warned "Local IP changed" on every launch, and discovery tried to broadcast on the WARP adapter
  every 30 s and logged three failures each time.
  - WARP's adapter (`CloudflareWARP`) is now filtered like other VPN adapters, for address choice and for
    discovery.
  - An address in 100.64.0.0/10, the range WARP and Tailscale give their adapters, no longer wins just because it
    owns the default route, so a VPN under an adapter name we do not know is passed over too. A machine whose only
    address is in that range still advertises it.

- Updated dependencies [[`09dff22`](https://github.com/brew-lab/thaumic-cast/commit/09dff22277f90f8bccef3bb4fb42a23807248bb8), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`44b237d`](https://github.com/brew-lab/thaumic-cast/commit/44b237db820faf85e1bf5eaea043888888e64386), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`6bb6bd8`](https://github.com/brew-lab/thaumic-cast/commit/6bb6bd8c4d2f57701edf82c7a37eca6ed8b5d9dd), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`644a955`](https://github.com/brew-lab/thaumic-cast/commit/644a955100483f155176286cf74fa0bb2627a400), [`0ef01c6`](https://github.com/brew-lab/thaumic-cast/commit/0ef01c6d353057b2c11f41c4bbf51ddd3df27e43), [`dd1bf05`](https://github.com/brew-lab/thaumic-cast/commit/dd1bf057cdffa6806ee3bad2fc55a4e5c3843564), [`90ac4ef`](https://github.com/brew-lab/thaumic-cast/commit/90ac4ef89f78dcdd9c4a25139db9779606d7bbc5), [`0a7c6b6`](https://github.com/brew-lab/thaumic-cast/commit/0a7c6b67299c159410efc4eaa8d27a1c922d653e), [`aa16e97`](https://github.com/brew-lab/thaumic-cast/commit/aa16e9734156a630366037fd69dcb5f5ebc857dd), [`657781b`](https://github.com/brew-lab/thaumic-cast/commit/657781b38e87dd1169157f3dc8fbc4b7d48e3ae1), [`07d890b`](https://github.com/brew-lab/thaumic-cast/commit/07d890b7001e8f773f76865573c6c2a018af0b23), [`be8288c`](https://github.com/brew-lab/thaumic-cast/commit/be8288c8a819b6169e8451dd157aa2c959d1ab9e), [`8b5579f`](https://github.com/brew-lab/thaumic-cast/commit/8b5579f77bde5164366a21eb6ee31eecee0b00f5), [`8b5579f`](https://github.com/brew-lab/thaumic-cast/commit/8b5579f77bde5164366a21eb6ee31eecee0b00f5), [`08418b9`](https://github.com/brew-lab/thaumic-cast/commit/08418b9126a375f446369a34f2dfc2a4faa1bede), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732), [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732), [`a079ad9`](https://github.com/brew-lab/thaumic-cast/commit/a079ad9f678a2ad25553e0d0b6c3c90e427989da), [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732), [`c822230`](https://github.com/brew-lab/thaumic-cast/commit/c822230b0409978a1a8bda95053232d3ae99fbb6), [`0b71266`](https://github.com/brew-lab/thaumic-cast/commit/0b71266dfdeefaab24fafc73b06ad502b269613e), [`83aa027`](https://github.com/brew-lab/thaumic-cast/commit/83aa0278e39da260ae14de4bce64fe87105ae42c), [`bd66bc3`](https://github.com/brew-lab/thaumic-cast/commit/bd66bc345411b58c290a2167cf8b0e7fe9fbefe9), [`f833ba4`](https://github.com/brew-lab/thaumic-cast/commit/f833ba45fb46cddcc4802af40fc3977b907a50fa), [`b36848b`](https://github.com/brew-lab/thaumic-cast/commit/b36848b0eeaa0d4b0c9f902debd9e55b9143a4e7), [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`e193897`](https://github.com/brew-lab/thaumic-cast/commit/e193897c27e5c995fab9c804c77f30a129bb741f), [`ca7f19d`](https://github.com/brew-lab/thaumic-cast/commit/ca7f19dfa1385c2a4bd7cb1d18074a8d9f5215ad), [`d8efc83`](https://github.com/brew-lab/thaumic-cast/commit/d8efc833ce9a7dab677cea30d9e490fbe72c25f6), [`1a4034d`](https://github.com/brew-lab/thaumic-cast/commit/1a4034daf7ea4c8a561deb0d211669115db2705f), [`67f86db`](https://github.com/brew-lab/thaumic-cast/commit/67f86db9a81fc1c9ed6850af9a3c91a66c0d350d), [`18947a9`](https://github.com/brew-lab/thaumic-cast/commit/18947a9a9b62e644f213168a8a72b2f7a73f6ea7), [`cc4ec9c`](https://github.com/brew-lab/thaumic-cast/commit/cc4ec9c5f3a8516a17f90b9a69ce94feb706e5d7), [`540f9a3`](https://github.com/brew-lab/thaumic-cast/commit/540f9a39756d199c5b9f41194babe50ba75d69d0), [`c219d46`](https://github.com/brew-lab/thaumic-cast/commit/c219d4693303063d6934d3cec8d28d20b980b97e), [`09d86b0`](https://github.com/brew-lab/thaumic-cast/commit/09d86b033f9b2db0408d7066839a25a9a158db1d), [`6ed39cd`](https://github.com/brew-lab/thaumic-cast/commit/6ed39cd3c0ae72678b56fa1a2f72ee650d650674), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`730d80a`](https://github.com/brew-lab/thaumic-cast/commit/730d80a0d2d4a231173aeecfcc4ea2ab507dbe9d), [`cc96925`](https://github.com/brew-lab/thaumic-cast/commit/cc969258603e95786d2596ae51d03eff6eaedef6), [`602c9ee`](https://github.com/brew-lab/thaumic-cast/commit/602c9ee2ff71b41f4added085bda4a48c1d1154c), [`f718288`](https://github.com/brew-lab/thaumic-cast/commit/f7182880ca9a6891c3d418e12421ff7df8d5513e), [`a8b9c7e`](https://github.com/brew-lab/thaumic-cast/commit/a8b9c7eb726234e71a5f58888d05e0fd051b106d), [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732), [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce), [`0a1e5cf`](https://github.com/brew-lab/thaumic-cast/commit/0a1e5cf39cfdf535d7030182a32b121660c3bbba)]:
  - @thaumic-cast/ui@4.0.0
  - @thaumic-cast/protocol@0.6.0

## 0.12.0

### Minor Changes

- [#68](https://github.com/brew-lab/thaumic-cast/pull/68) [`a7d3d23`](https://github.com/brew-lab/thaumic-cast/commit/a7d3d23ea2fe6bc5deae53cb905751a38fc5559e) Thanks [@skezo](https://github.com/skezo)! - Add bi-directional playback control between extension and Sonos

  When casting, playback state now syncs in both directions:
  - **Sonos → Browser**: Pause/play on Sonos remote or app controls the browser tab
  - **Browser → Sonos**: Play in browser (YouTube controls, keyboard shortcuts) resumes Sonos

  Technical improvements:
  - Use per-speaker epoch tracking for accurate resume detection
  - Delegate playback decisions to server for consistent state handling
  - Send Play command unless speaker is definitively playing (handles cache misses)
  - Deduplicate Play commands on PCM resume to prevent audio glitches
  - Add error handling for broker failures during playback notifications

- [#103](https://github.com/brew-lab/thaumic-cast/pull/103) [`153a447`](https://github.com/brew-lab/thaumic-cast/commit/153a44754061c3d57d101d227d4654a863f201d9) Thanks [@skezo](https://github.com/skezo)! - Exchange companion version metadata over the existing connection so the extension can warn users when their desktop app or server is out of date.
  - `/health` now reports `appType` alongside the existing service identifier and stream limit. The extension reads it at discovery time so it knows which companion it's talking to before the WebSocket even connects.
  - The WebSocket `INITIAL_STATE` payload — sent on every connect, including the always-on control connection — now carries `appType`, `appVersion`, and `protocolVersion`. The extension persists these into the existing `connectionState` store; there is no separate companion-info storage.
  - `thaumic-core` exposes a new `AppInfo` / `AppType` pair passed to `AppState::new`. `apps/desktop` and `apps/server` each thread their own `env!("CARGO_PKG_VERSION")` through.
  - The extension compares the reported `protocolVersion` against `MIN_COMPATIBLE_PROTOCOL_VERSION` on every connect:
    - Renders a dismissible warning Alert in the popup with an "Update Desktop App" / "Update Server" / "Update" action button (chosen from `appType`) deep-linking to the GitHub releases page.
    - Renders a persistent inline "Update available" link in the popup footer and in the options About section, even after the Alert has been dismissed, so the user always has a path to the releases page.
    - Dismissal is keyed by `appVersion` (or `null` for pre-0.4.0 companions) in `chrome.storage.local`, so rolling forward — including from "unknown" to a real version — re-arms the warning.
  - The popup footer copy is type-aware: "Connected to Desktop App", "Connected to Server", or just "Connected" when the type is unknown.
  - Older companions that omit the new fields are treated as out-of-date (not "assume compatible"), since the extension may have been auto-updated by Chrome ahead of the user updating the companion. The Alert and footer link still appear; copy degrades gracefully ("Your app predates this extension and can't report its version").
  - Shared UI: new `link` variant on `<Button>` for inline text-link CTAs.

  No new remote calls are introduced — the check runs entirely off discovery and the existing WebSocket, preserving the privacy promise in PRIVACY.md.

### Patch Changes

- [#97](https://github.com/brew-lab/thaumic-cast/pull/97) [`4f5bfff`](https://github.com/brew-lab/thaumic-cast/commit/4f5bfff695e70cccb81c0b6601603f63e877c3f7) Thanks [@skezo](https://github.com/skezo)! - Bump Cargo dependencies. `cargo update` for in-range patch/minor bumps across the workspace (tokio 1.49 → 1.52, tauri 2.10.2 → 2.10.3, rustls 0.23.36 → 0.23.38, etc.). Two direct major bumps: `mdns-sd` 0.17 → 0.19 (used by `thaumic-core` for Sonos discovery and `thaumic-cast-desktop` for service advertisement; APIs we use are unchanged) and `rust-i18n` 3 → 4 (used by the desktop tray menu). The `rust-i18n` 4 macro expands to code stable in Rust 1.80, so the desktop crate's `rust-version` is bumped from 1.77 → 1.80.

- [#99](https://github.com/brew-lab/thaumic-cast/pull/99) [`a097322`](https://github.com/brew-lab/thaumic-cast/commit/a0973226e77f104d87544597483c74ef260b3e66) Thanks [@skezo](https://github.com/skezo)! - Harden streaming network path and diagnostic log retention

  Four isolated fixes to the local streaming daemon and desktop app:

  **Core (`thaumic-core`):**
  - TCP_NODELAY on all accepted connections disables Nagle's algorithm so small PCM frames (1920 bytes) ship immediately instead of being batched, reducing delivery jitter to Sonos.
  - TCP keepalive on accepted connections (10s idle, 5s interval, 3 retries on Linux) detects stalled speakers within ~25s instead of the default ~2 hours, preventing async tasks from being held alive on dead connections.
  - SSDP discovery now skips link-local (`169.254.0.0/16`) addresses that cause bind failures on adapters like Bluetooth with no real connectivity, and expands the virtual-interface prefix list (Windows `vEthernet`, WireGuard, Tailscale, ZeroTier) that cannot reach local Sonos speakers.

  **Desktop:**
  - Raises log max file size to 1 MB so pipeline diagnostic dumps survive across sessions without rotation.

- [#97](https://github.com/brew-lab/thaumic-cast/pull/97) [`963170d`](https://github.com/brew-lab/thaumic-cast/commit/963170df0109686df84f47e998b63a1ffb7de6d8) Thanks [@skezo](https://github.com/skezo)! - Bump dev and production dependencies to current major versions: typescript 6, vite 8, i18next 26, react-i18next 17, lucide-preact 1, @changesets/changelog-github 0.6. Adds an `ImportMeta.env` ambient declaration in `@thaumic-cast/shared` so `logger.ts` continues to typecheck under TypeScript 6, and adds `typescript` as a direct devDependency of `@thaumic-cast/extension` so `tsc` resolves locally now that typescript-eslint pins TS 5 and prevents root hoisting.

- [#107](https://github.com/brew-lab/thaumic-cast/pull/107) [`b73b49e`](https://github.com/brew-lab/thaumic-cast/commit/b73b49ea5b15d115cb016f395074891c7f77cc95) Thanks [@skezo](https://github.com/skezo)! - Polish the companion version-mismatch surface introduced in the previous release, and unblock the path that was supposed to surface it for older companions.
  - Accept `INITIAL_STATE` payloads that omit `groupVolumeFixed`. That field was added after the initial protocol shipped; older companions don't send it, so the extension's `WS_CONNECTED` route rejected their messages at schema validation — `handleWsConnected` never ran, the popup stayed stuck at "Checking…", and the out-of-date warning (the very UI meant for this scenario) never had a chance to render. The `groupVolumeFixed` field now defaults to an empty map when missing, so older-companion payloads validate and the version-mismatch flow fires as designed.
  - Prevent the out-of-date warning Alert from briefly flashing on every initial connection. The popup was flipping `phase` to `'connected'` optimistically on `WS_STATE_CHANGED` before the async fetch that carries the companion metadata resolved, so `protocolVersion` was transiently `null` and the mismatch helper would light up the Alert for a single render. The connection-status hook now only transitions to `'connected'` via the metadata-bearing `CACHED_STATE_RECEIVED`, applying phase and metadata atomically. The companion-version hook additionally gates on `phase === 'connected'` so no flash window can open between discovery and WebSocket `INITIAL_STATE`.
  - Gate the Alert on the persisted dismissal record having loaded, closing a smaller race where a previously-dismissed warning briefly reappeared on popup open before `chrome.storage.local` resolved.
  - Rename the protocol line in the extension About card and the desktop Settings About card from `Protocol v{{version}}` to `Protocol · Version {{version}}`, matching the adjacent `Desktop App · Version {{version}}` / `Version {{version}}` format.

- [#105](https://github.com/brew-lab/thaumic-cast/pull/105) [`32ae247`](https://github.com/brew-lab/thaumic-cast/commit/32ae2471d81ace318b32080badceb578b8019ae5) Thanks [@skezo](https://github.com/skezo)! - Rename `streamingBufferMs` setting to `jitterBufferMs` across the stack

  Pure rename — no behavior change. Every value, default, clamp range, and UI option stays the same. Identifier updated on the protocol, core, extension, and desktop surfaces, plus docstrings and the one user-facing label ("Streaming Buffer" → "Jitter Buffer"). The setting has always functioned as a jitter buffer (holding PCM frames to smooth WebSocket-to-Sonos delivery variance), so the name now matches the role.

  Sets up a follow-up change that turns this from a passive sizing hint into an active fill-gate / refill-on-underrun state machine.

- [#81](https://github.com/brew-lab/thaumic-cast/pull/81) [`327a9f2`](https://github.com/brew-lab/thaumic-cast/commit/327a9f2f683a91d13e188fc09788f05ca65883f3) Thanks [@skezo](https://github.com/skezo)! - Update @tauri-apps/cli to match tauri crate version

  CLI 2.9.6 could not locate the `__TAURI_BUNDLE_TYPE` marker embedded by tauri crate 2.10.2, causing a build warning and breaking the updater plugin's bundle type detection.

- Updated dependencies [[`48c068f`](https://github.com/brew-lab/thaumic-cast/commit/48c068f1fd3751fa6796997229692167913ba68a), [`77a19e2`](https://github.com/brew-lab/thaumic-cast/commit/77a19e21150e6b7cd35af44fb3bd6d47edc4d636), [`963170d`](https://github.com/brew-lab/thaumic-cast/commit/963170df0109686df84f47e998b63a1ffb7de6d8), [`b73b49e`](https://github.com/brew-lab/thaumic-cast/commit/b73b49ea5b15d115cb016f395074891c7f77cc95), [`a01a1c4`](https://github.com/brew-lab/thaumic-cast/commit/a01a1c4bd61ff52bddb5d244ca8361fd0a127351), [`153a447`](https://github.com/brew-lab/thaumic-cast/commit/153a44754061c3d57d101d227d4654a863f201d9), [`32ae247`](https://github.com/brew-lab/thaumic-cast/commit/32ae2471d81ace318b32080badceb578b8019ae5), [`f958485`](https://github.com/brew-lab/thaumic-cast/commit/f9584852e7e2649435ff231d01352195c65c59d9), [`facd9e8`](https://github.com/brew-lab/thaumic-cast/commit/facd9e8d5814807947193c2fd8e80b566223bb38)]:
  - @thaumic-cast/ui@3.0.0
  - @thaumic-cast/protocol@0.5.0
  - @thaumic-cast/shared@0.1.0

## 0.11.0

### Patch Changes

- [#63](https://github.com/brew-lab/thaumic-cast/pull/63) [`e0420a4`](https://github.com/brew-lab/thaumic-cast/commit/e0420a4c97101f2d0e641a48b24382a1c1804cc7) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): prevent theme flash on app startup
  - Start window hidden and show after frontend initialization
  - Add inline theme initialization in HTML to apply correct theme before CSS loads
  - Respect --minimized flag for tray-only startup mode

- [#51](https://github.com/brew-lab/thaumic-cast/pull/51) [`0a194c2`](https://github.com/brew-lab/thaumic-cast/commit/0a194c21329e7b4acdbb517133d82a21340d5bf3) Thanks [@skezo](https://github.com/skezo)! - Bump JavaScript and Rust dependencies

- [#55](https://github.com/brew-lab/thaumic-cast/pull/55) [`0a65014`](https://github.com/brew-lab/thaumic-cast/commit/0a65014003695131bca25c432bc051e8015ea75a) Thanks [@skezo](https://github.com/skezo)! - Optimize Tauri build configuration and security settings
  - Use selective tokio features instead of "full" for smaller binaries
  - Enable `removeUnusedCommands` to strip unused IPC commands
  - Set default window size to 840×560 with 480×360 minimum
  - Add `acceptFirstMouse` and disable `tabbingIdentifier` for macOS
  - Disable browser zoom hotkeys (OS-level zoom still available)
  - Enable CSP for XSS protection
  - Add missing `core:tray:default` and `core:window:default` capabilities

- [#64](https://github.com/brew-lab/thaumic-cast/pull/64) [`36b0c9f`](https://github.com/brew-lab/thaumic-cast/commit/36b0c9fe5af688a692756eb3f066b494d0ae8441) Thanks [@skezo](https://github.com/skezo)! - Add partial speaker removal for multi-group casts
  - Add per-speaker remove button (X) to ActiveCastCard, shown only when 2+ speakers
  - Send STOP_PLAYBACK_SPEAKER command to remove individual speakers without stopping entire cast
  - Track user-initiated vs system removals for accurate analytics (user_removed reason)
  - Stop latency monitoring when a speaker is removed
  - Add translations for user_removed auto-stop reason
  - Sort speakers alphabetically for consistent UI ordering (extension and desktop)

  UX improvements:
  - Add 48px touch target to volume slider for better accessibility (WCAG 2.5.5)
  - Add CSS tokens for slider dimensions, touch target size, and muted state opacity
  - Disable text selection on interactive controls (volume, speaker rows, popup header/footer)
  - Allow text selection only on track info sections (title, subtitle)
  - Use semantic CSS tokens for disabled/muted opacity states

- [#55](https://github.com/brew-lab/thaumic-cast/pull/55) [`3a12f9a`](https://github.com/brew-lab/thaumic-cast/commit/3a12f9aea098aeda38ee956827bb837ce7304e07) Thanks [@skezo](https://github.com/skezo)! - Add hash-based scroll navigation for linking to settings sections

- [#58](https://github.com/brew-lab/thaumic-cast/pull/58) [`d95b5ed`](https://github.com/brew-lab/thaumic-cast/commit/d95b5ed0561656c328a01d40eaf2467ee392089f) Thanks [@skezo](https://github.com/skezo)! - Streamline onboarding flow: add GitHub download link, simplify firewall messaging, reorder ReadyStep layout

- Updated dependencies [[`94102c1`](https://github.com/brew-lab/thaumic-cast/commit/94102c1444f01b81c23e43ae4c56c731d71579c3), [`36b0c9f`](https://github.com/brew-lab/thaumic-cast/commit/36b0c9fe5af688a692756eb3f066b494d0ae8441), [`3a12f9a`](https://github.com/brew-lab/thaumic-cast/commit/3a12f9aea098aeda38ee956827bb837ce7304e07)]:
  - @thaumic-cast/ui@2.0.0
  - @thaumic-cast/protocol@0.3.0

## 0.10.4

## 0.10.3

### Patch Changes

- [#47](https://github.com/brew-lab/thaumic-cast/pull/47) [`b8b75b1`](https://github.com/brew-lab/thaumic-cast/commit/b8b75b1c21c8b462238c8df6b7e3a27cab0b4310) Thanks [@skezo](https://github.com/skezo)! - Update Chrome Web Store link in onboarding to point to the published extension listing.

## 0.10.2

## 0.10.1

## 0.10.0

### Minor Changes

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`6921795`](https://github.com/brew-lab/thaumic-cast/commit/6921795b559217b5ee5342852e7c59b80fc858d4) Thanks [@skezo](https://github.com/skezo)! - Add mDNS service discovery and user-configurable streaming buffer

  **mDNS Service Advertisement**
  - Advertise Thaumic Cast as `_thaumic._tcp.local.` for native client discovery
  - Unique instance name per hostname to avoid conflicts
  - TXT records include http_path, ws_path, and version
  - Auto-unregisters on shutdown; best-effort if mDNS unavailable

  **User-Configurable Streaming Buffer**
  - Add streaming buffer setting (100-1000ms, default 200ms) for PCM mode
  - Higher values provide more jitter absorption at the cost of latency
  - Exposed in extension Audio options panel
  - Dynamically derives WAV cadence queue size from buffer setting

  **Extension Improvements**
  - Skip redundant metadata cache updates for better performance
  - Reduce keep-audible gain and optimize PCM conversion
  - Add error handling for Zod validation in offscreen handlers
  - Post stats during sustained backpressure
  - Use interactive latency hint for realtime mode
  - Handle WebSocket close during handshake gracefully
  - Reject unsupported audio sample rates with clear error

  **Architecture**
  - Extract thaumic-core crate with Sonos client, stream management, and API layer
  - Centralize background task startup and add server IP auto-detection
  - Require explicit runtime handle in bootstrap for predictable initialization

  **Bug Fixes**
  - Align stream URL path with HTTP route
  - Align GENA route with callback URL
  - Use generic SERVICE_ID for health endpoint discovery

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`cbbe631`](https://github.com/brew-lab/thaumic-cast/commit/cbbe6312d28c029d6c8f4bd9d716452e2baf9a60) Thanks [@skezo](https://github.com/skezo)! - Add configurable artwork resolution with precedence chain

  **New Artwork Module (thaumic-core)**
  - Add `ArtworkConfig` and `ArtworkSource` types for flexible artwork configuration
  - Support precedence chain: external HTTPS URL > `data_dir/artwork.jpg` > embedded default
  - External URL option enables Android Sonos app compatibility (requires HTTPS)
  - Single `read()` call with `NotFound` handling avoids TOCTTOU race

  **Server Configuration**
  - Add `artwork_url` config option and `THAUMIC_ARTWORK_URL` env var
  - Document artwork precedence in `config.example.yaml`

  **API Changes**
  - Replace `AppStateBuilder::artwork(&[u8])` with `artwork_config(ArtworkConfig)`
  - Add `AppState::artwork_metadata_url()` for Sonos DIDL-Lite metadata
  - Pass artwork URL through `start_playback()` and `start_playback_multi()`

  **Desktop App**
  - Cache resolved `ArtworkSource` to avoid disk I/O on every playback; URL computed on-demand with current IP/port
  - Support custom artwork via `artwork.jpg` in app data directory

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`19c7e2b`](https://github.com/brew-lab/thaumic-cast/commit/19c7e2b971ceb3595a759ab3068141bdce318812) Thanks [@skezo](https://github.com/skezo)! - Add crossfade on silence transitions to eliminate audio pops

  **Crossfade on Silence Transitions**
  - Apply 2ms linear fade-out when entering silence (audio → silence)
  - Apply 2ms linear fade-in when exiting silence (silence → audio)
  - Track last sample pair for fade-out generation
  - Cap fade samples to available frame size for short frame durations

  **Channel Validation**
  - Reject channel counts other than 1 (mono) or 2 (stereo) in handshake
  - Crossfade utilities require mono/stereo; multi-channel is not supported

  **AudioFormat Helpers**
  - Add `bytes_per_sample()` and `frame_samples()` methods
  - Add `is_crossfade_compatible()` check for 16-bit PCM validation

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`2109faf`](https://github.com/brew-lab/thaumic-cast/commit/2109faf6fa40452a56789ddd08f22ccf08d884bb) Thanks [@skezo](https://github.com/skezo)! - Extract core streaming logic into thaumic-core crate

  **Architectural Refactor**

  Extract the core Sonos streaming logic from the desktop app into a standalone Rust library (`packages/thaumic-core`). This enables:
  - Headless server deployments without Tauri/GUI dependencies
  - Shared code between desktop app and standalone server
  - Cleaner separation of concerns

  **New Abstractions**
  - `EventEmitter` trait: Pluggable event dispatch (Tauri events, WebSocket broadcast, etc.)
  - `Context`: Shared application state with runtime handles
  - `StreamingRuntime`: Dedicated high-priority runtime for audio streaming
  - `bootstrap_services()`: Unified service initialization

  **Modules Migrated**
  - Sonos client, discovery (SSDP/mDNS), GENA subscriptions
  - Stream manager, WAV/ICY formatters, transcoder
  - HTTP API routes, WebSocket handlers
  - All background services (topology monitor, latency monitor, etc.)

  The desktop app now depends on thaumic-core and provides only Tauri-specific glue code.

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`4082c40`](https://github.com/brew-lab/thaumic-cast/commit/4082c40e2b7bef74d4a46d61c7325880a2169ddd) Thanks [@skezo](https://github.com/skezo)! - Improve WAV streaming reliability for Sonos speakers

  **WAV Stream Stability**
  - Inject silence frames during delivery gaps to prevent Sonos disconnection (WAV streams require continuous data flow)
  - Use fixed Content-Length header instead of chunked transfer encoding (some renderers stutter with chunked)
  - Add upfront buffer delay (250ms) before serving audio to reduce early-connection jitter sensitivity
  - Cache silence frames globally to avoid ~200KB/s allocations during delivery gaps
  - Add TransferMode.dlna.org and icy-name headers to all audio streams for DLNA compatibility
  - Elevate process priority to reduce audio stuttering under CPU load (HIGH_PRIORITY_CLASS on Windows, nice -10 on Unix)
  - Enrich DIDL-Lite metadata with audio format attributes (sampleFrequency, nrAudioChannels, bitsPerSample)

  **Epoch Tracking Accuracy**
  - Introduce TaggedFrame enum to distinguish real audio from injected silence
  - Only fire epoch on real audio frames, not silence or empty buffers
  - Reorder subscribe/delay sequence for more accurate timing

  **Race Condition Fixes**
  - Add stream_id to PlaybackStopped event to prevent incorrect session cleanup during recast
  - Stop old playback before starting new stream on same speaker to ensure clean source switching

  **Configuration & Architecture**
  - Extract StreamingConfig struct with validation (max_concurrent_streams, buffer_frames, channel_capacity)
  - Wire streaming config through bootstrap chain for proper dependency injection
  - Add unit tests for StreamingConfig validation and AudioFormat calculations

  **Observability**
  - Add HTTP stream lifecycle logging (start/end, frames sent, delivery gaps)
  - Log frame delivery gap instrumentation (max gap, gaps over threshold)
  - Log broadcast channel lag errors and JSON serialization failures
  - Document TOCTOU mitigation in GENA subscription store

  **Other**
  - Add Windows debug build script
  - Add resolve.dedupe for Windows monorepo compatibility

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`f158fb2`](https://github.com/brew-lab/thaumic-cast/commit/f158fb22a398e1adcac5b344b118a10a9bdcde61) Thanks [@skezo](https://github.com/skezo)! - Preserve Float32 audio throughout pipeline to enable 24-bit FLAC encoding

  **Audio Pipeline Refactor**
  - Keep Float32 samples throughout the audio pipeline (AudioWorklet → ring buffer → encoders) instead of early Int16 quantization
  - Change ring buffer from Int16Array to Float32Array to preserve full precision
  - Move Int16 quantization to PCM encoder as the final step before wire transmission
  - Enable 24-bit FLAC encoding without precision loss from the audio source

  **24-bit FLAC Support**
  - Add `bitsPerSample` field to `EncoderConfig` (16 or 24, default 16)
  - FLAC encoder uses s32-planar format scaled to 24-bit range when configured for 24-bit
  - Validate that 24-bit encoding is only allowed for FLAC codec (Sonos S2 requirement)
  - Extract and verify actual bit depth from FLAC header, warn on mismatch

  **Clipping Detection**
  - Track clipped samples (NaN, values outside [-1, 1]) in PCM processor
  - Report clipping count via heartbeat messages for audio quality diagnostics
  - Replace NaN values with 0 to prevent undefined encoder behavior

  **Encoder Optimizations**
  - Pre-allocate ADTS header buffer in AAC encoder (only bytes 3-6 vary per frame)
  - Reuse output queue array instead of reallocating to reduce GC pressure
  - Add detailed documentation for ADTS header structure and bit field layout

  **WAV Header Updates**
  - Support variable bit depth (16 or 24) in WAV header generation
  - Validate bits_per_sample in WebSocket handshake, reject invalid values
  - Calculate byte_rate and block_align dynamically based on bit depth

### Patch Changes

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`3f07d14`](https://github.com/brew-lab/thaumic-cast/commit/3f07d14365f3798baea4e34c37a42ced545529ad) Thanks [@skezo](https://github.com/skezo)! - Add manual speaker IP management API to standalone server

  **New HTTP Endpoints (thaumic-server)**
  - `POST /api/speakers/manual/probe` - Validate IP and probe for Sonos speaker
  - `POST /api/speakers/manual` - Add manual speaker (probes before persisting)
  - `DELETE /api/speakers/manual/:ip` - Remove manual speaker (with fallback for legacy entries)
  - `GET /api/speakers/manual` - List manual speaker IPs

  **Server Configuration**
  - Add `--data-dir` CLI option and `THAUMIC_DATA_DIR` env var for persistence
  - Add `data_dir` field to config.yaml
  - Return 503 SERVICE_UNAVAILABLE when data_dir not configured

  **Shared Code (thaumic-core)**
  - Add `validate_speaker_ip()` with `IpValidationError` enum
  - Add `ErrorCode` trait implementation for consistent error codes
  - Export `ErrorCode` trait for use by consumers
  - Add `set_app_data_dir(impl AsRef<Path>)` for flexible path passing

  **Desktop Refactoring**
  - Use shared `validate_speaker_ip()` instead of inline validation
  - Import `ErrorCode` trait for IP validation error handling

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`2109faf`](https://github.com/brew-lab/thaumic-cast/commit/2109faf6fa40452a56789ddd08f22ccf08d884bb) Thanks [@skezo](https://github.com/skezo)! - Add collapsible sidebar with intrinsic design
  - Sidebar can now be collapsed to icon-only mode for more content space
  - Collapse state persists across sessions via app store
  - Smooth CSS transitions for expand/collapse animation
  - Icons remain visible and functional in collapsed state
  - Responsive behavior adjusts to container width

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`896fabc`](https://github.com/brew-lab/thaumic-cast/commit/896fabc8df8a5b42ec400c48103ccaada8d2485f) Thanks [@skezo](https://github.com/skezo)! - Improve resilience to CPU spikes during audio streaming
  - Increase broadcast channel capacity from 100 to 500 frames (~10 seconds of buffer instead of ~2 seconds), allowing HTTP clients to absorb longer delivery delays without disconnecting
  - Increase WebSocket heartbeat timeout from 10 to 30 seconds, reducing spurious disconnects during system-wide CPU contention

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`478ab65`](https://github.com/brew-lab/thaumic-cast/commit/478ab650978fe271f8857307b835a4e1b61c5262) Thanks [@skezo](https://github.com/skezo)! - Standardize Card usage and mobile-first responsive design

  **Card Component**
  - Add optional `icon` prop that renders before the title (inherits title color via `currentColor`)
  - Add title text truncation support when Card has icons (flexbox layout with span wrapper)

  **Desktop App**
  - Update views to use Card's `title`/`icon` props instead of custom header styles
  - Convert sidebar and views to mobile-first container queries
  - Align Settings toggle layout with Server action row pattern (h4/p structure)
  - Server status card shows operational state with colored icon

  **Extension**
  - Use shared Input component in onboarding for consistent placeholder styling

  **Shared Styles**
  - Standardize input placeholder opacity (0.7) across apps

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`b03c4ee`](https://github.com/brew-lab/thaumic-cast/commit/b03c4ee54ce8c0590ad57a767c1b9315550b3dc4) Thanks [@skezo](https://github.com/skezo)! - Start minimized to system tray when launched via autostart

  When the app is launched with the `--minimized` flag (automatically passed by the autostart plugin), the main window is now hidden on startup, leaving only the system tray icon visible. On macOS, the dock icon is also hidden in this mode.

  This provides a seamless auto-start experience where the app runs in the background without interrupting the user's workflow.

- Updated dependencies [[`6921795`](https://github.com/brew-lab/thaumic-cast/commit/6921795b559217b5ee5342852e7c59b80fc858d4), [`7629de4`](https://github.com/brew-lab/thaumic-cast/commit/7629de408fa0aad7e2a454726d890fb32df3d6ee), [`a8ee07e`](https://github.com/brew-lab/thaumic-cast/commit/a8ee07e4510f88292c9452d8ead84ac79a3d077a), [`9ee78a4`](https://github.com/brew-lab/thaumic-cast/commit/9ee78a4240e0abe22ddff3765baf18988de2f9b3), [`823bbf7`](https://github.com/brew-lab/thaumic-cast/commit/823bbf7ec9cf517ddf5e1076c195de7e05b8be2b), [`4082c40`](https://github.com/brew-lab/thaumic-cast/commit/4082c40e2b7bef74d4a46d61c7325880a2169ddd), [`f158fb2`](https://github.com/brew-lab/thaumic-cast/commit/f158fb22a398e1adcac5b344b118a10a9bdcde61), [`b2d3b7c`](https://github.com/brew-lab/thaumic-cast/commit/b2d3b7c146d183217d79c04004f775c8dbedf0c8), [`08673ee`](https://github.com/brew-lab/thaumic-cast/commit/08673eee4b0c1916f7e4abb79caa49effcffc4f7), [`2109faf`](https://github.com/brew-lab/thaumic-cast/commit/2109faf6fa40452a56789ddd08f22ccf08d884bb), [`478ab65`](https://github.com/brew-lab/thaumic-cast/commit/478ab650978fe271f8857307b835a4e1b61c5262), [`be4e2d0`](https://github.com/brew-lab/thaumic-cast/commit/be4e2d0c281f8f3ec0cb24cbe00bec55c97808d9)]:
  - @thaumic-cast/protocol@0.2.0
  - @thaumic-cast/ui@1.0.0

## 0.9.0

### Minor Changes

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`0bb42f7`](https://github.com/brew-lab/thaumic-cast/commit/0bb42f7d38b93fbb523c87978ef8de066d357b12) Thanks [@skezo](https://github.com/skezo)! - Add manual speaker IP entry for networks where discovery fails
  - Users can manually enter Sonos speaker IP addresses when SSDP/mDNS discovery fails (VPNs, firewalls, network segmentation)
  - IPs are probed to verify they're valid Sonos devices before being saved
  - Manual speakers are merged with auto-discovered speakers during topology refresh
  - Added Input component to shared UI package
  - Manual entry available in onboarding SpeakerStep and Settings view

### Patch Changes

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`5943fa0`](https://github.com/brew-lab/thaumic-cast/commit/5943fa0c896b0b6fce4b3c1d25f4cfa435f17a00) Thanks [@skezo](https://github.com/skezo)! - Convert CSS module classes from camelCase to kebab-case
  - Updated all CSS module class selectors to use kebab-case naming convention
  - Updated corresponding TSX imports to use bracket notation for kebab-case properties
  - Enforced by new stylelint selector-class-pattern rule

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`da980ad`](https://github.com/brew-lab/thaumic-cast/commit/da980ad6a4baf8215e41379f190c252e9b1b9e8b) Thanks [@skezo](https://github.com/skezo)! - Debounce speaker list updates to reduce UI churn
  - Coalesce rapid event bursts (multi-speaker start/stop) into single fetch
  - Reduces API calls from 20+ to 5 during typical multi-speaker operations
  - 150ms debounce window balances responsiveness with efficiency

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`b91f86f`](https://github.com/brew-lab/thaumic-cast/commit/b91f86f3490c0343f454c76eefb4ea6a51ca8ca2) Thanks [@skezo](https://github.com/skezo)! - Use bounded channel for internal GENA events to prevent unbounded memory growth
  - Replaced unbounded channel with bounded channel (capacity 64)
  - Events are dropped with a warning if channel fills (safe since all trigger same recovery)
  - Prevents theoretical memory growth if receiver stalls during event spikes

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`37da618`](https://github.com/brew-lab/thaumic-cast/commit/37da618baaa04c4a314847e6862e026fd9b409ae) Thanks [@skezo](https://github.com/skezo)! - Optimize ICY metadata injection hot path
  - Cache formatted metadata to avoid repeated allocations when metadata unchanged
  - Pre-size output buffers based on expected metadata insertions
  - Lower per-block logging from info to trace level

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`9c37879`](https://github.com/brew-lab/thaumic-cast/commit/9c37879504d915177e9f0c955cb522b353308256) Thanks [@skezo](https://github.com/skezo)! - Reuse scratch buffer in ICY metadata injection to reduce allocation pressure
  - Replace per-chunk Vec allocation with reusable BytesMut buffer
  - Buffer grows to typical chunk size and stabilizes after a few calls
  - Reduces allocator churn on long audio streams

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`e188cd6`](https://github.com/brew-lab/thaumic-cast/commit/e188cd61c44d7f20de9520b8630efbb07be28789) Thanks [@skezo](https://github.com/skezo)! - Use tokio interval instead of sleep for timer loops
  - Reduces timer allocation overhead in WebSocket heartbeat and latency polling
  - Prevents timing drift by compensating for processing time

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`5e94ffd`](https://github.com/brew-lab/thaumic-cast/commit/5e94ffd4d5570e3bd2c7c65ff067c799b18a7712) Thanks [@skezo](https://github.com/skezo)! - Eliminate unnecessary memory copy for passthrough audio streams
  - Changed Transcoder trait to accept `Bytes` instead of `&[u8]`
  - Passthrough now returns input directly without copying
  - Removes ~100 memcpys/second for pre-encoded streams (AAC, FLAC, Vorbis)

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`3743c52`](https://github.com/brew-lab/thaumic-cast/commit/3743c520b35b115c246b6084cb57e20f0d4620d5) Thanks [@skezo](https://github.com/skezo)! - Fix latency session leak when WebSocket handler exits unexpectedly
  - Prune orphaned sessions during poll loop when stream no longer exists
  - Prevents sessions from being polled indefinitely after unexpected disconnects
  - Defense-in-depth cleanup for StreamGuard::drop edge cases

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`add7dd6`](https://github.com/brew-lab/thaumic-cast/commit/add7dd6abbc00b8e655352c64bbc42b1139252e1) Thanks [@skezo](https://github.com/skezo)! - Use allocation-free ASCII case-insensitive parsing for SSDP responses
  - Eliminates multiple string allocations per response during discovery burst
  - Uses byte-level comparison instead of to_lowercase()
  - Improves discovery performance on networks with many speakers

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`b166791`](https://github.com/brew-lab/thaumic-cast/commit/b1667915c0110df2809fe95cfd3028a8636024ba) Thanks [@skezo](https://github.com/skezo)! - Add theme-aware tray icons on Windows
  - Tray icon now adapts to Windows light/dark mode with 4 icon variants (light/dark x idle/active)
  - Icon updates automatically when system theme changes
  - macOS continues to use template icons for native theme adaptation

- Updated dependencies [[`5943fa0`](https://github.com/brew-lab/thaumic-cast/commit/5943fa0c896b0b6fce4b3c1d25f4cfa435f17a00), [`8375f3a`](https://github.com/brew-lab/thaumic-cast/commit/8375f3a50b11df70d428d52a451141257c0b3123), [`0bb42f7`](https://github.com/brew-lab/thaumic-cast/commit/0bb42f7d38b93fbb523c87978ef8de066d357b12), [`070afca`](https://github.com/brew-lab/thaumic-cast/commit/070afca65cc5c323aa0cc2e57117be1e846d04ed)]:
  - @thaumic-cast/ui@0.1.0

## 0.8.4

### Patch Changes

- [#33](https://github.com/brew-lab/thaumic-cast/pull/33) [`a15f0f9`](https://github.com/brew-lab/thaumic-cast/commit/a15f0f9f028a36efcdf66e6c91c3545cc43473d2) Thanks [@skezo](https://github.com/skezo)! - ### Improvements
  - **System Tray**: Add macOS template icons that automatically adapt to light/dark menu bar. The tray icon now switches between idle and active states based on streaming activity.

## 0.8.3

### Patch Changes

- [#32](https://github.com/brew-lab/thaumic-cast/pull/32) [`06490c3`](https://github.com/brew-lab/thaumic-cast/commit/06490c3aebf5c2f9d81b87932001ca9f5f400d8b) Thanks [@skezo](https://github.com/skezo)! - ### Bug Fixes
  - **Speaker Discovery**: Fix race condition where initial scan could miss speakers if discovery completed before the listener was registered. Now fetches existing groups immediately on mount.
  - **Playback Reliability**: Add retry logic with exponential backoff (200ms, 500ms, 1s) for transient SOAP errors (701, 714, 716) when starting playback. Previously, busy speakers would fail immediately requiring manual retry.
  - **GENA Subscriptions**: Only subscribe to coordinators for AVTransport. Satellites (Sub, surrounds) and bridges (Boost) don't support AVTransport and were returning 503 errors.

  ### Code Quality
  - Extract shared Tauri event payload types (`DiscoveryCompletePayload`, `NetworkHealthPayload`, `TransportStatePayload`) to `lib/events.ts`
  - Add `listenOnce` utility for one-shot event listening with timeout fallback
  - Add `SoapError::is_transient()` method to identify retryable errors
  - Add `with_retry` helper for SOAP operations with exponential backoff
  - Consolidate GENA subscription sync/cleanup functions for coordinators

- [#32](https://github.com/brew-lab/thaumic-cast/pull/32) [`7848217`](https://github.com/brew-lab/thaumic-cast/commit/784821772da8e0b1501653cd680f157d881b0a0e) Thanks [@skezo](https://github.com/skezo)! - ### Documentation
  - **Onboarding Firewall Step**: Update copy to explain mDNS multicast addresses (224._) that may appear in third-party firewalls like Little Snitch. Users were confused when seeing connections to unfamiliar 224._ addresses during speaker discovery.

- Updated dependencies [[`f633dda`](https://github.com/brew-lab/thaumic-cast/commit/f633dda4f4146a81a908c14a6b79dfc44ca6f674)]:
  - @thaumic-cast/ui@0.0.5

## 0.8.2

### Patch Changes

- Updated dependencies [[`21e4991`](https://github.com/brew-lab/thaumic-cast/commit/21e4991c5769c6d50b7cff677d05245fb6021afa)]:
  - @thaumic-cast/ui@0.0.4

## 0.8.1

### Patch Changes

- Updated dependencies [[`7af7ee1`](https://github.com/brew-lab/thaumic-cast/commit/7af7ee150acabc9812cf74bd8d1c9edd1e8edded)]:
  - @thaumic-cast/ui@0.0.3

## 0.8.0

## 0.7.0

### Minor Changes

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`ea2ed2f`](https://github.com/brew-lab/thaumic-cast/commit/ea2ed2f2102cdddd26216c963e4c0470a49c5605) Thanks [@skezo](https://github.com/skezo)! - Add multi-method Sonos speaker discovery for improved reliability
  - SSDP multicast (standard 239.255.255.250:1900)
  - SSDP broadcast (directed per-interface + 255.255.255.255 fallback)
  - mDNS/Bonjour (\_sonos.\_tcp.local.)

  All methods run in parallel and results are merged with comprehensive UUID normalization. This helps discover speakers on networks where multicast is blocked but mDNS works (common on macOS with firewall enabled).

### Patch Changes

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`01f2d22`](https://github.com/brew-lab/thaumic-cast/commit/01f2d22d14ef1a71f3b3a5c63eba10c1d67b7e4b) Thanks [@skezo](https://github.com/skezo)! - Add epoch-based latency measurement for video sync
  - Per-speaker playback epochs anchored to oldest prefill frame served
  - Emit `epochId` and `jitterMs` in latency events for extension state machine
  - Add `LatencyEvent::Stale` when no valid position data for 30s
  - TTL cleanup for epoch HashMap (max 20 entries per stream)

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`ec40759`](https://github.com/brew-lab/thaumic-cast/commit/ec407595bbf3424b3a2595f3124a49efcc05bbc1) Thanks [@skezo](https://github.com/skezo)! - Fix speaker discovery UI showing "No speakers found" prematurely during onboarding by using event-driven updates instead of timer-based polling

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`0d2d1d8`](https://github.com/brew-lab/thaumic-cast/commit/0d2d1d8a313f187bbe833ffbce710c67966aed8e) Thanks [@skezo](https://github.com/skezo)! - Add event-driven UI updates for network health and stream status, replacing polling with real-time Tauri events for more responsive speaker discovery and playback status

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`66883af`](https://github.com/brew-lab/thaumic-cast/commit/66883afd06379cec28fe6115aad8aa246a11f73c) Thanks [@skezo](https://github.com/skezo)! - Fix "launch at login" setting not persisting after app restart

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`e9d78dc`](https://github.com/brew-lab/thaumic-cast/commit/e9d78dc06f2f9c247ca904702fb29edb41039cdb) Thanks [@skezo](https://github.com/skezo)! - Fix macOS dock icon persisting after window is closed

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`bf687a6`](https://github.com/brew-lab/thaumic-cast/commit/bf687a6ad1f2b8110555f077f14b15fb0f33376b) Thanks [@skezo](https://github.com/skezo)! - Fix WAV/PCM stream stop timeout by closing HTTP connections before sending SOAP commands to Sonos

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`098bc11`](https://github.com/brew-lab/thaumic-cast/commit/098bc112946bc3a769e12ac76b2fab049a635e02) Thanks [@skezo](https://github.com/skezo)! - Redesign system tray menu with quick actions and status
  - Display app name with version and streaming status
  - Add Dashboard action to open the main window
  - Add Launch at Startup toggle for autostart control
  - Add Stop All Streams and Restart Server quick actions
  - Full i18n support with localized menu items

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`bf865cb`](https://github.com/brew-lab/thaumic-cast/commit/bf865cb344755388f2a2b7054728c9e6a5d1714b) Thanks [@skezo](https://github.com/skezo)! - Use platform-specific terminology in onboarding welcome step (menu bar on macOS, system tray on Windows/Linux)

- Updated dependencies [[`afbe950`](https://github.com/brew-lab/thaumic-cast/commit/afbe95005caa9dea84483d1fea0fe0c93e65e714)]:
  - @thaumic-cast/ui@0.0.2
  - @thaumic-cast/protocol@0.1.1

## 0.6.1

### Patch Changes

- [#19](https://github.com/brew-lab/thaumic-cast/pull/19) [`aae78f0`](https://github.com/brew-lab/thaumic-cast/commit/aae78f008ec7a019c8f312db9c288e34462e1a99) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): resolve macOS "damaged app" error with ad-hoc signing
  - Add explicit ad-hoc signing identity for macOS builds
  - Set minimum macOS version to 12.0 (Monterey)
  - Add bundle metadata (category, copyright, publisher, description)

## 0.6.0

### Minor Changes

- [#17](https://github.com/brew-lab/thaumic-cast/pull/17) [`06ffe4f`](https://github.com/brew-lab/thaumic-cast/commit/06ffe4f80c6837314941d1e47115143f3bd44d2d) Thanks [@skezo](https://github.com/skezo)! - Add latency monitoring service for measuring audio playback delay
  - Add GetPositionInfo SOAP call to query Sonos playback position
  - Track stream timing via sample count for precise source position
  - Create LatencyMonitor service with high-frequency polling (100ms)
  - Calculate latency with RTT compensation and EMA smoothing
  - Emit LatencyEvent broadcasts with confidence scoring
  - Foundation for future video-to-audio sync feature

- [#17](https://github.com/brew-lab/thaumic-cast/pull/17) [`cf0b867`](https://github.com/brew-lab/thaumic-cast/commit/cf0b867942b54fd1f099d1bc031ebe1cc5f2b860) Thanks [@skezo](https://github.com/skezo)! - Add server-side WAV encoding for lossless audio streaming
  - Add "Lossless (WAV)" codec option that sends raw PCM from browser to desktop app
  - Desktop app wraps PCM in WAV container for true lossless quality
  - Works universally since PCM passthrough has no browser codec dependencies
  - Hide bitrate selector in UI for lossless codecs (no bitrate options)

### Patch Changes

- [#17](https://github.com/brew-lab/thaumic-cast/pull/17) [`ca0081e`](https://github.com/brew-lab/thaumic-cast/commit/ca0081ef4ceaaad2d3cced16a29be293bcc01e8b) Thanks [@skezo](https://github.com/skezo)! - Improve UI polish with themed scrollbars and better typography
  - Add thin themed scrollbars using `scrollbar-width: thin` and `scrollbar-color` with the primary color for a consistent, subtle appearance
  - Apply `text-wrap: balance` to headings and `text-wrap: pretty` to paragraphs for improved text layout

- Updated dependencies [[`06ffe4f`](https://github.com/brew-lab/thaumic-cast/commit/06ffe4f80c6837314941d1e47115143f3bd44d2d)]:
  - @thaumic-cast/protocol@0.1.0

## 0.5.0

### Minor Changes

- [#15](https://github.com/brew-lab/thaumic-cast/pull/15) [`f65dae0`](https://github.com/brew-lab/thaumic-cast/commit/f65dae0711e26bf2682b604474125b70dc28820e) Thanks [@skezo](https://github.com/skezo)! - ### Theme System
  - Add dark/light mode support with automatic system preference detection
  - Adopt mystical violet OKLCH color palette with semantic token layers
  - Add motion tokens with reduced-motion support

  ### Internationalization
  - Add i18n framework with English translations for desktop and extension
  - Detect system/browser language preferences automatically

  ### Multi-Group Casting
  - Add UI to select and cast to multiple Sonos speaker groups simultaneously

  ### Onboarding
  - Add first-time user onboarding wizard with platform-specific firewall instructions
  - Defer network services until firewall warning is acknowledged

  ### Network Health Monitoring
  - Detect VPN/network issues that prevent speaker communication
  - Show contextual warnings when speakers aren't responding
  - Improve error messaging for no-speakers-found state

  ### ActiveCastCard Redesign
  - Redesign with artwork background and dynamic color extraction
  - Add playback controls (play/pause, stop)
  - Add view transitions for track changes
  - Make title clickable to navigate to source tab

  ### Shared UI Components
  - Add VolumeControl with fill indicator and mute button
  - Add IconButton component
  - Add Alert component with error/warning/info variants and dismiss support

  ### Accessibility
  - Improve WCAG 2.1 AA compliance across extension UI
  - Ensure proper contrast ratios for all text elements

  ### Fixes
  - Stop speakers immediately when stream ends
  - Switch speakers to queue after stopping stream
  - Clean up existing stream when starting playback on same speaker
  - Sync transport state for stream recovery
  - Reconnect when server settings change
  - Use static branding in DIDL-Lite metadata

## 0.4.1

## 0.4.0

## 0.3.1

### Patch Changes

- [#9](https://github.com/brew-lab/thaumic-cast/pull/9) [`9751058`](https://github.com/brew-lab/thaumic-cast/commit/9751058c2b06c0e40d48e3b0aecd5cfe410be3e5) Thanks [@skezo](https://github.com/skezo)! - Fix automated release workflow
  - Change changesets config from `linked` to `fixed` to ensure both packages always version together
  - Add version mismatch detection in release-pr workflow
  - Fix missing Linux build dependencies in release workflow
  - Add `tauriScript` config for bun in tauri-action
  - Use `workflow_call` to trigger release builds automatically (no PAT required)

## 0.3.0

### Minor Changes

- [#7](https://github.com/brew-lab/thaumic-cast/pull/7) [`b354fbf`](https://github.com/brew-lab/thaumic-cast/commit/b354fbfcf4b7611042611fafa6f91d747034c321) Thanks [@skezo](https://github.com/skezo)! - Add native power state detection and battery-aware audio config
  - Desktop app now detects system power state using native OS APIs (starship-battery)
  - Power state is sent to extension via WebSocket, bypassing browser Battery API limitations
  - Extension automatically selects lower-quality audio config when on battery to prevent audio dropouts
  - Added audio pipeline monitoring to detect silent failures and source starvation
  - Session health tracking reports audio drops for config learning

## 0.1.1

### Patch Changes

- [#2](https://github.com/brew-lab/thaumic-cast/pull/2) [`e9169f5`](https://github.com/brew-lab/thaumic-cast/commit/e9169f5094b25262f7f376b82954d46160ca9f40) Thanks [@skezo](https://github.com/skezo)! - Fix runtime errors and audio streaming issues
  - Fix nested anchor tags in Sidebar causing "improper nesting of interactive content" warnings
  - Fix TypeScript types to match Rust backend ZoneGroup structure
  - Fix undefined coordinator access causing infinite re-render loop
  - Fix AudioWorkletNode not connected to audio graph, preventing audio capture
  - Fix codec mismatch in WebSocket handshake causing wrong Content-Type for Sonos
  - Fix XML escaping in SOAP/DIDL to escape all 5 XML special characters (was missing " and ')
