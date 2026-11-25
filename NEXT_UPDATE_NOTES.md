# Notes for v0.2.0

Feedback collected 2026-11-24, then checked against the code and settled with the user.
Not implemented yet. Each item gives the decision and, where useful, where the code starts.

- **Version:** everything here ships together as **v0.2.0**: bugs, polish and the new
  features. Close the `v0.1.0 · unreleased` section in `CHANGELOG.md` (date and tag it,
  so it records what's out today as 0.1.x) and open `v0.2.0`.
- **Words:** "Inspector" = the right side panel (Settings / Specs tabs, nickname, Copy).
  "Tray" = the Windows notification-area icon only.
- **How it's built:** architecture, phases, saved data, tests and risks are in
  [`docs/plan-v0.2.0.md`](docs/plan-v0.2.0.md).

---

## Bugs

- [ ] **Always on top (important).** Seraphim stays on top everywhere. Causes:
  - `Settings.ui.pinned` is a single saved setting, shared by the widget and the full window.
  - `keep_above_blackouts` (`app.rs`) makes Seraphim topmost while any blackout is on,
    because blackouts and patterns are `WS_EX_TOPMOST` (`win/overlay.rs`, `win/pattern.rs`).

  **Decision: Pin only in widget mode.**
  - The full window is never topmost.
  - Overlays (blackout, fade, patterns) stop being topmost. Each is placed just below
    Seraphim in z-order (`SetWindowPos` with `hWndInsertAfter` = Seraphim). Repeat that
    whenever Seraphim activates, so Seraphim is always above its own overlays but never
    above other apps.
  - Check that the "always a way out" rules (`minimize_blocked`) still hold.
- [ ] **Screenshots leave Seraphim out.** Win+Shift+S, Snipping Tool, Print Screen and
  screen recorders can't see Seraphim. The cause: every Seraphim window is marked
  `WDA_EXCLUDEFROMCAPTURE` (`shell::exclude_from_capture`, PLAN.md §1), so its own previews
  don't show it inside itself.
  - **Decision:** capture is allowed by default. Add a setting, **Settings → Window & Tray
    → Hide from screen captures**, off by default. It applies live with
    `SetWindowDisplayAffinity(WDA_NONE / WDA_EXCLUDEFROMCAPTURE)`, on the main window
    and widget.
  - With capture allowed, Seraphim's previews would show Seraphim inside itself (an
    endless mirror). Keep today's look by painting the self marker (the outline and ꙮ)
    **opaquely** over its own rect in each preview. The rect is already known
    (`self_rect`), so mask it rather than outline it.
  - **Decision:** overlays (blackout, patterns, the Find My Mouse ring) stay excluded
    from capture, so they appear in neither previews nor screenshots. That's accepted:
    hiding them from previews any other way isn't worth the cost.
  - Update the PLAN.md §1 decision.
- [ ] **Rotation loses position.** Landscape → portrait → landscape without applying leaves
  the monitor elsewhere.
  - Cause: `Staging::set_rotation` → `resolve` moves an overlapping tile with `snap_drop`,
    and that move sticks.
  - Fix: when a target's shape matches its current (unstaged) shape again, put it back at
    its original position if that still fits. Better still, resolve from the user's last
    placed position, not the previously resolved one.
  - Add a test: rotate there and back, and the position is unchanged.
- [ ] **Resolution change leaves a gap.** `Staging::set_mode` keeps the top-left corner, so
  neighbours on the right or below stop touching.
  - **Decision: neighbours follow.** Monitors that touched the moved edge shift with it, as
    Windows Settings reflows, so the arrangement keeps its shape.
  - Same rule for rotation and scale.
  - Add a property test: adjacency is preserved.
- [ ] **Duplicate size on canvas.** A duplicate's box should be as wide as its source on the
  canvas, not wider. `views/canvas.rs`, mirror header box.
- [ ] **Audio in `--demo`.** Volume and mute do nothing in demo mode: there's no audio
  backend. Give the demo a made-up `AudioState` that `SetVolume`, `SetMute` and `SetOutput`
  update, so every control works.
  - Related: the slider is disabled while muted (`views/audio.rs` `slider`). Make dragging
    it unmute and set the level, as in Windows' flyout.
- [ ] **Demo: window positions.** Made-up windows sometimes forget where they were moved,
  or outlines show where no window is (`app/demo.rs`, `core/demo.rs`).
- [ ] **Demo: overlays** don't work in the demo. They should (blackout, patterns, fade),
  shown on the tile previews at least.
- [ ] **Icon artifacts:** a pale dark or black rectangle behind toolbar and title-bar icons
  (minimize, close…). Likely the SVG raster's background or premultiplied alpha
  (`icons.rs`).
