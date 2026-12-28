---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): stop reading a speaker's reply that is far too large

The apps and the server now give up on a reply larger than 1 MB when they ask a speaker something. Something else on the network that answers in a speaker's place could otherwise make them run out of memory. A real speaker's replies are far smaller.
