# Plan: v0.3.0 feedback (2026-11-28 → 30)

Every request from the feedback sessions after PR #8 was opened, grouped by area, each
with how it reads and what it changes. Items marked **?** need an answer before they're
built (questions at the end). UI changes are mocked up first in
[`design/mockups/v030.html`](../design/mockups/v030.html) (screens in
`design/mockups/png/v030-*.png`); nothing here is built until the mockups are agreed.

Numbers are for reference in review (they say nothing about order).

---

## A. Look and feel, everywhere

- **A1** Accent colour **cyan** (Carbon Cyan 40, `#33b1ff`), with a setting: Cyan
  (default) or Windows' accent colour. (The message was cut off after "or": a third
  choice? **?**)
- **A2** Dropdown menus open as wide as their widest item, at least as wide as the
  dropdown (today they're often far wider). Everywhere.
- **A3** The text halo (title and subtitle over previews) smooth, not stepped/blocky.
  **?** ("It now appears D3": I read it as jagged.)
- **A4** No halo backdrop behind a tile's title and subtitle when the tile has no
  preview.
- **A5** Settings text in plain English (Wikipedia's plain-English style): a pass over
  every label and description.
- **A6** CPU / RAM / FPS readouts as tall as the buttons, so they line up (widget too).

## B. Canvas and tiles

- **B1** Joined monitors: a gap or an overlap shows on the canvas, as the space between
  the two tiles (gap) or the tiles overlapping (overlap), drawn to scale.
- **B2** Tiles that touch share one border (border-collapse), not two side by side.
- **B3** Before the title: a **circle** (not a square) for an ordinary monitor; a disk
  inside a circle for an audience monitor, with the same, smaller gap all round. Click:
  nothing. Double-click: audience on / off. Long press: make it the primary (still in
  the Inspector too). The primary keeps its star.
- **B4** Click a monitor's number square: selects it in the Inspector, as the title does.
- **B5** With only two monitors, switching Primary off on one makes the other primary.
- **B6** The blackout eye over a tile: larger; no background when hovered.
- **B7** Blackout on a monitor: its tile outline black, and its number box black
  (background and border); accent when it's selected.
- **B8** A small pattern square to the right of the blackout eye (as in the Inspector
  header): shows what's on the screen (pattern, clock / timer icon, media picture or
  video thumbnail; not masks for now). Click opens the patterns panel.
- **B9** Overlays on a tile preview (pattern, clock, media, mask) are see-through, as the
  blackout is, so the windows behind show. Setting: Overlays on Previews: Translucent
  (default) / Opaque.
- **B10** Duplicate monitors' floating headers sit close to the monitor they copy, not
  pinned to the top of the canvas.
- **B11** Switching previews on and off leaves the monitors exactly where they were.
- **B12** Seraphim's own window in previews: hidden, just its outline (today it's an
  outline over the captured window when "Hide from Screen Captures" is off).
- **B13** Hovering a window that spans two monitors outlines the whole window (on both
  tiles), not just the part on one.
- **B14** Window menu (right-click a window on a preview):
  - one Maximize **or** Restore item, by the window's state;
  - Restore's icon like a "copy" / two overlapping squares; Maximize the app's own
    maximize icon;
  - the keystroke items without the word "Send" (just "F11", "Shift+F5") **?**;
  - **Always on Top** (pin) for that window.
- **B15** Double-clicking a window on a preview maximizes / restores it without bringing
  it to the front.
- **B16** A window dragged on the previews onto the monitor Seraphim's window is on goes
  *behind* Seraphim. If Seraphim is maximized there, the window comes in front but
  restored (not maximized), so Seraphim is never hidden by accident.
- **B17** Selected monitor's number box: the same colour as the audience screen border
  **?** (red for every selection? or "the same shade of accent as…"?).

## C. Bottom bar

