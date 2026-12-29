---
'@thaumic-cast/extension': patch
---

fix(extension): show a room as free as soon as its cast stops

After you pressed Stop, the popup said for about half a second that the room was "In use", and that it would stop what it was playing. That was your own cast, still fading from the speaker. The room now reads as free at once.
