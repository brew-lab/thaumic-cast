---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): remove a cast's leading room without silence in the others

Removing the room that leads a cast left about 0.7 seconds of silence in the rooms that played on. Sonos now hands an uncompressed cast to the next room itself, and it plays on without a stop. If the speakers do not manage it, the cast is started again in the next room, as before.
