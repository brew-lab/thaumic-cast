---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): try once more when a speaker refuses to join a cast just started

A room added at the start of a cast, or moved to a new leading speaker when the old one was removed, was sometimes refused by Sonos and left out. It is now asked once more once the leading speaker is playing.
