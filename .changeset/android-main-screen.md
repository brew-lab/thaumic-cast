---
'@thaumic-cast/android': patch
---

feat(android): tidy the main screen to match the extension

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
