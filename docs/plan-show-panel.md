# Plan: the Show panel reworked

Changes to the app's Show panel, the tile square and the Inspector toggle. Some come from
the remote-control design exercise ([plan-remote.md](plan-remote.md), now kept for later),
where they read better than what the app has. Nothing here is built yet. The designs are
`design/mockups/show.html?s=app` and `?s=square`; render them with
`node design/mockups/show-render.js <folder>`. The current look is taken from the CI
screenshots of 881df4f.

## Changes

1. **Black moves to the title row.** Its order is number, ★, name, ▾ … Black (eye), Pin, Float / Dock.
   Right-click on Black still blacks out every other screen.
2. **No × while docked.** A docked panel closes with the canvas's Show button (it's lit
   while the panel is open) or Esc. Floating, the window's own × closes it, as now.
3. **The pictures sit right under the title row**, as now, and the whole screen's
   Preview | Live sits under them on its own, full width (Black no longer beside it).
4. **Each section's Preview | Live moves into its heading row.** The name (TIMER, MEDIA,
   MASKS, PATTERNS) is on the left, then a narrower switch and Reset on the right. The
   section gains a row of height. With nothing set the switch is dimmed, as now.
5. **Reset uses Carbon `reset`** (a curved arrow), in place of `reset--alt`. Same
   tooltip and action.
6. **The tile square's blank state** shows the Show button's glyph (Carbon `fit-to-screen`,
   two corners in a square) in grey, in place of a cross. This applies on canvas tiles
   and in the Inspector's header. A timer, a pattern or media still show as they do now.
   The Patterns section's **None** tile keeps its cross: there it means "no pattern".
7. **The soundboard stays at the window's right edge**, as today. Its buttons keep no
   labels.
8. **The Inspector's toggle moves to the top of the soundboard column**, centred in it,
   with a short line under it. It leaves the toolbar, so the window buttons stay in the
   top-right corner. In the Tabular view, where there is no Inspector, it's hidden, as now.

## Where in the code

| Change | Files |
|---|---|
| 1–3 | `views/pattern_window/header.rs` (`title_bar`, `top_row`) |
| 4–5 | `header.rs` (`stage_switch`, `preview_live` takes a width), each section's caller (`timer.rs`, `media.rs`, `masks.rs`, `patterns.rs`); `icons.rs` gains `Reset` (`assets/icons/carbon/reset.svg` is there) |
| 6 | `views/patterns.rs` (the square: `paint_preview` with nothing showing), `views/inspector.rs` (its header uses the same square) |
| 7–8 | `chrome.rs` (the toggle leaves the toolbar), `views/soundboard.rs` (the toggle at the top; the scroll area starts under it) |
| Text | `assets/i18n/en/seraphim.ftl`: no new strings; the docked × tooltip goes |

Check in `--demo` and in the CI screenshot walk (scenes 14–22 show the panel). Add the
change to `CHANGELOG.md`. Run fmt, the core and CLI tests, and clippy for Windows both
ways. Nothing in core changes.

## Assumed, to confirm

- **The Inspector toggle** (change 8): "centred above the soundboard bar" read as the
  top of the bar itself. The toolbar's top-right corner keeps the window buttons, and the
  widget button sits there above the bar.
- **No settings button on the desktop panel.** The phone design had one (gear) for the
  remote's own settings; the desktop panel has nothing for it to open.
- **Closing a docked panel in the Tabular view**, where there's no canvas Show button:
  Esc, or a click on the screen's square in its row. Worth checking that this is enough
  without the ×.
