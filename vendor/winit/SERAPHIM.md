# winit 0.30.13, patched for Seraphim

The crate as published on crates.io (0.30.13), with two changes.

In `src/platform_impl/windows/window.rs`:

- A window made with `with_transparent(true)` is made with `WS_EX_NOREDIRECTIONBITMAP`
  (as `with_no_redirection_bitmap(true)` does), and so without the blur-behind region.

Why: Seraphim's see-through widget presents through a DirectComposition visual (wgpu's
`DxgiFromVisual`, `main.rs` `gpu_options`). With a redirection bitmap the window also
keeps a GDI surface under that visual, sized as the window was made; where the widget
is clear it showed as a white rectangle from the top-left corner (2026-12-15, Intel
GPU). eframe can't pass winit's Windows-only attributes, so it's set here.

In `src/platform_impl/windows/monitor.rs`:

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
