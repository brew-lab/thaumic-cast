---
'@thaumic-cast/android': patch
---

fix(android): the rooms arrive without a stutter when the app opens

As the app opened, the first frame of the rooms' fade-in could be held up for tens of milliseconds, which showed as a stutter. Buttons at rest are now drawn more simply, which should remove it.
