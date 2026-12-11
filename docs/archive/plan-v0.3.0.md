# Plan: v0.3.0 feedback (2026-11-28 → 30)

Every request from the feedback sessions after PR #8 was opened, grouped by area, each
with how it reads and what it changes. Items marked **?** need an answer before they're
built (questions at the end). UI changes are mocked up first in
[`design/mockups/v030.html`](../../design/mockups/v030.html) (open with `?s=<screen>`;
the rendered PNGs were removed); nothing here is built until the mockups are agreed.

Numbers are for reference in review (they say nothing about order).

**Status (2026-12-01):** everything here is built (Linux-checked; not yet run on Windows).
K2 (blackouts and patterns on the GPU) was dropped as overkill.

---

## A. Look and feel, everywhere

- **A1** Accent colour **cyan** (Carbon Cyan 40, `#33b1ff`), with a setting: Cyan
  (default) or Windows' accent colour; no third choice.
- **A2** Dropdown menus open as wide as their widest item, at least as wide as the
  dropdown (today they're often far wider). Everywhere.
- **A5** Buttons and switches in title case (Preview, Live, Overtime, Fade Out), never all
  capitals; the same case on every Preview and Live. Only section headings are capitals.
- **A3** The text halo (title and subtitle over previews) smooth, not stepped/blocky.
  (It's jagged / stepped today.)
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
  the Inspector too). The primary keeps its star. The mark sits on the title's row only;
  the subtitle runs below, from the mark's left (as the app draws it today).
- **B4** Click a monitor's number square: selects it in the Inspector, as the title does.
- **B5** With only two monitors, switching Primary off on one makes the other primary.
- **B6** The blackout eye over a tile: larger; no background when hovered.
- **B7** Blackout on a monitor: its tile outline black, and its number box black
  (background and border); accent when it's selected.
- **B8** A pattern square to the right of the blackout eye, as big as the number box,
  with a small margin after it so it never touches the next tile's number. The eye and
  the square are centred on the same line (the number box's middle)
  (as in the Inspector header): shows what's on the screen (pattern, clock / timer icon, media picture or
  video thumbnail; not masks for now). Click opens the patterns panel.
- **B9** Overlays on a tile preview (pattern, clock, media, mask) are see-through, as the
  blackout is, so the windows behind show. Setting: Overlays on Previews: Translucent
  (default) / Opaque.
- **B10** Duplicate monitors' floating headers sit close to the monitor they copy, not
  pinned to the top of the canvas.
- **B11** Switching previews on and off leaves the monitors exactly where they were.
- **B12** Seraphim's own window in previews: hidden, just its outline (today it's an
  outline over the captured window when "Hide from Screen Captures" is off). **Done:**
  its place covered, the outline and ꙮ on it.
- **B13** Hovering a window that spans two monitors outlines the whole window (on both
  tiles), not just the part on one.
- **B14** Window menu (right-click a window on a preview):
  - one Maximize **or** Restore item, by the window's state;
  - Restore's icon like a "copy" / two overlapping squares; Maximize the app's own
    maximize icon;
  - the keystroke items as just their keys ("F11", "Shift+F5"), no label;
  - the choice of what a double-click does: Carbon *radio-button* /
    *radio-button--checked* (accent), not a toggle;
  - **Always on Top** (pin) for that window.
- **B15** Double-clicking a window on a preview maximizes / restores it without bringing
  it to the front.
- **B16** A window dragged on the previews onto the monitor Seraphim's window is on goes
  *behind* Seraphim. If Seraphim is maximized there, the window comes in front but
  restored (not maximized), so Seraphim is never hidden by accident.
- **B17** Selected monitor's number box: the same colour as the audience screen border
  Answered: the accent (cyan), as the selected border; red stays for audience screens.

- **B18** A **Show** button (Carbon *fit-to-screen*) in the canvas's top-right corner:
  opens the Show panel for the selected monitor. Borderless, in the window menu, now
  uses *open-panel--top* (it used *fit-to-screen*), and Media's Fit uses *center-to-fit*:
  *fit-to-screen* means Show only.

## C. Bottom bar

- **C1** Order: Undo, Redo, History.
- **C2** The Staged counter keeps its width: room for two digits in the circle.
- **C3** Staged + Apply together as wide as the Inspector, right above it; Undo /
  Redo / History just left of the Inspector's left edge.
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

