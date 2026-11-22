# Seraphim — technical plan

Seraphim is a small, floating Rust app for Windows 11. It shows live previews of every
connected monitor, shows what each monitor reports about itself, and lets you arrange,
tune, black out and save display setups. Through the previews you can also focus, move
and maximize windows.

The UI is specified by the mockups in [`design/mockups/`](design/mockups/README.md).
This document covers how to build it.

---

## 1. Scope

### In v1
- **Views:** a Graphical canvas (monitors drawn to scale in pixels or physical size) and
  a Tabular view (no Interactive, thumbnails at a fixed 1 fps, one column per spec
  including model, brand, size, port and graphics card). Specs are always visible, and live previews can be toggled.
- **Previews:** live per-monitor previews with an adjustable frame rate. They are
  hidden from Seraphim's own capture, and HDR screens are tone-mapped so they display correctly.
- **Inspector sidebar:**
  - *Settings tab:* connection, mode, colour and monitor hardware.
  - *Specs tab:* identity, panel, colour capability, connection and raw EDID.
- **Editing:**
  - *Staged, then Apply with a 15 s keep-or-revert countdown:* layout, primary display,
    resolution, refresh rate, orientation, scale and HDR.
  - *Live:* monitor brightness, contrast and input via DDC/CI, and SDR brightness.
- **Staged review:** a Staged button with a count opens the list of staged changes; each
  can be removed individually. While it's open, Apply becomes Confirm.
- **Spec search:** a link icon next to the model opens
  `https://duckduckgo.com/?q=<brand>+<model>+specifications` in the default browser
  (`ShellExecuteW`). Seraphim itself only asks GitHub for new releases.
- **Physical size override:** in the sidebar's Settings tab, diagonal (inches) and
  width × height (cm), linked by the panel's aspect ratio so editing one updates the others.
  Defaults and placeholders come from the EDID estimate. Overrides are stored per
  `MonitorKey` in settings and only affect how Seraphim draws monitors (Physical canvas,
  pixel density shown in the Specs tab). They never change the monitor's resolution or any
  Windows setting. The section sits right after Mode and is shown in both Pixels and
  Physical views.
- **Shape preview:** any staged change that alters a monitor's shape (orientation,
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
- **Always a way out:** if a blackout covers the monitor Seraphim's window is on, minimizing
  is disabled. While Task Manager (`taskmgr.exe`) is open, all blackout overlays are hidden
  and new ones can't be turned on.
- **Supported modes only:** the Resolution dropdown lists only resolutions the monitor and
  driver report as supported (CCD target modes / `EnumDisplaySettingsExW`), native marked;
  Refresh Rate lists only the rates valid for the chosen resolution. No custom modes.
- **Mirror / duplicate:** drag one tile onto another (or a sidebar "Mirror" dropdown)
  to stage a clone group; the mirroring monitor's header floats above the source's,
  linked badge-to-badge by a cable (no stacked tile). Applied with the normal
  validate → apply → countdown flow (CCD clone paths share a source).
