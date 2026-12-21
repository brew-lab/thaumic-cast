---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): put a cast's new leader back when the cast stops just after it took over

When a cast's leading room is removed, another room of the cast takes over and plays the stream. If the cast was stopped within a few seconds of that, Sonos could still show the rooms grouped as they were before, with no group led by the new leader. The room was taken for one regrouped in the Sonos app and left standing alone, instead of going back to the group it was in before the cast.

A room that has just taken over a cast is now known to lead its own group until Sonos shows it, for up to 5 s, as rooms just moved into a group already are. Rooms put back as a cast stops also go to the room that leads their old group now, even when Sonos has not shown that move yet.
