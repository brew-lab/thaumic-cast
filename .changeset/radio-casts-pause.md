---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix: treat a paused AAC or MP3 cast as paused, not stopped

Pausing an AAC or MP3 cast in the Sonos app made the extension take its leading room out of the cast, and end the cast
if it was the only room. The cast now stays, paused, until it is played again.
