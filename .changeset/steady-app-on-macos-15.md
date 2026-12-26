---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): stop cutting short holes into an app's sound on macOS 15

When an app stuttered while it was being cast, the desktop app reset its capture to bring the sound back. macOS 26 needs that, but macOS 15 recovers without it, and most resets cost another moment of sound there. On macOS 15 it is now reset only if the sound has not recovered after three seconds.
