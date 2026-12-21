---
'@thaumic-cast/android': patch
---

fix(android): explain each permission before Android asks for it

The main screen now says why it needs Local network, the microphone and notifications before Android asks for them. If you refuse one for good, the screen remembers it and points you to App info to turn it back on. Cancelling the screen-sharing question now says the cast was called off, rather than leaving you with nothing.
