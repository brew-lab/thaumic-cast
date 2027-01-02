# Real-extension check

The screenshot harness and the design-system catalogue draw the popup with stubs. This rig
runs what ships: the built extension, unpacked in real Chromium, with its real toolbar popup
(`chrome.action.openPopup()`, at its natural size) and real tab capture, against the real
companion router. Only the speakers are fake: `real_ext_companion` in thaumic-core serves the
crate's fake household (six rooms, Bathroom and Office grouped) and sends the events real
speakers would. Run it for any popup or options change before asking for a review.

## Needs

- Linux with `xvfb-run` (the popup only opens in a headed browser).
- Playwright's Chromium: `bunx playwright install chromium` (branded Chrome no longer loads
  an unpacked extension from the command line). `CHROME=/path/to/chrome` picks another build.
- Nothing listening on 49400 (the companion), 49499 (its control API) or 8765 (the tone page).

## The scripted pass

```sh
apps/extension/real-ext/run.sh
```

It builds the extension and the thaumic-core test binary, then for each run (`RUNS`, by default
`1:light 1.25:dark`, a device scale and a scheme) starts a fresh companion and walks the popup:
onboarding on every step and state (the companion found, not found, given by hand: one block
size, and the main popup's header row, card edges, text edge and bar), the main popup's layout, a
room row's octagon on press and focus, the CastBar's line above Cast in every state (Cast staying put
as its words change, and from the popup's first frame), a row's status taking the place kept for it
(no row moves, nor with the list at its end as other people regroup and play), saving a set,
the toolbar icon (idle and lit, in the light and the dark ink as the offscreen document's scheme
is emulated: the rig watches the worker's `chrome.action.setIcon` calls, since Chrome has no getter
and the toolbar is not in a screenshot), casting (the band bleeding to the card, no Go
to tab on the cast's own tab), adding a grouped room whose first event is lost, a second tab, a
speaker dropping off the network and the Undo Toast, rooms joining slowly beside a room playing
alone (every row's Slider on one start and end), a cast in every room (no Add a room), the next-cast Notice at
the end of Settings (a cast on Bespoke PCM: Smoothing or Keep the tab awake changed brings it, in view
together with the setting, changed back takes it away, Theme never brings it, a reload mid-cast keeps it, the cast stopping takes it away), Settings › Saved sets (rename, Escape, remove, Undo, a long name in Settings and in the popup), and
where focus goes after Cast and Stop (every `focusin` on the way, with one and with two casts), and a Stop
the offscreen document refuses or never answers).
Then the rooms pass (`rooms.mjs`), with every new subscription's first event lost: rooms leave a
cast, come back with Undo and are added again, a second tab takes a room of the first cast, a
grouped room is cast alone, a room does not join a cast (the tab's next cast must know nothing of
it), a room joins late and a room joins before the one added with it (the row of neither may come
back once it leaves, nor the second be in the cast again once the other has joined), and the lead of a group playing music is cast alone, leaving the music
to a room with nothing on record; every cast room must show its level within about a second, a cast
that loses a room must play on in the rest, Stop must put every room back, and "In use" must match
what the household plays. Then Last cast (`lastCastPass` in the same file): a room is added to a cast and
another removed, and the picker must come back with the rooms the cast ended with, in the popup that
saw it all, in one opened after it and in one opened while it ran. Stop must not be followed by where
the cast "plays", and a room the desktop app takes must be unticked. Then the low delay pass
(`low-delay.mjs`), with Low delay turned on in Settings: the choice beside Cast is there and on from the
popup's first frame, a press turns it off, the line above Cast says which, and the popup opened again
remembers it. Two tabs cast at once, one chosen with low delay and one without: the companion's log,
which `run.sh` keeps for it, must say that only the first asked for it, and only that one's tile may have
the bolt. Last, the options page pass (`options.mjs`) at a 1200, 600 and 400 px
window: the sections in the drawing's order, one content column and one scroller, a rule between
items and none under a heading or round a Notice, every row's control on the card's end edge
(Theme's on its line from a 25rem card), Quality two by two from Economical, Start no louder than
first in Finer points, the readouts (Audio's and About's) ruled with every value on the card's end
edge, Bespoke with Advanced open (its rows on one control column, the readout's values on the
Selects' edge), "Enter the address" with nothing saved (the warning Notice keeps its own padding,
its glyph inside it, the section's gap round it), nothing moving when a setting saves, Low delay's
Switch (turning it on chooses it for the next cast, it is free with Video sync on, and it says why
it is disabled in mono), what stops other settings (Video sync and Keep the tab awake under browser-wide capture,
Video sync on a cast that is not PCM, and Browser-wide capture above them and still under the
pointer once switched; Chrome on Windows and its AAC encoder are stood in for), the Toast's bar (0 tall without a Toast, sticky with one, never over focus), Reset all
settings (it asks first in the Dialog, Cancel changes nothing, Reset puts the defaults back and keeps the companion's
address), About's Check for updates (unpacked, it opens the download page; a stand-in store install, its
manifest given an `update_url` and `requestUpdateCheck` answering from a list, says each answer
and offers Restart, never pressed), About's Show again (the onboarding reset and nothing else, the
popup opened on its first step and Skip marking it skipped again; with `openPopup` refused, the
note "Open Thaumic Cast from the toolbar to start.", the toolbar popup on step 1, and the note
gone after Skip) and `#about`. It runs last because once it closes its tab the toolbar popup finds no active window
to open over. After the runs, the lifecycle pass (`lifecycle.mjs`, once, with its own companion):
a page controlled by a service worker with an enforced Connection-Allowlist, as YouTube Music
sends, must still get the content scripts with nothing blocked or logged; the metadata and play
state a page sets must reach the browser's own media session; one press of Next or Previous
track in a cast's popup must send one command and run the page's handler once; a cast's
companion quitting and coming back must log no warnings or errors (only Chromium's own line for each refused
reconnect), and a popup open as it quits must say that it is asking again, and nothing else; a companion that comes back on another port must be found again with the popup shut; and reloading the extension in place (CDP `Extensions.loadUnpacked`, as an update
does) with a tab open must throw nothing when the tab's orphaned content scripts next hear from
the page; and with a second copy of the extension loaded beside it (as a store install beside an
unpacked build), one Next must still run the page's handler once; and with the offscreen document
closed mid-cast the rooms must stop, and Stop must remove the cast with no failure; and with the
companion's process frozen mid-cast and the popup shut, the cast must end, and the popup say so once
the companion answers again; and with the popup open, "Stop all casts" must be told as stopped at the
companion's end, and "Disconnect extensions" and a crash with two tabs casting as a lost connection,
the crash in one Toast that names both casts. Each step is
checked and screenshotted into `real-ext/shots/` (`REALEXT_SHOTS` moves them). It prints PASS or
FAIL per check and exits 1 on any failure. A check on a link that opens a tab reads the address
the tab was opened with, from the browser's own target events, so it needs no network and never
loads the website.

- `VIDEO_SYNC=1` runs the video sync pass below, and only that.
- `SKIP_BUILD=1` reuses `dist/` (the companion binary is always rebuilt, which is quick when
  nothing changed).
- `CARGO_TARGET_DIR` is honoured, for a worktree with its own target directory.

When a review finds something the pass missed, add a check for it to `check.mjs`.

## The video sync pass

```sh
VIDEO_SYNC=1 apps/extension/real-ext/run.sh
```

Run it for any change to video sync or to Low delay, on either side. `video-sync.mjs` casts a film
(`film.html`, its sound and its picture in buffers of their own, as sites play theirs) to two rooms
in one group, where the room that leads comes second by name. That room is a fake speaker that plays
in time: it starts once it holds 415 ms, and at first reports its position 210 ms ahead of the audio,
as a Play:1 does. The film's sound has a note every second and the speaker notes
when it plays one, so what is checked is how late the sound arrives, and not only what the
extension says. Low delay and Video sync are on throughout, and the choice beside Cast says which cast
has low delay. In the one that has it: the popup says "Locking on…" until the companion
has measured the speaker and left out what it holds too much, then "In step"; the page is given one
lead for the whole cast; the sound comes earlier by that lead, and in step it arrives with the
picture; the speaker never runs dry; and Fine-tune starts at 0, while the casts without it keep
theirs. It takes about a minute and a half, since such a speaker is first measured 50 s into the
cast, so it is no part of the default run.

"With the picture" is by the film's own player clock. When a screen really shows a frame, and when a
real speaker is heard after it says so, it cannot tell.

## Exploring by hand

Start the companion, then a long-lived browser, and post snippets to it:

```sh
cargo test -p thaumic-core --lib real_ext_companion -- --ignored --nocapture &
xvfb-run -a node apps/extension/real-ext/drive.mjs &
apps/extension/real-ext/d.sh 'S.tab = await env.audioTab(); S.p = await env.popup(); return S.p.text()'
apps/extension/real-ext/d.sh 'await S.p.clickRoom("Kitchen"); return S.p.shot("kitchen")'
```

A snippet is the body of an async function of `env` (what `lib.launch()` returns: `popup()`,
`options()`, `audioTab()`, `attach()`, the service worker `sw`), `S` (state kept between
snippets) and `lib` (`control()`, `sleep()`, `METRICS`). `FRESH=0` keeps the profile, `SCALE`
sets the device scale and `DPORT` the driver's port.

The household is changed through the companion's control API, for example:

```sh
curl -X POST '127.0.0.1:49499/volume?room=Office&v=20'
curl -X POST '127.0.0.1:49499/regroup?member=Study&coordinator=Kitchen'
curl -X POST '127.0.0.1:49499/vanish?room=Office'        # drops off the network
curl -X POST '127.0.0.1:49499/slow?room=Kitchen&action=SetAVTransportURI&ms=6000'  # 0 undoes it
curl -X POST '127.0.0.1:49499/knobs?initial_rc=0'         # lose each room's first level event
curl -X POST '127.0.0.1:49499/knobs?initial_grc=0&initial_avt=0'  # and its group's, and its transport's
curl -X POST '127.0.0.1:49499/plays_in_time?room=Kitchen'  # what it is cast from now on
curl '127.0.0.1:49499/heard?room=Kitchen'                 # what it holds, and when it played each note
curl 127.0.0.1:49499/state
```

`REALEXT_ROOMS`, `REALEXT_GROUPS` (`Coordinator+Member;...`), `REALEXT_VERSION` and
`REALEXT_APPTYPE=desktop` shape the household and the companion it claims to be.
`REALEXT_LOG=debug` prints the companion's log on stderr.

Chromium plays nothing on this computer: it is started without audio output and without a sound
server, and a tab's sound reaches only the cast. A film needs access to every site for video sync;
`env.allowAllSites()` gives the extension that, as "Allow" in the browser's prompt does.

## What it does not cover

The Windows renderer (font hinting, its scrollbar art), touch, and the desktop app's scrollers.
