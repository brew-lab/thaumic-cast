---
'@thaumic-cast/android': patch
---

fix(android): a cast to a room in a Sonos group plays in that room alone, as the extension's does

The app now asks for a room as the extension does. A room grouped with others in the Sonos app leaves its group while the cast plays and goes back when the cast stops; the other rooms keep what they were playing. The volume line, the volume keys and the media card follow that room's own level.

Moving the cast to another room now has a short silence while the new room starts the stream afresh, where before the new room played before the old one stopped.
