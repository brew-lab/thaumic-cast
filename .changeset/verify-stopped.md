---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): keep a room that is playing when the speaker is late to say so

A new cast could end after about 5 seconds although the room was playing it, when the speaker's report that it had started came late. When the room leading a cast reports that it has stopped, the speaker is now asked whether it has, and the cast goes on if it is playing.
