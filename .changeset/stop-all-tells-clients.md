---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/protocol': patch
---

fix(core): tell the extension when "Stop all casts" ends its cast

"Stop all casts" cut off every browser extension before it stopped the casts, so the popup could not say what had happened to yours. The extension now stays connected and says that the cast was stopped from the app. It says the same when you quit the app during a cast, and when a cast of the whole browser is stopped before it has begun.