- **E1** An empty slot shows Carbon *add--alt*, no background or border; clicking it
  opens a file dialog. A filled slot shows *document--audio* (the built-in three keep
  their own icons).
- **E2** Shortcuts Ctrl+1 … Ctrl+9 only (no Ctrl+0). More slots can be added; the
  soundboard scrolls when they don't fit. The key digits sit close to the icons and
  show only while Ctrl is held.

## F. Patterns panel (all sections)

- **F1** Our own title bar: monitor number and title (as elsewhere), a small dropdown
  to switch to another monitor, then Pin and Dock, then Close.
- **F2** Pin = always on top (sticky); the panel always follows the selected monitor.
- **F3** A first row: **Preview**, **Black**, **Live**, a third each. Preview puts every
  section below in Preview (lit while any is); Live puts them all Live (lit while at least
  one is); sections start Live. Black: as the panic eye, for this screen.
- **F4** Each section (Timer, Media, Masks, Patterns) has a full-width **Preview | Live**
  switch (ring or disk centred on the label's line)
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
- **F11** The first tab in a tab row has both a padding and a margin before it: only
  one.

### Timer

- **G1** Paused: digits yellow, and **PAUSED** as the message.
- **G2** Under Reset · Timer/Clock · Start, a row: −1, +1, −5, +10 (minutes).
- **G3** Reset's icon: Carbon *skip--back*.
- **G4** Set / Start / Ending / Send the same width, on a grid.
- **G5** The row: **Heads Up** (was Warning: the single bell, *notification* icon) and
  **Time's Up** (was Ending, and End Sound before: the three bells, *notification--new* icon), everywhere
  (soundboard, timer, screen).
- **G6** Beside them, one button for zero (was Black), showing what happens:
  **Overtime** (the default: counts on past zero, +, red) or, clicked, **Fade Out**
  (fades the screen to black and stops at 0:00).
- **G7** Overtime's + sits next to the digits (today it can be off screen).
- **G8** Warning thresholds: under 2 min, the warning at 1:00; under 1 min, at 0:30
  (beside today's 5:00 for long ones).
- **G9** Above the digits on the screen: the bullhorn when Heads Up is on, the three
  bells when Ending is on, side by side. The bullhorn goes once Heads Up has rung; the
  bells turn orange then and go at overtime.
- **G10** Keys (pointer over a tile, or the panel focused): Insert puts the cursor in
  the time field; Enter sets it; once set, Enter starts / pauses; Page Up start / pause;
  Home Timer ↔ Clock; End Ending on / off; Page Down Heads Up on / off; Delete fades
  to black.

### Media

- **H1** The big tile is the **stage**: what goes live next (no STAGE label on it). Click a small tile (recent)
  to stage it; the Live switch shows it on the screen. Higher resolution than the small
  tiles.
- **H2** Above the stage: File… (was Choose…), Show in Folder. Below it: Play / Pause,
  Stop (outlined, like Play), Loop, the volume combo, then Mute (red while muted, as
  on the canvas; the moving levels while sound plays); then Tile / Fit / Cover /
  Stretch and the % size taking the rest of the row; then X / Y offset in pixels
  (default centred; double-click either to centre). Double-click the % size (or any
  volume) to go back to 100 %.
- **H3** Videos: a thumbnail and a video icon on it, in all five places. Clicking the
  middle of the staged video plays / pauses it.
- **H4** No "Nothing chosen yet" text.
- **H5** Camera: a device dropdown, its first item **No Camera**; no Stage button.
- **H6** YouTube (and other web video) by URL: drag a link onto a media tile (or onto a
  screen's tile) to stage it; played by mpv, which streams it with yt-dlp. Without mpv
  it isn't offered (mpv and yt-dlp aren't bundled; Seraphim says what to install).
- **H7** Fit and Cover do what they say (bug: today they look the same / wrong).
- **H8** A video loaded from the panel shows on the tile previews (bug).
- **H9** Showing a picture as media: the canvas draws the picture itself, sharp, instead
  of the captured screen.

### Masks

- **I1** The custom shape field the same size as the preset buttons.
- **I2** Masks drawn above the taskbar (bug: they're under it).

### Patterns

- **J1** Patterns kept: OFF, Colour Bars, White, Black, Grey 50 %, Grid, Outline,
  Motion; Red, Green, Blue, the gradients and Image go, and Outline takes over Blend
  Check (its crosshair and the overlap ramp). **Done.**
- **J2** Colour Bars: SMPTE RP 219 HD bars. **Done.**
- **J5** Order: Black, Gray 50 %, White, then Color Bars, Grid, Outline, Motion. US
  spelling everywhere (Color, Gray, center).
- **J4** Motion also checks sound against picture: each second a white flash and a
  click at the same moment, so a delay between the projector and the speakers shows
  (by eye, or filmed with a phone).
- **J3** Patterns as editable files in the app's folder, drawn to fit any screen shape
  (options below). **Done** (`assets\patterns\`, numbered SVGs; sounds likewise in `assets\sounds\`; shipped in the zip, made by `tools/make-assets`).

## K. Blackout and fades

- **K1** Blackout wins over everything on the screen (media, pattern, timer, …): still
  not so in some case. Bug.
- ~~**K2** Blackouts and patterns drawn on the GPU (and the clock / timer if possible).~~
  Dropped: overkill.
- **K3** Fading a blackout out on the screen Seraphim is on: a black flash over
  Seraphim's window. Bug.
- **K4** Clicking an eye fades by default; double-click switches at once (swapping
  today's long press). Holding an eye does nothing now, the panic eye included.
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
  star), centred in it.
- **M3** The sound icon centred vertically.
- **M4** A square pattern preview right of the preview tile (as B8).
- **M5** Previews as on the canvas: overlays, blackout, Seraphim's outline.
- **M6** Nickname edited in place as in the Inspector header: no box, the title's font,
  an accent underline; the *text--wrap* icon after the name starts it.
- **M7** Scrolls sideways when the columns don't fit.

## N. Identify

- **N1** Each screen's label shows what its tile does: number box (red for an audience
  screen), the star for the primary or the audience mark, nickname, model and size,
  port, graphics card, resolution, refresh rate, scale, colour.
- **N2** Esc turns Identify off.

## O. Settings

- **O1** Search in the left pane, the magnifier inside the field. Reset Defaults at the
  pane's foot, as wide as it: the same margin left, right and below; with a second
  confirmation.
- **O2** About: Check for Updates on the Changelog's line, at the right; "Checking…"
  inside the button, which keeps its width; "Up to Date" with a check mark when there's
  nothing new (otherwise the renew icon).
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
- **O13** With a problem logged, the settings gear becomes a gear with a solid warning
  triangle in its corner (as Carbon *settings--view*, the eye swapped for the triangle;
  `settings--warning.svg`), in the warning colour. A little more space before the gear,
  as the other toolbar buttons have.
- **O15** Seraphim's own CPU and memory (Settings → Debug → Show …): two small stacked
  lines in the toolbar right after the gear, "CPU 1 %" over "RAM 330 MB", the same in
  both views (was
  three lines in the canvas's corner, or at the left of the Tabular audio bar). No FPS
  line: the frame-rate button shows the measured rate.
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

## Naming

The panel with Timer, Media, Masks and Patterns is the **Show panel** (was the patterns
panel / pattern window), in the app, README and docs.

## Questions (answered)

1. **A1** Cyan (default) or Windows' accent: two choices, no custom colour.
2. **A3** The halo is jagged / stepped: make its edge a smooth falloff.
3. **B14** Keystroke items show only the keys (e.g. "F5"), no label.
4. **B17** The selected number box takes the accent (cyan), as the selected border; red
   stays for audience screens.
5. **F2** Pin = always on top; the panel always follows the selected monitor.
6. **F11** The first tab in a tab row has extra space before it (padding and margin):
   only one.
7. **H6** URLs offered only when mpv and yt-dlp are found; otherwise say what to
   install. Nothing bundled.
8. **J1** As suggested, with Outline and Blend Check combined. Done.
9. **J2** SMPTE RP 219. Done.
10. **Q10** Duplicate monitors, as read. Done.
11. Sounds and patterns folders stay beside the app.
14. One word for set up but not shown: **Preview** (as OBS, vMix and ATEM), with Live;
    the switch is the only mark (no heading tag); Shift+Space over a section toggles
    it. An empty section in Preview stays there; what's chosen next waits until Live.
    The timer's Set becomes Clear once set (it removes the timer). The display changes'
    Staged list is the **Queue**.
13. The panel is the Show panel. At zero: one button, Overtime by default, Fade Out when
    clicked.
12. A playing video stays visible to screen capture (so the tiles show it; sharing apps
    see it too).
