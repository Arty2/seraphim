# Anticipated displays

| Status | Built (v0.4.17; asked for on 2026-12-16) |
|---|---|
| Size | Medium–Large (a placeholder in the setup's file, matching on connect, the Inspector's Match With) |
| Depends on | The canvas ruler's diagonal (v0.4.17); disconnected displays in a setup (v0.4.15–v0.4.17) |
| Related | [device-control.md](device-control.md) (the empty number square) |
| Mockups | [anticipated-monitors.html](../../design/mockups/anticipated-monitors.html); [canvas-dimensions.html](../../design/mockups/canvas-dimensions.html) for the diagonal |
| Breaks a rule | none |

## Why
To design a setup before its displays are there: a projector hired for an event, a
screen that arrives tomorrow, a venue's display known only by its size. Today a setup
holds only displays that were connected once; the rest can't be placed until they're
plugged in.

## The idea
- A diagonal ruler line's rectangle gets a display button left of its length (the
  length stays horizontal). Pressing it adds an **anticipated display** to the current
  setup, the rectangle's size and place: in Pixels its resolution, in Physical its
  size in millimetres (and a resolution guessed at the others' density, editable).
- It shows as a disconnected display does (dashed outline, header, Inspector), with no
  make or serial: a name ("Display 3", renamable), its resolution, its size if known.
  The Show panel, the eye and the role work on it as on any disconnected display.
- When a display that no setup knows connects, Seraphim tries the anticipated ones of
  the current setup: same resolution first (either way round), then the closest
  physical size and shape. One clear match takes it over: the anticipated entry gets the
  real display's key, keeping its place, role and show. Otherwise the Inspector of the
  new display (and of each anticipated one) offers **Match With** and a list.

## Options weighed
- **A placeholder key** in the setup's display list (no make or serial, a generated id):
  smallest change to the file; the matching code must never pair it by model or port.
- **A separate list** of anticipated displays in the setup: cleaner, but every place that
  walks a setup's displays (canvas, table, Inspector, Apply, CLI) learns a second list.

## Decided
1. Until it's matched, an anticipated display placed in Physical is Full HD (1920 × 1080);
   placed in Pixels, it has the rectangle's resolution. (2026-12-16)
2. A match isn't confirmed when one placeholder fits; it is when more than one does.
   (2026-12-16)
3. Once matched it's a standard display of the setup, with an indicator that it was
   matched from a placeholder. (2026-12-16)
4. Placeholders are made only from the ruler's rectangle, not from the Inspector or the
   table. (2026-12-16)

## How it fits the code
`core/profiles.rs` (`ProfileDisplay` or a new list; `match_monitors` must skip
placeholders; a `PROFILE_SCHEMA` bump and a round-trip test), staging (adding one is a
queued change, as Remove from Setup is), `views/measure.rs` (the button), the canvas's
disconnected outlines and the Inspector (Match With), hot-plug handling in the app.

## Phases
| | What | Checked by |
|---|---|---|
| 1 | The placeholder in the setup file, drawn as a disconnected display | core round-trip tests; by eye |
| 2 | The ruler's display button adds one (queued, Apply saves it) | by eye |
| 3 | Matching on connect, and Match With in the Inspector | core matching tests; on Windows with a real display |

5. The matched indicator: a note in the Inspector, and the accent dot on the number
   square's corner, repurposed (it no longer marks "something waits in Next"). It stays
   until the setup is saved (Save or Apply), then the display is plain. No Unmatch: the
   Queue's Discard and Undo take a match back. (2026-12-16)
6. A placeholder is named by its size (its diagonal, e.g. 27″ Display), renamable.
   (2026-12-16)
7. A single fitting match happens silently; the indicator is the only sign. (2026-12-16)
8. A placeholder's name and nickname are cues: when a word of either is the new
   display's brand or maker, or the start of its model ("Dell", "U2723" for
   U2723QE), that placeholder fits whatever its size, and placeholders named so win
   over ones that only fit by size. For a display known by name before its details.
   (2026-12-16)

9. Match Displays (2026-12-16): the connected screen on top, the anticipated ones that
   fit below with one checkbox checked at a time (the best fit first), Cancel and OK.
10. A disconnected or anticipated screen's resolution, refresh rate, orientation,
    scale, duplicate, HDR and primary can be set before it connects; they're applied
    at once when it connects, at the nearest mode it offers (only when nothing else
    waits in the Queue; otherwise they wait there with it). (2026-12-16)

## As built
- A placeholder is a `ProfileDisplay` with `planned: true`, a `planned:n` key and an
  optional `size_mm`; both fields default, so no `PROFILE_SCHEMA` bump. It never pairs
  in `match_monitors` and isn't counted as missing.
- Placing one, and a match, are queued changes (`Change::Plan`, `Change::Match`);
  Apply or Save writes them, and the placeholder's show, role and nickname go to the
  real display (`Show::hand_over`). The real display is queued to move to its place.
  Settings set on it beforehand go with it (`apply_on_connect`) and are applied after.
- Matching (`profiles::planned_for`) runs once per newly connected display no setup
  knows. Several candidates: a dialog asks which, or none. No candidate: nothing; the
  planned display's Inspector has Match With, which lists the connected displays the
  setup doesn't have.
- Saving over the current setup now keeps its disconnected and anticipated displays.

## Later: remote displays
A remote device (remote-control.md, virtual-screens.md) could be placed as an
anticipated display that duplicates a real screen, with the size and resolution the
device's browser reports, so a setup can be designed with the lectern tablet in it
before the event. Not designed yet.

## Still open
(nothing)
