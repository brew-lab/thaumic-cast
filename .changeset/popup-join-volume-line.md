---
'@thaumic-cast/extension': patch
---

fix(extension): change the cast card once when a room joins a one-room cast

Adding a room to a cast playing in one room first showed the joining room's row beside the playing room's, which narrowed the playing room's volume slider, and then, once the room had joined, changed the card again into the main volume line and the rooms list. The card now takes its several-rooms form as soon as the room starts joining, and keeps it if the join fails. Until the new room plays, the main volume line is named by and shows the level of the room already playing.
