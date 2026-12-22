---
'@thaumic-cast/core': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/android': patch
---

fix(core): keep rooms listed while speakers catch up after a regroup

For a while after rooms are grouped or ungrouped, a speaker can list a group without saying which room leads it. Its rooms no longer disappear from the apps meanwhile, and stopping a cast no longer pulls a room out of a group it has since been moved to.
