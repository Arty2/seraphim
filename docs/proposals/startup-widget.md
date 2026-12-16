# Start in widget mode

| Status | Idea (asked for on 2026-12-16) |
|---|---|
| Size | Small (a setting, a dropdown, the widget placed once at start) |
| Depends on | Start with Windows (`window.start_with_windows`, the `--tray` start) |
| Related | — |
| Mockups | — |
| Breaks a rule | none |

## Why
For a PC that always runs a show: after Windows starts, Seraphim comes up as the widget
in a known corner, instead of only in the tray.

## The idea
- A setting under Settings → Application, right under Start with Windows, and enabled
  only while that is on: **Start in Widget Mode**, a dropdown, not a toggle.
- Its options, in this order: **Off** (the default: start in the tray, as today),
  **Center**, **Top Center**, **Bottom Center**, **Top Left**, **Top Right**,
  **Bottom Left**, **Bottom Right**.
- Only the start from Windows (`--tray`) uses it; starting Seraphim by hand opens it as
  it does now.
- In the saved settings: a `choice!` (`off`, `center`, `top_center`, …) in
  `WindowSettings`, its writer, reader and round-trip test.

## Still open
- Which monitor: the primary's work area (suggested), or the one the widget was last on.
- A further option **Where It Was** (the widget keeps its place already), after Off.
- The gap from the screen's edge for the corners and edges: the snap gap Windows uses,
  or none.
- Whether a pinned widget (always on top) starts pinned.
