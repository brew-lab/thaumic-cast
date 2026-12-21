---
'@thaumic-cast/android': patch
---

fix(android): lay out the message at the bottom so its words read as one block

A message at the bottom, such as "Kitchen left this cast" or the offer to add the Quick Settings tile, now shows its button (Undo or "Add the tile") with an outline in the message's own colour. When the words are too long to share a line with it, the button moves to the next line, under the start of the words, so the words get the full width and wrap evenly instead of breaking into three short lines. The info icon and the X stay on the first line at any text size, and every message at the bottom is a little taller, so the button has room.
