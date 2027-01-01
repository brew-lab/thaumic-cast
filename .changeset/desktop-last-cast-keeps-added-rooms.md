---
'@thaumic-cast/desktop': patch
---

fix(desktop): remember the rooms you add to a cast

- Last cast now keeps the rooms you add while a cast plays, and drops the ones you remove. It used to keep the rooms you had started with, also after a restart.
- A room that did not join is no longer part of Last cast, unless it joins after all.
- A room said not to have joined loses that note once it plays.
