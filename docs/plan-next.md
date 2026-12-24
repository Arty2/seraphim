# Plan: what's next

Ideas kept for the next versions. Nothing here is built yet unless a section says so. Built
sections were removed (in git history, `docs/archive/plan-next-built.md` at 41ef908).

**Stages (regrouped 2026-12-21: small UI work first, bigger features after):**
1. **Polish** (sections 0 to 0e): UI changes and fixes only, nothing that adds a feature.
   Includes this session's leftovers (0e): the settings window, the widget's frame,
   preview cursors' colours, the stale warning. Built as far as Linux allows (0d's
   fourth pass, 0e); what's left needs a Windows run or the owner's answer.
2. **Updater and larger Show / canvas work** (A, B): the updater (built; checked against
   v0.4.19-beta's real attestation), disconnect grace and log, camera effects, media
   per screen and Sync Settings, the ChArUco pattern (B, all built), the preview cursor's border that follows
   what covers it (0e, built).
3. **Remote control** (section 2). The waiting music is built and has no open questions.

**Next:** [monitor-controls.md](proposals/monitor-controls.md), parts C and D: laptop
brightness, speaker volume, CLI words, then the widget and Table work. A and B (the DDC/CI
guard, steadier readings) are built in v0.5.4.

Fixes that need no design: section 3, what's left of the Rust review (recovery first).

After these: [plan-gaps.md](plan-gaps.md), a draft of what to improve and build next, from a
comparison with QLab, OBS, vMix, TouchDesigner and PowerToys.

Section 0 is agreed with the
owner (2026-12-12) and needs no mockups; the rest are mocked up and agreed before they're
built.

## 0. v0.4.8: UI polish (release 1 of 3)

The polish from the 2026-12-12 review; the fixes from it shipped in v0.4.6–v0.4.7 (timer
colors too). The owner's answers are in each line.

### Show panel
- Masks win over Media and are drawn over Media and the Timer (today they are not).
  Every drawing path already puts the bars last (the screen's picture, the tiles, the
  window order); one cause found and fixed (a new bar color left its windows over the
  rest). If it still shows on Windows, note which: a picture, a video, the timer.
- Media's white ground for a playing video: built (`VideoSpec::white`, set per screen;
  mpv takes `background-color` / `background` over its pipe after starting, Windows'
  player its border color). Check both players on Windows.
- Docked to a display's side, it uses the display's full height and keeps its width:
  built (`placement::snap_to_side`, let go within 8 px of a side of the work area);
  check on Windows that Snap doesn't fight it.
- Pinned (on top), its playback keeps its frame rate: built (a pinned panel counts as
  Seraphim in front; minimized, its screen alone is still captured); check on Windows,
  and whether egui still draws the panel while the main window is minimized.

### Toolbars, canvas, Inspector

CI checks to add with the new work
- Round-trip tests with each saved-struct change.
- Updater (v0.4.9): built, with tests of the hash and attestation refusal (on a real
  attestation), a truncated zip, the swap, the undo and the rollback, in a temp folder
  and with the network faked.

## 0b. Review of 2026-12-16: monitors, canvas, Show panel (partly done)

Done (Linux type-check and clippy only; not run on Windows): the Live button's outline when
lit; FTB with no fill, only its outline and label in the Live colour.
Not built, because the code has no such feature yet: everything about anticipated and
matched monitors and "Remove not connected" (Manage setups). Later passes (0d, 0e) built
the rest.

Owner's notes, to do next session. Not built; check each against the code first.

### Manage setups / monitors
- "Remove not connected" tip: keep just the item, but with the disconnected-monitor
  icon instead of the broken link.
- Anticipated monitors: match the anticipated resolution to the aspect ratio. When one is
  created, adjust the ratio to fit our list of resolutions; add lower ones too (800x600
  and similar); default to around Full HD.
- Physical size (cm/in) is also available for disconnected and anticipated monitors.
- When an anticipated monitor's nickname is still the default, update the inches in it
  when its size changes.
- Once a monitor is matched with an anticipated one, refresh its details from what the
  real monitor reports (size, capabilities, ...).
- Inspector: show the matched indicator below the port and graphics card (there is room,
  so drop the tooltip).

### Canvas
- Keep the Layout button named "Layout" (the earlier idea to rename it to Canvas is dropped).
- The px / cm button is square, the same width as the Panic button.

### Show panel
- The Live button (top right) gets a colored border when active.
- FTB button: no opaque background, only icon/label and border, in the same color as the
  Panic and Blackout buttons (matches the Live color).

