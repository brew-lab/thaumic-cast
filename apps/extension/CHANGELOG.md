# @thaumic-cast/extension

## 0.16.0

### Minor Changes

- [#563](https://github.com/brew-lab/thaumic-cast/pull/563) [`bf1ec89`](https://github.com/brew-lab/thaumic-cast/commit/bf1ec89e53f001a7f535c2195f339ef67361eac5) Thanks [@skezo](https://github.com/skezo)! - feat(extension): try casts with less delay

  You can now cast with less delay, so that when you watch video, the sound keeps closer to the picture. Turn on Low delay (experimental) in the extension's settings under Finer points, or in the desktop app's settings under Casting. It is off until you do.

  There is then a button with a lightning bolt at the end of Cast. While it is filled, the next cast has low delay; press it before you cast music. The line above Cast says it too, and the bolt stays with the cast while it plays. Your last choice is kept.

  - The price: speakers cut out more easily when the Wi-Fi stalls, and there may be a short skip or pause in the first minute. The warnings about a speaker about to cut out do not cover these casts.
  - It needs a stereo PCM cast, which is what Luxurious sends, and the desktop app or server from this release with clock drift correction on.
  - It works together with video sync. The sound is late for about the first minute, until the popup says "In step". Fine-tune is kept apart for low-delay casts and starts at no adjustment.
  - It has been tried on a Play:1, a stereo pair, a group and a Playbar. If you try it on something else, tell us how it went.

- [#529](https://github.com/brew-lab/thaumic-cast/pull/529) [`3941005`](https://github.com/brew-lab/thaumic-cast/commit/3941005dd73aeda9898ce2388f471a64303316a4) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show what is casting first when several tabs cast

  - While other tabs are casting, the popup opens on their casts, with the tab you are on in one short card under them. Press Cast this tab to choose its rooms.
  - A room that another tab is casting to now names that cast in the room list.
  - The popup now names the rooms a cast affects: "Kitchen leaves its cast." or "Kitchen stops what it is playing." It used to say that the whole cast would end, although it plays on in its other rooms.
  - Go to tab now brings the tab's window forward when the tab is in another window.
  - Cancel is off while a cast is starting, in the popup and in the desktop app, because it would not stop the cast.
  - A double-click now acts on one button only, in the popup and in the desktop app. Its second click could start a cast or tick a room that had just appeared under the pointer.
  - When a cast fails to start while Add a room is open, the desktop app now says so.
  - The line above Cast now also says that a room stops what it is playing when music in another room starts again.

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

- [#570](https://github.com/brew-lab/thaumic-cast/pull/570) [`e8cd4fc`](https://github.com/brew-lab/thaumic-cast/commit/e8cd4fc997b728c1f26e77a251ca5dbe0fd618d0) Thanks [@skezo](https://github.com/skezo)! - fix: draw the line over the popup's Cast bar, and a greyed-out slider's handle in one colour

- [#584](https://github.com/brew-lab/thaumic-cast/pull/584) [`7659c6b`](https://github.com/brew-lab/thaumic-cast/commit/7659c6b834f91bc514268b4c2e2d2becf4a77b83) Thanks [@skezo](https://github.com/skezo)! - fix: draw buttons at their true size on a scaled display, as tall as the controls beside them

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - fix(ui): make the rooms of a running cast easier to read

  - Long room names are shown whole here too, with "Joining…" or "May cut out" in plain words beside them.
  - A room that did not join says so once, on the line with Try again, and no longer beside its name as well.
  - The heading over the rooms lists their volumes only while the rooms are hidden.

- [#579](https://github.com/brew-lab/thaumic-cast/pull/579) [`6715601`](https://github.com/brew-lab/thaumic-cast/commit/67156013cb5ce781a065e2211b5f981c076d96c1) Thanks [@skezo](https://github.com/skezo)! - feat: make Cancel beside Cast and Add an X

  Cancel is now an X in an outlined box, which leaves more room for what Cast and Add say.

- [#591](https://github.com/brew-lab/thaumic-cast/pull/591) [`c95c243`](https://github.com/brew-lab/thaumic-cast/commit/c95c24328b8d8b6df8071720c1e55d91ff8c5e8e) Thanks [@skezo](https://github.com/skezo)! - fix: in a Windows contrast theme, grey out the low delay button with Cast, and keep the list still when you choose a saved set

- [#599](https://github.com/brew-lab/thaumic-cast/pull/599) [`33708f3`](https://github.com/brew-lab/thaumic-cast/commit/33708f36a53a1454d20a299d9e3a1735351b4481) Thanks [@skezo](https://github.com/skezo)! - fix: in a Windows contrast theme, draw an edge round a dialog and an open list, so you can see where they end

- [#595](https://github.com/brew-lab/thaumic-cast/pull/595) [`ea3a2e2`](https://github.com/brew-lab/thaumic-cast/commit/ea3a2e28482aa7d1fe74cb03818002aa1b748997) Thanks [@skezo](https://github.com/skezo)! - fix: in a Windows contrast theme, show clearly what is on, off, ticked, busy or disabled, and draw a slider's track

- [#605](https://github.com/brew-lab/thaumic-cast/pull/605) [`d9f2eea`](https://github.com/brew-lab/thaumic-cast/commit/d9f2eea9afe7f58bd0065f6f6db141f728efd547) Thanks [@skezo](https://github.com/skezo)! - fix: keep a dialog's two buttons side by side, except in a very narrow window

- [#525](https://github.com/brew-lab/thaumic-cast/pull/525) [`ba8c226`](https://github.com/brew-lab/thaumic-cast/commit/ba8c226c6aa0b4ebb64f716cf23b34f7e9ff53c3) Thanks [@skezo](https://github.com/skezo)! - fix(extension): find the desktop app again after it goes away

  - Opening the popup while the desktop app was restarting could use up the attempts to reconnect before the app was back. Opening the popup no longer costs any attempts.
  - When the app came back on a different port, the extension kept trying the old one, and Reconnect did too. It now looks at the other ports: at once when the old one accepts connections but nothing answers there, after the time a restart takes when it refuses them, and when you open the popup after "Connection lost". With two copies of the app on one computer, it goes back to the one it was using if that one returns within a restart's time.
  - Pressing Cast while the app did not answer made the extension forget where the app was.
  - After a change of the server setting, the extension could go on trying the old server, and connect to it.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`dd713b0`](https://github.com/brew-lab/thaumic-cast/commit/dd713b09a6624a2edcb48a6aa1c0b0c403821354) Thanks [@skezo](https://github.com/skezo)! - fix(extension): show a room as free as soon as its cast stops

  After you pressed Stop, the popup said for about half a second that the room was "In use", and that it would stop what it was playing. That was your own cast, still fading from the speaker. The room now reads as free at once.

- [#539](https://github.com/brew-lab/thaumic-cast/pull/539) [`3bf1688`](https://github.com/brew-lab/thaumic-cast/commit/3bf168891a133f9ec7d7d6b31afd7221fd3024dc) Thanks [@skezo](https://github.com/skezo)! - fix(extension): show the speakers' current health when the extension connects

  The extension ignored what the desktop app said about the speakers when it connected. A warning such as "No reply from the speakers" could stay after the app had restarted and found them, and a problem that was already there was not shown until it changed.

- [#596](https://github.com/brew-lab/thaumic-cast/pull/596) [`030840a`](https://github.com/brew-lab/thaumic-cast/commit/030840a2eb4b4c099f44838f377c344221124103) Thanks [@skezo](https://github.com/skezo)! - fix(extension): let a room that left a cast go from the popup

  - A room that was said not to have joined, but played the cast a little later, said "Did not join" again once it left the cast or you removed it. It now goes from the popup like any other room.
  - With two rooms added at once, one that joined and then left said "Joining…" again for as long as the other was still joining. It goes at once as well.

- [#525](https://github.com/brew-lab/thaumic-cast/pull/525) [`ba8c226`](https://github.com/brew-lab/thaumic-cast/commit/ba8c226c6aa0b4ebb64f716cf23b34f7e9ff53c3) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep the latest volume, mute and rooms while the popup is closed

  When the browser paused the extension in the background, the popup could come back with the volume, mute and rooms as they were when the extension connected. It now keeps the latest ones.

- [#571](https://github.com/brew-lab/thaumic-cast/pull/571) [`8b6c21c`](https://github.com/brew-lab/thaumic-cast/commit/8b6c21c7e9cb29fdee28da18d27c3cdd871911e7) Thanks [@skezo](https://github.com/skezo)! - fix(extension): remember the rooms you add to a cast

  - Last cast now keeps the rooms you add while a cast plays, and drops the ones you remove. It used to keep the rooms you had started with.
  - When the cast ends, the popup chooses those rooms again, unless another cast has one of them.
  - A room that stopped by itself, because someone played something else there, stays in Last cast.

- [#576](https://github.com/brew-lab/thaumic-cast/pull/576) [`8e5497a`](https://github.com/brew-lab/thaumic-cast/commit/8e5497a8eb74b9f0e381fb8d7c32fda6cb158c83) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep a room that joins late in Last cast, and let one go that you remove twice

  - A room that was said not to have joined is part of Last cast once it joins after all, unless you have removed it.
  - A room you removed, brought back with Undo and removed again at once stayed listed in the cast, although it had stopped. It now leaves the list both times.

- [#601](https://github.com/brew-lab/thaumic-cast/pull/601) [`1eca2d6`](https://github.com/brew-lab/thaumic-cast/commit/1eca2d67a823ba9b46961b4558e3958901af084e) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep a room that left a cast out of it while other rooms still start

  With several rooms starting or being added at once, one that began to play and then left, or was given other music, was listed in the cast again as soon as the last room had started. If it was playing something else, it stayed listed until the cast ended. It now stays out.

- [#568](https://github.com/brew-lab/thaumic-cast/pull/568) [`70d05d8`](https://github.com/brew-lab/thaumic-cast/commit/70d05d8d7e4987ff2c30b209923534a9e29e4045) Thanks [@skezo](https://github.com/skezo)! - fix: show in every part of Settings that a change waits for the next cast

  Change a setting while a cast plays, and the line that says it applies from the next cast now stays at the bottom of the window, whichever setting you changed.

  - In the extension it used to sit at the top of Audio, often well out of sight. It now speaks up for Video sync and Keep the tab awake as well.
  - In the desktop app, Casting now says that its settings are for apps cast from that window. The browser extension has settings of its own.

- [#557](https://github.com/brew-lab/thaumic-cast/pull/557) [`4886d16`](https://github.com/brew-lab/thaumic-cast/commit/4886d167c0a750905910a8e13e6031fed52f2b21) Thanks [@skezo](https://github.com/skezo)! - fix(extension): show "No reply from the speakers" again after you dismissed it for another problem

  A dismissed "No reply from the speakers" stayed hidden after you changed the server's address, although the new server's speakers did not reply either. It also stayed hidden in a popup that was open while the speakers answered and then went quiet again. Both now show it.

- [#525](https://github.com/brew-lab/thaumic-cast/pull/525) [`ba8c226`](https://github.com/brew-lab/thaumic-cast/commit/ba8c226c6aa0b4ebb64f716cf23b34f7e9ff53c3) Thanks [@skezo](https://github.com/skezo)! - fix(extension): notice when the desktop app stops answering

  If the connection to the desktop app went silent without closing, the extension went on saying it was connected, with an old or empty list of rooms, until its server setting was changed. It now connects again when the app has not answered for 15 to 20 seconds.

- [#558](https://github.com/brew-lab/thaumic-cast/pull/558) [`beb289b`](https://github.com/brew-lab/thaumic-cast/commit/beb289b6bc74fdedf889506aed0c9e29543c7c3f) Thanks [@skezo](https://github.com/skezo)! - fix(extension): say so whenever a cast ends by itself

  - When the desktop app crashed, or the connection to it dropped, the cast was gone from the popup without a word. The popup now says that the connection was lost, at once or the next time you open it, and until then the toolbar button shows a "!".
  - A cast to rooms that play as one group was named with some rooms twice, as in "Cast to Bedroom, Kitchen + Kitchen ended". It is now named as the popup lists it: "Cast to Bedroom + Kitchen ended".
  - After you stopped a cast and cast the same tab again, the new cast could still show a room that had not joined the old one, or a note about a room that had left it.
  - When several casts ended together, the open popup named only the last of them. It now names them all.

- [#569](https://github.com/brew-lab/thaumic-cast/pull/569) [`b3ae3fe`](https://github.com/brew-lab/thaumic-cast/commit/b3ae3fef6a89bac014a747cb3af98872f0de8dad) Thanks [@skezo](https://github.com/skezo)! - fix: show in Settings when one setting stops another

  - **Extension:** Video sync is greyed out, and says why, when it cannot work: with browser-wide capture on, or with a Quality that is not PCM. Browser-wide capture now sits above the settings it switches off.
  - **Extension:** the note on Low delay also names speaker monitoring, which it needs as much as clock drift correction.
  - **Desktop app:** Speaker head start is a slider, as on Android, in steps of 250 ms. It is saved when you let go.
  - **Desktop app:** Check for updates is a row like the others in About.
  - **Both:** About links to the privacy policy.
  - "Start no louder than" in the extension is now saved when you let go as well, and not at every step on the way.

- [#540](https://github.com/brew-lab/thaumic-cast/pull/540) [`7c15ef6`](https://github.com/brew-lab/thaumic-cast/commit/7c15ef6b4740a143edccca2eb56b9c861c28b4d7) Thanks [@skezo](https://github.com/skezo)! - fix(extension): end a cast when the desktop app stops answering

  If the desktop app hung, or its computer dropped off the network, the rooms went quiet but the popup went on listing the cast, for up to two minutes or until you stopped it. The cast now ends when the app has not answered for 30 to 35 seconds, and the popup says why.

- [#557](https://github.com/brew-lab/thaumic-cast/pull/557) [`4886d16`](https://github.com/brew-lab/thaumic-cast/commit/4886d167c0a750905910a8e13e6031fed52f2b21) Thanks [@skezo](https://github.com/skezo)! - fix(extension,desktop): say no speaker answered only once the search has ended

  While the desktop app was still looking for speakers, for 5 to 8 seconds after its first start, the popup and the Rooms page already said that no speaker had answered, and told you to check them. They now say "Asking for rooms…" until the search has ended. The extension's introduction did the same, and it now also names the setting to switch on when the speakers refuse because Sonos UPnP is off. When speakers were found but do not reply, the desktop's Cast page no longer goes on asking, and its Rooms page no longer says that none were found.

- [#585](https://github.com/brew-lab/thaumic-cast/pull/585) [`1cec3d6`](https://github.com/brew-lab/thaumic-cast/commit/1cec3d6639350639c1397de164f152b6eacce6ce) Thanks [@skezo](https://github.com/skezo)! - fix: keep even space round a switch's thumb on a scaled display, and keep the thumb still when you press it with animations off

- [#614](https://github.com/brew-lab/thaumic-cast/pull/614) [`9ad573c`](https://github.com/brew-lab/thaumic-cast/commit/9ad573cbd66528470403fe38f76174a770f1e75c) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep a tab paused when you pause it before the speakers play

  If you paused a cast in the Sonos app, pressed Play in the tab and paused it again at once, the tab started again by itself as soon as the speakers played. It now stays paused.

- [#566](https://github.com/brew-lab/thaumic-cast/pull/566) [`a70d03a`](https://github.com/brew-lab/thaumic-cast/commit/a70d03a11ff50953911e5b8c5dfff460df4c7f61) Thanks [@skezo](https://github.com/skezo)! - fix(extension): make video sync work whichever room leads the group

  A cast to several rooms could say "Locking on…" from start to finish, with the sound late. Video sync measured the room that comes first by name, but Sonos can only be measured at the room that leads the group. It now follows that room.

- Updated dependencies [[`e8cd4fc`](https://github.com/brew-lab/thaumic-cast/commit/e8cd4fc997b728c1f26e77a251ca5dbe0fd618d0), [`7659c6b`](https://github.com/brew-lab/thaumic-cast/commit/7659c6b834f91bc514268b4c2e2d2becf4a77b83), [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016), [`6715601`](https://github.com/brew-lab/thaumic-cast/commit/67156013cb5ce781a065e2211b5f981c076d96c1), [`bf1ec89`](https://github.com/brew-lab/thaumic-cast/commit/bf1ec89e53f001a7f535c2195f339ef67361eac5), [`3941005`](https://github.com/brew-lab/thaumic-cast/commit/3941005dd73aeda9898ce2388f471a64303316a4), [`c95c243`](https://github.com/brew-lab/thaumic-cast/commit/c95c24328b8d8b6df8071720c1e55d91ff8c5e8e), [`33708f3`](https://github.com/brew-lab/thaumic-cast/commit/33708f36a53a1454d20a299d9e3a1735351b4481), [`ea3a2e2`](https://github.com/brew-lab/thaumic-cast/commit/ea3a2e28482aa7d1fe74cb03818002aa1b748997), [`d9f2eea`](https://github.com/brew-lab/thaumic-cast/commit/d9f2eea9afe7f58bd0065f6f6db141f728efd547), [`7678b10`](https://github.com/brew-lab/thaumic-cast/commit/7678b1079738e1073f718e9656587846e55f2ef5), [`3569d96`](https://github.com/brew-lab/thaumic-cast/commit/3569d96ebd19f1364db95d231ae8a5149faed70c), [`8b6c21c`](https://github.com/brew-lab/thaumic-cast/commit/8b6c21c7e9cb29fdee28da18d27c3cdd871911e7), [`70d05d8`](https://github.com/brew-lab/thaumic-cast/commit/70d05d8d7e4987ff2c30b209923534a9e29e4045), [`ebc3f2f`](https://github.com/brew-lab/thaumic-cast/commit/ebc3f2fad29121832f2ef5091504aac427e2c819), [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016), [`b3ae3fe`](https://github.com/brew-lab/thaumic-cast/commit/b3ae3fef6a89bac014a747cb3af98872f0de8dad), [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016), [`beb289b`](https://github.com/brew-lab/thaumic-cast/commit/beb289b6bc74fdedf889506aed0c9e29543c7c3f), [`1cec3d6`](https://github.com/brew-lab/thaumic-cast/commit/1cec3d6639350639c1397de164f152b6eacce6ce)]:
  - @thaumic-cast/ui@6.0.0
  - @thaumic-cast/protocol@0.8.0

## 0.15.1

### Patch Changes

- [#511](https://github.com/brew-lab/thaumic-cast/pull/511) [`db827f1`](https://github.com/brew-lab/thaumic-cast/commit/db827f1a785fb6812942ba9aa650bf46e086ca87) Thanks [@skezo](https://github.com/skezo)! - feat(extension): suggest an update to anyone on a desktop app or server older than v0.15.0

  The popup now says when the desktop app or server is older than v0.15.0, with a link to the download page. Before, only v0.11.0 and older were told. Older versions still work, and the notice can be dismissed.

- Updated dependencies [[`db827f1`](https://github.com/brew-lab/thaumic-cast/commit/db827f1a785fb6812942ba9aa650bf46e086ca87)]:
  - @thaumic-cast/shared@0.1.1
  - @thaumic-cast/ui@5.0.1

## 0.15.0

### Minor Changes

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

- [#457](https://github.com/brew-lab/thaumic-cast/pull/457) [`32337b4`](https://github.com/brew-lab/thaumic-cast/commit/32337b4064ff42560fe070263cd3c1e076235d46) Thanks [@skezo](https://github.com/skezo)! - fix: browser-wide capture records only the browser that asked for it

  The desktop app accepted any program's name for browser-wide capture, and when the program was not running it captured whichever supported browser had started first. It now captures only Chrome, Edge or Brave, and only the one the extension names. Anything else is refused, and the extension says why. An extension too old to name its browser needs updating to use browser-wide capture.

- [#494](https://github.com/brew-lab/thaumic-cast/pull/494) [`fa09af5`](https://github.com/brew-lab/thaumic-cast/commit/fa09af5bbe97abc5732f4d801065dc226562350b) Thanks [@skezo](https://github.com/skezo)! - fix(ui): keep long names, focus rings and tooltips out of the way

  Where an app can be cast, the desktop window opens on a new Cast page, and Settings has a Casting section with "Start no louder than". In a narrow window, the names shown beside the icons on the left no longer cover the icon above, which took the first click on it.

  In the extension and the desktop app, a long name in a list or a notice stays inside its box, and the focus rings of "Add a room" and of a cast's title are drawn whole.

- [#495](https://github.com/brew-lab/thaumic-cast/pull/495) [`18d5c52`](https://github.com/brew-lab/thaumic-cast/commit/18d5c52349b2b91804e8a2f5198e37b1808f12bf) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): introduce the app as it is, now that it casts apps

  The desktop app's introduction no longer says that all sound comes from the browser. On Windows 11 the extension is offered as optional, for casting one browser tab, and nothing is waited for. The last step keeps what is still to be known and drops what the steps before it have said.

  In the introduction of both apps, each step now opens at its top, and a screen reader hears the title of every step.

- Updated dependencies [[`cb017c9`](https://github.com/brew-lab/thaumic-cast/commit/cb017c919b2b5a2eead2ecc594300edf8de15616)]:
  - @thaumic-cast/protocol@0.7.0
  - @thaumic-cast/ui@5.0.0

## 0.14.2

### Patch Changes

- [#467](https://github.com/brew-lab/thaumic-cast/pull/467) [`ec85ca5`](https://github.com/brew-lab/thaumic-cast/commit/ec85ca526c573b0f9821e8d93c027b5c1102af5b) Thanks [@skezo](https://github.com/skezo)! - fix(core): say which room did not answer when a cast cannot start

  A cast to a speaker that is switched off, or has just been plugged in, ended with "No speaker began playing". The extension and the Android app now name the room that is not answering, and suggest giving it a minute if it has just been plugged in.

- Updated dependencies [[`ec85ca5`](https://github.com/brew-lab/thaumic-cast/commit/ec85ca526c573b0f9821e8d93c027b5c1102af5b)]:
  - @thaumic-cast/protocol@0.6.3
  - @thaumic-cast/ui@4.0.3

## 0.14.1

### Patch Changes

- [#455](https://github.com/brew-lab/thaumic-cast/pull/455) [`5f5994b`](https://github.com/brew-lab/thaumic-cast/commit/5f5994b11bb7bab76839b55005e8c5243745f35a) Thanks [@skezo](https://github.com/skezo)! - fix: keep a new cast going when a speaker says it has stopped before its first audio

  A speaker can report that it is stopped while it waits for the first audio of a cast. The cast could then end within a second of starting. A room that has just joined now has 5 seconds to start playing before a stop counts.

- [#436](https://github.com/brew-lab/thaumic-cast/pull/436) [`92c3505`](https://github.com/brew-lab/thaumic-cast/commit/92c3505c46cff4ce324d3fc2fd77abe7d48794d8) Thanks [@skezo](https://github.com/skezo)! - fix(extension): list a room added in the Sonos app while the connection was coming back

  A room added to a cast's group in the Sonos app now joins the cast in the extension even when it was added in the few seconds the extension was reconnecting to the desktop app. When the connection is back, the extension compares its casts with the rooms the desktop app holds for them and adds the ones it missed. A room that stopped from the Sonos side and left the cast is not added back.

- [#460](https://github.com/brew-lab/thaumic-cast/pull/460) [`b256b48`](https://github.com/brew-lab/thaumic-cast/commit/b256b48d736892ba97549651c82517192263a575) Thanks [@skezo](https://github.com/skezo)! - fix(core): say when a speaker never fetched the audio, and why

  A firewall or VPN can stop a speaker reaching the computer that sends the audio, although every command to the speaker succeeds. The cast then looked as if it was playing, in silence. It now ends once the speaker has given up, usually within about 10 seconds, and the extension and the desktop app name the room and the usual cause. The log also gives the address and port the speaker must be able to reach.

- [#435](https://github.com/brew-lab/thaumic-cast/pull/435) [`307087c`](https://github.com/brew-lab/thaumic-cast/commit/307087c23b58bf22e0bb086722fb15e3ae08b704) Thanks [@skezo](https://github.com/skezo)! - fix(extension): change the cast card once when a room joins a one-room cast

  Adding a room to a cast playing in one room first showed the joining room's row beside the playing room's, which narrowed the playing room's volume slider, and then, once the room had joined, changed the card again into the main volume line and the rooms list. The card now takes its several-rooms form as soon as the room starts joining, and keeps it if the join fails. Until the new room plays, the main volume line is named by and shows the level of the room already playing.

## 0.14.0

### Minor Changes

- [#351](https://github.com/brew-lab/thaumic-cast/pull/351) [`ded2721`](https://github.com/brew-lab/thaumic-cast/commit/ded2721bc4e1276f5191f50e4be27ab675ddc6fb) Thanks [@skezo](https://github.com/skezo)! - feat(core): a room added to a cast in the Sonos app becomes part of the cast

  Adding a room to a cast's group in the Sonos app always made it play the cast, but Thaumic Cast did not know about it: the room was not listed, had no volume, and if the room the cast started in then left the group, the whole cast ended. Now the room joins the cast. The extension and the Android app list it with its own volume and can remove it, and it carries the cast on if the other rooms leave. When the cast stops, the rooms stay grouped as you left them in the Sonos app.

### Patch Changes

- [#304](https://github.com/brew-lab/thaumic-cast/pull/304) [`3eaa09d`](https://github.com/brew-lab/thaumic-cast/commit/3eaa09da7f5a13f87b44ad20a94aaadef377861a) Thanks [@skezo](https://github.com/skezo)! - Cover art and site icons that load very quickly, such as a cached cover when a cast starts, now show instead of staying
  on the placeholder. A picture that failed is tried again when it comes back.

- [#399](https://github.com/brew-lab/thaumic-cast/pull/399) [`2618883`](https://github.com/brew-lab/thaumic-cast/commit/2618883794c78e95754985f4b444e08440eb60fb) Thanks [@skezo](https://github.com/skezo)! - feat(ui): every Clacks on screen walks in step

  When two or more Clacks show at once (a room's "Joining…" badge beside "Starting…", or a busy button beside the search for rooms), they now walk together, in step, and one that appears joins the walk where it is rather than starting it again. Each step is a touch slower, 133 ms, so it lands on whole frames at 60, 90 and 120 Hz.

- [#306](https://github.com/brew-lab/thaumic-cast/pull/306) [`be77881`](https://github.com/brew-lab/thaumic-cast/commit/be77881fcbe2aae3801c4ecd016be3a2188a58da) Thanks [@skezo](https://github.com/skezo)! - Pressing Cast now moves focus to the new cast's title. It used to land on Settings, or on another cast's volume slider if
  one was running. Pressing Stop now moves focus to the next cast's title instead of its Stop button, so a second press
  can't stop that cast too.

- [#370](https://github.com/brew-lab/thaumic-cast/pull/370) [`68816ad`](https://github.com/brew-lab/thaumic-cast/commit/68816ad45bee22e60fde1d491299d0e07488cdc2) Thanks [@skezo](https://github.com/skezo)! - fix(core): hand a cast on when its leading speaker stops answering

  When the speaker leading a cast to several rooms was unplugged or lost power, the other rooms fell silent and stayed that way. Now another room of the cast takes the lead within seconds and carries on, and you are told which room dropped out. A cast to one room whose speaker stops answering, or whose rooms all do, now ends with a message saying so, instead of staying on in silence until you stop it. Removing a speaker that has stopped answering no longer stalls for a quarter of a minute, and a cast stopped mid-handover is no longer handed to a room.

- [#329](https://github.com/brew-lab/thaumic-cast/pull/329) [`d7ca85a`](https://github.com/brew-lab/thaumic-cast/commit/d7ca85a15b907dd1cfbfd79f17d89f8a13745934) Thanks [@skezo](https://github.com/skezo)! - If the extension's offscreen document closes mid-cast, the popup no longer keeps showing casts that have stopped. The background now hears the document go, ends its casts, marks the companion connection lost and reconnects. Casts restored after a background restart are also ended when no offscreen document is left to hold them. Each ended cast is announced like any cast that stops on its own: "Cast to Kitchen ended. The browser shut this extension's listening part, and the audio went with it. Cast again."

- [#304](https://github.com/brew-lab/thaumic-cast/pull/304) [`4f1e029`](https://github.com/brew-lab/thaumic-cast/commit/4f1e0295e86e4d55a5c7ed7e7c3fef307ea4a82d) Thanks [@skezo](https://github.com/skezo)! - The onboarding step's header is now the same height as the popup's header, so it no longer looks cramped.

- [#306](https://github.com/brew-lab/thaumic-cast/pull/306) [`5b993d4`](https://github.com/brew-lab/thaumic-cast/commit/5b993d4f9633a3519cb7ae1d5c4daaf92543e951) Thanks [@skezo](https://github.com/skezo)! - When stopping a cast reports an error, the popup now says so. Before, the button went back to normal with no message.

- [#310](https://github.com/brew-lab/thaumic-cast/pull/310) [`6ad00ce`](https://github.com/brew-lab/thaumic-cast/commit/6ad00cefa8ce0fce0f49c49d92bbb22fddf3dd79) Thanks [@skezo](https://github.com/skezo)! - If the audio engine doesn't stop when you press Stop, the cast now stays in the popup and says so, so you can try again.
  Before, the cast disappeared as if it had stopped, and the speakers could keep playing with nothing left to stop them.

- [#430](https://github.com/brew-lab/thaumic-cast/pull/430) [`5c8dc27`](https://github.com/brew-lab/thaumic-cast/commit/5c8dc27fb6d72e2da796320d4586c4ba6ed862a4) Thanks [@skezo](https://github.com/skezo)! - A message at the bottom such as "Kitchen left this cast" now shows Undo as an outlined button in the message's own colour, as the buttons in other messages are. When the words are too long to share a line with it, Undo moves to the next line, under the start of the words, instead of squeezing the words into a narrow column. The info icon and the X stay on the first line, and every message at the bottom is a little taller, so the button has room.

- [#324](https://github.com/brew-lab/thaumic-cast/pull/324) [`09a27d3`](https://github.com/brew-lab/thaumic-cast/commit/09a27d3866dba6b8b8b6769bd624a0786abdeab9) Thanks [@skezo](https://github.com/skezo)! - A tab with no title is now shown by its site's name, or as "Untitled page" when that isn't known either, instead of "Unknown Tab". The words now come from the locale file, and `getDisplayTitle` takes them as its second argument.

- [#327](https://github.com/brew-lab/thaumic-cast/pull/327) [`e59c548`](https://github.com/brew-lab/thaumic-cast/commit/e59c548186756c69caf0e370d9bdecb0dc7be6ed) Thanks [@skezo](https://github.com/skezo)! - When video sync can't follow a cast because it isn't PCM, the message now says so and names both ways to get one: the Luxurious preset, or Bespoke with PCM. Before, it pointed only at Bespoke, although Luxurious is already PCM.

- [#377](https://github.com/brew-lab/thaumic-cast/pull/377) [`6e38229`](https://github.com/brew-lab/thaumic-cast/commit/6e3822914b43219cbcc4617c33cdca689e61c171) Thanks [@skezo](https://github.com/skezo)! - fix(core): a cast plays on after the Wi-Fi drops for a moment

  When the phone or computer casting lost its Wi-Fi for a few seconds, the room leading the cast ran out of audio and stopped, and the cast ended, or its other rooms went silent with it. Now that room is started again once the Wi-Fi is back, and the cast carries on in every room. If the Wi-Fi stays off for two minutes, or the room will not start again, the cast ends and says that the network was lost, rather than that the room stopped playing.

- Updated dependencies [[`09a27d3`](https://github.com/brew-lab/thaumic-cast/commit/09a27d3866dba6b8b8b6769bd624a0786abdeab9), [`6e38229`](https://github.com/brew-lab/thaumic-cast/commit/6e3822914b43219cbcc4617c33cdca689e61c171)]:
  - @thaumic-cast/protocol@0.6.2
  - @thaumic-cast/ui@4.0.2

## 0.13.2

### Patch Changes

- [#280](https://github.com/brew-lab/thaumic-cast/pull/280) [`9d33db5`](https://github.com/brew-lab/thaumic-cast/commit/9d33db56f1ec42072583fce9cf14a83d6f5ac224) Thanks [@skezo](https://github.com/skezo)! - Artwork with transparent areas no longer shows the default music glyph through it. The glyph holds the space while the
  image loads, then fades out as the image fades in; if the image fails, it stays.

- [#276](https://github.com/brew-lab/thaumic-cast/pull/276) [`aa843e6`](https://github.com/brew-lab/thaumic-cast/commit/aa843e697cd533dbdbdef7604e8b41256e90a9d2) Thanks [@skezo](https://github.com/skezo)! - Browser-wide capture's help now says it needs Windows 11 or later, where it said Windows 10 21H2. The capture needs Windows build 20348, which no Windows 10 release reaches.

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

### Patch Changes

- [#273](https://github.com/brew-lab/thaumic-cast/pull/273) [`73ce18a`](https://github.com/brew-lab/thaumic-cast/commit/73ce18a4ce9a64b3fd60e51bb8f1d9489408e945) Thanks [@skezo](https://github.com/skezo)! - The extension is now called "Thaumic Cast: Play Any Tab on Sonos" in the Chrome Web Store, on the extensions page and in the install prompt, so its name says what it does. The toolbar button and menus keep the short "Thaumic Cast".

## 0.13.0

### Minor Changes

- [#265](https://github.com/brew-lab/thaumic-cast/pull/265) [`90ac4ef`](https://github.com/brew-lab/thaumic-cast/commit/90ac4ef89f78dcdd9c4a25139db9779606d7bbc5) Thanks [@skezo](https://github.com/skezo)! - feat(extension): offer the companion's download wherever nothing answers

  With no desktop app or server set up, nothing in the extension said where to get one once the
  onboarding was skipped. Settings › About now offers "Download the companion" under "Nothing
  connected", and the popup's "No desktop app or server answered" banner offers it beside Try again.
  Both open the releases page in a new tab and are gone once a companion connects. The onboarding's
  button says "Download the companion" too, since the releases page has the server as well as the
  desktop app.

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

- [#242](https://github.com/brew-lab/thaumic-cast/pull/242) [`8b5579f`](https://github.com/brew-lab/thaumic-cast/commit/8b5579f77bde5164366a21eb6ee31eecee0b00f5) Thanks [@skezo](https://github.com/skezo)! - feat(extension): tidy the settings page

  Every setting on the settings page now lines up: in each section the switches and lists end on one
  edge, including Theme, and a thin line divides one setting from the next. The four Quality choices
  read two by two, from Economical to Luxurious, "Finer points" comes before "Saved sets", and "Start
  no louder than" comes first in it. Saved sets says where sets are kept and how to make one.

  When the settings cannot be saved or loaded, the page now says so at the top instead of failing
  silently. While the settings load, the page says so with the moving dots. The "removed" message with
  Undo keeps clear of whatever has focus.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(extension): rebuild the popup from the design system's components

  The popup is one page that scrolls, with the Cast button stuck to its foot, and nothing in it scrolls on its own.
  At the top, the mark lights while anything casts and a line says who the popup is talking to; "Asking the
  companion again…" replaces the old reconnecting notice. Each running cast is a tile: this tab's is open, with the
  artwork's colour behind what is playing, the playback controls, "Go to tab" and a Stop button with a square and
  the word "Stop"; any other cast folds to one line and opens when pressed. Stop has no Undo, says the cast has
  stopped, and moves the focus to the next Stop or to this tab's card.

  You now choose rooms rather than speakers. This tab's card lists sets first (Last cast, any you saved, and
  Everywhere from three rooms), then every room, with a home theatre or a stereo pair shown once. From eight rooms
  they fold, with a search that never unticks a room. The popup opens with your last cast's rooms chosen, or the
  first room nobody else is casting to, and two or more rooms can be saved as a set on this device. Each chosen room
  shows the level it will start at, at most your "Start no louder than" limit, and opens a slider to change it for
  this cast; nothing touches a speaker before Cast. The button counts rooms ("Cast to 3 rooms"), and the line under it
  says which other rooms will play because they are grouped in Sonos with one you chose, and what a cast will
  interrupt. A room in a bigger Sonos group shows "…" for its level until Cast.

  A cast with several rooms has one volume for all of them, then a fold listing each room's level, Remove (with Undo)
  and "Add a room", which plays the cast in the rooms you pick and shows "Joining…" until they answer. Every problem
  sits where it happened: a lost connection or an old companion in one banner at the top, a failed Cast in a line
  above the button, a room that would not stop or did not join on its own row, a speaker that cut out or may cut out
  on its cast, and a room that left a cast as a note in that cast. A cast that ends by itself while the popup is open
  says so in a toast that stays until you act, and anything that happened while the popup was shut shows once, in one
  "While you were away" line. An older companion now only warns, and Cast stays available.

  Keyboard focus never drops to the page: closing a notice or the toast, Undo, and Cancel or Add in the add mode move
  it to the next control or back to "Add a room". Undo puts each room back at its own level, never its Sonos group's,
  and waits for the removal to land first. A cast played as one Sonos group lists each room once, and its volume also
  moves a room added later. Rooms added in quick succession, Undo and "Try again" no longer take each other's answers,
  so a room that plays is never reported as not joined. Closing "No reply from the speakers" also clears the toolbar
  badge, a room that joined another Sonos group no longer shows its old group's level, and an event seen while the
  popup is open stays out of "While you were away" after the background restarts.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(extension): cast chosen rooms as one Sonos group

  With a desktop app or server that can regroup, a cast now plays exactly the rooms you chose, as one Sonos group,
  and nothing else. A chosen room in a Sonos group with rooms you did not choose leaves that group until you stop,
  and the companion puts it back afterwards. The line under the Cast button says so once: "Kitchen leaves its Sonos
  group until you stop." When a chosen room leads a group that is playing, the rooms it leaves behind carry on with
  their music from the top, and the line says that too: "Music in Patio starts again from the top." The line then
  leaves out "Whatever the speaker is playing will stop.", which beside it would read as if Patio stopped. A cast's
  volume
  moves every room in its group together, and Undo after Remove puts a room back at its own level. A room that did not
  start shows "did not join" on its row, with Try again. Resuming from the tab names the cast's rooms again, so a room
  someone moved elsewhere is left where it is. A room of the cast is named by its room in notes and in the toolbar
  badge's tooltip.

  An older companion cannot regroup, so a cast to it still goes to the chosen rooms' whole Sonos groups, and the line
  still says which other rooms play too. The extension learns which it is talking to from the companion's `/health`,
  read again before every cast.

- [#263](https://github.com/brew-lab/thaumic-cast/pull/263) [`32a78a6`](https://github.com/brew-lab/thaumic-cast/commit/32a78a60219db6d07f99bbfa4eb4138babc895df) Thanks [@skezo](https://github.com/skezo)! - feat: reset all settings to their defaults

  The extension's options page and the desktop app's Settings end with a Reset section: "Reset all settings" asks
  first, then puts every setting back to its default. The connection stays as it is, so a reset never disconnects: the
  extension keeps the companion's address and how it is found, and the desktop keeps the server's address and ports
  and the speakers added by IP address. Saved sets, one-time notices and onboarding are not settings and are left
  alone. Each setting is saved as it is when changed by hand, so the theme changes at once, the desktop's launch at
  login is turned off through the system, and the speaker and audio settings apply from the next connection or cast.
  Reset is disabled while every setting is already at its default.

- [#257](https://github.com/brew-lab/thaumic-cast/pull/257) [`f718288`](https://github.com/brew-lab/thaumic-cast/commit/f7182880ca9a6891c3d418e12421ff7df8d5513e) Thanks [@skezo](https://github.com/skezo)! - feat(extension): light the toolbar icon while casting, in Chrome's light or dark colours

  While a cast from this browser is running, the centre of the extension's toolbar icon fills in,
  so you can see at a glance that sound is going to your speakers without opening the popup. When
  Chrome is dark the icon takes a lighter purple that stands out on the dark toolbar. In light mode
  it keeps the purple it has always had, which also stays visible on dark themes from the Chrome
  Web Store.

### Patch Changes

- [#190](https://github.com/brew-lab/thaumic-cast/pull/190) [`1934229`](https://github.com/brew-lab/thaumic-cast/commit/1934229e472080dffc758b35da25b176096822fe) Thanks [@skezo](https://github.com/skezo)! - fix(extension): label AAC streams as AAC-LC, not AAC Main

  Every AAC frame the extension sends carries a small header that tells the speaker what kind of AAC follows. That
  header named the wrong kind: AAC-LC audio was labelled AAC Main, and the HE-AAC options were labelled AAC-LTP. All AAC
  options are now labelled AAC-LC at the stream's own sample rate and channels, because that is what the browser encodes
  for every one of them: measured on Chrome and Edge on Windows, the HE-AAC and HE-AAC v2 options produce exactly the
  same audio as AAC-LC at the same bitrate. How the speakers treated the old labels has not been measured.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(extension): add rooms to a running cast

  A room can now be added to a cast that is already playing. The added room starts at its start level and plays the cast's stream on its own, as a cast to several rooms does with "Play speakers as one group" off; joining it to the cast's Sonos group waits for the regrouping work. A room grouped in Sonos with a room already in the cast is added at once. Each room says whether it joined, so the popup can show "Joining…" and then say which rooms did not.

- [#206](https://github.com/brew-lab/thaumic-cast/pull/206) [`820501c`](https://github.com/brew-lab/thaumic-cast/commit/820501c0a0fe5f4ff2e06c066d9d3866652e2b4a) Thanks [@skezo](https://github.com/skezo)! - fix(extension): show each audio setting only where it does something

  The Audio settings now show a control only for casts it affects. With browser-wide capture on, casts go out
  as PCM whatever Quality is chosen, and the page now says so; the choice is kept for when browser-wide capture is off.
  Smoothing is shown for every PCM cast, which includes any cast under browser-wide capture: it was hidden there with a
  compressed Quality while still being applied, and the popup's link to it led nowhere. Frame size is hidden under
  browser-wide capture, where it is fixed at 10 ms; the stored value is kept. Bit depth appears only for FLAC, the one
  codec with more than one. When the browser will not encode the exact codec, bitrate, sample rate and channels a
  Quality or a Bespoke choice asks for, the page says so there, instead of the cast failing to start. No stored setting
  or default has changed, and a tab cast sends what it sent before.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(extension): log what happened while the popup was shut

  The extension now remembers what happened to your casts while the popup was shut: a cast that ended on its own, a room that left a cast, the connection to the companion lost and found again while casts were running, and a room that would not stop or did not join after you closed the popup. It keeps the last 10, none older than a day, and forgets them when the browser quits. The popup holds a connection to the background while it is open, so anything it showed you live is never repeated. The popup will show them in one "While you were away" line.

- [#261](https://github.com/brew-lab/thaumic-cast/pull/261) [`09dff22`](https://github.com/brew-lab/thaumic-cast/commit/09dff22277f90f8bccef3bb4fb42a23807248bb8) Thanks [@skezo](https://github.com/skezo)! - fix(ui): fade a cast's coloured band to the new track's colour

  When the track changed, the coloured band behind an open cast in the popup jumped to the new
  artwork's colour at once. The band, its edge and the words and buttons on it now fade to the new
  colour together, in about a quarter of a second, and a track with no artwork fades the band out
  rather than dropping it. Opening and closing a cast stays instant, and with reduced motion
  switched on the colour changes at once.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`facaa7e`](https://github.com/brew-lab/thaumic-cast/commit/facaa7ee2f296c3183ba51439e18aeb09b228c44) Thanks [@skezo](https://github.com/skezo)! - fix(extension): capture the browser that is casting, not the one that started first

  Browser-wide capture attaches to one browser's process tree, and the extension never said which browser it was, so
  the companion captured whichever supported browser had the lowest process id. On a machine where another browser sat
  in the background that was the wrong one, and the result was a perfectly timed stream of silence. The extension now
  names its own browser, using the client-hint brands where the user agent string would disguise it, and the companion
  falls back to auto-detection with a warning if that browser is not found, logging every candidate when it has to guess.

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

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(protocol): say whether a running cast captures a tab or the whole browser

  Each running cast the background reports to the popup now says what it captures, one tab or the whole browser,
  so the popup can name a browser-wide cast "Whole browser" with the monitor disc instead of the title of the tab
  that happened to start it. A cast reported by an older background is taken to capture one tab, as before.

- [#233](https://github.com/brew-lab/thaumic-cast/pull/233) [`6bb6bd8`](https://github.com/brew-lab/thaumic-cast/commit/6bb6bd8c4d2f57701edf82c7a37eca6ed8b5d9dd) Thanks [@skezo](https://github.com/skezo)! - feat(core): start every cast at a safe volume

  A cast used to start at whatever level the room was left at, so after a party it could start at 80 or more. Now a cast starts no louder than 30. A room that is louder is turned down to 30 just before the cast plays; a quieter room is left where it is, so Thaumic Cast never turns a room up to start. In a Sonos group each room is set on its own, so a quiet room stays quiet. If a room's level cannot be read, it starts at 30. The limit is in Settings, under "Start no louder than", where it can be changed or turned off.

  Before you cast, the volume slider for each speaker no longer changes the speaker straight away, so you can no longer turn up someone else's music by accident. It now sets the level the cast will start at, and shows the room's level now beside it, for example "Now 72; starts at 30". A level you set here is used for this cast only, and can be above the limit.

  A speaker shows "…" until it has reported its level, instead of a made-up 50. A speaker with a fixed line-level output, such as a Port, shows "Fixed" instead of a slider, and its volume is never changed.

  The start level is set by the desktop app or server, so both behave the same. An older desktop app or server ignores it and starts casts at the room's level, as before.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(extension): cast to rooms

  The popup now asks for a cast by room, and the background works out which speakers to send it to from its own view of the Sonos groups. Until rooms can be taken out of a Sonos group for a cast, a room casts to its whole group, as a group did before, so a room grouped with it plays too; the popup will say so in one line ("Patio plays too, as it is grouped with Kitchen."). Each cast remembers the rooms it was started for, and once a cast starts its rooms become your Last cast.

- [#193](https://github.com/brew-lab/thaumic-cast/pull/193) [`644a955`](https://github.com/brew-lab/thaumic-cast/commit/644a955100483f155176286cf74fa0bb2627a400) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop reporting a compressed cast's speaker as still locking

  A speaker's buffer can only be measured on a PCM stream. For AAC and FLAC the companion nevertheless reported the speaker
  as "locking" (still measuring) for the whole cast, as if a reading were on its way. It now reports "unmeasured" for those
  streams, in its log and to the extension and desktop app, and still says when such a speaker is paused, not answering or
  playing something else. PCM casts are reported exactly as before.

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

- [#198](https://github.com/brew-lab/thaumic-cast/pull/198) [`eae2ba8`](https://github.com/brew-lab/thaumic-cast/commit/eae2ba81c0347572af5f20842f8b3929ea39e233) Thanks [@skezo](https://github.com/skezo)! - feat(extension): rewrite the popup, its errors and the first-run tour

  The extension's popup, error messages and first-run tour have been rewritten. The button that ends a cast says "Stop",
  the heading over running casts says "Casting now", and an error now says what happened and what to do about it, such
  as "Nothing answered. Thaumic Cast needs the desktop app or a server running to reach the speakers; start one, then
  try again." When a cast stops by itself the reason names the speaker where one was involved. The settings page is unchanged.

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

- [#212](https://github.com/brew-lab/thaumic-cast/pull/212) [`dd1bf05`](https://github.com/brew-lab/thaumic-cast/commit/dd1bf057cdffa6806ee3bad2fc55a4e5c3843564) Thanks [@skezo](https://github.com/skezo)! - refactor(extension,protocol): stop sending fields the companion never reads, and remove reconfigure()

  Internal tidying; nothing a listener can see or hear changes. When a cast starts, the extension no longer sends the
  companion its frame duration and latency mode. The companion reads neither: it works the frame duration out from the
  frame size, and the latency mode only steers the extension's own encoder. Both settings are stored and used in the
  extension as before. An encoder method that nothing called is gone. New tests hold the extension and the companion to
  the same smoothing, frame duration and speaker head start limits, and to the same handshake.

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

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(extension): rename and remove saved sets in Settings, and tidy the popup

  Settings has a "Saved sets" section: each set you saved in the popup, with its room count, Rename
  and Remove. Remove takes the set out at once, and Undo puts it back where it was. With no sets, the
  section says where they come from.

  The setup screens use the popup's own spacing and no longer change the popup's height from one step
  to the next. A room row in the popup takes the angled shape when pressed or focused, like every other
  control. A cast with every room in it no longer offers "Add a room", and the cast of the tab you are
  on no longer offers "Go to tab". The open cast's artwork colour reaches the card's edges, and no
  empty line sits under the Cast button.

  A long set name wraps in its row instead of widening the popup, and Escape cancels a rename. The
  Cast button no longer moves when a line appears under it. A popup that takes a room from another
  cast no longer tells you that room left the other cast.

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

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - fix(extension): match playback results to the call that asked

  Each request to start playback on a cast's stream now carries its own id (the stream's id and a count), and a
  reply that echoes another id is ignored. Before, a reply that arrived after its request had timed out could be taken
  for the answer to a Try again on the same room. An older companion echoes no id, and its replies are still matched
  by the speakers they name.

- [#260](https://github.com/brew-lab/thaumic-cast/pull/260) [`ffcf444`](https://github.com/brew-lab/thaumic-cast/commit/ffcf44433dc40cfb739c833dfa663567d200ec76) Thanks [@skezo](https://github.com/skezo)! - feat(extension): check for updates from Settings › About

  Settings › About now has Check for updates, as the desktop app does. Installed from a store, the extension asks the store at once rather than waiting for the browser's next round, and says what it found: the latest version, a version that is ready, or that it checked a moment ago. A version that is ready comes with Restart the extension, which applies it, and which waits while anything is casting, since a restart would stop the casts. Loaded by hand from the release zip, the extension never updates itself, so the button opens the releases page instead.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`921110c`](https://github.com/brew-lab/thaumic-cast/commit/921110c2c05b2d2af9689de4d10279848e4d538d) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep audio frames in order when the connection is congested

  In quality mode a newly encoded frame was sent as soon as the socket drained, even while older frames were still
  queued, so the server could receive audio out of order. Queued frames are now always drained first, including for the
  underflow ramp and the final flush at the end of a cast. Realtime mode is unchanged.

- [#266](https://github.com/brew-lab/thaumic-cast/pull/266) [`6c014af`](https://github.com/brew-lab/thaumic-cast/commit/6c014af38a776bd1241e5835d7033b7b2b22bea4) Thanks [@skezo](https://github.com/skezo)! - feat(extension): say in Settings when a change waits for the next cast

  A cast keeps the audio settings it started with, so changing one while it plays changes nothing until the next cast. Settings › Audio now says so while it matters: "The cast playing now keeps its settings. Changes apply from the next cast." It shows only while a cast from this browser is running and a setting that reaches its stream differs from what the cast started with (the quality, codec, bitrate, channels, sample rate, bit depth, smoothing, frame size, what happens when the connection falls behind, or browser-wide capture). It goes away when the settings match the cast again or the casts end, and it is still right in a Settings page opened mid-cast. Theme, language and the other settings that apply at once never bring it.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`921110c`](https://github.com/brew-lab/thaumic-cast/commit/921110c2c05b2d2af9689de4d10279848e4d538d) Thanks [@skezo](https://github.com/skezo)! - fix(extension): send each speaker command once and clean up slow cast starts

  Volume and mute changes from the popup reached both the background worker and the audio document, so each command was
  sent to the server twice. Messages intended for the audio document now carry a marker and anything else is ignored.
  A cast start that took longer than the background timeout also left the tab captured and the speakers playing with no
  session to stop; long operations now get a longer timeout and the failure path stops the session.

- [#250](https://github.com/brew-lab/thaumic-cast/pull/250) [`7a3b2cd`](https://github.com/brew-lab/thaumic-cast/commit/7a3b2cd85d9088eb5d183254b16f36f320b6c74f) Thanks [@skezo](https://github.com/skezo)! - fix(extension): stop the errors chrome://extensions showed on YouTube Music

  On YouTube Music the extension could not read what was playing or control it. The content scripts
  were loaded from the page as modules, and YouTube Music's Connection-Allowlist blocks those loads
  ("Unsafe attempt to load URL ..."). They are now plain scripts the browser injects itself, so no
  page can block them, and they run before the page's own scripts, so none of its media session
  calls are missed.

  A tab left open while the extension reloads or updates no longer reports "Extension context
  invalidated": its old content script now stops quietly. The companion quitting, restarting or
  going to sleep is no longer logged as a warning, since the extension reconnects by itself. It
  warns only if it gives up.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(extension): join added rooms to the cast's group

  A room added to a cast played as one Sonos group now joins that group, with a companion that can regroup: it
  leaves any Sonos group it was in, starts at its start level, and plays with the rest of the cast. It shows
  "Joining…" until it answers, and "did not join" with Try again if it did not. Removing it puts it back where it was,
  and Undo adds it again. While rooms are being added, the line under Add says which rooms leave their Sonos groups and
  whose music starts again from the top, as the Cast line does. With an older companion an added room still plays on
  its own, as before.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - fix(extension): stop a room removed from a cast reading as in use

  A room that stopped as it left a cast, removed or taken by another cast, could keep showing "In use" with nothing
  playing on it. Its stop arrived a moment before the companion said it had left the cast, and the extension threw the
  stop away with the room, so the room still read as playing. The stop is now kept.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - refactor(extension): retire "Play speakers as one group"

  The setting is gone from Settings. A cast to several rooms is always one Sonos group with a companion that can
  regroup, so there is nothing to choose; with an older companion each room plays the stream on its own. A stored
  choice is ignored and dropped the next time settings are saved.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - fix(extension): label a saved set by its room count

  A saved set in the popup now shows how many of its rooms are here ("2 rooms") at the end of its row, as Last cast
  and Everywhere do, in place of the word "Saved".

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`921110c`](https://github.com/brew-lab/thaumic-cast/commit/921110c2c05b2d2af9689de4d10279848e4d538d) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep valid settings when one stored value fails validation

  Settings were validated as a whole, so a single value left over from an older build made the loader return defaults
  and the next save persist them, discarding the server address, theme and audio mode. Each field is now validated on
  its own and only invalid ones fall back, with the discarded names logged.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`a079ad9`](https://github.com/brew-lab/thaumic-cast/commit/a079ad9f678a2ad25553e0d0b6c3c90e427989da) Thanks [@skezo](https://github.com/skezo)! - feat(extension): recast PCM audio options around smoothing

  The network buffer is now called smoothing, which is what it does: the Thaumic Cast desktop app or server holds that
  much audio back to even out how it arrives from this browser. It does nothing for a speaker's own Wi-Fi, which the
  speaker head start covers, and a companion on the same machine gains nothing from more of it; the notice about audio
  arriving late says when more would help. Smoothing (100, 200, 300 or 500 ms) and frame size are now standalone PCM
  settings under Audio > Advanced, shown in every mode rather than only in Bespoke, and the quality mode no longer
  changes them. Existing settings move over once: a Bespoke value is kept, snapped to the nearest step (1000 ms becomes
  500 ms); the Luxurious and Sensible presets, which ran with 500 ms, move to 300 ms; and Economical keeps 200 ms. When
  the value changes, the options page says so once. For PCM, the sample rate select is gone, since PCM always goes out
  at the rate the browser captures, and the summary reads "Matches the audio device". It also shows the speaker head
  start the desktop app or server sends and the delay smoothing and head start add together. The protocol gains the
  smoothing default and steps, and the streaming policy no longer carries a jitter buffer. The onboarding note on
  expectations now says audio reaches the speakers about a second after the browser plays it.

- [#241](https://github.com/brew-lab/thaumic-cast/pull/241) [`d859dd1`](https://github.com/brew-lab/thaumic-cast/commit/d859dd162638a89695000a88d444021b2fe26732) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show an update as a mark on Settings

  When a newer desktop app or server is out, the popup no longer adds a row under the Cast button, which on a long
  popup sat below the fold. Instead the Settings button at the top carries a small dot and is named "Settings, update
  available", with that name shown when you point at it or focus it. Pressing it opens Settings at About, where the
  update's link is. Nothing in the popup moves when the mark appears. The popup's frame has no end row any more.

- [#252](https://github.com/brew-lab/thaumic-cast/pull/252) [`c822230`](https://github.com/brew-lab/thaumic-cast/commit/c822230b0409978a1a8bda95053232d3ae99fbb6) Thanks [@skezo](https://github.com/skezo)! - fix(extension): give a one-room cast's volume the full width

  In an open cast to one room, the room's volume slider stopped short of the card's end, leaving an
  empty space where a Remove button would go to line up with other rooms. With one room there is
  nothing to line up with, so its slider now runs the full width; casts of two or more rooms are
  unchanged.

- [#249](https://github.com/brew-lab/thaumic-cast/pull/249) [`0b71266`](https://github.com/brew-lab/thaumic-cast/commit/0b71266dfdeefaab24fafc73b06ad502b269613e) Thanks [@skezo](https://github.com/skezo)! - fix(extension): give the open cast's master volume the full width

  In an open cast of two or more rooms, the volume line for the whole cast stopped short to line up
  with the rooms' sliders under it. It now runs the full width of the card again; the rooms' lines are
  unchanged.

- [#269](https://github.com/brew-lab/thaumic-cast/pull/269) [`a796240`](https://github.com/brew-lab/thaumic-cast/commit/a79624078283be8789f72ca32b949d637e11e2fe) Thanks [@skezo](https://github.com/skezo)! - fix(extension): let the browser see what a page is playing again

  Chrome's media controls, the system's media overlay and the keyboard's media keys read a page's
  title, artwork and play state from the browser's media session. The extension's media reader
  kept those values for itself instead of passing them on, so the browser saw no title and no play
  state. Since the reader started running before each page's own scripts, that covered every page,
  YouTube Music included. The reader now passes every value on to the browser and still reads it
  for the popup.

- [#251](https://github.com/brew-lab/thaumic-cast/pull/251) [`83aa027`](https://github.com/brew-lab/thaumic-cast/commit/83aa0278e39da260ae14de4bce64fe87105ae42c) Thanks [@skezo](https://github.com/skezo)! - feat(extension): use the new mark for the extension's icons

  The extension's icon on the extensions page and in the Chrome Web Store is now the new mark in purple on a clear
  background, sized to Chrome's guidance. The toolbar button shows the same mark in the same purple, which reads
  on both Chrome's light and dark toolbars; that colour is the design system's `CHROME.toolbarIcon`.

- [#269](https://github.com/brew-lab/thaumic-cast/pull/269) [`9a0a82a`](https://github.com/brew-lab/thaumic-cast/commit/9a0a82ae814f7819ee86f3088272a60287b89ad4) Thanks [@skezo](https://github.com/skezo)! - fix(extension): skip one track per press when two copies of the extension are installed

  With two copies of the extension in one browser (a store install beside an unpacked build, or two
  unpacked builds), pressing Next or Previous in the popup moved two tracks. Each copy puts its own
  media reader in the page, and every reader answered every copy's command, so the page's handler
  ran twice. Since the readers started running on YouTube Music, it showed there first. Only the
  first reader in a page now answers; it serves every copy, and one press moves one track.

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

- [#204](https://github.com/brew-lab/thaumic-cast/pull/204) [`47be5af`](https://github.com/brew-lab/thaumic-cast/commit/47be5afce9f53ddc4a1b72a0adf66d0ced48b15d) Thanks [@skezo](https://github.com/skezo)! - fix(extension): a mono PCM cast carries both channels

  A mono PCM cast now carries both channels mixed together; it used to carry the left one only, so anything that was
  only in the right channel went missing. Stereo casts are unchanged.

  The log now records, once per PCM cast, the sample rate the capture delivers beside the rate the cast declared, and
  warns when the two differ.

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

- [#194](https://github.com/brew-lab/thaumic-cast/pull/194) [`d8efc83`](https://github.com/brew-lab/thaumic-cast/commit/d8efc833ce9a7dab677cea30d9e490fbe72c25f6) Thanks [@skezo](https://github.com/skezo)! - fix(extension): remove the HE-AAC options, which were AAC-LC under another name

  The HE-AAC and HE-AAC v2 choices are gone from the custom quality settings. The browser encodes plain AAC-LC whatever
  kind of AAC it is asked for (measured on Chrome and Edge on Windows, where all three choices gave exactly the same audio
  at the same bitrate), so they never sounded or behaved differently from AAC-LC.

  AAC-LC gains 96 and 160 kbps, so a low-bitrate option is still there. A bitrate the browser cannot encode on your
  machine is not listed (256 kbps on Windows). Choosing AAC-LC in the custom settings starts at 192 kbps, its usual
  bitrate, not at the lowest one.

  The Economical preset now says what it sends: AAC-LC at 96 kbps, where on Windows it used to say HE-AAC v2 at 96 kbps
  for the same audio. Where it used to pick 64 kbps it now uses 96 kbps.

  A custom setting saved with HE-AAC or HE-AAC v2 becomes AAC-LC at the nearest bitrate (64 kbps becomes 96 kbps), and
  the change is saved the first time the settings are read, without dropping the connection to the companion.

  The companion still accepts both HE-AAC names from an extension that has not been updated. Its only change is that the
  message for a codec it does not know no longer lists them.

- [#268](https://github.com/brew-lab/thaumic-cast/pull/268) [`3f59d0c`](https://github.com/brew-lab/thaumic-cast/commit/3f59d0ce82964f7ab2af03d1b5a214b41f16f86d) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show the onboarding again from Settings

  Settings › About has a new row, "Introduction", with a "Show again" button. It puts the popup's
  onboarding back to its first step and opens the popup. Where the browser cannot open the popup
  from Settings, the row says "Open Thaumic Cast from the toolbar to start." Finishing or skipping
  it works as the first time. Settings, the address and saved sets are left as they are.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(extension): keep sets of rooms on this device

  The rooms you last cast to ("Last cast") and the sets of rooms you save are kept by room, in this browser only, so they are never synced to another computer that may be on another network. Each room is kept with its name, so a set can still say which of its rooms is not answering. The speakers you had chosen before become your Last cast the first time the rooms load. When the popup opens, your Last cast is chosen, or else the first room nobody else is casting to; a choice is remembered only once you cast.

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

- [#208](https://github.com/brew-lab/thaumic-cast/pull/208) [`7107f8e`](https://github.com/brew-lab/thaumic-cast/commit/7107f8e50e39410087c411b6262ba8c846f062e4) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show the fall-behind setting for PCM and reset a stale hidden value once

  "Latency Mode" is now "When the connection falls behind", and its two choices say what they do: "Let delay grow (up to
  a limit)" and "Skip ahead (brief gaps)". The setting used to be shown only for AAC and FLAC, but a Bespoke PCM cast
  obeyed it too, so anyone who had picked the second choice for AAC and then moved to PCM was skipping audio with no
  control on the page to say so. It now appears under Advanced for Bespoke PCM. Because nobody could have chosen it for
  PCM before, a stored "Skip ahead" on Bespoke PCM is set back to "Let delay grow" once, when this version first loads
  the settings. After that the choice is yours and is kept. The presets and every other setting are unchanged.

- [#254](https://github.com/brew-lab/thaumic-cast/pull/254) [`cc4ec9c`](https://github.com/brew-lab/thaumic-cast/commit/cc4ec9c5f3a8516a17f90b9a69ce94feb706e5d7) Thanks [@skezo](https://github.com/skezo)! - fix(ui): keep a notice's top padding inside a settings section

  A notice inside a settings section, such as the warning on the extension's settings page when "Enter the
  address" is chosen with no address saved, lost its top padding, so its words and warning sign sat against the
  bar's top edge. It now has the same padding above as below, and its outline in high-contrast mode is whole
  again.

- [#262](https://github.com/brew-lab/thaumic-cast/pull/262) [`540f9a3`](https://github.com/brew-lab/thaumic-cast/commit/540f9a39756d199c5b9f41194babe50ba75d69d0) Thanks [@skezo](https://github.com/skezo)! - feat(extension): let smoothing be off

  Smoothing now has an Off step below 100 ms, for anyone who wants the least delay. With it off the companion holds no
  audio back: each piece plays as soon as it arrives, and a late one is a moment of silence instead. Nothing behind a late
  piece is thrown away, so the delay then grows by that silence and settles at what the connection needs. The added delay
  in the Audio readout is then the speaker head start alone. If audio arrives late twice in a minute, the popup suggests
  the smoothing that would have covered it, as before. The default stays 200 ms, and a stored setting is never turned off
  by the settings migration. The companion's queue keeps room for at least 300 ms of audio whatever the smoothing, so
  with smoothing off a speaker's Wi-Fi stall still replays the audio it held up rather than silence; every smoothing from
  100 ms up behaves as before.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`c219d46`](https://github.com/brew-lab/thaumic-cast/commit/c219d4693303063d6934d3cec8d28d20b980b97e) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show speaker notices instead of buffer advice

  The popup warned when the path to a speaker was unstable and told the user to raise the network buffer, which cannot
  help: that buffer only evens out how audio reaches the desktop app or server, not how it reaches the speaker. The
  link-quality warning is gone. The popup now shows the notice the companion decided on for each speaker it is casting
  to, worded for where the fix lives: a Wi-Fi stall that outlasted the speaker head start (or nearly did) says how much
  audio it held back and which head start would have covered it, then where to change it: the desktop app's Settings >
  Speakers, `pcm_connect_burst_ms` in the server's config, or the environment variable that fixes it; a stall no head
  start covers suggests moving the speaker or using Ethernet; a speaker running low or being drained by its clock says
  so, with restart advice only when a restart would refill it. A dismissed notice stays dismissed while the companion
  repeats it and returns only as a new episode or an escalation, and dismissed head-start advice for a speaker is
  remembered for 24 hours, so the next cast does not repeat it unless the advice goes higher. Separately, when audio
  from the browser reached the companion late often enough to give every speaker a gap, the popup says so and suggests
  the smoothing step that would cover it, with a shortcut to the audio settings, unless the capture-health warning
  already explains it. The extension keeps the companion's speaker head start and speaker monitor settings current for
  this wording. The protocol drops the retired link-quality event and the time to empty, and the shared Alert takes a
  translated label for its dismiss button.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(core): key hand-set start levels by room

  A start level set by hand before Cast now belongs to one room, named by its player UUID, rather than to every room the cast's speaker plays in. In a Sonos group, the room you set starts at your level and its grouped partners start no louder than the limit, so setting the Kitchen to 45 no longer sets the Patio beside it to 45 too. `START_PLAYBACK`'s `startVolume` carries `rooms` in place of `speakers`; neither was in a release.

- [#252](https://github.com/brew-lab/thaumic-cast/pull/252) [`730d80a`](https://github.com/brew-lab/thaumic-cast/commit/730d80a0d2d4a231173aeecfcc4ea2ab507dbe9d) Thanks [@skezo](https://github.com/skezo)! - fix(extension): keep Stop beside the title when the artwork is red

  When a cast's artwork was red, opening its tile moved Stop off the coloured band onto a line of
  its own, so it no longer sat where it does on every other cast. Stop now stays beside the title on
  every band; on a red one it takes the band's own button colour so it still stands out.

- [#272](https://github.com/brew-lab/thaumic-cast/pull/272) [`74b1943`](https://github.com/brew-lab/thaumic-cast/commit/74b194350588055e561a61f5deb2e8da443734e6) Thanks [@skezo](https://github.com/skezo)! - The store summary now reads "Your browser, on your Sonos, over your own network. No account, no ads, no trackers. Needs the free Thaumic Cast app or server.", and the privacy page says the popup loads the artwork the page already shows to colour its cast card.

- [#249](https://github.com/brew-lab/thaumic-cast/pull/249) [`cc96925`](https://github.com/brew-lab/thaumic-cast/commit/cc969258603e95786d2596ae51d03eff6eaedef6) Thanks [@skezo](https://github.com/skezo)! - fix(extension): show no live dot on a tab that is not casting

  The card for the current tab showed the pink live dot whenever the tab played sound, though nothing
  was going out to the speakers. The dot now shows only on a running cast, as it should.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`602c9ee`](https://github.com/brew-lab/thaumic-cast/commit/602c9ee2ff71b41f4added085bda4a48c1d1154c) Thanks [@skezo](https://github.com/skezo)! - feat(protocol): say when another client takes a speaker, and show speakers in use

  Taking a speaker from another client sent a stop with no reason, so the other person saw a generic message. A distinct
  reason is now sent and shown. The extension also never read the session list the server provides, so availability came
  only from that browser's own casts and the automatic choice was always the first group alphabetically, meaning several
  machines defaulted to the same speaker and each showed it as free. Speakers in use by another client are now a
  separate state, skipped when choosing automatically and still selectable deliberately, and the concurrent stream count
  comes from the server rather than one browser's view.

- [#239](https://github.com/brew-lab/thaumic-cast/pull/239) [`2c6fcaf`](https://github.com/brew-lab/thaumic-cast/commit/2c6fcaf8b317333dbcc09261be9f2fd077b8a6ce) Thanks [@skezo](https://github.com/skezo)! - feat(extension): show a toolbar badge

  The toolbar button now shows "!" when something about your casts needs a look while the popup is shut: the connection lost while casting, no speaker reachable or no reply from the speakers during a cast, a speaker that cut out or may cut out soon, gaps or missing pieces in the sound, or a cast that ended by itself for a fault. It is amber for a warning and red for a problem, in colours that read on a light or a dark toolbar, and its tooltip, which is also its spoken name, says what it is, for example "Thaumic Cast: Gaps in the sound". It never shows a count, and never for something you chose, a speaker that only nearly cut out, an update, or a companion that is simply not running. It clears when the problem ends, when you dismiss its notice, or once the popup has shown you the event.

- [#257](https://github.com/brew-lab/thaumic-cast/pull/257) [`f54aca8`](https://github.com/brew-lab/thaumic-cast/commit/f54aca8c740fd03677bc9cbbe11efc89ac641a9a) Thanks [@skezo](https://github.com/skezo)! - fix(extension): notice when Chrome switches between light and dark

  When Chrome switched between light and dark while the popup was shut, the "!" on the toolbar
  button kept the old colours until the popup was next opened. The extension now notices the
  switch within a couple of seconds, and the toolbar button takes the right colours on its own.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`66f7a0a`](https://github.com/brew-lab/thaumic-cast/commit/66f7a0a91318092354709a5794c3b8b928487b40) Thanks [@skezo](https://github.com/skezo)! - fix(extension): ignore topology event types this build does not use

  The companion now sends a memberChanged topology event when a satellite drops off or a device reboots. The extension
  validated every topology event as a group discovery, so each new one failed validation and logged an error. Topology
  events of other types are now accepted and ignored at debug level, as network events already were.

- [#231](https://github.com/brew-lab/thaumic-cast/pull/231) [`6c13a0c`](https://github.com/brew-lab/thaumic-cast/commit/6c13a0c7889caea546f3b84458985c17c77f5390) Thanks [@skezo](https://github.com/skezo)! - feat(extension): add the audio-lead hook for video sync

  Video sync needs the page's sound to play early by as much as the speakers lag, so that picture and words arrive
  together. This adds the part that does it, inside the page's own player: a small script that moves the page's audio
  earlier in the player's buffer and shows the player its own timeline unchanged. The picture is never touched, and the
  script never seeks or pauses. If playback sticks, or a live broadcast is too near its edge for the sound to run
  ahead, it puts the sound back where it was. If the extension goes away (reloaded, turned off or updated), or stops
  asking for the early sound, the sound goes back within about twenty seconds.

  The script is only placed in pages while video sync is on in Settings, and turning it on now asks Chrome for access
  to every site, because the script has to run inside each site's player. Pages that were already open need a reload.
  Nothing drives the script yet: a later change sets the amount from the companion's measurement. Players that keep
  sound and picture in one stream, feed their sound in "sequence" mode, or run in a worker, cannot be adjusted and say
  so.

- [#232](https://github.com/brew-lab/thaumic-cast/pull/232) [`0a1e5cf`](https://github.com/brew-lab/thaumic-cast/commit/0a1e5cf39cfdf535d7030182a32b121660c3bbba) Thanks [@skezo](https://github.com/skezo)! - feat(extension): drive video sync from the companion's measurement of how late the speakers play

  Video sync now plays the page's sound early by as much as the speakers play late, so a film's lips and words arrive
  together. The amount is the companion's estimate of the delay for the cast's first speaker, plus the time the audio
  spends in the extension before it leaves, less 40 ms, because sound a touch late is far less noticeable than sound
  early. It moves in one step when the estimate moves by more than 40 ms (at most once every five seconds), and at once
  when the estimate starts afresh or the fine-tune changes. If the measurement is lost, the sound stays where it is.
  Stopping the cast puts the page's sound back first.

  The old video sync, which paused and nudged the page's video, is gone: the video it moved carried the very sound
  being cast, so it could never line up. The script it ran on every page is gone with it.

  Each cast's card shows where video sync stands (locking on, in step, cannot sync, nothing to watch, or turned off, with the reason), a
  fine-tune slider for the speaker being followed, kept per speaker, a Reload page button for pages opened before video
  sync was on, and Try again after the player turned the early sound off. Video sync needs a PCM cast from a tab and a
  companion new enough to send its estimate; otherwise the card says which is missing and nothing is moved. The
  speaker's own output delay is not measured yet, so the fine-tune starts at zero and may need setting once per speaker.

- [#186](https://github.com/brew-lab/thaumic-cast/pull/186) [`921110c`](https://github.com/brew-lab/thaumic-cast/commit/921110c2c05b2d2af9689de4d10279848e4d538d) Thanks [@skezo](https://github.com/skezo)! - fix(extension): apply the video sync offset and stop the loop fighting itself

  The offset slider was stored but never used in the delay calculation. The sync loop's own seeks and pauses also
  triggered the handlers that drop the lock, so it re-acquired repeatedly, and alignment could start again while a
  previous one was still waiting. Programmatic adjustments are now recognised and ignored, with a seek matched against
  where the video actually landed so a real seek by the viewer is still honoured, and alignment cannot overlap.

  Known limitation: on sites that override playback rate, where the extension falls back to brief pauses, an offset
  change that needs the video to move forward is not applied to a running lock and takes effect at the next re-sync.

- [#261](https://github.com/brew-lab/thaumic-cast/pull/261) [`633e696`](https://github.com/brew-lab/thaumic-cast/commit/633e6966d8a40a9c4cd1dd15be66c1478d53bfe9) Thanks [@skezo](https://github.com/skezo)! - fix(extension): say "your browser" instead of Chrome, and plainer help under the address

  The extension runs in Edge, Brave and other browsers built on Chrome, as well as Chrome, so no message
  names Chrome any more: each says "your browser". The help under the server address in Settings now reads "Select
  Connect to check the address. It is saved only when Thaumic Cast answers. If Thaumic Cast is on
  another computer, your browser asks for your permission first."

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

- [#108](https://github.com/brew-lab/thaumic-cast/pull/108) [`94a7134`](https://github.com/brew-lab/thaumic-cast/commit/94a71347f1d3b689568e65339919a932d1955970) Thanks [@skezo](https://github.com/skezo)! - Detect Chrome LoopbackStream frame drops and suggest WASAPI browser capture

  Adds an edge-triggered capture-health detector to `StreamSession` that watches `AudioData` timestamp gaps. On low-core Windows devices Chrome's LoopbackStream drops whole audio frames (~9 ms each), which is audible as stuttering; sustained detection surfaces a dismissible popup alert pointing the user at Advanced settings to enable Browser-wide capture, which bypasses LoopbackStream entirely. Degradation and recovery both flow through a new `CAPTURE_HEALTH_EVENT` → `CAPTURE_HEALTH_CHANGED` broadcast modelled on the existing network-health pipeline.

  Detection is currently limited to the tab-capture + PCM path (the only worker that emits `gapCount`). Parity for Opus/AAC/FLAC/Vorbis is tracked as follow-up work.

- [#71](https://github.com/brew-lab/thaumic-cast/pull/71) [`a01a1c4`](https://github.com/brew-lab/thaumic-cast/commit/a01a1c4bd61ff52bddb5d244ca8361fd0a127351) Thanks [@skezo](https://github.com/skezo)! - Add fixed volume detection for Sonos speakers with line-level output

  Sonos devices like CONNECT and Port have fixed line-level output where volume cannot be adjusted via API. This change detects and handles these speakers:
  - Parse `OutputFixed` from GENA GroupRenderingControl notifications
  - Propagate `fixed` state through the event system alongside volume updates
  - Disable volume controls in the UI for fixed-output speakers
  - Add `disabled` prop to `VolumeControl` and `SpeakerVolumeRow` components

  When a speaker has fixed volume, the volume slider and mute button are visually disabled and non-interactive.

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

- [#96](https://github.com/brew-lab/thaumic-cast/pull/96) [`a1d2ac2`](https://github.com/brew-lab/thaumic-cast/commit/a1d2ac261baadded34d964cecd7e4316222ec04b) Thanks [@skezo](https://github.com/skezo)! - Add MSTP audio pipeline for PCM streaming to eliminate crackling artifacts

  The previous PCM path routed captured audio through `AudioContext` + `AudioWorklet` + `SharedArrayBuffer`, which crosses a clock domain between the MediaStream and AudioContext clocks. When the two clocks drifted, the worklet would emit zero-filled audio blocks, producing audible crackling.

  This replaces the PCM path with a `MediaStreamTrackProcessor` (MSTP) pipeline that reads `AudioData` at the MediaStream's native rate — no clock crossing, no zero-fills. Compressed codecs continue to use the existing AudioContext path because their encoders run in the worklet.

  **New:**
  - `audio-relay.worker.ts`: purpose-built worker that consumes the transferred `ReadableStream<AudioData>`, extracts f32-planar channels, interleaves with TPDF dither, quantizes to Int16, and sends fixed-size frames over WebSocket.
  - `keepTabAudible` in MSTP mode uses a low-volume `<audio>` element instead of an AudioContext gain node to avoid reintroducing the clock crossing.

  **Supporting refactors:**
  - Extracted `worker-base.ts` from `audio-consumer.worker.ts` — shared WebSocket lifecycle, frame queue, backpressure handling, stats/metrics timeline, and common message handling are now reusable across consumer worker implementations.
  - Added `MetricSnapshot` + `WorkerMetricsDumpMessage` for post-session analysis.
  - Tightened encoder interface and worker frame-queue types to `Uint8Array<ArrayBuffer>` so encoded audio flows to `WebSocket.send()` without casts (required by TypeScript 5.7+).
  - Audio relay accumulator now owns its backing `ArrayBuffer` explicitly, matching the PCM encoder pattern and eliminating the last inline cast in the hot path.

- [#90](https://github.com/brew-lab/thaumic-cast/pull/90) [`facd9e8`](https://github.com/brew-lab/thaumic-cast/commit/facd9e8d5814807947193c2fd8e80b566223bb38) Thanks [@skezo](https://github.com/skezo)! - Add WASAPI process-specific loopback capture for browser-wide audio streaming on Windows

  Instead of capturing audio per-tab via the Chrome `tabCapture` API, this adds an alternative mode that captures all audio from the browser process at the OS level using Windows Audio Session API (WASAPI) process loopback. Requires Windows 10 build 20348+.

  **New packages:**
  - `thaumic-capture` crate: platform-gated WASAPI capture library with `WasapiSource`, browser PID discovery via `CreateToolhelp32Snapshot`, and COM/MMCSS-elevated capture thread
  - `wasapi-capture` CLI: diagnostic tool that captures N seconds of audio from a PID, outputs Float32 WAV + timing stats for validation

  **Core (`thaumic-core`):**
  - `capture` module with platform-agnostic `AudioSource`/`AudioSink`/`CaptureHandle` traits and `CaptureSourceFactory` factory pattern (avoids cyclic dependency with `thaumic-capture`)
  - `StreamSinkBridge` converts Float32 → PCM16 on the capture thread and pushes into existing `StreamRegistry` pipeline
  - `StreamCoordinator::start_capture_stream()` wires up the full capture → stream path
  - WebSocket handler adds `START_BROWSER_CAPTURE`, `STOP_BROWSER_CAPTURE`, and async `BROWSER_CAPTURE_ERROR` monitoring (process exit, device disconnect)

  **Desktop app:**
  - `WasapiCaptureFactory` bridges `thaumic-capture` into core's factory trait
  - `get_capture_capabilities` Tauri command exposes platform availability to frontend

  **Extension:**
  - New `captureMode` setting (`tab` | `browser`) with UI toggle in Advanced Settings
  - Mode exclusivity enforcement (tab and browser capture cannot coexist)
  - Browser capture flow: sends `START_BROWSER_CAPTURE` over WebSocket, server handles capture — no offscreen AudioWorklet needed
  - `StreamSession` refactored to handle both capture modes with appropriate teardown
  - `BROWSER_CAPTURE_ERROR` handling for graceful recovery on capture failures

  **Protocol:**
  - `BROWSER_CAPTURE_ERROR` message type with Zod schemas added to WebSocket protocol

### Patch Changes

- [#70](https://github.com/brew-lab/thaumic-cast/pull/70) [`48c068f`](https://github.com/brew-lab/thaumic-cast/commit/48c068f1fd3751fa6796997229692167913ba68a) Thanks [@skezo](https://github.com/skezo)! - Refactor connection status handling for better separation of concerns

  **Extension changes:**
  - Refactor `useConnectionStatus` hook to use reducer pattern for explicit state transitions
  - Remove i18n translation from hook; return error keys for component-level translation
  - Separate `WS_STATE_CHANGED` to only carry Sonos state (not connection metadata)
  - Add `CONNECTION_ATTEMPT_FAILED` message for explicit connection error handling
  - Replace `connected`/`checking` booleans with `phase` enum (`checking`, `reconnecting`, `connected`, `error`)
  - Add `canRetry` flag and `retry()` function to connection status
  - Add reconnecting state with user feedback when connection is temporarily lost
  - Fix race condition where WebSocket connects before `ENSURE_CONNECTION` response arrives

  **UI changes:**
  - Add inline action button support to Alert component (`action` and `onAction` props)

- [#97](https://github.com/brew-lab/thaumic-cast/pull/97) [`963170d`](https://github.com/brew-lab/thaumic-cast/commit/963170df0109686df84f47e998b63a1ffb7de6d8) Thanks [@skezo](https://github.com/skezo)! - Bump dev and production dependencies to current major versions: typescript 6, vite 8, i18next 26, react-i18next 17, lucide-preact 1, @changesets/changelog-github 0.6. Adds an `ImportMeta.env` ambient declaration in `@thaumic-cast/shared` so `logger.ts` continues to typecheck under TypeScript 6, and adds `typescript` as a direct devDependency of `@thaumic-cast/extension` so `tsc` resolves locally now that typescript-eslint pins TS 5 and prevents root hoisting.

- [#102](https://github.com/brew-lab/thaumic-cast/pull/102) [`6278e96`](https://github.com/brew-lab/thaumic-cast/commit/6278e96b51cefb87a87aeeed3279d72e8ccb1e9c) Thanks [@skezo](https://github.com/skezo)! - Eliminate scheduling bottleneck in the FLAC consumer worker drain loop

  Removes the 4ms `PROCESS_BUDGET_MS` time cap so the consumer drains every available ring-buffer sample per scheduling slot. On thermally-throttled devices where Chrome reschedules the worker with 100-280ms gaps, the old cap caused a compounding throughput deficit (~12% frame loss on 2-core targets). Adds a matching forward clamp on `nextFrameDueTime` so burst-processed audio time does not register as "ahead of schedule" and yield away the benefit.

  Only affects compressed codec paths that still run through `audio-consumer.worker` (FLAC). The PCM-via-MSTP path uses `audio-relay.worker` and is unaffected.

- [#100](https://github.com/brew-lab/thaumic-cast/pull/100) [`cc4c0a2`](https://github.com/brew-lab/thaumic-cast/commit/cc4c0a2561228940f78e6269a399be77ef660b49) Thanks [@skezo](https://github.com/skezo)! - Default `keepTabAudible` on and declare AUDIO_PLAYBACK intent for the offscreen document

  Flips the `keepTabAudible` setting default from `false` to `true` so Chrome treats the offscreen document as an active audio page, preventing AudioContext suspension and aggressive timer throttling on constrained devices. Also adds `chrome.offscreen.Reason.AUDIO_PLAYBACK` alongside `USER_MEDIA` so the offscreen document's lifecycle intent matches what it actually does.

  Users who had previously toggled this setting off manually will keep their preference (only the default changes).

- [#107](https://github.com/brew-lab/thaumic-cast/pull/107) [`b73b49e`](https://github.com/brew-lab/thaumic-cast/commit/b73b49ea5b15d115cb016f395074891c7f77cc95) Thanks [@skezo](https://github.com/skezo)! - Polish the companion version-mismatch surface introduced in the previous release, and unblock the path that was supposed to surface it for older companions.
  - Accept `INITIAL_STATE` payloads that omit `groupVolumeFixed`. That field was added after the initial protocol shipped; older companions don't send it, so the extension's `WS_CONNECTED` route rejected their messages at schema validation — `handleWsConnected` never ran, the popup stayed stuck at "Checking…", and the out-of-date warning (the very UI meant for this scenario) never had a chance to render. The `groupVolumeFixed` field now defaults to an empty map when missing, so older-companion payloads validate and the version-mismatch flow fires as designed.
  - Prevent the out-of-date warning Alert from briefly flashing on every initial connection. The popup was flipping `phase` to `'connected'` optimistically on `WS_STATE_CHANGED` before the async fetch that carries the companion metadata resolved, so `protocolVersion` was transiently `null` and the mismatch helper would light up the Alert for a single render. The connection-status hook now only transitions to `'connected'` via the metadata-bearing `CACHED_STATE_RECEIVED`, applying phase and metadata atomically. The companion-version hook additionally gates on `phase === 'connected'` so no flash window can open between discovery and WebSocket `INITIAL_STATE`.
  - Gate the Alert on the persisted dismissal record having loaded, closing a smaller race where a previously-dismissed warning briefly reappeared on popup open before `chrome.storage.local` resolved.
  - Rename the protocol line in the extension About card and the desktop Settings About card from `Protocol v{{version}}` to `Protocol · Version {{version}}`, matching the adjacent `Desktop App · Version {{version}}` / `Version {{version}}` format.

- [#104](https://github.com/brew-lab/thaumic-cast/pull/104) [`addbb4a`](https://github.com/brew-lab/thaumic-cast/commit/addbb4af190bec5298156449ddad561c61dd9c35) Thanks [@skezo](https://github.com/skezo)! - Bump `@preact/preset-vite` to 2.10.5 and `@crxjs/vite-plugin` to 2.4.0 to silence Vite 8 deprecation warnings — `vite:preact-jsx`, `crx:content-scripts`, and `crx:web-accessible-resources` no longer set the deprecated `esbuild` option. The `rollupOptions`/`rolldownOptions` conflict from `crx:content-scripts` remains and is tracked upstream as crxjs/chrome-extension-tools#1145.

- [#98](https://github.com/brew-lab/thaumic-cast/pull/98) [`c377372`](https://github.com/brew-lab/thaumic-cast/commit/c377372324dee2ad56d65e406de0b61fffa11692) Thanks [@skezo](https://github.com/skezo)! - Fix "Session init timed out" when casting with WASAPI browser capture and the PCM codec

  After the MSTP PCM pipeline landed, `startWorker()` selected the worker purely by codec: PCM → `audio-relay.worker.ts`, everything else → `audio-consumer.worker.ts`. But `audio-relay.worker.ts` only knows how to consume a transferred `ReadableStream<AudioData>` from `MediaStreamTrackProcessor` — it has no handler for `INIT_BROWSER_CAPTURE`. So when a user enabled WASAPI browser-wide capture with the PCM codec, the offscreen document spawned the MSTP worker, posted `INIT_BROWSER_CAPTURE`, and the message was silently dropped. The WebSocket never opened, the connection promise never resolved, and init timed out.

  Worker selection now mirrors the capture-mode branching already present further down in `startWorker()`: the MSTP relay is used only for `captureMode === 'tab'` + PCM, and `audio-consumer.worker.ts` handles all browser-capture sessions regardless of codec. The latter already implements the WS-lifecycle-only browser-capture path, so no worker logic needs to move.

- [#105](https://github.com/brew-lab/thaumic-cast/pull/105) [`32ae247`](https://github.com/brew-lab/thaumic-cast/commit/32ae2471d81ace318b32080badceb578b8019ae5) Thanks [@skezo](https://github.com/skezo)! - Rename `streamingBufferMs` setting to `jitterBufferMs` across the stack

  Pure rename — no behavior change. Every value, default, clamp range, and UI option stays the same. Identifier updated on the protocol, core, extension, and desktop surfaces, plus docstrings and the one user-facing label ("Streaming Buffer" → "Jitter Buffer"). The setting has always functioned as a jitter buffer (holding PCM frames to smooth WebSocket-to-Sonos delivery variance), so the name now matches the role.

  Sets up a follow-up change that turns this from a passive sizing hint into an active fill-gate / refill-on-underrun state machine.

- [#72](https://github.com/brew-lab/thaumic-cast/pull/72) [`8e409b6`](https://github.com/brew-lab/thaumic-cast/commit/8e409b6ac9a1297cde61a3faee5c2336b10c2437) Thanks [@skezo](https://github.com/skezo)! - Add opt-in setting for synchronized multi-speaker playback

  Synchronized group playback is now controlled by a user setting rather than being automatic. This allows users who prefer independent streams (and are okay with potential audio drift) to keep their existing Sonos speaker groupings unchanged.

  **Changes:**
  - Add "Synchronize speakers" toggle in Options > Advanced section
  - Add `syncSpeakers` field to extension settings (default: false)
  - Thread `syncSpeakers` flag through the message chain from extension to server
  - Store `syncSpeakers` preference in session for resume/reconnect scenarios
  - Server uses independent playback when `syncSpeakers` is false

  **Behavior:**
  - Setting disabled (default): Each speaker receives independent streams
  - Setting enabled: Speakers are grouped via x-rincon protocol for perfect sync
  - Single speaker casts are unaffected by this setting
  - Resume after pause respects the original sync preference from cast start

- Updated dependencies [[`48c068f`](https://github.com/brew-lab/thaumic-cast/commit/48c068f1fd3751fa6796997229692167913ba68a), [`77a19e2`](https://github.com/brew-lab/thaumic-cast/commit/77a19e21150e6b7cd35af44fb3bd6d47edc4d636), [`963170d`](https://github.com/brew-lab/thaumic-cast/commit/963170df0109686df84f47e998b63a1ffb7de6d8), [`b73b49e`](https://github.com/brew-lab/thaumic-cast/commit/b73b49ea5b15d115cb016f395074891c7f77cc95), [`a01a1c4`](https://github.com/brew-lab/thaumic-cast/commit/a01a1c4bd61ff52bddb5d244ca8361fd0a127351), [`153a447`](https://github.com/brew-lab/thaumic-cast/commit/153a44754061c3d57d101d227d4654a863f201d9), [`32ae247`](https://github.com/brew-lab/thaumic-cast/commit/32ae2471d81ace318b32080badceb578b8019ae5), [`f958485`](https://github.com/brew-lab/thaumic-cast/commit/f9584852e7e2649435ff231d01352195c65c59d9), [`facd9e8`](https://github.com/brew-lab/thaumic-cast/commit/facd9e8d5814807947193c2fd8e80b566223bb38)]:
  - @thaumic-cast/ui@3.0.0
  - @thaumic-cast/protocol@0.5.0
  - @thaumic-cast/shared@0.1.0

## 0.11.0

### Minor Changes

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

### Patch Changes

- [#59](https://github.com/brew-lab/thaumic-cast/pull/59) [`6ab489e`](https://github.com/brew-lab/thaumic-cast/commit/6ab489e2b6857ce5b22618bd07509dd6a2ecb06b) Thanks [@skezo](https://github.com/skezo)! - fix(extension): improve server URL settings behavior
  - Sync URL input with settings when changed externally
  - Auto-save and test server URL on blur (skip if clicking test button)
  - Allow clearing server URL by emptying the input
  - Normalize UI state on load: if manual mode has no URL, show auto-discover (not persisted to avoid storage listener triggers during editing)

- [#51](https://github.com/brew-lab/thaumic-cast/pull/51) [`0a194c2`](https://github.com/brew-lab/thaumic-cast/commit/0a194c21329e7b4acdbb517133d82a21340d5bf3) Thanks [@skezo](https://github.com/skezo)! - Bump JavaScript and Rust dependencies

- [#65](https://github.com/brew-lab/thaumic-cast/pull/65) [`5532946`](https://github.com/brew-lab/thaumic-cast/commit/553294669c6a086a134546e888eba9475469f32a) Thanks [@skezo](https://github.com/skezo)! - Replace `tabs` permission with `activeTab` for minimal permission footprint

- Updated dependencies [[`94102c1`](https://github.com/brew-lab/thaumic-cast/commit/94102c1444f01b81c23e43ae4c56c731d71579c3), [`36b0c9f`](https://github.com/brew-lab/thaumic-cast/commit/36b0c9fe5af688a692756eb3f066b494d0ae8441), [`3a12f9a`](https://github.com/brew-lab/thaumic-cast/commit/3a12f9aea098aeda38ee956827bb837ce7304e07)]:
  - @thaumic-cast/ui@2.0.0
  - @thaumic-cast/protocol@0.3.0

## 0.10.4

### Patch Changes

- [#49](https://github.com/brew-lab/thaumic-cast/pull/49) [`f8824d1`](https://github.com/brew-lab/thaumic-cast/commit/f8824d1dbc5bdef26a6e693dda4b002d910bc133) Thanks [@skezo](https://github.com/skezo)! - Fix service ID check to match thaumic-core constant

## 0.10.3

## 0.10.2

### Patch Changes

- [#45](https://github.com/brew-lab/thaumic-cast/pull/45) [`5f08652`](https://github.com/brew-lab/thaumic-cast/commit/5f08652d8d7641ca7a51e2419e9d2867742a2a21) Thanks [@skezo](https://github.com/skezo)! - Fix desktop app download URL in onboarding to point to the correct GitHub releases page.

## 0.10.1

### Patch Changes

- [#43](https://github.com/brew-lab/thaumic-cast/pull/43) [`67708d1`](https://github.com/brew-lab/thaumic-cast/commit/67708d130418f63b69e64ca6ed2d6c5d37af09ba) Thanks [@skezo](https://github.com/skezo)! - Migrate extension settings from sync to local storage and add privacy policy
  - Switch from `chrome.storage.sync` to `chrome.storage.local` for all extension settings
  - Add one-time migration to preserve existing user settings
  - Add PRIVACY.md documenting data handling practices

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

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`a8ee07e`](https://github.com/brew-lab/thaumic-cast/commit/a8ee07e4510f88292c9452d8ead84ac79a3d077a) Thanks [@skezo](https://github.com/skezo)! - feat(extension): add bit depth selection to audio settings

  **Protocol:**
  - Add `supportedBitDepths` field to `CodecMetadata` interface for data-driven bit depth validation
  - Add `getSupportedBitDepths()` and `isValidBitDepthForCodec()` helper functions
  - Update schema refinement and `createEncoderConfig()` to use codec metadata instead of hardcoding FLAC checks

  **Extension Settings:**
  - Add `bitsPerSample` field to `CustomAudioSettings` schema with Zod validation
  - Fix `saveExtensionSettings` to deep merge `customAudioSettings` preserving all fields
  - Return Zod-validated settings from `saveExtensionSettings` to ensure React state has defaults applied
  - Fix settings hook to use returned validated settings instead of shallow merge

  **UI:**
  - Add bit depth dropdown in custom mode showing available options per codec (16-bit for most, 16/24-bit for FLAC)
  - Add bit depth row to "What You're Getting" display for all presets
  - Add streaming buffer row to "What You're Getting" display for PCM codec
  - Refactor resolved settings display to data-driven approach for maintainability

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`9ee78a4`](https://github.com/brew-lab/thaumic-cast/commit/9ee78a4240e0abe22ddff3765baf18988de2f9b3) Thanks [@skezo](https://github.com/skezo)! - Use codec-aware frame sizes for optimal encoder efficiency

  **Frame sizes by codec:**
  - AAC: 1024 samples (spec-mandated per ISO/IEC 14496-3)
  - FLAC: 4096 samples (~85ms at 48kHz, larger frames improve compression)
  - Vorbis: 2048 samples (~42.7ms at 48kHz, good VBR balance)
  - PCM: 10ms worth of samples (low latency)

  **Protocol changes:**
  - Added `frameDurationMs` field to `EncoderConfig` schema
  - Added `FRAME_DURATION_MS_MIN` (5ms), `FRAME_DURATION_MS_MAX` (150ms), `FRAME_DURATION_MS_DEFAULT` (10ms) constants
  - Frame duration now sent to server in handshake for proper cadence timing

  **Why 150ms max?**
  - AAC at 8kHz requires 128ms frames (1024 samples is spec-mandated)
  - FLAC benefits from 85ms frames at 48kHz for better compression

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`823bbf7`](https://github.com/brew-lab/thaumic-cast/commit/823bbf7ec9cf517ddf5e1076c195de7e05b8be2b) Thanks [@skezo](https://github.com/skezo)! - Add configurable frame duration setting for PCM streaming
  - Add `frameDurationMs` field to encoder config (10ms, 20ms, or 40ms)
  - Expose Frame Duration dropdown in extension Audio settings (PCM only)
  - Display frame duration in "What You're Getting" resolved settings
  - Default remains 10ms for low latency; larger values improve stability on slow networks
  - Field named generically for future extension to other codecs

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`9f57b44`](https://github.com/brew-lab/thaumic-cast/commit/9f57b44694cae0e10b6ff87ef544d462537fb3e2) Thanks [@skezo](https://github.com/skezo)! - Add extension-side ramp when underflow happens before sending PCM

  **Underflow Ramp-Down**
  - Detect underflow via `Atomics.waitAsync` timeout (200ms)
  - Capture last samples from partial frame buffer for continuity
  - Apply 3ms linear fade-out from last amplitude to silence
  - Fill remainder of frame with zeros before encoding

  **Resume Ramp-In**
  - Track `needsRampIn` flag when underflow occurs
  - Apply 3ms linear fade-in on first frame after resume
  - Only clear flag if ramp was actually applied (guards edge cases)

  **Implementation**
  - Shared `applyRamp()` utility for both fade-in and fade-out (DRY)
  - Reusable `lastSamples` buffer to avoid allocation on underflow
  - Frame-based ramp math ensures all channels get identical gain
  - Proper interpolation: fade-in starts at 0, fade-out starts at 1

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

- [#39](https://github.com/brew-lab/thaumic-cast/pull/39) [`b2d3b7c`](https://github.com/brew-lab/thaumic-cast/commit/b2d3b7c146d183217d79c04004f775c8dbedf0c8) Thanks [@skezo](https://github.com/skezo)! - Add frame queue for quality mode backpressure decoupling

  **Problem**

  In quality mode, WebSocket backpressure would pause the entire consume loop, blocking ring buffer draining. This caused the ring buffer to fill up, leading to producer drops and audible clicks when playback resumed.

  **Solution**

  Replace pause-based backpressure handling with a bounded frame queue that decouples WebSocket backpressure from ring buffer draining:
  - Queue up to 8MB (~30 seconds) of encoded frames during WebSocket backpressure
  - Continue draining ring buffer and encoding even when WebSocket is slow
  - Only block on encoder backpressure (unavoidable bottleneck)

  **Frame Queue Management**
  - Hysteresis at 67% prevents oscillation when trimming overflow
  - O(n) splice operations instead of O(n²) shift loops
  - Flush all queued frames on cleanup to avoid data loss
  - Track queue size, bytes, and overflow drops in stats

  **Producer Drop Detection**
  - Monitor `CTRL_DROPPED_SAMPLES` for worklet-side drops
  - Apply fade-in ramp on first frame after producer drops
  - Unified with existing underflow ramp logic (single `needsRampIn` flag)

  **Type Safety**
  - New `worker-messages.ts` with shared `WorkerInboundMessage` / `WorkerOutboundMessage` types
  - Proper typing for worker↔session communication

  **Protocol Changes**
  - Add `FRAME_QUEUE_HYSTERESIS_RATIO` constant (0.67)
  - Remove unused `wsBufferResumeThreshold` from `StreamingPolicy`

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`2109faf`](https://github.com/brew-lab/thaumic-cast/commit/2109faf6fa40452a56789ddd08f22ccf08d884bb) Thanks [@skezo](https://github.com/skezo)! - Add quality-first streaming policy for audio

  **StreamingPolicy Abstraction**

  Introduce `StreamingPolicy` that derives buffer sizing, drop thresholds, and backpressure behavior from `latencyMode`. This provides a single source of truth for all tunable constants in the audio streaming pipeline.

  **Quality Mode (music, podcasts)**
  - 10-second ring buffer for maximum jitter absorption
  - No catch-up mechanism - buffer can grow freely
  - Pause on backpressure instead of dropping frames
  - 500ms server streaming buffer for stability
  - Eliminates clicks/pops during music streaming to Sonos

  **Realtime Mode (video sync, low-latency)**
  - 3-second ring buffer for bounded memory
  - Catch-up when >1s behind, targeting 200ms
  - Drop frames on backpressure to maintain timing
  - 200ms server streaming buffer for lower latency

  Custom `streamingBufferMs` in settings still overrides policy defaults.

### Patch Changes

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`7629de4`](https://github.com/brew-lab/thaumic-cast/commit/7629de408fa0aad7e2a454726d890fb32df3d6ee) Thanks [@skezo](https://github.com/skezo)! - Add TPDF dithering to audio quantization

  Apply Triangular Probability Density Function (TPDF) dithering when quantizing Float32 samples to integer formats. This decorrelates quantization error from the signal, converting audible harmonic distortion into inaudible white noise floor.

  **Changes**
  - Add `tpdfDither()` utility function to protocol package
  - Apply dithering in PCM encoder (Float32 → Int16)
  - Apply dithering in FLAC encoder 24-bit path (Float32 → Int24)

  Improves audio quality especially in quiet passages, fade-outs, and music with wide dynamic range.

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`2eb1aae`](https://github.com/brew-lab/thaumic-cast/commit/2eb1aaec212dc248b6a93f35742881931a95832a) Thanks [@skezo](https://github.com/skezo)! - Optimize production performance by eliminating debug-only overhead
  - Add `__DEBUG_AUDIO__` build-time flag for audio diagnostics (enabled in dev, eliminated in prod)
  - Guard per-sample clipping detection with build flag, removing ~192k/sec overhead in production
  - Increase stats posting interval from 1s to 2s to reduce message-passing load on low-end devices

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

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`0057163`](https://github.com/brew-lab/thaumic-cast/commit/0057163d79b4cad8602098c75515532e1989e201) Thanks [@skezo](https://github.com/skezo)! - Pre-allocate PCM processor conversion buffer to eliminate real-time audio thread allocations
  - Move conversionBuffer allocation from process() to constructor
  - Size buffer for maximum case (128 samples × 2 channels = 256 floats)
  - Eliminates potential GC-induced audio glitches on low-end devices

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

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`87ce14a`](https://github.com/brew-lab/thaumic-cast/commit/87ce14a5d9de306b9b61f734da65070ae7122549) Thanks [@skezo](https://github.com/skezo)! - Improve audio pipeline timing with performance.now()-based rate control
  - Add time-based frame pacing to produce frames at ~20ms intervals instead of burst processing
  - Replace frame-count based draining with time-budget based approach (~4ms per wake cycle) to avoid setTimeout timer coalescing issues
  - Check backpressure per-frame instead of per-wake for finer-grained flow control
  - Allow burst catch-up of ~3 frames when recovering from brief stalls, with drift clamping to prevent unbounded catch-up

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`0b1764e`](https://github.com/brew-lab/thaumic-cast/commit/0b1764e7341741be4f92f407fe249f284395f1a0) Thanks [@skezo](https://github.com/skezo)! - Optimize PCM processor clamping loop with 4x unrolling
  - Unroll sample clamping loop by 4 for better instruction-level parallelism
  - Replace ternary chain with Math.max/min for JIT-friendly clamping
  - Use `s || 0` pattern for branchless NaN-to-zero conversion
  - Remove unused clippedSampleCount debug instrumentation

- [#38](https://github.com/brew-lab/thaumic-cast/pull/38) [`be4e2d0`](https://github.com/brew-lab/thaumic-cast/commit/be4e2d0c281f8f3ec0cb24cbe00bec55c97808d9) Thanks [@skezo](https://github.com/skezo)! - refactor: make Zod the single source of truth for message types

  **Extension Message Schemas (`message-schemas.ts`):**
  - Add ~50 Zod schemas for all extension message types
  - All types now derived via `z.infer<>` instead of manual interface definitions
  - Add schemas for: cast messages, metadata messages, connection messages, WebSocket messages, state updates, control commands, video sync messages

  **Extension Messages (`messages.ts`):**
  - Remove all manual interface definitions (reduced from 806 to 429 lines)
  - Re-export all types and schemas from `message-schemas.ts`
  - Keep only directional union types (`PopupToBackgroundMessage`, `BackgroundToOffscreenMessage`, etc.)

  **Protocol WebSocket (`websocket.ts`):**
  - Convert `WsControlCommand` from manual type union to `WsControlCommandSchema` using `z.discriminatedUnion()`
  - Add validation for volume (0-100 range) in SET_VOLUME command

  **Extension Settings (`settings.ts`):**
  - Convert `SpeakerSelectionState` from manual interface to `SpeakerSelectionStateSchema`
  - Update `loadSpeakerSelection()` to use `safeParse()` for runtime validation

- Updated dependencies [[`6921795`](https://github.com/brew-lab/thaumic-cast/commit/6921795b559217b5ee5342852e7c59b80fc858d4), [`7629de4`](https://github.com/brew-lab/thaumic-cast/commit/7629de408fa0aad7e2a454726d890fb32df3d6ee), [`a8ee07e`](https://github.com/brew-lab/thaumic-cast/commit/a8ee07e4510f88292c9452d8ead84ac79a3d077a), [`9ee78a4`](https://github.com/brew-lab/thaumic-cast/commit/9ee78a4240e0abe22ddff3765baf18988de2f9b3), [`823bbf7`](https://github.com/brew-lab/thaumic-cast/commit/823bbf7ec9cf517ddf5e1076c195de7e05b8be2b), [`4082c40`](https://github.com/brew-lab/thaumic-cast/commit/4082c40e2b7bef74d4a46d61c7325880a2169ddd), [`f158fb2`](https://github.com/brew-lab/thaumic-cast/commit/f158fb22a398e1adcac5b344b118a10a9bdcde61), [`b2d3b7c`](https://github.com/brew-lab/thaumic-cast/commit/b2d3b7c146d183217d79c04004f775c8dbedf0c8), [`08673ee`](https://github.com/brew-lab/thaumic-cast/commit/08673eee4b0c1916f7e4abb79caa49effcffc4f7), [`2109faf`](https://github.com/brew-lab/thaumic-cast/commit/2109faf6fa40452a56789ddd08f22ccf08d884bb), [`478ab65`](https://github.com/brew-lab/thaumic-cast/commit/478ab650978fe271f8857307b835a4e1b61c5262), [`be4e2d0`](https://github.com/brew-lab/thaumic-cast/commit/be4e2d0c281f8f3ec0cb24cbe00bec55c97808d9)]:
  - @thaumic-cast/protocol@0.2.0
  - @thaumic-cast/ui@1.0.0

## 0.9.0

### Patch Changes

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`03e3c7e`](https://github.com/brew-lab/thaumic-cast/commit/03e3c7e02bc27047448f8c43e9b505eee99bad51) Thanks [@skezo](https://github.com/skezo)! - Use adaptive backoff for backpressure handling in audio consumer worker
  - Reduces CPU spinning during sustained backpressure from ~1000 wakeups/sec to ~25 wakeups/sec
  - Exponential backoff: 5ms → 10ms → 20ms → 40ms (capped) while backpressured
  - Recovers quickly when pressure eases by resetting consecutive cycle counter

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`5943fa0`](https://github.com/brew-lab/thaumic-cast/commit/5943fa0c896b0b6fce4b3c1d25f4cfa435f17a00) Thanks [@skezo](https://github.com/skezo)! - Convert CSS module classes from camelCase to kebab-case
  - Updated all CSS module class selectors to use kebab-case naming convention
  - Updated corresponding TSX imports to use bracket notation for kebab-case properties
  - Enforced by new stylelint selector-class-pattern rule

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`caa3e5d`](https://github.com/brew-lab/thaumic-cast/commit/caa3e5d02416764e11b68b4bb949f3a7ab1598e6) Thanks [@skezo](https://github.com/skezo)! - Debounce dominant color cache persistence
  - Refactored to use DebouncedStorage utility for consistency with other caches
  - Cache writes are now debounced (500ms) instead of firing on every extraction
  - Reduces chrome.storage.session.set calls during rapid image changes

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`8375f3a`](https://github.com/brew-lab/thaumic-cast/commit/8375f3a50b11df70d428d52a451141257c0b3123) Thanks [@skezo](https://github.com/skezo)! - Add manual server configuration to onboarding and new Disclosure component
  - When auto-discovery fails during onboarding, users can now manually configure the server URL
  - Added collapsible Disclosure component to shared UI package
  - Extracted testServerConnection utility for connection testing
  - Fixed WizardStep content padding to prevent focus outline clipping

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`e6c382b`](https://github.com/brew-lab/thaumic-cast/commit/e6c382b3137fc98264e3bd809314550c2c25ec5c) Thanks [@skezo](https://github.com/skezo)! - Default custom audio settings to PCM codec instead of AAC-LC

  PCM is always available as raw audio passthrough with no WebCodecs dependency, ensuring the default settings always work regardless of browser/system codec support.

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`1d38aa1`](https://github.com/brew-lab/thaumic-cast/commit/1d38aa1265c51a22787e33bf13e5f9c592277c79) Thanks [@skezo](https://github.com/skezo)! - Rate-limit healthy stats logging to reduce log noise
  - Diagnostic logs now fire immediately when issues are detected (drops, underflows)
  - When healthy, logs are rate-limited to once every 30 seconds as a heartbeat
  - Reduces log churn from 1/sec to 1/30sec during normal operation

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`2f7b86e`](https://github.com/brew-lab/thaumic-cast/commit/2f7b86e4f2c461a836adec7e91e3d8ce56c590c8) Thanks [@skezo](https://github.com/skezo)! - Use single-pass max for artwork selection
  - Replaces sort-based selection with O(n) single-pass approach
  - Avoids array allocation from Array.from()
  - Parses each size only once instead of multiple times during sort

- [#35](https://github.com/brew-lab/thaumic-cast/pull/35) [`070afca`](https://github.com/brew-lab/thaumic-cast/commit/070afca65cc5c323aa0cc2e57117be1e846d04ed) Thanks [@skezo](https://github.com/skezo)! - fix(ui): WCAG 2.1 AA accessibility improvements

  **SpeakerMultiSelect**
  - Replace incorrect `role="listbox"` with semantic `<fieldset>` and native checkboxes
  - Use `<label>` wrapping for proper accessible names

  **VolumeControl**
  - Add `:focus-visible` styling for slider thumbs (webkit + moz)
  - Use logical properties consistently (`block-size` instead of `height`)

  **Disclosure**
  - Add `aria-controls` and `aria-describedby` (only when elements exist in DOM)
  - Add `aria-hidden` to decorative chevron icon

  **StatusChip**
  - Add Lucide icons to convey status without relying on color alone (WCAG 1.4.1)

  **Button/IconButton**
  - Fix disabled state contrast using `opacity` + `grayscale` filter to preserve variant identity

  **ToggleSwitch**
  - Make `aria-label` a required prop for WCAG 4.1.2 compliance

  **Wizard**
  - Use `aria-labelledby` to reference step title

  **Alert**
  - Add `aria-hidden="true"` to dismiss button icon

  **Card**
  - Add `titleLevel` prop for configurable heading hierarchy

  **SpeakerVolumeRow**
  - Add `role="group"` with `aria-label` for speaker context
  - Make label props required for proper i18n support

  **Extension**
  - Add interpolated i18n keys for speaker-specific accessible labels

- Updated dependencies [[`5943fa0`](https://github.com/brew-lab/thaumic-cast/commit/5943fa0c896b0b6fce4b3c1d25f4cfa435f17a00), [`8375f3a`](https://github.com/brew-lab/thaumic-cast/commit/8375f3a50b11df70d428d52a451141257c0b3123), [`0bb42f7`](https://github.com/brew-lab/thaumic-cast/commit/0bb42f7d38b93fbb523c87978ef8de066d357b12), [`070afca`](https://github.com/brew-lab/thaumic-cast/commit/070afca65cc5c323aa0cc2e57117be1e846d04ed)]:
  - @thaumic-cast/ui@0.1.0

## 0.8.4

## 0.8.3

### Patch Changes

- [#32](https://github.com/brew-lab/thaumic-cast/pull/32) [`f633dda`](https://github.com/brew-lab/thaumic-cast/commit/f633dda4f4146a81a908c14a6b79dfc44ca6f674) Thanks [@skezo](https://github.com/skezo)! - ### Bug Fixes
  - **SpeakerMultiSelect**: Allow deselecting all speakers. Previously the last selected speaker's checkbox was disabled to prevent empty selection. Now all checkboxes behave consistently, and the Cast button disables when no speakers are selected.
  - **Speaker Selection**: Fix auto-reselection bug where clearing all speakers would immediately re-select the first one. Auto-selection now only occurs on initial load.
  - **Speaker Ordering**: Sort speaker groups alphabetically by name for consistent UI ordering. Previously order could vary depending on which speaker responded to topology queries.
  - **Speaker Selection Persistence**: Remember selected speakers across popup opens. Selection is stored in chrome.storage.local (device-specific). On load, validates saved IPs against available speakers and falls back to auto-select if speakers are no longer available.

  ### Features
  - **Multi-Speaker Volume Controls**: When multiple speakers are selected, show labeled volume controls for each speaker instead of just the first one. Each control displays the speaker name and allows independent volume/mute adjustment before casting.

- [#30](https://github.com/brew-lab/thaumic-cast/pull/30) [`ed53246`](https://github.com/brew-lab/thaumic-cast/commit/ed5324601596c527a378fe56a95b4d33aab1b83f) Thanks [@skezo](https://github.com/skezo)! - ### Refactoring & Code Quality
  - **Route System**: Replace switch-based router with typed route registry and `registerValidatedRoute` factory, eliminating 17 manual `.parse()` calls
  - **Message Types**: Reorganize message types by direction (inbound/outbound), remove deprecated types and unused exports
  - **Domain Models**: Add `Speaker` and `SpeakerGroupCollection` domain models with type-safe operations
  - **Service Layer**: Add `OffscreenBroker` for type-safe offscreen communication, `NotificationService`, and `PersistenceManager`
  - **Hook Extraction**: Extract reusable hooks (`useChromeMessage`, `useMountedRef`, `useOptimisticOverlay`, `useStorageListener`, `useSpeakerSelection`, `useExtensionSettingsListener`) to reduce boilerplate
  - **Background Split**: Split monolithic `main.ts` files into focused domain handler modules
  - **Validation**: Add Zod schema validation for runtime message type safety

  ### Bug Fixes
  - Fix auto-stop notification timer lifecycle (prevent race conditions with rapid notifications)
  - Add FIFO eviction to in-memory dominant color cache (prevent unbounded growth)
  - Preserve reconnect counter across WebSocket reconnection attempts
  - Clean up sessions properly on disconnect
  - Preserve `supportedActions` and `playbackState` in metadata validation
  - Fix message type shape mismatches

  ### Performance
  - Only poll for video elements when video sync is enabled (eliminates unnecessary `getBoundingClientRect` calls)

  ### Cleanup
  - Remove dead code: `device-config.ts`, `getModeLabel`, `BitrateSelector`, `CodecSelector`, `createDebouncedStorage`, `clearDiscoveryCache`
  - Remove unused Battery Status API permission
  - Remove redundant `SESSION_HEALTH` message
  - Add `noop` utility for explicit silent error handling

- Updated dependencies [[`f633dda`](https://github.com/brew-lab/thaumic-cast/commit/f633dda4f4146a81a908c14a6b79dfc44ca6f674)]:
  - @thaumic-cast/ui@0.0.5

## 0.8.2

### Patch Changes

- [#28](https://github.com/brew-lab/thaumic-cast/pull/28) [`21e4991`](https://github.com/brew-lab/thaumic-cast/commit/21e4991c5769c6d50b7cff677d05245fb6021afa) Thanks [@skezo](https://github.com/skezo)! - Fix SoC and DRY violations across extension and UI packages

  **Extension:**
  - Fix connection state sync after service worker wake-up
  - Unify connection state to single source of truth
  - Centralize discovery/connection logic in background
  - Centralize stop-cast cleanup in stopCastForTab
  - Move i18n translations to presentation layer
  - Use validated settings module for init functions
  - Extract codec cache to shared module

  **UI:**
  - Remove hardcoded English defaults from ActionButton labels for i18n support

- Updated dependencies [[`21e4991`](https://github.com/brew-lab/thaumic-cast/commit/21e4991c5769c6d50b7cff677d05245fb6021afa)]:
  - @thaumic-cast/ui@0.0.4

## 0.8.1

### Patch Changes

- Updated dependencies [[`7af7ee1`](https://github.com/brew-lab/thaumic-cast/commit/7af7ee150acabc9812cf74bd8d1c9edd1e8edded)]:
  - @thaumic-cast/ui@0.0.3

## 0.8.0

### Minor Changes

- [#24](https://github.com/brew-lab/thaumic-cast/pull/24) [`2a2941e`](https://github.com/brew-lab/thaumic-cast/commit/2a2941e97ddd5861b5e13ad35eee09f5dd65a95f) Thanks [@skezo](https://github.com/skezo)! - Sync tab media playback with Sonos transport state - pauses tab when any speaker pauses, resumes when all speakers are playing

## 0.7.0

### Patch Changes

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`396fc4a`](https://github.com/brew-lab/thaumic-cast/commit/396fc4ac72ab8123bf8205db2fc0d68af9354472) Thanks [@skezo](https://github.com/skezo)! - Improve video sync with SE-based stability and event handling
  - Use standard error (SE) for stability gate instead of raw stdev - converges properly under RelTime quantization
  - Add p10 estimator with adaptive floor for lock latency selection
  - Add video event listeners for re-acquire on seeked, waiting, stalled, pause, play
  - Use persisted stall check (400ms) to avoid transient re-acquires from adaptive streaming hiccups
  - Add sync jump detection logging for debugging
  - Use requestVideoFrameCallback (RVFC) for frame-accurate sync when available
  - Add playbackRate fighting detection with automatic pause mode fallback
  - Record coarse alignment anchors at pause start (not after wait) to fix double-delay bug

- [#21](https://github.com/brew-lab/thaumic-cast/pull/21) [`afbe950`](https://github.com/brew-lab/thaumic-cast/commit/afbe95005caa9dea84483d1fea0fe0c93e65e714) Thanks [@skezo](https://github.com/skezo)! - Add video sync opt-in feature with per-cast toggle
  - Add global video sync setting in Options (under Advanced section)
  - Add per-cast video sync toggle in ActiveCastCard popup UI
  - Add StatusChip and ToggleSwitch UI components with WCAG AA compliant colors
  - Status chip backgrounds use dominant artwork color for visual cohesion
  - Fix re-acquire loop caused by coarse alignment triggering play event
  - Disable video sync automatically when cast stops
  - Prevent log spam when video sync enabled on page without video element

- Updated dependencies [[`afbe950`](https://github.com/brew-lab/thaumic-cast/commit/afbe95005caa9dea84483d1fea0fe0c93e65e714)]:
  - @thaumic-cast/ui@0.0.2
  - @thaumic-cast/protocol@0.1.1

## 0.6.1

## 0.6.0

### Minor Changes

- [#17](https://github.com/brew-lab/thaumic-cast/pull/17) [`cf0b867`](https://github.com/brew-lab/thaumic-cast/commit/cf0b867942b54fd1f099d1bc031ebe1cc5f2b860) Thanks [@skezo](https://github.com/skezo)! - Add server-side WAV encoding for lossless audio streaming
  - Add "Lossless (WAV)" codec option that sends raw PCM from browser to desktop app
  - Desktop app wraps PCM in WAV container for true lossless quality
  - Works universally since PCM passthrough has no browser codec dependencies
  - Hide bitrate selector in UI for lossless codecs (no bitrate options)

### Patch Changes

- [#17](https://github.com/brew-lab/thaumic-cast/pull/17) [`18e2e0e`](https://github.com/brew-lab/thaumic-cast/commit/18e2e0e0431c0022f9d382f49ed1228897ea3b41) Thanks [@skezo](https://github.com/skezo)! - Improve audio settings and codec detection
  - Remove legacy AudioSettings code (dead code cleanup)
  - Fix codec detection to run via offscreen document (AudioEncoder not available in service workers)
  - Add latencyMode option to custom audio settings (quality/realtime)
  - Hide latencyMode UI for codecs that don't use WebCodecs (PCM)
  - Default to high quality (lossless) audio mode for lower CPU usage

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

### Patch Changes

- [#13](https://github.com/brew-lab/thaumic-cast/pull/13) [`4d7d238`](https://github.com/brew-lab/thaumic-cast/commit/4d7d238e381441988da6254205a23283746ad353) Thanks [@skezo](https://github.com/skezo)! - Refactor popup UI to integrate controls into media cards
  - Move speaker selection, volume controls, and cast button into CurrentTabCard
  - Add volume controls and stop button to ActiveCastCard
  - Remove separate "Cast settings" card for cleaner UI
  - Reorder layout: Active Casts now appear above Current Tab

## 0.4.0

### Minor Changes

- [#11](https://github.com/brew-lab/thaumic-cast/pull/11) [`5b6d1f2`](https://github.com/brew-lab/thaumic-cast/commit/5b6d1f2022a200c08357f7eb40c294d5aa58a9e6) Thanks [@skezo](https://github.com/skezo)! - Add settings page with audio presets and server configuration
  - Add options page with server, audio, language, and about sections
  - Create preset resolution system that integrates runtime codec detection
  - Support auto/low/mid/high/custom audio modes with fallback chains
  - Add server auto-discover with manual URL override option
  - Move audio configuration from popup to dedicated settings page
  - Use shared UI components (Card, Button) from @thaumic-cast/ui
  - Replace console.\* with shared logger throughout extension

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

## 0.2.0

### Minor Changes

- [#5](https://github.com/brew-lab/thaumic-cast/pull/5) [`1f32958`](https://github.com/brew-lab/thaumic-cast/commit/1f32958fb07f8580f36ce118d98fd9597d0244c6) Thanks [@skezo](https://github.com/skezo)! - Reduced audio encoder memory allocations — Audio encoders (AAC, Vorbis, FLAC) now use pre-allocated buffers for format conversion, reducing per-frame allocations from 2-4 down to 1. This prevents GC-induced stuttering and crackling on low-end devices.

- [#5](https://github.com/brew-lab/thaumic-cast/pull/5) [`1f32958`](https://github.com/brew-lab/thaumic-cast/commit/1f32958fb07f8580f36ce118d98fd9597d0244c6) Thanks [@skezo](https://github.com/skezo)! - Increase ring buffer from 1 second to 2 seconds, providing more headroom during CPU spikes and switch WebCodecs `latencyMode` from `realtime` to `quality` for better audio at same bitrate

## 0.1.1

### Patch Changes

- [#2](https://github.com/brew-lab/thaumic-cast/pull/2) [`e9169f5`](https://github.com/brew-lab/thaumic-cast/commit/e9169f5094b25262f7f376b82954d46160ca9f40) Thanks [@skezo](https://github.com/skezo)! - Fix runtime errors and audio streaming issues
  - Fix nested anchor tags in Sidebar causing "improper nesting of interactive content" warnings
  - Fix TypeScript types to match Rust backend ZoneGroup structure
  - Fix undefined coordinator access causing infinite re-render loop
  - Fix AudioWorkletNode not connected to audio graph, preventing audio capture
  - Fix codec mismatch in WebSocket handshake causing wrong Content-Type for Sonos
  - Fix XML escaping in SOAP/DIDL to escape all 5 XML special characters (was missing " and ')
