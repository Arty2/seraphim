# Changelog

What each release brings for the person using Seraphim: what's new, the fixes that matter (crashes, lost work, things that didn't work at all), and changes to `seraphim-cli` that scripts depend on. Every other fix is in the project's history on GitHub. The version in Settings → About opens its release there.

## v0.6.7 · 2026-12-30

### New
- Remote Devices: an app such as Ophanim can change its own nickname, until you name it here. Your name shows on the device at once, and it can't change it any more. Leaving the name's field without typing changes nothing
- Remote Devices: a virtual screen turns to portrait or landscape with the device that shows it, for an app that says how it stands, such as a monitor in Ophanim. Turned here, it stays that way until the device is turned again

### Fixed
- Switching Preview off no longer puts the picture picked for Next on the screen
- `seraphim-cli timer` pause, reset, lap and added time, and the keys on the screen itself, act on the timer that shows, not on one waiting in Next
- Settings that couldn't be saved are tried again, and a shortcuts file that can't be read is never written over
- Saving a setup again keeps the brightness, contrast and input of a display that doesn't tell them. An imported setup's planned displays no longer take the settings of others
- An update cut short, by a power cut say, is finished or undone at the next start

## v0.6.6 · 2026-12-29

### New
- A browser on this PC may show the display it's on, as pictures within pictures, instead of a note to move it

### Fixed
- Ophanim is listed as a device that only mirrors. It gets a screen even when no display is marked for the audience, instead of showing as disconnected

## v0.6.5 · 2026-12-29

### New
- A new ꙮ logo: seven holes in the shape round them, white, or dark on a light taskbar. While something is Live it turns to an outline with seven dots
- Remote Devices: a button shows the certificate's fingerprint, to compare with what an app shows, and a button copies the address and PIN. New PIN makes a new certificate too
- Remote Devices: pin the window; turning devices off takes a second click; the PIN hides once a device is in; Reveal holds still, with its tone, for 3 seconds. The canvas shows devices by nickname, sharing ones too
- Remote Devices: a button turns a sharing device's camera, 90° clockwise at each press. A shared screen under it stays as it is, and so does the picture on the device
- A sharing device shows less: Stop Sharing has the live color, nothing speaks of displays, and Debug comes only with a tap. In full screen, a mirroring device has no Debug button
- Seraphim follows Windows → Accessibility → Text size: the whole UI grows with it, as far as the display has room. Test patterns and screen output don't change

### Fixed
- Remote Devices: the buttons of the first device are no longer cut off
- Settings no longer runs off its right edge or shrinks when Seraphim is minimized, and fits a small display at high scaling
- A day's log stops at 10 MB, whatever repeats in it
- The size shown for a sharing device follows a camera that was turned
- Sharing again right after a bad connection works at once

## v0.6.3 · 2026-12-29

### New
- Remote Devices: a phone, tablet or computer can share its camera, and a computer its screen, with a shared tab's sound. Each device is now Mirror, Share or Control, and its page changes over at once. What it shares is in the Show panel's Media, beside your cameras. It needs mpv
- A computer that shares its screen can show its camera with it: small in a corner, side by side or large. You choose where on the PC, and Swap trades the two
- The PIN page asks for a nickname too, if you like, so you know which device is which
- `seraphim-cli cameras` lists the devices that share, with `"device"` in its JSON, and `seraphim-cli media … camera` shows one

### Fixed
- Security: Seraphim and `seraphim-cli` could load a harmful library (a `.dll` file) placed beside them, in Downloads for example. Windows' own libraries now come only from Windows' folder
- Settings → Debug: the report also hides the name of your user folder, where it isn't your user name
- Seraphim no longer stops responding while a message is open, such as the one that says a video can't play, or while you choose a file in Setups → Import or Export All. An export that fails now says so

## v0.6.2 · 2026-12-25

### New
- Show panel → Media → Play in Sync, beside Loop: every display whose video is exactly as long plays it at the same moment. Play, Pause, Stop, Loop and jumps go to all of them; volume, Mute and subtitles stay each display's. The show square above a display's tile has the sync icon while its video is in sync, and says why when it isn't. With the same file on several displays, only the one you turned it on from keeps its sound. It needs mpv
- Subtitles for each display's video: a file beside it with its name (`film.el.srt`), a track in it, or any other file. They need mpv too. A video that came with subtitles of its own no longer shows them unless you pick them
- Media: the icon before the file's name says whether it's a video or a picture. On a controlling device, the chosen fit shows its name
- `seraphim-cli media` takes `open` (a file or link, Live), `position`, `rotate`, `mirror` and `subtitles`; `sync videos` and `timer … white` are new. `state` tells them all

## v0.6.1 · 2026-12-25

