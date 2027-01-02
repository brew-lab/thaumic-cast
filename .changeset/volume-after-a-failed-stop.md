---
'@thaumic-cast/core': patch
'@thaumic-cast/android': patch
---

fix(core): show the volume of a room that could not be stopped

If you removed a speaker from a cast in the Android app and it did not stop, it came back into the cast without its volume: its slider did nothing, and the slider for the whole cast showed the wrong level. Its volume and mute now come back with it.
