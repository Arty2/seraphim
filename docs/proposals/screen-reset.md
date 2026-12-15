# Screen reset: clear a whole screen in the Show panel

| Status | Idea |
|---|---|
| Size | Small: one button and a hold in the Show panel; core already has the reset |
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

**Against a slip**

| | A plain click | Click, then Confirm in place | Hold ([`widgets::long_press`], the ring) |
|---|---|---|---|
| Speed | Fastest | Two clicks | `LONG_PRESS` |
| A slip | Loses the setup (a video, the timer, the message) | Safe | Safe |
| Seen elsewhere in the app | Section Reset | Nowhere yet | The tile's Show square, the panic eye's fade, soundboard buttons |

Recommended: a hold, as the tile's Show square already clears Preview by a hold. A click
alone does nothing but show its tip, "Hold to reset this screen".

## Recommended (to decide)

1. Reset Screen clears this screen only: `Screen::keep_only_blackout`, so every section
   empty and in Preview, the whites back to black, Black kept as it is.
2. It's a labelled button, "Reset Screen", on a row of its own under the header row, at
   its right, in both modes (Preview on or off).
3. It acts on a hold (`LONG_PRESS`, the ring), not a click; a click shows its tip.
4. It's dimmed when the screen is clear (`Screen::is_clear`, Black aside): nothing to
   reset.
5. The same in the Show panel docked and floating; not on the tile.
6. Later, maybe: "Reset Every Screen" in Black's right-click menu, beside "Black Out All
   Other Screens" (sketch D). Not in the first version.

## How it fits the code

- **core:** nothing new; `Screen::keep_only_blackout` exists. A test: a screen with each
  section set, some Live and some in Preview, Black on, resets to clear with Black on.
- **app:** `ScreenEdit::Reset` in `app/mod.rs`, applied as `ClearPreview` is; the row in
  `views/pattern_window/header.rs` after `top_row`; the hold with
  `widgets::long_press`. Strings: `show-reset-screen`, `show-reset-screen-tip`.
- **win:** nothing.
- Media stops as it does when its section is reset; the soundboard isn't the screen's and
  stays.

## Phases

| | What | Checked by |
|---|---|---|
| 1 | Reset Screen, this screen, on a hold | A core test; `--demo` screenshots of the panel with Preview on and off |
| 2 | (maybe) Reset Every Screen in Black's menu | The owner, after using phase 1 |

## Still open

- A hold, or click-then-Confirm? (Recommended: a hold.)
- A row of its own, or in the title bar? (Recommended: a row.)
- Does a reset also take the screen out of the audience? (Recommended: no; who sees a
  screen is setup, not show.)
- A shortcut for it (Settings → Shortcuts), in the panel only, or none? (Recommended:
  none at first.)
