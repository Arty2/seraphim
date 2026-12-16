# Anticipated monitors

| Status | Idea (asked for on 2026-12-16, after the canvas ruler's diagonal shipped in v0.4.17) |
|---|---|
| Size | Medium–Large (a placeholder in the setup's file, matching on connect, the Inspector's Match With) |
| Depends on | The canvas ruler's diagonal (v0.4.17); disconnected monitors in a setup (v0.4.15–v0.4.17) |
| Related | [device-control.md](device-control.md) (the empty number square) |
| Mockups | [canvas-dimensions.html](../../design/mockups/canvas-dimensions.html) shows the diagonal without the button |
| Breaks a rule | none |

## Why
To design a setup before its monitors are there: a projector hired for an event, a
screen that arrives tomorrow, a venue's monitor known only by its size. Today a setup
holds only monitors that were connected once; the rest can't be placed until they're
plugged in.

## The idea
- A diagonal ruler line's rectangle gets a monitor button left of its length (the
  length stays horizontal). Pressing it adds an **anticipated monitor** to the current
  setup, the rectangle's size and place: in Pixels its resolution, in Physical its
  size in millimetres (and a resolution guessed at the others' density, editable).
- It shows as a disconnected monitor does (dashed outline, header, Inspector), with no
  make or serial: a name ("Monitor 3", renamable), its resolution, its size if known.
  The Show panel, the eye and the role work on it as on any disconnected monitor.
- When a monitor that no setup knows connects, Seraphim tries the anticipated ones of
  the current setup: same resolution first (either way round), then the closest
  physical size and shape. One clear match takes it over: the anticipated entry gets the
  real monitor's key, keeping its place, role and show. Otherwise the Inspector of the
  new monitor (and of each anticipated one) offers **Match With** and a list.

## Options weighed
- **A placeholder key** in the setup's display list (no make or serial, a generated id):
  smallest change to the file; the matching code must never pair it by model or port.
- **A separate list** of anticipated monitors in the setup: cleaner, but every place that
  walks a setup's displays (canvas, table, Inspector, Apply, CLI) learns a second list.

## Decided
(nothing yet)

## How it fits the code
`core/profiles.rs` (`ProfileDisplay` or a new list; `match_monitors` must skip
placeholders; a `PROFILE_SCHEMA` bump and a round-trip test), staging (adding one is a
queued change, as Remove from Setup is), `views/measure.rs` (the button), the canvas's
disconnected outlines and the Inspector (Match With), hot-plug handling in the app.

## Phases
| | What | Checked by |
|---|---|---|
| 1 | The placeholder in the setup file, drawn as a disconnected monitor | core round-trip tests; by eye |
| 2 | The ruler's monitor button adds one (queued, Apply saves it) | by eye |
| 3 | Matching on connect, and Match With in the Inspector | core matching tests; on Windows with a real monitor |

## Still open
- In Physical, which resolution does an anticipated monitor get until it's matched?
- Does a match need confirming, or only when there's more than one candidate?
- Can an anticipated monitor be made from the Inspector or the table too, not only the ruler?
