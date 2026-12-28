---
'@thaumic-cast/extension': patch
---

fix(extension): find the desktop app again after it goes away

- Opening the popup while the desktop app was restarting could use up the attempts to reconnect before the app was back. Opening the popup no longer costs any attempts.
- When the app came back on a different port, the extension kept trying the old one, and Reconnect did too. It now looks at the other ports: at once when the old one accepts connections but nothing answers there, after the time a restart takes when it refuses them, and when you open the popup after "Connection lost". With two copies of the app on one computer, it goes back to the one it was using if that one returns within a restart's time.
- Pressing Cast while the app did not answer made the extension forget where the app was.
- After a change of the server setting, the extension could go on trying the old server, and connect to it.
