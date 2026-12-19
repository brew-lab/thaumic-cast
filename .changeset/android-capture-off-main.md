---
'@thaumic-cast/android': patch
---

fix(android): the screen answers Cast and Stop at once

Starting and stopping a cast no longer hold up the screen. Stop changes the screen on the next frame, and "Starting…" shows as soon as you allow the capture; setting up and letting go of the capture happens in the background.
