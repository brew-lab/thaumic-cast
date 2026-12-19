---
'@thaumic-cast/android': patch
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
---

feat(ui): every Clacks on screen walks in step

When two or more Clacks show at once (a room's "Joining…" badge beside "Starting…", or a busy button beside the search for rooms), they now walk together, in step, and one that appears joins the walk where it is rather than starting it again. Each step is a touch slower, 133 ms, so it lands on whole frames at 60, 90 and 120 Hz.
