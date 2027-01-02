---
'@thaumic-cast/android': patch
---

fix(android): handle a room that could not be stopped

- If you moved a cast to another room and straight back, and the first speaker had not stopped when told to, both rooms kept playing. Now only the room you went back to does.
- A room that was added in the Sonos app, then picked in the output switcher, was missing from Last cast if it later could not be stopped.
