---
'@thaumic-cast/android': patch
---

fix(android): keep the chosen rooms' names current for the tile and notification

A room renamed in the Sonos app, or given a new address, only reached the Quick Settings tile, the cast notification and the consent screen once the app's own screen had been opened. The chosen rooms now take their current names and addresses as soon as the app finds the rooms, with or without the screen open.
