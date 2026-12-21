---
'@thaumic-cast/android': patch
---

fix(android): say when a room leaves the cast while the app is out of sight

When a room leaves a cast that carries on, and the app is not on screen, a quiet notification now says so in the same words the cast screen uses. It appears only if notifications are already allowed for the app, which never asks for them. A second room leaving replaces it rather than adding another, tapping it opens the app, and opening the app clears it.
