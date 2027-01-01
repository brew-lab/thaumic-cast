---
'@thaumic-cast/extension': patch
---

fix(extension): keep a room that joins late in Last cast, and let one go that you remove twice

- A room that was said not to have joined is part of Last cast once it joins after all, unless you have removed it.
- A room you removed, brought back with Undo and removed again at once stayed listed in the cast, although it had stopped. It now leaves the list both times.
