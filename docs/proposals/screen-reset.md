# Screen reset: clear a whole screen in the Show panel

| Status | Built (phases 1 and 2; not yet tried on Windows) |
|---|---|
| Size | Small: a row of three buttons in the Show panel, the switch row rearranged, and a shortcut; core already has the reset |
| Depends on | nothing |
| Related | the per-section Clear (`header::section_head`), the tile's Show square long-press (`ScreenEdit::ClearPreview`), the panic button |
| Mockups | [`design/mockups/screen-reset.html`](../../design/mockups/screen-reset.html) (sketches A–D, revised: Blackout · FTB · Clear All) |
| Breaks a rule | none |

## Why

Between two acts, or after a rehearsal, an operator wants the screen back to the desktop:
no timer, no message, no media, no mask, no pattern. Today that is up to four Resets, one
per section. With Preview on, each can take two clicks: the first clears what waits in
Preview, the second takes off what the screen still shows. It's easy to miss one, and the
screen keeps a mask or a message nobody meant to leave there.

## What's there already

- **Section Reset** (`ScreenEdit::Clear`, `Screen::clear`): one section back as a new
  screen has it, in Preview. With something waiting in Preview, that goes first and the
  screen keeps what it shows.
- **The tile's Show square, held** (`ScreenEdit::ClearPreview`): everything waiting in
  Preview goes; what's Live stays.
- **`Screen::keep_only_blackout`** (core): every section emptied, the whites back to
  black, every section Live (as a new screen), the blackout kept. Used when the show file
  is reset (`Show::keep_only_blackouts`). A screen reset is this, for one screen, with
  the sections then put in Preview while Preview is on.
- **Black** and **the panic button**: take everything off the screen at once, and bring it
  back. They're for an emergency and can be undone; a reset can't.

## Options weighed

**What it clears**

| | This screen | Every screen |
|---|---|---|
| Fits the panel | Yes: the panel is about one screen | No: the panel would act on screens it doesn't show |
| Risk | One screen | Every screen, the audience's included |
| Already covered | No | Partly: the panic button hides every audience screen (but keeps what's set) |

**Black.** Reset leaves Black as it is. Taking Black off as part of a reset would show the
desktop on a screen someone blacked out on purpose; Black has its own button beside it.

**Where it goes**

| | Title bar (an icon by ▾, Pin, Dock) | Header row (with Preview, Live, Black) | A row of its own under the header |
|---|---|---|---|
| Found | Only as an icon among window buttons: easy to miss, as the section icons were | Room: none; the row is full at the panel's width | Labelled, "Reset Screen", in the same place in both modes |
| Mistaken for | Close | Black (beside it): Black can be undone, a reset can't | Nothing near it |
| Cost | No height | No height | One row (`theme::BUTTON_H` and spacing) |

**The row (revised).** The first design put a row of Reset Screen, Fade to Black and a
panic button under the switches. The owner replaced it: a row of three equal, labelled
buttons above the pictures, then revised again: **Blackout** (the panic button, icon
only), **FTB** (Fade to Black, this screen's Black moved from the switch row) and **Clear
All** (`reset--alt`, as wide as the Live picture). Under the pictures, the Preview toggle (now `split-screen`, not a checkbox)
moves to the left of Preview, and Live fills its column.

**Against a slip**

| | A plain click | Click, then Confirm in place | Hold ([`widgets::long_press`], the ring) |
|---|---|---|---|
| Speed | Fastest | Two clicks | `LONG_PRESS` |
| A slip | Loses the setup (a video, the timer, the message) | Safe | Safe |
| Seen elsewhere in the app | Section Reset | Nowhere yet | The tile's Show square, the panic button's fade, soundboard buttons |

Decided with the owner: a plain click, as the section Resets. Reset is a working tool
between acts, used often; labelled, alone in its column over Live rather than beside a window button.

## Decided

1. **Clear All** clears this screen only: `Screen::keep_only_blackout`, so every section
   empty and in Preview, whatever waits in Preview gone too, the whites back to black,
   Black kept as it is (Preview off: the sections stay Live). A plain click, as the
   section buttons. Dimmed when there's nothing to clear: nothing set or on the screen,
   the whites black, and every section already where Clear All would leave it.
2. A row between the title bar and the pictures, in the pictures' two columns, the same
   in both modes:
   - **Blackout** first, an icon only (`warning--hex--filled`, as the canvas's panic
     button now): a copy of the canvas's panic button (a click fades, a double-click
     switches at once, Shift for the screens only), its tips.
   - **FTB** beside it, filling the rest of the left column: this screen's Black
     (`view--off`), moved from the switch row with its double-click and right-click
     menu; its tip says "Fade to Black".
   - **Clear All** in the right column, as wide as the Live picture under it:
     `reset--alt`.
   Blackout and FTB are solid red while on.
3. Under the pictures: the Preview toggle (`split-screen`, accent while on) at the left of
   Preview; Live fills the right column.
4. Each section's button uses `reset--alt`: an icon while Preview is on, labelled
   **Clear** while Preview is off (it was "Reset").
5. The Show panel's black/white toggles use Carbon's `color-switch` (built).
6. The same in the Show panel docked and floating; not on the tile.
7. Who sees the screen (the audience) is setup, not show: a clear leaves it.
8. A global shortcut, "Clear the Screen", in Settings → Shortcuts under Global, for the
   Show Panel, with no keys at first: it clears the screen the Show panel shows.
9. Later, maybe: "Clear Every Screen" in FTB's right-click menu, beside "Black Out All
   Other Screens". Not in the first version.

## How it fits the code

- **core:** nothing new; `Screen::keep_only_blackout` exists. A test: a screen with each
  section set, some Live and some in Preview, Black on, resets to clear with Black on.
- **core:** `keymap::Action::ClearScreen`, in the Show panel's global group, no keys by
  default; the keys file's writer, reader and round-trip test with it.
- **app:** `ScreenEdit::ClearAll` in `app/mod.rs`, applied as `ClearPreview` is
  (`keep_only_blackout`, then every section to Preview; Live again with Preview off). In
  `views/pattern_window/header.rs`, a new `action_row` before `composite`: Blackout (the
  panic button, shared with `views/canvas.rs::panic_eye` rather than copied), FTB moved
  from `top_row` (with `widgets::blackout_others_menu`), and Clear All. `top_row` puts the
  Preview toggle (`Icon::SplitScreen`) first and Live in a full column. `section_head`
  uses `Icon::ResetAlt` and the label `show-clear-section` with Preview off. Icons to add:
  `reset--alt.svg`, `split-screen.svg`. The hotkey in `hotkeys.rs`, as the countdown's.
  Strings: `show-clear-all`, `show-clear-all-tip`, `show-clear-all-none-tip`, `show-ftb`,
  `show-clear-section`, `show-clear-section-tip`, `sc-clear-screen`.
- **win:** nothing.
- Media stops as it does when its section is reset; the soundboard isn't the screen's and
  stays.

## Phases

| | What | Checked by |
|---|---|---|
| 1 | The row: Blackout, FTB, Clear All; the switch row rearranged; the sections' Clear | A core test; `--demo` screenshots of the panel with Preview on and off |
| 2 | The global shortcut | The keys file's round-trip test; pressed on a real PC |
| 3 | (maybe) Clear Every Screen in FTB's menu | The owner, after using the row |

## Still open

- Clear Every Screen (phase 3): wanted at all, and guarded how?
