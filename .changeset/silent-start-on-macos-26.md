---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): bring back the sound of an app that was silent at first on macOS 26

On macOS 26, if you cast an app that was still silent and it stuttered, the cast could stay silent, even once the app played. The desktop app now brings the sound back, as it already did when a cast lost its sound partway through.
