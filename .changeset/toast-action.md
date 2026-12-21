---
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
---

fix(ui): give the toast's Undo an outline and put it under long words

A message at the bottom such as "Kitchen left this cast" now shows Undo as an outlined button in the message's own colour, as the buttons in other messages are. When the words are too long to share a line with it, Undo moves to the next line, under the start of the words, instead of squeezing the words into a narrow column. The info icon and the X stay on the first line, and every message at the bottom is a little taller, so the button has room.
