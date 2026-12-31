---
'@thaumic-cast/extension': patch
---

fix(extension): show "No reply from the speakers" again after you dismissed it for another problem

A dismissed "No reply from the speakers" stayed hidden after you changed the server's address, although the new server's speakers did not reply either. It also stayed hidden in a popup that was open while the speakers answered and then went quiet again. Both now show it.
