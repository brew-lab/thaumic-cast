---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): stop waiting long for a speaker that is switched off

Casting to a room that was switched off took about 45 seconds to fail, and adding a speaker by an address with nothing at it took about 20. They now take about 8 and 4.
