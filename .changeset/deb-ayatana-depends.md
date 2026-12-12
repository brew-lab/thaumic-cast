---
'@thaumic-cast/desktop': patch
---

build(ci): make the Linux `.deb` depend on `libayatana-appindicator3-1`

The release now builds against Ayatana's appindicator and tells the Tauri bundler so, so the `.deb` names the tray library that Debian and Ubuntu actually install, and the AppImage bundles the same one.
