# Mockups for what's planned

HTML sketches for features that aren't built yet. Past designs (the first design, v0.3.0)
were removed: they are in git history (`design/mockups/` at 41ef908). What is built is
what `seraphim.exe --demo --screenshots <dir>` saves. Remove a sketch when its feature ships.

| File | What it is |
|---|---|
| `show.html` | The remote control's screens ([docs/proposals/remote-control.md](../../docs/proposals/remote-control.md)); `node show-render.js <dir>` renders them (Node and Playwright with Chromium). |
| `remote-control-join.html` | The remote's HTTPS and joining: Devices with the QR code and PIN, a phone scanning or typing. Self-contained. |
| `virtual-screens.html` | Screens with no monitor, sent to a browser or as NDI ([docs/proposals/virtual-screens.md](../../docs/proposals/virtual-screens.md)). Self-contained. |
| `screen-reset.html` | Blackout, FTB and Clear All in the Show panel ([docs/proposals/screen-reset.md](../../docs/proposals/screen-reset.md)). Self-contained. |
| `projector-power.html` | Projector power over the network: the Inspector's Authentication tab, Standby, Power On on the outline ([docs/proposals/projector-power.md](../../docs/proposals/projector-power.md)). Self-contained. |
| `v030-icons.js` | The app's own icons for `show.html`, built by `node v030-icons.build.js`. |
| `CARBON-ICONS-LICENSE` | Apache-2.0 licence for the IBM Carbon icons. |
