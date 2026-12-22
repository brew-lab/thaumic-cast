---
'@thaumic-cast/desktop': patch
---

fix(desktop): keep trying to start when no port is free, and say so

The desktop app needs a port from 49400 to 49410. If none was free when it started, it gave up without a word: the port showed as 0, no extension could connect, and only a restart put it right. Windows can reserve those ports for a while around sign-in. The app now tries again every 5 seconds, and says what is wrong until it succeeds.
