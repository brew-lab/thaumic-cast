---
'@thaumic-cast/android': patch
---

fix(android): name a renamed room anew while it plays the cast

A room renamed in the Sonos app kept its old name in the notification, the media card, the output switcher and the Quick Settings tile until the cast ended. They now take the new name as soon as the app finds it.
