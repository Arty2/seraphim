# Mockups for what's planned

HTML sketches for features that aren't built yet. Past designs (the first design, v0.3.0)
were removed: they are in git history (`design/mockups/` at 41ef908). What is built is
what `seraphim.exe --demo --screenshots <dir>` saves. Remove a sketch when its feature ships.

| File | What it is |
|---|---|
| `show.html` | The remote control's screens ([docs/proposals/remote-control.md](../../docs/proposals/remote-control.md)); `node show-render.js <dir>` renders them (Node and Playwright with Chromium). |
| `remote-control-join.html` | The remote's HTTPS and joining: Devices with the QR code and PIN, a phone scanning or typing. Self-contained. |
| `devices.html` | Not decided: how many devices are connected, in the toolbar, and a wireless display's mark. `?s=toolbar` or `?s=wireless` shows one. Self-contained. |
| `virtual-screens.html` | Screens with no monitor, sent to a browser or as NDI ([docs/proposals/virtual-screens.md](../../docs/proposals/virtual-screens.md)). Self-contained. |
| `screen-reset.html` | Blackout, FTB and Clear All in the Show panel ([docs/proposals/screen-reset.md](../../docs/proposals/screen-reset.md)). Self-contained. |
| `screen-settings.html` | Proposal (v0.4.17): settings for a disconnected or anticipated screen applied when it connects, the matched note where DISCONNECTED was, the header mark's click and double-click swapped, and the Match Displays dialog. Self-contained. |
| `anticipated-monitors.html` | [Anticipated monitors](../../docs/proposals/anticipated-monitors.md) (built in v0.4.17): a placeholder on the canvas and in the Inspector, a matched monitor with its dot and note, and the question when more than one fits. Self-contained. |
| `canvas-dimensions.html` | The canvas ruler's diagonal (built in v0.4.17): its rectangle, its length in inches (″) and its size; the base for [anticipated monitors](../../docs/proposals/anticipated-monitors.md). Self-contained. |
| `table-inspector.html` | Built (v0.5.7): the Table view with the Inspector, the panic button at the left of the Audio bar, the displays' small layout over the table's bottom left, Stop above the waiting music, and a last row that adds a planned display (out of Manage Setups). Self-contained and clickable. |
| `projector-power.html` | Projector power over the network: the Inspector's PJLink tab, Standby, Power On on the outline ([docs/proposals/projector-power.md](../../docs/proposals/projector-power.md)). Self-contained. |
| `power-label.html` | Built (v0.5.7): Standby / Power On (PJLink and DDC/CI) as a label and icon, in the Inspector's header in place of the eye and the Show square, and for projectors on the canvas in place of DISCONNECTED. Self-contained. |
| `monitor-controls.html` | DDC/CI turned off for a display, in the Inspector (built in v0.5.4; [docs/proposals/monitor-controls.md](../../docs/proposals/monitor-controls.md)). Self-contained. |
| `video-sync.html` | Built in v0.6.2, to be removed with its release: Play in Sync and subtitles in the Media section, with the displays playing beside it ([docs/proposals/video-sync.md](../../docs/proposals/video-sync.md)). `#s=sync`, `longer`, `next`, `windows` or `picture` shows a state. Self-contained and clickable. |
| `v030-icons.js` | The app's own icons for `show.html`, built by `node v030-icons.build.js`. |
| `CARBON-ICONS-LICENSE` | Apache-2.0 licence for the IBM Carbon icons. |