### New
- When a display disconnects, the windows on it go to the main display, and back when it's connected again, except those you moved since. Settings → General → Move Windows From a Disconnected Display turns it off; `seraphim-cli setting windows_follow` too
- Virtual screens look and work like the other displays: the same header with renaming, Mode, and orientation (landscape, portrait, flipped). Under the name stand the browser and address of the device that shows it, for a remote control too. One that shows another display stands above or below it, as a duplicate does; the Inspector says whose picture it is, not the canvas. Own Show is now Virtual Screen, the first choice under Duplicate, and a new one is called Screen A
- Inspector: "Duplicate of" or "Joined with" and the other display's name, under its connection. For joined displays, Desktop too is now Virtual Desktop, and the number of one joined to its left points at it. The PJLink tab has a Copy button. A wireless display says Miracast, also when its receiver is plugged into a TV by HDMI
- Canvas: double-click an empty spot to sketch, and a slanted line shows both diagonals of its rectangle. An overlap always has its dashed lines there, a plain seam only while Seam Line is on. A disconnected display's border, number and texts are one gray, and a click on a virtual screen's disconnected icon deletes it
- Remote Devices is beside Settings, after the version in the toolbar, and while it's off its address, QR code and PIN are there, grayed out; if it can't start, a warning sign by its title says why and opens Settings → Debug. It's a window you can move, as Settings is, and its link has a Share button. Each device has a header like a display's, with its letter, browser and address. It gets a virtual screen of its own as it connects, Mirror picks the display that duplicates, as Duplicate in the Inspector, with two joined displays as one choice, shown whole; and Control is a switch. A device you disconnect stays out, PIN or not, until its link icon lets it in again or you forget it. Reveal makes a device flash and beep, with its letter and address. On a tablet in control, the displays are there where they stand, as in the widget, to pick from, with their desktops at a frame rate you choose. Stop All is beside Mute. On a mirroring device, the buttons are black and white and show only while you touch it or move the mouse; Debug lies over the picture and says what it takes to find out why a device doesn't connect or play: the time, addresses, the Wi-Fi network your PC is on, browser, system, link, the video's size and errors, and why there's no sound; a QR code, at its button, takes it all to another device. It's on the PIN screen too, and where the browser trusts Seraphim's certificate, the page opens even without the PC. A controlling device has it as its last tab, with a copy button. A device that joined comes back by itself until you forget it, so there's nothing to set on it.
- The toolbar's Preview button is hidden while the previews are on; Settings → Previews → Preview Button in the Toolbar brings it back
- Show panel: Send Next to Live, one button, puts everything that waits on the screen; a click on the left picture puts it back. With the panel docked, the toolbar's buttons line up with it and the canvas. Under the name, the port and graphics card too. No close button: hold Ctrl+Shift and the dock button closes it, as the widget's does; Esc and the Show button close it too. The widget has a row for virtual screens and disconnected duplicates
- The logo is seven red dots while something is live. The toolbar's notices are one kind of dot: blue after the version for an update, yellow for a problem, on the gear or on Remote Devices, and blue on Remote Devices while a device is connected; its icon is blue while it's on. Settings → About: the version opens its release page on GitHub; the changelog is no longer in the app
- Demo mode: right-click a display to disconnect or connect it. The Show panel has a picture and a video to try. CONTROL is now OPERATOR
- `seraphim-cli profile save` and `profile delete`, and `demo-display` for the demo. `state` gives a virtual screen's `orientation`, in place of `portrait` and `turned_deg`

### Fixed
- Devices: a display's live picture no longer goes black for a moment when its film starts over, a device stays on a virtual screen that starts to duplicate a display, and a browser on this PC no longer shows the display it's on, over and over. On a controlling device, sounds no longer lie over Stop and the volume, and Next stands beside Live, crossed out while Preview is off. On the canvas, a remote control's card no longer lies under a virtual screen's. A TV or tablet with an older browser can join. On a device in control, a timer or message typed for one display no longer goes to another when that one closes, and Next and Live have a line between them
- Settings stays out of screen captures while Hide from Screen Captures is on, and opens on the display Seraphim is on. Widget: when the pointer leaves, it turns transparent at once, no longer with square corners and its background for a moment. Identify's labels stay on their own display, also on a portrait one and on duplicates. Long menus scroll instead of running out of the window. Mute, then another sound output: the first is left muted at its own level, not part way down
- The detached Show panel's title in the taskbar no longer changes every second with the timer, which may be what made the panel flash. Its top edge is as thin as the others. It no longer opens out of reach, where a display was that has gone
- `seraphim-cli profile save` and `profile delete` that fail say why, with no message box on the PC to wait for. `focus off` takes the focus off, and the window has its size again after the widget
- Releases have no hash files: GitHub shows the same SHA-256 beside the zip. The test scripts and their list are in `testing`, beside the app

## v0.5.12 · 2026-12-24

