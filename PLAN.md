# Seraphim — technical plan

Seraphim is a show-control app for Windows 11, in Rust, that embraces the desktop. It
shows live previews of every connected display and what each reports about itself, and
lets you arrange, tune, black out and save display setups; put clocks, countdowns,
masks, pictures and test patterns on screens; drive other apps' windows through the
previews; and play cues from a soundboard.

The UI as built is what the CI screenshots show (`seraphim.exe --screenshots`); new UI is proposed in
[`design/mockups/`](design/mockups/README.md) before it's built.
This document covers how to build it.

---

## 1. Scope

### In v1
- **Views:** a Graphical canvas (displays drawn to scale in pixels or physical size) and
  a Tabular view (no Interactive, thumbnails at a fixed 1 fps, one column per spec
  including model, brand, size, port and graphics card). Specs are always visible, and live previews can be toggled.
- **Previews:** live per-monitor previews with an adjustable frame rate. They are
  hidden from Seraphim's own capture. Colour accuracy isn't a goal for previews: HDR screens are captured as 8-bit and converted by Windows, so highlights may clip.
- **Inspector sidebar:**
  - *Settings tab:* connection, mode, colour and display hardware.
  - *Specs tab:* identity, panel, colour capability, connection and raw EDID.
- **Editing:**
  - *Staged, then Apply with a 15 s keep-or-revert countdown:* layout, primary display,
    resolution, refresh rate, orientation, scale and HDR.
  - *Live:* display brightness, contrast and input via DDC/CI, and SDR brightness.
- **Staged review:** a Staged button with a count opens the list of staged changes; each
  can be removed individually. While it's open, Apply becomes Confirm.
- **Spec search:** a link icon next to the model opens
  `https://duckduckgo.com/?q=<brand>+<model>+specifications` in the default browser
  (`ShellExecuteW`). Seraphim itself only asks GitHub for new releases.
- **Physical size override:** in the sidebar's Settings tab, diagonal (inches) and
  width × height (cm), linked by the panel's aspect ratio so editing one updates the others.
  Defaults and placeholders come from the EDID estimate. Overrides are stored per
  `MonitorKey` in settings and only affect how Seraphim draws displays (Physical canvas,
  pixel density shown in the Specs tab). They never change the display's resolution or any
  Windows setting. The section sits right after Mode and is shown in both Pixels and
  Physical views.
- **Shape preview:** any staged change that alters a display's shape (orientation,
  resolution, aspect) reshapes its tile at once: the current capture is shown rotated or
  scaled into the new shape, the old shape stays as a dashed BEFORE outline, and the new
  values show in the accent colour. Rotation is set with the sidebar's Orientation dropdown:
  Landscape (0°), Portrait (90°), Landscape Flipped (180°), Portrait Flipped (270°), the
  four `DISPLAYCONFIG_ROTATION` values Windows supports. There is no rotate button on the tiles.
- **Seraphim in its own previews:** Seraphim's windows are always excluded from capture
  (no setting). Where they are, the preview draws an outline and a centred ꙮ icon in inverted colours (difference blend over the capture), so they stay visible on any background.
