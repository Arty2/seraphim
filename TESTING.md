# Testing Seraphim (before M3)

Everything so far (M0–M2, audio, mirroring read-only, Settings) is built and checked by
the compiler and clippy for Windows, and the logic in `seraphim-core` is unit-tested, but
**none of it has run on Windows yet**. This is the first run. Nothing in this build changes
your display configuration; the only things it changes live are **audio volume, mute and
the default sound output**, and **Start with Windows** (a registry entry) if you switch it on.

## 0. Quickest: download a build from GitHub (no setup)

GitHub Actions can build Seraphim for you (`.github/workflows/ci.yml`), so you can test
without installing anything. Builds don't run on every push, only when asked for:

1. Start a build: <https://github.com/Arty2/oculi/actions/workflows/ci.yml> (signed in to
   GitHub) → **Run workflow** → branch `ccr-3af769a3-lrj76c` → **Run workflow**. (On a pull
   request, adding the `build` label does the same, and rebuilds on later pushes.) Wait
   about 15 minutes for both jobs to get a green tick, then open the run.
2. Under **Artifacts** at the bottom, download `seraphim-dev-<commit>-windows-x64`
   It's a zip: extract it anywhere. (CI builds x64 only; on an ARM64 PC, build locally.)
3. Run `seraphim.exe`. Windows SmartScreen will warn that the app is unrecognised (it isn't
   code-signed yet): **More info → Run anyway**.
4. Go to section 4's checklist. The release build has no console; the log is in
   `%LOCALAPPDATA%\Seraphim\logs`.

Artifacts are kept for 90 days. A version tag (`git tag v0.1.0 && git push --tags`) builds
and publishes the zips as a GitHub Release. Pull requests and pushes to `main` run only the
checks (format, clippy, tests, `cargo deny`), without building the exe.

The **hardware tests** (section 2) and quick rebuilds after changes still need the local
setup below; everything else can be tested from the CI build.

## 1. Set up the environment (once)

You need a Windows 11 PC, about 10 GB of free disk space and roughly 30 minutes, most
of it downloads. Run the commands in **PowerShell** (normal, not administrator, unless
noted).

### 1.1 Check Windows

Press Win+R, type `winver`, Enter. It must say **version 24H2** (OS build **26100** or
higher) or 25H2. Older builds aren't supported; Seraphim says so and exits.

### 1.2 Install the tools

`winget` comes with Windows 11. Install these three:

```powershell
# Git
winget install --id Git.Git -e

# Visual Studio 2022 Build Tools with the C++ workload: the MSVC linker, the
# Windows 11 SDK and rc.exe (embeds Seraphim's icon and manifest). ~6 GB; takes a while.
# The installer asks for administrator rights.
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# Rust (rustup)
winget install --id Rustlang.Rustup -e
```

If you already have Visual Studio 2022 (Community/Professional), add the
**Desktop development with C++** workload in the Visual Studio Installer instead of the
Build Tools.

**Close PowerShell and open a new one** so the new tools are on `PATH`.

