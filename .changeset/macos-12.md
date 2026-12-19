---
'@thaumic-cast/desktop': patch
---

The desktop app opens on macOS 12 again. Its window needs the web engine from Safari 16.4 or later, and Monterey
reaches it through Safari updates (up to Safari 17.6), so the app now checks the engine itself instead of asking
for macOS 13. A Mac whose Safari has not been updated, on macOS 12 or 13, now shows a page saying to install the
macOS and Safari updates Software Update offers, instead of a window drawn wrong.

On Safari 16, Escape no longer throws an error while a toast is showing.
