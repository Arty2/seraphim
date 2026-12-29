# Architecture

How Seraphim's code fits together, and where to start for common changes. Scope and
decisions are in [`PLAN.md`](../PLAN.md); what's done is in [`status.md`](status.md).

## Crates

```
seraphim-cli  (binary "seraphim-cli": JSON for scripts and agents; reads; control
               commands ask the running app to act, over its local pipe; `projector`
               talks PJLink to a projector on the local network)
   ├──▶ seraphim-win (Windows only)  └──▶ seraphim-core

seraphim-app  (binary "seraphim": egui UI, AppState, startup)
   ├──▶ seraphim-win   (every Windows API call; all `unsafe`)
   │       └──▶ seraphim-core
   ├──▶ seraphim-remote (the remote's server and web page)
   │       └──▶ seraphim-core
   └──▶ seraphim-core  (pure Rust logic, no FFI)
```

| Crate | Owns | Must not |
| --- | --- | --- |
| `seraphim-core` | Domain types (`model.rs`), EDID, layout maths, staging diffs, profiles, history, settings and their files, paths, demo data | Call Windows APIs, depend on `windows`, egui or the other crates. Builds and tests on any OS. |
| `seraphim-win` | All FFI: CCD, DXGI, WGC capture, DDC/CI, audio (COM), overlays, shell, WinHTTP update check and download, window list | Hold UI state or egui types. `compile_error!` on non-Windows. |
| `seraphim-remote` | The remote: HTTP/1.1 and Server-Sent Events over `std::net`, sessions, the page (`web/`, embedded). TLS and random numbers are handed to it (`Secure`, `Config::random`) | Reach the show itself: it passes on `control::Request`s and is given a `State`. Load anything from another host. Builds and tests on any OS. |
| `seraphim-cli` | Commands, arguments, the JSON contract (DTOs, `"version": 2`, exit codes); `Source` trait with `Demo` and the Windows system; control requests sent to the running app (`Source::control`), which `Source::start` starts in the tray when it isn't running; `projector` (PJLink over `std::net`, local addresses only, its transcript in the reply) | Change displays or write files itself (control commands only ask the app, which applies its usual rules). Logic beyond translating: staging and matching stay in core. Builds on any OS (`--demo`). |
| `seraphim-app` | `AppState` (`app/`), views, dialogs, theme, i18n, tray, hotkeys | Call `windows` directly. User data (settings, history, profiles, exports) goes through core's `write_atomic` |

`unsafe` exists only in `seraphim-win`. Rules that cross crates are checked by `cargo deny`
(`deny.toml`: no HTTP/TLS client crates, allowed licences).

## Files

