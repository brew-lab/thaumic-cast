---
'@thaumic-cast/extension': patch
'@thaumic-cast/protocol': patch
---

fix(extension): remember the rooms you add to a cast

- Last cast now keeps the rooms you add while a cast plays, and drops the ones you remove. It used to keep the rooms you had started with.
- When the cast ends, the popup chooses those rooms again, unless another cast has one of them.
- A room that stopped by itself, because someone played something else there, stays in Last cast.
