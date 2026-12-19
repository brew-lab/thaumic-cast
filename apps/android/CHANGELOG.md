# @thaumic-cast/android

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

- [#360](https://github.com/brew-lab/thaumic-cast/pull/360) [`ce7c2b2`](https://github.com/brew-lab/thaumic-cast/commit/ce7c2b23a46cafd2cfcdcb522082c762b2edbe90) Thanks [@skezo](https://github.com/skezo)! - feat(android): add settings

  Settings, at the top of the main screen, has the level a cast starts no louder than, the speaker head start to raise if one speaker cuts out, and the app's version.

- [#339](https://github.com/brew-lab/thaumic-cast/pull/339) [`1f43113`](https://github.com/brew-lab/thaumic-cast/commit/1f43113a959aeb129eef03cd382594249f5d5973) Thanks [@skezo](https://github.com/skezo)! - feat(android): the cast screen shows the room's volume, with a mute button and a slider

  While a cast plays, the app's screen shows the room's volume line, as the extension does: mute, a slider and the level, which stay in step with the volume keys, the media card and the Sonos app. Changing the level from any of them unmutes a muted room.

- [#351](https://github.com/brew-lab/thaumic-cast/pull/351) [`ded2721`](https://github.com/brew-lab/thaumic-cast/commit/ded2721bc4e1276f5191f50e4be27ab675ddc6fb) Thanks [@skezo](https://github.com/skezo)! - feat(core): a room added to a cast in the Sonos app becomes part of the cast

  Adding a room to a cast's group in the Sonos app always made it play the cast, but Thaumic Cast did not know about it: the room was not listed, had no volume, and if the room the cast started in then left the group, the whole cast ended. Now the room joins the cast. The extension and the Android app list it with its own volume and can remove it, and it carries the cast on if the other rooms leave. When the cast stops, the rooms stay grouped as you left them in the Sonos app.

### Patch Changes

- [#391](https://github.com/brew-lab/thaumic-cast/pull/391) [`9db4ea9`](https://github.com/brew-lab/thaumic-cast/commit/9db4ea9424661748110625ddbebc13bd539d29e5) Thanks [@skezo](https://github.com/skezo)! - fix(android): the screen answers Cast and Stop at once

  Starting and stopping a cast no longer hold up the screen. Stop changes the screen on the next frame, and "Starting…" shows as soon as you allow the capture; setting up and letting go of the capture happens in the background.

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

- [#388](https://github.com/brew-lab/thaumic-cast/pull/388) [`488f73f`](https://github.com/brew-lab/thaumic-cast/commit/488f73f36204e2491409c49d6744c2dafc239062) Thanks [@skezo](https://github.com/skezo)! - fix(android): fit the phone's screen, large text and TalkBack better
  - The app draws under the status and navigation bars, and the page scrolls away below the status bar instead of under its icons.
  - On a tablet the page stays a phone's width, centred. The app stays upright on phones.
  - At Android's largest text size the "In use" and "Joining…" badges grow with the words instead of cutting them off.
  - The app icon keeps its colours in dark mode, and the notification's Stop button has its square.
  - TalkBack says whether a room is muted, and reads the speaker head start's description with its slider.
  - An IP address is typed left to right in every language.
  - Lists of rooms ("Kitchen and Office") follow the app's language.

- [#396](https://github.com/brew-lab/thaumic-cast/pull/396) [`babcd28`](https://github.com/brew-lab/thaumic-cast/commit/babcd2820685c38ce5390793fecdb8f77192b3dd) Thanks [@skezo](https://github.com/skezo)! - fix(android): start each change on the next frame

  The folds, the cast change and a button's words start moving on the frame after a tap, not one frame later.

- [#392](https://github.com/brew-lab/thaumic-cast/pull/392) [`3d6f6fb`](https://github.com/brew-lab/thaumic-cast/commit/3d6f6fb41d4ed0bf955eae3d6c179ac1fc6e9d10) Thanks [@skezo](https://github.com/skezo)! - feat(android): move as one, on springs

  The app moves as one. A press shows the moment a finger lands, even in the room list. Starting and stopping a cast moves the card, title and bar together, and the Cast button's words change with it. Settings slides in from the side, and the back gesture follows the finger. Closing Settings drops the keyboard.

- [#359](https://github.com/brew-lab/thaumic-cast/pull/359) [`550a8b9`](https://github.com/brew-lab/thaumic-cast/commit/550a8b97588e70faae5008bf90301cf352a7cde3) Thanks [@skezo](https://github.com/skezo)! - fix(core): drop the VPN warning as soon as the speakers answer

  After a VPN was switched off, your rooms came back at once, but the warning that nothing was getting back from the speakers could stay for half a minute. It now goes as soon as a speaker answers.

- [#361](https://github.com/brew-lab/thaumic-cast/pull/361) [`82f5c20`](https://github.com/brew-lab/thaumic-cast/commit/82f5c201901501fab974c566e03f65d01d51bace) Thanks [@skezo](https://github.com/skezo)! - fix(core): do not take a cut-off answer for another device

  Adding a speaker by IP address while the network was settling could say the device there was not a Sonos speaker. It now says nothing answered.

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

- [#353](https://github.com/brew-lab/thaumic-cast/pull/353) [`ef91884`](https://github.com/brew-lab/thaumic-cast/commit/ef91884803a94ec5a81ad6bcf361b8edf04bbf52) Thanks [@skezo](https://github.com/skezo)! - fix(core): notice a regroup in the Sonos app while looking for speakers

  Every 30 seconds Thaumic Cast spends about five seconds looking for speakers. If you changed a group in the Sonos app during that time, it only noticed once the search was over, so a room you added took several seconds to show up in the cast. It now notices straight away.

- [#354](https://github.com/brew-lab/thaumic-cast/pull/354) [`b08d0a2`](https://github.com/brew-lab/thaumic-cast/commit/b08d0a2fcc19000b45435c131d9b1f4cc330390e) Thanks [@skezo](https://github.com/skezo)! - fix(core): hear about group changes from a room, not from a Sonos Boost or Bridge

  With a Sonos Boost or Bridge in the house, Thaumic Cast could end up listening to it for group changes. It reports few of them, so a change made in the Sonos app could take up to 35 seconds to show. Thaumic Cast now listens to one of your rooms instead.

- [#377](https://github.com/brew-lab/thaumic-cast/pull/377) [`6e38229`](https://github.com/brew-lab/thaumic-cast/commit/6e3822914b43219cbcc4617c33cdca689e61c171) Thanks [@skezo](https://github.com/skezo)! - fix(core): a cast plays on after the Wi-Fi drops for a moment

  When the phone or computer casting lost its Wi-Fi for a few seconds, the room leading the cast ran out of audio and stopped, and the cast ended, or its other rooms went silent with it. Now that room is started again once the Wi-Fi is back, and the cast carries on in every room. If the Wi-Fi stays off for two minutes, or the room will not start again, the cast ends and says that the network was lost, rather than that the room stopped playing.
