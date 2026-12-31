---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): stop removing sound about six hours into a long cast

A long uncompressed (PCM) cast is sent in parts of about six hours. When the speakers went on to the second part, the app could take a jump in the position they report for extra sound. It then slowly removed that much real sound, and with video sync on the picture went out of step. This could happen with speakers grouped before the cast, and now and then with any speaker while video sync was on.
