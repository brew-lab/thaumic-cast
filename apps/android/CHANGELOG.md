# @thaumic-cast/android

## 0.3.0

### Minor Changes

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`d774d87`](https://github.com/brew-lab/thaumic-cast/commit/d774d874d8c18bbc7b3353527688e9e40470a8f7) Thanks [@skezo](https://github.com/skezo)! - feat(android): set the volume of each room before you cast

  Choose a room and press the arrow beside it to set the volume it starts at, in the list of rooms and in "Add a room". It counts for that cast only, and can be louder than "Start no louder than". Nothing changes on the speaker until you cast.

- [#565](https://github.com/brew-lab/thaumic-cast/pull/565) [`c011b2d`](https://github.com/brew-lab/thaumic-cast/commit/c011b2dcd5ec4b12ed209d59a6aef0f42b3c66f1) Thanks [@skezo](https://github.com/skezo)! - feat(android): try casts with less delay

  Turn on Low delay (experimental) in Settings, under Casting. It is off until you do. It is for watching video: the sound keeps closer to the picture, but the speakers cut out more easily when the Wi-Fi stalls, and there may be a short skip or pause in the first minute.

  There is then a button with a lightning bolt at the end of Cast. While it is filled, the next cast has low delay, also one you start from the Quick Settings tile; tap it before you cast music. The line above Cast says it too, and the bolt stays with the cast while it plays. Your last choice is kept.

- [#541](https://github.com/brew-lab/thaumic-cast/pull/541) [`8c3606a`](https://github.com/brew-lab/thaumic-cast/commit/8c3606a78560d847f504a611f020462c60387401) Thanks [@skezo](https://github.com/skezo)! - feat(android): add and remove rooms from the output switcher on Android 14 and later

  - The output switcher that opens from the cast's media card can now add a room to the cast or take one out. Tapping another room's name still plays the cast in that room only. The last room cannot be taken out there: stop the cast instead.
  - After a room did not join, the app went on saying so even once it had joined on a second try.
  - When a cast could not move to another room and you then added a room, the Quick Settings tile and Last cast forgot the rooms that were still playing.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - feat(ui): always say above Cast what the cast will do

  - Once a room is chosen there is always a line above the Cast button, and above Add. It says "Plays in Kitchen." when there is nothing else to say. The line used to come and go as other people used the speakers, and the button could move just as you pressed it.
  - The Android app now warns you when a room will stop what it is playing, and when music in another room will start again from the top.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - feat(ui): keep the room list still, and show whole room names

  - The list of rooms no longer jumps when someone else starts or stops playing on a speaker. Each room has a line under its name that is always there. It shows how loud the room is now, and "In use" when something else is playing in it.
  - Long room names are no longer cut off after one line. They wrap, up to three lines.
  - Once you choose a room, its line also shows the volume the cast will start it at when that is not the volume it has now: "41 → 30". In the extension and the desktop app, the arrow at the end of the row changes it.
  - A room in one of your casts says "Casting:" and what is playing. A room that somebody else is casting to now says "In use", like any other music.

### Patch Changes

- [#576](https://github.com/brew-lab/thaumic-cast/pull/576) [`d89a408`](https://github.com/brew-lab/thaumic-cast/commit/d89a408337d92bbd3af499e275f96ba5fb37b4be) Thanks [@skezo](https://github.com/skezo)! - fix(android): remember a room that joins a cast late

  A room that was said not to have joined, but played the cast a little later, was missing from Last cast and from the rooms the Quick Settings tile casts to. It now counts as any other room you asked for.

- [#565](https://github.com/brew-lab/thaumic-cast/pull/565) [`7eb6f1f`](https://github.com/brew-lab/thaumic-cast/commit/7eb6f1fec726f4abe7b673d10aaa70919912f281) Thanks [@skezo](https://github.com/skezo)! - feat(android): say when a change waits for the next cast

  Change Speaker head start while a cast plays, and Settings now says that the cast keeps its settings and the change applies from the next one. A new head start used to slip into a cast that was already playing when a room was added or came back from a pause; it now waits as well.

- [#580](https://github.com/brew-lab/thaumic-cast/pull/580) [`b12afc3`](https://github.com/brew-lab/thaumic-cast/commit/b12afc39c810f4cf4191494d3e6025bd306b0310) Thanks [@skezo](https://github.com/skezo)! - fix(core): put a room back into its group after a short cast

  - When a cast took a room out of a group you had made in the Sonos app and you stopped it soon after, the room could stay by itself. It now goes back to its group: the rooms it left are asked themselves who leads them.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`7c6a3ae`](https://github.com/brew-lab/thaumic-cast/commit/7c6a3aec9611eeebcdc4cdb168010f7ba5e38016) Thanks [@skezo](https://github.com/skezo)! - fix(ui): make the rooms of a running cast easier to read

  - Long room names are shown whole here too, with "Joining…" or "May cut out" in plain words beside them.
  - A room that did not join says so once, on the line with Try again, and no longer beside its name as well.
  - The heading over the rooms lists their volumes only while the rooms are hidden.

- [#579](https://github.com/brew-lab/thaumic-cast/pull/579) [`6715601`](https://github.com/brew-lab/thaumic-cast/commit/67156013cb5ce781a065e2211b5f981c076d96c1) Thanks [@skezo](https://github.com/skezo)! - feat: make Cancel beside Cast and Add an X

  Cancel is now an X in an outlined box, which leaves more room for what Cast and Add say.

- [#592](https://github.com/brew-lab/thaumic-cast/pull/592) [`1967d73`](https://github.com/brew-lab/thaumic-cast/commit/1967d738463806eca2c61d69d276874d1900df1d) Thanks [@skezo](https://github.com/skezo)! - fix(android): keep every room in Last cast when a move fails

  If you moved a cast to another room from the output switcher and that room did not join, a room that had stopped by itself was lost from Last cast and from the rooms the Quick Settings tile casts to. Both now keep it.

- [#590](https://github.com/brew-lab/thaumic-cast/pull/590) [`c386024`](https://github.com/brew-lab/thaumic-cast/commit/c386024c5b643b281a2bac4ba8dc213f730709df) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep playing when the leading room leaves and the speakers' message is lost

  With UPnP off, an AAC or MP3 cast to several rooms could go silent when you took its leading room out of the group in the Sonos app. It took a connection fault at that moment: the speakers' message about the change was lost, and the app then either looked up the rooms again first or could not reach the room that had taken over. The cast now plays on in the rooms that are left. So does a PCM cast whose leading room you took out while the app had lost its network.

- [#548](https://github.com/brew-lab/thaumic-cast/pull/548) [`3569d96`](https://github.com/brew-lab/thaumic-cast/commit/3569d96ebd19f1364db95d231ae8a5149faed70c) Thanks [@skezo](https://github.com/skezo)! - fix(desktop): keep a room "In use" from one track to the next

  When a speaker went on to its next track, the desktop app's Cast page and the Android app could show its room as free for a moment, and then as in use again. They now wait half a second before they believe it, as the extension does.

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

- [#602](https://github.com/brew-lab/thaumic-cast/pull/602) [`03ede02`](https://github.com/brew-lab/thaumic-cast/commit/03ede02cbeeba1caaa9fc6b4799600756bc8263a) Thanks [@skezo](https://github.com/skezo)! - fix(android): handle a room that could not be stopped

  - If you moved a cast to another room and straight back, and the first speaker had not stopped when told to, both rooms kept playing. Now only the room you went back to does.
  - A room that was added in the Sonos app, then picked in the output switcher, was missing from Last cast if it later could not be stopped.

- [#523](https://github.com/brew-lab/thaumic-cast/pull/523) [`0734309`](https://github.com/brew-lab/thaumic-cast/commit/07343095a32c79dc5d78e4b177242f715e182057) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop reading a speaker's reply that is far too large

  The apps and the server now give up on a reply larger than 1 MB when they ask a speaker something. Something else on the network that answers in a speaker's place could otherwise make them run out of memory. A real speaker's replies are far smaller.

- [#561](https://github.com/brew-lab/thaumic-cast/pull/561) [`800bc7d`](https://github.com/brew-lab/thaumic-cast/commit/800bc7db4a0e3a21bb8932061e25a5d84e7537fb) Thanks [@skezo](https://github.com/skezo)! - fix(android): send the sound to your speakers more steadily

  Some of the sound could wait inside the phone for a moment before it went on to the speakers. It now goes at once, so a cast has a little more to spare when the Wi-Fi is slow. The app's log now also shows how well the sound reaches each speaker.

- [#604](https://github.com/brew-lab/thaumic-cast/pull/604) [`e1938f0`](https://github.com/brew-lab/thaumic-cast/commit/e1938f05002823c4924fe67204a52e6973a39375) Thanks [@skezo](https://github.com/skezo)! - fix(core): show the volume of a room that could not be stopped

  If you removed a speaker from a cast in the Android app and it did not stop, it came back into the cast without its volume: its slider did nothing, and the slider for the whole cast showed the wrong level. Its volume and mute now come back with it.

## 0.2.0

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

- [#504](https://github.com/brew-lab/thaumic-cast/pull/504) [`36b5267`](https://github.com/brew-lab/thaumic-cast/commit/36b5267901aba4f2f21756af58712be3021711d8) Thanks [@skezo](https://github.com/skezo)! - feat(android): mute the phone while it casts, and say when there is no sound

  The phone no longer plays along with the rooms: it is muted while a cast plays and gets its sound back when the cast ends. A switch in Settings turns this off. When a cast has no sound yet, the screen says so, and that some apps do not let their sound be cast.

### Patch Changes

- [#494](https://github.com/brew-lab/thaumic-cast/pull/494) [`b083335`](https://github.com/brew-lab/thaumic-cast/commit/b083335f2e6ec6f80a65a8a922a2d672b2b82185) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep casts that run side by side out of each other's rooms

  A room that left its Sonos group for a cast went back to it when the cast stopped, even if the room it rejoined was by then in another cast, and then played that one. It now stays on its own. A cast stopped while it waited for another to start no longer takes a room from the cast that plays there, and two casts started at the same moment can no longer both take the last place the companion has.

- [#483](https://github.com/brew-lab/thaumic-cast/pull/483) [`64fcc43`](https://github.com/brew-lab/thaumic-cast/commit/64fcc432cbda8936a34ebc0dc4ecceb7c699ca06) Thanks [@skezo](https://github.com/skezo)! - fix(core): send the extension only groupings that have been checked

  Just after rooms were regrouped, some of them could vanish from the extension for a moment, because it was sent the speakers' first report before the app had checked it. It now gets only the checked list.

  Right after a regroup, the speakers can give an unfinished answer about which rooms are together, or none at all. The app now asks again after a few seconds, up to three times, so the room list catches up sooner instead of up to half a minute later.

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

## 0.1.2

### Patch Changes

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

## 0.1.1

### Patch Changes

- [#452](https://github.com/brew-lab/thaumic-cast/pull/452) [`8321840`](https://github.com/brew-lab/thaumic-cast/commit/8321840c8d17e19759a72a95bef55ddb952da503) Thanks [@skezo](https://github.com/skezo)! - feat(android): link to the privacy policy, and say plainly what a cast captures

  Settings now links to the privacy policy. Before Android asks for the microphone permission, the app now says that a cast captures the sound of other apps and sends it to your speakers, even in the background.

- [#438](https://github.com/brew-lab/thaumic-cast/pull/438) [`a0f0566`](https://github.com/brew-lab/thaumic-cast/commit/a0f05666028654bd8e54c85c508d5ad7b5f1246e) Thanks [@skezo](https://github.com/skezo)! - fix(android): say when a room leaves the cast while the app is out of sight

  When a room leaves a cast that carries on, and the app is not on screen, a quiet notification now says so in the same words the cast screen uses. It appears only if notifications are already allowed for the app, which never asks for them. A second room leaving replaces it rather than adding another, tapping it opens the app, and opening the app clears it.

- [#437](https://github.com/brew-lab/thaumic-cast/pull/437) [`047a32b`](https://github.com/brew-lab/thaumic-cast/commit/047a32bbf4c9948efa0d44e97226343ada938571) Thanks [@skezo](https://github.com/skezo)! - fix(android): wait for fresh word on the speakers after the Wi-Fi comes back

  When the phone came back to Wi-Fi or moved to another network, the app could briefly say the speakers were not responding or could not be reached, because it went by what it had heard on the network before. It now waits for news from the new network, for up to 10 seconds, before it says anything is wrong.

- [#440](https://github.com/brew-lab/thaumic-cast/pull/440) [`15dd013`](https://github.com/brew-lab/thaumic-cast/commit/15dd0139adf1f71f236698748cbf7db8817c833b) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room added to a cast wait for a leader that is still starting up

  When the room leading a cast has just restarted, other rooms do not list it for a few seconds (13 s on a device test), though it already lists itself as a group of its own, and they refuse to join it in that time. Adding a room to the cast failed with "the cast's group has changed", or the room refused to join with fault 800, and the add had to be tried again by hand until the household settled.

  An add now waits, for about 20 s, while the room being added does not list a leader that answers, whatever the leader says of itself, and fails with "The room leading the cast is still starting up" if it is still not listed by then. A room that refuses a join with fault 800 is told again as soon as it lists a leader it had not heard of, or once more after 3 s if it had, within about 8 s. A leader that does not answer, or that was moved into another group, still fails the add at once.

- [#441](https://github.com/brew-lab/thaumic-cast/pull/441) [`31c7ac5`](https://github.com/brew-lab/thaumic-cast/commit/31c7ac52c8ecaf8a2db871c45fb7bc3fb9e71e6a) Thanks [@skezo](https://github.com/skezo)! - fix(core): put a cast's new leader back when the cast stops just after it took over

  When a cast's leading room is removed, another room of the cast takes over and plays the stream. If the cast was stopped within a few seconds of that, Sonos could still show the rooms grouped as they were before, with no group led by the new leader. The room was taken for one regrouped in the Sonos app and left standing alone, instead of going back to the group it was in before the cast.

  A room that has just taken over a cast is now known to lead its own group until Sonos shows it, for up to 5 s, as rooms just moved into a group already are. Rooms put back as a cast stops also go to the room that leads their old group now, even when Sonos has not shown that move yet.

- [#442](https://github.com/brew-lab/thaumic-cast/pull/442) [`2b8539c`](https://github.com/brew-lab/thaumic-cast/commit/2b8539ccca7f43b54c90e743dac060898dc2ba8f) Thanks [@skezo](https://github.com/skezo)! - fix(core): start the leading room again if it comes back on the next part of the cast and stays silent

  When the phone or computer casting lost its Wi-Fi, the room leading the cast could move on to the next part of the cast, which it could not fetch while the Wi-Fi was off. Once the Wi-Fi was back, it said it was playing but played nothing until it fetched that part by itself, about 4 s later. Those few seconds are the speaker reconnecting, and they stay. A room that never fetched, though, could be left silent with nothing to start it again. Now a room that has not fetched within 8 s is started again from the live edge, and the cast's other rooms come back with it. A room that does fetch by itself is left alone, so it is not interrupted a second time.

- [#455](https://github.com/brew-lab/thaumic-cast/pull/455) [`5f5994b`](https://github.com/brew-lab/thaumic-cast/commit/5f5994b11bb7bab76839b55005e8c5243745f35a) Thanks [@skezo](https://github.com/skezo)! - fix: keep a new cast going when a speaker says it has stopped before its first audio

  A speaker can report that it is stopped while it waits for the first audio of a cast. The cast could then end within a second of starting. A room that has just joined now has 5 seconds to start playing before a stop counts.

- [#439](https://github.com/brew-lab/thaumic-cast/pull/439) [`dc4437c`](https://github.com/brew-lab/thaumic-cast/commit/dc4437c72c97b3c9b4f22f0548582ce99e42cddf) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep one volume subscription on a room that joins a cast as it is being subscribed

  A room is listened to for volume in one of two ways: by its own volume while it is in a cast, or by its group's volume otherwise. If a room joined a cast just as its group's volume subscription was being made, that subscription arrived after the cast had cleared it away, so the room was listened to both ways. A room leading a group was put right at the next check of the household, but a room following another kept both for the rest of the cast. The group's volume subscription is now dropped as soon as it arrives if the room has joined a cast in the meantime.

- [#446](https://github.com/brew-lab/thaumic-cast/pull/446) [`f101f9b`](https://github.com/brew-lab/thaumic-cast/commit/f101f9bb009f4127d9493b71febf40d4ebbf5306) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room that lost power join the cast again when it is added

  A room that lost power while it followed a cast could come back standing alone before the cast had let it go. Adding it back then failed with "Regrouped outside the cast", and it stayed out. Adding a room now ends whatever session it has left over and joins it to the cast. Resuming a cast still leaves alone a room someone moved to another group in the Sonos app.

- [#462](https://github.com/brew-lab/thaumic-cast/pull/462) [`02a6173`](https://github.com/brew-lab/thaumic-cast/commit/02a617375ac9a096081d7ea64bff27f2d6881a98) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep a room that is playing when the speaker is late to say so

  A new cast could end after about 5 seconds although the room was playing it, when the speaker's report that it had started came late. When the room leading a cast reports that it has stopped, the speaker is now asked whether it has, and the cast goes on if it is playing.

## 0.1.0

### Minor Changes

- [#361](https://github.com/brew-lab/thaumic-cast/pull/361) [`45b2727`](https://github.com/brew-lab/thaumic-cast/commit/45b27272c2e2e0a1271a2e1e8bab5f09e9513a20) Thanks [@skezo](https://github.com/skezo)! - feat(android): add a speaker by IP address

  For a Wi-Fi where the search does not find the speakers: Settings takes a speaker's IP address, checks that a Sonos speaker answers there, and keeps it on a list. An address can be removed again.

- [#359](https://github.com/brew-lab/thaumic-cast/pull/359) [`a1d4dbd`](https://github.com/brew-lab/thaumic-cast/commit/a1d4dbd1c12b53d490164c0e9447067fc52b2e81) Thanks [@skezo](https://github.com/skezo)! - feat(android): say why the speakers cannot be reached

  When the speakers are out of reach, the app now says why above the rooms: the phone is not using Wi-Fi, no speaker answers, nothing gets back from them, or Sonos UPnP is switched off. It also looks for your rooms as soon as the phone is on another Wi-Fi, where before that could take half a minute.

- [#334](https://github.com/brew-lab/thaumic-cast/pull/334) [`d0a3618`](https://github.com/brew-lab/thaumic-cast/commit/d0a361861d265e1df63c33b436ce473453d1161b) Thanks [@skezo](https://github.com/skezo)! - feat(android): the first Android app, casting the whole phone's audio to Sonos

  Thaumic Cast for Android captures everything the phone plays and streams it to a room, with no computer needed: the streaming engine runs on the phone. Pick a room and tap Cast, or use the Quick Settings tile to cast to the last room. A room starts no louder than 30, moving to another room plays there before the old one stops, and the cast keeps playing with the screen off.

- [#333](https://github.com/brew-lab/thaumic-cast/pull/333) [`6bd03a1`](https://github.com/brew-lab/thaumic-cast/commit/6bd03a17559d9394ef67ccbf04164a3d94961b09) Thanks [@skezo](https://github.com/skezo)! - feat(android): a media card, volume keys, and moving a cast from Android's output switcher

  A cast now shows as a media card with the room's name and a Stop button. The phone's volume keys and the volume panel's slider change the room's Sonos volume, and changes made in the Sonos app show on the phone. The card's output switcher lists the rooms, so you can move a cast to another room without opening the app. A long press on the Quick Settings tile opens the app to choose a room. When the room stops playing the cast, because it started playing something else, another cast took it or the stream ended, the app ends the cast and says why.

- [#341](https://github.com/brew-lab/thaumic-cast/pull/341) [`a567ef7`](https://github.com/brew-lab/thaumic-cast/commit/a567ef71191d820b668de777770a777fe95951aa) Thanks [@skezo](https://github.com/skezo)! - feat(android): one cast can play in several rooms at once

  Tick as many rooms as you like before you cast; the button says how many. While a cast plays, the screen lists its rooms as the extension does. With one room you see its volume. With two or more you get one volume for the whole cast, which moves every room together, and a fold that opens to each room's own volume and a Remove button. Removing a room offers Undo. "Add a room" opens a list of the other rooms to add; each shows "Joining…" until it plays, and the app says when one does not join. If a room you choose shares a Sonos group with rooms you did not choose, the app says it leaves that group until you stop.

  When one room stops playing the cast, for example because someone starts something else on it, the cast carries on in the others and the app says why; the cast ends only when its last room stops. If a room you remove cannot be stopped, the app says it is still playing and keeps it in the cast. The volume keys, the volume panel and the media card move the whole cast. The output switcher shows every room of the cast with its own volume, and tapping another room there plays the cast in that room only. The Quick Settings tile, the notification and the media card name all the rooms, and the tile casts to the last set of rooms.

- [#427](https://github.com/brew-lab/thaumic-cast/pull/427) [`97c7ed9`](https://github.com/brew-lab/thaumic-cast/commit/97c7ed9469d6a05e27ac116c0346beffc664dee3) Thanks [@skezo](https://github.com/skezo)! - feat(android): a short first-run tour of what Android will ask

  The first time the app opens, a short tour explains the local network and microphone permissions before Android asks for them, and can be skipped. Settings can show the tour again, which also helps mend a permission that was refused. After the first cast that plays, the app offers to add its Quick Settings tile, once.

- [#401](https://github.com/brew-lab/thaumic-cast/pull/401) [`8d133d4`](https://github.com/brew-lab/thaumic-cast/commit/8d133d49d5ab81ccb73b6a2a61286d54a13d4cc6) Thanks [@skezo](https://github.com/skezo)! - feat(android): rename and remove saved sets in Settings

  Settings has a Saved sets card listing the sets you saved, each with its room count. Rename changes a set's name in place; a set needs a name. Remove takes a set away at once, and the message that follows offers Undo. With no sets saved, the card says how to make one.

- [#400](https://github.com/brew-lab/thaumic-cast/pull/400) [`d141d4e`](https://github.com/brew-lab/thaumic-cast/commit/d141d4e9dab46dddefdad59a4716137dc302ca75) Thanks [@skezo](https://github.com/skezo)! - feat(android): offer Last cast, saved sets and Everywhere above the rooms

  The rooms list now starts with the sets the extension offers: Last cast (the rooms your last cast ended with), the sets you saved, and Everywhere once there are three rooms. Tap one to choose its rooms. The set that matches your choice reads as pressed, and a set with a room that is not answering says which. With two or more rooms chosen that are not yet a set, "Save these rooms as a set" asks for a name and keeps them as a set. Sets are kept on this phone only. The screen now opens with Last cast's rooms chosen, or a free room when none of them can be found.

- [#360](https://github.com/brew-lab/thaumic-cast/pull/360) [`ce7c2b2`](https://github.com/brew-lab/thaumic-cast/commit/ce7c2b23a46cafd2cfcdcb522082c762b2edbe90) Thanks [@skezo](https://github.com/skezo)! - feat(android): add settings

  Settings, at the top of the main screen, has the level a cast starts no louder than, the speaker head start to raise if one speaker cuts out, and the app's version.

- [#339](https://github.com/brew-lab/thaumic-cast/pull/339) [`1f43113`](https://github.com/brew-lab/thaumic-cast/commit/1f43113a959aeb129eef03cd382594249f5d5973) Thanks [@skezo](https://github.com/skezo)! - feat(android): the cast screen shows the room's volume, with a mute button and a slider

  While a cast plays, the app's screen shows the room's volume line, as the extension does: mute, a slider and the level, which stay in step with the volume keys, the media card and the Sonos app. Changing the level from any of them unmutes a muted room.

- [#351](https://github.com/brew-lab/thaumic-cast/pull/351) [`ded2721`](https://github.com/brew-lab/thaumic-cast/commit/ded2721bc4e1276f5191f50e4be27ab675ddc6fb) Thanks [@skezo](https://github.com/skezo)! - feat(core): a room added to a cast in the Sonos app becomes part of the cast

  Adding a room to a cast's group in the Sonos app always made it play the cast, but Thaumic Cast did not know about it: the room was not listed, had no volume, and if the room the cast started in then left the group, the whole cast ended. Now the room joins the cast. The extension and the Android app list it with its own volume and can remove it, and it carries the cast on if the other rooms leave. When the cast stops, the rooms stay grouped as you left them in the Sonos app.

### Patch Changes

- [#397](https://github.com/brew-lab/thaumic-cast/pull/397) [`4645c0f`](https://github.com/brew-lab/thaumic-cast/commit/4645c0f491bb1af997026348b466361ce33a5c5f) Thanks [@skezo](https://github.com/skezo)! - feat(android): let notices, rooms and the Toast open their own space

  A notice, a room found or lost, the "Looking for rooms" message giving way to the rooms, and the Toast now open or close their own space, so what is around them glides rather than jumps. Rooms found together arrive together, and only the Toast rises. On the live card, a second room joining reshapes the group smoothly, and a room's level fades in when the speaker reports it.

- [#391](https://github.com/brew-lab/thaumic-cast/pull/391) [`9db4ea9`](https://github.com/brew-lab/thaumic-cast/commit/9db4ea9424661748110625ddbebc13bd539d29e5) Thanks [@skezo](https://github.com/skezo)! - fix(android): the screen answers Cast and Stop at once

  Starting and stopping a cast no longer hold up the screen. Stop changes the screen on the next frame, and "Starting…" shows as soon as you allow the capture; setting up and letting go of the capture happens in the background.

- [#422](https://github.com/brew-lab/thaumic-cast/pull/422) [`ac8ab96`](https://github.com/brew-lab/thaumic-cast/commit/ac8ab96ce8ec98a1814290a8744cb292513455c3) Thanks [@skezo](https://github.com/skezo)! - fix(android): name a renamed room anew while it plays the cast

  A room renamed in the Sonos app kept its old name in the notification, the media card, the output switcher and the Quick Settings tile until the cast ended. They now take the new name as soon as the app finds it.

- [#340](https://github.com/brew-lab/thaumic-cast/pull/340) [`b1549e6`](https://github.com/brew-lab/thaumic-cast/commit/b1549e622c3b47e7087996527ce743a37e6b4149) Thanks [@skezo](https://github.com/skezo)! - fix(android): a cast to a room in a Sonos group plays in that room alone, as the extension's does

  The app now asks for a room as the extension does. A room grouped with others in the Sonos app leaves its group while the cast plays and goes back when the cast stops; the other rooms keep what they were playing. The volume line, the volume keys and the media card follow that room's own level.

  Moving the cast to another room now has a short silence while the new room starts the stream afresh, where before the new room played before the old one stopped.

- [#382](https://github.com/brew-lab/thaumic-cast/pull/382) [`74e38a1`](https://github.com/brew-lab/thaumic-cast/commit/74e38a10813d1882d4d92eb42c7060aeb0de7fba) Thanks [@skezo](https://github.com/skezo)! - feat(android): show the Clacks while something is under way

  The eight-shutter Clacks now walks beside the words wherever the app is waiting: a room's "Joining…" badge, "Starting…" while a cast begins, the "Knocking politely…" button while an address is checked, and the search for rooms. With animations removed in Android's settings it fades slowly instead of walking.

- [#386](https://github.com/brew-lab/thaumic-cast/pull/386) [`f1a4420`](https://github.com/brew-lab/thaumic-cast/commit/f1a4420797a63cd4fa7ef8edeb3707d50f627350) Thanks [@skezo](https://github.com/skezo)! - fix(android): size text and controls as in the desktop app

  Text and controls are larger, sized as in the desktop app: buttons, rows and fields are taller, and notices, toasts, settings and volume levels read at the desktop app's text size. The Settings button is larger, level with the title, and Settings no longer draws its own Back button: Android's back gesture or button closes it.

- [#394](https://github.com/brew-lab/thaumic-cast/pull/394) [`fe5f121`](https://github.com/brew-lab/thaumic-cast/commit/fe5f121b93109c3ac738d0b6d84a2f04dd3acd87) Thanks [@skezo](https://github.com/skezo)! - feat(android): fill the screen while no rooms are listed, and name the app in Settings

  While the app is looking for rooms, found none, or cannot reach the speakers, the card that lists the rooms now reaches down to the Cast button, with its message centred in it, rather than leaving half the screen bare. It eases back to the rooms' height when they arrive. Settings now ends with "Thaumic Cast" and its version under it, in place of "About".

- [#395](https://github.com/brew-lab/thaumic-cast/pull/395) [`c629b0a`](https://github.com/brew-lab/thaumic-cast/commit/c629b0aeae8baebd546a346ccdebdca6c9701d38) Thanks [@skezo](https://github.com/skezo)! - feat(android): open and shut the room folds as one movement

  "Add a room" now opens smoothly: its list grows, its chevron turns and the bar with Cancel and "Add {{count}} rooms" slides in, all together, and opening it no longer stutters on its first frame, as the list is ready before it is asked for. The "2 rooms" fold moves the same way. A tick in a checkbox and a switch's thumb now settle like the rest of the app, the thumb with a slight bounce.

- [#417](https://github.com/brew-lab/thaumic-cast/pull/417) [`81afa41`](https://github.com/brew-lab/thaumic-cast/commit/81afa41282e2dc23bfa2d9059edcdb78ae82095e) Thanks [@skezo](https://github.com/skezo)! - fix(android): draw icons as pictures, so the rooms first appear without a stutter

  The first time the app opened, the frame that showed the rooms took about 30 ms longer than the rest while the phone's graphics set up for drawing the icons' outlines. Icons are now drawn once into small pictures and reused, so the rooms appear smoothly.

- [#406](https://github.com/brew-lab/thaumic-cast/pull/406) [`081a7c4`](https://github.com/brew-lab/thaumic-cast/commit/081a7c4c32e95fef32ad080e9eb1d91eecbf9cab) Thanks [@skezo](https://github.com/skezo)! - fix(android): change the live card once when a room joins a one-room cast

  Adding a room to a cast that plays in one room now turns the card into its several-rooms form as the room starts joining, once the add list has closed, in one smooth change: the cast's volume, then the rooms fold with the joining room inside. Before, the joining room first showed beside the playing room, narrowing its volume line, and the card changed again once the room had joined.

- [#390](https://github.com/brew-lab/thaumic-cast/pull/390) [`8ff4551`](https://github.com/brew-lab/thaumic-cast/commit/8ff4551b6b0bf90adeab8c50014d731eed452ce0) Thanks [@skezo](https://github.com/skezo)! - The launcher icon is the purple mark on a pale purple tile.

- [#383](https://github.com/brew-lab/thaumic-cast/pull/383) [`e291a0f`](https://github.com/brew-lab/thaumic-cast/commit/e291a0fa7f34a81874b2be98cc40cf87acf2adc0) Thanks [@skezo](https://github.com/skezo)! - feat(android): tidy the main screen to match the extension
  - Cast and Add now sit in a bar at the bottom of the screen, so they never scroll out of reach. The bar also holds the line about Sonos groups and the message under it.
  - Cast stays greyed out until it can start a cast: when no room is chosen, the rooms cannot be reached, or the Local network permission is missing. It no longer fails with "Choose a room to cast to." after it is pressed.
  - Stop is red with a square, and TalkBack reads it as "Stop casting" and the rooms.
  - Problems reaching the speakers show as a notice at the top. "No reply from the speakers" can be closed with its X.
  - The Local network request is now a notice with an Allow button.
  - The room list says when it is still looking, when no speaker answered, and when the phone cannot reach the speakers at all.
  - A cast that did not start says so above Cast. A cast that ended by itself says why in a message at the bottom, as the extension does, and the message goes when you choose a room or close it.
  - "Kitchen left this cast" with Undo is now that same bottom message.
  - The lines under Stop about a room ("Kitchen did not join", "Kitchen is still playing", "Kitchen left this cast" and why, without naming the room twice) have an X to close them.
  - Settings is a filled button. "Add a room" shows whether its list is open, and its Cancel and Add buttons are in the bottom bar.
  - When adding a speaker by address fails, "Try again" is shown in red.
  - Titles and the words under them are spaced as in the extension: a message's title no longer sits closer to its text than the text's own lines do, and messages and room rows have their full padding.
  - The screen's title now says what it is doing: "Cast to" while you choose rooms, and "Casting", in the app's slowly shifting purple-to-pink, while a cast plays. It stays the same size, so nothing below it moves. The app's name is still on the launcher, the notification and Settings.

- [#387](https://github.com/brew-lab/thaumic-cast/pull/387) [`b8337fe`](https://github.com/brew-lab/thaumic-cast/commit/b8337fe1aecdc4918a8a176817a666d5ac547af6) Thanks [@skezo](https://github.com/skezo)! - feat(android): smoother changes on the main screen and Settings

  Starting a cast no longer moves the screen: Cast shows "Starting…" with the Clacks in place, the rooms hold still, and the cast's controls, Stop among them, appear once a room plays. The title's change between "Cast to" and "Casting", and a button's change of words, now fade one after the other. Settings slides in from the side and back out, and the back gesture lets you peek at the main screen before letting go. With animations turned off in Android's settings, all of these change at once.

- [#426](https://github.com/brew-lab/thaumic-cast/pull/426) [`dbf173c`](https://github.com/brew-lab/thaumic-cast/commit/dbf173ca37406907b8bc45d731c13b370ab94b68) Thanks [@skezo](https://github.com/skezo)! - fix(android): explain each permission before Android asks for it

  The main screen now says why it needs Local network and the microphone before Android asks for them. It no longer asks about notifications: the cast notification shows without them. If you refuse one for good, the screen remembers it and points you to App info to turn it back on. Cancelling the screen-sharing question now says the cast was called off, rather than leaving you with nothing.

- [#425](https://github.com/brew-lab/thaumic-cast/pull/425) [`7bc76e1`](https://github.com/brew-lab/thaumic-cast/commit/7bc76e1a2b18228e603eca6f7572bfbd7441ce6d) Thanks [@skezo](https://github.com/skezo)! - fix(android): reword the phone's own messages about permissions, rooms and a stopped room

  The Local network and microphone messages now say what Android is doing and why, the empty room list says what to check, and a room that stops playing says the reason never arrived. Buttons and labels are unchanged.

- [#388](https://github.com/brew-lab/thaumic-cast/pull/388) [`488f73f`](https://github.com/brew-lab/thaumic-cast/commit/488f73f36204e2491409c49d6744c2dafc239062) Thanks [@skezo](https://github.com/skezo)! - fix(android): fit the phone's screen, large text and TalkBack better
  - The app draws under the status and navigation bars, and the page scrolls away below the status bar instead of under its icons.
  - On a tablet the page stays a phone's width, centred. The app stays upright on phones.
  - At Android's largest text size the "In use" and "Joining…" badges grow with the words instead of cutting them off.
  - The app icon keeps its colours in dark mode, and the notification's Stop button has its square.
  - TalkBack says whether a room is muted, and reads the speaker head start's description with its slider.
  - An IP address is typed left to right in every language.
  - Lists of rooms ("Kitchen and Office") follow the app's language.

- [#420](https://github.com/brew-lab/thaumic-cast/pull/420) [`09c26e0`](https://github.com/brew-lab/thaumic-cast/commit/09c26e0de175868a3d1e2904fadd5ed2b9188478) Thanks [@skezo](https://github.com/skezo)! - fix(android): keep the chosen rooms' names current for the tile and notification

  A room renamed in the Sonos app, or given a new address, only reached the Quick Settings tile, the cast notification and the consent screen once the app's own screen had been opened. The chosen rooms now take their current names and addresses as soon as the app finds the rooms, with or without the screen open.

- [#396](https://github.com/brew-lab/thaumic-cast/pull/396) [`babcd28`](https://github.com/brew-lab/thaumic-cast/commit/babcd2820685c38ce5390793fecdb8f77192b3dd) Thanks [@skezo](https://github.com/skezo)! - fix(android): start each change on the next frame

  A press, the folds, the cast change, a button's words and the Settings swap start moving on the first frame after a tap, not one or two frames later. On a still screen a tap answers about a frame sooner than before.

- [#392](https://github.com/brew-lab/thaumic-cast/pull/392) [`3d6f6fb`](https://github.com/brew-lab/thaumic-cast/commit/3d6f6fb41d4ed0bf955eae3d6c179ac1fc6e9d10) Thanks [@skezo](https://github.com/skezo)! - feat(android): move as one, on springs

  The app moves as one. A press shows the moment a finger lands, even in the room list. Starting and stopping a cast moves the card, title and bar together, and the Cast button's words change with it. Settings slides in from the side, and the back gesture follows the finger. Closing Settings drops the keyboard.

- [#430](https://github.com/brew-lab/thaumic-cast/pull/430) [`aea8d56`](https://github.com/brew-lab/thaumic-cast/commit/aea8d561c6f7954d03a2bf96e00ed792880c3795) Thanks [@skezo](https://github.com/skezo)! - fix(android): lay out the message at the bottom so its words read as one block

  A message at the bottom, such as "Kitchen left this cast" or the offer to add the Quick Settings tile, now shows its button (Undo or "Add the tile") with an outline in the message's own colour. When the words are too long to share a line with it, the button moves to the next line, under the start of the words, so the words get the full width and wrap evenly instead of breaking into three short lines. The info icon and the X stay on the first line at any text size, and every message at the bottom is a little taller, so the button has room.

- [#405](https://github.com/brew-lab/thaumic-cast/pull/405) [`b041896`](https://github.com/brew-lab/thaumic-cast/commit/b041896c4a1e5f195095c2c9e9d6e8e08f19e591) Thanks [@skezo](https://github.com/skezo)! - fix(android): ask to share the entire screen when a cast starts

  On Android 14 and later, starting a cast asked whether to share one app or the entire screen, and chose one app, so each cast needed a change in that dialog. It now asks for the entire screen straight away. Only the phone's sound is cast; nothing on the screen is recorded.

- [#359](https://github.com/brew-lab/thaumic-cast/pull/359) [`550a8b9`](https://github.com/brew-lab/thaumic-cast/commit/550a8b97588e70faae5008bf90301cf352a7cde3) Thanks [@skezo](https://github.com/skezo)! - fix(core): drop the VPN warning as soon as the speakers answer

  After a VPN was switched off, your rooms came back at once, but the warning that nothing was getting back from the speakers could stay for half a minute. It now goes as soon as a speaker answers.

- [#361](https://github.com/brew-lab/thaumic-cast/pull/361) [`82f5c20`](https://github.com/brew-lab/thaumic-cast/commit/82f5c201901501fab974c566e03f65d01d51bace) Thanks [@skezo](https://github.com/skezo)! - fix(core): do not take a cut-off answer for another device

  Adding a speaker by IP address while the network was settling could say the device there was not a Sonos speaker. It now says nothing answered.

- [#399](https://github.com/brew-lab/thaumic-cast/pull/399) [`2618883`](https://github.com/brew-lab/thaumic-cast/commit/2618883794c78e95754985f4b444e08440eb60fb) Thanks [@skezo](https://github.com/skezo)! - feat(ui): every Clacks on screen walks in step

  When two or more Clacks show at once (a room's "Joining…" badge beside "Starting…", or a busy button beside the search for rooms), they now walk together, in step, and one that appears joins the walk where it is rather than starting it again. Each step is a touch slower, 133 ms, so it lands on whole frames at 60, 90 and 120 Hz.

- [#398](https://github.com/brew-lab/thaumic-cast/pull/398) [`cbba272`](https://github.com/brew-lab/thaumic-cast/commit/cbba272cb8aa00e85bc466315666aef093832750) Thanks [@skezo](https://github.com/skezo)! - fix(core): keep rooms in a cast while Sonos is slow to show a regroup

  Sonos can take several seconds to show that a room's group has changed. Three things went wrong while it caught up:
  - A room just added to a cast could be dropped from it, as if someone had moved it out in the Sonos app. When the cast then stopped, the room stayed grouped. A room only leaves the cast now if it reports stopping after it joined. A room that really is taken out of the group in the Sonos app still leaves the cast.
  - Adding a room could fail with "The cast's group has changed" just after the cast's leader left a group. When the added room's view disagrees, the leader is now asked whether it still leads a group, and its answer decides. If the leader does not answer, the added room's view decides as before.
  - Removing the room that leads a cast could end the whole cast. The room that takes over reports stopping for a moment while it switches over, and that report was passed on. It is now held back until the room plays, for up to 5 s. A room that reports stopping in that time and never plays still ends the cast.

  When a room fails to join, the Android app's log now gives the reason.

- [#402](https://github.com/brew-lab/thaumic-cast/pull/402) [`ace2a94`](https://github.com/brew-lab/thaumic-cast/commit/ace2a94c1f233608a2f350cade59ed3473627465) Thanks [@skezo](https://github.com/skezo)! - fix(core): treat a room just put into a group as a follower while Sonos is slow to show it

  When a room is added to a cast, or put back into its group as a cast stops, Sonos can take seconds to show the move, and some speakers lag behind others. A read in that time still showed the room leading a group of its own, so the room was listened to as a group's leader while it really followed another room. What it reported then was its group's playback, and a client could take that for the room's own: removing a cast's leading room could end the whole cast.

  A room just moved is now not taken for a group's leader until a read shows the move, or for up to 5 s. A room that really is taken out of its group in the Sonos app is still followed: at once if a read has already shown the move, else once the 5 s are up.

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

- [#374](https://github.com/brew-lab/thaumic-cast/pull/374) [`237ade1`](https://github.com/brew-lab/thaumic-cast/commit/237ade15419f5f7d1763380140c18e8bb48364b1) Thanks [@skezo](https://github.com/skezo)! - fix(core): never give a cast a second leader when a room is added

  Adding a room to a cast whose speaker had only just come back on could start that room as a second, unsynced copy of the cast. An added room now joins the cast's leader, or the add fails with a message if the leader can't be found.

- [#368](https://github.com/brew-lab/thaumic-cast/pull/368) [`ca8fdfe`](https://github.com/brew-lab/thaumic-cast/commit/ca8fdfe0a0d8eecbfb23fbde5724da5fdf002fde) Thanks [@skezo](https://github.com/skezo)! - fix(core): let a room go that is removed just after the cast changes leader

  Removing a room just after removing the room leading the cast could leave it in the cast, playing. Sonos can show a room where it was for a moment after Thaumic Cast moves it, and the room was then taken for one regrouped in the Sonos app. It now leaves as asked.

- [#356](https://github.com/brew-lab/thaumic-cast/pull/356) [`9214cef`](https://github.com/brew-lab/thaumic-cast/commit/9214cef18d7b022d3c322353be7245d4a001165d) Thanks [@skezo](https://github.com/skezo)! - fix(core): show the rooms as they are right after a start

  Each time Thaumic Cast started, it spent about five seconds looking for speakers before it knew how your rooms were grouped. On a phone, that also happened when you came back from the Sonos app. It now remembers the speakers it saw last and asks them straight away.

- [#364](https://github.com/brew-lab/thaumic-cast/pull/364) [`3084a95`](https://github.com/brew-lab/thaumic-cast/commit/3084a95d11dc11b0822d29bf384c319499c2b766) Thanks [@skezo](https://github.com/skezo)! - fix(core): stop waiting long for a speaker that is switched off

  Casting to a room that was switched off took about 45 seconds to fail, and adding a speaker by an address with nothing at it took about 20. They now take about 8 and 4.

- [#411](https://github.com/brew-lab/thaumic-cast/pull/411) [`6b99139`](https://github.com/brew-lab/thaumic-cast/commit/6b99139e22c2e78fc395ce4ca8f5f768802681ab) Thanks [@skezo](https://github.com/skezo)! - fix(android): compile the app's own code ahead of time

  The app now ships a Baseline Profile for its own code, so Android compiles it ahead of time rather than running it slowly. Opening the app gets quicker once Android has compiled it, usually within the first day after an install or update; installs from an app store compile it straight away.

- [#353](https://github.com/brew-lab/thaumic-cast/pull/353) [`ef91884`](https://github.com/brew-lab/thaumic-cast/commit/ef91884803a94ec5a81ad6bcf361b8edf04bbf52) Thanks [@skezo](https://github.com/skezo)! - fix(core): notice a regroup in the Sonos app while looking for speakers

  Every 30 seconds Thaumic Cast spends about five seconds looking for speakers. If you changed a group in the Sonos app during that time, it only noticed once the search was over, so a room you added took several seconds to show up in the cast. It now notices straight away.

- [#354](https://github.com/brew-lab/thaumic-cast/pull/354) [`b08d0a2`](https://github.com/brew-lab/thaumic-cast/commit/b08d0a2fcc19000b45435c131d9b1f4cc330390e) Thanks [@skezo](https://github.com/skezo)! - fix(core): hear about group changes from a room, not from a Sonos Boost or Bridge

  With a Sonos Boost or Bridge in the house, Thaumic Cast could end up listening to it for group changes. It reports few of them, so a change made in the Sonos app could take up to 35 seconds to show. Thaumic Cast now listens to one of your rooms instead.

- [#377](https://github.com/brew-lab/thaumic-cast/pull/377) [`6e38229`](https://github.com/brew-lab/thaumic-cast/commit/6e3822914b43219cbcc4617c33cdca689e61c171) Thanks [@skezo](https://github.com/skezo)! - fix(core): a cast plays on after the Wi-Fi drops for a moment

  When the phone or computer casting lost its Wi-Fi for a few seconds, the room leading the cast ran out of audio and stopped, and the cast ended, or its other rooms went silent with it. Now that room is started again once the Wi-Fi is back, and the cast carries on in every room. If the Wi-Fi stays off for two minutes, or the room will not start again, the cast ends and says that the network was lost, rather than that the room stopped playing.