- **Settings window:** one scrolling page; the left-hand list (Preview, Canvas, Safety,
  Window & Tray, Profiles, Shortcuts, About, Debug) jumps to each section and follows the
  scroll; reopening Settings returns to the last section (remembered in `seraphim.conf`). **Debug** holds a
  read-only report (version, Windows build, paths, settings load result, window state, and
  every display's raw data with EDID hex) and a Copy button at the field's top right. Footer: **Reset
  Defaults** on the left, "Changes save automatically" on the right. Anything that already
  has a button in the main UI (Pixels/Physical, frame rate, pin, preview, interactive, view)
  is not repeated as a setting; Seraphim remembers that toolbar state between runs instead.
- **Close button and tray:** by default the window's close slot (far right) *is* the widget
  button (Carbon `shrink-screen`), and there is no separate × or widget button. If Settings →
  Window & Tray → Close Button is set to **Quit**, the far-right button becomes a real ×
  and the widget button reappears on its own, left of a divider before minimize. The tray icon's right-click menu has **Open
  Seraphim** and **Exit**.
- **Always a way out:** if a blackout covers the display Seraphim's window is on, minimizing
  is disabled. While Task Manager (`taskmgr.exe`) is open, all blackout overlays are hidden
  and new ones can't be turned on.
- **Supported modes only:** the Resolution dropdown lists only resolutions the display and
  driver report as supported (CCD target modes / `EnumDisplaySettingsExW`), native marked;
  Refresh Rate lists only the rates valid for the chosen resolution. No custom modes.
- **Mirror / duplicate:** drag one tile onto another (or a sidebar "Mirror" dropdown)
  to stage a clone group; the mirroring display's header floats above the source's,
  linked badge-to-badge by a cable (no stacked tile). Applied with the normal
  validate → apply → countdown flow (CCD clone paths share a source).
- **Test patterns:** a square swatch button in the sidebar header (right of the blackout eye)
  opens a picker: None, Colour Bars (SMPTE RP 219), White, Black, Grey 50%, Grid,
  Outline (white border, diagonals and a red crosshair on black, for geometry and overscan; a ramp over a joined pair's overlap), and Motion (v0.3.0 trimmed the list; pictures show as media). Media uses a picture file (PNG, JPEG, BMP, WebP) chosen with
  **Choose…**; a **Folder** button shows the chosen file in Explorer; shown with **Tile** (repeated at 1:1 pixels from the top-left), **Fit** (whole image,
  letterboxed) or **Cover** (cropped to fill). The chosen
  file is used where it is (by full path; names from before v0.2.1 are in `images\`), remembered
  app-wide in `seraphim.conf` along with the scaling choice, and is not stored in profiles. The swatch
  shows a miniature of the active pattern or image, or an empty square crossed by both
  diagonals when none is shown. The pattern opens as a borderless, topmost, capture-excluded
  window on that display with no on-screen text; ← → cycle and Esc closes.
- **Move windows on apply:** after a layout or topology change, windows keep their display
  and relative position; any window left off-screen is moved onto the nearest visible display.
- **Find My Mouse:** Ctrl twice, a mouse shake, or a global shortcut (default
  Ctrl+Shift+L) rings the pointer on the previews, and on the real screen while Seraphim is
  hidden; a click or key hides it, and it fades once the pointer stops.
- **Copy specs:** a Copy button on the sidebar's tab row (shown while the Specs tab is open)
  and an icon at the top right of the Tabular view copy all display details as plain text or
  Markdown (one display or all).
- **Link details** (Specs tab, read-only): colour format (RGB / YCbCr 4:4:4 / 4:2:2 / 4:2:0),
  bits per channel and DSC where Windows reports them (`DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2`,
  `IDXGIOutput6::GetDesc1`); shown as "Not reported" otherwise.
- **Display nicknames:** set a display's nickname with the nickname button (Carbon `text--wrap`) in the sidebar header (e.g. "Left Dell"). Stored per
  `MonitorKey` in `seraphim.conf`; shown as the title everywhere, with the model moving into
  the subtitle.
- **Localisation-ready:** all UI text goes through Fluent (`fluent-bundle`) message files in
  `assets/i18n/<lang>/seraphim.ftl`. v1 ships English; other languages are drop-in files.
- **Primary display:** a rounded-square marker before each display's title; clicking it
  stages "make primary" and turns it into a ★.
- **Arranging:** dragging with snap-to-touch and alignment guides, arrow-key nudging,
  a before → after preview of Apply, and undo history.
- **Profiles:** save, load and manage. Displays are matched by EDID identity. Profiles
  include brightness and contrast, plus input if you opt in.
- **Interactive mode:** hover highlights a window, click focuses it, drag moves it (also
  across displays), and double-click maximizes or restores it.
- **Blackout:** a per-monitor black overlay. Clicks pass through it, Seraphim stays above it,
  and it is hidden from Seraphim's capture.
- **Identify:** shows a large number on each screen.
- **Widget mode:** previews only, no taskbar button. Interactive, pin and per-monitor
  blackout controls appear on hover.
- **Window:** custom chrome (no standard title bar), pin on top, always-on tray icon,
  global shortcuts.
- **App info:** Settings window, changelog popover and About page.

### Not in v1
- Automation: a CLI that can do what the app does (M9, §8). No MCP server.
- Typing or clicking *inside* other apps through the preview (remote control).
- Mirroring/clone topologies beyond what CCD (Windows' display-configuration API) gives
  for free, colour calibration and ICC profiles.
- Starting or stopping display drivers, and reprogramming DDC/CI beyond the VCP codes
  listed below.

---

## 2. Platform and toolchain

| | |
|---|---|
| OS | Windows 11 24H2 or later (includes 25H2). Checked at startup with a plain message on older builds. |
| Targets | `x86_64-pc-windows-msvc`, then `aarch64-pc-windows-msvc` |
| Rust | Pinned in `rust-toolchain.toml` (edition 2024); CI uses the same toolchain |
| DPI | Per-monitor-v2 awareness, declared in the app manifest |
| CI | GitHub Actions on `windows-latest`. Checks (`scripts/gates.sh`, `fmt`, `clippy -D warnings`, `test`, `cargo deny`) on PRs, and on `main` when a merge or push made files that haven't passed yet (`scripts/ci-plan.sh`). Release builds for x64 (uploaded as artifacts) once when a PR is marked ready for review (not on its later pushes, nor when a beta built its commit), and on request: manual run, a PR with the `build` label, or a `v*` tag (which also publishes a GitHub Release). Windows only. Code signing is still to do (M8). |

### Crates

| Purpose | Crate |
|---|---|
| UI | `eframe` / `egui` with the `wgpu` backend, DirectX 12 only, on the power-saving GPU (`main.rs` `gpu_options`); `egui_extras` with `svg` and `image` for Carbon icons |
| Windows APIs | `windows` (Win32 Devices.Display, Graphics.Dxgi/Direct3D11/Dwm/Gdi, UI.WindowsAndMessaging, UI.HiDpi, Graphics.Capture WinRT) |
| Tray / global shortcuts | `tray-icon`, `global-hotkey` |
| Persistence | `serde`, `serde_json`, `directories` |
| Localisation | `fluent-bundle`, `unic-langid` |
| Images (test pattern) | `image` (PNG/JPEG/BMP/WebP decoding) |
| Markdown (changelog) | Own small renderer in `chrome.rs` |
| Errors / logs | `thiserror`, `anyhow` (app only), `tracing`, `tracing-appender` (rolling file in `%LOCALAPPDATA%\Seraphim\logs`) |
| Build resources | `winresource` (embeds `assets/icon/seraphim.ico`, version info, manifest) |
| Tests | `proptest` (layout maths, settings validation) |

EDID decoding is our own small module (base block, CTA-861 HDR static metadata, DisplayID
size). It is easier to fuzz and test than an external crate, and we only need a subset.

---

## 3. Repository layout

See [`docs/architecture.md`](docs/architecture.md): crates and what each may depend on, and
the file map.

---

## 4. Architecture

See [`docs/architecture.md`](docs/architecture.md): threads and state ownership, the files
Seraphim writes, implementation notes, and where to start for common changes.
`seraphim-core/src/model.rs` is the reference for the core types.

---

## 5. Feature → Windows API

| Feature | Implementation |
|---|---|
| Enumerate displays | `QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS)` for paths and modes. `DisplayConfigGetDeviceInfo` with `GET_SOURCE_NAME` and `GET_TARGET_NAME` gives the friendly name, EDID manufacturer and product IDs, the display device path and `outputTechnology` (the port). |
| EDID | Map the target's `monitorDevicePath` to its device instance (SetupAPI, `GUID_DEVINTERFACE_MONITOR`), then read `Device Parameters\EDID` from the registry. Parse in `seraphim-core::edid`. |
| Graphics card | Adapter LUID → `IDXGIFactory6::EnumAdapterByLuid` → `DXGI_ADAPTER_DESC1.Description` |
| Colour info | `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2`. `IDXGIOutput6::GetDesc1` gives bits per colour, colour space, primaries, and min/max/full-frame luminance. |
| HDR on/off | `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` |
| SDR brightness | Read with `GET_SDR_WHITE_LEVEL`. Writing has no documented API (see risks): ship it read-only unless the undocumented setter passes the test matrix. |
| Layout, primary, mode, orientation | Build a target config from the current paths. Check it with `SetDisplayConfig(…, SDC_VALIDATE)`, then apply with `SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES`. Add `SDC_SAVE_TO_DATABASE` only after the user presses **Keep**. Primary = the source at (0,0), so normalise all positions. |
| Scale | Undocumented `DisplayConfigGetDeviceInfo`/`SetDeviceInfo` types −3 / −4 (relative DPI steps). Isolated in `scale.rs` behind a feature flag and a confirmation. |
| Display brightness / contrast / input | `dxva2`: `GetPhysicalMonitorsFromHMONITOR`, `Get/SetVCPFeature` with VCP `0x10` (brightness), `0x12` (contrast), `0x60` (input), `0xD6` (power mode: on, standby, suspend, off; asked first while Settings → Safety says so, never the power button's off). The capabilities string gives the list of inputs. Runs on the DDC worker, with writes debounced to ~10 Hz. The capabilities read goes through a guard (`core/ddc_guard.rs`): on some models it crashes Windows. |
| Live preview | Windows.Graphics.Capture: `IGraphicsCaptureItemInterop::CreateForMonitor` → `Direct3D11CaptureFramePool::CreateFreeThreaded` (BGRA8 for every screen; Windows converts HDR, and preview colour accuracy isn't a goal). Settings: `IsBorderRequired = false` after `GraphicsCaptureAccess::RequestAccessAsync(Borderless)`; `IsCursorCaptureEnabled` follows the setting; `MinUpdateInterval` sets the frame rate. `DirtyRegionMode = ReportOnly` (24H2) for each frame's changed rectangles. GPU downscale to tile size, then copy only the changed rectangles to a staging texture and upload just those to egui (whole frames when Windows doesn't report regions, and every 2 s) (≈ 640×360 × 3 displays × 30 fps is cheap). Later: zero-copy through a shared texture into wgpu. |
| Seraphim in its own previews and in screenshots | Overlays (blackout, masks, patterns, clock, Identify, Find My Mouse's ring) are always `WDA_EXCLUDEFROMCAPTURE`. The main window, widget and Show panel are hidden from capture by default (`WDA_EXCLUDEFROMCAPTURE`; capturable by default from v0.2.0 until v0.4.14); Settings → Window & Tray → Hide from Screen Captures off lets screenshots and recordings include them. The tile covers the window's rect (`DWMWA_EXTENDED_FRAME_BOUNDS`) with a solid marker + ꙮ when it's capturable, or outlines it when it isn't. |
| Identify | One temporary topmost, click-through, no-activate window per display, drawn with a large number for ~2 s |
| Blackout | One black window per blacked-out display, with `WS_EX_LAYERED | WS_EX_TRANSPARENT` (clicks pass through), `WS_EX_NOACTIVATE` and `WS_EX_TOOLWINDOW`, not topmost, and `WDA_EXCLUDEFROMCAPTURE` so previews still show the real content (drawn dimmed). Overlays are placed directly below Seraphim (`SetWindowPos(overlay, seraphim)`) when they open and whenever Seraphim is brought forward, so Seraphim is always above them but they never sit above other apps on their own (v0.2.0). Blackouts, patterns, clocks and masks are saved in `show.json` and restored at start; they're not in profiles. |
| Interactive: hit-test | Preview point → desktop point using the display rect. `EnumWindows` in z-order. Skip invisible, cloaked (`DWMWA_CLOAKED`) and tool windows, Seraphim and the overlays. Window bounds come from `DWMWA_EXTENDED_FRAME_BOUNDS`. Tooltip = window title only. |
| Interactive: actions | **Click** → `SetForegroundWindow` (allowed, because Seraphim received the last input). **Drag** → `SetWindowPos` (a maximized window is restored first, then re-maximized on the target display). **Double-click** → `ShowWindow(SW_MAXIMIZE / SW_RESTORE)`. Raise capture fps while dragging. |
| Pin on top | Widget mode only (v0.2.0): `SetWindowPos(HWND_TOPMOST / HWND_NOTOPMOST)`. The full window is never topmost. |
| Widget mode | Resize to widget layout. Remove the taskbar button with `ITaskbarList::DeleteTab` (or toggle `WS_EX_TOOLWINDOW` with a hide/show). Restore on exit. |
| Tray | `tray-icon`, always visible. Left-click restores or focuses the full window. |
| Custom chrome | eframe `ViewportBuilder::with_decorations(false)`. The title strip uses `ViewportCommand::StartDrag` and the edges `BeginResize`. Rounded corners via `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)`. Double-click on the strip maximizes. |
| Display change detection | `WM_DISPLAYCHANGE` plus `WM_DEVICECHANGE` for display interfaces → debounce 300 ms → re-query |

---

## 6. Key flows

### Apply with keep-or-revert
1. Snapshot the current CCD config (`paths`, `modes`) plus the HDR and scale state.
2. Compute the target from `staged`. Run `SDC_VALIDATE` and, on failure, show the reason
   next to the offending chip.
3. Apply in this order: CCD topology and modes → HDR → scale. Capture sessions are
   recreated automatically on the display-change event.
4. Show the countdown bar (length set in Settings → Safety). **Keep** → save to the
   database and push the snapshot to history. **Revert** or timeout → reapply the snapshot.
5. If Seraphim crashes mid-countdown, Windows has not saved to its database, so the next
   reboot or display re-detection restores the previous layout and modes (HDR and scale
   Windows remembers at once). The earlier setup is also in `seraphim.history.toml`
   (`unconfirmed`) from before Apply; if it differs at the next launch, it's staged, ready
   to apply.

### Layout maths (`seraphim-core::layout`, fully unit-tested)
- **The desktop is continuous:** a dropped display snaps so it shares an edge segment with
  at least one other display. Overlaps are resolved by pushing along the drag axis.
- **Alignment guides:** edges and centres within a snap threshold (in screen px, from
  Settings → Canvas). No distance readouts.
- **Arrow keys:** slide along the shared edge, 1 px per press (Shift: 10 px).
- **Normalise:** translate so the primary display is at (0,0).
- **Physical scale:** size each display from EDID mm, keep each display's own pixel layout
  relationships, and add a header/specs gutter between rows. The canvas is only
  approximately to scale vertically.

### Profiles

The user sees them as **setups** (Manage Setups, Load Setup, Save Setup As; groups until
v0.4.16), so they
aren't taken for Windows' color or monitor profiles; the code, the files (`profiles\`),
the settings keys and `seraphim-cli`'s words keep `profile`.
- JSON in `%APPDATA%\Seraphim\profiles\*.json`, with `schema_version`.
- **Matching:** displays are matched by `MonitorKey`, with the setting "Model + serial"
  (default) or "Model only". "Model + serial" goes by the serial first, on any port: the
  exact key, then the same make, model and serial wherever it's connected. Identical
  displays sharing a (placeholder) serial get their port in the key
  (`model::disambiguate_keys`). A display without a serial pairs by port, or by model when
  it's the only one of its model unpaired on both sides.
- **Reconnecting:** when a display of the active profile connects, the profile is put back:
  staged, and in builds with Apply applied at once without the keep-or-revert countdown
  (it goes into History, so Undo takes it back). Not when the user has staged edits of
  their own, or a countdown is running.
- **Missing displays:** the profile is shown as "N missing". Loading applies what matches.
- **Loading** stages the display settings. DDC brightness and contrast (and input, if
  stored) apply live after **Keep**.
- **Import/export:** single-file profile bundles.
- **Joins:** a profile stores its joined pairs (keys, overlap, fade, seam line). Loading sets them
  at once (nothing to apply); a join that differs from the active profile's is an unsaved
  change.

### Settings file
- `seraphim.conf` (TOML) in `%APPDATA%\Seraphim\`, or beside the exe in portable mode, next
  to `profiles\`. It has a `schema_version` and is written atomically (temp file + rename) on
  every change.
- On load, every value is checked against its allowed range or set of options. Values out of
  range are clamped to the nearest bound (e.g. a revert countdown below 15 s becomes 15 s);
  unknown enum values and keys fall back to defaults; a file that doesn't parse is renamed to
  `seraphim.conf.bad` and defaults are used. Each fix is logged.
- A file from a newer Seraphim (higher `schema_version`) is read for what's understood and
  copied to `seraphim.conf.v<N>` before anything overwrites it. If a file can't be read, or
  can't be moved or copied aside, changes last for the session only.
- **Reset Defaults** rewrites the file with defaults (profiles are untouched).

### History and undo
Each **Keep** pushes `{time, description, before_snapshot}`. Undo reapplies the snapshot
through the same Apply and countdown flow. The history size is set in Settings → Safety.
`seraphim.history.toml` is `{schema_version, unconfirmed, entries}`; a broken or newer file is renamed
`seraphim.history.toml.bad` rather than overwritten.

---

## 7. UI implementation notes

- **Theme tokens** come straight from `design/mockups/styles.css` (removed; in git history at 41ef908), now `theme.rs`:
  - Backgrounds `#1c1c1c` / `#232323` / `#2b2b2b`, lines `#363636` / `#444`.
  - Text `#e4e4e4` / `#a8a8a8` / `#7a7a7a`, accent `#4589ff`.
  - Buttons: radius 6, height 34, icon-only buttons 34 × 34.
  - Displays, number badges and tooltips: radius 0.
- **Fonts:** Segoe UI Variable, loaded from `C:\Windows\Fonts` at startup, with bundled
  Inter as the fallback. Cascadia Mono / Consolas for the version label, EDID hex and
  shortcuts.
- **App icon:** ꙮ from `assets/icon/seraphim.svg` in the toolbar, About and tray (tinted like
  the other icons). `seraphim.ico` is the executable, taskbar and tray icon.
- **Icons:** Carbon SVGs rasterised at the needed size for the display's scale, and
  tinted at draw time (grey, text colour or accent).
- **Responsive rules:**
  - The toolbar's right group always matches the sidebar width, so the sidebar toggle
    never moves.
  - Below a width threshold, toolbar and bottom-bar labels collapse to icons.
  - Display titles and subtitles cut off with "…", and the full text shows on hover.
- **Version** comes from `env!("CARGO_PKG_VERSION")`. Clicking it opens the
  `CHANGELOG.md` popover. A blue dot appears on first run after an update.
- **About** shows the title, version, the two-line description, `https://heracl.es/seraphim`,
  changelog, licences and the credit line.

---

## 8. Milestones

| # | Milestone | Done when |
|---|---|---|
| M0 | **Scaffold** | Workspace, CI, chromeless window with toolbar and bottom bar, theme, Carbon icons, settings persistence, tray icon, logging |
| M1 | **Read-only inspector** | Displays enumerated (CCD + EDID + DXGI). Graphical canvas (pixels and physical), Tabular view, specs, Specs tab, Identify. Hot-plug refresh. |
| M2 | **Live previews** | WGC per display, frame-rate control, background slowdown, exclusion from own capture, Preview toggle |
| M3 | **Editing** | Staging, drag/snap/guides/nudge, mode/orientation/primary/HDR, validate → apply → countdown → keep/revert, before → after preview, history and undo, table cell editing |
| M4 | **Hardware controls** | DDC/CI brightness, contrast, input and power mode (live). SDR brightness (read, write if feasible). Scale behind confirmation. |
| M5 | **Profiles** | Save, save as, load, manage dialog, stored-settings checkboxes, import/export, missing-display handling |
| M5b | **Extras** | Supported-mode filtering, mirror/duplicate, test patterns, move-windows-on-apply, Find My Mouse, copy specs, link details, nicknames |
| M6 | **Window modes** | Pin, widget mode (taskbar ↔ tray), global shortcuts, blackout overlays, narrow-window collapse |
| M7 | **Interactive** | Hit-test highlight, title tooltip, hint list, click focus, drag move (cross-display), double-click maximize/restore |
| M8 | **Release** | Settings dialog complete, About, changelog, portable zip (single signed `seraphim.exe` + licences) published as a GitHub release, v0.1.0 tag |
| M9 | **Automation** | `seraphim-cli`, with parity with the app, over the same core operations (see below) |

M1–M2 already give a useful read-only tool. Each later milestone adds one capability that
can be tested on its own.

### M9: automation (the CLI)

Goal: let scripts (a Stream Deck button, a show's cue script, a test run) inspect and
drive Seraphim through the same validated operations the UI uses, and let development
sessions test the app without clicking. **The CLI is the whole of it: there is no MCP
server** (decided in v0.2.0; agents can call the CLI like any script).

1. **Headless (done).** `seraphim-cli`: `displays` (JSON: stable keys, modes, rects,
   colour, DDC), `profiles`, `stage <profile>` → the diff as JSON, `validate`
   (`SDC_VALIDATE` only), `edid <key>`. Exit codes and JSON output are the contract.
2. **Asking the running app (done for the first commands).** Blackout, patterns, audience
   marks, timers, profile load, over the local control pipe.
3. **Operations in one place.** What the UI does to staging, profiles, screens, media,
   windows and the soundboard, as one typed operation enum in `seraphim-core`
   (`Stage(Change)`, `LoadProfile`, `Blackout{key,on}`, `Media{…}`, …) with enablement and
   a reason, so the UI and the CLI share one definition and can't drift apart.
4. **Parity with the app.** Every operation reachable from the CLI, plus `state` (what each
   screen shows) and `screenshot <monitor> <file>` (a screen as composed), which the
   automated Windows test (docs/archive/NEXT_UPDATE_NOTES.md, in git history at 41ef908) uses.
5. **Limits.** Local only (a pipe that refuses remote clients), bounded request size, no
   file access except paths the user gave, applying display changes stays behind the
   keep-or-revert countdown in the UI, every write logged in Settings → Debug. Versioned
   contract; invalid, stale and duplicate requests are tested.

---

## 9. Testing

- **`seraphim-core` unit tests** on every OS:
  - EDID: synthetic fixtures in `edid.rs` tests, and real EDIDs (`tests/edid/`, from
    linuxhw/EDID, CC BY 4.0, anonymised) checked against `edid-decode`'s values.
  - Property tests for layout (always touching, never overlapping, primary at the origin).
  - Profile matching, staging diffs and history.
- **`seraphim-win` integration tests** (`#[ignore]` by default, run on a Windows machine with
  `--ignored`): enumerate, round-trip `SDC_VALIDATE`, start and stop capture, DDC read.
- **Manual test matrix before each release:**
  - Single laptop screen; laptop and dock; 3 mixed-DPI displays; portrait.
  - HDR + SDR mix; MST hub; DisplayLink/USB adapters.
  - Hybrid GPU (iGPU + dGPU, as in the mockups).
  - Remote Desktop session; sleep/wake; hot-plug during a staged change and during the
    countdown.
  - Elevated target windows; full-screen exclusive game; DRM video.

---

## 10. Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| **Scale change uses an undocumented CCD call** | Could break in a Windows update | Isolated module, feature flag, version check, confirmation dialog, plain error and link to Windows Settings on failure |
| **No documented API to set SDR white level** | Feature may be read-only | Ship read-only first. Enable writing only on builds where it's verified. |
| **Borderless capture needs a one-time permission** | First run may show the yellow border | Request on first preview. Fall back to the bordered capture if declined. |
| **DDC/CI is slow or unreliable** (docks, MST, DisplayLink, some TVs) | Sliders lag or fail | Worker thread, debounced writes, timeouts. Hide the hardware section when unsupported, with a reason in a tooltip. |
| **Reading some displays' DDC/CI capabilities crashes Windows** (a malformed string, a Windows bug) | The PC goes down, again at each start | Known models never opened; a note round each read turns the model off after a crash, until the person turns it on again |
| **Admin (elevated) windows can't be moved or focused** (Windows security) | Interactive fails on those windows | Detect and show "Requires administrator" in the tooltip. No auto-elevation. |
| **Protected content** (DRM video, some games) captures black | Preview looks broken | Expected behaviour. Show a subtle "protected content" label when the frame is all black and the window is known. |
| **Other always-on-top apps** fight Seraphim or the overlays | Overlay could cover Seraphim | Re-assert z-order on activation and on overlay changes. Overlays are click-through, so the user is never locked out. |
| **GPU / CPU cost of previews** | Battery drain | Frame-rate presets, background slowdown, pause when hidden, GPU downscale before readback |
| **Hot-plug during the countdown** | Revert targets a missing display | Revert applies the snapshot with `SDC_ALLOW_CHANGES`. If it fails, fall back to `SDC_TOPOLOGY_EXTEND` and tell the user. |
| **egui looks different from the mockups** (typography, AA) | Visual drift | Theme tokens in one module. Compare the CI screenshots against the agreed proposals. |

---

## 11. Decisions

1. **Network: the update check, and the remote control's local server.** Seraphim's one
   outgoing request asks GitHub's API
   for the latest release (`win/update.rs`, WinHTTP; once at start, then daily; Settings →
   Window & Tray turns it off). No telemetry or crash upload. Links open in the user's browser. CI
   still checks that no HTTP client crate enters the dependency tree (`cargo deny`).
   The remote control ([docs/proposals/remote-control.md](docs/proposals/remote-control.md)) listens on the local
   network only while switched on (off at every start), behind a PIN; its server is
   hand-written on `std::net`, so the no-network-crates rule stands.
   `seraphim-cli projector` (owner's decision, 2026-12-15) opens a TCP connection to a
   projector's PJLink port when it's run, only to a private or link-local address
   (`core/pjlink.rs`, `std::net`; [docs/proposals/projector-power.md](docs/proposals/projector-power.md)).
   So does the app (owner's decision, 2026-12-23), to an address typed in the PJLink tab: on
   Connect, On, Standby, a loaded setup, and while that display's Inspector is open.
2. **Licence: GNU GPL v3 only** (`LICENSE`, SPDX `GPL-3.0-only`). Bundled third-party assets keep their own licences
   (IBM Carbon icons: Apache-2.0; Inter font: OFL).
3. **Distribution: portable zip only.** One `seraphim.exe` (icon, manifest and version info
   embedded) plus `LICENSE` and third-party notices. No installer and no MSIX.
   - Settings and profiles go in `%APPDATA%\Seraphim`. If a file named `portable` sits next to
     `seraphim.exe`, they go in a `data\` folder beside it instead.
   - "Start with Windows" puts a `Seraphim.lnk` to the exe's current path in the user's
     Startup folder (`shell:startup`), and refreshes it if the exe moved. Per user, no
     registry write and no administrator rights.
   - Removing Seraphim = delete the folder (and the shortcut, which Settings removes when
     you switch it off).
4. **Minimum Windows: 11 24H2.** Microsoft has ended home and Pro support for 22H2 and
   23H2, and 25H2 shares the 24H2 base. This removes the fallback code for the HDR toggle
   and the capture frame-rate limit.
5. **Blackout in the Tabular view:** an eye column after the display name, the same
   toggle as on the canvas and in widget mode.
6. **Joining displays is Seraphim's own.** Windows has no public API to merge displays
   (that's NVIDIA Mosaic / AMD Eyefinity in the driver), so a join changes nothing in
   Windows: windows maximize across the pair (apps' own maximize too, unless it's
   switched off in Settings), and patterns, pictures,
   clocks and masks are drawn once and split. Two displays join when they touch along a
   whole edge (same height side by side, or same width stacked). Projector edge blending
   is an **overlap** both screens show; Seraphim does no software blending. Joins are
   saved in profiles only (not `show.json`), and set the Inspector's new MODE section
   (Duplicate, Join With, Overlap, Fade, Seam Line), above Role; the old Mode is now Display.
   With **Overlap Desktop** the desktop overlaps too, without duplicating windows: the
   following projector shows a live copy of the desktop shifted by the overlap (captured
   and repainted by Seraphim); its far strip goes unseen, as the projectors give it up.
   A GPU driver's own overlap (NVIDIA Mosaic) or a virtual display driver would avoid the
   capture, but aren't Seraphim's to switch on or install.

---

## 12. Starting development

Everything needed is in this repository:

- **Design reference:** the demo's screenshots for what is built
  (`seraphim.exe --demo --screenshots <dir>`; CI takes only the README's picture); `design/mockups/` for proposals. `theme.rs` holds the theme tokens.
- **Icons:** `assets/icons/carbon/` (every Carbon SVG the UI uses, plus licence) and the ꙮ app
  icon in `assets/icon/` (`seraphim.svg`, `seraphim-app.svg`, `seraphim.ico`).
- **Decisions:** section 11 above, and the feature notes in section 1.

### Status

See [`docs/status.md`](docs/status.md).
