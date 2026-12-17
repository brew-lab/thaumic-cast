---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): do not take a cut-off answer for another device

Adding a speaker by IP address while the network was settling could say the device there was not a Sonos speaker. It now says nothing answered.
