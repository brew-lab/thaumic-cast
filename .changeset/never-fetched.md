---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/extension': patch
---

fix(core): say when a speaker never fetched the audio, and why

A firewall or VPN can stop a speaker reaching the computer that sends the audio, although every command to the speaker succeeds. The cast then looked as if it was playing, in silence. It now ends once the speaker has given up, usually within about 10 seconds, and the extension and the desktop app name the room and the usual cause. The log also gives the address and port the speaker must be able to reach.
