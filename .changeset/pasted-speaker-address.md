---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

refactor(core): read a speaker's typed address in one place

The desktop app's reading of a typed or pasted address now lives in core. The server's speaker API takes a pasted address such as `http://192.168.1.100:1400/` too.
