---
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/protocol': patch
'@thaumic-cast/ui': patch
---

fix: show in every part of Settings that a change waits for the next cast

Change a setting while a cast plays, and the line that says it applies from the next cast now stays at the bottom of the window, whichever setting you changed.

- In the extension it used to sit at the top of Audio, often well out of sight. It now speaks up for Video sync and Keep the tab awake as well.
- In the desktop app, Casting now says that its settings are for apps cast from that window. The browser extension has settings of its own.
