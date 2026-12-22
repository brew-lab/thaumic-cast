---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): let a room moved into another group in the Sonos app leave the cast

A room moved in the Sonos app from a cast straight into another room's group stayed listed in the cast. The speaker sends no report of its own for such a move, and the cast waited for one. The room now leaves the cast once the household's grouping has shown it with the other room twice, and the cast plays on in its other rooms.
