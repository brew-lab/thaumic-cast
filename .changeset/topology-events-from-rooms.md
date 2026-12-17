---
'@thaumic-cast/android': patch
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): hear about group changes from a room, not from a Sonos Boost or Bridge

With a Sonos Boost or Bridge in the house, Thaumic Cast could end up listening to it for group changes. It reports few of them, so a change made in the Sonos app could take up to 35 seconds to show. Thaumic Cast now listens to one of your rooms instead.