### New
- Joined displays: an app's own maximize button now fills both. Restoring puts the window back where it was. Settings → Application → Maximize across Joined Displays turns it off; `seraphim-cli setting maximize_across` too
- Demo mode shows a small hall: the operator's display, two projectors joined into one screen for the audience, the speaker's display with the timer, a duplicate, two virtual screens and a remote control. One projector starts off, to be switched on from the canvas. The video player plays a film, and fills the screen when maximized
- Canvas: a display that's off has Power On in the middle of its tile, with nothing behind it, in the widget too. While one of two overlapping projectors is off, the other's picture fades out over the overlap; Fade, under Overlap, turns that off. The seam is a thin dashed line in the border's color. Duplicates stand by the display they copy, with no line, also while disconnected; a device that controls the show has a card under the main display
- Virtual screens have a letter in a square with a cut corner, A, B…, instead of V1, V2, and are dashed until a device shows them. `seraphim-cli` takes either: `timer A 5`. Docks and adapters no longer cut a number's corner. The desktop they mirror can be 720p or 1080p, with Fit, Cover or Stretch for devices of another shape, and a quarter turn at a time for a TV mounted on its side
- Inspector: the power button is an icon at the nickname, in the Live color while the display is on, Preview's while it warms up and white while it's off
- Volumes are one field, dragged or typed, without the presets menu. The whole logo has the Live color while something is live

### Fixed
- After the graphics driver restarts or is updated, previews and the overlapped desktop of joined displays come back by themselves
- With displays joined, making the window very small, or leaving the widget, could crash Seraphim. After any crash the pointer comes back if Find My Mouse's big arrow was up, and mpv closes too
- A clock, Noise or an animated picture that opens on an empty screen moves at once. Noise's hiss comes back after its sound device goes. A video paused for long stays in the previews
- Holding Ctrl+Enter a little too long no longer reverts what it just applied, and a shortcut held down switches once instead of flickering. Undoing Apply puts HDR and scale back even when Windows refuses the old resolutions
- Devices: a display's live picture or a video no longer stays frozen after the Wi-Fi drops for a moment, a slow device catches up sooner, and a virtual screen that mirrors a duplicate shows its live picture, not black
- Playlists, loops and the waiting music go on while Seraphim is in the tray or minimized. Media whose file is missing no longer puts the screen's last media Live instead; `seraphim-cli media` says the file isn't there
- Security: the updater refuses an older version offered as a newer one, and a yt-dlp settings file (`yt-dlp.conf`) in the folder Seraphim was started from, or among downloaded videos, is no longer used; it could run any program. The log no longer holds a setup's name or the path of a file that couldn't be opened
- Connecting or disconnecting a display no longer starts the videos on the other displays over, and when Windows fails to list the displays for a moment, blackouts, staged changes and joins stay
- `seraphim-cli`: `--` ends the options, so a message can start with a dash; `state`, `update` and `setting` answer as tables too; with Seraphim running but silent the exit code is 4, not 3; `update --wait` ends when the update fails; `--front` is refused on anything but `focus`. It can reach Seraphim again after another program held its connection without reading the reply, and an `update` it was told had no answer no longer installs later

## v0.5.8 · 2026-12-24

### New
- Widget: a display that's off has Power On in the middle of its tile, for projectors (PJLink) and displays that can be woken over DDC/CI

### Fixed
- Widget: the number, eye and Show square of a display under another go below it, no longer over the other's picture; borders no longer overlap; the shadow and border stay away until it's hovered, pinned too

## v0.5.7 · 2026-12-23

### New
- Table: the Inspector opens beside it too (Ctrl+J, or its button above Mute); a small layout of the displays (click one for its row, double-click for the canvas); Add Planned Display is its last row, no longer in Manage Setups; the panic button is at the left of the sound controls, and Stop is right above the waiting music
- Standby and Power On are a labelled button at the top of the Inspector, for projectors (PJLink) and displays that can do it over DDC/CI, in place of the eye and the Show square. On the canvas, a projector that's off says Power On where DISCONNECTED was, and its number square takes it out of the setup again
- A program that joins as a device, such as the Bitfocus Companion module for a Stream Deck, can say its name, so Devices doesn't list it as Device. What such a program sends and gets is written down in `docs/devices-protocol.md` on GitHub

### Fixed
- A setup's brightness and contrast are set again when one of its displays reconnects, as soon as the display answers
- While the layout changes, a new brightness, contrast, input or power mode can't reach another display than the one it's for
- Displays that write their list of controls in capitals or with spaces show their inputs
- Projectors: a switch no longer reports a failure while the projector is only slow to answer; one switched on during a blackout goes dark too; On with Setup waits when Windows refuses the setup's changes; and a projector connected to a display you're matching with a planned one, or that gets another port meanwhile, stays connected to it
- Standby works on the main display when another one that stays on duplicates it
- Table: a nickname can be typed with the Inspector open beside it