## 0c. Second review of 2026-12-16 (partly done)

Done (type-checked and clippy only; not run on Windows): Native Mode below Refresh Rate and
in italics; the Show panel's stop hint; Alt+Enter for Clear Everything; Esc deselects the
monitor with a button focused in the Inspector or Show panel (only a text field keeps it).
Already so: the role above Display. Done with PR #38's merge: measuring (right click), "Matched".
Not started: the other items above. Ctrl+Shift+Enter in the Show panel was read but not
reproduced here; `section_keys` consumes it, so find what takes it first on Windows.

Owner's notes, to do next session. Check each against the code first.

### Inspector / monitors
- Move "Native Mode" below Refresh Rate, and set its label in italics.
- Done: "Matched from" becomes just "Matched".
- The role comes above Scale & Layout.
- Disconnected monitors: the size may start below the circle, as it does for real monitors.
- Esc with the Inspector focused does not unselect the selected monitor.

### Canvas
- Done: measuring happens on right click, not left click.
- Widget mode: disconnected monitors get the widget's dark opaque background, not a
  transparent one.
- Bug: the widget still has a shadow.
- The big pointer (find my mouse) is drawn above every overlay.

### Show panel
- Shortcut hint "Ctrl+Shift+0 stops every sound" becomes "Ctrl+Shift+0 stops" (fits better).
- Ctrl+Shift+Enter doesn't work in the Show panel; also add Alt+Enter for Clear.
- A live camera can't be previewed (looks frozen): fix.
- Media: color the muted icon red only when the selected media has sound.
- Tile preview for Grid is too blurry (no text is fine).
- Tile preview for Check has the same number of squares as the real one (no text is fine).
- Esc with the Show panel focused does not unselect the selected monitor.
- Disconnected monitors appear in the Show panel's monitor dropdown (it has a odd gap of
  padding on the left).
- In the Show panel, a disconnected monitor's square shows the disconnected-monitor icon,
  not the number 0.

## 0d. Third review of 2026-12-16 (partly done)

Done (type-checked and clippy only; not run on Windows): the Settings tab list scrolls above
Reset Defaults when the window is short; the window is taken off topmost after maximize and
restore (`restack` clears the Win32 topmost it set); "Clear All" is "Clear Everything"; the
Panic button uses Carbon `cube-view`. The "Applied when it connects ..." tip is no longer in
the code. Not started: the app icon, thinner tile borders, the copy button's hover, the
panel's width when snapped, its transparency over the widget, the Next / Live buttons.

Owner's notes, to do next session. Check each against the code first.

### App / Settings
- App icon: no background, but a soft shadow halo so it stays visible on light
  backgrounds or a light theme.
- With a short main window, the Settings menu (tabs) overlaps the bottom of the Settings
  frame (screenshot: the tab list runs past the frame, Reset Defaults sits over Shortcuts).
  Make the Settings tabs scrollable when short.
- Bug: maximize, then restore the window, and it turns Always On Top.

### Canvas / Inspector
- Tile borders in the canvas as thin as the monitor number box's border; same for dashed
  borders and the selected monitor's border.
- Inspector copy button: no background on hover.
- Remove the "Applied when it connects ..." tip.

### Show panel
- Snapped to the side of the window, the panel becomes wider; it must not.
- Rename "Clear All" to "Clear Everything".
- (Settled 2026-12-21: leave them as they are.) The top Next / Live buttons meet in the center (the owner's sentence was cut off after
  "like": confirm the intended look).
- The Panic button uses the Cube view icon.

Second pass (type-checked and clippy only; not run on Windows): tile borders and dashed
borders are 1 px (`TILE_BORDER`); the Inspector's copy buttons show no hover background
(`Btn::flat`); a disconnected monitor's number square shows the screen-off icon, not 0, and
it's in the Show panel's monitor dropdown; the muted icon is red only for a video; the
Checkerboard miniature has the screen's own number of squares.
Left, because they need a Windows run to see or reproduce: the find-my-mouse pointer above
every overlay, the widget's shadow, the panel widening when snapped to a side and going
transparent over the widget, the Grid miniature's blur, the live camera preview, the app
icon, the Next / Live buttons (sentence cut off; the owner confirms), the settings-log
warning, snap guides in cm / in, the square px / cm button, best fit in cm, and the widget's
disconnected monitors (the widget draws none today).

