---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): keep what you cast out of the log

The log named the title, artist and site of everything you cast, and the track or station of anything else that took over a speaker. It no longer does, unless you set the server's log to debug or trace. An app on your computer is named only when it could not be cast.
