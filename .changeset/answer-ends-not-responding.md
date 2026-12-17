---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): drop the VPN warning as soon as the speakers answer

After a VPN was switched off, your rooms came back at once, but the warning that nothing was getting back from the speakers could stay for half a minute. It now goes as soon as a speaker answers.
