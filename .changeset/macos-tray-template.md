---
'@thaumic-cast/desktop': patch
---

fix(desktop): keep the macOS tray icon a template when it changes

On macOS the menu-bar icon follows light and dark mode again, and shows whether a cast is playing, instead of turning solid purple. Since 0.13.0, changing the icon when a cast starts or stops dropped its template flag, so macOS drew the tinted image in full colour.
