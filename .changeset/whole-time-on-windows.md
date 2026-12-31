---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(core): make up for the time that Windows leaves out when an app starts to play

On Windows, when an app or a browser that had been quiet started to play, up to a fifth of a second was missing from the cast. The rooms then had that much less sound in hand, and some time later a small hiccup could stop the sound for a moment. The desktop app now puts silence where the time is missing, so the rooms keep their reserve.
