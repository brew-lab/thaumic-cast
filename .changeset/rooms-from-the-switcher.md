---
'@thaumic-cast/android': minor
---

feat(android): add and remove rooms from the output switcher on Android 14 and later

- The output switcher that opens from the cast's media card can now add a room to the cast or take one out. Tapping another room's name still plays the cast in that room only. The last room cannot be taken out there: stop the cast instead.
- After a room did not join, the app went on saying so even once it had joined on a second try.
- When a cast could not move to another room and you then added a room, the Quick Settings tile and Last cast forgot the rooms that were still playing.
