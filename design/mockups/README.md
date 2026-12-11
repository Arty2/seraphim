# Seraphim UI mockups

HTML/CSS proposals for the Seraphim GUI, made for design review before a change is built.
They are not shipped code, and they are not the reference for what is built: the app has
moved on since most of them were drawn. **What is built is what the demo's screenshots show**
(`seraphim.exe --demo --screenshots <dir>`, one PNG per view; CI's Build job takes only
the README's picture, as `screenshots-<sha>`). Start a new proposal from those.

Rendered PNGs aren't kept here: they went stale as the app changed. Render a page into a
folder of your own when you need pictures (Node and Playwright with Chromium).

| File | What it is |
|---|---|
| `show.html` | **Current:** the Show panel reworked (`?s=app`, `?s=square`; [docs/archive/plan-show-panel.md](../../docs/archive/plan-show-panel.md)) and, for later, the remote control (the other screens; [docs/proposals/remote-control.md](../../docs/proposals/remote-control.md)). `node show-render.js <dir>` renders them. |
| `remote-control-join.html` | Sketches for the remote's HTTPS and joining: Devices with the QR code and PIN, and a phone scanning or typing ([docs/proposals/remote-control.md](../../docs/proposals/remote-control.md)). Self-contained. |
| `virtual-screens.html` | Sketches for a proposal: screens with no monitor, sent to a browser or as NDI ([docs/proposals/virtual-screens.md](../../docs/proposals/virtual-screens.md)). Self-contained; open it in a browser. |
| `v030.html` | v0.3.0 proposals ([docs/archive/plan-v0.3.0.md](../../docs/archive/plan-v0.3.0.md)), `?s=<screen>`; mostly built since. |
| `seraphim.html` | The first design (v0.1–v0.2), every screen by query (below). Historical. |
| `styles.css` | That first design's tokens and styles. `theme.rs` holds the app's. |
| `icons.js` | IBM Carbon icon paths for `seraphim.html`. |
| `v030-icons.js` | The app's own icons for `v030.html` and `show.html`, built by `node v030-icons.build.js`. |
| `CARBON-ICONS-LICENSE` | Apache-2.0 licence for the IBM Carbon icons. |

## Screens of `seraphim.html` (historical)

| Screen | Query |
|---|---|
| 01 Graphical view, Interactive on, display 2 blacked out | `?v=j&bo=2` |
| 02 Previews off (specs inside boxes), Specs tab, no profiles saved | `?v=k&bo=2` |
| 03 Tabular view | `?v=u` |
| 04 Dragging with alignment guides, Pixels/Physical switch, shortcut tooltip | `?v=r` |
| 05 Physical scale, before → after preview on Apply | `?v=s` |
| 06 Keep-or-revert countdown | `?v=h` |
| 06c Staged rotation: tile reshaped, BEFORE outline, Orientation dropdown (0°/90°/180°/270°) | `?v=x` |
| 06d Resolution dropdown: supported modes only, native marked | `?v=z` |
| 06e Mirror: Display 2 staged to mirror 1 — its header floats above, a cable joins its badge to badge 1 | `?v=y` |
| 06f Cursor locator: ring on the pointer's monitor tile | `?v=lc` |
| 06g Test pattern, full screen on one monitor (no on-screen text) | `?v=tp` |
| 06h Specs tab: Connection + Link details, Copy Specs | `?v=ii` |
| 06i Sidebar header with a test pattern running (swatch shows the pattern) | `?v=w&pat=1` |
| 06j Test-pattern picker: pattern grid, Image with Choose… and Tile / Fit / Cover | `?v=ps&pat=img` |
| 06k Toolbar with Close Button set to Quit (and window maximized): separate widget button, restore icon, real × | `?v=j&close=quit&max=1` |
| 06b Sidebar Mode + Physical size (diagonal in, width × height cm, linked; preview-only) | `?v=w` |
| 13a Audio: muted (bottom-right of canvas) — see `design/audio.md` | `?v=j&mute=1` |
| 13b Audio: volume dropdown open | `?v=j&vol=open` |
| 13c Audio: master output menu (monitors + other devices), S-curve to Display 1 | `?v=j&out=open` |
| 13d Audio: output is a headset — badge above mute | `?v=j&outdev=hs` |
| 13e Audio: Tabular view with its own Audio bar | `?v=u` |
| 13f Audio: headset output, muted (dashed link) | `?v=j&outdev=hs&mute=1` |
| 13h Tabular: Name, Mirror (Display 2 → 1) and Model columns | `?v=u&mir=1` |
| 13g Audio: headset output, nothing playing (flat equalizer) | `?v=j&outdev=hs&idle=1` |
| 07 Narrow window (icon-only buttons) and history | `?v=t` |
| 08 Changelog | `?v=n` |
| 09 Manage profiles | `?v=p` |
| 10 Widget mode, idle and on hover | `?v=m` |
| 11 Widget mode and the tray | `?v=q` |
| 12 Settings: one scrolling page; `0-full` shows all of it, 1–7 are scrolled to each section | `?v=o&s=<section>` / `?v=o&full=1` |

**v0.3.0 proposals** (for review, from [`docs/archive/plan-v0.3.0.md`](../../docs/archive/plan-v0.3.0.md)):
`v030.html?s=<screen>` (canvas, fps, patterns, wide, screen, menu, tabular, identify,
settings, revert, soundboard, debug); no longer rendered.
They use the proposed cyan accent; `v030-icons.js` is built from the app's own icons by
`node v030-icons.build.js`.


## Design rules captured in the first mockups

Kept for their reasoning; where the CI screenshots differ, the screenshots win.

- **Theme:** dark neutral greys (`#1c1c1c` / `#232323` / `#2b2b2b`, lines `#363636`). The
  only colour is the accent `#4589ff`, used for selection, active toggles, staged values,
  the primary button and focus outlines.
- **App icon:** ꙮ (multiocular O), drawn as seven eyes in a 2–3–2 cluster. Source in
  [`assets/icon/`](../../assets/icon/). It replaces the eye in the toolbar, About page and tray.
- **Icons:** IBM Carbon throughout.
  - Toolbar: Graphical `container-software`, Tabular `table--split`, Preview `image`
    (`no-image` when off), Interactive `cursor--1`, frame rate `video`, Widget mode
    `shrink-screen`, Pin `pin--filled`, Sidebar `right-panel--open`.
  - Bottom bar: Identify `data--reference`, Profile dropdown and Manage Profiles `template`,
    History `recently-viewed`, Discard `row--delete`, Staged `list--checked`.
  - Panic eye (canvas, top left): `view--filled` / `view--off--filled`.
  - Monitor headers: Blackout `view` / `view--off`, nickname `text--wrap`, spec search `launch`.
  - Test-pattern picker: Choose… `folder--add`, Folder (opens the saved patterns)
    `folder--move-to`, Tile `grid`, Fit `fit-to-screen`, Cover `fit-to-height`.
  - Live (instant-apply) settings `flash`; Pixels / Physical `thumbnail--2` / `ruler--alt`.
- **Labels:** buttons, section names, field labels, table headers and checkbox labels use Title Case
  (e.g. "SDR Brightness", "Width × Height", "Bit Depth"). Short prepositions and
  articles stay lowercase unless first. Section headings stay uppercase.
- **Sidebar:** "Native W × H @ Hz" in grey under the Resolution dropdown. Physical
  Size labels carry their units: "Diagonal (in)", "Width × Height (cm)".
- **Self in previews:** Seraphim's own window appears as an outline with ꙮ centred, both drawn in inverted colours over the preview.
- **Mirroring on the canvas:** the mirroring monitor keeps its full header (number badge,
  primary marker, name, subtitle and eye) floating above-left of the source monitor's header,
  inside a tile collapsed to that header (the same box and 2 px border as a preview tile,
  accent when selected); the cable leaves from the box's bottom edge under the badge.
  An accent "cable" (2.5 px, small square plugs at both ends) runs straight down from the
  bottom middle of its number badge, turns through one smooth elliptical corner, and runs
  straight across into the left middle of the source's badge. No stacked or ghost tile is
  drawn for the mirroring monitor; the source tile's title line ends "▪ MIRROR @ N" (accent).
- **Nicknames:** a nickname ("Left Dell") replaces the model as the title; the subtitle
  starts with the model. Set it with the nickname button (Carbon `text--wrap`) next to the title in the sidebar header.
- **Sidebar header:** number badge · title (+ rename pencil) · subtitle (+ spec-search link)
  · blackout eye · test-pattern swatch. The swatch is a sharp-cornered square: crossed by
  both diagonals when no pattern is shown, a miniature of the pattern (blue outline) while one
  is running.
- **Native mode** is shown under the Resolution dropdown as plain "3840 × 2160 @ 60 Hz".
- **Sidebar tabs:** Settings · Specs. While Specs is open, a **Copy** button sits at the right
  end of the tab row. The table has a copy icon at its top right.
- **Profiles in the bottom bar:** with no saved profiles there is only a greyed "Profile"
  placeholder and **Save** (no + and no dropdown arrow). The + (Save As) appears once a
  profile exists, and the dropdown arrow only when there is more than one.
- **Window controls:** maximize is Carbon `square--outline`; when maximized it becomes restore,
  Carbon `copy` (two overlapping squares), matching the standard Windows glyphs.
  Order: default is minimize · maximize · widget (the widget button takes the
  close slot). With Close Button = Quit: widget │ minimize · maximize · ×.
- **Shapes:**
  - Rounded: buttons, menus, dialogs and the window.
  - Square (sharp corners): monitors, monitor number badges and tooltips.
  - Icon-only buttons are 34 × 34 px.
- **Active toggle:** 1 px accent outline, a faint accent fill, and accent-coloured icon and text.
- **Monitor header:** above the preview. Square number badge, then the primary marker:
  ★ (title colour) on the primary display, a rounded square (Carbon `checkbox`, grey) on the
  others. Clicking the square stages "make primary", and it turns into a ★.
  Then the title (nickname or model) and a subtitle of
  `brand · size · port · graphics card`. Title and subtitle cut off with "…" and show
  the full text in a tooltip. The blackout eye button sits at the right, centred on the badge.
  On tiles narrower than ~110 px the header collapses to the number badge and the eye; the
  badge's tooltip carries the full name.
- **Specs:** always shown, below the preview (or inside the box when previews are off).
- **Bottom bar (right):** History · Discard · **Staged** (count badge; toggles the staged-changes
  popover) · Apply. While the popover is open, Apply reads **Confirm**. Each staged change
  in the popover has its own × to remove it. No chips in the bar.
- **Before outline:** a moved monitor's old place shows its header in faded grey with a dashed
  number box, and a dashed outline with "BEFORE" centred inside.
- **Spec search:** a borderless launch icon after the subtitle in the sidebar header and
  after the model in the table;
  opens a DuckDuckGo search for brand + model specifications in the browser.
- **Specs line 2:** bit depth · HDR/SDR · Carbon `light` (sun) + brightness % · Carbon
  `contrast` (half-filled disc) + contrast %. Spec lines cut off with "…".
- **Pixels / Physical:** one button in the canvas corner whose label and icon alternate
  (Carbon `thumbnail--2` for Pixels, `ruler--alt` for Physical), like Graphical / Tabular. It is always shown in the canvas's bottom-left corner in the
  Graphical view.
- **Tabular toolbar:** Interactive, frame rate and the sidebar toggle are hidden (not greyed);
  the toolbar reads Tabular │ Preview · ⚙. The copy-all icon sits in the table's first header
  cell.
- **Tabular view:** columns are thumbnail, #, primary marker, Name (nickname, else model),
  Mirror (number of the monitor this one mirrors, or —), Model (with the spec-search link),
  Brand, Size, blackout, Resolution, Refresh, Scale, Orientation, HDR, Bit Depth, Brightness
  (Carbon `light` header), Contrast (`contrast` header), Port, Graphics Card and Sound (see
  `design/audio.md`). Interactive is off, and thumbnails update at a fixed 1 fps.
- **Wordmark:** SERAPHIM in light-weight caps with wide letter-spacing, centred on the ꙮ logo.
  The version number sits on the wordmark's baseline.
- **Staged vs live:** layout, mode, orientation, scale and HDR are staged, then go through
  Apply and a 15 s keep-or-revert countdown. Monitor brightness and contrast (DDC/CI)
  and SDR brightness apply live.