```
crates/
├─ seraphim-core/src/
│  ├─ model.rs      Monitor, MonitorKey, Mode, Rotation, mirrors, derived names/sizes
│  ├─ filewatch.rs  a data file deleted while running (show.json, seraphim.conf) → reset
│  ├─ edid.rs       EDID parser (base block, CTA-861 HDR, colorimetry, VRR)
│  ├─ vendors.rs    PNP vendor ids          gamut.rs   sRGB/P3 coverage
│  ├─ layout.rs     snapping, guides, nudge, normalisation, canvas fit (property-tested)
│  ├─ staging.rs    Staging (target per monitor), planned and matched monitors → Change list, per-change revert
│  ├─ grace.rs      a disconnected display held in place for a delay; the connection log
│  ├─ leaving.rs    a disconnected display's windows: which were on it, where they go, which return
│  ├─ camera_effects.rs  the camera effects by name, a set of them
│  ├─ duplicate.rs  why a duplicate may not work (other card, USB, rate, HDR, shape)
│  ├─ join.rs       two monitors joined into one screen: can_join, span (slices, overlap),
│  │                work area, where a maximized window goes across, crop
│  ├─ history.rs    undo entries, a change not kept yet; seraphim.history.toml
│  ├─ profiles.rs   ProfileStore (profiles\*.json), matching, import/export bundles
│  ├─ settings.rs   Settings, seraphim.conf (TOML) read/validate/write; write_atomic
│  ├─ paths.rs      DataDirs (%APPDATA% or portable data\)
│  ├─ shortcut.rs   global-shortcut and keystroke strings   ddc.rs  MCCS capabilities parser
│  ├─ ddc_guard.rs  models whose DDC/CI read takes Windows down: known ones, a note round
│  │                each capabilities read, seraphim.ddc.toml
│  ├─ ddc_read.rs   what to read from a monitor, try again and keep, over a Reader trait
│  ├─ show.rs       each screen's layers (clock/countdown, mask, media, pattern, blackout),
│  │                audience marks, composition to pixels, show.json
│  ├─ control.rs    seraphim-cli → app requests and replies (JSON lines)
│  ├─ pjlink.rs     PJLink projector protocol: greeting, MD5 digest, requests, replies,
│  │                Session over Read + Write with a transcript (digest left out)
│  ├─ projector.rs  a display's projector: a thread per address (connect, on, standby,
│  │                outlasting its silence), Vault for passwords, addresses, Epson's EDID
│  ├─ winactions.rs window menu keystrokes and per-app preferred action
│  ├─ placement.rs  where the floating Show panel goes (the main window's monitor)
│  ├─ rate.rs       adaptive preview frame rate
│  ├─ locks.rs      taking a lock a panic left poisoned   backoff.rs  waits between tries
│  ├─ resizing.rs   waiting for a window to take the size asked for
│  ├─ audio.rs      audio state, output↔monitor matching
│  ├─ output_wake.rs when the soundboard keeps the sound output awake, and how long a
│  │                sound waits for a quiet one to wake
│  ├─ music/        the waiting music, made as it plays (queue.rs: the pieces played and
│  │                picked ahead, Back and a pick from the popup)
│  ├─ video_sync.rs videos in sync: which belong together, the clock they keep with, and what brings a
│  │                player back to it (`Follower`, over mpv's pipe)
│  ├─ mp4.rs        how long a file's picture track is   subtitles.rs  a video's subtitles
│  ├─ clicks.rs     a click told from a double-click, and a long press (timing only)
│  ├─ virtuals.rs   virtual screens (A, B…; V1, V2 in files): ids, keys, sizes, where the canvas has them
│  ├─ remote/       the remote: PIN and attempts, devices file, state sent to a device,
│  │                which requests one may send (mod.rs), its stills
│  │                (picture.rs), the videos devices play (videos.rs), the live
│  │                picture's colors and MP4 (live.rs), what a device shares, as a film for mpv
│  │                (share.rs), QR code
│  ├─ patterns.rs   test-pattern definitions  pixels.rs  BGRA conversion, changed regions
│  ├─ charuco.rs    the ChArUco board: OpenCV's DICT_4X4_1000 (charuco/dict.rs), a block of ids per screen
│  ├─ pointer.rs    the user's pointer's fill and edge colours, read from its picture
│  ├─ update/       release JSON parsing, version comparison; the updater's checks
│  │                (attest.rs: Sigstore bundle; unzip.rs; install.rs: swap, undo, rollback)
│  ├─ focus.rs      the Show panel's section with the focus: pointer and CLI
│  ├─ findmouse.rs  Find My Mouse trigger detector (Ctrl twice, shake) and ring timing
│  ├─ usage.rs      own CPU % / RAM % from process samples
│  ├─ published.rs  worker → UI state, copied only when its revision moved
│  └─ demo.rs       made-up monitors for --demo
├─ seraphim-win/src/
│  ├─ display.rs    CCD enumerate, names, EDID from registry, DXGI colour, DPI
│  ├─ watcher.rs    display-change window, debounced re-enumeration; displays on or off
│  ├─ capture.rs    WGC sessions on one D3D11 device, GPU downscale, readback
│  ├─ apply.rs      snapshot, SDC_VALIDATE, apply, restore, HDR (app's `apply` feature)
│  ├─ credentials.rs  projectors' passwords in Credential Manager (core's Vault)
│  ├─ ddc.rs        DDC/CI worker, guarded reads and writes   audio.rs  COM audio worker, IPolicyConfig
│  ├─ overlay.rs    Identify and blackout windows (also mask bars; fades)
│  ├─ pattern.rs    each screen's output window (pattern, or clock over media; message
│  │                text), on-screen arrow
│  ├─ video.rs      video in an output window: mpv.exe (--wid, JSON control pipe) when
│  │                installed, else MFPlay; nothing decoded by Seraphim. The pipe's thread keeps mpv with
│  │                its group's clock (`Video::follow`)
│  ├─ camera_effects.rs  Windows Studio Effects: what a camera offers, kept on while it plays
│  ├─ sound.rs      soundboard player thread (MFPlay, one sound at a time, crossfades;
│  │                a silent stream keeps the output awake, a sound's end plays out)
│  ├─ control.rs    the control pipe (Seraphim.<session>), server and client
│  ├─ dll.rs        Windows' libraries loaded from System32 before one beside the exe could be
│  ├─ job.rs        programs that end with Seraphim (mpv)
│  ├─ maximize.rs   apps' own maximize taken across a joined pair (window events)
│  ├─ leaving.rs    the thread that notes where windows are and moves them for core's leaving.rs
│  ├─ winlist.rs    window enumeration, focus, move, window menu commands, keystrokes
│  ├─ shell.rs      taskbar, Start with Windows, message boxes   os.rs  Windows build check
│  ├─ update.rs     WinHTTP update check thread; the updater's download
│  ├─ findmouse.rs  low-level keyboard (+ mouse, only when needed) hooks for Find My Mouse
│  ├─ pointer.rs    the system arrow's picture → its colours (kept while Find My Mouse hides it)
│  ├─ volume_keys.rs  volume keys while focused (low-level keyboard hook)
│  ├─ usage.rs      sampling thread: GetProcessTimes, K32GetProcessMemoryInfo
│  ├─ live.rs       a display's live picture for devices: capture.rs, then Windows'
│  │                H.264 encoder
│  ├─ tls.rs        the remote's TLS 1.2 (Schannel) and its certificate; the PC's addresses
│  └─ instance.rs   single instance: named mutex + message-only window
├─ seraphim-remote/
│  ├─ src/          lib (listener, connections, devices), http, serve (routes), video (files, in
│  │                parts), live (a display's picture, handed on), share (a device's camera or
│  │                screen, kept for the players), words
│  ├─ web/          the page: app.js, face.js (the timer's face, as core's), draw.js,
│  │                video.js (a video behind the drawing, in step with the PC's),
│  │                live.js (the desktop behind it, through Media Source Extensions),
│  │                share.js (this device's camera or screen, encoded and sent)
│  └─ examples/demo.rs  a made-up show, to try the page without Windows
│     (docs/devices-protocol.md: what a device sends and gets)
└─ seraphim-app/src/
   ├─ main.rs       args (--demo, --screenshots), logging, settings load, eframe start
   ├─ app/          AppState: owns everything below, update loop, persistence (mod.rs);
   │                one file per topic: commands (dispatch), outputs (screen windows),
   │                masks, restack, media, video_sync (the groups), screen_media (each screen's own
   │                media, Sync Settings), downloads, audio, joins, profile, apply,
   │                windows, keys, mouse, show, control (seraphim-cli and
   │                devices), remote (starts and feeds the server), shares (what devices share,
   │                as media), virtuals, marks, ddc
   │                (what the DDC/CI worker reads and is kept from)
   ├─ views/        canvas, table, inspector, bottom_bar, edit, audio, patterns, widget,
   │                pattern_window/ (the Show panel: header, timer, media, masks,
   │                patterns), layers (screen layers on tiles), find_mouse (the
   │                arrow), usage (the readout), projector (the PJLink tab), power
   │                (Standby / Power On: the Inspector's header, an off projector)
   ├─ dialogs/      settings, profiles, keep (keep-or-revert), exit, confirm (audience)
   ├─ specs.rs      spec sections shared by the inspector and Copy
   ├─ previews.rs   capture rate/size per frame      debug.rs  Settings → Debug report
   ├─ app/live.rs, app/thumbs.rs  a display's live picture, and its small stills, for devices
   ├─ theme.rs, widgets.rs, icons.rs, fonts.rs, chrome.rs (title bar, toolbar)
   ├─ i18n.rs       Fluent; strings in assets/i18n/en/seraphim.ftl
   ├─ tray.rs, hotkeys.rs, errors.rs
   └─ demo.rs       demo-mode driver and CI screenshots
```