- [ ] **Canvas background artifacts:** black, red or white lines between the dots that
  change as the window moves. Likely the repeating dot-grid texture: sampling or
  fractional offsets at 125 / 150 % scaling.
- [ ] **Motion pattern** has a glitch (`win/pattern.rs`).
- [ ] **Inspector tab shift:** switching between Settings and Specs moves the content
  against the panel's left border. The Settings tab seems to have an extra margin.

---

## Widget mode

- [ ] Draw the widget as an outline on the tile previews, like the full window's own
  outline.
- [ ] Pin icon: outline, not filled (add Carbon `pin.svg`).
- [ ] Pin exists only here (see "Always on top").
- [ ] Keep safe space around the widget's buttons so they never cover the previews. This
  sets the widget's minimum size (`WIDGET_MIN`).
- [ ] Add a corner resize handle.
- [ ] Esc twice while Seraphim is focused toggles between widget and full window.
- [ ] Show the FPS control here too (`preview.widget_fps`).
- [ ] When the FPS readout is on (Debug), show the current FPS left of the Pin button.

---

## Inspector (right side panel)

- [ ] **Read-only when the Inspector is closed**, like the widget:
  - Hide Staged, Apply, History and Undo / Redo.
  - Monitors can't be selected or dragged.
  - Interactive window control still works.
- [ ] Keep the subtitle above the bottom edge of the monitor-number square, as on the
  canvas.
- [ ] Inspector and canvas: align the top of the monitor name with the top of the
  number square.
- [ ] Nickname: edit in place, in exactly the nickname's font. Today's input overlaps
  other elements.
- [ ] Copy: no border or outline; only "Copy as Markdown" (drop plain text).
- [ ] Inspector eye button: same size as the overlay button.

---

## Eye button and fades

- [ ] Long press the eye (1 s) fades the monitor to black; long press again fades back.
- [ ] Right margin on the eye button, so it doesn't touch things when monitors sit side by
  side.
- [ ] Eye button's hit area as big as the number square, so hover shows its real size.

---

## Window right-click menu (tile previews)

From top to bottom:

1. Bring to front, Send to back
2. *(separator)*
3. Fullscreen shortcuts: F11, Shift+F5, Ctrl+L, plus custom ones
4. *(separator)*
5. With icons: Restore, Maximize, Minimize, Close (Alt+F4). Grey out Maximize or Restore
   when it doesn't apply.

### Preferred action

- [ ] A checkmark marks the preferred action. Default: Maximize / Restore.
- [ ] Double-clicking a window runs it (today: `winlist::toggle_maximize`).
- [ ] Remembered per app, keyed by executable name (e.g. `POWERPNT.EXE` → Shift+F5).
  No built-in per-app defaults.
  - New saved data → `seraphim.conf` table, or its own file with `schema_version`. Update
    writer, reader and round-trip test together.
- [ ] Settings → Shortcuts: a list to add custom keystrokes to send.
- [ ] **Preferred action on send (new):** an option to run the app's preferred action when
  its window is sent to another monitor (e.g. PowerPoint presents there).

### Other menu changes

- [ ] Constrain the width of all right-click menus.

---

## Monitor-number right-click: Windows menu

- [ ] Only the monitor number gets this menu, not the whole tile. It holds:
  - Bring all here
  - Minimize all
  - Restore all
- [ ] **Window list (new):** below those, list that monitor's windows. Clicking one
  focuses it.

---

## Moving windows

- [ ] **Decision: keep the window's size.** Don't scale it by the screens' size ratio
  (`layout::send_window` does today). Windows' per-monitor DPI handling keeps it looking
  the same size. Shrink only when it wouldn't fit on the target monitor. Update
  `send_window`, `bring_window` and their tests.
- [ ] To another monitor: focus it and bring it to the front.
- [ ] Within one monitor: keep its focus and z-order (`SWP_NOACTIVATE | SWP_NOZORDER`, as
  today).
- [ ] **Windows in profiles (new):** a profile can remember where each app's windows go
  (by executable), and loading it moves them. Already planned as "move windows on
  apply" (status.md), not built.

---

## Undo / Redo and History

- [ ] **Decision: one undo stack.**
  - Every staged edit is a step.
  - **Display edits only.** Show actions (blackout, patterns, media, clock, masks,
    audience marks) are live and toggled directly. Undoing one by accident during a show
    could do harm.
  - Undo and Redo buttons sit left of History (Ctrl+Z / Ctrl+Y).
  - Undoing past an apply stages the setup from before, as History's Undo does today.
- [ ] History shows a divider with the time at each apply.
- [ ] `core/history.rs` changes shape: entries gain staged steps and apply markers. Bump
  `schema_version` (no backward compatibility needed). Add property tests: undo then
  redo is identity.

