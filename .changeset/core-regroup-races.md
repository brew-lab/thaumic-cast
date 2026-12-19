---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): keep rooms in a cast while Sonos is slow to show a regroup

Sonos can take several seconds to show that a room's group has changed. Three things went wrong while it caught up:

- A room just added to a cast could be dropped from it, as if someone had moved it out in the Sonos app. When the cast then stopped, the room stayed grouped. A room only leaves the cast now if it reports stopping after it joined. A room that really is taken out of the group in the Sonos app still leaves the cast.
- Adding a room could fail with "The cast's group has changed" just after the cast's leader left a group. When the added room's view disagrees, the leader is now asked whether it still leads a group, and its answer decides. If the leader does not answer, the added room's view decides as before.
- Removing the room that leads a cast could end the whole cast. The room that takes over reports stopping for a moment while it switches over, and that report was passed on. It is now held back until the room plays, for up to 5 s. A room that reports stopping in that time and never plays still ends the cast.

When a room fails to join, the Android app's log now gives the reason.