## Threads and state

```
UI thread (egui) ── owns AppState: monitors, Staging, History, profiles, Settings, view state
   ▲ request_repaint() + shared "latest" slot / mpsc
   │
   ├─ watcher     display changes → re-enumerate (debounced 300 ms)
   ├─ capture     one MTA thread, one WGC session per monitor; latest frame wins
   ├─ ddc         serial I²C reads
   ├─ audio       COM MTA; sleeps until Windows' volume/device callbacks or a command;
   │              polls playback every 200 ms only while the equalizer could show
   ├─ volume-keys LL keyboard hook, only while the window has focus
   ├─ overlays    Identify, blackout, test patterns, Find My Mouse's on-screen arrow
   ├─ update      one request at start, then daily
   ├─ update-download  only when the user clicks Update: the zip, then its attestation
   ├─ find-mouse  LL keyboard hook; LL mouse hook only for Shake, while the ring is up, or
   │              while a Ctrl tap is under way (Ctrl+click isn't a tap; a timer drops it);
   │              starts the on-screen arrow (pattern.rs ScreenRing, own thread) when hidden
   ├─ maximize-across  window events (SetWinEventHook, out of context), only with a joined
   │              pair and Maximize across Joined Displays on
   ├─ camera-effects  only while a camera with effects on plays: holds it open with them
   ├─ usage       wakes every 2 s; repaints the UI only if the readout changed and is shown
   ├─ control-pipe  one request at a time from seraphim-cli; hands it to the UI thread
   │              and waits up to 2 s for its answer
   ├─ remote      while Devices is on: a listener and a thread per connection; a request
   │              waits for the UI thread's answer, as the control pipe's
   ├─ mpv-feed    while a display has what a device shares: writes it to mpv, one per display
   ├─ live-display  while a device watches an audience display whose desktop shows: one
   │              per display, 30 pictures a second, with a capture thread of its own
   └─ single-instance  message-only window; a second launch posts "come forward"
```

