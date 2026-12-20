---
'@thaumic-cast/android': patch
---

fix(android): compile the app's own code when it is installed

The app now ships a Baseline Profile for its own code, so Android compiles it when the app is installed or updated rather than running it slowly the first few times. Opening the app, especially the first time after an install or update, should be quicker and smoother.
