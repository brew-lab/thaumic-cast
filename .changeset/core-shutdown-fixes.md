---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): shut down faster, and stop the mDNS browser with discovery

When Thaumic Cast quits, it no longer waits up to 10 s for speakers that don't answer its unsubscribe requests: it gives up after 2 s, and the speakers drop the subscriptions on their own when they expire. Stopping speaker discovery now also stops its mDNS browser, which used to keep a thread running.
