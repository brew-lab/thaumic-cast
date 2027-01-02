---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): play on when the leading room is lost while paused

If the leading room of a cast lost power while the cast was paused, pressing Play in the browser tab did nothing in any room. Another room now takes the cast on and plays it, and with no room left the cast ends and says so. And if you turn UPnP off during a cast and its room can't connect to this computer again, the cast now ends and says so, where before it stayed silent and looked as if it was still playing.