- **Test patterns:** a square swatch button in the sidebar header (right of the blackout eye)
  opens a picker: None, Colour Bars, White, Red, Green, Blue, Grey 50%, Gradient, Grid,
  Outline (white border and diagonals on black, for geometry and overscan), and **Image**. Image uses a picture file (PNG, JPEG, BMP, WebP) chosen with
  **Choose…**; a **Folder** button opens the saved-patterns folder; shown with **Tile** (repeated at 1:1 pixels from the top-left), **Fit** (whole image,
  letterboxed) or **Cover** (cropped to fill). The chosen
  file is copied to `%APPDATA%\Seraphim\images\` (or `data\images\` in portable mode), remembered
  app-wide in `seraphim.conf` along with the scaling choice, and is not stored in profiles. The swatch
  shows a miniature of the active pattern or image, or an empty square crossed by both
  diagonals when none is shown. The pattern opens as a borderless, topmost, capture-excluded
  window on that monitor with no on-screen text; ← → cycle and Esc closes.
- **Move windows on apply:** after a layout or topology change, windows keep their monitor
  and relative position; any window left off-screen is moved onto the nearest visible monitor.
- **Cursor locator:** a global shortcut (default Ctrl+Shift+L) draws an expanding ring
  around the pointer on its screen for ~1 s and highlights that monitor's tile.
- **Copy specs:** a Copy button on the sidebar's tab row (shown while the Specs tab is open)
  and an icon at the top right of the Tabular view copy all monitor details as plain text or
  Markdown (one monitor or all).
- **Link details** (Specs tab, read-only): colour format (RGB / YCbCr 4:4:4 / 4:2:2 / 4:2:0),
  bits per channel and DSC where Windows reports them (`DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2`,
  `IDXGIOutput6::GetDesc1`); shown as "Not reported" otherwise.
- **Monitor nicknames:** set a monitor's nickname with the nickname button (Carbon `text--wrap`) in the sidebar header (e.g. "Left Dell"). Stored per
  `MonitorKey` in `seraphim.conf`; shown as the title everywhere, with the model moving into
  the subtitle.
- **Localisation-ready:** all UI text goes through Fluent (`fluent-bundle`) message files in
  `assets/i18n/<lang>/seraphim.ftl`. v1 ships English; other languages are drop-in files.
- **Primary display:** a rounded-square marker before each monitor's title; clicking it
  stages "make primary" and turns it into a ★.
- **Arranging:** dragging with snap-to-touch and alignment guides, arrow-key nudging,
  a before → after preview of Apply, and undo history.
- **Profiles:** save, load and manage. Monitors are matched by EDID identity. Profiles
  include brightness and contrast, plus input if you opt in.
- **Interactive mode:** hover highlights a window, click focuses it, drag moves it (also
  across monitors), and double-click maximizes or restores it.
- **Blackout:** a per-monitor black overlay. Clicks pass through it, Seraphim stays above it,
  and it is hidden from Seraphim's capture.
- **Identify:** shows a large number on each screen.
- **Widget mode:** previews only, no taskbar button. Interactive, pin and per-monitor
  blackout controls appear on hover.
- **Window:** custom chrome (no standard title bar), pin on top, always-on tray icon,
  global shortcuts.
- **App info:** Settings window, changelog popover and About page.

### Not in v1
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
| Rust | Latest stable (edition 2024) |
| DPI | Per-monitor-v2 awareness, declared in the app manifest |
| CI | GitHub Actions on `windows-latest`. Checks (`fmt`, `clippy -D warnings`, `test`, `cargo deny`) on PRs and pushes to `main`. Release builds for x64 (uploaded as artifacts) only on request: manual run, a PR with the `build` label, or a `v*` tag (which also publishes a GitHub Release). Windows only. Code signing is still to do (M8). |

### Crates

| Purpose | Crate |
|---|---|
| UI | `eframe` / `egui` with the `wgpu` backend; `egui_extras` with `svg` and `image` for Carbon icons |
| Windows APIs | `windows` (Win32 Devices.Display, Graphics.Dxgi/Direct3D11/Dwm/Gdi, UI.WindowsAndMessaging, UI.HiDpi, Graphics.Capture WinRT) |
| Tray / global shortcuts | `tray-icon`, `global-hotkey` |
| Persistence | `serde`, `serde_json`, `directories` |
| Localisation | `fluent-bundle`, `unic-langid` |
| Images (test pattern) | `image` (PNG/JPEG/BMP/WebP decoding) |
| Markdown (changelog) | `egui_commonmark` |
| Errors / logs | `thiserror`, `anyhow` (app only), `tracing`, `tracing-appender` (rolling file in `%LOCALAPPDATA%\Seraphim\logs`) |
| Build resources | `winresource` (embeds `assets/icon/seraphim.ico`, version info, manifest) |
| Tests | `insta` (snapshots for EDID decoding), `proptest` (layout maths) |

EDID decoding is our own small module (base block, CTA-861 HDR static metadata, DisplayID
size). It is easier to fuzz and test than an external crate, and we only need a subset.

---

## 3. Repository layout

```
oculi/
├─ Cargo.toml                 # workspace
├─ CHANGELOG.md               # compiled into the app (include_str!)
├─ PLAN.md
├─ design/mockups/            # visual reference (HTML + PNG)
├─ assets/
│  ├─ icons/carbon/          # the Carbon SVGs the UI uses + Apache-2.0 licence (present)
│  ├─ fonts/                  # Inter (OFL) fallback if Segoe UI Variable is missing
│  └─ icon/                  # ꙮ app icon: seraphim.svg (glyph), seraphim-app.svg (tile), seraphim.ico (16–256 px)
├─ crates/
│  ├─ seraphim-core/             # pure Rust logic, no Windows API calls
│  │  ├─ model.rs             # Monitor, Mode, Topology, MonitorKey, StagedChange, Profile
│  │  ├─ edid.rs              # EDID parser
│  │  ├─ layout.rs            # snapping, touch constraint, normalisation, guides, physical scale
│  │  ├─ staging.rs           # diffing current vs target, change list, "Apply will change"
│  │  ├─ profiles.rs          # matching, partial matches, serialisation (versioned schema)
│  │  ├─ history.rs           # undo snapshots
│  │  └─ settings.rs
│  ├─ seraphim-win/              # every unsafe Windows call lives here
│  │  ├─ topology.rs          # CCD query/apply/validate, change notifications
│  │  ├─ identity.rs          # target names, EDID from registry, DXGI adapter + output desc
│  │  ├─ color.rs             # advanced colour / HDR get+set, SDR white level
│  │  ├─ scale.rs             # undocumented DPI-scale get/set (isolated, feature-flagged)
│  │  ├─ ddc.rs               # DDC/CI via dxva2 on a worker thread
│  │  ├─ capture.rs           # Windows.Graphics.Capture sessions + GPU downscale/tonemap
│  │  ├─ windows_ops.rs       # window enumeration, hit-test, move, focus, maximize
│  │  ├─ overlay.rs           # blackout + identify overlay windows
│  │  └─ shell.rs             # taskbar visibility, topmost, DWM corners, affinity
│  └─ seraphim-app/              # egui UI + app state machine (binary "seraphim")
│     ├─ main.rs
│     ├─ app.rs               # top-level state, command dispatch
│     ├─ theme.rs             # tokens from design/mockups/styles.css
│     ├─ chrome.rs            # custom title bar, resize edges, toolbar
│     ├─ views/{canvas,table,inspector,bottom_bar,widget}.rs
│     ├─ dialogs/{settings,profiles,changelog}.rs
│     └─ icons.rs             # Carbon SVGs via include_bytes!
└─ .github/workflows/ci.yml
```

All Windows FFI lives in `seraphim-win`. This keeps `unsafe` code in one place, and
`seraphim-core` (the logic most worth unit-testing) stays free of FFI.

---

## 4. Architecture

```
            ┌───────────────────────── seraphim-app (UI thread, egui) ─────────────────────────┐
            │  AppState { topology, monitors, staged, history, profiles, settings, ui }     │
            │        ▲ events                                        │ commands             │
            └────────┼────────────────────────────────────────────────┼─────────────────────┘
                     │ crossbeam channels                             ▼
 ┌───────────────────┴──────┐  ┌───────────────────┐  ┌──────────────────────┐  ┌───────────────┐
 │ Display watcher          │  │ Capture workers   │  │ DDC worker           │  │ Overlay thread│
 │ WM_DISPLAYCHANGE,        │  │ one WGC session   │  │ serial I²C calls     │  │ blackout +    │
 │ monitor device arrival → │  │ per monitor; GPU  │  │ (~40–60 ms each),    │  │ identify      │
 │ re-query CCD + identity  │  │ downscale → frame │  │ debounced slider     │  │ windows, own  │
 └──────────────────────────┘  │ slot (latest-wins)│  │ writes               │  │ message loop  │
                               └───────────────────┘  └──────────────────────┘  └───────────────┘
