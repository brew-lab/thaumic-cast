---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): show a group's own volume again after a cast with UPnP off

With UPnP switched off, a group could go on showing its leading room's volume as the group's after a cast ended, until the volume was next changed.
