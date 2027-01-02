---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
'@thaumic-cast/android': patch
---

fix(core): keep playing when the leading room leaves and the speakers' message is lost

With UPnP off, an AAC or MP3 cast to several rooms could go silent when you took its leading room out of the group in the Sonos app. It took a connection fault at that moment: the speakers' message about the change was lost, and the app then either looked up the rooms again first or could not reach the room that had taken over. The cast now plays on in the rooms that are left. So does a PCM cast whose leading room you took out while the app had lost its network.
