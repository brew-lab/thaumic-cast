---
'@thaumic-cast/extension': patch
---

fix(extension): keep the latest volume, mute and rooms while the popup is closed

When the browser paused the extension in the background, the popup could come back with the volume, mute and rooms as they were when the extension connected. It now keeps the latest ones.
