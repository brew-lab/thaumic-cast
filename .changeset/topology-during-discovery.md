---
'@thaumic-cast/android': patch
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): notice a regroup in the Sonos app while looking for speakers

Every 30 seconds Thaumic Cast spends about five seconds looking for speakers. If you changed a group in the Sonos app during that time, it only noticed once the search was over, so a room you added took several seconds to show up in the cast. It now notices straight away.
