---
'@thaumic-cast/core': patch
'@thaumic-cast/protocol': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/extension': patch
'@thaumic-cast/android': patch
---

fix(core): say which room did not answer when a cast cannot start

A cast to a speaker that is switched off, or has just been plugged in, ended with "No speaker began playing". The extension and the Android app now name the room that is not answering, and suggest giving it a minute if it has just been plugged in.
