---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): show a room as free as soon as its cast stops

- A room could go on reading "In use" for a minute or more after you stopped a cast to it, in every app. The speakers were late to say that they had stopped, as they were still trying to reach a Thaumic Cast app that had been closed. Each room is now asked itself once its cast ends.
- The Android app now says goodbye to the speakers as soon as you leave it with no cast running. Android used to take it off the network first.
- An app that closes just as its cast ends now hears the speakers out first. A report that found nobody there held up their reports to every other app.
- An app that ends without a goodbye, in a crash or on a computer that goes to sleep, is forgotten by the speakers after 5 minutes instead of an hour.
