---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): keep casts that run side by side out of each other's rooms

A room that left its Sonos group for a cast went back to it when the cast stopped, even if the room it rejoined was by then in another cast, and then played that one. It now stays on its own. A cast stopped while it waited for another to start no longer takes a room from the cast that plays there, and two casts started at the same moment can no longer both take the last place the companion has.
