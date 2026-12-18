---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): never give a cast a second leader when a room is added

Adding a room to a cast whose speaker had only just come back on could start that room as a second, unsynced copy of the cast. An added room now joins the cast's leader, or the add fails with a message if the leader can't be found.
