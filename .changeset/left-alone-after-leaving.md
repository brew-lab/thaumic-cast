---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): leave a room alone that has just left the cast

Stopping a cast just after a room had left it could silence what that room was playing, or pull it out of its new group, if the room had joined the cast only seconds before. The app now asks the room where it is first.
