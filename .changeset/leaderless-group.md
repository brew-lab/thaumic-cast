---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): keep a cast going when speakers disagree about their group

Removing the room that led a cast could stop the music in every room. It happened when a speaker reported a group with no leader, because the app then lost track of the rooms in it. The app now remembers them, so the cast carries on in the rooms that are left.
