---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): no silence when the leading room comes back on the next part of the cast

When the phone or computer casting lost its Wi-Fi, the room leading the cast could move on to the next part of the cast, which it could not fetch while the Wi-Fi was off. Once the Wi-Fi was back, it said it was playing but played nothing for about 4 s, until it fetched again by itself. Now it is started again as soon as it answers, from the live edge, and the cast's other rooms come back with it.
