---
'@thaumic-cast/android': patch
---

fix(android): compile the app's own code ahead of time

The app now ships a Baseline Profile for its own code, so Android compiles it ahead of time rather than running it slowly. Opening the app gets quicker and smoother once Android has compiled it, usually within the first day after an install or update; installs from an app store compile it straight away.