```

- **UI thread:** runs egui, owns `AppState`, and never blocks on I/O.
- **Commands** (`ApplyStaged`, `SetBrightness(..)`, `MoveWindow(..)`, …) go to the
  workers. Results come back as **events**.
- **Frames:** each capture worker writes its newest downscaled frame into a single
  "latest wins" slot. The UI uploads it to an egui texture once per UI frame, so a stalled
  capture never blocks the UI.
- **Topology refresh:** on any display change, the watcher rebuilds the `Monitor` list
  and reconciles it with staged changes. Staged changes for a monitor that disappeared are
  dropped, with a notice in the bottom bar.

### Core types (sketch)

```rust
pub struct MonitorKey { mfg: [u8;3], product: u16, serial: Option<u32>, serial_str: Option<String> }
pub struct Monitor {
    key: MonitorKey,            // stable across reboots/ports; fallback: device path
    number: u8,                 // Windows "Display N"
    target: TargetRef,          // adapter LUID + target id (volatile)
    source: SourceRef,
    friendly_name: String, brand: String, model: String,
    adapter_name: String,       // "NVIDIA GeForce RTX 4070"
    output: OutputTech,         // DisplayPort / HDMI / Internal / …
    rect: IRect, primary: bool, orientation: Rotation, mode: Mode, scale_pct: u16,
    color: ColorState,          // HDR supported/enabled, bpc, encoding, luminance, primaries, SDR white
    physical_mm: Option<(u16,u16)>,
    ddc: Option<DdcState>,      // brightness, contrast, input, MCCS version
    edid: Option<Vec<u8>>,
}
pub enum StagedChange { Position{..}, Primary{..}, Mode{..}, Orientation{..}, Scale{..}, Hdr{..}, Enabled{..} }
```

---

## 5. Feature → Windows API

| Feature | Implementation |
|---|---|
| Enumerate displays | `QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS)` for paths and modes. `DisplayConfigGetDeviceInfo` with `GET_SOURCE_NAME` and `GET_TARGET_NAME` gives the friendly name, EDID manufacturer and product IDs, the monitor device path and `outputTechnology` (the port). |
| EDID | Map the target's `monitorDevicePath` to its device instance (SetupAPI, `GUID_DEVINTERFACE_MONITOR`), then read `Device Parameters\EDID` from the registry. Parse in `seraphim-core::edid`. |
| Graphics card | Adapter LUID → `IDXGIFactory6::EnumAdapterByLuid` → `DXGI_ADAPTER_DESC1.Description` |
| Colour info | `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2`. `IDXGIOutput6::GetDesc1` gives bits per colour, colour space, primaries, and min/max/full-frame luminance. |
| HDR on/off | `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` |
| SDR brightness | Read with `GET_SDR_WHITE_LEVEL`. Writing has no documented API (see risks): ship it read-only unless the undocumented setter passes the test matrix. |
| Layout, primary, mode, orientation | Build a target config from the current paths. Check it with `SetDisplayConfig(…, SDC_VALIDATE)`, then apply with `SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES`. Add `SDC_SAVE_TO_DATABASE` only after the user presses **Keep**. Primary = the source at (0,0), so normalise all positions. |
| Scale | Undocumented `DisplayConfigGetDeviceInfo`/`SetDeviceInfo` types −3 / −4 (relative DPI steps). Isolated in `scale.rs` behind a feature flag and a confirmation. |
| Monitor brightness / contrast / input | `dxva2`: `GetPhysicalMonitorsFromHMONITOR`, `Get/SetVCPFeature` with VCP `0x10` (brightness), `0x12` (contrast), `0x60` (input). The capabilities string gives the list of inputs. Runs on the DDC worker, with writes debounced to ~10 Hz. |
| Live preview | Windows.Graphics.Capture: `IGraphicsCaptureItemInterop::CreateForMonitor` → `Direct3D11CaptureFramePool::CreateFreeThreaded` (BGRA8, or FP16 on HDR screens). Settings: `IsBorderRequired = false` after `GraphicsCaptureAccess::RequestAccessAsync(Borderless)`; `IsCursorCaptureEnabled` follows the setting; `MinUpdateInterval` sets the frame rate. GPU downscale to tile size, HDR → SDR tone-map, then copy to a staging texture and upload to egui (≈ 640×360 × 3 monitors × 30 fps is cheap). Later: zero-copy through a shared texture into wgpu. |
| Hide Seraphim from its own previews (always on) | `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` on the main window, widget, overlays and dialogs. The tile draws an outline + ꙮ at the window's rect (`DWMWA_EXTENDED_FRAME_BOUNDS`). |
| Identify | One temporary topmost, click-through, no-activate window per monitor, drawn with a large number for ~2 s |
| Blackout | One black window per blacked-out monitor, with `WS_EX_LAYERED | WS_EX_TRANSPARENT` (clicks pass through), `WS_EX_NOACTIVATE` and `WS_EX_TOOLWINDOW`, `HWND_TOPMOST`, and `WDA_EXCLUDEFROMCAPTURE` so previews still show the real content (drawn dimmed). Seraphim re-asserts its own topmost position above the overlays after each change. Overlays are cleared on exit and are not saved in profiles. |
| Interactive: hit-test | Preview point → desktop point using the monitor rect. `EnumWindows` in z-order. Skip invisible, cloaked (`DWMWA_CLOAKED`) and tool windows, Seraphim and the overlays. Window bounds come from `DWMWA_EXTENDED_FRAME_BOUNDS`. Tooltip = window title only. |
| Interactive: actions | **Click** → `SetForegroundWindow` (allowed, because Seraphim received the last input). **Drag** → `SetWindowPos` (a maximized window is restored first, then re-maximized on the target monitor). **Double-click** → `ShowWindow(SW_MAXIMIZE / SW_RESTORE)`. Raise capture fps while dragging. |
| Pin on top | `SetWindowPos(HWND_TOPMOST / HWND_NOTOPMOST)` |
| Widget mode | Resize to widget layout. Remove the taskbar button with `ITaskbarList::DeleteTab` (or toggle `WS_EX_TOOLWINDOW` with a hide/show). Restore on exit. |
| Tray | `tray-icon`, always visible. Left-click restores or focuses the full window. |
| Custom chrome | eframe `ViewportBuilder::with_decorations(false)`. The title strip uses `ViewportCommand::StartDrag` and the edges `BeginResize`. Rounded corners via `DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND)`. Double-click on the strip maximizes. |
| Display change detection | `WM_DISPLAYCHANGE` plus `WM_DEVICECHANGE` for monitor interfaces → debounce 300 ms → re-query |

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
   reboot or display re-detection restores the previous config. The snapshot is also written
   to disk and offered for restore on next launch.

### Layout maths (`seraphim-core::layout`, fully unit-tested)
- **The desktop is continuous:** a dropped monitor snaps so it shares an edge segment with
  at least one other monitor. Overlaps are resolved by pushing along the drag axis.
- **Alignment guides:** edges and centres within a snap threshold (in screen px, from
  Settings → Canvas). No distance readouts.
- **Arrow keys:** slide along the shared edge, 1 px per press (Shift: 10 px).
- **Normalise:** translate so the primary display is at (0,0).
- **Physical scale:** size each monitor from EDID mm, keep each monitor's own pixel layout
  relationships, and add a header/specs gutter between rows. The canvas is only
  approximately to scale vertically.

### Profiles
- JSON in `%APPDATA%\Seraphim\profiles\*.json`, with `schema_version`.
- **Matching:** monitors are matched by `MonitorKey`, with the setting "Model + serial"
  (default) or "Model only".
- **Missing monitors:** the profile is shown as "N missing". Loading applies what matches.
- **Loading** stages the display settings. DDC brightness and contrast (and input, if
  stored) apply live after **Keep**.
- **Import/export:** single-file profile bundles.

### Settings file
- `seraphim.conf` (TOML) in `%APPDATA%\Seraphim\`, or beside the exe in portable mode, next
  to `profiles\`. It has a `schema_version` and is written atomically (temp file + rename) on
  every change.
- On load, every value is checked against its allowed range or set of options. Values out of
  range are clamped to the nearest bound (e.g. a revert countdown below 15 s becomes 15 s);
  unknown enum values and keys fall back to defaults; a file that doesn't parse is renamed to
  `seraphim.conf.bad` and defaults are used. Each fix is logged.
- **Reset Defaults** rewrites the file with defaults (profiles are untouched).

### History and undo
Each **Keep** pushes `{time, description, before_snapshot}`. Undo reapplies the snapshot
through the same Apply and countdown flow. The history size is set in Settings → Safety.

---

## 7. UI implementation notes

- **Theme tokens** come straight from `design/mockups/styles.css`:
  - Backgrounds `#1c1c1c` / `#232323` / `#2b2b2b`, lines `#363636` / `#444`.
  - Text `#e4e4e4` / `#a8a8a8` / `#7a7a7a`, accent `#4589ff`.
  - Buttons: radius 6, height 34, icon-only buttons 34 × 34.
  - Monitors, number badges and tooltips: radius 0.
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
  - Monitor titles and subtitles cut off with "…", and the full text shows on hover.
