---
'@thaumic-cast/extension': patch
---

fix(extension): make video sync work whichever room leads the group

A cast to several rooms could say "Locking on…" from start to finish, with the sound late. Video sync measured the room that comes first by name, but Sonos can only be measured at the room that leads the group. It now follows that room.
