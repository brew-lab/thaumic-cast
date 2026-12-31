---
'@thaumic-cast/android': patch
---

feat(android): say when a change waits for the next cast

Change Low delay or Speaker head start while a cast plays, and Settings now says that the cast keeps its settings and the change applies from the next one. A new head start used to slip into a cast that was already playing when a room was added or came back from a pause; it now waits as well.
