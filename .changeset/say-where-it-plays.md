---
'@thaumic-cast/extension': minor
'@thaumic-cast/desktop': minor
'@thaumic-cast/android': minor
'@thaumic-cast/protocol': patch
'@thaumic-cast/ui': patch
---

feat(ui): always say above Cast what the cast will do

- Once a room is chosen there is always a line above the Cast button, and above Add. It says "Plays in Kitchen." when there is nothing else to say. The line used to come and go as other people used the speakers, and the button could move just as you pressed it.
- The Android app now warns you when a room will stop what it is playing, and when music in another room will start again from the top.
