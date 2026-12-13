# Built: sections moved out of plan-next.md

These were planned in plan-next.md and are built (see CHANGELOG.md and docs/status.md).

## 3. Show panel: Preview off by default

- Changes in the Show panel go Live at once, as in OBS with Studio Mode off. A switch
  in the panel's header turns **Preview** on, for setting something up while it's
  hidden; with it on, the panel works as it does now (Preview | Live, double-click to
  Live, the dashed border).
- The switch is remembered in settings. With Preview off, the header shows only the
  Live picture and the per-section Preview | Live switches are hidden.
- Built: the header is two even columns. Left: the Preview picture over Preview and a
  square checkbox button (`checkbox`, `checkbox--checked`) that turns Preview on or
  off. Right: the Live picture over Live and Black. No labels on the pictures. Off, the
  Preview picture is crossed out corner to corner and Preview is dimmed (neither does
  anything); Live is lit. The checkbox turns Preview off only when nothing set waits in
  Preview (anywhere), so it never shows anything new; its tip says so.
- Each section's title row uses the same columns: the title on the left; the Preview |
  Live switch (one piece, square where its halves meet) and Reset (`reset`) on the
  right. With Preview off, the title and Reset only.

## 4. Canvas: move the pointer from a preview

- In **Interactive** mode only, right-click on a tile's live preview → **Move Pointer
  Here** moves the mouse pointer to the same spot on that screen (as PowerToys' Mouse
  Jump). Not on a plain click: the pointer would show on the audience's screen each time. Outside Interactive,
  clicks select and drag tiles as now.
- Works for duplicates (the source's spot) and rotated or scaled screens; not on a
  duplicate staged to extend (dimmed and not interactive until Apply).
- Built: the click also still brings the window there forward. The widget does the
  same over a window (elsewhere its clicks drag the widget, as before).

## 5. Panic: the canvas's eye also silences sound

- The panic eye, top left of the canvas (`views/canvas.rs`, `panic_eye`), keeps what it
  does (blacks out the audience screens, or every screen when none is marked; a click
  fades, a double-click switches at once) and also mutes the sound: Windows' mute, as
  the audio row's Mute button, so a video's sound goes too.
- Its tooltip and the Shortcuts list say so; `seraphim-cli` gets the same in one
  command.
- Built: it fades the sound with the screens (a double-click: at once). Clicking it
  again brings the screens back and unmutes, unless the sound was muted before. Its
  icon is the solid eye (`view--filled`, `view--off--filled`), unlike the tiles'
  outlined ones. `seraphim-cli panic [on|off|toggle]`.

## 6. Duplicates: warnings before Apply

Ideas from the NVIDIA and AMD control panels, for screens that duplicate another.

- **Warn when a duplicate can't work**, before it's staged: the two screens on
  different graphics cards (CCD clones share a source on one adapter), one behind a
  DisplayLink dock, or very different refresh rates or HDR (both run at what they share).
- **Warn on Limited RGB range** (read-only): when a screen gets Limited (16–235) or
  YCbCr output, the usual cause of washed-out projectors, say so in the Inspector and
  where to change it (the NVIDIA or AMD panel); Seraphim doesn't change it.
- Built: the warnings under the Inspector's Duplicate row (core `duplicate`), shown
  once a duplicate is picked, before Apply. Windows reports the encoding (RGB or
  YCbCr) but not whether RGB is sent limited, so the note shows for YCbCr only.


Decided against: a software mirror (an output showing another screen's live capture);
duplicating stays Windows' own, staged through Apply. A scaling mode for duplicates
(the warnings are enough; scaling stays in the NVIDIA / AMD panel).
