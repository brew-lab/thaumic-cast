---
'@thaumic-cast/desktop': patch
---

fix(desktop): keep the start level you set for a room you add

When you set a start level for a room in "Add a room", the level was forgotten as the cast ended, so the next cast could start that room quieter than you wanted. The room now comes back with its level, as the rooms you started with do.
