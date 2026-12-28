---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/server': patch
---

fix(core): refuse oversized messages from a client

The app and the server now close a connection that sends a message larger than 1 MB. One huge message could otherwise use over a gigabyte of memory. Nothing the extension sends comes close to the limit.
