---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): keep one volume subscription on a room that joins a cast as it is being subscribed

A room is listened to for volume in one of two ways: by its own volume while it is in a cast, or by its group's volume otherwise. If a room joined a cast just as its group's volume subscription was being made, that subscription arrived after the cast had cleared it away, so the room was listened to both ways. A room leading a group was put right at the next check of the household, but a room following another kept both for the rest of the cast. The group's volume subscription is now dropped as soon as it arrives if the room has joined a cast in the meantime.
