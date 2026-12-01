# Changelog

## v0.3.0 · unreleased

### Fixed
- A countdown that fades to black at zero showed 0:00 in yellow with PAUSED; it shows as ended (orange)
- Pattern files from the first numbering: the old eight-bar Colour Bars is set aside, so the SMPTE bars are written, instead of being kept as the new Color Bars
- Overlap Desktop: changing a seam line or anything else that leaves a pair's place as it was no longer restarts its desktop copy (each restart held up the app and flickered the projector); the copy stays above the taskbar on its own too
- With a gap and Desktop Too, a window spanning the pair reaches the far edge (it stopped short by the gap's width, as for an overlap)
- A file dropped on a tile with the UI zoomed (not 100 %) went to the wrong tile
- An older sound that's no longer there stops the soundboard's move-in from trying again at every start
- Test script: a screen with a message counts as in use; the final check compares messages and what's in Preview too
- Settings: Esc while recording any shortcut cancels it (Panic and Blackout Here used to close the window); Esc in the search clears it without closing; a global shortcut can't take the countdown's keys; Reset Defaults clears shortcut messages; the folder buttons hide while searching; a hand-set keep-or-revert time shows in its menu; an extreme number in seraphim.conf no longer stops Seraphim from starting
- Apply no longer empties Undo and Redo: after applying, Undo stages the setup from before (they still start over when a monitor is plugged in or out)
- A countdown that fades the screen to black at zero (Black) stops at 0:00 instead of going on into overtime
- Overtime's + sits right beside the digits and never off the screen's edge (the digits leave room for it)
- Settings → Show: the countdown's Start / Pause and Reset shortcut fields showed the same example keys, so they looked like one shortcut; each has its own now, and the same keys in both are refused
- Settings → Debug: Copy didn't copy (the report's text took the click). It's a labelled button above the report now, and says Copied with a check mark for a moment
- A monitor's diagonal or size set in the Inspector was ignored past 3 m wide (about 135″), so projection screens couldn't be entered: sizes up to 10 m (about 450″) are taken, and a value past the limits is fitted rather than dropped. The reset button sits left of the field
- The Specs tab shows the size the monitor reports, not one set in the Inspector
- Quitting asked to save the setup every time while no profile was saved, even with nothing changed: it asks only when something would be lost (changes staged but not applied, or joined monitors)
- Reverting an applied change (or letting the countdown run out) leaves what was applied in the Queue, to change and apply again, instead of dropping it
- A blackout stays over its screen's pattern, media and timer even after the screen's window is clicked or gets the keyboard (Windows raised it over the black)
- Fading a blackout out on the screen Seraphim's window is on no longer flashes black over Seraphim (it left the top band before the black had gone)
- Masks, blackouts and patterns stay over the taskbar: when another window comes to the front (the taskbar raises itself then), Seraphim puts them back on top
- Media: the large picture in the Show panel, and the picture on the tiles, show the fit (Tile, Stretch, Fit, Cover) and size the screen uses, in the screen's shape; before, they always fitted, so Fit and Cover looked the same
- A video shown as media appears on its tile's preview: its window can be captured while the video plays (so screen sharing sees it too, as the audience does)
- The Show panel's last row of patterns was cut off when scrolled to the end
- Switching previews on and off leaves the monitors exactly where they were (the canvas kept room for the labels only with previews on)
- A duplicate marked as an audience screen has the red border too, as the tiles do
- Settings: a description longer than its row (Show → Fade Time) ran under its control; it wraps short of it, and the row grows
- Settings → Show: a countdown shortcut on another global shortcut's keys (Identify, the panic eye, …) is refused, as it couldn't work; before, one of the two silently didn't
- `seraphim-cli timer … pause | reset` on a screen without a clock or countdown says so instead of answering done
- A picture, video or sound dragged from Explorer went to the tile or slot the pointer was last over inside Seraphim, not the one it was dropped on (the window sees no pointer moves during such a drag); the highlight follows the drag too
- In a screen's window, ← → skipped the Image pattern (or stopped on it with no picture) when the picture was chosen or loaded after the window opened
- An output window could stay visible to captures after its video stopped (← → to another pattern, a video that failed), or stay hidden while one played
- Pausing, playing and pausing a video again quickly could jump it back to the first pause's frame and position
- With mpv, a video's position and its end weren't noticed during a volume fade

