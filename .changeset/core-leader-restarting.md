---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): let a room added to a cast wait for a leader that is still starting up

When the room leading a cast has just restarted, other rooms do not list it for a few seconds (13 s on a device test), though it already lists itself as a group of its own, and they refuse to join it in that time. Adding a room to the cast failed with "the cast's group has changed", or the room refused to join with fault 800, and the add had to be tried again by hand until the household settled.

An add now waits, for about 20 s, while the room being added does not list a leader that answers, whatever the leader says of itself, and fails with "The room leading the cast is still starting up" if it is still not listed by then. A room that refuses a join with fault 800 is told again as soon as it lists a leader it had not heard of, or once more after 3 s if it had, within about 8 s. A leader that does not answer, or that was moved into another group, still fails the add at once.
