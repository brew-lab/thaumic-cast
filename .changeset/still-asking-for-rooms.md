---
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
---

fix(extension,desktop): say no speaker answered only once the search has ended

While the desktop app was still looking for speakers, for 5 to 8 seconds after its first start, the popup and the Rooms page already said that no speaker had answered, and told you to check them. They now say "Asking for rooms…" until the search has ended. The extension's introduction did the same, and it now also names the setting to switch on when the speakers refuse because Sonos UPnP is off. When speakers were found but do not reply, the desktop's Cast page no longer goes on asking, and its Rooms page no longer says that none were found.
