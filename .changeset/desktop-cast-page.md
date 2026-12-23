---
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
---

fix(ui): keep long names, focus rings and tooltips out of the way

Where an app can be cast, the desktop window opens on a new Cast page, and Settings has a Casting section with "Start no louder than". In a narrow window, the names shown beside the icons on the left no longer cover the icon above, which took the first click on it.

In the extension and the desktop app, a long name in a list or a notice stays inside its box, and the focus rings of "Add a room" and of a cast's title are drawn whole.
