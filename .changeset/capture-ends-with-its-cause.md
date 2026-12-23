---
'@thaumic-cast/desktop': patch
---

fix(desktop): end browser-wide capture when Windows stops it, and say why

A browser that runs as administrator cannot be captured. The desktop app now refuses it at once instead of starting a cast that ended a moment later. When Windows' audio service stops during a cast, the cast now ends instead of sending silence for as long as it was left running.
