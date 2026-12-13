# Plan: what's next

Ideas kept for the next versions. Nothing here is built yet. Section 0 is agreed with the
owner (2026-12-12) and needs no mockups; the rest are mocked up and agreed before they're
built.

## 0. v0.4.8: UI polish

The polish from the 2026-12-12 review; the fixes from it shipped in v0.4.6–v0.4.7 (timer
colors too). The owner's answers are in each line.

### Show panel
- Header buttons in this order: Pin, Dock / Float, then × (floating, and docked in the
  Tabular view, which has no Show button to close it).
- Turning Preview on puts the sections with nothing on the screen in Preview.
- Media: a black / white background toggle, as in Masks, on the fit row. Fit order:
  Fit (the default), Cover, Stretch, Tile. In Stretch, X, Y and Scale are hidden; Rotation
  last. While a camera plays, Pause reads Freeze, in a button as wide as the longer word.
- Timer: −1 disabled at 1:00 or less, −5 at 5:00 or less. In Clock mode, Heads Up, Time's
  Up and Overtime are disabled (Clear stays), and the time field is disabled and shows the
  clock's time. A black / white toggle, as in Masks, left of the Timer button.
- A tile's Show square keeps its plain border whenever it isn't blank.
- Masks win over Media and are drawn over Media and the Timer (today they are not).
- Opening the panel from closed always opens it docked. Undocking always floats it on
  the monitor the main window is on; no position is remembered across monitors.
- Docked to a monitor's side, it uses the monitor's full height and keeps its width.
- Pinned (on top), its playback keeps its frame rate: it must not drop.
- Camera: a Resolution dropdown and, to its right, an **Effects** dropdown listing the
  camera filters the System NPU provides (Windows Studio Effects: background blur, eye
  contact, automatic framing). Disabled when the device offers none; None is the default.
  Needs a mockup before it's built.

### Widget
- Show squares on the widget's tiles, and audience screens' red border.
- A band kept at the top for the buttons, so they never cover the tiles.
- Transparent until hovered: a setting under App Windows, off by default until tried on
  real hardware (the main window is created transparent; a restart applies it).
- The exit button's tip says Ctrl+Shift+click quits (it stays Ctrl+Shift).

### Toolbars, canvas, Inspector
- Frame rates: 5 and 10 fps go, in the toolbar and the widget; the widget gets Adaptive,
  its default (a saved 5 or 10 reads as Adaptive).
- Top and bottom bars the same height, every button `BUTTON_H`. Graphical and Tabular one
  width. The gear a real button right of them; the CPU / RAM readout stays right of FPS.
- The PREVIOUS POSITION outline shows the number square, the nickname, and the model and
  size under them.
- One header layout for the canvas tile and the Inspector (number, primary / audience
  mark, nickname, details); the Inspector keeps port, then graphics card, on line two.
- A selected audience monitor keeps its red border; its number square turns red too.
- Bottom bar: Queue, Discard, Apply, History (History disabled with no history, centred
  under the soundboard); the queued count in a circle; Apply styled like the others with
  an accent border. With the Inspector closed: only Identify and the status.
- No hover background on the chevron right of the volume.
- Soundboard volume changes glide between the values.
- Seraphim's own window outlined on the tile previews without the grey box (Hide from
  Screen Captures stays off by default), and the floating Show panel outlined the same.

### Settings and Manage Profiles
- Safety renamed History; Mouse above Shortcuts; Debug's Recent Warnings and Errors at
  the top; the unfolded changelog fills the page; App Windows' presets fold away like the
  changelog; Pause When Minimized or in the Tray goes (previews always pause); under
  Update Channel, Seraphim's folder and Open Folder.
