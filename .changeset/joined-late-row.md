---
'@thaumic-cast/extension': patch
---

fix(extension): let a room that left a cast go from the popup

- A room that was said not to have joined, but played the cast a little later, said "Did not join" again once it left the cast or you removed it. It now goes from the popup like any other room.
- With two rooms added at once, one that joined and then left said "Joining…" again for as long as the other was still joining. It goes at once as well.
