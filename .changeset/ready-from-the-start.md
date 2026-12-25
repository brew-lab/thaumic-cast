---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): cast right after a start with Sonos UPnP off

With UPnP switched off in the Sonos app, a cast started just after the app was opened, or from the phone's Quick Settings tile, could fail and say that UPnP is off. The speakers it knows are now found without waiting for a search of the network, so the cast plays.
