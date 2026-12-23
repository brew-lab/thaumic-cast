---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix: keep a paused cast paused when its leading room is removed

Removing the room that leads a paused cast started the cast playing in the next room. The other rooms now keep the
cast, paused, until it is played again. If none of them can take it over, it ends without a sound.
