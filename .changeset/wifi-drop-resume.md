---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
'@thaumic-cast/extension': patch
'@thaumic-cast/protocol': patch
---

fix(core): a cast plays on after the Wi-Fi drops for a moment

When the phone or computer casting lost its Wi-Fi for a few seconds, the room leading the cast ran out of audio and stopped, and the cast ended, or its other rooms went silent with it. Now that room is started again once the Wi-Fi is back, and the cast carries on in every room. If the Wi-Fi stays off for two minutes, or the room will not start again, the cast ends and says that the network was lost, rather than that the room stopped playing.
