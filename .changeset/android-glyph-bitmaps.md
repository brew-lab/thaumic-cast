---
'@thaumic-cast/android': patch
---

fix(android): draw icons as pictures, so the rooms first appear without a stutter

The first time the app opened, the frame that showed the rooms took about 30 ms longer than the rest while the phone's graphics set up for drawing the icons' outlines. Icons are now drawn once into small pictures and reused, so the rooms appear smoothly.
