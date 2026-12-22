---
'@thaumic-cast/android': patch
'@thaumic-cast/extension': patch
---

fix: keep a new cast going when a speaker says it has stopped before its first audio

A speaker can report that it is stopped while it waits for the first audio of a cast. The cast could then end within a second of starting. A room that has just joined now has 5 seconds to start playing before a stop counts.
