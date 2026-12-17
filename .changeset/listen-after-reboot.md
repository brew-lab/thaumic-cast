---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): hear from a speaker again after it loses power

A speaker that had been unplugged stopped telling Thaumic Cast anything. If it was the one listened to for group changes, rooms you grouped in the Sonos app could be missed, and a cast could stop. Thaumic Cast now listens to it again once it is back, and to another room while it is gone.
