---
'@thaumic-cast/android': patch
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): keep the rooms when a search for speakers misses them

Thaumic Cast looks for speakers every half a minute. If one search found no rooms, say because the Wi-Fi dropped for a moment, they all disappeared. It now checks with the speakers it already knows first, and only clears the rooms if none of them answer. A search that finds only some of your speakers no longer makes it forget what the others were doing. After the network has been away, the rooms are back several seconds sooner.
