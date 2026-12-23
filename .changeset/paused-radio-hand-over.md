---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): keep a paused AAC or MP3 cast when UPnP is off

With UPnP switched off, a paused AAC or MP3 cast ended when its leading room was removed or the connection to its speaker dropped for a moment. It now stays paused, and plays when told to.