## v0.5.5 · 2026-12-23

### New
- Switch a projector on and to standby over the network: the Inspector's new PJLink tab connects any display to its projector by address and PJLink password, and shows its model, serial, light-source hours and faults. The password stays in Windows Credential Manager
- A projector that's off gets a power button in its number square, and its outline says how long it has been warming up. Standby always asks first
- A blackout also turns a connected projector's picture and sound off (A/V mute, its shutter if it has one) once the screen is black, and back on as the blackout goes; the sound button shows it
- On with Setup: loading a setup switches its projectors on, with Apply
- Planning a display from a measured diagonal always works: its display icon saves today's displays as a setup first when there's none
- Over a measurement, the pointer says what a click does: type its length or its size (`1920x1080`), plan a display, or an X to clear it. Typed ones go up to 7680 pixels or 10 meters a side
- A duplicate no longer has an eye and a Show square of its own: its source's do both
- The cut corner on a number (a dock or an adapter) is at the bottom right, and in the Show panel too

### Fixed
- Epson projectors show their maker's name instead of SEC, and `seraphim-cli projector` recognizes them; it also says more when a projector doesn't answer

## v0.5.4 · 2026-12-23

### New
- A guard against a Windows bug: reading some displays' settings can crash the PC. Seraphim never reads the two models known for it, and if the PC goes down during such a read, it stops asking that model; the Inspector says so, with Turn On Again

### Fixed
- When Seraphim stops responding for a few seconds, noting why no longer leaves it stuck for good, and the crash report says where it was stuck
- A display change you haven't kept yet no longer stays if Seraphim closes unexpectedly: restarting the PC brings the earlier layout back, and Seraphim's next start offers the setup from before it
- When Windows refuses a Revert, the earlier layout stays in History after another Apply too
- Brightness and the other display settings no longer disappear from the Inspector when a display misses an answer, and are left alone while the displays sleep
- Displays that list their inputs without spaces show them
- `seraphim-cli projector … --wait` keeps trying when the projector refuses a new connection while it warms up or cools down; without `--wait`, `on` and `standby` succeed once the projector has accepted them

## v0.5.3 · 2026-12-23

### New
- `seraphim-cli projector <address>`: talks PJLink to a projector on the local network (probe, status, on, standby, send) and shows every line exchanged; the password from --password-stdin, SERAPHIM_PJLINK_PASSWORD or a hidden prompt, never printed

### Fixed
- The widget opens small, instead of nearly as wide as the full window

## v0.5.2 · 2026-12-22

### New
- Phones, tablets and TVs under Devices play a video on their screen, in step with the PC: silent until its sound button is tapped, small and silent in a Control device's Live picture, on virtual screens too; a device that can't play the file shows its picture and says so
- Where nothing covers an audience display's desktop, devices show it live, without sound
- Devices use only displays marked for the audience, and virtual screens; the others are listed but can't be chosen, on a Control device too. With no display marked, mark one first
- A Control device has the Show panel's colors, and with a keyboard its keys for Preview and Live: Ctrl+Enter, Ctrl+Shift+Enter and Shift+Space
- Settings → Show → Timer Warning: how many minutes before the end a countdown turns orange and Heads Up rings; Automatic, as before, goes by its length
- The PC and its displays don't go to sleep while a screen shows something (Settings → Show → Keep Awake While Live)
- `seraphim-cli focus 2 timer` moves the Show panel's focus, `next` and `back` step through its sections; `live focused` and `clear focused` act on the section that has it; `state` tells it (`show_panel`)
- `seraphim-cli watch show` prints a line each time the show changes, for scripts and Stream Deck buttons; `state` gives each timer's `ends_at` and `paused_at`

### Fixed
- With something waiting in Preview, Esc, the arrow keys and Stop on a screen, and Fade Out at 0:00, no longer change or throw away what waits; Esc takes the timer's message off too
- `seraphim-cli clear all` no longer takes Live sections off the screens when only what waits in Preview should go
- An Update and Restart that couldn't start its download no longer restarts Seraphim after a later Download
- A device that can't join because too many are in says so, instead of refusing the PIN

## v0.5.0 · 2026-12-22

