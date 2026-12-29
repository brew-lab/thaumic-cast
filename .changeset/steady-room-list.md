---
'@thaumic-cast/extension': minor
'@thaumic-cast/desktop': minor
'@thaumic-cast/android': minor
'@thaumic-cast/ui': patch
---

feat(ui): keep the room list still, and show whole room names

- The list of rooms no longer jumps when someone else starts or stops playing on a speaker. Each room has a line under its name that is always there. It shows how loud the room is now, and "In use" when something else is playing in it.
- Long room names are no longer cut off after one line. They wrap, up to three lines.
- Once you choose a room, its line also shows the volume the cast will start it at when that is not the volume it has now: "41 → 30". In the extension and the desktop app, the arrow at the end of the row changes it.
- A room in one of your casts says "Casting:" and what is playing. A room that somebody else is casting to now says "In use", like any other music.
