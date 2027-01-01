---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): put a room back into its group after a short cast

- When a cast took a room out of a group you had made in the Sonos app and you stopped it soon after, the room could stay by itself. It now goes back to its group: the rooms it left are asked themselves who leads them.
