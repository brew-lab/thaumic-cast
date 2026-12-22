---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): start the leading room again if it comes back on the next part of the cast and stays silent

When the phone or computer casting lost its Wi-Fi, the room leading the cast could move on to the next part of the cast, which it could not fetch while the Wi-Fi was off. Once the Wi-Fi was back, it said it was playing but played nothing until it fetched that part by itself, about 4 s later. Those few seconds are the speaker reconnecting, and they stay. A room that never fetched, though, could be left silent with nothing to start it again. Now a room that has not fetched within 8 s is started again from the live edge, and the cast's other rooms come back with it. A room that does fetch by itself is left alone, so it is not interrupted a second time.
