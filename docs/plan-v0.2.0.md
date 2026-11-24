# Plan: v0.2.0

The implementation plan for everything settled in
[`NEXT_UPDATE_NOTES.md`](../NEXT_UPDATE_NOTES.md), which holds the item-by-item decisions.
This file says how to build them: the architecture, phase order, files, saved data,
tests and risks.

Every phase follows `AGENTS.md`:
- `seraphim-core` stays pure;
- all FFI and `unsafe` live in `seraphim-win`;
- user text goes in `seraphim.ftl`;
- saved files change together with their writer, reader and round-trip test;
- `CHANGELOG.md`, `docs/status.md` and `docs/architecture.md` are updated in the same
  change.

---

## 1. Principles

- **Simple for operators.** Each show feature is one button, one menu item or one key.
  Nothing has a timeline, node graph or mapping editor.
- **Use what Windows has.** DirectComposition, Direct2D/DirectWrite, Media Foundation and
  WIC. mpv is used only if the user already has it. No new crates; one is dropped
  (`image`).
- **Seraphim is always reachable.**
  - It's above its own overlays, never above other apps (Pin is widget-only).
  - Blackout and masks are click-through.
  - Undo never touches live show state.
- **No new network use.** The CLI talks to the app over a local named pipe that rejects
  remote clients.
- **No work per frame that can be done on change.**
  - The clock repaints once a second.
  - Fades run in Windows' compositor.
  - Paused video lets go of its decoder after 30 s.

---

## 2. Architecture changes

### 2.1 One output window per monitor (`seraphim-win/output.rs`, new)

This replaces `overlay::Blackout` and `pattern::PatternWindow`. Identify and the Find My
Mouse ring stay as they are.

```
OutputWindow (one per monitor, own thread, WS_EX_NOREDIRECTIONBITMAP, excluded from capture)
└─ DirectComposition visual tree on the shared D3D11 device
   ├─ media     video (Media Foundation frame server → texture) or image (WIC → texture)
   ├─ clock     Direct2D + DirectWrite, redrawn once a second
   ├─ mask      Direct2D rectangles
   ├─ pattern   today's core renders (BGRA) uploaded to a texture; wins over all below
   └─ blackout  solid black visual, opacity animated for fades
```

- **Fades** are `IDCompositionAnimation`s on each visual's opacity, run by DWM: no CPU
  work per frame. One duration comes from Settings (default 1 s).
  - Click = instant; long press = fade.
  - A crossfade is two media visuals with opposite opacity animations.
- **Input depends on the layers showing:**
  - **Pattern, media or clock:** the window takes input and hides the cursor. Keys:
    - Esc closes;
    - ← → cycle patterns, or seek a video (Shift for a bigger step);
    - Space plays and pauses.
  - **Only blackout or a mask:** `WS_EX_TRANSPARENT` (click-through), as blackout is today.
  - The style flips when the layer set changes.
- **Z-order:**
  - Not `WS_EX_TOPMOST`. After every change, and whenever Seraphim activates
    (`WM_ACTIVATEAPP` via the app), each output window goes just below Seraphim's HWND
    (`SetWindowPos(hwnd, insert_after = seraphim)`).
  - In widget mode with Pin on, Seraphim is topmost, and the output windows go to the
    top of the non-topmost band.
  - Keep `minimize_blocked`.
- **Commands** come over a channel, as `PatternWindow::set` does today. Events go back:
  - closed;
  - pattern changed;
  - video position;
  - a file failed, saying which engine and why.
- **The D3D11 device** is shared with `capture.rs` (one device per process), or a second
  one if sharing complicates threading. Decide while building and record why.

### 2.2 Show state in core (`seraphim-core/show.rs`, new)

Pure and fully tested:

```rust
pub struct ScreenShow {            // per monitor, keyed by MonitorKey
    pub blackout: bool,
    pub pattern: Option<Pattern>,  // a test pattern wins over everything below
    pub media: Option<Media>,      // path, kind (image/video/animated), fit, loop, muted, position
    pub clock: Option<Clock>,      // mode, started_at (UTC), paused_at, message
    pub mask: Option<Mask>,        // preset or custom rect, in monitor-relative units
}
pub struct Show { pub screens: Vec<(MonitorKey, ScreenShow)>, pub audience: Vec<MonitorKey> }
```