- **Version** comes from `env!("CARGO_PKG_VERSION")`. Clicking it opens the
  `CHANGELOG.md` popover. A blue dot appears on first run after an update.
- **About** shows the title, version, the two-line description, `https://heracl.es/seraphim`,
  changelog, licences and the credit line.

---

## 8. Milestones

| # | Milestone | Done when |
|---|---|---|
| M0 | **Scaffold** | Workspace, CI, chromeless window with toolbar and bottom bar, theme, Carbon icons, settings persistence, tray icon, logging |
| M1 | **Read-only inspector** | Monitors enumerated (CCD + EDID + DXGI). Graphical canvas (pixels and physical), Tabular view, specs, Specs tab, Identify. Hot-plug refresh. |
| M2 | **Live previews** | WGC per monitor, frame-rate control, background slowdown, exclusion from own capture, HDR tone-map, Preview toggle |
| M3 | **Editing** | Staging, drag/snap/guides/nudge, mode/orientation/primary/HDR, validate → apply → countdown → keep/revert, before → after preview, history and undo, table cell editing |
| M4 | **Hardware controls** | DDC/CI brightness, contrast and input (live). SDR brightness (read, write if feasible). Scale behind confirmation. |
| M5 | **Profiles** | Save, save as, load, manage dialog, stored-settings checkboxes, import/export, missing-monitor handling |
| M5b | **Extras** | Supported-mode filtering, mirror/duplicate, test patterns, move-windows-on-apply, cursor locator, copy specs, link details, nicknames |
| M6 | **Window modes** | Pin, widget mode (taskbar ↔ tray), global shortcuts, blackout overlays, narrow-window collapse |
| M7 | **Interactive** | Hit-test highlight, title tooltip, hint list, click focus, drag move (cross-monitor), double-click maximize/restore |
| M8 | **Release** | Settings dialog complete, About, changelog, portable zip (single signed `seraphim.exe` + licences) published as a GitHub release, v0.1.0 tag |