- The UI thread owns all authoritative state and never blocks on I/O. Workers get
  commands over `std::sync::mpsc`, publish results into a shared slot (or channel) and
  call a repaint callback; the UI reads them on its next frame.
- One copy per Windows session: `main.rs` takes `Local\Seraphim.SingleInstance` before
  anything else; a second launch posts to the first and exits. `--demo` is exempt.
- A display change re-enumerates monitors; `Staging::reconcile` drops staged changes for
  monitors that left.
- Staged edits never touch the system. Only `win/apply.rs` changes displays, and only in
  builds with the app's `apply` feature (on by default; `--no-default-features` leaves it out).

## Persistence

| File | Owner | Format | On a bad or newer file |
| --- | --- | --- | --- |
| `seraphim.conf` | `core/settings.rs` | TOML, `schema_version` | Not TOML or not UTF-8 → renamed `.bad`. Newer → read what's understood, copied to `seraphim.conf.v<N>` first. If the rename/copy fails or the file can't be read, settings aren't saved that session. |
| `profiles\*.json` | `core/profiles.rs` | JSON, `schema_version` | Newer or broken → not loaded, and `ProfileStore::save` refuses to write over it |
| `seraphim.history.toml` | `core/history.rs` | TOML `{schema_version, unconfirmed, entries}`; `unconfirmed` is written before Apply and leaves on Keep or Revert | Invalid or newer → renamed `.bad`; if that fails, history isn't saved that session |
| `show.json` | `core/show.rs` | JSON `{schema_version, screens, audience}` | Invalid or newer → renamed `.bad`; an empty show |
| `seraphim.devices.toml` | `core/remote/devices.rs` | TOML: the devices that joined, each with a hash of its token | Invalid or newer → renamed `.bad`; one that can't be read is left, and nothing is remembered that session |

