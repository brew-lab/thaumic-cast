---
'@thaumic-cast/extension': minor
'@thaumic-cast/desktop': patch
'@thaumic-cast/protocol': patch
'@thaumic-cast/ui': patch
---

feat(extension): show what is casting first when several tabs cast

- While other tabs are casting, the popup opens on their casts, with the tab you are on in one short card under them. Press Cast this tab to choose its rooms.
- A room that another tab is casting to now names that cast in the room list.
- The popup now names the rooms a cast affects: "Kitchen leaves its cast." or "Kitchen stops what it is playing." It used to say that the whole cast would end, although it plays on in its other rooms.
- Go to tab now brings the tab's window forward when the tab is in another window.
- Cancel is off while a cast is starting, in the popup and in the desktop app, because it would not stop the cast.
- A double-click now acts on one button only, in the popup and in the desktop app. Its second click could start a cast or tick a room that had just appeared under the pointer.
- When a cast fails to start while Add a room is open, the desktop app now says so.
- The line above Cast now also says that a room stops what it is playing when music in another room starts again.
