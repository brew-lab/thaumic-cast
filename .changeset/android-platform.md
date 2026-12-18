---
'@thaumic-cast/android': patch
---

fix(android): fit the phone's screen, large text and TalkBack better

- The app draws under the status and navigation bars, and the page scrolls away below the status bar instead of under its icons.
- On a tablet the page stays a phone's width, centred. The app stays upright on phones.
- At Android's largest text size the "In use" and "Joining…" badges grow with the words instead of cutting them off.
- The app icon keeps its colours in dark mode, and the notification's Stop button has its square.
- TalkBack says whether a room is muted, and reads the speaker head start's description with its slider.
- An IP address is typed left to right in every language.
- Lists of rooms ("Kitchen and Office") follow the app's language.
