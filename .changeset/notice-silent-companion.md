---
'@thaumic-cast/extension': patch
---

fix(extension): notice when the desktop app stops answering

If the connection to the desktop app went silent without closing, the extension went on saying it was connected, with an old or empty list of rooms, until its server setting was changed. It now connects again when the app has not answered for 15 to 20 seconds.
