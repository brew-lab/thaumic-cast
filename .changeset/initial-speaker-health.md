---
'@thaumic-cast/extension': patch
---

fix(extension): show the speakers' current health when the extension connects

The extension ignored what the desktop app said about the speakers when it connected. A warning such as "No reply from the speakers" could stay after the app had restarted and found them, and a problem that was already there was not shown until it changed.
