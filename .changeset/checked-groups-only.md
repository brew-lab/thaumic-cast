---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): send the extension only groupings that have been checked

Just after rooms were regrouped, some of them could vanish from the extension for a moment, because it was sent the speakers' first report before the app had checked it. It now gets only the checked list.

Right after a regroup, the speakers can give an unfinished answer about which rooms are together, or none at all. The app now asks again after a few seconds, up to three times, so the room list catches up sooner instead of up to half a minute later.
