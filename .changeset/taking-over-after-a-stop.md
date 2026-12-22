---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): keep a room in the cast when it takes over the lead

When the leading room was taken out of a cast in the Sonos app, the room that took over could be dropped from the cast while it was still playing, because the app went by an old report that it had stopped. The app now ignores reports from before the room was in the cast.
