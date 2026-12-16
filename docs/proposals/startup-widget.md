# Start in widget mode

| Status | Designed (asked for on 2026-12-16) |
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

## Decided
1. The widget appears on the primary monitor's work area. (2026-12-16)
2. No "Where It Was" option: Off and the eight places only. (2026-12-16)
3. Corners and edges keep a small gap from the work area's edge (the canvas corners'
   14 px), so the frame and shadow aren't cut off. (2026-12-16)
4. Pin is as last set; starting from Windows doesn't change it. (2026-12-16)

## Still open
(nothing)
