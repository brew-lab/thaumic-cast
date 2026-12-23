---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): move every room the right way when the whole cast's volume changes

Turning a cast of several rooms up could make one room jump and turn another down, if a room's own volume had been changed just before. Sonos shared the change out from the rooms' old volumes. It is now told to look at them again first, so the balance between the rooms is kept.
