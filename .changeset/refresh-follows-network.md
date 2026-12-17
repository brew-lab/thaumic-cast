---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): do not wait long for a speaker that has gone

When the first speaker Thaumic Cast asked had been switched off, learning how your rooms are grouped could take ten seconds longer than it should. It now moves on after three.