### Added
- `seraphim-cli live <monitor> <timer|media|mask|pattern|all> [on|off|toggle]`: put a screen's sections Live or in Preview (for scripts and Stream Deck buttons); `state` lists each screen's sections in Preview (`preview`)
- A `sounds\` folder beside the app is the soundboard: one file per button, numbered (`01 Bell.wav`, `02 Chime.wav`, `03 Three Bells.wav`, then `04 …` to `10 …` for Ctrl+4 … Ctrl+0). Replace a file, keeping its number, to switch that button's sound (the chime and three bells the countdown rings too). A sound dropped on a button is copied in under its number; the one it replaces moves to `sounds\replaced\`. The built-in sounds are written back if missing; sounds kept by an older version move in. Where the app's folder can't be written to, the folders go in the data folder instead
- A `patterns\` folder beside the app: the patterns that are pictures (Black, Gray 50 %, White, Color Bars) as SVG files, numbered in ← → order (`01 Black.svg` … `04 Color Bars.svg`), drawn stretched to each screen. Replace a file, keeping its number, to switch the pattern; the Show panel's previews show the file. Grid, Outline and Motion are drawn to the screen's exact pixels and stay built in (05–07, no file). Changes in either folder show within two seconds
- Gap, for joined monitors with frames (Inspector → Mode, beside Overlap): the strip of picture that would lie behind the two frames is left out, so lines carry straight across them (bezel compensation). Overlap and Gap are one setting: setting one clears the other. Desktop Too (was Overlap Desktop) shifts the desktop for a gap as well
- Overlap Desktop, for joined projectors with an overlap (Inspector → Mode): the desktop and apps overlap too. The second projector shows a live copy of the desktop moved over by the overlap, its first strip repeating the first projector's last; apps run once, no windows are duplicated. Its far strip isn't shown (the projectors give it up for the blend), and windows maximized across the pair stop short of it
- Media: a volume for videos, 0–200 % (above 100 boosts a quiet one; with mpv, as Windows' own player stops at 100 %); a change fades over the Fade Time

### Changed
- Show panel header: it stays at the top while the sections scroll. Under the title bar, Preview and Live side by side (what Live would show with every section Live, and what it shows now), then the screen's Preview | Live switch and Black (an icon). The switch is one or the other: Live while anything is Live; Preview puts every section in Preview; Live puts them all Live, and clicked again puts them back in Preview (Shift+Space over the header does the same)
- Preview | Live switches have no fill: the lit half is outlined all round in its color (the accent for Preview, red for Live), its ring and label too
- Buttons with only an icon are square. Media: the four fits fill the row, the chosen one with its name
- Pin: an outlined pin, filled while on; with the panel docked, Pin floats it and pins it in one go
- Masks: a contrast button after the shapes makes the bars white or black (black by default)
- Countdown on the screen: bigger digits (less margin) drawn as an LCD's, each segment apart from the next; the marks above them half as large, yellow while paused, and the Time's Up mark over the Heads Up one, a little to its right, so the pair takes little room; overtime's + as wide as a digit, its strokes as thick
- The Timer's message shows without a clock or countdown too, in the middle of the screen; clearing the timer keeps it (Hide or an empty Send takes it away). `seraphim-cli timer <monitor> message …` works on any screen, and `state` gives it as each screen's `message` (was `clock.message`)
- Patterns in the order Black, Gray 50 %, White, Color Bars, Grid, Outline, Motion (← → and the files' numbers follow: `01 Black.svg` … `04 Color Bars.svg`; earlier files are renamed, keeping what's in them). US spelling throughout: Color Bars, Gray, center; scripts' names are `color_bars` and `gray` (`colour_bars` and `grey` still work)
- The display changes waiting for Apply are the **Queue** (was Staged): the bottom bar's button, its list and tips; `seraphim-cli queue <profile>` (was `stage`, which still works)
- Show panel: what's on the screen and what waits are marked apart. The chosen pattern, picture or mask has a red outline while Live and a dashed one while in Preview. A tile's number (and the Inspector's pattern square) gets a mark while anything waits in Preview, its tooltip saying what. Shift+Space over a section switches it between Preview and Live
- Settings descriptions rewritten in plain English (Store Monitor … is now Save Monitor …)
- The pattern window is the **Show panel**: its own title bar (the monitor, ▾ to pick another, Pin, Dock, Close), then Preview · Black · Live, and the Timer, Media, Masks and Patterns sections, each with a Preview | Live switch (Preview as in OBS and vision mixers: set up, not on screen). A section in Preview keeps its settings without showing; editing it doesn't put it Live. Preview takes every section off the screen, Live puts them all back, Black fades the screen to black. Pin keeps the floating panel on top (it always follows the selected monitor). Scripts (`seraphim-cli pattern`, `timer`) put their section Live
- Timer: once a countdown or the clock is set, the field shows the time running and Set becomes Clear (it takes the timer away and empties the field). Heads Up rings the single bell (with the bell icon); Time's Up the three bells (their icon)
- Timer: no OFF (the switch does that); Reset with a skip-back icon; −1 +1 −5 +10 minutes; Heads Up (was Warning), Time's Up (was Time's Up, and End Sound before) and one button for zero, Overtime by default or Fade Out (was Black)
- Media: File… and Show in Folder above the picture; Stop outlined; the volume, then Mute (red when muted, the moving levels while a video plays with sound); clicking a playing video's picture pauses it; no "Nothing chosen yet"
- Masks: no OFF; the presets and your own shape the same width
- The Show panel, floating and stretched wider than tall: its four sections side by side
- Motion also checks sound against picture: at the start of each second the bar's band flashes white and a click plays, so a delay between the projector and the speakers shows (by eye, or filmed with a phone)
- Media: a camera's picture as the media (the camera menu, No Camera first), and web video (YouTube and others) by pasting its link; both play with mpv (links need yt-dlp too), and say so when it isn't there
- Media: R turns the picture or video a quarter turn clockwise a click (right-click: back), on the screen, the tiles and the panel (videos with mpv). X, Y, R and the % size share one row
- Media: X and Y move the picture or video from the centre, in the screen's pixels (double-click: centred); the % size goes back to 100 % with a double-click, as the volume does
- Countdowns: a paused one turns yellow with PAUSED under it; above the digits, the bell while Heads Up is still to come and the bells while Time's Up is (orange once warned; gone in overtime), on the screen and the tile. Shorter countdowns warn later: at 0:30 for up to a minute, 1:00 for up to two, 2:00 for up to ten, 5:00 for longer
- Timer keys, over a monitor's tile or its Show panel: Insert puts the cursor in the Timer's field (opening the panel), Page Up starts or pauses, Home switches Timer and Clock, End turns Time's Up on or off, Page Down Heads Up, Delete fades the screen to black or back; in the panel, Enter starts or pauses once set
- Settings → About: the update button says Checking… while it checks and Up to Date, with a check mark, when there's nothing newer
- Settings: the search field is at the top of the section list, the magnifier inside it
- Bottom bar: Undo, Redo, then History, left to right
- Window menu: what a double-click does is picked with radio buttons; the keystroke items show just their keys (F11, not Send F11)
- The window menu's Borderless has its own icon (a panel open at the top)
- Soundboard: an empty slot shows a plus in a circle, a slot with your sound a sound file icon
- Seraphim's own window on its tile: while it can be captured (Hide from Screen Captures off, the default), its place is covered, with just its outline and ꙮ, instead of showing the window itself (and the canvas inside it)
- The patterns are OFF, Colour Bars, White, Black (new), Grey 50 %, Grid, Outline and Motion. Red, Green, Blue, the two gradients and Image are gone (a picture shows as media); a screen left on one comes back with no pattern
- Colour Bars are the SMPTE RP 219 HD chart: the seven 75 % bars on 40 % grey sides, then the 100 % white, ramp and black-level (PLUGE) rows, in full-range RGB
- Outline takes over Blend Check: a red crosshair through the middle and, on joined projectors with an overlap, the black-to-white ramp over it on both (a screen on Blend Check comes back on Outline)
- Joined projectors with an overlap show two seams, one at each edge of the overlap, on both screens and on both tiles (one seam without an overlap)
- The Interactive tip shows briefly in the middle of the canvas, on a dark band, instead of at the top left under the panic eye
- mpv shows nothing of its own over a video (no controls bar, seek bar or on-screen text) and reacts to no keys, mouse or media keys: Seraphim's Play / Pause, Stop, seeking and volume are the controls

## v0.2.1 · unreleased

### Added
- The window menu knows 16 apps' full-screen or presenting keys out of the box (Acrobat Reader, Chrome, DeckCraft, ONLYOFFICE, Firefox, IrfanView, Media Player, mpv, Edge, PdfCraft, Photos, PowerPoint, LibreOffice, SumatraPDF, Vivaldi, VLC); a double-click on one of their windows sends it. Settings → Canvas → Apps and Their Keystrokes edits the list, adds your own, and puts the presets back
- Search in Settings, above the sections: finds a setting by its title or description
- A Three Bells sound on the soundboard, after the bell and the chime; your own seven sounds move one key later (Ctrl+4 … Ctrl+9, then Ctrl+0)
- Hold or double-click an eye (a tile's, or the panic eye) to fade instead of switching at once; a single click waits the double-click time (0.3 s) before it acts
- Ctrl+W goes to widget mode and back; Ctrl+Shift+W quits (still asking about anything unsaved); Ctrl+Shift+click on the widget or close button quits whatever it's set to do. The global widget shortcut moves to Ctrl+Alt+W (a saved Ctrl+Shift+W moves with it)
- The pattern window's Timer section, simplified: OFF, one field for the length or the time (15 is minutes; 1830 or 18:30 a time to count down to) and Set; Reset, a Timer / Clock toggle showing which is on, and Start / Pause; then Black (fade the screen to black at zero), Warning (the chime when it turns orange) and End Sound (the Three Bells at zero), all off by default
- The pattern window's title is just its monitor: the number in brackets and the nickname, as [ 2 ] Left Dell
- OFF buttons for Media and Masks
- Hold Shift as you drop a window on an audience screen to skip the question (when Settings → Show → Ask Before Moving a Window onto an Audience Screen is on)
- The Inspector's Settings tab starts with Role: Primary Display and Audience Screen toggles, the same as the ☐ / ★ before a monitor's name
- An audience screen's mark is a red ring with a disc inside in place of the ☐ before its title (the ★ inside it for the primary), instead of a mark on its number; hold or double-click the ☐ or ★ to mark a screen as an audience one, or not (double-clicking its number still works)
- A monitor's number box has its top-right corner cut off (was bottom right), and only when it's surely behind a dock or adapter (USB graphics, or a converted signal); DisplayPort over USB-C no longer counts, as a plain USB-C cable looks the same. Hovering the number still says what's in between
- Media: a Stop button after Play / Pause: the video's screens fade to black over the Fade Time, then the video comes off them. Play / Pause shows Play unless a video is playing on a screen; Play on a video that's off puts it on
- Text fields beside buttons are as tall as the buttons
- Settings refuses a global shortcut on one of Seraphim's own window keys (Ctrl+W, Ctrl+Shift+W, Ctrl+1 … Ctrl+0 and the rest), and a saved one is put back to its default
- Pictures and videos moved or deleted leave the recent list when the pattern window opens
- A custom mask shape typed beside the presets (1.85:1, 21:9 …), applied with Enter
- A None pattern, first among the patterns
- The message under the clock is sent with Enter or Send; the button reads Hide while the message is on the screen
- A duplicate set to extend (Duplicate → None) shows its tile where it will go with the picture dimmed, as it still shows the screen it copies until Apply; its preview isn't interactive meanwhile
- Identify on a duplicate set to extend draws a small map of the arrangement under its number, its own place filled, reading "Extends here after Apply"
- `seraphim-cli screenshot … --replace` saves over a file already there (without it, an existing file is still refused, exit 4); the old file is swapped only for a complete new picture
- `seraphim-cli.exe` has the ꙮ icon and, in Properties → Details, its description, Seraphim as the product and the same version as `seraphim.exe`; both list English as their language
- The Motion pattern has a white edge round the screen (as Outline's), so it also shows whether the whole picture reaches the sides; its swatch in the pattern window and on the tiles is a small moving loop
- The message under the clock is twice as large, and a long one is made smaller to fit the screen's width instead of being cut off; it shows on the monitor's tile and in the widget too
- The Outline swatch matches the pattern: the corner squares, and the circle touching the shorter sides
- Borderless windows show a purple outline when hovered in a preview; the window menu's item reads just "Borderless", its icon and text purple while it's on
- The bell is shorter (1.8 s, was 3.2), without the long ringing tail
- Join two monitors into one screen (Inspector → Mode → Join With): for two monitors that touch along a whole edge, the same height side by side or the same width stacked. Maximize (and the double-click) spans both, Bring All Windows Here, Minimize All and Restore All take the pair, and patterns, pictures, clocks, messages and masks are drawn once across both. Windows itself still sees two monitors
- For projectors that blend their edges: an Overlap (pixels, or a percentage of the pair) both screens show, and a Blend Check pattern (a grid, a crosshair, and a ramp across the overlap) to tune the blend
- A joined pair's tiles are tagged "JOINED @ n" with a dashed seam between them; Seam Line puts a dashed line on the screens too (off by default)
- Joins are saved in profiles, and count as unsaved changes until saved
- The Inspector's Settings start with Mode (Duplicate, Join With), then Role; resolution, refresh rate, orientation and scale are under Display
- In demo mode: Apply puts the staged setup in place (windows and the primary's desktop icons go along); the soundboard plays; Identify marks the tiles; Find My Mouse works; made-up windows maximize and restore, go borderless, and come to the front from a monitor's menu

### Changed
- Identify is a toggle: the numbers stay on the screens until you click it again
- Media: the chosen picture or video shows large with its name under it, and the four before it in a row below (empty places shown as such); click one to use it. Files are used where they are, no longer copied into one folder; the folder button shows the chosen file in Explorer. The scale field is as tall as the buttons beside it
- Mask presets of the screen's own shape are greyed out (they'd do nothing)
- Button, menu and dropdown labels are centred on their capitals, not their line box, so they sit level with their icons
- The bells ring like cast bells (a bell's own partials, shimmering): the bell a deep chord with a clear bell over it, the Three Bells a bright bell struck three times; every built-in sound has headroom and a faded end, so nothing clips or clicks
- The soundboard: buttons without a background or outline, the volume ("80 %") a fixed width with a narrow menu; the buttons scroll when the window is too short
- Blackouts, masks and patterns cover the taskbar too; Seraphim goes above them only while its window is on a covered screen (coming back from the widget included), so it's never hidden behind its own black
- The duplicate monitor's cable is one smooth curve, without connector marks at its ends; the demo's media player shows a simpler pixel-art picture: one rolling green hill under a blue sky; monitor titles, subtitles and specs over previews have a 3-pixel halo
- Seraphim's own window in previews is an outline and ꙮ, with no fill
- The tray icon is the ꙮ alone, drawn at the tray's exact size (dark on a light taskbar)
- The widget's previews use its whole area; its buttons show over them while hovered
- The changelog in Settings → About folds open with a click, taller
- The Inspector's toolbar button lines up with the Inspector; the floating pattern window has only Close in its title bar and a dock icon of its own; docked, it's wide enough for its scroll bar
- Test builds with Apply switched on are published as pre-releases named `…-apply` (Apply changes the displays, with the 15-second keep-or-revert); every other build still only stages changes
- The test scripts put their folder and zip in the script's folder; a failed check is reported, not a failed run; nothing fails a run as a whole (a missing app or one that doesn't answer is a failed line too, and the report and zip are always made); the real-monitor test doesn't ask first, and runs with a single monitor or when every screen is for the audience, putting them back

### Fixed
- Red or garbage blocks inside icons on Intel Iris Xe graphics (a DirectX 12 driver bug with fully clear pixels; worked around for icons, the canvas grid and picture previews)
- Turning Identify off at once after turning it on could leave the numbers up
- A tiny custom mask shape (0.001:0.001) could crash the app
- Holding a tile's eye now completes the fade (the ring stopped short)
- The soundboard changed width with the volume
- Seraphim could crash while Windows changed the displays (after Apply, turning a duplicate into an extended screen, plugging a monitor in or out): "Invalid monitor handle" in the windowing library, now patched
- What wins on a screen holds on the real screen too: a blackout stays over a clock, timer, media or pattern started after it, and a pattern over the mask bars and the clock (the overlay windows were raised in the wrong order)
- The message under the clock flashed off for a moment every second (the window drew the picture, then the text): it's drawn off-screen and shown in one go
- The pattern window's pin kept the monitor it was opened for (usually the main one), not the one it showed when pinned
- `seraphim-cli screenshot` left out the message under a clock (the screen showed it)
- Settings → Shortcuts showed a missing-character box in "Widget ↔ Full Window"
- The test scripts' report showed "Â·" for "·" in its heading line (Windows PowerShell 5.1)
- The test scripts no longer leave `already-here.png` (the stand-in file the screenshot must not replace) in their folder and zip
- Demo mode logs a blackout going on, as it logs one going off

## v0.2.0 · 2026-11-24

### Added
- Settings → Window & Tray → Hide from Screen Captures (off by default): screenshots, Snipping Tool and screen recorders now see Seraphim; switch it on to leave Seraphim out of them as before. Seraphim's own previews cover its place either way
- Choosing a level from the volume menu fades to it instead of jumping
- Find My Mouse has its own Settings section, and its triggers combine: Shake to Locate (on by default, with its distance) and Double-Tap Ctrl (Left, Right or Off), as well as the shortcut
- Frame rate "30 fps adaptive", the new default: a screen where nothing changes drops towards 4 fps, and comes back to 30 at the first change. The fixed rates are still there
- Settings → Debug's readout has a third line, the previews' frames per second (in the widget too, left of Pin)
- Clock and countdown on any screen (the pattern window's Clock / Timer): a 24-hour clock with a blinking colon, a countdown from minutes, or a countdown to a time (24:00 is midnight). Large fixed-width digits centred on the screen, the colon centred on them; orange from 2 minutes left (countdowns of 10 minutes or less) or 5 minutes left (longer), then a red + counting up. Start / Pause and Reset, and a message line under the numbers that doesn't move them
- Masks: 16:9, 4:3, 2.39:1 or 1:1 bars over a screen (click-through), with the clock centred in what's left
- The pattern window: click a monitor's pattern swatch for a window you can move around, titled with its monitor, in four sections (Clock / Timer, Media, Masks, Patterns). It follows the selected monitor unless pinned, and closes with × or Esc. Click a pattern to show it over everything, again to take it away
- Vertical gradient pattern; the Outline pattern has a circle and corner squares that are round and square only when nothing stretches the picture; images can Stretch, and Tile starts from the screen's middle; long file names lose their middle, not their extension
- Audience screens: double-click a monitor's number to mark it as one the audience sees (red border on its tile, a people mark on its number)
- The pattern window remembers the last pictures: the newest shown with its preview, four more under it to pick again with a click
- The pattern window floats in a window of its own (by default) or docks beside the Inspector, with a dock button next to the pin; it can't be dragged about over the canvas any more
- The window menu's Borderless hides a window's title bar and frame, leaving just its content (a picture in a viewer, say); Show Title Bar and Frame puts them back. Apps that draw their own title bar (browsers, Store apps) may not change
- Pictures are decoded by Windows, so the media also takes HEIC, AVIF, JPEG XL, TIFF and camera RAW when their codecs are installed; animated GIF, WebP and APNG loop on the screens; decoding never holds up the window
- A new pattern or picture on a screen crossfades from the old one over the Fade Time
- Demo mode looks like Windows 11: a solid wallpaper per monitor, a taskbar with Start, search and separate app icons in the middle and the tray at the right, caption buttons at each window's top right, and windows that look like their apps (a browser with tabs, a code editor, Excel, a media player showing a pixel-art green valley, Notepad, File Explorer); desktop icons down the primary monitor's left; Seraphim's own window marked in the middle of the primary monitor's tile, its outline and ꙮ black or white against what's under it, as on a live preview; the tray is three small marks and a block for the clock
- `seraphim-cli state` prints what every screen shows; `seraphim-cli screenshot <monitor> <file.png>` saves a screen as Seraphim draws it. With `--demo`, control commands go to `seraphim.exe --demo` (its own pipe), never to the real one
- `scripts\seraphim-demo-test.ps1` and `scripts\seraphim-real-test.ps1`: an automated test through the CLI, on the demo or (auto-restoring) on the real monitors, with screenshots, the app's logs, and a zip to send for review
- Settings regrouped: Window & Tray comes first after About; a new Show section holds the Fade Time, the question before moving a window onto an audience screen, and the countdown's keys; the window menu's keystrokes moved to Canvas (Other Apps' Windows); Find My Mouse and Mouse Between Screens are together under Mouse
- Right-click menus are only as wide as their longest entry (a very long window title is shortened with …)
- Right-clicking a monitor's title or subtitle opens the same Windows menu as its number (Bring All Windows Here, Minimize All, Restore All)
- Typed countdowns: over a monitor's tile, type 15 then Enter for a 15-minute countdown, or 1830 then Enter to count down to 18:30; the same in the pattern window's Clock section
- Videos as media: choose or drop a video (MP4, MOV, MKV, WebM, AVI, WMV …) like a picture. It plays with mpv when `mpv.exe` is beside `seraphim.exe` or on PATH (mpv plays nearly everything), else with Windows' own player (MP4/H.264 everywhere; HEVC, VP9 and AV1 with their Store extensions). Loops and is muted by default (Loop and Mute in the pattern window, with Play / Pause); fits, covers, stretches and scales like a picture. On its screen, Space plays and pauses, ← → seek 5 s (Shift: 30 s). A clock or countdown on the same screen shows over the video. mpv is found beside Seraphim, in an `mpv` folder there or one level up, or on PATH. A video paused for 30 s lets its player go, leaving its last frame; Play carries on from there. Recent videos show a frame as their preview. A file neither player can play says so once
- Pictures can be SVG; a % field sets a picture's size on top of its fit; Cover is the default fit
- Soundboard: a bar down the window's right side with square buttons: a bell, a three-tone announcement chime, and seven slots for your own sounds (drop a WAV, MP3, WMA, AAC or FLAC file on one). Each plays once with a click or Ctrl+1 … Ctrl+9 (in the window or the widget); the playing one shows an equalizer and an outline; pressing another fades the first out and the new one in. Its volume menu is at the bottom of the bar. Windows' own Media Foundation plays them
- Keys over a monitor's tile: Ctrl+B blacks out that screen; over one with a clock or countdown, Space or Enter starts / pauses it, Ctrl+Enter resets it, and ↑ adds 10 minutes, ↓ takes 5 off, → adds 1, ← takes 1 off. The Inspector moves to Ctrl+J
- While a picture is dragged over the canvas, every tile shows it's a place to drop it, the one under the pointer highlighted
- Drag a picture from Explorer onto a monitor's tile: it's copied into Seraphim's pictures and shown on that screen, filling it (Cover)
- Audience screens in the Tabular view: a column with a people icon; Settings → Safety → Ask Before Moving a Window onto an Audience Screen (off by default); in builds with Apply, applying a change to an audience screen asks first
- Brightness and contrast over DDC/CI can be dragged in the Inspector, in builds with Apply (writes are sent at most ten times a second); other builds still show them read-only
- `seraphim-cli` can ask the running Seraphim to act, for a Stream Deck or a script: `blackout`, `pattern`, `audience`, `timer` (start 15m, to 18:30, clock, pause, reset, message, off) and `profile load`, on a monitor by number or id, `all` or `audience`. It goes over a local pipe that refuses remote connections; nothing goes over the network. Exit code 3 when Seraphim isn't running or there's no such monitor
- Global shortcuts (Settings → Shortcuts): black out the audience screens (Ctrl+Alt+Shift+B), black out the screen under the pointer (Ctrl+Alt+Shift+K) — chosen not to clash with browsers' and Office's own, and, when you set them, start / pause and reset the countdown on the pattern window's monitor
- Hold an eye for a second to fade its screen to black (a ring fills while you hold), or back; Settings → Preview → Fade Time (1 s by default) sets how long fades take, the volume menu's included
- The panic eye, top left of the canvas: blacks out the audience screens (or every screen when none is marked) in one click, and brings them back with another
- Tiles show what each screen shows over its desktop (clock, mask, pattern, media), which previews can't capture
- What's on each screen (blackouts, patterns, clock and countdowns, masks) and the audience marks come back after a restart (`show.json`); a running countdown carries on as if Seraphim never stopped
- Undo and Redo buttons left of History (Ctrl+Z, Ctrl+Y): every staged change is a step, Discard included, and past the staged ones Undo stages the newest applied change back, as History's Undo does. History lists what's staged but not applied yet, and each applied change under a divider with when it was applied
- Right-click a window on a preview for its menu: Bring to Front, Send to Back; Maximize / Restore and keystrokes that put apps full screen (F11, Shift+F5, Ctrl+L, and your own from Settings → Shortcuts → Window Menu); then Restore, Maximize, Minimize and Close (Alt+F4), greyed out when they don't apply. The box beside Maximize / Restore or a keystroke makes it what a double-click does for that app, remembered per app (PowerPoint → Shift+F5, say). Optionally, it also runs when the window is sent to another monitor
- Right-click a monitor's number for its Windows menu: Bring All Windows Here, Minimize All, Restore All, and the windows on that monitor to jump to
- Widget: its own frame-rate menu, a resize grip in the bottom-right corner, its outline on its own previews, and Esc twice (with nothing else open) switches between the widget and the full window

### Changed
- Find My Mouse's ring is just the circle with a crosshair in the middle (no dark halo or fill)
- The widget's previews sit below its buttons, never under them; the widget's smallest size keeps room for both. Pin is an outline
- Settings opens with About first
- The version number opens Settings → About, which has the whole changelog (scrollable, bullets hanging in the margin), a Check for Updates button, and the update with its Download button when there is one; the changelog popover is gone. The version number has no background on hover
- Settings: each section starts with a large title over a line; the section list has its top border
- The tray icon's menu also has Widget Mode, Minimize and Settings…
- Every button shows the hand pointer; text in the window (warnings, values) can't be selected by accident
- With the Inspector closed, the canvas is read-only: monitors can't be picked or moved and the staging buttons are hidden, while windows on the previews still work, as in the widget
- Identify also shows each monitor's nickname and model beside its number, and outlines the whole screen's edge
- The Inspector's Copy copies as Markdown in one click, and has no outline
- Titles, subtitles and specs on the canvas have a halo in the canvas colour, so they stay readable over previews; on the canvas and in the Inspector, the title's capitals start level with the number box's top and the subtitle ends level with its bottom
- The nickname is edited in place, in the title's own font, with no box around it
- The eye buttons are as big as the number box (on the canvas, kept clear of the header's end) and the pattern swatch (in the Inspector)
- Apply, in builds without it, has a dashed outline instead of looking merely disabled
- Windows sent to another monitor keep their size (Windows rescales them for that monitor's scale), and are only made smaller when they wouldn't fit; they're brought to the front there. Moved within a monitor, a window stays where it is in the stack
- Bring All Windows Here is on the monitor number's menu rather than anywhere on the tile
- Pin is for the widget only: the full window is never on top of other apps. Blackouts and test patterns no longer stay above everything: they sit just below Seraphim (which comes back above them whenever it's brought forward), so Seraphim is always reachable and other apps can be brought above them
- The mute button shows the sound: an equalizer while something plays, the speaker when quiet, and solid red with the muted speaker when muted. 0 % counts as muted; unmuting from 0 % (button or the keyboard's Mute key) turns it up to 10 %
- Dragging the volume slider while muted unmutes, as Windows' own slider does
- The equalizer stops as soon as the sound does (it follows the output's level, not whether an app holds the audio open)
- Sound going to another device (headphones, speakers) has no badge or cable on the canvas any more; the cable from a monitor that plays the sound has no glow
- The volume and output buttons keep one width, and their menus, the profile menu and the frame-rate menu are as wide as their button; dropdowns no longer keep a focus outline
- In demo mode, the made-up desktops show their windows where they've been moved, and the sound output can be switched
- A changed resolution or orientation moves the monitors beside and below it along, so they keep touching, the way Windows Settings does

### Fixed
- Rotating a monitor and rotating it back (without applying) put it somewhere else instead of where it was
- A duplicate monitor's box on the canvas could be wider than the tile it duplicates
- Lines could flicker between the canvas's grid dots as the window moved

## v0.1.0

### Added
- Crash reports: if Seraphim crashes (a bug in Seraphim, or a driver failing inside it), it writes what went wrong, where and a backtrace to `crash-<date>-<time>.txt` in its logs folder; the next start shows it under the warning sign, and Settings → Debug's copy includes it. Freezes too: when the window doesn't respond for 5 s, a report says what Seraphim was doing and where it was stuck, and notes how long it took if it recovers. Crashes it can't report itself (a stack overflow, a fail-fast abort, a hang Windows closed) are read from Windows' own crash record at the next start; a run that ended with no record at all (shut down, ended from Task Manager, power loss) is noted as such. Each build's symbols (`seraphim.pdb`) are kept as a separate CI download, for function names in the backtrace
- Mouse between screens (Settings → Shortcuts, off by default): where monitors' edges don't line up, the pointer is carried across to the nearest point of the monitor beside instead of stopping; "Carry across and wrap around" also takes it off the desktop's outer edges round to the far side
- Docks and dongles: a monitor behind one has its number box's corner cut off, and Specs → Connection says what's in between: a USB graphics dock or adapter (by its own name when it reports one), USB4 / Thunderbolt, or an adapter that converts (the computer sends DisplayPort but the monitor's EDID is an HDMI input's, for example). Hover the number for the same. `seraphim-cli monitors` reports it as `through`. Passive cables and DisplayPort hubs that don't change the signal can't be seen
- Scale: pick any scale Windows offers for a monitor from the inspector, the Tabular view or a profile (staged; applied by builds with Apply, and undone by Revert). With a new resolution staged, the list shows the scales that resolution allows (the scaled desktop stays at least 1024 × 600), and a staged scale it doesn't allow goes back to the current one. A monitor with a custom scale shows it without a choice
- Motion test pattern: a frame ticker, a bar sweeping at constant speed, and the refresh rate the monitor actually delivers with the frames missed so far, timed to that monitor's own refresh
- Interactive mode in the widget: hover, click to focus, drag (onto another tile to send it there) and double-click to maximize windows from the widget's previews
- Send a window to another monitor: in Interactive mode, drag it from one preview onto another tile; it lands where you drop it, sized to take the same share of that screen (maximized windows stay maximized). Right-click a tile → Bring All Windows Here
- Unsaved changes: the profile status shows a warning with how many settings differ from the active profile ("Unsaved setup" with none saved), and quitting asks to save them (Save, Quit without saving, Cancel)
- The profile button always opens its menu, which always ends with Manage Profiles…
- Manage Profiles: Duplicate, Delete, Import… and Export All… are labelled; Delete takes a second click to confirm
- When a monitor of the active profile is plugged back in, the profile's layout is put back (staged; applied at once in builds with Apply)
- While Seraphim is in front, the keyboard's Volume Up / Down keys move its volume 1 % at a time (10 % with Shift) and unmute, and Mute toggles mute
- "seraphim.exe--demo.bat" in the download starts the demo with a double-click
- `seraphim-cli.exe` in the zip: monitors (with `--ddc`, brightness, contrast and input too), profiles, what loading a profile would change, whether Windows would accept it, and EDIDs, as JSON for scripts and agents, or `--format table` for people; `watch` prints a line on every display change (changes nothing; `--demo` works anywhere)
- Find My Mouse: tap Left Ctrl twice (or Right Ctrl, or shake the mouse; Settings → Shortcuts) and a ring shows where the pointer is on the previews; a click, a wheel turn or any key hides it (Ctrl twice while it's up shows a fresh one), and once you move it fades shortly after you stop. Ctrl+click and Ctrl+wheel don't count as taps. Shake has a distance setting for sensitivity, and a global shortcut (Ctrl+Shift+L) shows it too. While Seraphim is hidden or minimized, the ring also goes around the real pointer (or keep it to the previews: On the Screen → Never)
- Seraphim's own CPU and memory use, two lines of two-digit percentages ("CPU 03%", "RAM 12%"), top right of the canvas or at the left of the Tabular audio bar (off by default; Settings → Debug turns it on)
- Only one Seraphim runs at a time: starting it again brings the running one forward
- Settings, history and profiles are never overwritten when Seraphim can't read them: a newer version's `seraphim.conf` is copied to `seraphim.conf.v<N>` first; a broken `seraphim.conf` or `history.json` is moved to `.bad` (`.bad.2`, … if one is already there); a profile file that can't be read blocks saving over it; if a file can't be moved aside, changes last for the session only
- Update check: a dot after the version number when a newer release is out; the changelog shows it with a Download button (Settings → Window & Tray turns the check off; it's the only network request)
- Interactive mode: over a preview, hover outlines and names a window, click focuses it, drag moves it (across monitors too), double-click maximizes or restores
- Blackout: a click-through black overlay per monitor (eye buttons on the canvas, in the inspector, the table and the widget), with the always-a-way-out rules
- Demo mode (`seraphim.exe --demo`): made-up monitors to try the whole UI without the hardware; CI saves screenshots of the main views
- New app icon: no gaps between the eyes
- A warning sign left of the gear when this session has logged errors or warnings; it opens Settings → Debug
- Settings → Debug leaves out anything personal or identifying (user and computer names, serial numbers, device and endpoint ids, Bluetooth device names, window position) and lists the app's recent warnings and errors
- History: kept changes with time and Undo (stages the setup from before; Ctrl+Z for the latest); kept in history.json
- Tabular view: resolution, refresh, orientation, HDR, mirror and primary cells stage edits
- Monitor brightness, contrast and input read over DDC/CI (read-only), in the inspector, the table, the Debug report and saved profiles
- Widget mode: a small, taskbar-less window of live previews; Pin and back-to-full-window on hover; tray icon or double-click returns
- Shortcut editing for the global shortcuts in Settings
- Downloads come with SHA-256 hashes: in each build's summary, as `.sha256` files, and as `SHA256SUMS.txt` and in the notes of a release
- Editing (staged): drag monitors on the Pixels canvas, snapping to touch the others with alignment guides; arrow keys nudge the selected monitor (Shift for a bigger step)
- Inspector dropdowns for resolution (native marked), refresh rate, orientation and mirroring, an HDR switch, and a click on ☐ makes a monitor primary; changed values show in the accent colour
- Staged changes reshape their tiles at once (the preview turns with a rotation) and leave a dashed BEFORE outline
- Staged list with a count: each change can be removed on its own; Discard drops them all; Apply becomes Confirm while it's open
- Loading a profile stages its settings for the connected monitors it knows
- Profiles: save, save as, load, and Manage Profiles (rename, duplicate, delete, choose stored settings, update from current, import / export)
- Monitor nicknames, shown instead of the model everywhere
- Physical size override (diagonal or width × height, linked) for the Physical canvas and pixel density
- Copy specs as text or Markdown
- Test patterns on any monitor (colour bars, solids, gradient, grid, outline or your own picture)
- Audio controls: volume slider and menu, sound output menu (monitor speakers and other devices), mute; follows changes made elsewhere in Windows
- On the canvas, a link from the sound output's monitor to the mute button, or a badge with an activity equalizer when sound plays elsewhere
- Tabular view: Name, Mirror and Sound columns, icon headers for brightness and contrast, copy-all button, Audio bar; Interactive and frame rate are hidden there
- Mirrored displays: the mirroring monitor's header floats above its source with a cable between the badges; the source's title line reads "▪ MIRROR @ N"
- Live previews of every monitor (Windows.Graphics.Capture), at the toolbar's frame rate
- Previews slow to 1 fps or pause in the background, and pause when minimized or in the tray (Settings → Preview)
- Seraphim's own window shows in previews as an outline with ꙮ, since capture leaves it out
- Tabular view thumbnails update at 1 fps
- Every connected monitor, read from Windows: layout, mode, scale, orientation, HDR, port, graphics card and EDID
- Graphical canvas drawn to scale in pixels or physical size; Tabular view
- Inspector with Settings and Specs tabs: identity, panel, colour capability, link and raw EDID, with Copy
- Identify shows each monitor's number on its screen
- Spec search link opens a DuckDuckGo search in the browser
- Updates by itself when monitors are plugged in, unplugged or changed
- Settings window: preview, canvas, safety, window and tray, profiles, shortcuts, About, and Debug with a copyable report
- Start with Windows: a shortcut in your Startup folder (no administrator rights needed)
- App window with custom title bar, toolbar and bottom bar; tray icon; logs in %LOCALAPPDATA%\Seraphim\logs

### Changed
- Tabular view: thinner rows; the blackout column comes first; dropdowns in a column share one width so their arrows line up; a native resolution is in bold, and "—" is always grey
- Inspector: values line up on the left with the dropdowns; a native resolution is in bold; Copy is on the Settings tab too (text or Markdown)
- "Mirror" is now "Duplicate", as in Windows' Win+P (UI text only)
- The canvas draws monitors touching, as Windows places them; titles and specs go above, below, beside or inside each tile, wherever there's room; duplicates float right above their source
- Interactive mode's tip is one line, and fades out after 5 s until Interactive is switched on again
- The canvas audio controls have an AUDIO label, like the Tabular view's
- While this session has logged problems, the warning sign takes the gear's place (it opens Settings → Debug)
- Downloads are one folder (no zip inside a zip); the licences are in `licenses\`; README.txt shows the project page, version, release date and build
- Less work per frame: the canvas dot grid is one repeating picture, and DDC/CI and audio values are copied only when they change
- Less memory and a faster start: Seraphim draws with DirectX 12 only (no Vulkan or OpenGL drivers loaded) and on the power-saving GPU, so laptops don't wake their discrete GPU for it
- Faster, lighter previews: only the parts of a screen that changed are read back from the GPU, converted and uploaded (a still desktop costs next to nothing); every screen, HDR ones included, is captured as 8-bit, so HDR previews may look a little flatter; converting a frame takes about half the time
- Volume, mute and output changes made elsewhere show at once; the audio thread sleeps until Windows reports a change, and checks for playback only while the equalizer can be seen. No more 30 fps redraws for the equalizer in widget mode, which doesn't show it
- Licence: GNU GPL v3 (was MIT)

### Fixed
- The widget's Interactive button works when the full window has Preview off or shows the Tabular view
- Moving or maximizing another app's window from a preview no longer freezes Seraphim when that app isn't responding
- Dragging a physical size past its limits leaves the size where it was instead of going back to the EDID's
- Shortcuts (Ctrl+Enter, Ctrl+Z, arrow keys) do nothing behind "Save before quitting?" and the keep-or-revert countdown
- Reset Defaults in demo mode leaves Start with Windows alone, and test patterns stop showing a picture that's no longer chosen
- A refused profile rename puts the name field back to the profile's name
- Monitor numbers sit in the middle of their boxes, and the ☐ / ★ before a name is centred on it
- The spec-search icon after a monitor's name sits on the text's baseline
- Duplicate cables run behind tiles and number boxes; in Physical units duplicates show at their real size
- In tile headers the subtitle sits on the number box's bottom edge, and a middle dot separates the title from DUPLICATE @ N
- Sound sent to a monitor that says it has no audio is flagged: the cable and the mute button turn orange
- Sharper icons: drawn at their exact size on whole pixels instead of scaled down from 32 px
- The toolbar's buttons no longer run under the window buttons when the window is narrow; they collapse to icons
- The version label sits on the wordmark's baseline; the Staged list is only as wide as it needs
- Profiles find a monitor by its serial whichever port or cable it's on; two identical monitors reporting the same serial no longer get mixed up (nicknames, profiles, staging)
- After a monitor is unplugged or plugged in: a blackout stays on its own monitor when Windows renumbers the displays, test patterns close instead of landing on another monitor, and previews of a monitor that came back no longer freeze
- Apply builds: a staged refresh rate is applied as the display's own exact rate (picking "59 Hz" sets 59.94 Hz, "144 Hz" the monitor's 143.98 Hz), and an unchanged rate is left exactly as it was
- 59.94 Hz and 60 Hz are told apart (60 Hz can be picked on a 59.94 Hz monitor, and staging it counts as a change), while 143.98 Hz still matches the listed 144 Hz
- After applying, the Staged list no longer shows a phantom move that would undo it
- Loading a profile with a monitor missing closes the gap it leaves; a mirror moves with its source when a resolution change pushes it aside
- Two profile files with the same name load once (the extra copy is reported, not shown twice)
- The Refresh dropdown was blank on monitors running at a fractional rate (e.g. 143.98 Hz), and "Current layout matches profile" could miss a match for the same reason
- A profile whose file couldn't be deleted no longer disappears from the list; Seraphim says why
- Loading a profile, or Undo, could leave the wrong monitor primary when another connected monitor wasn't part of it
- Removing one mirroring change from the Staged list could make a monitor mirror a mirror
- Settings → Debug no longer shows the serial of an unplugged monitor named in `seraphim.conf`, and a one-character serial no longer blanks every matching character in the report
- A display change made in Windows Settings no longer shows up as staged changes that would undo it
- Loading a profile no longer leaves a monitor mirroring a mirror
- A monitor whose Windows name isn't in English (and has no EDID name) could crash Seraphim
- A profile that couldn't be saved or renamed no longer appears saved; Seraphim says why
- Apply builds: Revert and the countdown also put HDR back; quitting during the countdown reverts

### Known issues
- Apply is switched off: staged changes are only previewed until applying has been tested on real hardware (developers can build it with `--features apply`)
- DDC/CI is read-only