M1–M2 already give a useful read-only tool. Each later milestone adds one capability that
can be tested on its own.

---

## 9. Testing

- **`seraphim-core` unit tests** on every OS:
  - EDID fixtures: a corpus of real EDIDs, with snapshot tests of the decoded output.
  - Property tests for layout (always touching, never overlapping, primary at the origin).
  - Profile matching, staging diffs and history.
- **`seraphim-win` integration tests** (`#[ignore]` by default, run on a Windows machine with
  `--ignored`): enumerate, round-trip `SDC_VALIDATE`, start and stop capture, DDC read.
- **Manual test matrix before each release:**
  - Single laptop screen; laptop and dock; 3 mixed-DPI monitors; portrait.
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
| **Admin (elevated) windows can't be moved or focused** (Windows security) | Interactive fails on those windows | Detect and show "Requires administrator" in the tooltip. No auto-elevation. |
| **Protected content** (DRM video, some games) captures black | Preview looks broken | Expected behaviour. Show a subtle "protected content" label when the frame is all black and the window is known. |
| **Other always-on-top apps** fight Seraphim or the overlays | Overlay could cover Seraphim | Re-assert z-order on activation and on overlay changes. Overlays are click-through, so the user is never locked out. |
| **GPU / CPU cost of previews** | Battery drain | Frame-rate presets, background slowdown, pause when hidden, GPU downscale before readback |
| **Hot-plug during the countdown** | Revert targets a missing monitor | Revert applies the snapshot with `SDC_ALLOW_CHANGES`. If it fails, fall back to `SDC_TOPOLOGY_EXTEND` and tell the user. |
| **egui looks different from the mockups** (typography, AA) | Visual drift | Theme tokens in one module. Compare screenshots against `design/mockups/png/`. |

