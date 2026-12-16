---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): stop promptly while a start is still trying a room, and keep a room switched between casts

Stopping a cast while it was still trying to start in a room that doesn't answer (for example one that is unplugged) used to wait for every retry, about 45 s, before the cast's other rooms stopped. The start now gives up after the speaker call already in progress, so a stop waits for at most that one call (up to about 10 s) rather than for every retry. A cast moved straight from one stream to another in the same room is no longer ended by the room's late report of the stream it was taken off. A start for a cast that has already ended no longer changes the room's volume before it is refused.
