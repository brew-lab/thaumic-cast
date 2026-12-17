---
'@thaumic-cast/android': minor
'@thaumic-cast/core': minor
'@thaumic-cast/desktop': minor
'@thaumic-cast/extension': minor
---

feat(core): a room added to a cast in the Sonos app becomes part of the cast

Adding a room to a cast's group in the Sonos app always made it play the cast, but Thaumic Cast did not know about it: the room was not listed, had no volume, and if the room the cast started in then left the group, the whole cast ended. Now the room joins the cast. The extension and the Android app list it with its own volume and can remove it, and it carries the cast on if the other rooms leave. When the cast stops, the rooms stay grouped as you left them in the Sonos app.
