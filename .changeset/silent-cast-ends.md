---
'@thaumic-cast/extension': patch
---

fix(extension): end a cast when the desktop app stops answering

If the desktop app hung, or its computer dropped off the network, the rooms went quiet but the popup went on listing the cast, for up to two minutes or until you stopped it. The cast now ends when the app has not answered for 30 to 35 seconds, and the popup says why.