---

## 11. Decisions

1. **Network: the update check only.** Seraphim's one network request asks GitHub's API
   for the latest release (`win/update.rs`, WinHTTP; once at start, then daily; Settings →
   Window & Tray turns it off). No telemetry or crash upload. Links open in the user's browser. CI
   still checks that no HTTP client crate enters the dependency tree (`cargo deny`).
2. **Licence: MIT** (`LICENSE`). Bundled third-party assets keep their own licences
   (IBM Carbon icons: Apache-2.0; Inter font: OFL).
3. **Distribution: portable zip only.** One `seraphim.exe` (icon, manifest and version info
   embedded) plus `LICENSE` and third-party notices. No installer and no MSIX.
   - Settings and profiles go in `%APPDATA%\Seraphim`. If a file named `portable` sits next to
     `seraphim.exe`, they go in a `data\` folder beside it instead.
   - "Start with Windows" writes the exe's current path to
     `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, and refreshes it if the exe moved.
   - Removing Seraphim = delete the folder (and the Run entry, which Settings removes when
     you switch it off).
4. **Minimum Windows: 11 24H2.** Microsoft has ended home and Pro support for 22H2 and
   23H2, and 25H2 shares the 24H2 base. This removes the fallback code for the HDR toggle
   and the capture frame-rate limit.
