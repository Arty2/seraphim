# winit 0.30.13, patched for Seraphim

The crate as published on crates.io (0.30.13), with one change in
`src/platform_impl/windows/monitor.rs`:

- `MonitorHandle::name` returns `None`, `native_identifier` an empty string, and
  `MonitorHandle::size` 0 × 0 when `GetMonitorInfoW` fails, instead of panicking.

Why: while Windows changes the displays (an applied setup, a duplicate turned into an
extended screen, a monitor plugged in or out), the window's monitor handle can be stale
for a moment, and `GetMonitorInfoW` fails with error 1461 ("Invalid monitor handle").
egui-winit reads `window.current_monitor().size()` on every frame, so the unpatched crate
crashed Seraphim then (seen 2026-11-25:
`winit-0.30.13\src\platform_impl\windows\monitor.rs:171:51`).

Remove the `[patch.crates-io]` entry in the workspace `Cargo.toml` and this folder once a
winit release no longer unwraps there.
