---
'@thaumic-cast/android': patch
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): show the rooms as they are right after a start

Each time Thaumic Cast started, it spent about five seconds looking for speakers before it knew how your rooms were grouped. On a phone, that also happened when you came back from the Sonos app. It now remembers the speakers it saw last and asks them straight away.
