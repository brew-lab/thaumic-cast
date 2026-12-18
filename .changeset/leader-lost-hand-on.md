---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
'@thaumic-cast/extension': patch
---

fix(core): hand a cast on when its leading speaker stops answering

When the speaker leading a cast to several rooms was unplugged or lost power, the other rooms fell silent and stayed that way. Now another room of the cast takes the lead and carries on, and you are told which room dropped out. Removing a speaker that has stopped answering no longer stalls for a quarter of a minute, and a cast stopped mid-handover is no longer handed to a room.
