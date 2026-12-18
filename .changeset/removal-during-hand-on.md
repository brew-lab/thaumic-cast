---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): let a room go that is removed just after the cast changes leader

Removing a room just after removing the room leading the cast could leave it in the cast, playing. Sonos can show a room where it was for a moment after Thaumic Cast moves it, and the room was then taken for one regrouped in the Sonos app. It now leaves as asked.
