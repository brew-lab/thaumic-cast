---
'@thaumic-cast/android': patch
---

fix(android): keep every room in Last cast when a move fails

If you moved a cast to another room from the output switcher and that room did not join, a room that had stopped by itself was lost from Last cast and from the rooms the Quick Settings tile casts to. Both now keep it.
