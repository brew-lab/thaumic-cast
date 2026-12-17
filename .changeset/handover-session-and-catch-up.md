---
'@thaumic-cast/android': patch
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
---

fix(android): the cast keeps its media card while Sonos regroups its rooms

When the room leading a cast leaves its group in the Sonos app, Sonos leaves the room that takes over out of its room list for a moment, and the app ended the cast's media card and switcher entry and made new ones. They now stay. They also appear as soon as a cast starts playing, instead of waiting until every speaker in the house is found.

A room that takes over a long way behind, as it can after a pause, is now sent as much audio as is held for it, so it no longer starts close to running dry.
