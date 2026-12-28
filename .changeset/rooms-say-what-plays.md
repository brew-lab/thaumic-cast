---
'@thaumic-cast/desktop': minor
'@thaumic-cast/extension': minor
'@thaumic-cast/server': patch
'@thaumic-cast/protocol': patch
'@thaumic-cast/core': patch
'@thaumic-cast/ui': patch
---

feat(desktop): show what is casting where

- Each casting room on the Rooms page now shows what plays there: the title, artist and site of a browser's cast, or the name and icon of an app.
- On the Cast page, a room already in use names the cast that has it.
- The popup now names an app that this computer is casting to a room. Browsers on other devices are not told which app it is.
- If you take the only room of a cast, both apps say "The cast in Kitchen ends."