### New
- Devices, in the Show panel's title bar: phones, tablets and TVs on the same network show a screen, or run its timer, media, masks, patterns, blackout and sounds, in a browser, let in by a QR code or PIN; virtual screens (V1, V2…) are screens for them only, with a timer of their own or a copy of a display, in `seraphim-cli` too (`timer V1 15`), which also sets masks and how media plays (`mask 1 4:3`, `media 1 pause`, `media 1 seek 1:30`); a video's Mute fades; a Stop button above the soundboard's volume
- Groups are now setups (Manage Setups, Load Setup, Save Setup As) and monitors displays; `seraphim-cli displays` replaces `monitors` (JSON version 2 says `displays`, `display` and `display_input`). Nicknames and sizes set before are not read any more: set them again
- Right-click two grid dots on the canvas to measure between them: in Physical in centimetres or inches (Settings → Canvas → Measure In), in Pixels in pixels; a diagonal reads in inches and draws its rectangle; click a length to type an exact one, or the line to remove it
- Plan a display before it's here: a diagonal ruler line's display button, or Manage Setups → Add Planned Display; a new display takes its place by name, resolution or size (Match Displays asks when more than one fits), or pick one in the Inspector's Match With
- Set a disconnected or planned display's resolution, refresh rate, orientation, scale, duplicate, HDR, physical size and main display in the Inspector: applied once it connects
- Disconnected displays: a plain number square, the audience mark and Role rows; they drag by their header, show in the widget with their Show square and eye, and Remove from Setup sits beside DISCONNECTED; the remove-not-connected button takes them all out. One that just disconnected keeps its place for 3 seconds (Settings → General), and Settings → Debug lists disconnects
- The panic button is the canvas's bottom-left corner, Pixels / Physical its top-left (px, cm or in); thinner tile borders; a click on a display's mark marks it for the audience, a double-click or hold makes it the main display; mute and unmute with Ctrl+Shift+Alt+0; Ctrl+Shift held turns the widget button into an × (Quit)
- Settings opens in a window of its own; the widget's Show button is first and keeps its place; the Show panel floats where it was docked or last put, with Clear Everything (Alt+Enter) and square, outlined Preview, Live and FTB buttons
- Windows kept on top get a thin outline in the On Top colour (Settings → Appearance); the window menu lists Maximize or Restore and F11; Borderless is taken out for now; a new app icon with no background; the previews' larger pointer and Find My Mouse's arrow take your pointer's colours, edged in the Live colour where the audience sees it and in the Preview colour where an output window hides it
- Each screen has its own media: picture or video, fit, size and turn, pause, loop and volume; the Sync Settings button beside Live sets every screen together; the camera's own effects (Windows Studio Effects) can be turned on; `seraphim-cli state` gives each screen's as `media_info`
- A ChArUco board replaces the Checkerboard, for camera calibration and projection mapping: each extended screen shows its own markers; `seraphim-cli pattern <display> charuco` (`checkerboard` still works)

### Fixed
- Ctrl+Shift+0 stops every sound again, playlists included; saving over the current setup keeps its disconnected displays
- Find My Mouse works over Seraphim's own window and its arrow stays above blackouts and patterns; previews no longer draw the small pointer over it
- The widget shows no border or shadow until it is hovered; Settings scrolls again, and Esc deselects the display even when a button in the Inspector or Show panel has focus
- Maximizing and restoring the window no longer leaves it Always On Top; the Show panel keeps its width when Windows snaps it to a side

## v0.4.16 · 2026-12-15

### New
- Profiles are now called groups (Manage Groups, Load Group, Save Group As), so they aren't confused with Windows' monitor profiles; `seraphim-cli` keeps its `profiles` and `profile load` words
- The soundboard moved to the left with the panic button at its top, and the Show panel docks beside it; the Show button is the canvas's top-left corner, across from the Inspector's
- Identify sits under the soundboard as an icon; History is beside Undo; the logo is centred over the soundboard
- Monitors that answer DDC/CI can be put in standby, woken, or switched to another input from the Inspector, asking first
- Disconnected monitors can be selected: the Inspector shows what's known of them and lets you nickname them; the table lists them too, and their eye and Show square set up their screen for when they're back
- With previews off, a disconnected monitor's name sits inside its outline, as other tiles'
- Patterns run Grid, Checkerboard, Color Bars, Sync, Black, White, Gray 50%, Noise
- The widget keeps the monitors' shape when resized and shows its frame only while hovered; Find My Mouse hides the real pointer under its arrow
- Discard keeps its label more often, and Queue keeps room for its count

### Fixed
- With Widget Transparent Until Hovered on, the widget no longer shows a white rectangle behind its tiles

## v0.4.15 · 2026-12-15

### New
- Find My Mouse shows a big inverted arrow instead of a ring, and a shake needs a bigger move (2400 px by default)
- Disconnected monitors can be moved on the canvas and go there when plugged back in; moved monitors leave a dotted MOVED outline; the Inspector and Show panel follow a monitor when numbers change
- Hide from Screen Captures is on by default; Show panel pictures mark Seraphim's own windows
- Show panel: Fade to Black fades its button to the Live colour; media picked while Next is set up waits there
- Restart, Check for Updates and Update and Restart in the action search
- `seraphim-cli`: quit, identify, window, setting, brightness, contrast, restart, update check / update --wait, version and completions powershell; it shows its help when run alone and waits for Enter when double-clicked
- The logo is bigger and only its centre eye turns red while something is Live; no resize grip is drawn
- Shorter settings tips; waiting music keeps to classic tempos; beta builds show CPU and memory use