5. **Blackout in the Tabular view:** an eye column after the display name, the same
   toggle as on the canvas and in widget mode.

---

## 12. Starting development

Everything needed is in this repository:

- **Design reference:** `design/mockups/` — open `seraphim.html` with the query strings in its
  README, or look at `png/`. `styles.css` holds the theme tokens to port into `theme.rs`.
- **Icons:** `assets/icons/carbon/` (every Carbon SVG the UI uses, plus licence) and the ꙮ app
  icon in `assets/icon/` (`seraphim.svg`, `seraphim-app.svg`, `seraphim.ico`).
- **Decisions:** section 11 above, and the feature notes in section 1.

### Status

**M0, M1 and M2 done**, plus the Settings window (M8) early so Settings → Debug exists,
and the `design/audio` branch: audio controls (`design/audio.md`), the Tabular column and
toolbar changes, and read-only mirroring on the canvas.
Seraphim is Windows-only: there is no Linux build or CI job.

- `seraphim-core`: `settings.rs`, `paths.rs`, `shortcut.rs`; `model.rs` (Monitor, keys,
  derived names/sizes/density, spec-search URL), `edid.rs` (base block, CTA-861 HDR static
  metadata, colorimetry, HDMI Forum VRR; DisplayID is detected but not decoded),
  `vendors.rs` (PNP ids), `gamut.rs` (xy coverage of sRGB/P3), `layout.rs` (physical layout
  that never overlaps, canvas fit with header/spec bands; property-tested).
- `seraphim-win`: `display.rs` (CCD paths/modes, target and source names, EDID from
  `HKLM\…\Enum\DISPLAY\…\Device Parameters`, DXGI adapter names and `GetDesc1` colour,
  `ADVANCED_COLOR_INFO_2` declared locally, SDR white level, `GetDpiForMonitor` scale),
  `watcher.rs` (hidden window, 300 ms debounce, re-enumerates on its own thread),
  `overlay.rs` (Identify), `shell.rs` (+ Start with Windows via HKCU Run).
- `seraphim-app`: canvas tiles (header, spec lines, selection, compact header), Tabular
  view, inspector tabs from `specs.rs` (shared with Copy), Identify, spec search, Settings
  window with every section wired to `seraphim.conf`, Debug report (`debug.rs`).
- Previews (M2): `seraphim-win/capture.rs` runs one MTA thread with one D3D11 device; each
  monitor has a free-threaded WGC frame pool (BGRA8, or FP16 scRGB when HDR is on).
  Frames are copied into a mip-mapped texture, downscaled with `GenerateMips` (no
  shaders), read back from one small staging texture and converted on the CPU
  (`seraphim-core/pixels.rs`: BGRA swizzle, f16 decode, LUT tone-map with a soft knee
  above SDR white). Pacing uses `MinUpdateInterval` plus a per-session interval check;
  borderless capture is requested once. The app picks rate and size per frame
  (`previews.rs`): toolbar fps, Tabular 1 fps at 136 px, Settings → Preview background
  rule and quality (tile width × 0.5 / 1 / 1.5). Upload is a CPU copy per new frame;
  zero-copy into wgpu is still a later optimisation.
