# ꙮ SERAPHIM

**Seraphim** is a show-control app for Windows 11 that embraces the desktop. Easy to use,
yet capable.

It shows every screen connected to the computer, live. Black screens out, put up clocks,
countdowns, masks, pictures, videos and test patterns, move other apps' windows between
screens, play cues from a soundboard, and arrange screens and save setups. It's made for
talks, events, classrooms and anywhere a computer drives a projector or a second screen.

[Download](https://github.com/Arty2/seraphim/releases) ·
[Project page](https://heracl.es/seraphim) ·
[What's new](CHANGELOG.md)

<p align="center"><a href="./docs/screenshots/15-show-preview.png"><img src="./docs/screenshots/15-show-preview.png" width="820" alt="The Layout view: the Show panel on the left, in Preview, with its timer controls and a picture; in the middle, two projectors joined into one screen over the operator's and the speaker's displays, with a virtual screen and a remote control; the selected display's settings in the Inspector on the right"></a></p>

| Table | Setups | Widget |
| --- | --- | --- |
| <a href="./docs/screenshots/06-tabular.png"><img src="./docs/screenshots/06-tabular.png" width="300" alt="The Table view, beside the Show panel: one row per display with its resolution, refresh rate, scale, orientation, HDR and brightness"></a> | <a href="./docs/screenshots/09-profiles.png"><img src="./docs/screenshots/09-profiles.png" width="300" alt="Manage Setups: saved setups, and the displays each one stores with their settings"></a> | <a href="./docs/screenshots/23-widget.png"><img src="./docs/screenshots/23-widget.png" width="300" alt="The widget: live previews of every display and nothing else, always on top; display 2 is blacked out"></a> |

The pictures are of v0.6.1 in demo mode. Click one to see it full size.

## Get started

Download the zip, unpack it into an empty folder, and run `seraphim.exe`. There is no
installer. To look around without real screens, run `seraphim.exe --demo` (or
double-click `seraphim.exe--demo.bat`). Seraphim needs Windows 11 24H2 or later.

## What it does

### See every screen

The Layout view draws your displays as they sit on the desk, to
scale in pixels or in real size, each with a live preview of what it shows. The Table
view lists them one row each. The Inspector shows what a display reports about itself:
model, size, port, graphics card, resolutions, HDR and color, brightness and contrast.
<kbd>Identify</kbd> puts each display's number on its screen. A letter in a square
with a cut corner is a virtual screen.

### Run the show

Each screen has a Show panel with four sections:

- **Timer:** a countdown (`15` for minutes, `7m30`, or `18:30` to count down to a time),
  a clock or a stopwatch, with Heads Up and Time's Up bells, overtime, and a message.
  Type the numbers over a screen's tile or its Show panel and press <kbd>Enter</kbd>; the keypad's
  <kbd>+</kbd> <kbd>−</kbd> <kbd>*</kbd> <kbd>/</kbd> add or take away minutes.
- **Media:** a picture, a video or a camera, fitted, sized, moved and turned as you like.
  The Show panel's picture plays along with the screen. Web links play with
  [mpv](https://mpv.io) when it's installed; cameras play with mpv or with Windows.
- **Masks:** bars that crop a screen to 16:9, 4:3, 2.39:1 or a shape of your own.
- **Patterns:** a framing grid, color bars, a ChArUco board for cameras and projection mapping, solid colors, moving noise with a hiss, and Sync, a
  clock face for checking that sound and picture arrive together. Add your own as SVG
  files.

With <kbd>Preview</kbd> on, you set things up in **Next**, which the audience doesn't see, and
<kbd>Send Next to Live</kbd> shows them. With it off, every change shows at once. Mark the screens the audience sees: the panic button blacks
them all out in one click (and mutes the sound), and brings them back with another.
Between acts, <kbd>Clear Everything</kbd> in the Show panel takes everything off one screen at once. The PC
and its displays stay awake while a screen shows something.

### Use phones, tablets and TVs

Any phone, tablet, laptop or smart TV with a web browser can be a screen, a camera or a remote control.
Nothing is installed on it. It must be on the same network as the PC, and nothing goes
through the internet.

1. Click **Remote Devices** in the toolbar and switch it on.
2. On the device, scan the QR code, or type the address, a nickname if you like, and the PIN.
3. Choose what the device does: **Mirror**, **Share** or **Control**. Its page follows at once.

| Control, on a phone | Control, on a tablet | Mirror |
| --- | --- | --- |
| <a href="./docs/screenshots/remote-phone.png"><img src="./docs/screenshots/remote-phone.png" width="150" alt="A phone as a remote control: the soundboard, the screens, the pictures of Next and Live, and the timer's buttons; tabs for Timer, Media, Masks, Patterns and Debug at the bottom"></a> | <a href="./docs/screenshots/remote-tablet.png"><img src="./docs/screenshots/remote-tablet.png" width="360" alt="A tablet as a remote control: the pictures of Next and Live over a map of the displays, and beside them the timer and the video with its seek bar"></a> | <a href="./docs/screenshots/remote-mirror.png"><img src="./docs/screenshots/remote-mirror.png" width="360" alt="A device that mirrors a screen: a countdown and the message Welcome over a video, filling the whole screen"></a> |

**Mirror** fills the device with one of your screens: its timer, its picture or video, or its
desktop live. **Control** runs the timer, message, media, masks, patterns, blackout and
soundboard from the device, with Next and Live as on the PC. Devices can only show and run
displays marked for the audience, and virtual screens.

**Share** sends the device's camera, or a computer's screen, to Seraphim: a speaker's slides
without a cable, or a phone as a camera. Pick the device in the Show panel's Media, where the
cameras are; nothing shows before that. A tab shared from Chrome or Edge brings its sound. It
needs [mpv](https://mpv.io) on the PC. While a computer
shares its screen, **Camera** puts its camera in a corner of it; which one, side
by side, or the camera large, you choose under Remote Devices. Phones and tablets can share their camera only.

A **virtual screen** has no display behind it. It can be a timer that only the speaker sees,
or a copy of a display for another room.

A device you disconnect stays out until you let it in again. **Debug**, on the device, tells
how the connection and the video are doing, as text to copy or as a QR code.

Browsers show a security warning the first time, because Seraphim uses its own certificate.
Remote Devices shows the certificate's fingerprint, to compare with the one in the browser.

A Stream Deck can run the show too, through
[Bitfocus Companion](https://bitfocus.io/companion): its
[Seraphim module](https://github.com/Arty2/companion-module-seraphim) joins with the PIN as a
device does. It's early and not yet tried with Seraphim on Windows. To write a program of your
own, see [the Devices protocol](./docs/devices-protocol.md).

### Play sound cues

The soundboard plays your sounds and playlists from <kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>Ctrl</kbd>+<kbd>9</kbd>,
fading in and out. Button <kbd>0</kbd> plays waiting music that Seraphim makes as it goes, never
quite the same twice: bright pop, jazzy lounge, electro swing or late-night noir jazz.
Hold it, or <kbd>Shift</kbd>+click, for the next piece; Seraphim picks it ahead, so you can
see what comes next. Hover a button, or right-click it, for its popup: the tracks before and
after with their lengths, Back, Play/Pause, Stop and Next, and Loop on one track or the whole
list.

### Handle other apps' windows

In Interactive mode, the previews work like the screens
themselves: click to focus a window, drag it, even onto another screen, double-click to
maximize. Right-click a window to bring it forward, keep it on top or send it the keys
that put it full screen. Right-click a preview to move the pointer straight to that spot.

### Arrange screens and save setups

Drag displays into place and change resolution,
refresh rate, orientation, scale, HDR and duplicates. Changes are queued to look at first,
with <kbd>Undo</kbd> and <kbd>Redo</kbd>, then applied with <kbd>Apply</kbd>. Each applied change is undone after a short
countdown unless you choose to keep it. Setups save every display's settings, and find each one by its serial
number whichever port it's on. Two displays or projectors can be joined into one screen,
with an overlap for projectors that blend their edges. Displays that answer DDC/CI
can be switched to another input from the Inspector, or put in standby and woken with the
button at its top.

### Switch projectors on and off

Seraphim switches projectors on and to standby over the network, with PJLink, a standard
most makers support (Epson, Panasonic, Sony, NEC, Sharp and others).

1. In the projector's own menu, switch PJLink on and set its password, and keep the network
   on in standby (Epson: Standby Mode, Communication On). A fixed address helps.
2. Select its display in Seraphim, and in the Inspector's PJLink tab enter the projector's
   address and PJLink password.

The tab then says its model, serial number and light-source hours, and <kbd>Standby</kbd> is at the top
of the Inspector. A projector that's off keeps its place on the canvas, with <kbd>Power On</kbd> in it. With
**On with Setup**, loading a setup switches it on. It takes about a minute to warm up.

A blackout also closes its shutter (A/V mute, its picture and sound) once the screen has faded
to black, and opens it again as the blackout goes.

The password is kept in Windows Credential Manager on that PC, never in a setup or a file.
Seraphim only connects to addresses on the local network.

### Stay out of the way

The widget is a small window of live previews that stays on top.
Seraphim can sit in the tray and start with Windows. <kbd>Ctrl</kbd>+<kbd>K</kbd> finds any action by name, and
<kbd>Find My Mouse</kbd> shows where the pointer is when you've lost it. Every shortcut can be
changed, and each action can have up to three. They are saved in their own file,
`seraphim.keys.toml`, so you can copy them to another computer.

### Script it

`seraphim-cli.exe` lists displays, setups and EDIDs as JSON, and drives
a running Seraphim (blackouts, timers, media, patterns, sounds, setups, the Show panel's
focus) from a script or a Stream Deck. `seraphim-cli help` lists the commands.

## Limitations

- **Changing display settings is new and has not been tested on many displays.** <kbd>Apply</kbd>
  sets the arrangement, scale, setups, brightness and contrast. See
  [what works](docs/status.md).
- Windows only, 11 24H2 or later, x64.
- Videos play best with mpv installed; without it, Windows' own player plays fewer
  formats, can't turn a video or boost its volume, and shows a camera only at its own
  size.
- Windows may say the program is unknown, as it isn't signed yet: choose <kbd>More info</kbd>, then
  <kbd>Run anyway</kbd>.
- Phones, tablets and TVs play video files their browser can play, and show a still picture
  of the others. Cameras and web videos are only named there. A display's desktop reaches
  them at up to 1280 × 720, without sound.

## Development

Seraphim is written in Rust. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build it,
report a bug or send a change, [TESTING.md](TESTING.md) how to test it on real screens,
and [AGENTS.md](AGENTS.md) holds the project's rules, for people and coding agents alike.

## Credit and license

Copyright © 2026 Heracles Papatheodorou. Seraphim is free software: you can redistribute
it and/or modify it under the terms of the [GNU General Public License, version 3](LICENSE).
It comes with no warranty. Bundled icons: IBM Carbon (Apache-2.0).

*Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.*
