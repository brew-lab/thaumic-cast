---
'@thaumic-cast/extension': patch
---

fix(extension): say so whenever a cast ends by itself

- When the desktop app crashed, or the connection to it dropped, the cast was gone from the popup without a word. The popup now says that the connection was lost, at once or the next time you open it, and until then the toolbar button shows a "!".
- A cast to rooms that play as one group was named with some rooms twice, as in "Cast to Bedroom, Kitchen + Kitchen ended". It is now named as the popup lists it: "Cast to Bedroom + Kitchen ended".
- After you stopped a cast and cast the same tab again, the new cast could still show a room that had not joined the old one, or a note about a room that had left it.
- When several casts ended together, the open popup named only the last of them. It now names them all.
