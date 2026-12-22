---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): keep every room in a cast that plays for more than six hours

About six hours into a cast to several rooms, a room could be dropped while it was still playing, because the app went by an old report that it had stopped. The app now ignores such old reports.
