---
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
'@thaumic-cast/protocol': patch
---

fix(desktop): keep a room "In use" from one track to the next

When a speaker went on to its next track, the desktop app's Cast page and the Android app could show its room as free for a moment, and then as in use again. They now wait half a second before they believe it, as the extension does.
