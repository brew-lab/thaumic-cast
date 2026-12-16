---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): keep watching the speakers when the server starts quickly

If the server bound its port before the speaker monitor started waiting for it, the monitor never started: no topology refreshes and no event subscriptions for that run, so volume and group changes made elsewhere (in the Sonos app, say) never showed. It now notices a bind that already happened.
