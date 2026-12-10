# Status

Current handoff: what works, how it was checked, and what's next. Keep it current; history
lives in Git and `CHANGELOG.md`.

**Milestone:** v0.3.0 started on its own branch (`claude/v0.3.0`, after PR #7's v0.2.1): video volume 0–200 % with fades, no mpv controls over a video, the Interactive tip in the middle of the canvas, and the first bug fixes from the v0.3.0 plan (`docs/plan-v0.3.0.md`: C5 C6 G6 G7 O6 O7 O12 L2 L3 Q2 K1 K3 I2 H7 H8 F6 B11 Q10) — Linux-checked only. Sounds and patterns as numbered files beside the app (`sounds\`, `patterns\`; plan J3), the trimmed pattern list with SMPTE bars and Outline + Blend Check, and the first UI batch, the **Show panel** (plan F–I): Preview | Live per section (core `Screen.staged`, `Screen::live` / `Show::live`, which every screen, tile, screenshot and `seraphim-cli state` use), its title bar and Preview · Black · Live row, the Timer rework (−1 +1 −5 +10, Heads Up / Time's Up / Overtime, PAUSED, marks above the digits, shorter warnings, the G10 keys), Media (X / Y offset, the controls row, cameras and links through mpv), the wide layout, Motion's flash and click — all Linux-checked only (fmt, core and CLI tests, clippy for Windows both ways, two review passes). Since then: the panel's fixed header (Preview and Live pictures, one Preview | Live switch, Black), outline-only switches, square icon buttons, white mask bars, the message as the screen's own (`Screen.message`, shown alone in the middle), and larger countdown digits. Then the rest of the plan (A–Q; K2 dropped), the LCD countdown with pointed segments, and Heads Up / Time's Up. The sounds and patterns are now shipped files in `assets\sounds\` and `assets\patterns\` (made by `tools/make-assets`, in the zip; the exe writes none): a ding, the call bell (one ring, the ding's pitch), the announcement; only a file's leading number counts. The timer is drawn from the UI's font (Segoe UI Bold), glyph outlines filled in core (`core::glyphs`); nothing bundled. Motion became Sync (a clock face for sound / picture lag), the soundboard plays M3U playlists and streams (Ctrl+Shift back / stop, Ctrl+0 stop all, 1 s fades, problems noted on the button), and pattern and media files are checked by their contents (`core::filetype`). Since: patterns in the order Sync (00), Grid (a framing chart file kept at its shape), Color Bars, White, Black, Gray 50 %, Checkerboard; your own sounds in %APPDATA%; a lower two-gong bell; Sync drawn for when it's seen with the click placed by the sound device's clock (WASAPI) and Space's red ghost. Then: the soundboard's Loop (right-click: Play, Loop, Stop, Replace…; a dimmed circle round a looping icon), Sync readings and its ↑/↓ offset (a green ghost, kept in settings), your own patterns 07–99, the Grid's seven-segment numbers, a stopwatch (0, or Timer → Clock → Stopwatch), Black Out All Other Screens (an eye's right-click), Alt+0 … Alt+5 (no pattern; recent media), and `seraphim-cli` on par in the app's words (`sound … loop`, `media`, `blackout others`, `sync offset`, `timer … stopwatch`, `pattern … none`; `state` adds the soundboard and the offset). Then a Show panel batch: one fixed width (the side-by-side layout gone), a line under the header, Reset per section, Live off when a section is empty, Preview ↔ Live fades for the timer and masks, double-click to Live, a dashed border for Preview, the floating panel above overlays and kept in widget mode when pinned; media at any angle, sizes shown, a camera size, Download (yt-dlp) for links; the Checkerboard (06) in Outline's place; the Grid's edge line; the blackout over a video's timer. Evidence: core and CLI tests, clippy for Windows both ways, three review passes; CI green on Windows (fmt, clippy, tests, deny); the latest batch is Linux-checked only (fmt, core and CLI tests, clippy for Windows both ways). Not run on Windows by a person: the 2.5-refresh display delay in `sync::seen_at` needs checking with the ghost on a laptop screen and speakers. Next: the Windows test pass (TESTING.md), then `docs/plan-next.md` (waiting music on button 00, the remote Show panel). Not run on Windows yet. Decided: an empty section in Preview stays there until put Live; one word, Preview (as OBS and vision mixers), for what's set up but not shown. Next UI batch: the canvas (A–B). v0.2.x stays for small fixes. v0.2.1, in progress (feedback on the v0.2.0 demo test; `CHANGELOG.md` lists it); v0.2.0 is what testers have. Changing displays is still off.
**Plan-next 3–6, 2026-12-10 (`docs/plan-next.md`; Linux-checked only: fmt, core and CLI tests, clippy for Windows both ways):** the panic eye also mutes the sound (`masks.rs` `panic`: Windows' mute, faded with the screens; unmuted on the way back only if it muted it), a solid eye (`view--filled`; on, solid red as Mute, as is the Show panel's Black; a tile's eye red when out), and `seraphim-cli panic`; Interactive click moves the pointer (`winlist::move_pointer`, `Command::MovePointer`; skipped in the demo); Show panel Preview off by default (`ui.show_preview`, edits put Live in `Command::Screen`, `Show::all_live` / `holds_in_preview` tested, a checkbox beside Preview under the pictures, the Preview picture crossed out when off, the header and section title rows on two even columns, each section's switch on its title row; the demo walk turns it on for 15–16); duplicate warnings (core `duplicate::problems`, tested) and the YCbCr note in the Inspector. Dropped: a scaling mode for duplicates. Needs checking on Windows: the pointer lands where clicked on scaled and rotated screens, and the new header by eye against the Show panel mockup.

**Code layout and CI views (Linux-checked only: fmt, core and CLI tests, clippy for Windows both ways):** `app.rs` is now `app/` (state and frame loop in `mod.rs`, one file per topic) and the Show panel is `views/pattern_window/` (header, timer, media, masks, patterns); code moved unchanged. The demo screenshot walk also captures the Show panel in Preview and Live, with a clock and a stopwatch, its media (a drawn picture), masks and Black menu, and the panel floating (drawn inside the main window, since eframe can't capture a second window). Looked at from build c980cf1: right, except a tooltip from the test machine's mouse (the walk now keeps the pointer off the window) and the canvas's audio row running under the Pixels button when narrow (fixed; both checked in build f218302, CI green with Apply on). Next: the Windows test pass.
**v0.2.1 (Linux-checked only: fmt, core and CLI tests, clippy for Windows both ways):** window-menu app presets and their Settings editor, Settings search, Identify as a toggle, overlays topmost over the taskbar with Seraphim above them only on a covered screen, the soundboard's new sounds and layout, demo Apply and window actions, the Media section's layout and in-place files, custom masks, Ctrl+W / Ctrl+Shift+W (global widget shortcut now Ctrl+Alt+W), and a workaround for Iris Xe's DX12 corruption of all-clear texels (gfx-rs/wgpu#10651; unverified on that GPU).
**UI batch, 2026-12-09 (`docs/plan-ui-batch.md`; Linux-checked only: fmt, core and CLI tests, clippy for Windows both ways, two review passes):** the bottom bar drops labels in a fixed order when narrow and lines up with the Inspector; the Inspector header shows card and output; profiles save everything (no Stored choice, audience marks stay with the show; schema 2, old files load); typed lengths `7m30`, `90s`; Enter sets, Enter again starts; Tabular sorts and scrolls sideways; number keys select; the on-air dot; timers in window titles; recent messages; dialog buttons in Windows' order; On / Off beside toggles; TEXT3 lighter (contrast test); a focus ring after Tab. Needs checking on Windows: the keycap in the floating panel's title (`1` + U+FE0E + U+20E3, maybe drawn in colour), a drop on the Show panel's Media section (docked and floating), and scene 24-long-names. Not built: Snap Layouts on Maximize (Q42), Ctrl+K (Q22), a full Tab-order pass (Q47).
**Review fixes, 2026-12-08 (Linux-checked only: fmt, core and CLI tests, clippy for Windows both ways):** output windows tick their own clocks (`render_whole`'s `next_in`; the UI thread no longer refreshes them), so a countdown keeps going during a file dialog, and bells more than 3 s late are skipped; `profiles::differences` compares Duplicate (tested); one count, `SeraphimApp::profile_differences`, for the status and Manage Profiles; sounds copied on a worker (`folders::copy_sound`); `show.json` written after a drag, at most every 0.5 s, and on exit; a stopwatch can't be adjusted. Needs checking on Windows: a countdown on a projector while Choose… is open, and the CPU of a 4K clock screen (now one draw a second, from its own thread).

**Windows runs, 2026-11-25 (build 65f7ca6):** both test scripts passed (demo 31/31, real 29/29 on a PC with one screen duplicating another); logs clean. Fixed after them, Linux-checked only: the clock's message in `screenshot`, the ↔ glyph in Shortcuts, the report's middle dot, the demo's blackout-on log line. Also new, Linux-checked only: a duplicate staged to extend shows its preview dimmed and not interactive, and Identify draws it a map of the staged arrangement; `seraphim-cli screenshot --replace` (core `control::save_screenshot`, tested). Open question: Windows showed no version details on the 65f7ca6 exes; the language is now set and CI checks the details after every build. CI can build with Apply on (a `v*-apply*` tag or Run workflow Release name, or Run workflow with Apply ticked; the default build stays without it), for the first test on real monitors. Crash seen on Windows 2026-11-25 (winit unwrapping a stale monitor handle while the displays changed) is patched in `vendor/winit`; the pattern window's pin now keeps the monitor it shows. Monitor join (NEXT_UPDATE_NOTES.md, options 2-4) built, Linux-checked only: core `join` (tested), profiles store joins, Inspector MODE section, windows across the pair, one picture split with the overlap, seam line, Blend Check; video across a join not built (two synced players). Next: TESTING.md "Joined monitors" on two touching monitors, then "Apply" on an Apply build, "New since 65f7ca6" and the checks by eye.
**Checkpoint:** PR #3 on `main` after PR #2: Start with Windows as a Startup folder shortcut, performance work, audio callbacks and volume keys.

## Working

| Milestone | State |
| --- | --- |
| M0 Scaffold | Done |
| M1 Read-only inspector | Done (CCD + EDID + DXGI, canvas, table, specs, Identify, hot-plug); docks and adapters told from the connector, the EDID and the device tree — untested on Windows |
| M2 Live previews | Done (WGC, rate/size control; 8-bit for every screen, only changed regions read back and uploaded — untested on Windows) |
| M3 Editing | Staging, drag/snap/guides/nudge, inspector and table edits, history list and Undo (stages the earlier setup). **Apply and keep-or-revert are built but behind the app's `apply` feature, off by default**, untested on hardware. |
| M4 Hardware | DDC/CI read-only, no DDC writes. Scale: staged from the inspector, table and profiles, applied (Apply builds) through Windows' own DPI-scale request with keep-or-revert — untested on Windows. SDR white level read-only. |
| M5 / M5b | Profiles (save, load, manage, import/export, trash can in the bar; serial-first matching on any port; the active profile restored when its monitor reconnects — untested on Windows), nicknames, size override, test patterns, copy specs, mirroring read-only (changes only via Apply). Move-windows-on-apply not built. |
| M6 Window modes | Done (pin, widget, tray, global shortcuts, blackout) |
| M7 Interactive | Done in the Graphical view and the widget (widget untested on Windows); windows can be sent to another monitor |
| M8 Release | Settings, About, changelog, update check, CI zips with SHA-256 and provenance; GPL v3 (`licenses\LICENSE.txt`), `seraphim.exe--demo.bat` and `seraphim-cli.exe` in the download (one folder, no zip in a zip). No code signing, no v0.1.0 tag yet. |
| Extras | Crash and freeze reports (panics, unhandled exceptions with a watchdog, freezes of 5 s with the UI thread's stack, and Windows' own record for the rest, announced at the next start; untested on Windows), audio controls, demo mode (`--demo`, `--screenshots <dir>`), Find My Mouse, mouse between screens (low-level hook, only while on), own CPU/RAM readout, single instance — the last four untested on Windows. Start with Windows is a `Seraphim.lnk` in the user's Startup folder (no admin; removes the old HKCU Run value; written off the UI thread). Audio follows Windows' change callbacks (no polling; playback polled only while the equalizer shows), and the keyboard's volume keys step Seraphim's volume while it's focused (low-level hook, focus only) — all three untested on Windows |

Saved files: settings, history and profiles are never overwritten when they came from a
newer version, were unreadable, or couldn't be moved aside (docs/architecture.md,
"Persistence").

## Verification

- Development sessions run on Linux: `cargo test -p seraphim-core` and
  `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc`
  (with and without `--all-features`). The app and `seraphim-win` tests only run on Windows.
- CI (windows-latest) runs fmt, clippy (both feature sets), all tests and `cargo deny`,
  and on request builds the zip and demo-mode screenshots.
- Not verified: anything on real monitors since the last Windows run — see
  [`TESTING.md`](../TESTING.md).

## Remaining

- Test on Windows: demo mode first, then real monitors (TESTING.md checklist).
- Then switch Apply on (`apply` feature) and test it with care; then scale and DDC/CI writes.
- Move windows on apply; interactive mode in the widget; code signing. More EDIDs in the
  corpus as monitors turn up (TVs with HDMI 2.1 VRR, DisplayID-only).
- M9 automation: `seraphim-cli` (monitors [--ddc], watch, profiles, stage, validate, edid;
  JSON or `--format table`, exit codes
  2 usage / 3 not found / 4 failed / 5 refused; `--demo` tested on Linux, 10 tests) is in and
  ships in the zip. Untested on Windows: real monitors, DPI awareness, `validate` against
  SetDisplayConfig. Next: one shared operation enum, then CLI parity with the app. No
  MCP server (dropped; PLAN.md, M9).

## v0.2.0 progress

Built and checked on Linux (fmt, core and CLI tests, clippy for Windows with and without
`apply`); nothing in this list has run on Windows yet. Per phase of
[plan-v0.2.0.md](plan-v0.2.0.md):

| Phase | State |
| --- | --- |
| 0 Housekeeping | Done (0.2.0, changelog, testing section) |
| 1 Bugs | Pin widget-only and overlays below Seraphim; screenshots setting; staging reflow and placed positions (property-tested); duplicate width; demo windows, output and slider; grid on whole pixels. **Not reproduced here:** icon rectangles, Inspector tab shift, Motion glitch |
| 2 Polish | Done: hand cursor, unselectable labels, dashed Apply, dropdown widths, menu widths, text halo, title/subtitle alignment, eye sizes, read-only canvas, nickname in place, Copy as Markdown, widget (outline, Pin icon, safe area, resize grip, FPS menu and readout, Esc twice), Settings (About first with changelog and update check, section titles, nav border), tray menu, Identify |
| 3 Audio | Done (peak-meter equalizer, solid red mute, unmute to 10 %, volume ramp) |
| 4 Find My Mouse, frame rate | Done (combinable triggers, own section, crosshair ring; 30 fps adaptive; FPS readout) |
| 5 Window control | Done except **windows in profiles** (not built) |
| 6 Undo / Redo | Done (staging stack, History dividers); `history.json` unchanged |
| 7 Show state | Done with a change of approach: the output window is the existing GDI pattern window, now drawing every layer (core `show::compose`), and masks are click-through blackout strips; **DirectComposition was not used** (couldn't be tried here), so pattern fades and media crossfades aren't built; blackout fades are (layered alpha). Audience marks, panic eye, tiles, `show.json` restore: done |
| 8 Pattern window, clock, masks | Done. The pattern window floats as its own OS window (docked beside the Inspector on request); keys over a tile (Ctrl+B, timer start/pause/reset/±minutes) |
| 9 Media | Done: recent media with previews (video frames too), dropping on a tile, SVG, % size; pictures through WIC (HEIC, AVIF, JPEG XL, TIFF, RAW with their codecs), animated GIF/WebP/APNG; crossfades between patterns and pictures (CPU blend in the output window); video by mpv (found beside Seraphim, one folder up, or PATH) or Windows, with loop, mute, play/pause, seek, fits, the clock over it, and its player let go after 30 s paused. **Not built:** crossfades into or out of video, fade-in over the desktop |
| Extra: soundboard | Done: ding, bells, announcement (shipped files), own slots, Ctrl+1…9, crossfade, volume (MFPlay) |
| 10 CLI control, DDC writes | CLI control done (pipe, tests); DDC/CI brightness and contrast writes done, in `apply` builds only (debounced to 10 Hz); loading a profile sets its saved values — untested on hardware |
| 11 Release | This table; TESTING.md v0.2.0 section; Windows run still to do |

## Next action

Run the TESTING.md checklist on a Windows 11 machine, starting with
`seraphim.exe --demo`, and record results here. New and never run: video (with and
without mpv), WIC pictures and animations, crossfades, typed countdowns, the clock over a
video, the long-pause still, the soundboard, Borderless, and the floating pattern window. For PR #3 in particular: Start with
Windows (no admin prompt, `shell:startup`), the Audio section (volume keys with Seraphim
in front and behind, changes from the Windows flyout showing at once, a headset plugged
in), the canvas dot grid at 100 %, 125 % and 150 % scaling, and that the DirectX 12, power-saving
renderer starts everywhere (note memory use against the `main` build).