- **Layer resolution:** what's visible and which window style it needs (`takes_input`).
- **Clock:**
  - `Clock::display(now) -> ClockFace`: text, colour band (normal / orange / red), sign,
    format chosen at start;
  - orange from 2 min left (≤ 10 min total) or 5 min left (> 10 min);
  - red overtime with `+`;
  - `HH:MM` with a blinking colon for the clock;
  - "countdown to 24:00" crosses midnight correctly.
- **Restore:** timers carry on from `started_at` (UTC wall clock, so DST doesn't matter),
  and video positions are kept.
- **`show.json`:** the file read and write, with `schema_version`, `write_atomic`, and a
  `.bad` copy kept aside when it can't be read, like `history.json`.
- **Tile rendering:** `seraphim-app` draws a `ScreenShow` at tile size with egui. The clock
  uses `ClockFace`, the mask the same rects, and patterns today's core renders, cached
  per size. That gives the "what the operator sees" requirement.

### 2.3 Undo stack (`seraphim-core/staging.rs` + `history.rs`)

- `Staging` keeps a stack of target snapshots: each edit pushes one, Undo pops it to a
  redo stack, and a new edit clears redo.
- An apply writes a `History` entry and a divider. Undo past a divider stages the setup
  from before it, as History's Undo does today.
- Show actions never enter the stack.
- **Layout fixes:**
  - `resolve` works from the user's *placed* position, kept per target, not from the
    last resolved rect, so rotating there and back returns to the same place.
  - Resizing (mode, rotation, scale) moves the monitors that touched the edge that moved
    (`layout::reflow`, new, property-tested: adjacency kept, no overlaps).
- `history.json` gets `schema_version` + 1 for the new entry shape.

### 2.4 Window control (`seraphim-win/winlist.rs`)

New functions:
- `bring_to_front`, `send_to_back`;
- `minimize`, `restore`, `close`, through `WM_SYSCOMMAND` (Close = `SC_CLOSE`, which is
  what Alt+F4 does);
- `send_keys(hwnd, chord)`: focus the window, then `SendInput`. If focus fails, report it
  rather than send keys to the wrong window;
- `exe_name(hwnd)`: `QueryFullProcessImageNameW`, file name only;
- `is_elevated(hwnd)`: User Interface Privilege Isolation blocks input to elevated
  windows, so grey out the keystroke items for them.

Other changes:
- `layout::send_window` / `bring_window` keep the window's size. They shrink it only to
  fit, and stop scaling by the screens' size ratio.
- Moving to another monitor activates the window; moving within a monitor keeps
  `SWP_NOACTIVATE | SWP_NOZORDER`.
- Per-app preferred actions and custom keystrokes are saved in `seraphim.conf`
  (`[window_actions]`, `[[custom_keys]]`). Executable names are personal-ish data, so
  keep them out of Debug.

### 2.5 CLI → running app (`seraphim-win/instance.rs` + `seraphim-cli`)

- **The pipe:** `\\.\pipe\Seraphim.<session id>`, created by the running app.
  - `PIPE_REJECT_REMOTE_CLIENTS`, and a DACL for the current user only.
  - One JSON request line, one JSON reply line (`"version": 1`, like the CLI's output).
- **The pipe thread:**
  - turns each request into an app `Command`, posts it to the UI thread with a reply
    sender, and waits up to 2 s;
  - the UI thread checks the request against the same rules the UI uses.
- **Exit codes:** as today (3 = not found: no running app, or no such monitor).
- **Contract change:** the CLI still never changes displays or writes files. It only asks
  the running app to act. Update `docs/architecture.md` and `PLAN.md`.

### 2.6 Media (`seraphim-win/media.rs`, new)

```
open(path) → Engine
  1. Media Foundation: IMFMediaEngine in frame-server mode → TransferVideoFrame into the
     media visual's texture
  2. libmpv-2.dll beside seraphim.exe: LoadLibrary, render API (mpv_render_context, D3D11
     or SW) into the same texture
  3. mpv.exe on PATH: child window under the output window, --wid, JSON IPC pipe for
     play/pause/seek/loop/mute
  → else MediaError::Unsupported { tried: [..], hint }
```

- **Engine trait:** `play`, `pause`, `seek`, `set_loop`, `set_muted`, `position`,
  `duration`, `release` (for the long pause), `reopen_at(position)`.
- **Long pause:** a timer starts on pause. At 30 s, keep the last frame as a still in the
  media visual and `release()`. Play calls `reopen_at`.
- **Images through WIC:** `IWICImagingFactory` decodes to BGRA. This uses every installed
  codec (HEIC, AVIF, JPEG XL, TIFF, RAW). Animated GIF/WebP: WIC gives the frames and
  delays, played through the same Engine trait.
- **Dropping `image`:** that also means thumbnails in the app (egui) decode through WIC,
  via a `seraphim-win` function.
- **Thumbnails** for the recent-media list come from WIC, or for video from one Media
  Foundation frame (`IMFSourceReader` at 10 % of the length). Cache them in memory only.

---

## 3. Saved data changes

| File | Change | Schema |
| --- | --- | --- |
| `seraphim.conf` | `ui.pinned` → `widget.pinned`; `window.hide_from_capture` (false); `find_mouse`: `shake` (true), `double_ctrl` (off/left/right), keep `shake_distance_px`, `on_screen`; `fade_ms` (1000); `ui.fps` gains `adaptive_30` (default); `safety.warn_audience_drop` (false); `[window_actions]` exe → action; `[[custom_keys]]`; `media.recent` (5 paths) | +1 |
| `profiles\*.json` | per monitor: `audience`, `mask`; optional `windows` (exe → monitor + rect) | +1 |
| `history.json` | entries with staged steps and apply dividers | +1 |
| `show.json` | new: `Show` (§2.2) | 1 |

There's no compatibility with pre-v0.1.0 formats. Each change is read from the newer
v0.1.0 format with defaults, as `settings.rs` does today. Recent paths and executable
names never appear in Debug.

---

## 4. Phases

Each phase is one PR or more, and lands green:
- fmt;
- core and cli tests;
- clippy for Windows, with and without `--all-features`;
- `cargo deny`.

Visual changes are checked in `--demo` and the CI screenshots.

### Phase 0: Housekeeping

- Close `v0.1.0` in `CHANGELOG.md` (date it, tag it `v0.1.0`), open `v0.2.0`, and bump the
  workspace version.
- Link this plan from `docs/status.md` (milestone v0.2.0) and `PLAN.md`.
- Add an empty v0.2.0 section to `TESTING.md`; each phase adds its checks to it.

### Phase 1: Bugs that block the rest

1. **Always on top:**
   - Pin is widget-only (`settings.rs` rename, `app.rs` `TogglePin` / `window_level`,
     `main.rs` start level).
   - Remove the topmost-while-blackout rule (`keep_above_blackouts` → `restack_outputs`).
   - The full z-order model lands with Phase 7's output window. Until then, the blackout
     and pattern windows drop `WS_EX_TOPMOST` and are restacked below Seraphim.
2. **Screenshots:**
   - The `hide_from_capture` setting, applied live (`shell::set_capture_excluded(h, on)`).
   - Paint the self marker opaquely over `self_rect` in previews (`views/canvas.rs`, the
     widget).
   - Update the PLAN.md §1 decision.
3. **Staging:**
   - placed position and `resolve`;
   - `layout::reflow` for mode, rotation and scale;
   - tests: rotate there and back; adjacency is kept.
4. Duplicate tile width (`views/canvas.rs`).
5. **Demo:**
   - made-up `AudioState` that follows the commands;
   - made-up windows keep their moved positions (`app/demo.rs`);
   - blackout and patterns show on the tiles (the full version comes in Phase 7).
6. Icon rectangles (`icons.rs`: SVG raster alpha and premultiplication) and dot-grid lines
   (repeat texture: half-texel offset, sample at physical pixels).
7. Inspector tab shift; motion pattern glitch.

### Phase 2: UI polish

- **Shared controls** (`widgets.rs`):
  - hand cursor on `Btn`;
  - dropdown lists match their button's width;
  - fixed-width % dropdown with tabular digits;
  - no focus outline on slider, FPS and profile dropdowns;
  - right-click menus with a maximum width;
  - dashed Apply when it isn't built.
- **Canvas:**
  - text halo (draw text 8 × offset in the background colour, or a stroke);
  - align the title top with the number box;
  - keep the subtitle within the box;
  - eye button: right margin and hit area as big as the number box.
- **Inspector:**
  - nickname edited in place in the same font;
  - Copy as Markdown only, without a border;
  - eye button size;
  - read-only mode while the Inspector is closed.
- **Widget:**
  - its outline on the tiles;
  - outline Pin icon (add Carbon `pin.svg`);
  - safe area and minimum size;
  - corner resize handle;
  - Esc twice toggles widget and full window;
  - FPS control, and the FPS readout left of Pin.
- **Settings window:**
  - bigger bordered section headers;
  - top border on the left pane;
  - About first, with Check for updates and the changelog in a scroll area;
  - the version number opens About;
  - bullets with a hanging indent;
  - the Preview sample's mirroring **[?]**.
- **Tray menu:** Minimize, Toggle widget, Settings….
- **Identify:** nickname and model beside the number, top left, and a border around the
  screen edge.
- **Bottom bar:** warnings aren't selectable.

### Phase 3: Audio

- **Mute button:**
  - equalizer while sound plays, mute icon only when muted, speaker icon otherwise;
  - solid red when muted; volume 0 counts as muted.
- **Canvas:**
  - no output badge; a cable only to a monitor output;
  - no halo strokes.
- **Unmuting:** from 0 % it sets 10 % (button and Mute key, `app.rs`).
- **Slider:** dragging while muted unmutes and sets the level.
- **Ramp:** `Action::Ramp { to, over }` on the audio thread. Steps every 20 ms (eased) for
  `fade_ms`, cancelled by any later volume command. Only the % dropdown uses it.
- **Equalizer:** goes away within one poll after sound stops, with a 400 ms hold against
  flicker.
- Output dropdown width.

### Phase 4: Find My Mouse, frame rate

- Independent triggers (settings shape plus a `core/findmouse.rs` detector for several at
  once, with tests). Own Settings section. The ring is a circle with a crosshair only.
- **"30 (adaptive)":**
  - background drop, as today;
  - content-adaptive: `previews.rs` lowers a monitor's rate towards 1 fps after N frames
    with no changed regions, and returns to 30 at the first change. The decay curve is
    pure, in core, with tests.
- Debug: current FPS, measured from the UI's frame times, next to CPU and RAM.

### Phase 5: Windows control

- Window right-click menu in the order of the notes, with greyed-out items computed from
  the window's state (`IsZoomed`, `IsIconic`).
- Preferred action:
  - a checkmark in the menu;
  - double-click runs it;
  - remembered per executable;
  - custom keystrokes in Settings → Shortcuts;
  - option: run it when the window is sent to another monitor.
- Monitor number right-click → Windows menu (Bring all here, Minimize all, Restore all,
  then that monitor's windows).
- Moving windows keeps the size, with the focus rules (§2.4).
- Windows in profiles: save each executable's monitor and its rect relative to the
  monitor. Loading moves the first matching window of each executable.

### Phase 6: Undo / Redo

- The stack in core (§2.3), with property tests (undo then redo is identity; a new edit
  clears redo).
- Buttons left of History, Ctrl+Z / Ctrl+Y.
- A divider with the time in History at each apply.

### Phase 7: Output windows and show state (the foundation for 8–10)

- `seraphim-win/output.rs` (§2.1) and `seraphim-core/show.rs` (§2.2).
- Move blackout and patterns onto it, then remove `overlay::Blackout` and
  `pattern::PatternWindow`.
- Fades:
  - one setting;
  - long press on the eye and on patterns;
  - crossfade.
- Patterns:
  - clicking the selected pattern turns it off;
  - the cursor is hidden;
  - outline pattern with a true circle;
  - vertical gradient;
  - tiling from the centre;
  - Stretch fit.
- Tiles draw each screen's `ScreenShow`, with the square right of the eye.
- `show.json`: save on change, restore at start. Seraphim is above its overlays, so
  restored blackouts are safe.
- Audience screens:
  - double-click the number, or the Tabular column with a people icon;
  - a red tally border;
  - saved in profiles;
  - the drop warning (setting, off by default);
  - the Apply safety net.
- Panic eye at the top left of the canvas, plus a global shortcut.

### Phase 8: Pattern window, clock, masks

- A movable egui viewport (`show_viewport_immediate`):
  - title "Patterns · N · Nickname";
  - Pin keeps its target, otherwise it follows the selection;
  - closes with × or Esc.
- Sections: Clock/Timer, Media, Masks, Patterns.
- **Clock layer:** DirectWrite with tabular figures.
  - The colon is centred on the digits' height.
  - `+` hangs to the left.
  - The message sits below; the digits' position never depends on it.
  - It centres in the area the mask leaves visible.
- Clock shortcuts (start/pause, reset; unset by default).
- Masks: presets, then custom edges dragged on the tile.

### Phase 9: Media

- WIC images (drop the `image` crate); animated GIF and WebP.
- Video engines in order (§2.6):
  - loop and mute;
  - Space and arrows;
  - long pause;
  - thumbnail with Play/Pause and a scrub bar.
- Recent media: the newest full width, then 4 thumbnails in a row.
- Long file names shortened in the middle.
- Remove the redundant labels; centre the fit icons.
- Drop a file from Explorer onto a tile (`WM_DROPFILES` / egui's dropped files mapped to
  the tile under the pointer).

### Phase 10: CLI control, DDC writes

- The named pipe (§2.5), with these commands:
  - `blackout`;
  - `pattern`;
  - `profile load`;
  - `audience`;
  - `timer`.
- Read-only output for the new saved data.
- `tests/` with a fake pipe peer (behind the `Source` style trait).
- DDC/CI brightness and contrast writes:
  - DDC worker, debounced to 10 Hz;
  - Inspector sliders;
  - an `#[ignore]` hardware test.

### Phase 11: Release

- Run the full `TESTING.md` v0.2.0 checklist on Windows: demo first, then real monitors.
- Update `docs/status.md`, `docs/architecture.md` (new modules, threads, files, the CLI
  contract), the `PLAN.md` decisions and `CHANGELOG.md`.
- Refresh the CI screenshots and mockups where the look changed.
- Tag `v0.2.0`.

---

## 5. Order and dependencies

```
0 ─▶ 1 ─▶ 2 ─▶ 3, 4          (independent, any order)
     1 ─▶ 5, 6               (staging/layout fixes first)
     1 ─▶ 7 ─▶ 8 ─▶ 9 ─▶ 10  (output window first; CLI last, so it wraps the final commands)
all ─▶ 11
```

Phases 2–6 are small and low-risk and can ship to testers as they land. Phase 7 is the
big one: build it behind the demo first, then on hardware, before 8–10 depend on it.

---

## 6. Tests

| Area | Where | What |
| --- | --- | --- |
| Clock | `core/show.rs` | formats; orange/red thresholds at 10-minute and other lengths; overtime; midnight; blinking colon; restore after N minutes |
| Layers | `core/show.rs` | the pattern wins; input vs click-through; mask area for clock centring |
| Staging | `core/staging.rs`, `layout.rs` | rotate there and back; reflow keeps adjacency, no overlap (proptest); undo/redo identity |
| Windows | `core/layout.rs` | send/bring keep size, shrink only to fit, stay on target |
| Find My Mouse | `core/findmouse.rs` | several triggers at once; shake default on |
| FPS | core | adaptive decay curve |
| Files | `settings.rs`, `profiles.rs`, `history.rs`, `show.rs` | round-trips; v0.1.0 files read with defaults; bad file kept aside |
| CLI | `seraphim-cli/tests` | requests/replies against a fake app; exit codes |
| Windows | `seraphim-win` `#[ignore]` | output window z-order, SendInput, Media Foundation playback, WIC decode, DDC write |
| Manual | `TESTING.md` | the v0.2.0 checklist (notes, "Testing") |

---

## 7. Risks

| Risk | Plan |
| --- | --- |
| DirectComposition + click-through + layered input on one window | Prototype first in Phase 7 (one monitor, blackout + pattern + fade) before moving anything over. |
| SendInput into other apps: focus races, UIPI for elevated windows | Focus and check before sending; grey out for elevated windows; never send if focus didn't land. |
| Media Foundation without the codec extensions | A clear message naming the extension or mpv; mpv fallback. |
| mpv.exe with `--wid` in a composition window | A child HWND above the composition target; test early in Phase 9; libmpv preferred when present. |
| Restoring a show at start surprises someone | Seraphim is always above its own overlays; Debug notes "show restored"; the panic eye clears it all in one click. |
| `show.json`, recent media and window actions hold paths and app names | Never in Debug or logs (redacted), as `AGENTS.md` asks. |
| Scope of one release | Phases land separately; each keeps `main` releasable. |

---

## 8. Open

- What did "There should be another rule" (audio / dropdowns) mean?
- Settings → Preview's tile sample looks mirrored: confirm on Windows what's wrong.
