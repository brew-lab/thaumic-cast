---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): notice a leading room that is lost before it starts to play

A cast to several rooms could go silent and never end when its leading room lost power just before it began to play: right after the cast started, or right after Sonos gave it the lead because you took the old leading room out. Another room now takes the cast on, and with no room left the cast ends. It also ends, and says so, when the app loses its network at that moment. And with UPnP off, a room you have just taken out of the group in the Sonos app no longer gets the cast back when the room that took over is lost or removed.