- Update channel by build: a tagged pre-release (`-alpha`, `-beta`, `-rc`) starts on
  Pre-release, a tagged release on Stable, an untagged build on Development (no update
  checks, and the setting can't be changed). A channel picked by hand is kept.
- Manage Profiles: Update from Current goes; Save left of Duplicate; Save as New Profile,
  with the toolbar's icon and a label, where Update was; each display says Extend or
  Duplicate and its position.

### Added 2026-12-13

Show panel and canvas
- Camera dropdown: with only one camera, a click toggles between that camera and no
  camera, instead of opening a list.
- Long-click (hold) a tile's Show square on the canvas: stops everything previewed on
  that monitor (Preview cleared, as Reset on every section).
- The mute / unmute button's waveform animates only while sound plays; with no sound
  it's the plain icon.
- M3U playlists: a click stops the playlist, a double-click goes to the next item.

Canvas and toolbar
- The circle that toggles main / audience monitor shows the hand pointer on hover.
- The Pixels / Physical toggle loses its text label; the tooltip stays.
- A monitor that disconnects keeps its place on the canvas for about 3 s, drawn like a
  moved one with a dashed border, so a cable knocked out by accident doesn't rearrange
  the layout. One delay control in Settings → General (default 3 s; 0 means no grace, so
  no separate on / off); the layout is only rearranged once the delay passes without it
  returning.

Settings
- The Screen X timer shortcuts (`sc-focus-timer-*`) go from Shortcuts; their saved keys
  are dropped from `seraphim.keys.toml` (writer, reader, round-trip test together).
- The note "Seraphim uses the internet only to check for new versions"
  (`about-offline`) goes from About.
- Turning the changelog on or off animates the toggles in the General section oddly:
  find why (a layout shift animating the toggles' knobs) and make them jump, not slide.

Updates
- Update by user action, not by opening the site: a button downloads the latest release
  zip into Seraphim's folder, checks its SHA-256, unzips it beside the running copy, and
  offers a restart into it (the old copy kept until the new one starts, to roll back).
  Decide before building: the download is the update check's second outgoing request,
  so AGENTS.md's boundary line ("the only outgoing request is the update check") is
  reworded to cover it, over WinHTTP again, no HTTP crates; only from the release's
  GitHub URL, from the update channel set in Settings (Stable or Pre-release; a
  Development build has no checks and no download); never on its own. Decided
  2026-12-13: proceed as written. Needs a mockup.

Tests
- Combination tests: media, masks, timer, patterns, video and camera together, in
  Preview and Live: that masks stay over media and the timer, that a section's Reset
  leaves the others, that Live swaps and the long-click clear work with several
  sections set, and that none of it changes another monitor's state. In the core's
  state tests, and in `--demo` screenshots for the picture.

### Known limit to plan for
- Media's picture is one for all screens: choosing another while Media is in Preview
  changes the screen's too. Holding the next one in Preview needs a picture per screen.

## 1. Waiting music: soundboard button 00

Worked out in [plan-show-panel.md](archive/plan-show-panel.md) (Ctrl+0 plays it; Stop All
moves to Ctrl+Shift+0; it ducks under cues). The notes below are where it started.

- A built-in button **00**, first on the soundboard, that plays music for waiting:
  generated by Seraphim, endless, never repeating exactly. Inspired by the menu music of
  the Nintendo DS and Wii Sports Resort: light, bright, calm.
- Simple to build and adds almost nothing to the download: the music is generated as it
  plays (a few short phrases and chords, varied by chance), not a recording.
- Its icon: Carbon's **Partition Auto** (`partition--auto`, in `assets/icons/carbon`).
- It always loops, so Loop in its right-click menu is shown but disabled (ticked).
- Stopped like any sound: its own Ctrl+Shift key, or Ctrl+0, fading over a second.
- Open: its key (Ctrl+0 is "stop all"), and whether its number 00 can be replaced by
  a file `00_…` in the sounds folder.

## 2. Remote control: the Show panel on another device

Worked out in [proposals/remote-control.md](proposals/remote-control.md) (decisions and designs), kept for later;
the notes below are the starting point it answered.

- A web app that copies the Show panel's look, for a phone or tablet on the same Wi-Fi
  network, so the timer, media, masks and patterns can be run away from the computer.
- A small web server inside Seraphim, built and tested first, before the web app.
- Pairing with a **4-digit PIN**, chosen at random by Seraphim and shown on the
  computer; a device without it gets nothing.
- Opened from a **Devices** button (Carbon's `devices` icon) in the Show panel's title
  bar, left of the monitor number box (`devices`, in `assets/icons/carbon`): it shows the address to open, a QR code, the PIN,
  and the devices connected (each can be disconnected).
- Open: whether the server runs only while that panel says so (off by default, safer),
  and whether a device can also see the screens' previews.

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
