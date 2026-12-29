---
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
'@thaumic-cast/ui': patch
---

fix(ui): make the rooms of a running cast easier to read

- Long room names are shown whole here too, with "Joining…" or "May cut out" in plain words beside them.
- A room that did not join says so once, on the line with Try again, and no longer beside its name as well.
- The heading over the rooms lists their volumes only while the rooms are hidden.
