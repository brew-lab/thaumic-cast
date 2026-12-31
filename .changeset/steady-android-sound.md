---
'@thaumic-cast/android': patch
'@thaumic-cast/core': patch
---

fix(android): send the sound to your speakers more steadily

Some of the sound could wait inside the phone for a moment before it went on to the speakers. It now goes at once, so a cast has a little more to spare when the Wi-Fi is slow. The app's log now also shows how well the sound reaches each speaker.
