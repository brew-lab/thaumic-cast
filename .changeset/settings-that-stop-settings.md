---
'@thaumic-cast/extension': patch
'@thaumic-cast/desktop': patch
'@thaumic-cast/ui': patch
---

fix: show in Settings when one setting stops another

- **Extension:** Video sync is greyed out, and says why, when it cannot work: with browser-wide capture on, or with a Quality that is not PCM. Browser-wide capture now sits above the settings it switches off.
- **Extension:** the note on Low delay also names speaker monitoring, which it needs as much as clock drift correction.
- **Desktop app:** with Low delay on, Speaker head start says which casts go without it.
- **Desktop app:** Speaker head start is a slider, as on Android, in steps of 250 ms. It is saved when you let go.
- **Desktop app:** Check for updates is a row like the others in About.
- **Both:** About links to the privacy policy.
- "Start no louder than" in the extension is now saved when you let go as well, and not at every step on the way.
