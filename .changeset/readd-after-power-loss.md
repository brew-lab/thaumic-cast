---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): let a room that lost power join the cast again when it is added

A room that lost power while it followed a cast could come back standing alone before the cast had let it go. Adding it back then failed with "Regrouped outside the cast", and it stayed out. Adding a room now ends whatever session it has left over and joins it to the cast. Resuming a cast still leaves alone a room someone moved to another group in the Sonos app.
