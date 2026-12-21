---
'@thaumic-cast/android': patch
---

fix(android): explain each permission before Android asks for it

The main screen now says why it needs Local network and the microphone before Android asks for them. It no longer asks about notifications: the cast notification shows without them. If you refuse one for good, the screen remembers it and points you to App info to turn it back on. Cancelling the screen-sharing question now says the cast was called off, rather than leaving you with nothing.