---

## Find My Mouse (own Settings section)

- [ ] **Decision: independent triggers, any combination.** Today
  `FindMouseSettings.trigger` is a single choice.
  - Shake to locate: on / off, **default on**, with its sensitivity.
  - Double-tap Ctrl: Off / Left / Right.
  - Global shortcut (Ctrl+Shift+L).
  - On the screen: When hidden / Never.
- [ ] Look: just the locating circle with a crosshair. Remove the darker outline and the
  white fill.

---

## Audio

- [ ] Equalizer: it appears soon after sound starts; make it disappear just as soon when
  sound stops. The playback poll is 200 ms (`win/audio.rs`); add a short hold so it
  doesn't flicker, and no more.
- [ ] Mute button shows state:
  - Equalizer while sound plays.
  - Mute icon only when muted.
  - Today's speaker icon otherwise.
- [ ] Remove the round output badge and its cable. Draw a cable only when the output is a
  monitor.
- [ ] No halo around the selected window, the audio cable or the audio button (the
  `highlight` stroke in `views/audio.rs`).
- [ ] Muted is red, not the accent colour. Volume 0 counts as muted.
- [ ] While muted, the mute button is **solid red** (filled background), not just a red
  outline or icon, so it's easy to spot.
- [ ] Unmuting at volume 0 sets the volume to **10 %**, so it's never unmuted but silent.
  This also applies to the volume keys' Mute toggle.
- [ ] Choosing a % in the volume dropdown **ramps** to it rather than jumping (an audio
  fade in or out).
  - Run the ramp on the audio thread as a series of `SetMasterVolumeLevelScalar` steps, so
    the UI never blocks.
  - A new volume command or a drag of the slider cancels a ramp in progress.
  - The slider and the volume keys stay immediate.
- [ ] Volume % dropdown: fixed width (digits shift today because they're proportional;
  use tabular figures or a fixed box). Its open list is as wide as the button.
- [ ] Output dropdown: same.
- [ ] All dropdowns: the open list matches the width of its button.
- [ ] No focus outline on the volume slider, FPS dropdown or profile dropdown.

---

## Overlays and patterns

- [ ] Show the active overlay on the tile preview, and its small square right of the eye
  icon.