All writes go through `settings::write_atomic` (temp file, `sync_all`, rename). Copies kept
aside never replace earlier ones (`settings::aside_path`: `.bad`, `.bad.2`, …). Fixes from
loading name monitors with `settings::redacted_id`, since they appear in Settings → Debug. There is no
backwards compatibility for older formats before v0.1.0 ships.

### Logs

`logs\seraphim.<UTC date>.log`, one a day, a week kept. A day's stops at 10 MB with a line that says so (`core/logcap.rs`), so all
of them stay under 70 MB whatever repeats. Settings → Debug has the last 50 warnings and errors, each cut at 1,000 characters; a device's
Debug, its page's last 3 errors, in its memory only. mpv writes none.

### Crash reports

`logs\crash-<UTC date>-<time>.txt`, one per crash, formatted by `core/crash.rs`:

- **Panics:** the app's panic hook (`main.rs`) writes one straight to its file, with
  paths redacted.
- **Unhandled Windows exceptions:** `win/crash.rs`'s filter writes one, and the pointer is
  put back if Find My Mouse had it hidden (panics do this too). A watchdog thread
  ends the process if the filter gets stuck on a lock the faulting thread held.
- **Crashes neither can see** (stack overflow, fail-fast, a hang): `logs\running.txt` is
  written at start and removed when `main` returns. If it's still there at the next
  start, that run's Windows record ("Application Error" 1000 / "Application Hang" 1002
  in the Application log, matched by process id) becomes a report. With no record, a
  warning says the run ended without one.

- **Freezes:** `win/freeze.rs` pings the window (`WM_NULL`, 5 s timeout) once a second
  from its own thread. When it doesn't answer, it suspends the UI thread just long
  enough to unwind its stack (x86-64), then the app (`app/freeze.rs`) writes a "freeze"
  report with what the UI thread last noted it was doing (`freeze::doing`: a command's
  variant name or a step of the frame), and appends how long it took once the window
  answers again.

New reports are logged once at start (an error after an unclean exit, else a warning:
a background panic the run survived), renamed `.seen.txt`, and the newest goes into
Settings → Debug's copy. The newest 10 are kept. Release builds keep line tables in
`seraphim.pdb`, uploaded by CI as a separate symbols artifact.

## Implementation notes

- **Previews:** `seraphim-win/capture.rs` runs one MTA thread with one D3D11 device; each
  monitor has a free-threaded WGC frame pool, always BGRA8: Windows converts HDR screens
  itself (previews don't need accurate colour, and it's half the data of FP16). Frames
  are copied into a mip-mapped texture and downscaled with `GenerateMips` (no shaders).
  Only the rectangles Windows reports as changed (`DirtyRegionMode::ReportOnly`, 24H2)
  are copied to the staging texture, read back, converted (`seraphim-core/pixels.rs`)
  into the monitor's `Mirror` (its latest preview image) and handed to the UI, which
  uploads them with `set_partial`. The whole image goes instead when Windows doesn't
  report regions, after a resize, when the UI has no texture of that size, and every
  2 s as a safety net. Pacing uses `MinUpdateInterval` plus a per-session interval
  check (dropped frames' regions carry over); borderless capture is requested once. While
  there are previews the thread looks once a second whether the driver has dropped the
  device (`Gpu::lost`), and makes it and the sessions again, waiting longer between tries. The
  app picks rate and size per frame (`previews.rs`): toolbar fps, Tabular 1 fps at
  136 px, Settings → Preview background rule and quality (tile width × 0.5 / 1 / 1.5).
  Zero-copy into wgpu is still a later optimisation.
- **Self marker:** egui has no difference blend, so Seraphim's outline and ꙮ are drawn in
  black or white depending on the preview's brightness under the window (a stand-in
  for the inverted colours in PLAN.md §1).
