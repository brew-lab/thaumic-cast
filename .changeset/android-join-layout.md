---
'@thaumic-cast/android': patch
---

fix(android): change the live card once when a room joins a one-room cast

Adding a room to a cast that plays in one room now turns the card into its several-rooms form as the room starts joining, once the add list has closed, in one smooth change: the cast's volume, then the rooms fold with the joining room inside. Before, the joining room first showed beside the playing room, narrowing its volume line, and the card changed again once the room had joined.
