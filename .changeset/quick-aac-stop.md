---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix: stop AAC and MP3 casts without a ten second wait

Stopping an AAC or MP3 cast could take about 10 seconds, and the next cast had to wait for it. It now stops at once.
