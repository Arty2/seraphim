<p align="center"><img src="./assets/icon/seraphim-app.svg" width="96" height="96" alt="ꙮ, the Seraphim logo"></p>

# ꙮ SERAPHIM

**Seraphim** is a show-control app for Windows 11 that works with the desktop you already
have. It shows every screen connected to the computer, live, and puts what's on them in
your hands: black screens out, put up clocks, countdowns, masks, pictures, videos and test
patterns, move other apps' windows between screens, play cues from a soundboard, and
arrange screens and save setups. It's made for talks, events, classrooms and anywhere a
computer drives a projector or a second screen.

[Download](https://github.com/Arty2/seraphim/releases) ·
[Project page](https://heracl.es/seraphim) ·
[What's new](CHANGELOG.md)

<p align="center"><img src="./docs/screenshots/graphical.png" width="820" alt="The Graphical view: five monitors arranged as they are on the desk; the Show panel docked beside them in Preview, with a test pattern and a timer held back from the audience screen; the selected monitor's settings in the Inspector on the right"></p>

| Tabular view | Profiles | Widget |
| --- | --- | --- |
| <img src="./docs/screenshots/tabular.png" width="300" alt="The Tabular view: one row per monitor with its resolution, refresh rate, scale, orientation, HDR and brightness"> | <img src="./docs/screenshots/profiles.png" width="300" alt="Manage Profiles: saved setups, what each one stores, and its displays"> | <img src="./docs/screenshots/widget.png" width="200" alt="The widget: small live previews of every monitor, always on top"> |

The pictures are from demo mode.

## Get started

Download the zip, unpack it into an empty folder, and run `seraphim.exe`. There is no
installer. To look around without real screens, run `seraphim.exe --demo` (or
double-click `seraphim.exe--demo.bat`). Seraphim needs Windows 11 24H2 or later.

## What it does

**See every screen.** The Graphical view draws your monitors as they sit on the desk, to
scale in pixels or in real size, each with a live preview of what it shows. The Tabular
view lists them one row each. The Inspector shows what a monitor reports about itself:
model, size, port, graphics card, resolutions, HDR and color, brightness and contrast.
Identify puts each monitor's number on its screen. A cut corner on a number means the
monitor is connected through a dock or an adapter.

**Run the show.** Each screen has a Show panel with four sections:

- **Timer:** a countdown (`15` for minutes, `7m30`, or `18:30` to count down to a time),
  a clock or a stopwatch, with Heads Up and Time's Up bells, overtime, and a message.
  Type the numbers over a screen's tile or its Show panel and press Enter; the keypad's
  + − * / add or take away minutes.
- **Media:** a picture, a video or a camera, fitted, sized, moved and turned as you like.
  The Show panel's picture plays along with the screen. Web links play with
  [mpv](https://mpv.io) when it's installed; cameras play with mpv or with Windows.
- **Masks:** bars that crop a screen to 16:9, 4:3, 2.39:1 or a shape of your own.
- **Patterns:** a framing grid, color bars, a checkerboard, solid colors, and Sync, a
  clock face for checking that sound and picture arrive together. Add your own as SVG
  files.

Set things up in Preview and send them Live when you're ready, or turn Preview off and
every change shows at once. Mark the screens the audience sees: the panic eye blacks
them all out in one click (and mutes the sound), and brings them back with another.

**Play sound cues.** The soundboard plays your sounds and playlists from Ctrl+1 … Ctrl+9,
fading in and out. Button 0 plays waiting music that Seraphim makes as it goes, never
quite the same twice.

**Handle other apps' windows.** In Interactive mode, the previews work like the screens
themselves: click to focus a window, drag it, even onto another screen, double-click to
maximize. Right-click a window to bring it forward, make it borderless or send it the keys
that put it full screen. Right-click a preview to move the pointer straight to that spot.

**Arrange screens and save setups.** Drag monitors into place and change resolution,
refresh rate, orientation, scale, HDR and duplicates. Changes are queued to look at first,
with Undo and Redo, then applied with Apply. Each applied change is undone after a short
countdown unless you choose to keep it. Profiles save a whole setup, and find each monitor by its serial
number whichever port it's on. Two monitors or projectors can be joined into one screen,
with an overlap for projectors that blend their edges.

**Stay out of the way.** The widget is a small window of live previews that stays on top.
Seraphim can sit in the tray and start with Windows. Ctrl+K finds any action by name, and
Find My Mouse shows where the pointer is when you've lost it. Every shortcut can be
changed, and each action can have up to three. They are saved in their own file,
`seraphim.keys.toml`, so you can copy them to another computer.

**Script it.** `seraphim-cli.exe` lists monitors, profiles and EDIDs as JSON, and drives
a running Seraphim (blackouts, timers, media, patterns, sounds, profiles) from a script
or a Stream Deck. `seraphim-cli help` lists the commands.

## Limitations

- **Changing display settings is new and has not been tested on many monitors.** Apply
  sets the arrangement, scale, profiles, brightness and contrast. See
  [what works](docs/status.md).
- Windows only, 11 24H2 or later, x64.
- Videos play best with mpv installed; without it, Windows' own player plays fewer
  formats, can't turn a video or boost its volume, and shows a camera only at its own
  size.
- Windows may say the program is unknown, as it isn't signed yet: choose More info, then
  Run anyway.
- Planned and not built yet: running the Show panel from a phone or tablet on the same
  network ([proposal](docs/proposals/remote-control.md)).

## Development

Seraphim is written in Rust. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build it,
report a bug or send a change, [TESTING.md](TESTING.md) how to test it on real screens,
and [AGENTS.md](AGENTS.md) holds the project's rules, for people and coding agents alike.

## Credit and license

Copyright © 2026 Heracles Papatheodorou. Seraphim is free software: you can redistribute
it and/or modify it under the terms of the [GNU General Public License, version 3](LICENSE).
It comes with no warranty. Bundled icons: IBM Carbon (Apache-2.0).

*Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.*
