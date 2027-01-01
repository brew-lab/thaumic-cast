---
'@thaumic-cast/extension': minor
'@thaumic-cast/desktop': minor
'@thaumic-cast/server': minor
'@thaumic-cast/protocol': minor
'@thaumic-cast/ui': minor
'@thaumic-cast/core': minor
---

feat(extension): try casts with less delay

You can now cast with less delay, so that when you watch video, the sound keeps closer to the picture. Turn on Low delay (experimental) in the extension's settings under Finer points, or in the desktop app's settings under Casting. It is off until you do.

There is then a button with a lightning bolt at the end of Cast. While it is filled, the next cast has low delay; press it before you cast music. The line above Cast says it too, and the bolt stays with the cast while it plays. Your last choice is kept.

- The price: speakers cut out more easily when the Wi-Fi stalls, and there may be a short skip or pause in the first minute. The warnings about a speaker about to cut out do not cover these casts.
- It needs a stereo PCM cast, which is what Luxurious sends, and the desktop app or server from this release with clock drift correction on.
- It works together with video sync. The sound is late for about the first minute, until the popup says "In step". Fine-tune is kept apart for low-delay casts and starts at no adjustment.
- It has been tried on a Play:1, a stereo pair, a group and a Playbar. If you try it on something else, tell us how it went.