- [ ] Pattern picker stays open after a click (it's now a movable window; see "Pattern popup becomes a movable window").
- [ ] Clicking the selected pattern turns it off.
- [ ] Long press a pattern fades it in or out, like the eye.
- [ ] Hide the cursor over a monitor showing a pattern or image.
- [ ] Outline pattern: add a circle. It's a shape check (aspect ratio and geometry), so
  draw a true circle and squares that should look round and square on a correct mode.
- [ ] New: vertical gradient.
- [ ] Recent files: see "Recent media" under Video patterns (images and videos share one list).

### Image section

- [ ] Remove the "Image" label under the preview title and the "No picture chosen" text.
- [ ] Long file names are shortened in the middle, keeping the start, end and extension
  (`my-long-wallp…final-v2.png`).
- [ ] **Decision: fit modes Tile, Stretch, Fit, Cover.** Stretch is new: it fills the
  screen and ignores aspect ratio (`ImageFit` in `core/settings.rs`).
- [ ] Centre each fit icon vertically with its label.
- [ ] Tile from the centre of the screen outwards.

---

## Video patterns (new)

A video plays like an image pattern: MP4 first, and other formats where the engine
supports them.

### Engine

**Decision (changed): mpv first when it's installed, Windows otherwise. Nothing is
bundled, and Seraphim decodes nothing itself.** Built in `seraphim-win/src/video.rs`.

1. **mpv.exe** beside `seraphim.exe` or on PATH, drawing into a child of the output
   window with `--wid` and steered over its JSON control pipe. It plays nearly every
   format, and fits, covers, scales and loops by itself. Started with `--no-config` so
   a user's own mpv settings (on-screen controls, scripts) don't show on stage.
2. **Windows' player** (`MFPlay`, the same API as the soundboard) into the same child
   window. MP4 (H.264/AAC) everywhere; HEVC, VP9/WebM and AV1 with the Store's codec
   extensions. The child window is sized for the fit, and looping is done by Seraphim.
   - Not hard, as long as the video only has to be shown. What *is* hard on Windows'
     side is drawing video into our own texture (`IMFMediaEngine` frame server into
     D3D11): needed only for crossfades and for clocks or masks drawn over a video.
3. **libmpv-2.dll**: dropped. mpv.exe does the same without FFI to a C library.

Notes:
- A file the first engine can't open falls through to the next. If none can play it,
  show a clear message saying which formats need an extension or mpv.
- Licence: mpv is GPL/LGPL, which suits the app's GPL v3. Mention it in the
  third-party notices only if we ever ship it.
- Today pattern windows paint with GDI (`SetDIBitsToDevice`, `win/pattern.rs`). Video
  needs a swap chain on that window. Images and test patterns keep GDI.

### Playback

- [x] Loops by default.
- [x] Muted by default.
- [x] **Long pause:** after 30 s paused, release the decoder and its GPU memory, but keep
  the last frame on screen and remember the position. Play reopens the file and seeks
  back to that position.
- [x] Fit modes: Fit, Cover, Stretch (Tile fits), and the % size.
- [x] A clock or its message over a playing video: drawn in a click-through window over
  it (colour-keyed, hidden from capture), since the video covers the window's own
  drawing. Masks are their own windows and show anyway.
- [x] **Keys on the pattern window while a video shows:**
  - Space plays and pauses.
  - ← → seek (Shift for a bigger step) instead of cycling patterns.
  - Esc still closes.
- [x] Hide the cursor, as for images.

### Controls in the pattern picker's image/video section

- [ ] Thumbnail: a Play / Pause button over it, and a thin scrub bar along its bottom
  edge (click or drag to seek).
- [x] **Loop** and **Mute**: icon-only toggle buttons beside the Choose and Folder
  buttons. Greyed out unless a video is chosen. Sound plays on the Windows default output.

### Recent media (images and videos together)

- [ ] The most recent file shows on top, full width. The 4 before it sit below, in one row,
  as thumbnails.
- [x] A video's thumbnail is a frame from it.
- [ ] New saved list: update its writer, reader and round-trip test together. Store paths
  only; they're personal, so keep them out of Debug.

### Related

- [x] **Images through Windows (WIC)**, with the `image` crate kept for what WIC can't
  (animated WebP/PNG, and as a fallback). Was: instead of the `image` crate. Windows then decodes
  HEIC, AVIF, JPEG XL, TIFF, GIF and camera RAW when their codecs are installed, and the
  app drops a dependency. Same "use the system" idea as video.
- [x] **Animated GIF / WebP / APNG** loop on the screens (no controls yet).
- [ ] **Drop a file on a tile:** drag an image or video from Explorer onto a tile preview
  to show it on that monitor.

---

## Show features (new; borrowed from show-control apps, kept simple)

Seraphim sits between dragging windows by hand and Resolume or TouchDesigner. Each
feature here is one button or one menu item.

### Audience screens

- [ ] **Marking a monitor as Audience** (the screens the audience sees, e.g. a
  projector):
  - Graphical view: double-click its monitor number on the canvas.
  - Tabular view: a new column with a people icon as its header (no text), toggled per
    row.
- [ ] Saved per monitor, by monitor key, and in profiles.
- [ ] An audience monitor's preview gets a red tally border, and its number box a people
  badge.
- [ ] **Warn before dropping a window onto an audience screen.** It's a setting (Settings →
  Window & Tray, or Safety), **off by default**.
- [ ] **Safety net on Apply:** when a staged change would flash or move an audience screen
  (mode, rotation, position, primary, duplicate), Apply asks for a second confirmation.
  This applies in Apply builds.

### Panic button

- [ ] An **eye button at the top left of the canvas** blacks out (fades) every monitor
  at once, or only the audience screens when any are marked. Press it again to bring
  them back.
  - The tooltip says which: "Black out all screens" or "Black out audience screens".
  - Long press fades, as with each monitor's own eye.
  - Seraphim stays above its own overlays (see "Always on top"), so it can always be
    reached.
- [ ] This answers the open "blackout all monitors" shortcut: the global shortcut does the
  same as the panic button.

### Clock and countdown (a new kind of pattern)

- [ ] **Three modes:**
  - **Clock:** the time now, 24-hour.
  - **Countdown from minutes:** e.g. 15:00 counting down.
  - **Countdown to a time:** to a clock time, 24-hour (e.g. 18:30; 24:00 = midnight).
- [ ] **Digit format:**
  - Clock: `HH:MM`, with the colon **blinking** once a second to show seconds passing.
  - Countdown: `MM:SS` under an hour, `H:MM:SS` from an hour up. Within one countdown
    the digits never change size (pick the format at Start).
  - Overtime: `+MM:SS`.
- [ ] **Overtime:** at zero it shows a **+** and keeps counting up (+00:42), in **red**.
- [ ] **Warning in orange**, depending on the countdown's total length:
  - 10 minutes or less: orange from the **2-minute** mark;
  - longer than 10 minutes: orange from the **5-minute** mark.
  - For "countdown to a time", the total length is measured from when it was started.
