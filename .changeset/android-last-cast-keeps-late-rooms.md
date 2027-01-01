---
'@thaumic-cast/android': patch
---

fix(android): remember a room that joins a cast late

A room that was said not to have joined, but played the cast a little later, was missing from Last cast and from the rooms the Quick Settings tile casts to. It now counts as any other room you asked for.