### Fixed
- `seraphim-cli` talks only to a Seraphim run by the same user, and pictures can't reach network shares
- A profile's monitor that isn't connected is a warning in the status bar

## v0.4.14 · 2026-12-15

### New
- Show panel: Preview is now called Next; each section's Next | Live switch has room round its labels and a line between its halves; Live under the pictures colours only its label
- Show panel: the screen menu's ▾ sits beside the monitor's name, and the lines between sections run edge to edge
- Timer: Start with nothing set runs a 15-minute countdown (Page Up and the Start shortcut too)
- Patterns: Sync and Noise show a speaker beside their names; Noise's pictures in the app move, at the screen's scale

### Fixed
- `seraphim-cli timer pause`, `reset` and `lap` leave screens without a timer alone

## v0.4.13 · 2026-12-15

### New
- Patterns: Noise moves like a television's static, with a quiet hiss that stops under a blackout

## v0.4.12 · 2026-12-15

### New
- Show panel: each section's Clear is an icon, with the Preview | Live switch to its right; section titles as big as the wordmark; the number as big as the panic button, laid out as in the Inspector; Ctrl+Enter puts the section under the mouse Live, Ctrl+Shift+Enter in Preview, and only that section's switch is outlined
- Media: four places to pick, fill (Choose… names the place's file and size) and drag into order, under the camera; a mirror button after R; links show their real host and the end that names the video; seraphim-cli media and Alt+1 … Alt+4 take place 1-4
- Patterns: Noise added and a new order; the None tile is gone (Clear takes a pattern away)
- Timer: Set, Clear, Send and Hide have icons, and the black / white button sits after Set
- The current profile's monitors that aren't connected show on the canvas as dashed Disconnected placeholders, which their screen-off button takes out of the profile; Manage Profiles marks and dashes them too
- Identify draws the canvas's star and ring; specs say Integrated for a laptop's screen (no input named) and Graphics Card under Through
- Bottom bar shows Discard's label when there's room; the action search shows icons; Native Mode reads * Native Mode; the floating Show panel follows Hide from Screen Captures, its place shown on Live

### Fixed
- Holding the mark of the only (primary) monitor marks it for the audience, and dragging a lone monitor that snaps back leaves no Undo step
- The pointer no longer moves slowly or choppily while Seraphim runs, in the tray too: Find My Mouse's and Mouse Between Screens' hooks answer first
- Tabular view: the sideways scroll bar no longer grows as the mouse moves
- The window resizes from all four corners, and can no longer be shrunk (as when undocking a laptop) past the room the canvas needs

## v0.4.11 · 2026-12-15

### New
- Show panel: Blackout (the panic button), FTB and Clear All over the pictures; Clear All empties every section of the screen and keeps it black if it was; a Clear the Screen shortcut can be set in Settings → Shortcuts
- Show panel: the Preview toggle is a split-screen button left of Preview; each section's Reset is now Clear; lines between sections; the Preview and Live pictures are clickable
- The panic button is a warning hexagon, top left of the canvas, the Inspector's button top right
- Ctrl+B opens and closes the Show panel (a tile's blackout moves to Ctrl+Shift+B); Ctrl+Shift+P also searches actions, which lists the last 3 run first (× forgets one; Settings → History turns it off)
- Timer: Enter in its field sets and starts it, Enter in Message sends it; on its screen, its keys work and the arrows add or take time; it fades out when hidden or cleared
- Media: rotation shows as you drag; the black / white ground applies to every media tile; FTB (Black) switches at once on a double-click
- Generative Chiptune (no longer Jazz): type a piece's seed in its popup; common tempos only; Settings → History sets how many pieces it keeps
- A cue's popup is one row: its name, Play and Stop
- Settings → About: Application Folder and Configuration Folder rows, Revert as wide as Update, a taller changelog; the update dot in the accent colour

### Fixed
- Turning a mask's bars black or white no longer flashes a window
- The timer's black / white ground works over media

## v0.4.10 · 2026-12-15

### New
- Settings → About: with an update, Check for Updates becomes Update, the release's page beside it, and the changelog opens with the new version's notes on top; it scrolls in a shorter box
- The waiting music is now Generative Chiptune Jazz; its popup lists the pieces (six at a time, scrolling), a click on one plays it, on the playing one pauses, and Back stops at the oldest
- Sounds fade in and out; the ding, the bells, the announcement and short sounds start at once
- Every soundboard sound has a popup: the cues their name, Play and Stop; each popup shows its keys, and a piece's tempo reads BPM
- The Inspector's button is top left of the canvas, the panic eye top right (Shift: the screens only, the sound left as it is); Show at the top of the soundboard, in both views
- Settings: General is now Application, App Windows Interactive
- Show panel: open at start (with new settings, the Inspector starts closed); the monitor's number as big as elsewhere and its model and size under its name; PREVIEW and LIVE in capitals; a camera picked with Media in Preview shows there at once

### Fixed
- Sounds play whole: Seraphim wakes a quiet sound output (a monitor's speakers, many USB and Bluetooth ones) before a sound, keeps it awake while a countdown's bells or the waiting music are due, and lets a sound's end play out
- Sounds Windows wouldn't open by their name (0xC00D36C4) are opened by their contents
- `seraphim-cli` reaches Seraphim again after an update restarts it
- A selected monitor's Show square takes the click again, and its border sits over its neighbours'
- With the Inspector closed nothing stays selected
- A section in Preview can be taken off the screen: Reset with nothing waiting clears what the screen still shows

## v0.4.9 · 2026-12-14

### New
- Waiting music in four styles, one picked by each piece: the pop it was, a jazzy lounge, electro swing and late-night noir jazz, with a muted trumpet, Rhodes, upright bass, horns, ride and brushes
- The soundboard's popup: hover or right-click the waiting music or one of your own sounds for the tracks before and after with their lengths, Back, Play/Pause, Stop and Next, Loop on one track or the whole list, and Replace
- The waiting music's next piece is picked ahead, so its popup shows what comes next; Back plays the piece before
- Round soundboard buttons

### Fixed
- The widget's frame rate menu no longer closes while the pointer moves into it

## v0.4.8 · 2026-12-14

### New
- Update from inside Seraphim: Update downloads the new version, checks it against GitHub's hash and its signed build record, then asks to install and restart; your settings, show and own files stay, and Settings → About can go back to the version before
- Settings → Show → Video Player: Auto, mpv or Windows' own player, saying whether and where mpv was found, with Get mpv when it wasn't
- File dialogs for sounds and media no longer block Seraphim: the main window and the Show panel keep working while one is open
- Hold a Show square to clear what waits in Preview; a playlist button stops on a click and goes on with a double-click
- The Show panel: Media fits with Freeze for a camera, black or white grounds for Media and the Timer (round a playing video too), and the floating panel takes a monitor's full height when let go against its side
- The widget: Show squares, an audience border and a see-through mode; Adaptive frame rate is its default
- Tooltips end with their shortcut; Manage Profiles saves beside Duplicate and shows each display's arrangement
- With one camera, its button turns it on or off

### Fixed
- The bottom bar's buttons and status fit again with the Inspector open
- Toggles in Settings no longer slide from another setting's state
- A pinned Show panel keeps its picture's frame rate while Seraphim is in the background

## v0.4.7 · 2026-12-12

### New
- The Show panel opens from the widget (Show, beside Pin) and floats beside it; from the full window it opens docked
- In the Show panel, switching a section to Preview no longer takes it off the screen: set up the next one there, and Live puts it on
- A timer's message, its stopwatch laps and PAUSED take the timer's color (white, orange, red, yellow); a message on its own is white

### Fixed
- Resizing the floating Show panel no longer shrinks it to a strip that can't be clicked
- Blackouts stay over patterns; Play after Stop brings the picture back from black
- A window you maximize or send F11 to on Seraphim's screen no longer covers Seraphim
- The widget's right-click menus open whole, with Move Pointer Here on the desktop; a monitor's square opens the Show panel for that monitor
- Menus and the Show panel's tooltips fit their text; a video waiting in Preview plays in the Show panel

## v0.4.5 · 2026-12-11

### New
- The Show panel: each screen's timer, media, masks and patterns, set up in Preview and sent Live, with Black beside them; the panic eye mutes the sound too
- Timers: countdowns typed as `15`, `7m30` or `18:30` over a screen's tile or Show panel (the numpad's + − * / adjust them), a clock, a stopwatch with laps, Heads Up and Time's Up bells, overtime, and a message on its own
- Media: pictures and videos at any size, offset and angle, video volume up to 200 %, web links through mpv, and cameras with mpv or Windows' own player; the Show panel's Media picture plays along with the screen
- Patterns are SVG files you can add your own to (07–99): a framing Grid, SMPTE Color Bars, a Checkerboard naming each square, and Sync, a clock face for checking sound against picture
- The soundboard: sounds and M3U playlists as numbered files beside the app, Loop, fades, and waiting music on button 0 that Seraphim makes as it plays
- Joined monitors: Gap for screens with frames, and Overlap Desktop for projectors that blend their edges
- Shortcuts: up to 3 keys for each action, in-app ones too, kept in `seraphim.keys.toml` to copy to another PC (every file Seraphim keeps is TOML now: `seraphim.conf.toml`, `seraphim.show.toml`, the profiles); the global ones are now Ctrl+Alt+Shift+W, I, B and K (browsers and Excel use the old ones), and Find My Mouse is double Ctrl; Ctrl+K finds any action by name; Ctrl+Alt+1 … 9 select a monitor
- Settings in clearer groups (General, Appearance, App Windows, Mouse) with Reset on each, and an update channel for test versions beside Check for Updates; Preview, Live and accent colors of your own; right-click a preview for Move Pointer Here; Tabular sorts by column; a warning in the Inspector when Duplicate may not work or the color signal is YCbCr, and beside a global shortcut another app has
- `seraphim-cli` does what the app does (sounds, the music, media, cameras with `media 1 camera [<name>]` (no name: the only one) and `cameras`, `reset` for a known start (Queue, Preview, blackouts), `state`'s `queued`, Live and Preview, `preview on|off`, panic) and starts Seraphim in the tray when it isn't running
- For scripts: `seraphim-cli queue` (was `stage`) and `sound stop all` (was `sound stop`); stopping every sound is Ctrl+Shift+0 (Ctrl+0 is the music)

### Fixed
- Blackouts, masks and patterns stay over the taskbar and over windows that come to the front; a pattern going off no longer flashes over Seraphim
- Copy did nothing anywhere (Settings → Debug, the Inspector, Ctrl+C in fields)
- A countdown stopped while a file dialog was open; an & in a screen's message vanished
- Applying emptied Undo and Redo, and reverting threw the change away instead of leaving it in the Queue
- A file dragged from Explorer went to the wrong tile or soundboard button

## v0.2.1 · unreleased

### New
- Join two monitors into one screen, with an Overlap and a Blend Check pattern for projectors that blend their edges; joins are saved in profiles
- The window menu knows 16 apps' full-screen and presenting keys
- Search in Settings
- Identify stays on until clicked again; a duplicate set to extend shows where it will go
- A custom mask shape (1.85:1, 21:9 …), Stop for videos, and a None pattern
- Ctrl+W switches to the widget and back; Ctrl+Shift+W quits
- Test builds with Apply switched on, published as `…-apply` pre-releases
- `seraphim-cli screenshot --replace`

### Fixed
- Seraphim could crash while Windows changed the displays (after Apply, a duplicate set to extend, a monitor plugged in or out)
- A tiny custom mask shape could crash Seraphim
- Red or garbage blocks inside icons on Intel Iris Xe graphics
- A blackout didn't stay over a clock, media or pattern started after it
- The message under the clock flashed off every second

## v0.2.0 · 2026-11-24

### New
- Show things on any screen: a clock or countdown with a message, masks, pictures (HEIC, AVIF, animated GIF and more) and videos (with mpv, or Windows' own player), crossfading over the Fade Time
- Audience screens, the panic eye and fades to black; what each screen shows comes back after a restart
- A soundboard down the window's right side: a bell, a chime and your own sounds, on Ctrl+1 … Ctrl+9
- Global shortcuts to black out the audience screens or the screen under the pointer
- Undo and Redo for staged changes
- Right-click a window on a preview to bring it to the front, maximize it, make it borderless or send it full-screen keys
- Find My Mouse by shaking the mouse or tapping Ctrl twice; previews at 30 fps that slow down when nothing changes
- `seraphim-cli` controls the running Seraphim (blackout, pattern, timer, profiles) for a Stream Deck or a script, and saves screenshots of what a screen shows
- Hide from Screen Captures, off by default: screenshots and recorders now see Seraphim

### Fixed
- The full window stayed on top of every other app; Pin is for the widget only
- Rotating a monitor and back put it somewhere else

## v0.1.0

### New
- Every connected monitor, read from Windows (layout, mode, scale, HDR, port, graphics card, EDID), on a canvas drawn to scale or in a table, with live previews
- Arrange monitors and change resolution, refresh rate, orientation, scale, HDR and duplicates, staged to look at before applying (applying is off for now)
- Profiles: save setups and load them; monitors found by serial on any port, and a profile's layout put back when its monitor is plugged in again
- Monitor nicknames, physical sizes, brightness, contrast and input over DDC/CI (read only), and specs to copy
- Blackouts, test patterns and Identify on any monitor
- Interactive mode: move, focus, maximize and send windows to another monitor from the previews
- The widget, a small window of live previews; a tray icon
- Audio: volume, mute and the sound output, following changes made in Windows
- Find My Mouse, mouse between screens, and history with Undo
- Demo mode (`seraphim.exe --demo`) to try everything without the hardware
- `seraphim-cli` lists monitors, profiles and EDIDs as JSON for scripts
- Crash reports, an update check, and settings that are never overwritten when Seraphim can't read them

### Fixed
- A monitor whose Windows name isn't in English could crash Seraphim
- Moving another app's window from a preview froze Seraphim when that app wasn't responding
