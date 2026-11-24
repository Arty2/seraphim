# Notes for the next update

Feedback collected 2026-11-24. Not yet triaged or implemented.
Items marked **[?]** were unclear in the original dictation; please confirm the reading.

---

## Bugs / rendering artifacts

- [ ] **Icon artifacts:** a pale dark or black rectangle shows behind icons on the toolbar, minimize, close, etc.
- [ ] **Canvas background artifacts:** lines between the dots, sometimes black, red or white. They change as the window moves.
- [ ] **Always on top:** the app currently seems to stay on top all the time. It should be on top only in widget mode.
  - The main window should always stay above its **own overlays** (patterns, fade-to-black), but not above other windows. Otherwise you can lose access to the app behind a blackened screen. **Important.** **[?]** (dictated as "Seraphim"; read as the app/main window)
- [ ] **Audio device:** changing the level or mute on the audio device doesn't work.
- [ ] **Demo, window positions:** demo windows sometimes forget where they were moved, or outlines show where no window exists.
- [ ] **Demo, overlays:** overlays don't work in the demo. They should.
- [ ] **Motion pattern:** has a glitch.
- [ ] **Rotation loses position:** rotate landscape → portrait → back to landscape without applying in between, and the monitor ends up somewhere else. It should return to its original position. Right now the move caused by the portrait step gets kept.
- [ ] **Resolution change leaves a gap:** after changing a resolution, the neighbours no longer touch it. Adjacency should be kept. **[?]** (you said "window"; I read this as the monitor)
- [ ] **Duplicate size on canvas:** a duplicate should be the same width on the canvas as the one it duplicates, not larger. **[?]** (I read "duplicate windows" as duplicated/mirrored monitors)
- [ ] **Settings/Specs tab shift:** switching between the Settings and Specs tabs shifts the content against the tray's left border. Looks like an extra margin on the Settings tab.

---

## Widget mode

- [ ] Show the widget as an outline on the tile previews.
- [ ] Pin icon: outline, not solid.
- [ ] Keep safe space around the widget buttons so they don't overlap the tile previews. This sets a minimum size for resizing.
- [ ] Add a corner resize handle to the widget.
- [ ] Press Esc twice while the app is focused to toggle between widget and full mode.
- [ ] Show the FPS controller in widget mode too.
- [ ] If the FPS display is on (see Debug), show the current FPS in the widget, to the left of the pin button.

---

## Eye button / fades

- [ ] Long press the eye button for 1 s to fade out to black; long press again to fade in from black.
- [ ] Give the eye button some right margin so it doesn't touch neighbouring elements when monitors are side by side.
- [ ] Make the eye button hit area as big as the monitor-number square, so hover shows its real size.
- [ ] Tray eye icon: same size as the overlay button.

---

## Tile preview: window right-click menu

Order from top to bottom:

1. **Stacking:** Bring to front, Send to back
2. *(separator)*
3. **Fullscreen shortcuts:** F11, Shift+F5, Ctrl+L
4. *(separator)*
5. **Window actions, with icons:** Restore, Maximize, Minimize, Close (Alt+F4)
   - Grey out Maximize or Restore when it can't apply.

### Preferred action (double-click)

- [ ] A checkmark in the menu marks the **preferred action**. The candidates are Maximize/Restore and the fullscreen shortcuts (F11, Shift+F5, Ctrl+L, plus custom ones).
- [ ] Default: Maximize/Restore.
- [ ] Double-clicking a window in the tile preview runs the preferred action.
- [ ] **Per application:** remember the preferred action per app, e.g. keyed by process/executable name.
  - Example: PowerPoint → Shift+F5.
  - Ship no built-in per-app defaults. Every app starts with Maximize/Restore, and the user's choice is remembered for that app.
- [ ] **Settings section for custom shortcuts:** let the user add more shortcuts to send. These appear in the menu and can be the preferred action.

Other menu items:

- [ ] Constrain the width of all right-click menus.

---

## Monitor number right-click: Windows menu

- [ ] "Bring all windows here" should only appear when right-clicking the monitor number.
- [ ] Turn it into a **Windows** menu with: Bring all here, Minimize all, Restore all.

---

## Moving windows between monitors

- [ ] When moving to a monitor with different scaling, don't rescale the window ourselves. Windows seems to handle that already; double-check.
- [ ] **Moving to another monitor:** focus the window and bring it to the front.
- [ ] **Moving within the same monitor:** keep its focus and z-order as they are.

---

## Find My Mouse

- [ ] Visual: just the locating circle with a crosshair in the middle. Remove the darker outline and the white overlay inside.
- [ ] Give it its own section in Settings.
- [ ] Make "shake to locate" its own setting with an on/off toggle, separate from the shortcut. Default: **on**.

---

## Audio

