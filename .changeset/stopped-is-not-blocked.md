---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): stop blaming a firewall when a cast is stopped

Stopping a cast could log that the speaker never requested the stream and that a firewall or VPN was the usual cause, although it had been playing. Only a speaker that was just told to play is now expected to request the stream, and a stop by the companion no longer counts as the speaker giving up.