- **Audio** (design: git history, `design/audio.md` at 7dfb656): `seraphim-win/audio.rs` (COM MTA thread woken by change
  callbacks, `IPolicyConfig` for the default output, isolated in a `policy` submodule);
  `seraphim-core/audio.rs` (state, output↔monitor matching by PnP container id, then name);
  `views/audio.rs` (controls, S-curve or external badge with equalizer, Tabular Audio bar with the panic button,
  Sound cells). Monitors' container ids come from `CM_Get_DevNode_PropertyW`.
- **Mirroring:** CCD paths sharing a source form a clone group
  (`model::assign_mirrors`). Cloned targets share the source's GDI name, so each mirror
  gets the next unused display number. The canvas draws a mirror as a tile collapsed to its
  header (bordered box) above the source's header or under its labels, with no line to it; Identify puts mirrored boxes side by side.
  A mirror staged to extend gets its tile back in its staged place, its preview (still the
  source's picture) dimmed and not interactive until Apply; Identify adds a map of the
  staged arrangement under its label (`Staging::extend_maps`), since its own number can't
  stand on a desktop of its own yet.
- **Joined monitors** (`core/join.rs`): Seraphim's own, never sent to Windows. `app.joins`
  holds them (saved only in profiles; an unsaved one counts as an unsaved change). A
  join is in effect while both monitors are connected and touch along a whole edge
  (`join::span`). A joined screen's layers are copied to its partner on every change
  (`mirror_to_partner`); each output window renders the pair's picture
  (`render_whole` at the span's size) and keeps its slice (`join::crop`), the overlap
  shown on both. Mask bars, tile previews and screenshots use the same slices. Maximize
  spans the pair's work area: with Settings → Application → Maximize across Joined
  Displays on, `win/maximize.rs` hears of any window Windows maximized on one of the two and
  resizes it across both, still maximized, so the app's own Restore puts it back
  (`join::MaximizeArea`); with it off, only Maximize in Seraphim does it
  (`winlist::place`, `app.spanned`). The seam lines are `overlay::SeamLine`
  strips (`Span::seam_lines`: one per screen, or the overlap's two edges on each). A negative `overlap_px` is a **gap** (bezel compensation): the
  picture is wider than the pair and the strip behind the frames is left out.
  Video and the Sync pattern stay per screen.
  **Overlap Desktop** (`win/overlap.rs`): the following screen of an overlapping pair is
  covered by a click-through, capture-excluded window showing both screens captured at
  full size (Windows.Graphics.Capture, `Span::desktop_copies` for the regions). All on
  the GPU: each frame's part is copied into a canvas texture, the canvas into a
  DirectComposition swap chain, and presented; nothing is read back. Stacked under
  Seraphim's own overlays (`Overlay::Desktop`).
- **What wins on a screen:** blackout, then a test pattern, then mask bars, then the clock,
  timer and media. `show::compose` draws in that order, and `restack` raises the overlay
  windows in the same order (`Overlay`, `overlay_layers`), after any blackout, pattern or
  mask change, and again whenever the foreground window changes (the taskbar raises
  itself then). An output window ignores Windows' own raise when it's clicked or
  focused (`WM_WINDOWPOSCHANGING`), so only `restack` orders it. Blackouts fading out
  stay in the order, and keep Seraphim above them, until they close.
- **Sounds and patterns folders:** `assets\sounds\` and `assets\patterns\` beside the
  exe (`DataDirs::sounds` / `patterns`), shipped in the release zip. The files are made
  by `tools/make-assets/make_assets.py` (Python, stdlib only) and committed; `build.rs`
  copies them beside a local build, CI into the zip, and demo mode into its temp folder.
  Seraphim never writes them: a missing sound is an empty button, a missing pattern
  file black. Your own sounds (dropped or chosen) go to `DataDirs::own_sounds`
  (`%APPDATA%\Seraphim\assets\sounds\`), beside the app only when that can't be
  written; per button yours comes first (`core::sounds::merged`). Files are numbered:
  a sound's number is its button (`core::sounds::slot_of`, `slots`), a pattern's its place
  in ← → order from 00 (`core::pattern_files`). `app::folders` rescans both every 2 s on
  a worker, reads the playlists there, and keeps the SVGs in memory (`Svgs`, shared with
  the output windows' render, drawn with resvg stretched to the screen unless the file
  keeps its shape, `pattern_files::stretches`) and their tile previews (egui temp data).
- **Sync timing:** one clock for every Sync screen (`win::pattern::sync_epoch`, an
  `Instant` and the same moment on QPC). Each frame is drawn for when it will be seen
  (`core::patterns::sync::seen_at`: 2.5 refreshes after its vertical blank, the
  compositor's two plus half a scan to the middle). The click plays from its own WASAPI
  stream (`win::sync_audio`), each one placed at the sample `IAudioClock` says is heard
  on the second (`sync::click_value`); a stream whose device goes is started again.
- **Output windows and capture:** left out of captures like Seraphim's other windows (the
  canvas draws their layers itself, `views::layers`), except while a video plays in one:
  Seraphim can't draw the video, so the window is captured and the tile's preview shows
  it.
- **Libraries come from System32:** a DLL planted beside the exe must not run. The build scripts
  link both exes with `/DEPENDENTLOADFLAG:0x800` (CI: `scripts/check-load-flag.py`); what
  dependencies load by name while running is loaded first by `win::dll`; and wgpu is told to use Windows' shader
  compiler, or it would look for `dxcompiler.dll` (`gpu_options`). Look again when updating wgpu, winit or muda.
- **Patched dependency:** `vendor/winit` is winit 0.30.13 with stale monitor handles
  read as empty instead of panicking (`[patch.crates-io]` in the workspace `Cargo.toml`;
  `vendor/winit/SERAPHIM.md` says what and when to drop it). It's excluded from the
  workspace, so not linted or tested as ours.
- **Fonts:** Segoe UI Variable / Segoe UI from `C:\Windows\Fonts`; Inter isn't bundled
  (Windows 11 24H2+ always ships them, and egui's own fonts cover the rare miss).

## Where to start

| To add… | Start in | Then | Tests |
| --- | --- | --- | --- |
| A setting | `core/settings.rs`: field + `visit` (range/options) | `dialogs/settings.rs` row; strings in `seraphim.ftl` | `settings.rs` tests (clamping, round-trip) |
| A monitor fact | `core/model.rs` (`Monitor`), read in `win/display.rs` | `specs.rs` (inspector + Copy), `debug.rs` if not personal; `core/demo.rs` | `model.rs`/`edid.rs` tests |
| A staged change kind | `core/staging.rs` (`Change`, setter, `changes`, `revert`) | `win/apply.rs`, inspector/table control, history description | `staging.rs` tests |
| A profile field (a setup, as the UI says) | `core/profiles.rs` (+ `PROFILE_SCHEMA` if meaning changes) | stage it in `Staging::stage_profile`; Manage Setups checkbox | `profiles.rs` round-trip and matching tests |
| A Windows call | a module in `seraphim-win` behind a safe API | caller in `app/` or a view | `#[ignore]` hardware test in that module |
| A background worker | `seraphim-win` module with `start(on_change)` | own it in `AppState`; read its slot in `update` | — |
| A view or panel | `app/views/` (draw from `AppState`, return intents) | wire in `app/mod.rs`; tokens from `theme.rs`, controls from `widgets.rs` | check visually: `--demo`, CI screenshots |
| A global input gesture | `core/findmouse.rs` (`Detector`, pure, tested) | `win/findmouse.rs` hook procs stay trivial | `findmouse.rs` tests |
| Something a device may do | `core/control.rs` (the request, for `seraphim-cli` too), allowed in `core/remote/mod.rs` | `remote/web/app.js`; try it with `cargo run -p seraphim-remote --example demo` | `remote/tests/server.rs`; an example in `tests/vectors.rs` and a line in `docs/devices-protocol.md`; `node --test crates/seraphim-remote/web/face.test.mjs crates/seraphim-remote/web/share.test.mjs` |
| A string | `assets/i18n/en/seraphim.ftl` | `i18n.t("id")` | `i18n.rs` test checks the file parses |