- [ ] The equalizer animation appears quickly when audio starts. It should be just as quick to show that audio has stopped. **[?]**
- [ ] Remove the halo/outline around selected windows, around the audio connection cable, and around the audio button.
- [ ] Mute button becomes an equalizer:
  - Playing: show the equalizer.
  - Muted: show the muted icon (only when actually muted).
  - No sound: show the current icon.
  - Remove the circle output and its connecting cable.
  - Show a cable only when a monitor is connected to the output.
- [ ] Muted state: use red, not the highlight colour. Treat level 0 as muted.
- [ ] Level percent dropdown:
  - Give it a fixed width, so moving the slider doesn't shift the layout. The percent value isn't tabular/monospaced.
  - The open list should be as wide as the dropdown, not huge.
- [ ] Output device dropdown: same width rules.
- [ ] Remove the accessibility focus outline from the audio slider, the FPS dropdown and the profile dropdown.
- [ ] Dropdown lists should hug/match the width of the element that opens them. **[?]** ("hoods and mats")
- [ ] "There should be another rule." **[?]** Unclear; please restate.

---

## Overlays and patterns

- [ ] When an overlay is active, reflect it in the tile preview: show the overlay square preview to the right of the eye icon.
- [ ] Overlay modal: don't close it when a pattern is clicked. Keep it open and close it when the mouse leaves. Same for fit modes.
- [ ] Click a selected pattern again to turn it off (toggle).
- [ ] Long press a pattern to fade it in/out, like the eye button.
- [ ] Hide the cursor while a pattern or image overlay is shown.
- [ ] Outline pattern: add a circle. Treat it as a shape-correctness check (aspect ratio / geometry) and adjust it for that.
- [ ] New pattern: vertical gradient.
- [ ] Custom image memory: remember the last 4 images used as a custom pattern.

### Overlay modal: image section

- [ ] Remove the "Image" label below the image preview title; it's redundant.
- [ ] Remove the "No picture chosen" text; the placeholder already shows that.
- [ ] Truncate long image file names in the middle. Keep the start and the end, extension included, e.g. `my-long-wallp…final-v2.png`.
- [ ] Fit options: **Tile, Stretch, Fit, Color**. "Stretch" is new; the dictation said "threads". **[?]**
- [ ] Vertically centre each fit icon with its label.
- [ ] Tile mode: start tiling from the centre of the screen outwards.

---

## Identify

- [ ] Keep the Identify graphics at the **top left**. Next to the monitor number, also show the monitor's nickname and model.
- [ ] Draw a border around the monitor's edge, in the same colour as the Identify graphics, so the edges are visible while identifying. This replaces the corner crop marks idea.

---

## Canvas text readability

- [ ] Add a smart halo (text stroke) in the canvas background colour behind:
  - the specs text below the tile previews;
  - the monitor title and subtitle.

  Text stays readable when something is behind it.

---

## Staging / history

- [ ] Add **Undo** and **Redo** buttons to the left of History. They should also cover changes that haven't been applied yet (staged edits).
- [ ] In History, insert a divider/marker each time a group of changes is applied, so you can see when each apply happened.

---

## General UI

- [ ] Show the hand (pointer) cursor when hovering any button.
- [ ] Warning messages in the bottom toolbar should not be selectable (no text selection).

---

## Tray

- [ ] **Read-only mode when the tray is closed/collapsed**, like the widget. **[?]** (you said "closing the tray")
  - Hide staging, Apply and similar buttons.
  - Monitors can't be selected; only their windows can be controlled.
- [ ] Keep the subtitle from going below the bottom edge of the monitor-number square, as on the canvas.
- [ ] Tray and canvas: align the top of the monitor name with the top edge of the monitor-number square.
- [ ] Nickname editing: edit in place, with exactly the same font as the nickname. The current input overlaps other elements.
- [ ] Copy button: remove its border/outline. Offer only "Copy as Markdown".

---

## Tray icon menu

- [ ] Add: Minimize.
- [ ] Add: Toggle widget.
- [ ] Add: Settings (shortcut).

---

## Settings window

- [ ] Clearer separators between sections: much larger section headers, with a border.
- [ ] Add a top border to the left pane, matching its bottom border.
- [ ] Settings tile previews look mirrored left-to-right. Check how they map visually to the window. **[?]** ("times" read as "tiles")
- [ ] Make **About** the first pane.
- [ ] About: add a **Check for updates** button.
- [ ] About: add a scrollable text area with the changelog.
- [ ] FPS: add a **30 FPS (adaptive)** option and make it the default. Today's default already adapts, but the label doesn't say so. Plain 30 FPS stays as a separate fixed option. **[?]**
- [ ] Debug: next to CPU and RAM, show the current FPS (this also drives the widget FPS display above).

---

## Changelog

- [ ] Version number: no background on hover.
- [ ] Make the changelog modal scrollable.
- [ ] The changelog entry point should be a shortcut to Settings → About, where the changelog lives.
- [ ] Bullets: hanging indent. Bullets sit in the padding so wrapped text lines up with the first line instead of being pushed in.