### 1.3 Set up Rust

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustup component add clippy rustfmt
rustc --version      # 1.85 or newer
cargo --version
```

On an ARM64 PC (Snapdragon), use `stable-aarch64-pc-windows-msvc` instead, and in the
Visual Studio Installer also tick **MSVC ARM64 build tools** under Individual components.

Optional, to run the same dependency check as CI:

```powershell
cargo install cargo-deny --locked
```

### 1.4 Get the code

```powershell
cd $HOME
git clone https://github.com/Arty2/oculi
cd oculi
git checkout ccr-3af769a3-lrj76c
```

(Later, to pick up new changes: `git pull`.)

### 1.5 First build

```powershell
cargo build -p seraphim-app
```

The first build downloads and compiles all dependencies: about 3–10 minutes. Later
builds take seconds. It should end with `Finished`. The program is at
`target\debug\seraphim.exe`.

### 1.6 If something goes wrong

| Message | Fix |
|---|---|
| `link.exe` not found / `linker 'link.exe' not found` | The C++ workload is missing, or PowerShell was opened before it was installed. Re-run the Build Tools command, then open a new PowerShell. |
| `rc.exe` not found, or `embedding Windows resources` panics | The Windows 11 SDK is missing: in the Visual Studio Installer → Modify → Individual components, tick the newest **Windows 11 SDK**. |
| `cargo` / `rustup` not recognised | Open a new PowerShell; if still missing, sign out and back in. |
| Builds are very slow | Antivirus scanning `target\`: add the `oculi` folder to Windows Security → Virus & threat protection → Exclusions. |
| `error: failed to run custom build command` mentioning paths | Clone into a short path without special characters, such as `C:\src\oculi`. |
| Seraphim exits with "needs Windows 11 24H2" | Update Windows (Settings → Windows Update). |

## 2. Automated checks

```
cargo test --workspace
cargo test -p seraphim-win -- --ignored --nocapture
```

- The first runs every unit test (settings, EDID, layout, gamut, pixels, audio matching,
  icons, UI text).
- The second runs the **hardware tests**: it enumerates your displays (prints each one),
  captures one frame from every display, and reads the audio state. All three should pass.
  If one fails, copy its output.

Optional, same as CI: `cargo clippy --workspace --all-targets -- -D warnings` and
`cargo fmt --all --check`. CI (`.github/workflows/ci.yml`) runs on pull requests and on
`main`, so opening a PR from this branch runs it too.

## 3. Run it

```
cargo run -p seraphim-app
```

A debug build also logs to the console. Logs are written to
`%LOCALAPPDATA%\Seraphim\logs\seraphim.<date>.log` and settings to
`%APPDATA%\Seraphim\seraphim.conf`.

**The most useful thing to send back:** Settings (gear) → **Debug** → copy button, pasted
into the chat, plus anything odd in the log and a screenshot of what looks wrong.

## 4. Manual checklist

Tick what works; note what doesn't.

### Window and toolbar
- [ ] Window opens centred the first time, with rounded corners and no Windows title bar.
- [ ] Drag the toolbar's empty area to move; double-click it to maximize / restore.
- [ ] Resize from every edge and corner.
- [ ] Graphical ↔ Tabular (button and Ctrl+T); Preview (Ctrl+P); Interactive (Ctrl+I, only
      toggles); fps menu; Inspector (Ctrl+B); Pin on top (Ctrl+Shift+P).
- [ ] In Tabular, Interactive, fps and the inspector toggle are hidden; the gear follows Preview.
- [ ] Narrow the window below ~980 px: button labels collapse to icons.
- [ ] Version label opens the changelog popover; click elsewhere or Esc closes it.
- [ ] Quit and reopen: size, position, view and toggles are restored
      (on another monitor too, and with mixed scaling if you have it).

### Tray and close button
- [ ] Tray icon is there; left-click restores; right-click → Open Seraphim / Exit.
- [ ] Far-right button (widget icon) hides the window to the tray (stand-in until widget
      mode); the tray brings it back. Exit from the tray quits while hidden.
- [ ] Settings → Window & Tray → Close Button = Quit: the toolbar shows widget │ – ☐ ×,
      and × quits.

### Displays (M1)
- [ ] Every monitor appears with the right number, model, brand, size, port and graphics
      card; the primary has the ★.
- [ ] Pixels ↔ Physical changes the layout sensibly (physical sizes match reality).
- [ ] Click a tile: inspector shows it. Settings tab values match Windows Settings → Display
      (resolution, refresh, orientation, scale, HDR, SDR brightness when HDR is on).
- [ ] Specs tab: manufacturer, model, serial, date, size, density, native mode, refresh
      range, bit depth, colour space, luminance, gamut, link. Copy puts it on the clipboard;
      Raw EDID expands and copies.
- [ ] The launch icon opens a DuckDuckGo search in your browser.
- [ ] Identify shows a blue number box in the top-left of each screen for 2 s; boxes don't
      steal focus and clicks go through them.
- [ ] Hot-plug: unplug / plug a monitor, change resolution, scale, orientation or HDR in
      Windows Settings, or switch Win+P modes — Seraphim updates within about a second.

### Previews (M2)
- [ ] Each tile shows its live screen at the chosen fps; Preview off shows specs inside the boxes.
- [ ] No yellow capture border (Windows may ask once to allow borderless capture).
- [ ] Seraphim's own window shows in its monitor's preview as an outline with ꙮ (black or
      white depending on the background), not as itself.
- [ ] An HDR monitor's preview looks normal (not washed out or blown out).
- [ ] Settings → Preview: background rule (focus another app: previews slow to 1 fps or
      pause), pause when minimized, quality, mouse cursor.
- [ ] Tabular thumbnails update about once a second.
- [ ] CPU / GPU use in Task Manager stays reasonable at 30 fps; note the numbers.

### Mirroring (read-only)
- [ ] Win+P → Duplicate (or mirror one monitor in Windows Settings): the mirroring monitor
      shows as a bordered header above its source with a cable between badges; the source
      says "Mirrored on N"; Tabular's Mirror column shows N; Identify shows both numbers
      side by side.

### Audio
- [ ] Volume slider, the "65 %" menu and arrow keys (Shift for 10 %) change Windows' volume;
      media keys / the Windows flyout update Seraphim within a moment.
- [ ] Mute greys the slider and menu, makes the link dashed.
- [ ] Output menu lists monitors with speakers under Monitors (with their number) and
      other devices under Other Devices; picking one switches Windows' default output.
- [ ] With a monitor as output: a link runs from that tile (arrowhead) to the mute button,
      accent when that monitor is selected. With another device: a round badge above mute,
      bars move while something plays, flat dots when silent.
- [ ] Laptop: the built-in speakers are under Other Devices, not the built-in screen.
- [ ] Tabular: Audio bar above the bottom bar; Sound column marks the output monitor and
      monitors that have speakers.
- [ ] Bluetooth headphones show with the Bluetooth icon (if you have them).

### Settings window
- [ ] Gear opens it; the left list jumps to sections and follows scrolling.
- [ ] Close and reopen (and restart the app): it opens at the last section.
- [ ] Changes save at once (watch `seraphim.conf`); Reset Defaults restores them.
- [ ] Start with Windows adds / removes `Seraphim` under
      `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- [ ] Open Folder opens `%APPDATA%\Seraphim`.
- [ ] Debug shows a full report; the copy button copies it.

### Robustness
- [ ] Quit, put garbage in `seraphim.conf`, start: defaults are used, the file is renamed
      to `seraphim.conf.bad`, and the log says so.
- [ ] Put `fps = 24` or `revert_seconds = 3` in it: values are corrected and logged.
- [ ] Portable mode: create an empty file named `portable` next to `seraphim.exe`
      (`target\debug\`); settings and logs go to a `data\` folder there.
- [ ] Release build: `cargo build --release -p seraphim-app`, run
      `target\release\seraphim.exe` — no console window; the exe has the ꙮ icon.
