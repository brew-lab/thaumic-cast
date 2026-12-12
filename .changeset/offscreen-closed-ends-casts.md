---
'@thaumic-cast/extension': patch
---

If the extension's offscreen document closes mid-cast, the popup no longer keeps showing casts that have stopped. The background now hears the document go, ends its casts, marks the companion connection lost and reconnects. Casts restored after a background restart are also ended when no offscreen document is left to hold them.