- **C1** Order: Undo, History, Redo.
- **C2** The Staged counter keeps its width: room for two digits in the circle.
- **C3** Staged + Apply together as wide as the Inspector, right above it; Undo /
  History / Redo just left of the Inspector's left edge.
- **C4** No profile yet: the profile dropdown says "Manage Profiles", not "Profile".
- **C5** After Apply, Undo / Redo keep their history (today Apply clears it). Bug.
- **C6** Keep-or-revert dialog: **Revert** first and the default button, then Keep
  Changes to its right. Reverted (or timed out) changes stay in Staged, not cleared.

## D. Audio

- **D1** The volume is a combo field (like the picture's % size): drag to change, type a
  value, and a dropdown of presets (0, 25, 50, 75, 100 %). Canvas and soundboard.
  Double-click: 100 %.
- **D2** On the canvas: output selector, then the volume combo, then the mute button.
- **D3** The output menu's groups: "Monitors with Speakers" and "Other Audio Devices".
- **D4** Mute fades out, unmute fades in (over the Fade Time). Muting shows 0 %;
  unmuting goes back to the level before.
- **D5** Video volume (Media) the same combo; double-click 100 %.

## E. Soundboard

- **E1** An empty slot is a Choose button (the same icon as Media's folder button), not
  a note placeholder; clicking it opens a file dialog.
- **E2** Shortcuts Ctrl+1 … Ctrl+9 only (no Ctrl+0). More slots can be added; the
  soundboard scrolls when they don't fit.

## F. Patterns panel (all sections)

- **F1** Our own title bar: monitor number and title (as elsewhere), a small dropdown
  to switch to another monitor, then Pin and Dock, then Close.
- **F2** Pin: the panel stays on top (sticky), whichever monitor is selected… **?** (it
  reads "should just make it sticky, be on top, not be in the current monitor": Pin
  = always on top, no longer "stays on this monitor"?)
- **F3** A first row: **Clear All** (takes every overlay off this screen) and
  **Blackout**, each half the width.
- **F4** Each section (Timer, Media, Masks) has a full-width **Staging | Live** switch
  instead of OFF: Staging in the accent colour with a ring before it, Live in the
  audience red with a disk-in-ring. Changing a section's settings never puts it Live by
  itself.
- **F5** Docked and scrolling: the header stays put (sticky), as in the Inspector.
- **F6** The content isn't cut off near the bottom when scrolled.
- **F7** Wider than tall (floating, resized): the sections sit side by side.
- **F8** Same width as the Inspector.
- **F9** "None" is **OFF** (caps), as the other OFF buttons… (with F4, only the
  pattern grid keeps OFF).
- **F10** Clicking the active pattern or media again fades it out; choosing media fades
  it in (as patterns do).
- **F11** The close-button gap ("the copy at the tab 0 … has both a padding and a
  margin"): **?** I read it as the × in the panel's top-right corner sitting too far
  in; it gets only the margin.

### Timer

- **G1** Paused: digits yellow, and **PAUSED** as the message.
- **G2** Under Reset · Timer/Clock · Start, a row: −1, +1, −5, +10 (minutes).
- **G3** Reset's icon: fast-backward.
- **G4** Set / Start / Finale / Send the same width, on a grid.
- **G5** "End Sound" is **Finale**.
- **G6** "Black" is **Overtime**: on, the count goes on past zero (+, red); off, the
  screen fades to black at zero and the count stops at 0:00. Bug today: it never stops.
- **G7** Overtime's + sits next to the digits (today it can be off screen).
- **G8** Warning thresholds: under 2 min, the warning at 1:00; under 1 min, at 0:30
  (beside today's 5:00 for long ones).
- **G9** Above the digits on the screen: a bell when Finale is on, an exclamation mark
  when the warning sound is on, side by side. The ! goes once the warning is reached;
  the bell turns orange at the warning and goes at overtime.
- **G10** Keys (pointer over a tile, or the panel focused): Insert puts the cursor in
  the time field; Enter sets it; once set, Enter starts / pauses; Page Up start / pause;
  Home Timer ↔ Clock; End Finale on / off (its button moves to the middle of the row);
  Page Down warning sound on / off; Delete fades to black.

### Media

- **H1** The big tile is the **stage**: what goes live next. Click a small tile (recent)
  to stage it; the Live switch shows it on the screen. Higher resolution than the small
  tiles.
- **H2** Above the stage: File… (was Choose…), Show in Folder. Below it: Play / Pause,
  Stop (a plain square, no circle), Loop, Mute, volume; then Tile / Fit / Cover /
  Stretch and the % size taking the rest of the row; then X / Y offset in pixels
  (default centred; double-click either to centre). Double-click the % size (or any
  volume) to go back to 100 %.
- **H3** Videos: a thumbnail and a video icon on it, in all five places. Clicking the
  middle of the staged video plays / pauses it.
- **H4** No "Nothing chosen yet" text.
- **H5** Camera: a row with a device dropdown and Stage.
- **H6** YouTube (and other web video) by URL: drag a link onto a media tile (or onto a
  screen's tile) to stage it; played by mpv, which streams it with yt-dlp. Without mpv
  it isn't offered. **?** (embedding a web player instead would need a browser engine)
- **H7** Fit and Cover do what they say (bug: today they look the same / wrong).
- **H8** A video loaded from the panel shows on the tile previews (bug).
- **H9** Showing a picture as media: the canvas draws the picture itself, sharp, instead
  of the captured screen.

### Masks

- **I1** The custom shape field the same size as the preset buttons.
- **I2** Masks drawn above the taskbar (bug: they're under it).

### Patterns

- **J1** Patterns kept: OFF, Colour Bars, White, Black, Grey 50 %, Grid, Outline,
  Motion. (Red, Green, Blue, the two gradients and Blend Check go **?** Blend Check is
  for joined projectors with an overlap; keep it?)
- **J2** Colour Bars: a standard chart (SMPTE RP 219 / EBU bars) **?** which one.
- **J3** Patterns as editable files in the app's folder, drawn to fit any screen shape
  (options below). **Done** (`patterns\`, numbered SVGs; sounds likewise in `sounds\`).

## K. Blackout and fades

- **K1** Blackout wins over everything on the screen (media, pattern, timer, …): still
  not so in some case. Bug.
- **K2** Blackouts and patterns drawn on the GPU (and the clock / timer if possible).
- **K3** Fading a blackout out on the screen Seraphim is on: a black flash over
  Seraphim's window. Bug.
- **K4** Clicking an eye fades by default; double-click switches at once (swapping
  today's long press).
- **K5** Long press shorter (audience mark, and the blackout's).

## L. Inspector

- **L1** Resolution and refresh rate dropdowns: an asterisk after the native value
  instead of "native".
- **L2** Specs show what the monitor reports (size, diagonal), not the override.
- **L3** Diagonal: changes are refused (bug); the inline reset sits left of the field.
- **L4** Copy: the icon turns to a check mark for a moment after copying.

## M. Tabular view

- **M1** The number column first.
- **M2** One column for primary and audience, drawn as on the canvas (circle, disk,
  star).
- **M3** The sound icon centred vertically.
- **M4** A square pattern preview right of the preview tile (as B8).
- **M5** Previews as on the canvas: overlays, blackout, Seraphim's outline.
- **M6** Nickname editable in place, as on the canvas.
- **M7** Scrolls sideways when the columns don't fit.

## N. Identify

- **N1** Each screen's label shows what its tile does: number box (red for an audience
  screen), the star for the primary or the audience mark, nickname, model and size,
  port, graphics card, resolution, refresh rate, scale, colour.
- **N2** Esc turns Identify off.

## O. Settings

- **O1** Search in the left pane, the magnifier inside the field. Reset Defaults as
  wide as the pane (same padding both sides), with a second confirmation.
- **O2** About: Check for Updates on the Changelog's line, at the right; "Checking…"
  inside the button, which keeps its width; "Up to Date" when there's nothing new.
  Clicking the version in the title bar opens Settings at the changelog, unfolded.
  The unfolded changelog three times as tall.
- **O3** Close button: a toggle, "Switch to Widget Instead of Closing".
- **O4** Pointer in previews: Larger (default: drawn at its real size, as over a
  window), Actual, Off.
- **O5** The profiles folder button uses Media's folder icon.
- **O6** Show: Fade Time's text overlaps its field (fix).
- **O7** Bug: Start / Pause Countdown has the same default shortcut as Reset Countdown.
- **O8** Keep-or-Revert countdown: 15, 30 or 60 s.
- **O9** Apps and Their Keystrokes: aligned on a grid with the icons; a trash can per
  row.
- **O10** Start with Windows: says Seraphim starts in the tray.
- **O11** "Mouse Between Screens" is **Mouse Assist**; one row, no sub-heading; its
  description no longer hidden by the dropdown.
- **O12** Debug: Copy works (bug) and has a text label; recent warnings and errors in a
  second box with its own Copy; the warning icon jumps there.
- **O13** The settings gear turns the warning colour when there's a problem (instead of
  a separate warning sign).
- **O14** Frame rate: "30 FPS ~" (~ = adaptive), the measured rate shown (smoothed so it
  doesn't flicker), a divider between Adaptive and the fixed rates. Widget too.

## P. Profiles

- **P1** Audience marks (and the rest of the show's per-screen roles) are part of a
  profile.
- **P2** Manage Profiles: Update from Current as wide as Import + the gap + Export All,
  with Import's left padding.

## Q. Window

- **Q1** The full window resizes from its corners and edges like the widget; no visible
  grip on either.
- **Q2** On exit: no "unsaved setup" warning when nothing changed (bug).

---

## Patterns as files (J3): options

| Format | Good for | Adapts to the screen | Notes |
| --- | --- | --- | --- |
| **SVG** | anyone can edit; any vector tool | with `viewBox` + `preserveAspectRatio="none"` it stretches; with percentages and `meet`/`slice` it can keep circles round | needs an SVG renderer: `resvg` is pure Rust (MPL-2.0, allowed) and already a dependency for icons |
| SVG + a few named elements | grids, outlines, crosshairs that must stay square | Seraphim lays out elements by id (e.g. `#grid` spaced in pixels, `#circle` fitted to the shorter side) | still plain SVG files; the "rules" are a small documented convention |
| Our own tiny TOML/JSON description | exact pixel patterns (1 px lines, overscan marks) | fully: it's computed per screen | not editable in a drawing tool |

Recommendation: SVG files in `patterns\` beside the exe, rendered with `resvg` at the
screen's exact size, plus the named-element convention for the few that must not
stretch (Grid, Outline, Motion stays built in as it's animated). Solid colours stay
built in.

---

## Questions

1. **A1** Accent setting: Cyan, Windows' accent, or a third choice?
2. **A3** "The halo should be smooth. It now appears D3": jagged / blocky?
3. **B14** "should not have sent just shortcuts": drop the word "Send" from the keystroke
   items, or drop the keystroke items from the menu?
4. **B17** Selected monitor's number box "the same colour as the audience screen border":
   red when selected, or something else?
5. **F2** Pin: always on top, and no longer tied to one monitor?
6. **F11** "The copy at the tab 0": which control?
7. **H6** YouTube: mpv + yt-dlp only (mpv is optional today), or should Seraphim bundle
   something?
8. **J1** Remove Red, Green, Blue, the gradients, Image as a pattern, and Blend Check?
9. **J2** Which colour bars: SMPTE (HD, RP 219) or EBU 100 %?
10. "duplicate videos cannot be unselected also when they are audience facing. The
    outline or border should be red like the other ones": I read it as *duplicate
    monitors* (the floating headers) can't be unmarked as audience, and should have the
    red border like other audience monitors. Right?
