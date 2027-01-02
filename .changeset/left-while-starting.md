---
'@thaumic-cast/extension': patch
---

fix(extension): keep a room that left a cast out of it while other rooms still start

With several rooms starting or being added at once, one that began to play and then left, or was given other music, was listed in the cast again as soon as the last room had started. If it was playing something else, it stayed listed until the cast ended. It now stays out.
