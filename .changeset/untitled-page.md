---
'@thaumic-cast/extension': patch
'@thaumic-cast/protocol': patch
---

A tab with no title is now shown by its site's name, or as "Untitled page" when that isn't known either, instead of "Unknown Tab". The words now come from the locale file, and `getDisplayTitle` takes them as its second argument.
