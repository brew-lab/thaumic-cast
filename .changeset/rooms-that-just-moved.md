---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): play in every chosen room when you cast again at once

- When you stopped a cast to several rooms and started it again within a few seconds, a room could stay silent although it was shown as playing. The speakers take a while to tell each other that a room has moved, so each room is now asked itself where it is.
- A room you take off a cast no longer comes back by itself.
- Rooms that were not grouped before a cast are no longer left grouped after it.
- Pressing play in the tab soon after you cast no longer takes out a room that is playing.
