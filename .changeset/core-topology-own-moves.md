---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): treat a room just put into a group as a follower while Sonos is slow to show it

When a room is added to a cast, or put back into its group as a cast stops, Sonos can take seconds to show the move, and some speakers lag behind others. A read in that time still showed the room leading a group of its own, so the room was listened to as a group's leader while it really followed another room. What it reported then was its group's playback, and a client could take that for the room's own: removing a cast's leading room could end the whole cast.

A room just moved is now not taken for a group's leader until a read shows the move, or for up to 5 s. A room that really is taken out of its group in the Sonos app is still followed: at once if a read has already shown the move, else once the 5 s are up.