- Self marker: egui has no difference blend, so Seraphim's outline and ꙮ are drawn in
  black or white depending on the preview's brightness under the window (a stand-in
  for the inverted colours in §1).
- Audio (`design/audio.md`): `seraphim-win/audio.rs` (COM MTA thread, polls every 200 ms,
  `IPolicyConfig` for the default output, isolated in a `policy` submodule);
  `seraphim-core/audio.rs` (state, output↔monitor matching by PnP container id, then name);
  `views/audio.rs` (controls, S-curve or external badge with equalizer, Tabular Audio bar,
  Sound cells). Monitors' container ids come from `CM_Get_DevNode_PropertyW`.
- Mirroring (read-only until editing): CCD paths sharing a source form a clone group
  (`model::assign_mirrors`). Cloned targets share the source's GDI name, so each mirror
  gets the next unused display number. The canvas draws a mirror as a tile collapsed to its
  header (bordered box) above-left of the source, with a cable; Identify puts mirrored boxes side by side.
- Profiles (M5) and extras (M5b) are in: `seraphim-core/profiles.rs` (JSON per profile,
  matching by model+serial or model, import/export bundle), nicknames and size overrides in
  `[monitors."<id>"]` of `seraphim.conf`, test patterns (`core/patterns.rs`,
  `win/pattern.rs`) and the cursor locator (global hotkey).
- M3, safe half: `core/layout.rs` (snap on drop, guides, contact-keeping nudge,
  normalisation), `core/staging.rs` (target per monitor, diff → `Change` list with
  per-change revert, reshape on rotation/resolution, positions compared after the shared
  offset, profile staging), `core/history.rs`, supported modes via
  `EnumDisplaySettingsEx` (read-only). Canvas drag/guides/nudge, inspector dropdowns, ☐ →
  primary, Staged popover, Discard. `win/apply.rs` (snapshot, `SDC_VALIDATE`, apply,
  restore, HDR) and the keep-or-revert countdown are built behind the app's `apply`
  feature, **off by default**, until tested on hardware; mirroring (topology) changes
  return "not supported yet" there.
- Also in: History list and Undo (stages the earlier setup; `history.json`), table cell
  editing, read-only DDC/CI (`core/ddc.rs` capabilities parser, `win/ddc.rs` worker,
  never writes), widget mode (`views/widget.rs`, `ITaskbarList` for the taskbar button),
  global shortcut editing.
- Also in: blackout (`win/overlay.rs` `Blackout`, Task Manager check by window class),
  interactive mode in the Graphical view (`win/winlist.rs`), mirroring changes in Apply
  (clone groups rebuilt in `win/apply.rs`), demo mode (`--demo`, `--screenshots <dir>`;
  `core/demo.rs`, `app/demo.rs`) with CI screenshots.
- Not yet: Apply switched on (M3), scale changes, DDC/CI writes (M4), interactive mode
  in the widget.
- Inter isn't bundled after all: Windows 11 24H2+ always ships Segoe UI Variable and Segoe
  UI, and egui's own fonts cover the rare case where neither loads.
- The app can only be run and its tests executed on Windows; this repo's development
  sessions verify with `cargo clippy --target x86_64-pc-windows-msvc` and core tests.
  `seraphim-win` has `#[ignore]` integration tests (`cargo test -p seraphim-win -- --ignored`).

Next: test on Windows (TESTING.md: demo mode first, then real monitors), then switch Apply
on (the `apply` feature) and test it with care; then scale and DDC/CI writes.

Original suggestion for the first session: milestone M0 — create the Cargo workspace from section 3, the
chromeless eframe window with the toolbar and bottom bar from the mockups, theme tokens,
Carbon icon loading, `seraphim.conf` load/validate/save, the tray icon, logging, and CI
(`windows-latest`).