- [ ] Layout:
  - Numbers are **large**, centred on the screen, in **fixed-width (tabular) digits**, so
    nothing shifts as they change.
  - The **colon** is centred vertically on the digits, not sitting on the baseline.
  - The **+** doesn't move the digits off centre: it hangs to their left.
- [ ] **Message:** a line of text typed in the popup, shown below the numbers. The numbers
  stay in exactly the same place with or without a message.
- [ ] **Control:**
  - **Global shortcuts** (Settings → Shortcuts): start/pause and reset the countdown on the
    pattern window's target monitor. Unset by default.
  - **CLI:** `seraphim-cli timer <monitor> start 15m | to 18:30 | clock | pause | reset |
    message "…" | off` (see "Control from outside").
- [ ] Drawn by the pattern window: a core function renders it, with tests for the
  thresholds and overtime. It's excluded from capture like other patterns. It repaints
  once a second, not every frame.

---

### Pattern popup becomes a movable window

- [ ] **Four sections, top to bottom:**
  1. **Clock / Timer:** mode, minutes or target time, Start / Pause / Reset, message.
  2. **Media:** image or video, fit modes, Loop / Mute, recent files.
  3. **Masks:** letterbox and crop presets (see below).
  4. **Patterns:** colour bars, solids, gradients, grid, outline, motion.
- [ ] **Layers on a screen**, bottom to top:
  - media (or black);
  - clock / countdown;
  - mask.
  - The clock centres in the area the mask leaves visible, not in the whole screen.
  - **A test pattern wins over everything:** while one is on, it covers media, clock and
    mask. Turning it off brings them back as they were.
