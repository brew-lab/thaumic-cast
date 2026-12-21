---
'@thaumic-cast/extension': patch
---

fix(extension): list a room added in the Sonos app while the connection was coming back

A room added to a cast's group in the Sonos app now joins the cast in the extension even when it was added in the few seconds the extension was reconnecting to the desktop app. When the connection is back, the extension compares its casts with the rooms the desktop app holds for them and adds the ones it missed. A room that stopped from the Sonos side and left the cast is not added back.
