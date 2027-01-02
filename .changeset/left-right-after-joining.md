---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): drop a room that leaves a cast right after joining it

A room that left a cast within five seconds of joining it could stay listed in the cast for up to half a minute. It now goes within a few seconds.
