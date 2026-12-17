---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): a cast plays on when its rooms are regrouped in the Sonos app

Taking the room that leads a cast's group out of the group in the Sonos app used to end the whole cast, even though Sonos handed the cast to the room left behind and it kept playing. The same happened when two rooms of a cast swapped which one leads. Now a room that takes over the cast's own stream, or that follows another room of the same cast, is a regroup within the cast: the cast carries on in its rooms with the new grouping. The room that left drops out of the cast, and rooms added later join the room that plays the cast now. The room that takes over is sent all the audio it is behind by, so its sound carries on instead of breaking up. A leader moved into a group outside the cast leaves the cast alone, and the rooms it led carry it on. A room that switches to anything else, such as another app, still leaves the cast as before.