Third pass (type-checked, clippy and core tests only; not run on Windows): the Show panel's
Preview and Live buttons are square where they face each other; the widget draws the
profile's disconnected monitors (dashed, opaque dark, screen-off mark, Show square and eye);
the app icon has no background, a soft dark halo instead (`seraphim-app.svg`, the ICO and
PNG rendered from it). Anticipated monitors were also built here a second way
(`anticipated.rs`, Manage Groups → Add Anticipated, Match With); merging PR #38 kept #38's
planned displays and brought over Add Planned Display (Manage Setups), Match With in the
Inspector (staged as `Change::Match`), Physical Size for disconnected displays (a planned
one's also sets its `size_mm`) and the remove-not-connected button
(`Profile::remove_not_connected`, planned ones too). Not brought over: the resolution
following a new physical size, and the Matched line (#38's "Matched from" line stands in).
What was still open here is settled in 0e's last pass, but for the Windows-only visual
ones listed above.

Fourth pass (type-checked, clippy and core tests only; not run on Windows): Find My
Mouse's on-screen arrow puts itself back on top every few ticks, so a restack doesn't
leave it under a blackout or pattern, and the Tabular thumbnails draw the pointers after
the blackout's dimming (the canvas already did); pattern-file miniatures (the Grid) are
made at 480 × 270 and drawn from the nearest of three halved copies (egui's wgpu
renderer makes no mipmaps) instead of stretched up from 136 × 80; the Show panel snapped to a side gets its own width back when Windows' Snap widened it
(`placement::snap_to_side` takes the width; a test reproduces it). The px / cm button is
already a square icon button.

## 0e. Review of 2026-12-20 / 21 (polish; not run on Windows)

Last pass (2026-12-21, type-checked, clippy and core tests only): in cm / in the canvas
fits displays as big as in Pixels (`layout::physical_max_scale`) and dragging shows snap
guides (`layout::aligned`: the aligned edges of both tiles); on a matched display a staged
setting has the matched line's dot. The settings-log warning is right: since the rename
to `[displays]` an old `[monitors]` section isn't read, and is kept in `[unknown]`. The
Main Monitor's scheduled (On) indicator is dropped for now (owner). The Show panel going
transparent over the widget: the pinned widget is topmost and the panel wasn't, so the
see-through widget was drawn over it; the panel now stays above the pinned widget
(`widget_pinned`, `widget_under_panel`; check on Windows).

Done in this session (type-checked and clippy only):
- The widget's border and shadow: hidden by clearing `WS_CAPTION` and `WS_THICKFRAME`
  (`shell::set_frame_shown`), put back on hover. Check it, and edge-resize, on Windows.
- Settings is a window of its own (`show_viewport_immediate`), draggable by its header
  outside the main window, centred on it when it opens. It no longer blocks the main
  window: check what the Settings-open guards in `keys.rs` still cover.
- Debug: the waiting music has its own `[Waiting music]` section, after the warnings.
- Widget: the Show button is first on the left, then Interactive and the frame rate.

Done in the next session (type-checked, clippy and core tests only; not run on Windows):
- `SetWindowPos` on a window that has just closed logs at debug, not as a warning
  (`shell::is_dead_handle`, in `place_below` and `set_topmost`).
- The previews' larger pointer (canvas, widget, Tabular) and Find My Mouse's arrows (on
  the previews and on the screen) take the pointer's colours: the system arrow's picture
  is read (`seraphim_win::pointer`, every 2 s for the previews; kept while Find My Mouse
  blanks the pointer) and its fill and outline found (`seraphim_core::pointer::colours_of`,
  tested); black inside white when they can't be (inverted, one colour).
- Stage 2, done too: with an overlay up on the pointer's screen, the previews' larger
  pointer is edged in the Live colour where the audience sees it and the Preview colour
  where an output window hides it (`SeraphimApp::pointer_seen`: the window under the
  pointer, `shell::window_at`; output windows hide the pointer, blackouts and masks are
  click-through so it shows over them).

Dropped from stage 1 (owner, 2026-12-21): the Noise pattern's intermittent failure; the
ChArUco pattern replaces the work instead.

## A. v0.4.9: the updater (release 2 of 3)

Built (2026-12-14), Linux-checked only; needs checking on Windows with two published
releases (TESTING.md, Updater). As built, where it differs from the first idea:

- Update in the update notice (header popover and Settings → About) downloads the
  release zip from its github.com URL (WinHTTP, redirects followed), checks the SHA-256
  GitHub lists for it, then its build-provenance attestation (`update::attest`, offline,
  Sigstore's keys built in: Fulcio-issued to a GitHub-hosted run of this repository's
  `ci.yml`, the DSSE signature, the statement naming the zip, Rekor's signed entry
  timestamp inside the certificate's ten minutes), then the zip itself
  (`update::unzip`), and stages it in `update\next\`. Each refusal says why. AGENTS.md
  and deny.toml reworded.
- The swap replaces files, not the folder: Seraphim's folder also holds the user's own
  things. `update::install::swap` moves each replaced file to `update\previous\` and the
  new one in, from a journal written first, so an interrupted or unconfirmed swap is
  undone. The running copy does the swap (Windows lets a running exe be renamed),
  starts the new exe and waits; the new copy confirms on its first frame, and the old one
  quits; if the new one exits or doesn't confirm within 60 s, the swap is undone and the
  old copy carries on, saying so. Settings → About offers Go Back to the version kept.
- Always asked: the notice shows the version and its notes, then "Downloaded and
  checked… Install and restart?" with Install and Restart. Never on its own.
- Checked again (2026-12-21) on v0.4.19-beta's real attestation: it verifies, and is
  refused for another hash. GitHub still sends the bundle inline; its `bundle_url` is on
  an Azure blob host the app doesn't contact, so that limit stands.
- Known limits: a newer Rekor log (Ed25519, no signed entry timestamp) or new Fulcio keys
  will be refused until the built-in keys are updated (then update from the page); a
  bundle GitHub serves only by `bundle_url` is refused as missing.

## B. v0.4.10: the larger Show and canvas work (release 3 of 3)

- Built (2026-12-21, not run on Windows): the disconnect grace (`seraphim_core::grace`,
  Settings → General, 3 s) and its log (Settings → Debug); the camera's Effects menu
  (Windows Studio Effects; needs a PC with an NPU to check); media per screen, picture,
  look and playback, and Sync Settings (`app/screen_media.rs`). See status.md.
- **ArUco pattern, replacing the Checkerboard** (built as a ChArUco board, see below) (owner's choice, 2026-12-21): square
  ArUco markers (one dictionary, the id in each) tiled over the screen, for cameras and
  projection mapping to find the screen's corners and cells. Each marker is named as the
  Checkerboard's squares were (row letter and column number, A1, A2 … B1, in the
  seven-segment letters), so a spot can still be found by name. The Checkerboard's
  other job, the black-to-white ramp over the overlap of joined projectors
  ([`blend_ramp`]), moves into the new pattern so it isn't lost. A test: every marker
  decodes back to its id (a decoder in the core tests, or a known-answer table). Settings
  and files that name the Checkerboard read as ArUco (`Pattern::Checkerboard` is
  renamed; its number 06 stays), the Grid's square size is kept for the cell size.
Built as a ChArUco board instead (owner, 2026-12-21: "a charuco board, the markers unique
in every monitor if set to extend, no text"), so the names above are dropped:
`seraphim_core::charuco`, OpenCV's `DICT_4X4_1000`. A chessboard of the Grid's squares in
whole pixels, centred, top-left square black (OpenCV's `CharucoBoard` layout), a marker of
70 % of the square in each white one with whole-pixel modules, ids from the screen's
`Block` in reading order over the white squares. Each screen of the extended desktop gets
an equal share of the 1000 ids, left to right (`SeraphimApp::marker_block`; a duplicate
its source's, a joined pair its leading screen's); squares grow when a screen would need
more. Checked on Linux: core tests decode every marker on five screens with five blocks
and no id twice; OpenCV 4's `CharucoDetector`, given each board's size, lengths and ids,
found every marker and every chessboard corner on rendered 1920×1080, 3840×2160,
1080×1920, 5120×1440 and 800×600 screens (all after a perspective warp and blur too, but
800×600's 322 of 352 corners), corners where the board puts them. `Pattern::Charuco` keeps
number 06; `checkerboard` reads as it. The miniature draws the board's squares and a black
square per marker; `blend_ramp` runs over the overlap as before.

## 1. Waiting music: soundboard button 00 (built)

Built: Ctrl+0 plays and stops it (fading), Stop All is Ctrl+Shift+0, it ducks under cues,
it has its own popup (seed, styles) and its seed is in Settings → Debug. A file `00_…` in
the sounds folder is ignored, so 00 is always the generated music. The earlier open
questions (its key; replacing it by a file) are answered, so nothing is open. How it's
made and its decisions: `docs/archive/plan-show-panel.md` (git history, 41ef908).

## 2. Remote control: the Show panel on another device (first release built)

Built, not yet run on Windows: Devices, Watch and Control, virtual screens, and media, masks
and patterns from a device. Left: Seraphim's folders, links and cameras, and the
media's place and turn from a device; sound on a device
([proposals/remote-control.md](proposals/remote-control.md), "As built").

Worked out in [proposals/remote-control.md](proposals/remote-control.md) (decisions and designs);
the notes below are the starting point it answered.

- A web app that copies the Show panel's look, for a phone or tablet on the same Wi-Fi
  network, so the timer, media, masks and patterns can be run away from the computer.
- A small web server inside Seraphim, built and tested first, before the web app.
- Pairing with a **4-digit PIN**, chosen at random by Seraphim and shown on the
  computer; a device without it gets nothing.
- Opened from a **Devices** button (Carbon's `devices` icon) in the Show panel's title
  bar, left of the display number box (`devices`, in `assets/icons/carbon`): it shows the address to open, a QR code, the PIN,
  and the devices connected (each can be disconnected).
- Open: whether the server runs only while that panel says so (off by default, safer),
  and whether a device can also see the screens' previews.

## 3. Rust review of 2026-12-23: what's left

Found by reading the code with the Rust skills (`.claude/skills/`); still so in v0.5.8's
code on 2026-12-24. None of it has been reproduced, so reproduce each one first where that's
possible. Built since: the UI thread runs on after a freeze report, and an applied setup is
saved in Windows only once it's kept (both in status.md, still to try on Windows).

One change each, in this order.

### Recovery
- **The pointer after a crash** (`win/pattern.rs`, `hide_real_cursor`): Find My Mouse's big
  arrow blanks the system's cursors, and only its normal end or Seraphim's next start puts
  them back. Put them back in the crash filter, its watchdog and the panic hook too, when
  they're hidden. Also check that the arrow wasn't dismissed just before hiding them.
  Check: end each way with the arrow shown, and the pointer is there.
- **Previews after a graphics driver reset** (`win/capture.rs`): the worker makes its `Gpu`
  once, `Msg::Restart` keeps it, and nothing looks for a removed device, so previews
  probably stay dead until a restart. Tell a removed device from other errors, make the
  device and its sessions again, waiting longer between tries, and log it. The joined
  displays' overlap (`win/overlap.rs`) has a device of its own with the same gap.
  Check: Win+Ctrl+Shift+B, and a driver update, with previews on.
- **`seraphim-cli` held up by one client** (`win/control.rs`, `answer`): a client that says
  nothing is let go, but one that never reads its reply holds the only pipe
  (`FlushFileBuffers` waits for ever). Give the reply a time limit.
  Check: a test with a client that sends a request and doesn't read.
- **mpv after a crash** (`win/video.rs`): nothing ties mpv to Seraphim's life. First see on
  Windows whether it stays; if so, put it in a job object that ends with Seraphim.

### Small fixes
- The pipes' clients (`win/control.rs`, `send`; mpv's in `win/video.rs`) open with
  `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`, so whoever serves the pipe can't act
  as the user.
- `win/apply.rs`: `DisplayConfigSetDeviceInfo` gets a pointer to the whole packet, not one
  made from its header field.
- A poisoned lock is handled one way: most places go on with `PoisonError::into_inner`,
  some skip their work without a word (`if let Ok(..) = x.lock()`).
- The remote's `Server::drop` sets `stop` and notifies without the lock, so a waiting
  thread can miss it until its wait ends.
- The updater's staged files and its journal (`core/update/install.rs`) are written with
  plain `fs::write`; a power cut in the middle could leave them cut short. Sync them.

### Long functions, as they're next worked on
No rewrite for its own sake: split one when a change goes there anyway, by area, with
nothing else in that commit. The longest on 2026-12-24, in lines: `dispatch`
(`app/commands.rs`, 1128), `control` (`app/control.rs`, 669), `tiles` (`views/canvas.rs`,
661), `page` (`dialogs/settings.rs`, 646), `new` (`app/mod.rs`, 469). In `logic`
(`app/mod.rs`), add `freeze::doing` steps while there: much of the frame runs under one label.

The app's many `.clone()` calls stay as they are unless a profile shows they cost something.

### Not reviewed yet
Most of the app's views and dialogs, much of core and the CLI, and in `seraphim-win`:
`display`, `winlist`, `shell`, `audio`, `sync_audio`, `camera_effects`, `pointer`, `usage`,
`os`, and what was added after v0.5.2.
