# Screen reset: clear a whole screen in the Show panel

| Status | Designed |
|---|---|
| Size | Small: a row of three buttons in the Show panel and a shortcut; core already has the reset |
| Depends on | nothing |
| Related | the per-section Reset (`header::section_head`), the tile's Show square long-press (`ScreenEdit::ClearPreview`), the panic eye |
| Mockups | [`design/mockups/screen-reset.html`](../../design/mockups/screen-reset.html) (sketches A–D) |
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
  black, every section in Preview, the blackout kept. Used today only when the show file
  is reset (`Show::keep_only_blackouts`). A screen reset is this, for one screen.
- **Black** and **the panic eye**: take everything off the screen at once, and bring it
  back. They're for an emergency and can be undone; a reset can't.

## Options weighed

**What it clears**

| | This screen | Every screen |
|---|---|---|
| Fits the panel | Yes: the panel is about one screen | No: the panel would act on screens it doesn't show |
| Risk | One screen | Every screen, the audience's included |
| Already covered | No | Partly: the panic eye hides every audience screen (but keeps what's set) |

**Black.** Reset leaves Black as it is. Taking Black off as part of a reset would show the
desktop on a screen someone blacked out on purpose; Black has its own button beside it.

**Where it goes**

| | Title bar (an icon by ▾, Pin, Dock) | Header row (with Preview, Live, Black) | A row of its own under the header |
|---|---|---|---|
| Found | Only as an icon among window buttons: easy to miss, as the section icons were | Room: none; the row is full at the panel's width | Labelled, "Reset Screen", in the same place in both modes |
| Mistaken for | Close | Black (beside it): Black can be undone, a reset can't | Nothing near it |
| Cost | No height | No height | One row (`theme::BUTTON_H` and spacing) |

**The row.** Decided with the owner: the row also takes the screen's other "take it off"
buttons, so they sit together and the header row keeps only Preview and Live. In order:
Reset Screen, Fade to Black (this screen's Black, moved down from the header row), and a
copy of the panic eye (the audience's screens, or every screen when none is the
audience's). Each says what it does in a label or tip, and Reset is first, away from the
panic eye at the far end.

**Against a slip**

| | A plain click | Click, then Confirm in place | Hold ([`widgets::long_press`], the ring) |
|---|---|---|---|
| Speed | Fastest | Two clicks | `LONG_PRESS` |
| A slip | Loses the setup (a video, the timer, the message) | Safe | Safe |
| Seen elsewhere in the app | Section Reset | Nowhere yet | The tile's Show square, the panic eye's fade, soundboard buttons |

Decided with the owner: a plain click, as the section Resets. Reset is a working tool
between acts, used often, and its row puts it first, away from the panic eye.

## Decided

1. Reset Screen clears this screen only: `Screen::keep_only_blackout`, so every section
   empty and in Preview, the whites back to black, Black kept as it is.
2. Under the header row, a row of three, in order: **Reset Screen** (labelled), **Fade to
   Black** (this screen's Black, moved from the header row, its right-click menu with it)
   and **the panic eye** (a copy of the canvas's: a click fades, a double-click switches
   at once, Shift for the screens only). The same in both modes (Preview on or off). The
   header row keeps Preview, the Preview checkbox and Live.
3. A plain click resets, as the section Resets do.
4. It's dimmed when the screen is clear (`Screen::is_clear`, Black aside): nothing to
   reset.
5. The same in the Show panel docked and floating; not on the tile.
6. Who sees the screen (the audience) is setup, not show: a reset leaves it.
7. A global shortcut, "Reset the Screen", in Settings → Shortcuts under Global, for the
   Show Panel, with no keys at first: it resets the screen the Show panel shows, as the
   countdown's shortcuts act on it.
8. Later, maybe: "Reset Every Screen" in Fade to Black's right-click menu, beside "Black Out All
   Other Screens" (sketch D). Not in the first version.

## How it fits the code

- **core:** nothing new; `Screen::keep_only_blackout` exists. A test: a screen with each
  section set, some Live and some in Preview, Black on, resets to clear with Black on.
- **core:** `keymap::Action::ResetScreen`, in the Show panel's global group, no keys by
  default; the keys file's writer, reader and round-trip test with it.
- **app:** `ScreenEdit::Reset` in `app/mod.rs`, applied as `ClearPreview` is; the row in
  `views/pattern_window/header.rs` after `top_row`, Black moved into it from `top_row`
  (with `widgets::blackout_others_menu`), and the panic eye shared with
  `views/canvas.rs::panic_eye` rather than copied (one function drawing it in a rect).
  The hotkey in `hotkeys.rs`, as the countdown's. Strings: `show-reset-screen`,
  `show-reset-screen-tip`, `sc-reset-screen`.
- **win:** nothing.
- Media stops as it does when its section is reset; the soundboard isn't the screen's and
  stays.

## Phases

| | What | Checked by |
|---|---|---|
| 1 | The row: Reset Screen, Fade to Black, the panic eye; the header row without Black | A core test; `--demo` screenshots of the panel with Preview on and off |
| 2 | The global shortcut | The keys file's round-trip test; pressed on a real PC |
| 3 | (maybe) Reset Every Screen in Fade to Black's menu | The owner, after using the row |

## Still open

- With Black gone from the header row, does Live widen to fill its column, or keep its
  width with the space at the end?
- Reset Every Screen (phase 3): wanted at all, and guarded how?
