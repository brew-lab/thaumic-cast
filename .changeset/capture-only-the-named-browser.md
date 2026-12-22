---
'@thaumic-cast/desktop': patch
'@thaumic-cast/extension': patch
---

fix: browser-wide capture records only the browser that asked for it

The desktop app accepted any program's name for browser-wide capture, and when the program was not running it captured whichever supported browser had started first. It now captures only Chrome, Edge or Brave, and only the one the extension names. Anything else is refused, and the extension says why. An extension too old to name its browser needs updating to use browser-wide capture.
