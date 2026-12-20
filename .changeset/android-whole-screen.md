---
'@thaumic-cast/android': patch
---

fix(android): ask to share the entire screen when a cast starts

On Android 14 and later, starting a cast asked whether to share one app or the entire screen, and chose one app, so each cast needed a change in that dialog. It now asks for the entire screen straight away. Only the phone's sound is cast; nothing on the screen is recorded.
