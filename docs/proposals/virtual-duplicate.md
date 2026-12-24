# Virtual duplicate

| Status | Idea (asked for on 2026-12-24) |
|---|---|
| Size | Medium (a capture per copy, a choice in the Inspector, saved in setups) |
| Depends on | `win/overlap.rs`, which already shows a live copy of the desktop on a display |
| Related | [virtual-screens.md](virtual-screens.md) (the speaker's timer on a device instead) |
| Mockups | none yet; `--demo` draws two: displays 4 and 5 |
| Breaks a rule | none |

## Why
The speaker needs to see what the audience sees, and the time left. A Windows duplicate
can't do it: it copies one display, not a joined pair; it must share a resolution and
a graphics card; and what Seraphim shows on the copy shows on the projectors too.

## The idea
- An ordinary extended display shows a live copy of another display, or of a joined pair as
  one picture (the overlap once), as large as fits, with black round it.
- Seraphim's own timer, message, masks and blackout go over the copy, on that display only.
- Windows sees a separate display, so any resolution, rate or card will do. The pointer and
  windows can still go there; they'd be under the copy.
- Made as Overlap Desktop is: both screens captured on the GPU, drawn into one window that is
  click-through and left out of captures.

## Still open
1. Where it's chosen: in the Inspector's Duplicate list ("2 + 3, by Seraphim"), or on its own.
2. Whether the copy has what Seraphim shows on the source (patterns, media, blackout), which
   captures leave out, or only its desktop. A speaker's view probably wants all of it.
3. What the canvas calls it, so it isn't taken for Windows' own duplicate.
4. The delay (a frame or two) and the cost with two 4K sources.
