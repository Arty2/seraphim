<p align="center"><img src="assets/icon/seraphim-app.svg" width="96" height="96" alt="ꙮ, the Seraphim logo"></p>

# ꙮ SERAPHIM

**Seraphim** is a show-control app for Windows 11 that embraces the desktop.
It shows every screen connected to the computer, live, with what each one reports about
itself, and puts what's on them in your hands: arrange screens and save setups, black
screens out, put up clocks, countdowns, masks, pictures, videos and test patterns, move and
shape other apps' windows, and play cues from a soundboard. Videos play with
[mpv](https://mpv.io) when it's installed, else with the player built into Windows.

Seraphim is being tested. For now it doesn't change display settings (arranging, scale
and profiles only stage changes) and doesn't change monitor brightness over DDC/CI (both come with builds that have Apply). See
[what works](docs/status.md).

<p align="center"><img src="docs/screenshots/graphical.png" width="820" alt="The Graphical view: five monitors arranged as they are on the desk; the Show panel docked beside them in Preview, with a test pattern and a timer held back from the audience screen; the selected monitor's settings in the Inspector on the right"></p>

| Tabular view | Profiles | Widget |
| --- | --- | --- |
| <img src="docs/screenshots/tabular.png" width="300" alt="The Tabular view: one row per monitor with its resolution, refresh rate, scale, orientation, HDR and brightness"> | <img src="docs/screenshots/profiles.png" width="300" alt="Manage Profiles: saved setups, what each one stores, and its displays"> | <img src="docs/screenshots/widget.png" width="200" alt="The widget: small live previews of every monitor, always on top"> |

The pictures are from demo mode (`seraphim.exe --demo`). A cut corner on a monitor's
number means it's connected through a dock or an adapter.

## How to use

Download the zip, unpack it, and run `seraphim.exe`. There is no installer.
To look around without real screens, run `seraphim.exe --demo`.

Seraphim needs Windows 11 24H2 or later. It only uses the network to check for new
versions, and this can be turned off.

**Remote control (planned, not built yet).** Phones and tablets on the same network
will be able to run the Show panel from a web browser, by scanning a QR code or typing
an address and a PIN. The connection is encrypted with a certificate that Seraphim
creates itself rather than one issued by a certificate authority, so a browser shows a
security warning the first time it connects. The warning is expected; continue to the
page to connect. See [the proposal](docs/proposals/remote-control.md).

## Build it yourself

You need this to run the hardware tests ([TESTING.md](TESTING.md), section 2) or to
rebuild after a change. You need a Windows 11 24H2 PC, about 10 GB free and about 30
minutes, mostly downloads. Use PowerShell; only the Build Tools installer asks for
administrator rights.

1. Install Git, the Visual Studio 2022 Build Tools (C++ workload: the MSVC linker, the
   Windows 11 SDK and `rc.exe`) and Rust:

   ```powershell
   winget install --id Git.Git -e
   winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   winget install --id Rustlang.Rustup -e
   ```

   If you already have Visual Studio 2022, add its **Desktop development with C++**
   workload instead of the Build Tools.

2. Close PowerShell and open a new one, then set up Rust:

   ```powershell
   rustup default stable-x86_64-pc-windows-msvc
   rustup component add clippy rustfmt
   ```

   On an ARM64 PC use `stable-aarch64-pc-windows-msvc`, and also tick
   **MSVC ARM64 build tools** in the Visual Studio Installer.

3. Get the code and build it (the first build takes 3–10 minutes):

   ```powershell
   git clone https://github.com/Arty2/seraphim
   cd seraphim
   cargo build -p seraphim-app
   ```

4. Run the tests. The second command runs the hardware tests: it lists your displays,
   captures a frame from each and reads the audio state.

   ```powershell
   cargo test --workspace
   cargo test -p seraphim-win -- --ignored --nocapture
   ```

5. Run it with `cargo run -p seraphim-app` (add `-- --demo` for the demo).

To test a pull request, run `git checkout <branch>` after cloning. If a step fails, see
[TESTING.md](TESTING.md), section 1.6.

## More

- [How to test it](TESTING.md)
- [Plan](PLAN.md)
- For contributors and coding agents: [AGENTS.md](AGENTS.md),
  [architecture](docs/architecture.md)
- [Project page](https://heracl.es/seraphim)

Copyright © 2026 Heracles Papatheodorou. Seraphim is free software: you can redistribute
it and/or modify it under the terms of the [GNU General Public License, version 3](LICENSE).
It comes with no warranty. Bundled icons: IBM Carbon (Apache-2.0).

*Dialectic Acheiropoieton of Heracles Papatheodorou and Claude.*
