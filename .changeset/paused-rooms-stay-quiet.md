---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix: keep a paused cast of several rooms quiet when UPnP is switched off

With a cast paused in more than one room, switching Sonos UPnP off could start it playing in one of them. It now
ends in every room and says why, as a cast paused in one room does.