- [ ] A real floating window that can be dragged around, not a dropdown.
- [ ] **Title:** "Patterns · 2 · Nickname" (the target monitor's number and name).
- [ ] **Follows the selection:** selecting another monitor on the canvas retargets the
  window, and the title updates.
- [ ] **Pin** (an icon-only button in the title) holds the current target, so you can work
  on another monitor while a countdown runs. Unpin to follow the selection again.
- [ ] **Closes only with × or Esc.** It stays open while you switch monitors or work
  elsewhere. This replaces the earlier "close when the mouse leaves" rule for the pattern
  popup. Fit-mode choices just stay in the window.

---

### Masks / letterbox

- [ ] A **Masks** part of the overlay patterns popup: black bars or a crop rectangle
  over a screen. Examples: a 16:9 area on a 16:10 projector, or hiding a strip under a
  bezel.
  - Presets: 16:9, 4:3, 2.39:1, then custom. Drag the edges on the tile to adjust.
  - The mask is a click-through overlay, excluded from capture like the blackout. It can
    sit together with a pattern or video.
  - Saved per monitor and in profiles.

### Crossfade media

- [x] Switching the pattern or image on a screen crossfades instead of cutting (video:
  not yet, see Media below).
- [ ] **One fade time for every fade**, in Settings, default **1 s**. It covers the eye's
  long press, a pattern's long press, the panic button, crossfades, and patterns coming
  and going. A click is instant; a long press fades.
- [ ] The same fade is used to bring patterns in and out, and for fade-to-black, so all
  transitions look alike.

### What the operator sees on the tiles

- [ ] Overlays are excluded from capture, so the previews can't see them. **Decision:
  Seraphim draws the same layers onto each tile itself:**
  - blackout;
  - mask bars;
  - the clock, with live digits and colour;
  - the active pattern;
  - the media's thumbnail, or the video's current frame.
- [ ] The canvas, the widget and Tabular thumbnails then match the real screens. Reuse
  the core render functions at tile size.

### Restore after restart or crash

- [ ] **Decision: everything comes back.** On each screen:
  - audience marks;
  - masks;
  - blackouts;
  - pattern;
  - media, with its position, loop and mute;
  - clock or countdown: timers carry on as if the app never stopped, so a countdown
    started 10 minutes ago shows 10 minutes less.
- [ ] Save that state to a new file, `show.json` (with `schema_version`, written with
  `write_atomic`). Save it on change, not per frame.
- [ ] Read it back at start, after monitors are enumerated. A monitor that's missing has
  its layers kept for when it returns.
- [ ] Crash reports and Debug leave out file paths and messages.

### Control from outside (no network)

- [ ] **`seraphim-cli` acts on the running app** through the existing single-instance
  window (`win/instance.rs`, a message-only window). No sockets, so the
  network rule holds. Commands:
  - `blackout <monitor|all|audience> [on|off|toggle]`;
  - `pattern <monitor> <name|file> [--fit …]` and `pattern <monitor> off`;
  - `profile load <name>`;
  - `audience <monitor> [on|off]`;
  - `timer <monitor> start 15m | to 18:30 | clock | pause | reset | message "…" | off`.
- [ ] Exit codes as today. If Seraphim isn't running: exit 3, "not found".
- [ ] This lets a Stream Deck, AutoHotkey or any launcher drive it.
- [ ] Today the CLI never changes anything (architecture.md). Update that contract:
  - it still never changes displays or writes files;
  - it only asks the running app to act, and the app applies its usual rules.

---

## Hardware and shortcuts (new)

- [ ] **Brightness and contrast writes (DDC/CI):** today these are read-only (planned M4).
  Inspector sliders change the monitor live; writes go through the DDC worker, debounced
  to ~10 Hz.
- [ ] **Global shortcuts for blackout:**
  - blackout the monitor under the pointer;
  - blackout all monitors (or only the audience screens): the panic button's action.
- [ ] **`seraphim-cli`:** read-only output for the new saved data (per-app preferred
  actions, recent media), in the JSON contract.

---

## Testing

- [ ] Add a v0.2.0 section to `TESTING.md`, to run on Windows. It covers:
  - z-order with blackouts, patterns and Pin (widget only);
  - moving windows across monitors with different DPI (size kept);
  - staging rotation and resolution there and back (position kept, neighbours follow);
  - audio: unmute from 0 % goes to 10 %, the volume ramp, the solid red muted button, and
    demo audio;
  - video on each engine: MP4 through Media Foundation, one format only mpv plays, loop,
    mute, seek, long pause and resume position, and CPU/GPU use while paused;
  - Find My Mouse with every trigger combination;
  - Win+Shift+S and Print Screen capture Seraphim by default, the setting hides it, and previews show no endless mirror.

---

## Identify

- [ ] Graphics stay top left. Next to the number, show nickname and model.
- [ ] A border around the monitor's edge, in the Identify colour.

---

## Canvas text

- [ ] Halo (text stroke) in the canvas background colour behind specs text, titles and
  subtitles, so they stay readable over previews.

---

## Frame rate

- [ ] **Decision: "30 (adaptive)" becomes the default, adapting in two ways:**
  - Background: drops to 1 fps when unfocused, covered or hidden. This is today's
    `preview.background` rule.
  - Content: per monitor, slides towards 1 fps while the screen is still. Capture already
    reports changed regions, so stillness is free to detect.
- [ ] Plain 30 and 60 stay as fixed choices.
- [ ] Debug: show the current FPS next to CPU and RAM.

---

## Tray icon menu

- [ ] Add: Minimize, Toggle widget, Settings…

---

## Settings window

- [ ] Much larger section headers with a border, so sections stand apart.
- [ ] Left pane: a top border matching its bottom one.
- [ ] **About** is the first pane. It gets:
  - a Check for updates button (`win/update.rs`);
  - the changelog in a scrollable area.
- [ ] Find My Mouse gets its own section.
- [ ] Shortcuts: custom keystrokes for the window menu.

---

## Changelog

- [ ] The version number opens Settings → About, with no background on hover. The changelog
  modal goes away (or at least scrolls).
- [ ] Bullets hang in the margin, so wrapped lines align with the text.

---

## General UI

- [ ] Hand cursor over every button (`widgets.rs` `Btn`).
- [ ] Bottom bar warnings aren't selectable.
- [ ] **Apply when not built:** in builds without the `apply` feature, Apply is just
  greyed out, the same as "nothing to apply" (`views/bottom_bar.rs`, `can_apply`). Give
  it a different look:
  - a **dashed border**, at normal strength, so it's clearly a different state from
    "disabled for now";
  - it's still not clickable;
  - the tooltip stays as it is (`apply-off-tip`), explaining it isn't in this build.
  - With changes staged, it keeps the dashed look. Only the count shows they exist.

---

## Not chosen this round (ideas to revisit)

- Global shortcut: send the active window to the next monitor.
- Blackout at a dim level (50 / 80 / 100 %), not only black.
- Tray menu: profiles submenu.
- Identify on hover over a monitor number.

- Scenes (a profile plus what each screen shows, recalled with keys 1–9).
- Freeze frame (hold a screen's picture while changing things behind it).
- Show a live copy of screen A (or one window) on screen B.
- Media playlist per screen.
- MIDI controller mapping.
- Show lock (only show controls usable).

---

# Future development (after v0.2.0)

## Join two monitors into one (question, with an answer)

**Wanted:** treat two identical monitors (or two projectors whose edges are blended in
hardware) as one screen. Windows could sit across both, maximize across both, and the
pair could be joined and split again easily. A thin dashed line, in inverted colours,
would mark the seam as a reminder that it's two screens.

**How easy:** Windows has no public API for an app to make two displays one. The real
version lives in the graphics driver: NVIDIA Mosaic / Surround and AMD Eyefinity. Those
turn the pair into one display that Windows, the taskbar and every app see as one.
Seraphim could:

1. **Detect and offer it** (medium). Spot a spanned display from its size and EDID, and
   link to the vendor's own setup. Seraphim can't switch it on itself: NVAPI and ADL are
   vendor SDKs, closed, and not something to bundle.
2. **Fake the span for windows** (medium, practical). A "Join" command on two touching,
   same-height monitors gives a joined pair that Seraphim treats as one:
   - "Maximize" in the window menu sets the window to the union of both rectangles;
   - "Bring all here" and the Windows menu work on the pair;
   - the canvas draws one tile with a seam;
   - patterns, clocks and masks cover both.

   Windows itself still sees two monitors: its own maximize button and Snap stay
   per-monitor, and the taskbar stays on one. Splitting just forgets the pair. Saved in
   `show.json` (or profiles), by monitor keys.
3. **The seam line**: a click-through overlay strip (like a mask bar), 1–2 px, dashed,
   drawn the way Seraphim's own outline is drawn on the tile previews: each dash black
   or white, whichever stands out from what's under it (`previews::light_under_self`
   does this from the capture), with a 1 px shadow in the other colour. On the canvas
   the seam is drawn the same way over the joined tile. (A true per-pixel inversion
   isn't possible from an overlay window: Windows gives layered windows no blend modes.
   The contrast-picked dash looks the same on any picture.)
   - Off by default for projectors (the audience would see it); a toggle on the joined
     tile's menu, and always shown on the canvas.
4. **Overlap, for two projectors that blend.** When the blending happens in the
   projectors (edge blending), each projector shows the same strip of picture at the
   shared edge, so the joined screen is *narrower* than the two side by side:
   - Set on the joined pair: **Overlap**, in pixels or as a percentage of both screens
     together: of the two screens' combined width (or height, for a stacked pair). Two
     1920 px projectors with a 384 px overlap: 10 % (384 of 3840). A field that takes
     numbers only, like the picture's % size. 0 is a plain join. Typical blends are
     5–12 % of the pair.
   - The joined screen's rectangle is the union minus the overlap; each half's content
     is offset so the overlapping strip shows the same pixels on both projectors. For
     windows (option 2) that means a window spanning the pair is drawn twice in the
     strip, which only the projectors' blend makes look right; maximize uses the joined
     width.
   - Patterns, pictures, videos, clocks and masks are drawn once for the joined width
     and split into the two halves with the overlap repeated: one output window per
     projector, each showing its slice. Video plays as two players started together
     (mpv: two `--video-crop`/`--video-pan` instances), or later from one decoder into
     both windows once video goes through our own texture.
   - A **blend check pattern**: a grid, crosshair and a ramp running across the overlap,
     so the projectionist can line up and tune the hardware blend.
   - Seraphim does no software blending (the user's case: the projectors do it). A soft
     edge (gamma-correct alpha ramps on each half) could come later for projectors
     without hardware blending; it needs the composited output windows.
   - The arrangement on Windows stays as it is (two monitors side by side, no overlap):
     Windows has no overlapping displays. The overlap lives only in Seraphim's joined
     screen.
   - Saved with the join (by both monitor keys) as `overlap_px`; the percentage is shown
     from it and the two screens' combined size. Its writer, reader and round-trip test change together.

Recommendation: build 2, 3 and 4 (a week or so, all in Seraphim's existing pieces: output
windows, overlays, the canvas), and mention 1 in the help.

**Built (v0.2.1):** 2, 3 and 4, saved in profiles only, set in the Inspector's new MODE
section (Duplicate, Join With, Overlap, Seam Line). The seam line on the screens is plain
white and black dashes rather than picked from the capture. Not built yet: video across a
join (two synced players), Motion across a join, and option 1 (detecting Mosaic /
Eyefinity).

## Automated testing on Windows (question, with an answer)

**Wanted:** instead of going through TESTING.md by hand, a Windows script that drives
Seraphim through `seraphim-cli` and takes screenshots of what needs a look.

**Built:** `scripts\seraphim-demo-test.ps1` (see TESTING.md, "Automated run"). It:
- runs on `seraphim.exe --demo` (made-up monitors; its own control pipe, so it never
  reaches a real Seraphim), or with `-Mode Real` on the real monitors: only screens
  showing nothing and not for the audience, asked first, and every screen it touched put
  back as it was at the end, even after a failure or Ctrl+C;
- drives it with `seraphim-cli` (blackout, patterns, audience marks, timers, profiles,
  refusals) and checks exit codes and `seraphim-cli state`, which prints what every
  screen shows;
- saves screenshots: `seraphim-cli screenshot <monitor> <file.png>` (a screen as Seraphim
  composes it, so the output windows' capture exclusion doesn't matter), Seraphim's own
  window, and the app's `--screenshots` views;
- writes `results.md`: passed / failed, the screenshots to look at, and the checks by eye.

Still to come as the CLI catches up: media, masks, the soundboard, windows.
Some checks stay by hand: how a fade looks, sound out of the speakers, video playing, a
projector, DPI on real monitors. The report lists them.
- It can run on GitHub's Windows runners (one virtual display) for the demo-mode part,
  on every push; the real-monitor part runs on a test machine.

## The CLI, and no MCP server (decision)

The MCP server is dropped entirely. The CLI is the automation, with **parity with the
app**: anything a
button does on a screen, the CLI can ask for. Missing today: media (choose, show, fit,
scale, play/pause/seek, loop, mute), masks, the clock's message and typed countdowns,
the soundboard (play, volume, load a slot), window commands (move, maximize, borderless,
front/back), Find My Mouse, Identify, the panic keys, `state` and `screenshot` (above).
One `Operation` enum in core, used by the UI, the pipe and the CLI, keeps them from
drifting apart.

## Virtual camera (question, with an answer)

**Wanted:** a screen that isn't a monitor but a camera: Seraphim draws on it (patterns,
pictures, video, clocks, or a copy of a real monitor) and other apps (Teams, Zoom, OBS,
the browser) pick it as their camera. Future development: turned on from its own section
in Settings.

**Possible on Windows 11, medium-hard (one to two weeks).**
- Windows 11 has a virtual camera API (`MFCreateVirtualCamera`, build 22000 and later).
  The camera is backed by a *media source*: a COM DLL that Windows' Frame Server loads in
  its own service and asks for frames. Seraphim's DLL would read them from shared memory
  that Seraphim writes (the same composed picture an output window shows).
- **Admin, once:** registering that DLL (its COM class, machine-wide, because the Frame
  Server service loads it) needs admin. After that, turning the camera on and off is a
  per-user, per-session call that needs no admin.
- **A "monitor" in the sense of Windows' display list** (a virtual display windows can be
  moved to) is something else: an Indirect Display driver, signed, installed with admin.
  Much more work. The camera screen would instead be a **virtual screen inside
  Seraphim**: a tile on the canvas, with its own layers, which no window can be dragged
  onto, unless it mirrors a real monitor (then it shows that monitor's capture).
- **Where it's turned on: its own section in Settings** ("Virtual Camera"), not a
  button elsewhere. It holds the switch, which screen the camera shows (a virtual screen
  of its own, or a copy of a monitor), its size and frame rate, and its name as other apps
  list it.
  - Seraphim itself never runs as admin (an elevated app can't take files dropped from
    Explorer, and every window it moves would be at a different trust level).
  - The first time the switch is turned on, Windows asks once for an administrator
    (UAC) to install the camera's component; a small helper does that and exits.
    Seraphim stays as it was: no restart, nothing to restore. After that the switch just
    turns the camera on and off, no admin needed.
  - Where the organisation doesn't allow that, the section says the camera needs an
    administrator once. Uninstalling is in the same section.
  - The automated test doesn't cover the admin step; it's checked by hand once, when the
    camera is built.
- **Alternatives:** OBS's virtual camera already exists; Seraphim could feed OBS (a window
  or a shared-memory source) instead. Less to build, but it needs OBS.

## Soundboard (built in v0.2.0; more later)

- The bell and the three-tone announcement chime are made by Seraphim as WAVs. More
  presets could follow: a countdown pip, applause, a buzzer.
- Per-slot volume, a short preview without playing to the room (needs a second output),
  and a "stop all" button.
- Show which output the sounds play on (today Windows' default output).

## Media

Built: video (mpv first, then Windows), pictures through WIC, animated GIF / WebP / APNG,
crossfades between patterns and pictures (blended on the CPU in the output window, over
the Fade Time), video thumbnails, and a long-paused video letting its player go.
Still to do:
- Crossfades into and out of a **video**: the video is drawn by its player in a window
  of its own, so it can't be blended. That needs video drawn into our own picture
  (`IMFMediaEngine` into a texture, or mpv's render API through libmpv) and a GPU-drawn
  output window (DirectComposition). The step after that is fades for the Motion pattern.
- A **fade-in** when an output window first appears over the desktop (it would need the
  window to fade its own transparency, as blackouts do).
- Animated pictures are put together in memory up to 256 MB; a longer one plays its first
  part. Streaming frames would lift that.
