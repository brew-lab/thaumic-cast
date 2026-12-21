---
'@thaumic-cast/android': patch
---

fix(android): wait for fresh word on the speakers after the Wi-Fi comes back

When the phone came back to Wi-Fi or moved to another network, the app could briefly say the speakers were not responding or could not be reached, because it went by what it had heard on the network before. It now waits for news from the new network, for up to 10 seconds, before it says anything is wrong.
