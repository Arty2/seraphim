# Testing Seraphim (before M3)

Everything so far (M0–M2, audio, mirroring read-only, Settings) is built and checked by
the compiler and clippy for Windows, and the logic in `seraphim-core` is unit-tested, but
**none of it has run on Windows yet**. This is the first run. Nothing in this build changes
your display configuration; the only things it changes live are **audio volume, mute and
the default sound output**, and **Start with Windows** (a registry entry) if you switch it on.

## 1. Set up (once)

1. Windows 11 **24H2 or later** (`winver` shows build 26100 or higher).
2. **Visual Studio Build Tools** (or Visual Studio) with the *Desktop development with C++*
   workload — it provides the MSVC linker and `rc.exe`, which embeds the icon and manifest.
3. **Rust** via <https://rustup.rs>, default toolchain `stable-x86_64-pc-windows-msvc`.
4. Get the code:
   ```
   git clone https://github.com/Arty2/oculi
   cd oculi
   git checkout ccr-3af769a3-lrj76c
   ```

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
