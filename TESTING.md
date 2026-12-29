# Testing Seraphim

This guide is for testing a build made by GitHub Actions on a real Windows 11 24H2 PC.
It lists only what still needs a person: what the test scripts check (section 4,
"Automated run") isn't repeated here.

Everything is built and checked by the compiler and clippy for Windows, the logic in
`seraphim-core` is unit-tested, CI runs the app's tests on
Windows, and the test scripts have passed on a real PC (2026-11-25). Changing displays
(Apply) has **never been tried on real displays**.

What the build can and can't change on your PC:
- **Displays:** editing only *stages* changes; Apply (in every build since v0.4.0)
  changes the display settings, scale and, over DDC/CI, the displays' brightness and
  contrast; each Apply asks you to keep it and goes back by itself after 15 s otherwise.
  Start with section 4, "Apply".
- **Audio:** volume, mute and the default sound output, and, while Seraphim's window is in
  front, the keyboard's volume keys.
- **Start with Windows:** a shortcut in your Startup folder, only if you switch it on.
- **Files** in Seraphim's own folders: settings, profiles, history, pictures for the Image
  pattern.
- **Network:** only the update check (Settings → About turns it off) and, when you
  click Update, the release download and its build record from GitHub. While Devices is
  on, Seraphim also answers devices on your local network.

## 0. Get the exe from GitHub (no setup)

1. **After merging** pull request #3 into `main`, start a build:
   <https://github.com/Arty2/seraphim/actions/workflows/ci.yml> (signed in to GitHub) →
   **Run workflow** → branch `main` → **Run workflow**. Wait about 15 minutes for both
   jobs (Check, Build x64) to get a green tick, then open the run.
   - Or tag a test release instead (`git tag v0.1.0-rc.1 && git push --tags`): the same
     build, published as a GitHub Release with the zip.
2. Under **Artifacts** at the bottom of the run, download
   `seraphim-dev-<commit>-windows-x64`. It's a zip of the app's folder (nothing zipped
   inside it).    (CI builds x64 only; on an ARM64 PC, build locally, section 1.)
3. Extract it anywhere. Inside: `seraphim.exe`, `seraphim-cli.exe`,
   `seraphim.exe--demo.bat`, `README.txt`, `testing\` (this list and the test scripts) and `licenses\`. Check
   `seraphim.exe`'s hash against the run's **Summary** page (*Verifying a download*
   below).
4. Run `seraphim.exe--demo.bat` first (demo mode, below), then `seraphim.exe`. Windows
   SmartScreen will warn that the app is unrecognised (it isn't code-signed yet):
   **More info → Run anyway**.
5. Work through **section 4**, starting with *New in this build*. The release build has no
   console; the log is in `%LOCALAPPDATA%\Seraphim\logs`.

**What to send back:** for anything that's wrong, a screenshot, Settings (gear, with a
yellow dot after a problem) → **Debug** → copy button pasted in, and anything odd in
the log. Settings → Debug leaves out names, serials, ids and paths, so it's safe to share.

### Demo mode (try this first)

`seraphim.exe --demo` opens Seraphim with four made-up displays (two
projectors for the audience joined into one screen; the operator's and the speaker's under them), a duplicate of the speaker's
that isn't connected, two virtual screens (the foyer's, and a tablet with no device on it), a phone that shares its camera (no picture comes) and a remote control, drawn desktops instead of live previews,
fake audio and DDC/CI values. It doesn't read or change your displays, audio or
shortcuts, and keeps its settings in a fresh folder under `%TEMP%`. Use it to look
through every view before trying the real thing. `--screenshots <folder>` saves a PNG of
each main view there and quits (`--scene 15-show-preview` saves only that one). The README's pictures are the ones this saves on Windows, on a real PC during the
demo test (`views\` in its results) or on a GitHub Windows runner, or under Wine (`scripts/demo-video/`), copied unrenamed into `docs/screenshots/`
(`15-show-preview`, `06-tabular`, `09-profiles`, `23-widget`):
the Show panel in Preview and Live and with each timer, its media (a picture), masks and
Black menu, and the panel floating (drawn inside the main window).

### Verifying a download

Each build prints the SHA-256 of `seraphim.exe` (and of the release zip) in the run's
**Summary** page. A release has no hash files: GitHub shows the zip's SHA-256 beside it, under
Assets, which is also what the updater checks. The folder's
README.txt has the project page, version, release date and build, and how to verify. In
PowerShell:

```powershell
(Get-FileHash .\seraphim.exe -Algorithm SHA256).Hash.ToLower()          # a run's artifact
(Get-FileHash .\seraphim-v0.1.0-windows-x64.zip -Algorithm SHA256).Hash.ToLower()
```

It must match the one on GitHub (the run's summary, or the release's Assets). Once the repository is
public, builds also carry a signed provenance attestation:
`gh attestation verify .\<file>.zip --repo Arty2/seraphim`.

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
git clone https://github.com/Arty2/seraphim
cd seraphim
```

This checks out `main`. To test a pull request's branch instead:
`git checkout <branch>`.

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
| Builds are very slow | Antivirus scanning `target\`: add the `seraphim` folder to Windows Security → Virus & threat protection → Exclusions. |
| `error: failed to run custom build command` mentioning paths | Clone into a short path without special characters, such as `C:\src\seraphim`. |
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
`%APPDATA%\Seraphim\seraphim.conf.toml`.

**If Seraphim crashes,** it writes `crash-<date>-<time>.txt` to the same `logs` folder:
what went wrong, where, and a backtrace. A **freeze** of 5 s or more gets one too
(what it was doing and where it was stuck, and "Recovered after N s" if it came back),
whether you wait or end it from Task Manager. When it can't (a stack overflow, a hang),
the next start makes one from Windows' own crash record (Event Viewer → Windows Logs →
Application, "Application Error" for `seraphim.exe`). The next start shows the warning sign, and
Settings → Debug's copy includes the report. For function names in the backtrace, put
`seraphim.pdb` from the build's **symbols-…** download next to `seraphim.exe` before
reproducing the crash.

**The most useful thing to send back:** Settings (gear) → **Debug** → copy button, pasted
into the chat, plus anything odd in the log and a screenshot of what looks wrong.

## 4. Manual checklist

Tick what works; note what doesn't.

### Test now: v0.6.3, planted libraries, Debug's report and message boxes
- [ ] In a copy of Seraphim's folder, put a text file under each of these names beside `seraphim.exe`: `d3d12.dll`,
      `dxgi.dll`, `dcomp.dll`, `dwmapi.dll`, `d3dcompiler_47.dll`, `dxcompiler.dll`, `uxtheme.dll`. Seraphim starts and
      draws as before, with no "Bad Image" message and no line in the log on a library of Windows'. So does `seraphim-cli displays`.
- [ ] On a PC whose folder in `C:\Users` isn't named as the user: Settings → Debug's copy has neither name in it.
- [ ] Rename a text file to `broken.mp4` or cut a video short, and show it so that it can't play: the message is in front, also
      with Seraphim pinned, and Seraphim, bells and devices go on while it's open.
- [ ] Setups → Import and Export All: Seraphim goes on while the file dialog is open, and the setups arrive. Export to a folder
      you can't write to (`C:\Windows`): a message says it failed.
- [ ] Set Windows to a time zone west of UTC (New York): a device's Debug has the PC's own date and `-05:00` (`-04:00` in summer).

### Test now: v0.6.2 (needs two displays and mpv)
- [ ] The same video, over a minute long, on two displays, started a few seconds apart, with sound on both. Media → Play in Sync (beside
      Loop): within a second or so they show the same picture, and the other one is muted. Its show square has the
      sync icon, and the tip names the other display.
- [ ] A video with numbered frames on both, filmed with a phone in slow motion: at most one picture apart, also after a loop,
      a jump, and half an hour. Write down what you see, with the displays' refresh rates.
- [ ] With it on: Play/Pause, Stop then Play, Loop, Space and ← → on either display, `seraphim-cli media 2 pause`, and a phone in control:
      each goes to both. Volume, Mute, fit and subtitles stay each display's.
- [ ] A film cut into two files as long as each other: both keep their sound, and nothing in it wobbles.
- [ ] A video of another length, a link and a camera: they play on their own, and the square's tip says why.
- [ ] Take one off and put it back; unplug one; pick another video on one: the other plays on without a jump.
- [ ] One in Next while the other plays, then Live: it joins at the right moment.
- [ ] Turn it off: both play on. Restart Seraphim with it on: still on.
- [ ] Subtitles: a video with `film.el.srt` beside it, and one with tracks in it. Each is in the menu; two displays show
      two languages; a file chosen with the button shows. Pick another video and back: No Subtitles. Restart: the ones chosen are back.
- [ ] Settings → Show → Video Player → Windows: both rows are grey, and say they need mpv.

### Test now: v0.6.1 (needs two displays)
- [ ] Put four windows on the second display: one plain, one maximized, one you'll move, one
      minimized. Unplug it. Within the disconnect delay and a few seconds the first three are on the main
      display, wholly on it, the maximized one still maximized; the minimized one stays minimized, and
      the keyboard stays in the window it was in.
- [ ] Move the third by hand, then plug the display in again. In a few seconds the first two are
      where they were, as large as before; the third stays.
- [ ] The same with a display at another scale (150 % beside 100 %), and with displays on a dock
      unplugged together.
- [ ] Unplug the main display and plug it in again: its windows return to it, the other display's stay on theirs.
- [ ] A maximized window, unplugged and plugged in three times: restored down, it's as large as before.
- [ ] Unplug a display, plug it in for a second, unplug it, plug it in: its windows return, none is out of sight.
- [ ] Two displays that duplicate each other beside the main one, one of them unplugged: the windows on them stay.
- [ ] Settings → General → Move Windows From a Disconnected Display off: Windows does what it did.
- [ ] Demo: right-click CONFIDENCE's or a projector's tile → Disconnect (Demo): its windows move to the
      main display. Right-click its dashed outline → Connect (Demo): they return.
- [ ] Widget: A, B… and a disconnected duplicate stand in a row under the displays, by square and name; the
      widget grows for them, and a click with the Show panel open puts it on that screen.
- [ ] Widget, transparent until hovered: move the pointer off it. It clears at once: no square corners,
      and no background left for a moment.
- [ ] The Show panel has no ×. Holding Ctrl+Shift, docked or detached, its dock button is an × that closes it.
- [ ] The detached Show panel's edge is one thin line, as thick at the top as at the sides.
- [ ] Devices, off: address, QR code, and PIN are there, grayed out; on: they work.
- [ ] Devices opens as a window, centered on Seraphim's: its header drags it, to another display too. Its button
      brings it to the front when it's behind. × and Esc close it: a docked Show panel stays, and Esc twice doesn't
      go to the widget. It grows and shrinks with its list. With its port taken by another program a yellow
      warning sign is right of its title: its tooltip says why, a click opens Settings → Debug.
- [ ] **Virtual screen that duplicates** (A, on a phone or tablet): Duplicate display 2, an audience display
      with nothing over it. The desktop plays without going black, for a few minutes. If it flashes, tap the
      screen, press Debug (bottom left) and send a picture of it: "began" and "ended" say why. Then
      Duplicate → Virtual Screen: the device shows A's own picture, not the desktop. Close its page: A can
      still be picked in the Show panel's list and given a pattern.
- [ ] The same in a browser on this PC, its window on display 2: a note instead of the desktop, within a
      second or two. Drag the window to another display: the desktop comes.
- [ ] A mirroring device's buttons: Debug at the left; Full Screen at the right, Exit Full Screen
      while it is. They go 4 s after the last touch or movement, the pointer with them, also after one was pressed,
      and stay away while a video starts or ends. Debug: white text over the whole picture, dimmed and still moving.
      The PC's date, and its time to a tenth of a second, are on one line over the Debug button:
      beside the PC's own clock, or another device's, how late
      it is. On an iPhone, an Android phone and a TV: the right browser, its version, system and address, and
      nothing cut off. Server names the Wi-Fi network the PC is on, as Windows does, and its speed; with the PC on
      a cable, that. Play a video the browser can't (HEVC): Video says so, with the error.
      Audio: with a video playing, its sound button off and on, and muted on the PC, state says which; "video has sound" is right.
      Buttons, messages and the dashed frame of a lost link are black and white, and the PIN screen: a wrong PIN turns its fields white for a moment.
      Debug is also at the bottom left of the PIN screen and of a disconnected device's: what the device is,
      whether the PC answers, and nothing of the show, the PC's version or its network.
      Switch Devices off with a device joined: its page stays, Debug opens in it, and a controlling device's Debug is copied. "works offline"
      in Debug: note what an iPhone, an Android phone, Firefox and a TV say. Where it says yes, close the page and open
      it again with Devices off: the logo, "Connection lost", and Debug; Devices on again, it goes on by itself.
      A controlling phone has Debug as its last tab, a tablet held sideways as its last section; with the link
      lost the tabs still switch. Its copy button puts all of it on the clipboard (Safari too). On a mirroring
      device a QR code button is beside Debug, while that's open; the code shows only once it's pressed, alone on black in the
      middle of the screen, and the two buttons stay, untouched for a while too. The code, read with a phone's camera off a TV and off a
      tablet, gives the same `key: value` lines (YAML) as the screen, with the date and time to the minute. A mirroring device's buttons are
      black and white only; a controlling one's have the accent.
- [ ] A controlling device, narrow, with nine sounds: the bar scrolls, no sound lies over Stop or the volume
      (Safari too). Preview off: Next stays beside Live, crossed out;
      on a wide screen they're side by side too.
- [ ] Two displays joined side by side: the right one's number square comes to a point at its left, towards the
      other, on the canvas, in the Inspector, the table, the Show panel and the widget; nothing covers
      or cuts the point, and it lies over nothing.
- [ ] A wireless display (Win+K), best one whose receiver is plugged into a TV by HDMI: Miracast under its
      name and in Specs → Connection, not HDMI, and `seraphim-cli displays` has `miracast`. Disconnect and
      connect it again: note whether its name and place in the setup come back.
- [ ] Every display disconnected or off for a minute with windows open (a laptop's lid closed on a dock, then
      undocked): Seraphim's processor use in Task Manager's history stays near zero.
- [ ] Two displays joined with an overlap, Seam Line off: the canvas shows its two dashed lines, the displays
      themselves none. With an overlap of 0 neither shows any.
- [ ] Devices, with a mirroring phone and a controlling one: the switch says Enabled; each has a header as a
      tile's, with its letter (or a person), its name, browser and address. The button after
      the name changes it: Enter keeps, Esc leaves it and the window stays open. The link disconnects: see Disconnect, below.
      Mirror is the Inspector's Duplicate menu, and both say the same; it also has the virtual screens, to share one. Pick a display the audience doesn't see:
      Disconnected stands in the address's place, and its tooltip says why. Control is red: a click turns it to Confirm, for 3 s; a second gives control (a double-click only asks). Then the phone goes over to Control, and
      its letter leaves the canvas unless it was renamed or set up; Mirror: it mirrors again.
- [ ] Two displays joined, both for the audience: Mirror lists them once (2 + 3), and a phone that mirrors them shows
      the desktop across both, then a timer drawn once. Unmark one, then only the other: its half of the desktop turns
      black on the phone, and the other half stays.
- [ ] Remote Devices open over an audience display that a phone mirrors, and over one OBS captures: neither shows it, nor
      Settings, nor the widget's right-click menu (Settings → Hide from Screen Captures on). Seraphim on a display left of the main one: both open there.
- [ ] The logo turns into red dots while something is live, and back: nothing beside it or in it moves.
- [ ] The toolbar has no Preview button; Ctrl+K → Previews turns them off, and then it's there. Settings →
      Previews → Preview Button in the Toolbar keeps it there.
- [ ] Start a timer and detach the Show panel, over PowerShell or another app: it doesn't flash. If it
      does, send the log.
- [ ] A virtual screen with a device on it: browser and address under its name, Rename as on other
      displays, Join in Mode grayed out. Turn it to portrait: a phone held upright fills up.
- [ ] **The whole app's reviews**: Identify with a portrait display and with two that duplicate each other: each label
      is whole, on its own display, none over another.
- [ ] Mute while something plays, and pick another output before the fade ends: the first is muted, at its level
      from before; the second plays at its own. The same, unplugging the first instead: the second is muted.
- [ ] Play a sound, Pause it for a few seconds, play on: it goes on to its end.
- [ ] Detach the Show panel onto the second display, close it, unplug that display, open it: it's on one that's there.
- [ ] Right-click the number of a display with more than 20 windows, in a small Seraphim window: the list scrolls.
- [ ] Show panel → Media → Show the picture or video in its folder: Explorer opens with the file selected.
- [ ] Rename a setup, and press Esc: the old name is back and the window stays open.

### Test now: v0.5.10, recovery

- [ ] **Graphics driver reset**: with previews on, press Win+Ctrl+Shift+B: within a few seconds
      they move again. Again with a joined pair and Overlap Desktop on: the projector shows the
      plain desktop, then the overlap; with its screen blacked out, it stays black throughout.
      Again while the graphics driver updates.
- [ ] **The pointer after a crash**: minimize Seraphim, bring up Find My Mouse's big arrow and
      end `seraphim.exe` in Task Manager: the pointer is back once Seraphim starts again (nothing
      can put it back sooner). Close Seraphim from the tray just as the arrow appears: the
      pointer is there.
- [ ] **mpv after a crash**: play a video with mpv, end `seraphim.exe` in Task Manager: no
      `mpv.exe` is left. A video that ends or is changed still closes its mpv.
- [ ] **Links after the security audit**: play a link with mpv and download one: both work, also
      with yt-dlp beside Seraphim and mpv elsewhere on PATH, and with Seraphim started from a
      terminal in another folder. Put a `yt-dlp.conf` holding `--exec "before_dl:calc"` in that
      folder and in the `images` folder: no calculator opens.
- [ ] **The code review's fixes**: on a screen with nothing on it, show a clock, then Noise, then
      an animated GIF: each moves at once. Pause a video for a minute, then add a message to its
      screen: the preview still has the video's picture. Change HDR and scale, Apply, unplug a
      display, Undo: HDR and scale are back on the others. Draw a straight ruler line and type
      20000 px: it's that long.
- [ ] **The six reviews' fixes** (needs two displays, a third to connect):
      - A video on one display, then connect and disconnect another: the video goes on, and its
        window is still over its display. Black out a display and do the same: it stays black.
      - Change the resolution, press Ctrl+Enter and keep it held a second: the Keep dialog stays
        and counts down. Esc reverts. Hold Space over a tile with a timer: it starts, once.
        Hold Ctrl+Z after a few edits: it goes on undoing.
      - Noise with sound, then unplug the headphones it plays on: the hiss is on the other output
        within a second or two.
      - With Seraphim pinned, double-click another window's preview to maximize it, twice, then
        click a third window: it covers the other one, which isn't always on top.
      - Hold Ctrl+Shift+0, let go of Ctrl first, then 0: typing 0 elsewhere works as before.
      - `seraphim-cli update` on a slow network: once it says there was no answer, Seraphim
        doesn't install and restart by itself later.
- [ ] **px / cm**: the button at the canvas's top left is as square as the Inspector's at the top
      right, its text in the middle, in px, cm and in.
- [ ] **HDR and scale**: change each and Apply: as before.

### Test now: v0.5.7, Standby / Power On and a device's name

- [ ] **A display with DDC/CI power**: select it. Standby and a power icon are at the top right
      of the Inspector, with no eye or Show square; the label and the icon are level. Click it
      (not on your only display): it asks, then the display sleeps. If Windows still lists the
      display, the button says Power On and wakes it. On the main display it is grey, and says why.
- [ ] **A display without it** (a laptop's own): nothing there, and its name has the room.
- [ ] **A disconnected display**: the screen-off icon is in its number square; a click takes it
      out of the setup, and Undo brings it back.
- [ ] **A device's name**: with Companion's module, once it sends one: Devices lists it so.

### Test now: v0.5.7, after the code reviews (the projector on the network)

- [ ] **Blackout, then on**: black out the projector's display with the projector in standby,
      and switch it on with its remote: the shutter closes once it's warm.
- [ ] **Duplicated main display**: duplicate the main display on the projector: Standby can be
      clicked, and the other display stays on. Extended, on the main display, it is grey.
- [ ] **On with Setup, refused**: pick a setup Windows won't take: the projector stays off.
- [ ] **Matching**: match a planned display with the projector's, don't apply, connect its
      projector: one entry in the setup, not two, and the Queue no longer has the match.
- [ ] **Table**: with the Inspector open beside it, double-click a name and type: it stays.
      Double-click the small layout: the canvas opens with the Inspector, displays movable.

### Test now: v0.5.5, PJLink in the app (needs the projector on the network)

- [ ] **Connect**: select the projector's display, Inspector → PJLink: address, password,
      Connect. The tab gets a link icon, in its label's color (none when it refuses the password); model, name, serial, class and hours show.
      Hover the serial: does it say it's the same as the display's? Restart Seraphim: still
      connected, nothing asked. A wrong password says so and isn't kept.
- [ ] **Credential Manager** (Windows Credentials) lists "Seraphim projector …" with no
      address or serial in it. Forget (two clicks) removes it.
- [ ] **Standby** (Power in the PJLink tab, or Standby at the top of the Inspector): asks first, then "Cooling down…"; the
      display becomes a dashed outline with Power On in its middle.
- [ ] **On** from that button: yellow, WARMING UP with the time, for about a minute; then
      the display is back.
- [ ] **Blackout**: hold the projector's eye to fade: the shutter closes once it's black, and
      opens as the fade back starts. Double-click: at once, both ways. Quit Seraphim during a
      blackout: the shutter opens. With the projector as the sound output, the sound button
      is red meanwhile. End it in Task Manager during one, start it again: opens.
- [ ] **On with Setup**: switch it on for the projector, put it in standby, pick the setup
      again: it switches on (with Apply when there are changes to apply).
- [ ] **Hours in standby**: after a night in standby, the power button still works.
- [ ] **Measure**: right-click two grid dots diagonally. Over the length the pointer is a text
      cursor, over the display icon a hand, elsewhere on the lines an X that clears it. So is
      the size under it: type `1920x1080` or `3840 X 2160`; `99999x5000` becomes 7680 × 5000.
      The
      icon plans a display, with no setup saved and with the Inspector closed too.
- [ ] **The scripts' screens**: with a second display connected, `seraphim-real-test.ps1`
      shows its patterns there, never on the main one.
- [ ] `.\seraphim-cli --format table projector <address>` now lists the Epson display and
      whether its serial matches.

### Test now: v0.5.3, the projector tool (needs the Epson on the network)

Run these in a terminal in the extracted folder; `--format table` reads best. Note what
each prints, especially the `probe` table: it answers the questions in
`docs/proposals/projector-power.md` (done on 2026-12-23, except the serial: v0.5.3 and v0.5.4 didn't recognize an Epson's EDID).

- [x] **Probe**: `.\seraphim-cli --format table projector <its address>`. With a PJLink
      password set, it asks `PJLink password:` without showing what's typed. Prints the
      conversation (`->` sent, `<-` received, the digest as `[md5 digest]`), then maker,
      model, name, power, errors, lamp hours, inputs and, for class 2, the serial; then
      the Epson displays connected now and whether their EDID serial matches (copy that
      table into the report: it decides how the app tells projectors apart).
- [ ] **Wrong password**: typing a wrong one ends with `refused the password (PJLINK ERRA)`
      and exit code 4, the conversation printed above it.
- [x] **Standby and on**: `... projector <address> standby --wait` lists `cooling` then
      `standby` with seconds; the display leaves Windows. `... on --wait` lists
      `warming_up` then `on`; note how many seconds, and whether the display came back.
      (2026-12-23, EB-PU1008B: standby in 6 s, on in 56 s.)
- [x] **In standby**: `... projector <address> status` still answers while it's off. If it
      says `no PJLink answer`, check Standby Mode → Communication On on the projector.
- [ ] **One request**: `... projector <address> send "%1INPT ?"` prints that one exchange.
- [ ] **Not local**: `... projector 8.8.8.8` is refused at once (exit 2), nothing sent.

### Test now: v0.4.7 fixes (built, not yet tried on Windows)
- [ ] **Show panel from the widget**: widget mode, hover: Pin, Show, exit at the top right;
      Show opens the panel floating beside the widget, unpinned too; Show again closes it.
      From the full window (Show button, a tile's square, Ctrl+K) it opens docked.
- [ ] **A tile's square**: with the panel open for display 1, click display 2's square:
      display 2 is selected and the panel shows it. The selected display's own square, with
      the floating panel behind Seraphim's window: the panel comes to the front.
- [ ] **Resizing the floating panel**: drag its top and bottom edges: it gets taller and
      shorter, never a thin strip, and stays clickable.
- [ ] **Menus**: the panel's display menu (▾), the camera and camera-size menus, and
      Debug's right-click menu are only as wide as their longest line.
- [ ] **Tooltips in the Show panel**: hover the buttons near the panel's right edge,
      floating and docked: the tip wraps inside the panel, with room round its text.
- [ ] **Frame rate with the panel focused**: Settings → Previews → In the Background: 1
      fps; click into the floating panel: the canvas previews keep their full rate.
- [ ] **Widget menus**: widget, Interactive on; right-click a window near the widget's
      edge: the menu opens whole, outside the widget if needed; pick an item, or press Esc,
      or click elsewhere: it closes. Right-click the desktop (no window there): Move Pointer
      Here. Dragging the desktop still moves the widget; double-click returns to the window.
- [ ] **Widget tips**: hover Pin, Show, exit, the eye and a number: their own tips, not
      "Drag to move it"; the empty background still says it.
- [ ] **Apps kept behind Seraphim**: a browser on Seraphim's display (Seraphim not
      maximized); its window menu → F11, and Maximize: it fills the screen behind Seraphim,
      and its keys still work. Seraphim maximized on that display: the browser comes in front.
- [ ] **Blackouts over patterns**: a pattern Live, then the eye (and the panic button): the
      black stays over the pattern; change the pattern with ← → or the panel: still black.
- [ ] **Stop, then Play**: a video Live, Stop: the screen fades to black; Play (or Space):
      the black fades away and the video plays. A blackout set with the eye stays.
- [ ] **Preview keeps the screen**: Preview on; a countdown and a pattern Live; switch the
      Pattern section to Preview: the screen doesn't change, the section is empty; pick
      another pattern: only the Preview picture shows it; Live: the screen changes. Live
      with nothing picked: the screen keeps its pattern. Clear in Preview: only what waits
      goes; again, with nothing waiting: the screen's pattern goes. Preview off with something waiting: it's dropped, the screens as they were.
      A video waiting in Preview plays in the Media picture.
- [ ] **Soundboard volume**: hover and click into it: its outline shows whole.

### Devices and virtual screens (built, not yet tried on Windows)

Needs a phone or tablet on the PC's network; two are better.

- [ ] **Join**: Devices, right of Settings in the toolbar → on. Windows asks once about the firewall: allow
      it. The button turns blue, and gets a dot while a device is connected. Scan the QR code: the browser warns once, then the
      phone shows a screen. Type the address on another device: it asks for a nickname and the PIN; three
      wrong PINs make it wait. Devices lists it by the nickname, or by its browser when that was left empty.
- [ ] Devices: tips stay inside the window; Copy (over Share) copies `https://address:port`,
      without the PIN.
- [ ] Devices: the first device's buttons are whole; one border at the top; Pin keeps it above
      other apps; Disable asks for a second click; with a device in, the PIN is dots until the eye.
- [ ] A sharing device shows on the canvas by nickname as Sharing, not Disconnected. Reveal holds
      for 3 s with its tone, without flashing.
- [ ] Devices: On / Off sits on the title's line; the QR code is as tall as the address and PIN
      and still scans; the warning tip is one line; Copy gives the address, then the PIN.
- [ ] New PIN: the fingerprint changes; a connected device drops, and after a reload and the
      warning it's back without the PIN. Its new certificate shows that fingerprint. Restart: the
      certificate stays.
- [ ] Devices: the certificate button left of New PIN shows and hides the fingerprint.
- [ ] **Certificate**: the fingerprint in the browser's certificate view is the one in the
      tooltip under Devices. After Seraphim restarts, the browser doesn't warn again.
- [ ] **Mirror**: start a countdown; the phone and the screen change digits together. Pick
      another display under Shows; FTB blacks both out.
- [ ] **Share a camera** (needs mpv): Devices → Share for a phone: its page changes at once to Camera (and Screen on a
      computer). Tap Camera and allow it: the phone shows its picture, and nothing changes on any display. Show panel → Media →
      the cameras' list: the phone by its name. Pick it with Media in Next: the panel shows its picture, about one a second.
      Live: it's on the display, and the phone has a red frame and "Live". Its Stop Sharing is in the live color from the start, and nothing there speaks of displays before it's Live. Wave: well under a second late, and still so after 10 minutes. Turn the
      phone: the picture turns with it. The turn button: the other camera.
- [ ] **Share a screen**: a laptop, Chrome: Screen → a tab that plays music, its sound ticked. The picture and the sound come from
      the PC, together, and the tab is silent on the laptop. Go to another tab: it goes on. Pause the music: the picture goes on. On
      two displays: heard once. Media's Mute, its volume, the PC's Mute and the panic button work on it.
      A screen where nothing moves for a minute: Devices doesn't say "Connection lost".
- [ ] **The camera over the screen**: with a laptop's slides shared, Camera on its page: the camera is in the bottom right corner (or where Devices has it), on
      the page and on the display, and moves while the slide stands still, also with the page behind the slides. Devices says "Screen and Camera" with a screen as
      its badge, and has a row under it: five icons as large as buttons, one for each place, and the Swap button: the display and the page follow at once. After Seraphim restarts, Devices still has them. Camera on the page again: gone, and its light off, and so is the row; a phone never has it.
- [ ] **Debug out of the way**: on a sharing device it's gone until a tap or the mouse moves, and goes again after 4 seconds. On a mirroring one in
      Full Screen it's never there, and one that was open closes; out of it, it's there as before.
- [ ] **The camera turned**: with a phone's camera on a display, the turn button in Devices' Shares row, four times: 90, 180, 270 and back,
      clockwise, in the Show panel and on the display, whole each time, and the size beside it swaps. The phone's own picture never turns. The same with a laptop's screen and camera, in a corner,
      side by side and swapped: only the camera turns. After Seraphim restarts it's still turned.
- [ ] **Two displays, one muted**: the same laptop's tab on two displays with media of their own, Mute on the first: the second is heard.
- [ ] **Share, ended**: Stop on the phone, or the browser's own: the display goes black at once; the panel says the phone shares nothing. The phone now says
      "On a display now"; Camera: it's back. Wi-Fi off for 5 s: the last picture stays, Devices says "Connection lost", and it goes on by itself, no later than before.
      Restart Seraphim while it shares: it comes back without a tap.
- [ ] **Roles while the page is open**: with the phone sharing Live, Devices → Mirror: the camera's light goes off, the display goes black,
      and the phone shows its screen. Then Control, Share, Mirror and so on, in every order, also with the phone in full screen
      or playing a video with sound: each time the page is the new one within a second, with nothing left of the last.
- [ ] **Share without mpv** (Settings → Show → Video Player: Windows): the device is grey in the list, and its tooltip says why.
- [ ] `seraphim-cli cameras` lists the phone while it may share; `seraphim-cli media 1 camera <its name>` puts it Live on 1.
- [ ] **Reveal** (the flash icon): the device flashes white with, in black, its letter, name and address, and beeps once. On an
      iPhone and an Android phone: without a touch since it joined by the QR code it may stay silent; after one it beeps.
- [ ] **Disconnect** (the link): the phone says it was disconnected by the operator, its letter leaves the canvas, and under Devices only its
      header stays, with the unlink icon on and the trash can. The QR code and the PIN, in another browser on it
      too, don't let it in; another phone joins as before. Still so after Seraphim restarts. The unlink icon: the phone
      comes back by itself in 5 s, mirroring. Disconnect and forget it: it asks for the PIN, and joins with it.
- [ ] **On a tablet**, sideways: under the two pictures, the displays where they stand, as in the widget, with the
      virtual screens' names under them; a tap works on that one. A display not for the audience is a dashed
      outline. The desktops move at the rate picked at the bottom left; Off shows none. In Task Manager,
      Seraphim's CPU at 2 FPS is about what it is at Off, and falls back a few seconds after the page closes.
- [ ] **Send Next to Live**, on the PC and a device: dimmed until something waits in Next, then red; it puts all of
      it Live. A click on the left picture puts everything back in Next.
- [ ] **Toolbar**: Settings and Devices follow the version. Dock the Show panel: they go to its right side, over its own
      buttons, and Layout and what follows starts where the canvas does; in Table too, and in a narrow window.
- [ ] A remote control's card on the canvas stands right of the px button, not over it.
- [ ] **Control**: give a phone Control. Timer, message, Black, Clear Everything, panic,
      sounds, volume and Sync Settings all act on the PC. Hold a sound for its menu.
- [ ] **Media, masks and patterns from a device**: the four places show their pictures, a
      video's a frame. Tap one: it's on the screen; again: off. Pause, Loop, Mute, volume, fit and
      size act on the video on that screen only, and the Show panel goes on working on its own.
      With Media in Next, a tap waits there. The drawn picture lies as on the screen, turned
      and moved too. A mask and each pattern, your own (07 and up) too. A picture picked on
      the PC with the Show panel closed still shows on the device.
- [ ] **A video on a device**: on an iPhone, an Android phone, a TV and a PC's browser, a
      mirroring device on a screen playing an MP4 (H.264) plays it silently, by itself, within
      about half a second of the screen; the timer, masks and FTB lie over it. The button
      at the bottom right turns its sound on there; the PC's Mute and volume act on it too
      (an iPhone keeps its own volume). Pause, over 30 s too, seek, Loop, another fit, size,
      turn and flip: it follows. With mpv and with Windows' player. On a Control device the
      Live picture moves, silently; Next is a still. A WMV or AVI: the still, and the note
      at the bottom left. Lock the phone and open it again: back in step.
- [ ] **A video on a virtual screen** with a show of its own: it plays on the devices, though
      nothing on the PC plays it; Pause and the device's seek bar act on it. Without Loop,
      Play turns to paused at its end, in the tray too, and Play starts it over.
- [ ] **Audience displays only**: with no display marked, a new device says to mark one, and a
      Control device's screens are all greyed out. Mark display 2: a mirroring one shows it, Control
      can choose it; display 1 stays grey, there and in Devices, whose tooltip says why.
      Unmark 2: it leaves the devices at once. A virtual screen can always be chosen, unless
      it follows a display that isn't marked. Holding FTB on the device leaves display 1 as
      it is; Sync Settings is greyed out there. The panic button silences a device's video.
- [ ] **The desktop, live**: an audience display with nothing on it: a mirroring device shows its
      desktop, pointer included, within a second or two, moving smoothly and less than half
      a second late; no yellow border on the display. Its colors match. Seraphim's own output
      windows aren't in it. Start a timer: the timer alone; clear it: the desktop is back.
      FTB: black. A mask lies over it. Try an HDR, a portrait and a 4K display, an iPhone, a
      TV, and a page reloaded twice quickly. Note Seraphim's processor use in Task Manager
      with one and two displays sent; with the page closed it goes back to what it was.
      Unplug the display and plug it in again while watched: it moves again. In `--demo`: no
      desktop is sent.
- [ ] **The remote's colors and keys**: change Live and Preview Color in Settings: a Control
      device's follow at once. On one with a keyboard, the section under the pointer is
      outlined; Ctrl+Shift+Enter puts it in Next, Ctrl+Enter Live, Shift+Space swaps.
- [ ] **Timer Warning** (Settings → Show): at 3 min, a 15-minute countdown turns orange, and
      Heads Up rings, at 3:00, on the display and a device; a 2-minute one still at 1:00.
      Changed while one runs, it takes effect at once, without a late ring.
- [ ] **Keep Awake While Live**: Windows' screen and sleep timeouts at 1 minute (on mains
      power), a timer on display 2, hands off for 3 minutes: nothing goes dark, and
      `powercfg /requests` lists seraphim.exe under DISPLAY and SYSTEM. Clear Everything:
      it's gone from the list and the screens go dark. The same with only a blackout.
- [ ] **The Show panel's focus**: with PowerPoint in front, `seraphim-cli focus 2 mask`: the
      panel opens on display 2, scrolled to Masks and outlined, and typing still goes to
      PowerPoint (docked and floating). `live focused` swaps its Preview and Live. The
      pointer lying over the Timer doesn't take it back; moved into Media, it does.
      `focus next`, `focus off`. With the pointer on the canvas, Ctrl+Enter still applies
      staged changes. `--front` brings Seraphim forward with the keyboard, from
      the tray too. `watch show` prints each move once, not the sections passed over.
- [ ] **A large video (over 2 GB) and the show**: with two devices playing it, the PC's own
      playback and the timer stay smooth; Task Manager shows no growing memory.
- [ ] **Stop on the soundboard** (main window, right above the waiting music; it stays put when
      the sounds scroll): stops every sound and the
      music; bright while one plays, dimmed otherwise. `100 %` still fits the narrower volume.
- [ ] **Volume and seeking from a device**: the PC's volume is at the right end of the sounds' bar on a
      tablet. Pick 5 % then 65 % for the PC and for a video: each
      fades over the Fade Time, up and down, and the list keeps its width and doesn't jump
      back meanwhile. Mute and unmute fade; a level picked while muted fades in from nothing.
      Drag a video's seek bar, with mpv and with Windows' player, playing, paused, paused
      over 30 s, and at its end: every screen showing it goes there and the bar agrees with
      it. In the Show panel too, a video's Mute now fades.
- [ ] **Coming back**: quit and start Seraphim: a device that joined by the QR code comes back by
      itself. Close its page: Devices has Forget in Reveal's place; after it the device needs the PIN.
      New PIN: the old QR code doesn't work.
- [ ] **Link lost**: phone to flight mode: a dashed frame, the timer still counting; back on,
      it reconnects. The same after the PC sleeps.
- [ ] **Off**: Devices off: every device is cut off, and the address doesn't open.
      Settings → Remote: Off, On and Last State at start; another Port moves the address.
- [ ] **Virtual screen**: a phone joins: A is added, on the canvas by the audience display it duplicates (Mirror under
      Devices says which). Pick Virtual Screen there: it stands right of the displays. While no device shows it, it's dashed and says DISCONNECTED, with the icon for its letter; then
      its border is solid, A is in a square with a cut corner, and the device's browser and address
      are under its name. Click it: the Show panel sets its timer; a mirroring device on A shows
      it and no display does. Its Inspector looks as a display's:
      rename it with the pencil; Join With is greyed out. Duplicate display 2: it shows what 2
      does, stands above or below 2 on the canvas, its Inspector says Duplicate of 2, and the Show panel opens on 2. Restart: it's still there. Close the device's page,
      then click the disconnected icon in A's square: A is gone. Two phones: A and B. Disconnect A's phone after renaming A: the next
      device to join gets A as it was. A phone with Control: its browser and address are on its card.
- [ ] **Virtual screen's picture**: A duplicates an audience display with nothing over its desktop. 1080p
      is sharper on the device than 720p, and the picture comes back by itself after the change (watch
      the processor and the Wi-Fi). Fit, Cover and Stretch on a phone and a 16:10 tablet, and on
      a display that isn't 16:9. Orientation: Portrait and Portrait (Flipped) turn
      it on a TV on its side, and are upright on a phone held upright; Landscape (Flipped) is upside down. All of
      it is there after a restart, and the settings fit in the Inspector.
- [ ] **CLI**: `mask 1 4:3`, `mask 1 white`, `mask 1 off`; `media 1 pause`, `media 1 fit cover`,
      `media 1 size 50`, `media 1 seek 1:30`. `seraphim-cli timer A 5` (or `V1`) starts its countdown; `state` lists it under
      `virtual_screens`.

### Earlier: main after the Show panel rework and the waiting music (PRs #11 and #12)
Nothing from either is tried on Windows beyond the runs of 2026-12-09 and 12-10 (builds
before the last fixes). One pass, in this order, on the main build (`seraphim-dev-<sha>`
from the Actions run of main's latest commit):
1. **Scripts.** `.\seraphim-demo-test.ps1`, then `.\seraphim-real-test.ps1`, with the
   speakers on (sounds and the waiting music play for a few seconds). If a check fails,
   the window waits for Enter: look at the screens first. Send both zips.
2. **Checks by eye** in each run's `results.md`: they now list this round's changes
   (floating panel, grip, Copy, video preview, checkerboard, R / S, soundboard menu,
   blank square, levels, red tint, Find My Mouse).
3. **By hand**, below: in "New since 65f7ca6", Copy through Timer Set / Clear (the Show
   panel's layout, Preview / Live, double-click, masks, media, the screen's square); in
   "New in v0.3.0", Waiting music, Loop by hand, Loop and CLI sounds and timers (the
   music by ear: fades, the duck, a minute without clicks; unplugging the speakers).
Report each item fine or what's wrong; the rest of the lists can wait.

### Automated run (first)
`seraphim-demo-test.ps1` (in the download's `testing\`, in `scripts\` here) drives Seraphim through `seraphim-cli`, checks every answer,
saves screenshots of what needs a look, and writes `results.md`:
- `.\seraphim-demo-test.ps1` runs it on `seraphim.exe --demo` (nothing on the real screens
  changes) and also saves each of the app's views.
- `.\seraphim-real-test.ps1` (or `.\seraphim-demo-test.ps1 -Mode Real`) runs it on the real
  Seraphim and displays. It uses the screens least in use (not for the audience, nothing
  on them; with a single display, the one there is), without asking, and puts every
  screen it touched back as it was at the end (even after a failure or Ctrl+C).
Each run goes in its own folder (`seraphim-test-<mode>-<date-time>` in the script's
folder, or `-Out <folder>`): the report, a log of every CLI call, the state before and
after, the screenshots, and Seraphim's own log files from the run (`app-logs\`). Nothing
fails the run as a whole: a failed check, a missing `seraphim.exe` or an app that doesn't
answer is a failed line in the report, the rest still runs, and the report and zip are
always made (exit code 0). Once the zip is made and opens, the folder goes; if zipping
failed, it stays. A check left out on purpose (on a real screen with something
waiting in Preview, which it would replace) is marked skipped, not failed. At the end it
zips the folder as `seraphim_v<version>_<demo|real>_<YYYY-MM-DD>_<HH-MM>.zip` in the
script's folder and prints what to collect; if a check failed, the window then waits for
Enter, so the screens can be looked at first (`-NoPause` skips that):
- **Send the zip**, with a line for each "Check by eye" in `results.md` (fine, or what
  looked wrong).

What the scripts check, so the lists below leave it out: Seraphim starts and answers;
`version`, `displays` and `state` agree, and `state` has every field; the CLI on its own:
`help` lists every command, `displays` as a table, `edid` (decoded, checksum right, the
same by number and by id; an unknown display refused), `profiles`, `queue` and `validate`
of the first saved profile (in demo mode one saved for it, loaded and then deleted; on
real displays skipped with none; an unknown one refused), `watch`'s first
line, and in real mode `displays --ddc`; blackout on and off and `toggle` twice (the screen is black); the
patterns (every one on screen; the color bars' SMPTE levels at five points, drawn from
`patterns\`; ChArUco about a third lit; Black all black; `red`, not a pattern,
refused) and pattern off; Preview and Live (`live <display> pattern|all on|off`: in Preview, the screen keeps the pattern, `state` lists it under `preview`, and `on` takes it out again; an unknown section refused); a paused countdown in yellow; the `assets\sounds\` and `assets\patterns\` folders and their
numbered files; an unknown pattern,
display, profile or command is refused with the right exit code; audience on and off
(demo); `live <display> timer|media|mask|pattern off` then `toggle`; the timer's typed
forms (`7m30`, `start 2m`, `pause` twice, `stopwatch`, a nonsense one refused); the
soundboard and the waiting music, aloud for a few seconds (skipped on real screens while
something already plays): sound 3 plays and stops, Loop on a built-in sound refused, an
empty button not found, `sound 0 play` with its piece, `shuffle` (demo only: on real
screens it would replace the piece kept), `sound 0` off and on with the same piece, a
sound over the music (both play) and `sound stop all` stopping both; a countdown starts, pauses (yellow), resets, shows a message, counts to a time, turns into
the clock and goes off, its message staying alone until an empty one takes it away; a screenshot never replaces a file unless `--replace`; every
screen touched is put back (Preview included, each section's switch too; on a real screen with a section in Preview, the pattern and timer checks are left out); and in demo mode a screenshot of each view. Also the CLI's own answers: `state` as a table,
`setting` with all and with one, `completions powershell` parses, no arguments prints the help, mistakes
in a command line end with exit code 2, an address outside the local network refused for `projector`.
In demo mode only: panic, `mask`, `clear`, a message that starts with a dash (after `--`), the media's
settings, the virtual screens by letter and by id, screenshots of a virtual screen, of all and as JPG,
`focus`, `maximize_across`, brightness and contrast, volume, mute, `cue`, `identify`, `window` (back at its size after the widget),
`profile load`, `reset queue`, Sync Settings, and last `restart` and `quit`. Then go through
the sections below for what they can't reach.

### Where testing stands (runs of 2026-11-25, build 65f7ca6)
Both scripts passed every check: demo 31 of 31, real 29 of 29 (one screen duplicating
another, so the real run had a single desktop to test on). The logs had no errors; the only
warning was the screenshot that must not replace a file (expected). Seen in the
screenshots: the grid is 1 px and even, the outline and color bars are right, the
countdown is centred.

Found and fixed since: the clock's message was missing from `screenshot` (the screen showed
it; the check only read the state), a missing-character box in Settings → Shortcuts
("Widget ↔ Full Window"), and "Â·" in the report's heading.

**Still only by hand** (nothing automated reaches these): the six "Checks by eye" in
`results.md` (crossfades, video, the soundboard, fades on a projector and in a screen
recording, 100 / 125 / 150 % scaling, Find My Mouse and shortcuts with another app in
front), the new items just below, and the lists after them. On a PC with a single desktop,
the audience check and anything across two screens (sending windows, mouse between
screens, Identify side by side) need a second extended screen.

### New in v0.3.0 (test these first)

#### v0.4.10: whole sounds, the update row, the layout (built, not yet tried on Windows)

- [ ] **Whole sounds**: with sound on a display's speakers (HDMI or DisplayPort) or a USB or
      Bluetooth output, wait a minute in silence, then press the ding: heard from its first
      strike (it may start a moment late). Again at once: at once, whole. The bells at a
      countdown's zero after minutes of quiet: whole.
- [ ] **Recorded**: `cargo test -p seraphim-win -- --ignored the_shipped_sounds_play_whole`
      plays the three shipped sounds and passes.
- [ ] **After an update**: `seraphim-cli state` answers from the updated copy, and its log
      has no "control pipe: not created".
- [ ] **Update row**: Settings → About with an update: one "vX is available" left of
      Update, the release page's button right of it. No changelog in the app: a click on the
      version opens its release on GitHub (all releases, in a development build).
- [ ] **Music popup**: hover Generative Chiptune: up to six pieces, a scroll bar past
      that; a click on another piece plays it, on the playing one pauses and plays on. Back
      repeatedly: stops (dimmed) at the oldest piece, never swinging between the last two.
      Its header's seed field takes digits only; type 1234 and Enter: that piece plays and
      joins the list. Settings → History → Waiting Music Kept at 6: the list keeps six.
      Instruments read in Title Case (Piano, Organ); tempos are common ones (84–126).
- [ ] **Cue popups**: hover the ding, the bells, the announcement, a short sound of yours:
      one row, its name at the left (cut in the middle when long), Replace (yours), Play and
      Stop at the right (Stop dimmed while silent); under a hairline, its keys
      (Ctrl+1 plays · Ctrl+Shift+1 stops). A playlist's popup reads next / back keys; the
      music's Ctrl+0 and Ctrl+Shift+0, and its pieces end in BPM.
- [ ] **Fades**: your own long sound fades in and, stopped, out; the ding, the bells, the
      announcement and a sound under 10 s start at once.
- [ ] **A sound by contents**: a sound file renamed to the wrong extension plays (no
      0xC00D36C4 warning in the debug report).
- [ ] **Layout**: the Inspector opens on the right from the canvas's top-right button; the
      panic button top left; Show tops the soundboard; the soundboard's volume level with the
      canvas's Mute. Tabular: the docked Show panel has no ×; the soundboard's Show closes it.
- [ ] **Panic with Shift**: Shift+click the panic button: the screens fade to black, the
      sound plays on; Shift+double-click: at once, sound untouched. Again with Shift:
      back, the sound as it was.
- [ ] **Selection**: select a display, close the Inspector: unselected; clicks on tiles
      select nothing. Its border over its neighbours'; its Show square opens the panel.
- [ ] **At start**: with fresh settings (or Inspector closed in the last run): the Show
      panel open docked on the primary display; the Inspector closed. Its header: the number
      as big as the tile's, the model and size under the name, both lines centred on it.
- [ ] **Rename**: Inspector → rename a display: while typing, the tabs and the rest stay put.
- [ ] **Show panel grid**: Start, the video's Mute and the bars' black / white end on the
      same right edge as the rows above; black / white flip their icon, no accent.
- [ ] **Settings**: the pages read Application and Interactive.
- [ ] **Off the screen**: Timer Live at 15:00, then Preview, then set 10:00: Clear clears
      the 10:00; Clear again takes the 15:00 off the screen. Switches read PREVIEW, LIVE.
- [ ] **Camera in Preview**: Media in Preview, pick a camera: its picture shows in Media
      and the Preview picture at once, no Play; Live puts it on the screen.

#### This branch: the soundboard's popup (built, not yet tried on Windows)

- [ ] **Opening**: hover button 0 or one of your own sounds: after a moment a popup opens to
      its left; move into it across the gap: it stays; move away: it closes. Sweep down the
      bar: no popups flash. Right-click: it stays until a click elsewhere or Esc (one Esc,
      not counted towards Esc twice). An empty slot shows a tip.
- [ ] **A playlist** of long files on button 5: the track before, the one playing (bold,
      the bars, elapsed / length and a moving bar) and the one after, each with its length;
      none before the first track; the list's total bottom right. Back, Next: the track
      before and after; Next dimmed on the last track (but with Loop on All it goes round).
      Play/Pause: pauses where it is (the button's bars stand still, the music comes back
      up), then plays on; a click on the button while paused plays on too. Stop: fades out.
- [ ] **Loop** bottom left: Off (grey) → this track (the repeat with a dot, accent) →
      the whole list (accent) → Off; a single file skips the whole list. On this track, the
      track plays again when it ends; on the whole list, the playlist starts again. Restart
      Seraphim: kept.
- [ ] **A long single file**: no rows before or after; Back starts it again; Next dimmed;
      no total. **A short one** (under 10 s): only its name and Replace. A stream: no
      length.
- [ ] **Header**: a long name is cut in the middle (`applause-long-versi…sounds.mp3`),
      the whole name on hover; Replace (circled +) at the right opens the file picker.
- [ ] **Waiting music**: three rows of four words (style · lead · chords · tempo), no
      lengths; Loop shown on and dimmed; Back plays the piece before (dimmed before a second
      piece); Next plays the piece that was shown as next.

#### Earlier on this branch: Preview, Panic, colours, deleted files (built, not yet tried on Windows)

- [ ] **Camera without mpv**: move mpv.exe away, restart; Show panel → Media → the camera menu lists the cameras; pick one: it shows on the screen (its own size; the size menu is off and says why). Camera off in Windows' privacy settings: a note, no crash.
- [ ] **Video in the Show panel**: play a video on a screen with the panel open: the Media picture plays along, close to in step (a few frames off at most); pause: it stops on the same frame; seek (← →): it follows. Settings → Show → Play Videos and Cameras in the Show Panel off: one still frame. Watch the processor in Task Manager with a 1080p and a 4K video; scroll the Media section out of view or close the panel: the load drops. A camera as the media: live in the Media picture, with and without mpv, in Preview and on a screen; the camera's light goes off when the media changes. The size menu marks the camera's own size with *; without mpv it reads Native, off.
- [ ] **Shortcuts**: Settings → Shortcuts: + adds a key (up to 3), a click on a key records a new one, × on hover takes one away, ↺ puts the defaults back; a key another action has is refused with its name. Change Undo to Ctrl+Alt+Z: it works, Ctrl+Z doesn't; the Undo button's tip shows the new key. `seraphim.keys.toml` appears beside `seraphim.conf.toml`; copy it to another PC: the same keys. Add `foo = ["Ctrl+Alt+F"]` to it and restart: ignored, gone after the next change. An older `seraphim.conf.toml` with Ctrl+Shift+I: Identify becomes Ctrl+Alt+Shift+I; Ctrl+Shift+I opens a browser's developer tools again.
- [ ] **Settings groups and updates**: the list reads About, Application, Appearance, Previews, Canvas, Interactive, Show, History, Setups, Mouse, Shortcuts, Debug; each heading's Reset resets only what's under it. About: Check for Updates Automatically and Update Channel sit just above Check for Updates. Pre-release with a beta published on GitHub: it's offered; back to Stable: it isn't. A shortcut another app has: yellow border, ⚠, and the reason in yellow under the action's name (no tooltip). A key that's refused (taken, fixed, no Ctrl or Alt): the reason in yellow under the name, and the input stays open with a yellow border until another key, Esc, or another section.
- [ ] **Volume width**: the canvas's, the soundboard's and the Show panel's volume keep their width going 99 % ↔ 100 %.
- [ ] **Show panel**: Preview off by default (Preview picture crossed out); the
      split-screen button left of Preview turns it on (accent while on); Preview green, Live red; each section's Preview | Live
      on its title row; no empty strip on the panel's right side.
- [ ] **Show panel's top row**: over the pictures, Blackout (the hexagon, icon only),
      FTB filling the rest of the left column, Clear All exactly as wide as the Live
      picture. Blackout does what the canvas's panic button does (red on both while on).
      FTB: a click fades this screen, a double-click switches at once, a right-click offers
      Black Out All Other Screens; red while black. Under the pictures Live fills its
      column.
- [ ] **Clear All**: a pattern Live, a mask Live with another waiting in Preview, a
      timer waiting, the mask's bars white, the screen black: Clear All empties every
      section, puts each in Preview, the bars back to black; the screen stays black.
      Dimmed with nothing to clear (tip says so). With Preview off it does the same, the
      sections staying Live and empty. A video stops.
- [ ] **Clear the Screen shortcut**: Settings → Shortcuts → Show Panel lists Clear the
      Screen with no keys; give it Ctrl+Alt+Shift+X: from another app it clears the Show
      panel's screen; Clear All's tip shows the keys.
- [ ] **Section Clear**: each section's button is the reset-alt icon with Preview on,
      "Clear" labelled with Preview off; tips say Clear.
- [ ] **Cameras from the CLI**: `seraphim-cli --format table cameras` lists this PC's
      cameras; `seraphim-cli media 1 camera <part of a name>` puts that camera Live on
      screen 1, and `cameras` then marks it (in use); a name two cameras share is refused
      naming both; `media 1 camera nothing` exits 3. With one camera, `media 1 camera`
      (no name) shows it; with several, it's refused, naming them.
- [ ] **CLI reset**: with a change in the Queue, a pattern waiting in Preview and a
      screen blacked out, `seraphim-cli reset` empties the Queue (`state` shows
      `queued: 0`), throws the pattern away and lifts the blackout; `reset blackouts`
      lifts only blackouts (the panic button's too, its sound back). With Seraphim closed,
      `reset` says it isn't running and starts nothing.
- [ ] **CLI starts Seraphim**: with Seraphim closed, `seraphim-cli panic on` starts it in
      the tray (no window, no widget, no Show panel) and the screens go black; with it
      already running, the command doesn't start a second one or bring its window forward.
      With it closed, `seraphim-cli panic off` says it isn't running and starts nothing;
      `seraphim-cli --start panic off` starts it.
- [ ] **Panic button**: the filled warning hexagon; a click blacks out and mutes (fading), again brings both
      back; muted before, it stays muted. On: solid red, as Mute.
- [ ] **Interactive**: a click on a preview brings the window forward and leaves the
      pointer where it is; right-click → Move Pointer Here moves it to that spot (scaled
      and rotated screens too), above the window's menu (none over the bare desktop).
- [ ] **Inspector warnings**: a duplicate on another card, with another refresh rate or
      shape: a yellow sign beside Duplicate, the reasons in its tooltip. A YCbCr signal:
      the sign beside Color.
- [ ] **Colours**: Settings → Appearance: Accent Custom with its colour, Preview
      Color and Live Color, each with Reset; they change at once everywhere.
- [ ] **Deleted files**: with a pattern and a timer on a screen, delete `seraphim.show.toml`
      from the data folder: within two seconds the screens clear (a blackout stays) and
      nothing crashes. Delete `seraphim.conf.toml`: settings go back to defaults. Both files
      come back at the next change.

#### The rest of the v0.3.0 plan (built, not yet tried on Windows)
- [ ] **Accent**: cyan everywhere; Settings → Appearance → Accent Color: Windows shows
      Windows' own accent (Settings → Personalization → Colors).
- [ ] **Menus**: every dropdown as wide as its longest item (the sound output menu too).
- [ ] **Tiles**: joined pair with a gap: a gap between the tiles; an overlap: they
      overlap. Touching tiles: one border between them. The mark before a title is a
      circle (a disk in a circle for audience); double-click: audience; hold: primary;
      a click on the number selects. A blacked-out tile: black outline and number box.
      The square right of the eye shows the pattern / picture / timer; a click opens the
      Show panel. Overlays see-through (Settings → Previews → Overlays on Previews:
      Opaque makes them solid); Pointer in Previews: Larger draws the arrow over the
      tile at its real size.
- [ ] **Eyes**: a click fades, a double-click switches at once; the panic button too.
- [ ] **Windows on previews**: a window across two displays is outlined on both; its
      menu has Always on Top (and one Maximize or Restore); a double-click maximizes it
      without bringing it forward; dragged onto Seraphim's display it lands behind
      Seraphim (Seraphim maximized there: in front, not maximized).
- [ ] **Show button** at the top of the soundboard opens the Show panel, in both views.
- [ ] **Bottom bar**: Queue + Apply as wide as the Inspector, above it; with no profile:
      Manage Setups. Keep-or-revert: Revert first, Enter reverts.
- [ ] **Ended during the countdown**: Apply a new resolution, then end seraphim.exe in Task
      Manager before the countdown runs out. Start Seraphim: the earlier setup is staged, with
      a line saying why, and Apply puts it back. Again, but restart the PC instead: the earlier
      layout and resolution are back by themselves.
- [ ] **Keep lasts**: Apply, Keep: no flicker on Keep, and the setup is still there after a restart.
- [ ] **Audio**: the volume is a field in the same type (drag it left or right, or click
      to type) on the canvas, the soundboard and a video, with no menu; Mute fades out,
      unmute fades back in to the level before.
- [ ] **Soundboard**: Ctrl+1 … 9; a 12th file (`12 …`) adds buttons up to it plus one
      empty; digits show only while Ctrl is held; an empty slot asks for a file.
- [ ] **Fades**: a pattern or picture fades in on an empty screen and out when taken off
      (a video too: check it plays normally once in).
- [ ] **Table**: number first, mark, preview (with overlays), eye, square; the name is
      edited in place; sideways scroll on a narrow window.
- [ ] **Identify**: labels with model, size, port, card, mode, color; red for audience;
      Esc ends it.
- [ ] **Settings**: Reset Defaults under the sections asks twice; Check for Updates in
      About; the version in the title bar opens About;
      Start with Windows starts in the tray (sign out and in); CPU / RAM after the frame rate.
- [ ] **Profiles**: save with an audience screen, unmark it, load: marked again.
- [ ] **Countdown**: digits in Segoe UI Bold, smooth edges; none moves as they change;
      the colon and overtime's + centered on the digits' height; with Heads Up and Time's
      Up both on, the front bell hides the one behind (bells 1.3× the earlier size).
- [ ] **Video volume**: play a video with sound (Mute off). The % field beside Mute: 50 %
      quieter, 150 % and 200 % louder than the file (with mpv), each change fading over the
      Fade Time, no clicks; dragging the field follows smoothly. Without mpv (Windows'
      player) 150 % plays as 100 %. Restart: the level is kept.
- [ ] **No mpv controls**: with mpv, move the mouse over a playing video, click it, press
      keys and the keyboard's media keys: no controls bar, seek bar, text or stats appear;
      Space and ← → still do Seraphim's play / pause and seek.
- [ ] **Overlap Desktop** (two projectors joined side by side, Overlap set, e.g. 10 %):
      Inspector → Mode → Overlap Desktop on. A window across the seam: the overlap strip
      shows on both projectors and lines up on the wall; moving or playing video in it
      stays smooth (say if it lags or stutters, and the projectors' refresh rate). The
      right projector's far strip shows nothing of the desktop. Maximize across the pair:
      the window stops short of that strip. Seraphim's own pattern / clock on the pair
      still covers it. Toggle off: the plain desktop again. Note where the pointer and
      clicks land on the right projector (expected: the overlap's width off).
- [ ] **Gap** (two displays with frames, joined side by side): Gap 40 px (or measure
      your frames): a Grid pattern's diagonal carries straight across the two
      frames; turn it up and down until it does. Setting Overlap clears Gap and back.
      Virtual Desktop with a gap: a window across the seam lines up across the frames; the
      right display's last strip is black.
- [ ] **Interactive tip**: turn Interactive on: the tip shows in the middle of the canvas
      for about three seconds, then fades; nothing in the corners is covered.

- [ ] **Blackout wins** (K1): on a screen, start a pattern, a timer and a video, then
      black it out. Click the screen and press ← → and Space there: the black stays on
      top. Turn the blackout off: everything under it shows again.
- [ ] **Fade-out over Seraphim** (K3): put Seraphim's window on a screen, black it out,
      then hold the eye to fade it back: Seraphim stays visible the whole time, no black
      flash over it.
- [ ] **Masks over the taskbar** (I2): a mask on the screen with the taskbar; click
      another app, then the taskbar, then the Start button: within a second the mask's
      bar is over the taskbar again (say if it stays under).
- [ ] **Fit / Cover** (H7): a wide picture as media on a 16:9 screen; switch Tile,
      Stretch, Fit and Cover. The large picture in the Show panel, the tile and the
      screen agree each time; Fit shows bars, Cover crops. The % size does the same in
      all three. Same with a video (screen only).
- [ ] **Video on the tile** (H8): load a video from the Show panel and show it as
      media: the tile's preview shows it playing. Pause: the still stays. Media off: the
      desktop again. (Screen sharing apps now see the video too; say if that's unwanted.)
- [ ] **Patterns pane** (F6): docked and floating, scroll to the end: the last row of
      patterns and their names show whole, with room under them.
- [ ] **Previews toggle** (B11): switch Preview off and on: the displays stay exactly
      where they were (labels move inside the tiles and back).
- [ ] **Duplicate audience** (Q10): with a duplicate, double-click its floating number
      to mark it as audience: red border; again: it's unmarked. Say if it can't be.
- [ ] **Sounds folder**: beside seraphim.exe, `assets\sounds\` has `01_ding.wav`,
      `02_bells.wav`, `03_announcement.wav` (from the zip). Listen to each: a ding, the
      call bell ringing once (at the ding's pitch), the announcement chime. Rename one
      to `02 my bell.wav`: still button 2. Copy any MP3 in as `01_gong.mp3` and delete
      `01_ding.wav`: within two seconds the first button plays the gong (and a
      countdown's Heads Up rings it). Delete `02_bells.wav`: its button is empty.
      Drop a sound on button 5: `05_<name>` appears in `%APPDATA%\Seraphim\assets\sounds\`
      (spaces made dashes), not beside the app; drop another on it: the first moves to
      `replaced\` there. Put your own `02_x.wav` there: button 2 plays it instead of the
      bell, and the shipped `02_bells.wav` is untouched.
- [ ] **File contents**: copy a PNG over `assets\patterns\03_white.svg`: within two
      seconds White's tile in the Show panel has an orange outline, its tip says it's a
      PNG inside, and a screen showing White is black. Rename a JPEG to `clip.mp4` and
      choose it as media: nothing plays and the Show panel says it's a JPEG inside;
      rename a video to `still.png`: likewise ("isn't a picture"); a text file renamed
      `.png`: "its contents aren't a picture or video Seraphim knows".
- [ ] **Your own patterns**: copy any SVG into `assets\patterns\` as `07_test-card.svg`:
      within two seconds the Show panel lists "test card" after ChArUco, with its
      preview; ← → on a screen goes ChArUco → test card → Sync; `seraphim-cli pattern 1
      07` shows it. A PNG renamed `08_x.svg`: an orange outline, as for the shipped ones.
- [ ] **All but this one**: right-click screen 2's eye → Black Out All Other Screens: every
      other screen fades to black, 2 stays; right-click again → Show All Other Screens.
- [ ] **Recent media keys**: with three pictures used before, point at a tile and press
      Alt+2: the picture before the current one shows on that screen, Live; Alt+1 the
      current one. With a pattern showing, Alt+0: the pattern goes (None).
- [ ] **Stopwatch**: type 0 in the Timer field and Set, then Start: it counts up from
      00:00; Pause holds it (yellow), +1 adds a minute, −5 never goes below 00:00, Reset
      goes back to 00:00. No orange, no bells. While it runs the button says Lap and
      the field can't be typed in; press Lap three times: `1:53 / 1:50 / 1:52` style
      laps above the count, newest first (on the tile too); Reset clears them; Pause:
      the button is Clear again. The mode button goes Timer → Clock →
      Stopwatch → Timer (Home over a tile too).
- [ ] **CLI sounds and timers**: `seraphim-cli sound 1` plays the ding, `sound 4 stop`
      fades button 4, `sound stop all` stops any (the music too); `sound 50` with no file there exits 3.
      `timer 1 15` starts 15 minutes, `timer 1 18:30` counts to 18:30, `timer 1 0` (or
      `stopwatch`) a stopwatch. `sound 4 loop on`: button 4 shows its loop circle.
      `media 1 2`: the media before the current one on screen 1; `media 1 off`. `blackout
      others 2`: every screen but 2 fades to black. `sync offset -0.05`: the green ghost
      at −0.05. `state` lists `sounds` (playing, looping), `music` (playing, seed) and
      `sync_offset_ms`. `sound 0` starts the music, again stops it; `sound 0 play`,
      `sound 0 stop`; `sound 0 shuffle` fades across to a new piece (the seed in `state`
      changes); `sound 0 loop` exits 2.
- [ ] **Waiting music (button 0)**: the top button, the `partition--auto` icon (no loop
      circle), "0" by it while Ctrl is held. Click it (or Ctrl+0): music fades in over about
      2 s, the button shows the moving bars; its popup's current row names the seed on hover. Ctrl+1 (the
      ding) while it plays: the music drops quickly and comes back over a second, never
      stops. Ctrl+0 again: it fades out over 2 s. Start it again: the same piece (also after a
      restart of Seraphim). Hold the button half a second, or Shift+click it: a new piece
      fades across, the popup's rows move up one, and letting go doesn't stop it.
- [ ] **Loop by hand**: hold one of your own sound buttons half a second, or Shift+click
      it: the loop circle appears and it doesn't play; again: the circle goes. A quick
      click still plays. The built-in three only play. Ctrl+Shift+0
      stops it and any sound. The soundboard's volume sets its level as it plays. Settings
      → Debug names the seed; `seraphim.exe --music-seed <that seed>` plays the same piece.
      Unplug the speakers while it plays: the button gets an orange outline, nothing else
      stops. Listen for a minute or two: no clicks, crackles or dropouts, and no peak
      louder than the ding.
- [ ] **Loop**: right-click button 2 (the bells): no menu or popup. Hold button 5 (or Shift+click): a
      dimmed circle round its icon. Play it: the bars move in
      the accent color inside an accent circle, and it starts again when it ends;
      Ctrl+Shift+5 (or Ctrl+Shift+0) fades it out. Restart Seraphim: still looping. A looping
      playlist goes back to its first entry after its last.
- [ ] **Playlists**: make `walk-in.m3u` listing three sound files (one by a relative path,
      one with `#EXTINF:-1,Title`) and drop it on button 5: a music icon; Ctrl+5 plays the
      first, Ctrl+5 again the second, Ctrl+Shift+5 back to the first; left alone, each
      plays on into the next and stops after the last; the popup shows what plays. Ctrl+Shift+0
      fades it out over a second. A playlist with an internet radio address: Ctrl+N
      plays it (or the next stream), Ctrl+Shift+N stops it; pull the network: the button
      gets an orange outline and its tip says the stream stopped, nothing else stops.
      Rename a picture to `06_bad.m3u` and press Ctrl+6: orange outline, "isn't a
      playlist"; an empty `07_empty.m3u`: "nothing to play". Ctrl+Shift+1 while the ding
      plays: it fades out.
- [ ] **Patterns**: the Show panel lists OFF, Sync, Grid, Color Bars, White, Black,
      Gray 50 %, ChArUco; ← → on a screen goes through them in that order (the
      script checks the bars, ChArUco and names). The Grid is a framing chart
      whose squares stay square on any screen shape (16:9, 16:10, 5:4), the grid filling
      the sides, with a thin white line round the screen's edge behind it. The
      ChArUco pattern: a chessboard of about the Grid's squares (whole pixels, the board
      in the middle, the top-left square black) with a marker in each white square, no
      text. OpenCV's `CharucoDetector` (`DICT_4X4_1000`, the board's size, square and
      marker lengths, ids from its first) finds every corner. On two or more extended
      screens each shows other markers (an equal share of the 1000 each, left to right);
      a duplicate shows its source's. `seraphim-cli pattern 1 checkerboard` shows it too.
      On a joined pair with an overlap, the black-to-white ramp runs across the overlap.
- [ ] **Patterns folder**: `assets\patterns\` has `01_grid.svg`, `02_color-bars.svg`,
      `03_white.svg`, `04_black.svg`, `05_gray-50.svg`. Edit `03_white.svg`'s fill to `#ff8800`:
      within two seconds its tile in the Show panel turns orange, and a screen showing
      White redraws orange. Delete it: the tile and the screen show black (Seraphim
      writes nothing back).
- [ ] **Countdown shortcut clash**: Settings → Shortcuts, set Start / Pause to Ctrl+Shift+I
      (Identify's): it's refused with "already used"; Identify still works.
- [ ] **CLI timer without a clock**: `seraphim-cli timer 2 pause` on a screen with no
      countdown says so and exits non-zero; with one, it pauses.
- [ ] **Drop target**: with the pointer last over tile 1, drag a picture from Explorer
      over tile 3: tile 3 lights up, and dropping shows it there. A sound dropped on a
      particular empty soundboard slot lands in that slot.
- [ ] **Image in ← →**: open a Grid pattern on a screen, then choose a picture in the
      Show panel; in the screen's window ← → reaches Image. With no picture, it
      skips Image.
- [ ] **Quick pause**: pause a video for a while, play it a few seconds, pause again:
      it stays at the second pause; Play goes on from there.
- [ ] **Seraphim on its tile** (B12): previews on, Hide from Screen Captures off: the
      tile under Seraphim's window shows a plain box with its outline and ꙮ, not the
      window. Turn Hide from Screen Captures on: what's under the window, with the outline
      and ꙮ over it.
- [ ] **Fade Time** (O6): Settings → Show: Fade Time's description wraps short of its
      dropdown, nothing under it; other rows look as before.

### New since 65f7ca6 (test these first)
Easiest on a PC where one screen duplicates another (Win+P → Duplicate). Don't press
Apply for these (see "Apply" below for that).
- [ ] **Duplicate set to extend**: select the duplicate (its header above the source),
      Inspector → Duplicate → None. Its tile appears beside the others with the source's
      picture **dimmed** (greyer than a blackout's black), and clicking or dragging windows
      on that preview does nothing; the header and specs still move it. Duplicate back to
      the source: the tile folds back into a header, no dimming left anywhere.
- [ ] **Identify while staged**: with the duplicate still set to None, click Identify. Its
      label reads "Extends here after Apply" with a map under it: every screen that would
      extend, numbered, its own place in the accent colour, in the same arrangement as the
      canvas. The source's label is as before (no map). Click again: all gone.
- [ ] **Camera and links** (mpv beside Seraphim; yt-dlp for links): the camera menu lists
      your cameras; pick one, put Media Live: its picture on the screen (and the tile).
      No Camera: back to the picture. Paste a YouTube link, Enter: it plays; it's in the
      recent row with a video icon. Without mpv both are off and say why; without yt-dlp
      the link field says so.
- [ ] **Sync**: Sync on a projector with sound through its speakers: a dial marked 0 … 9
      (tenths) with hundredths ticks, the hand turning once a second; at 0 the middle
      flashes white and a beep plays. Film it with a phone: in the frame where the beep
      is heard, read the hand (say how many hundredths, and the setup). Press Space
      when you hear the beep: a red ghost of the hand stays where you saw it; Space
      again moves it (only one); its reading shows in the middle (+0.12 when late).
      ↑ three times: a green ghost at +0.03 with its value, and the beep comes that
      much later; ↓ back to 0: the green ghost goes. Restart: the offset is kept. Through the computer's own speakers with a laptop
      screen, the ghost should sit within a few hundredths of 0. Two Sync screens flash
      together, with one beep. Change the pattern: no beep left playing.
- [ ] **Copy**: Settings → Debug's Copy, then paste in Notepad: the report. Select a few
      lines in its text, right-click → Copy: only those lines; Select All, then Ctrl+C.
      The Inspector's Copy (settings, specs) pastes too. Ctrl+C / Ctrl+V in a text field.
- [ ] **Resize grip**: dots in the main window's bottom-right corner (and the widget's):
      drag them to resize both ways; the cursor turns diagonal over them.
- [ ] **Checkerboard**: starts at the top-left corner with A1 (light); every square shows
      its name, the ones cut by the right and bottom edges partly.
- [ ] **Pattern tiles**: four across the Show panel's width, as wide as the media's
      recent tiles.
- [ ] **Show panel layout**: float it: no Windows title bar, a thin line round it; drag
      its title row (the name, the number, the empty space; not ▾ or the buttons) to move
      it, also to another display; its top and bottom edges make it taller or shorter, not
      wider. The taskbar still names it (the timer first while one runs). The buttons all
      fit (Mute and the volume, the size field, the mask color). Its own × in the title
      row closes it. Docked in the Layout view, no ×: the canvas's Show button
      (lit while it's open) or Esc closes it; docked in the Table view, the panel's
      own ×. The title row reads number, ★, name, ▾ … Pin, Float; under it Blackout, FTB and Clear All. Under the
      pictures, the split-screen toggle, the screen's Preview and Live. Each
      section's name (TIMER, MEDIA, MASKS, PATTERNS) has its narrower Preview | Live and
      Clear (the reset-alt arrow) on the right of the same row. A line runs under the header; the
      sections scroll right under it, down to the window's bottom edge with no gap. The
      ▾ beside the display's name is centered on the line. Pin it, then Ctrl+W (widget):
      the panel stays up and pinned. With a blackout or pattern on Seraphim's screen, the
      floating panel stays above it.
- [ ] **Preview / Live**: with nothing set, a section's Live half is greyed and can't be
      clicked (Timer, Media, Masks, Patterns; the top row too). Clear (the arrow right of
      each switch) clears the section and puts it in Preview. Switching the Timer or a
      mask between Preview and Live fades it in and out over the Fade Time. The rings
      sit level with their labels. A section in Preview: the chosen pattern, picture or
      mask shape has a dashed border, with no second border inside or outside it.
- [ ] **Double-click to Live**: double-click a pattern, a mask shape, a recent picture
      or the big picture, or Set (with 5 typed): it's chosen and its section goes Live at
      once. A single click acts after a short pause (as before, but never also on a
      double-click).
- [ ] **Blackout over the timer**: a video as media with a countdown over it, Live; black
      out that screen: the countdown goes black too (it was left above the black).
- [ ] **Masks row**: the four shapes as wide as their labels, the custom field filling the
      rest; each shape's tip says what it's for; a shape the screen already has is greyed
      and its tip says why. Nowhere does an empty tip pop up.
- [ ] **Media**: a video as media: the big picture shows its frame (with the play mark
      over it), sharp and in its own shape (not blurred or stretched), not only an
      icon. The name has the size on its right (1920 × 1080, not 1088); the
      recent pictures' tips give the name and size. Tile is greyed for a video. R is a
      drag-or-type field like S (the size, labelled S): drag it (the angle applies when
      let go), double-click for 0°, or type
      45 and Enter: the picture turns 45° on the screen, the tile and the panel (black
      corners on the screen); −90 gives 270°. The X label sits level with its field. The
      volume is as wide as the canvas's, with its ▾.
- [ ] **Camera size**: the ▾ right of the camera: Camera's own, 3840 × 2160 … 640 × 480;
      pick 1280 × 720 with a camera showing: it opens again at that size. A size the
      camera can't send: it doesn't show (pick Camera's own).
- [ ] **Download a link** (mpv and yt-dlp): paste a YouTube link, click the download
      arrow: it plays at once, "Downloading 1 video…" shows; when done the file is in
      `images\` and joins the recent pictures (what plays doesn't change).
- [ ] **Black out all others from the Show panel**: right-click Black in the panel's title
      row: the same menu as the eye's, only as wide as its words (the eye's too).
- [ ] **The screen's square** (tile header and Inspector header): nothing on the
      screen: no fill (the canvas or Inspector shows through), two thin grey corners, top right and bottom left, no cross. A
      timer, clock or stopwatch Live: its icon, white, almost filling the square. A
      pattern or picture: as before. The Patterns section's None tile keeps its cross.
- [ ] **Tile header**: the ☐ / ★ mark's top is level with the number square's top (as in
      the Inspector); the title is centered on the mark.
- [ ] **Timer Set / Clear**: type 5, Set: the field greys out and counts down, Set reads
      Clear; Clear: the timer leaves the screen and the field is empty to type again.
      Heads Up on: at the warning the ding rings; Time's Up on: the bell at zero.
- [ ] **Media rotation**: a landscape picture as media, R: type 90, Enter: it stands
      upright on the screen, the tile and the panel's picture, fitted to its new shape;
      type 0: back. A video with mpv turns too (Windows' player doesn't; the tooltip says
      so). Restart: the turn is kept.
- [ ] **Media offset**: a picture as media, X 200: it moves right on the screen, the
      tile and the panel's picture; Y −100: up; double-click either: centred. The same
      with a video (mpv and Windows' player), and paused for 30 s (the still keeps it).
- [ ] **Live and Preview marks**: in the Show panel, choose Grid (Patterns Live): its tile
      has a red outline. Put Patterns in Preview (or Shift+Space over the section): the
      outline turns dashed cyan, the tile's number on the
      canvas gets a cyan dot (tooltip: what's waiting) and the Inspector's pattern square
      a dashed outline. Live again: all back. The same for a mask and a picture.
- [ ] **Countdown marks**: Heads Up and Time's Up on, a 3-minute countdown: the bell and
      the bell with a dot above the digits, small, the second over the first and a little
      right of it (on the tile too); at 2:00 orange, the bell gone, the other orange;
      past zero (Overtime) both gone. Pause: digits, marks and PAUSED yellow.
- [ ] **Message alone**: Clear the timer with a message showing: the message stays, in
      the middle of the screen (and the tile); Hide takes it away. A 1-minute countdown turns orange at 0:30, a 2-minute one at 1:00.
- [ ] **Timer keys**: pointer over a tile, then over the Show panel: Insert (cursor in the
      Timer field), type 5, Enter (sets and starts), Page Up (pauses), Home (Clock,
      again: Timer), End and Page Down (Time's Up and Heads Up flip in the panel), Delete
      (fades to black; again: back).
- [ ] **Timer keys on the screen**: click the screen showing a countdown (its window takes
      the keyboard): Space / Enter / Page Up start and pause it, Ctrl+Enter resets, ← −1 min,
      → +1, ↑ +10, ↓ −5, Home, End, Page Down and Delete as over the tile. With a pattern
      over it, ← → still step the patterns.
- [ ] **Timer fades**: Clear the timer, or Hide the message, when nothing else is on the
      screen: it fades out over the Fade Time instead of vanishing.
- [ ] **Show panel**: open it, select other displays: it follows; ▾ in its title bar
      picks another display (and selects it). Floating, Pin keeps it above other windows;
      unpinned, other windows can cover it; docked, there's no Pin. The content has the
      same room left and right (the scroll bar in the right margin). Scrolling the
      sections leaves the header (title bar with Black, the Preview and Live pictures,
      the switch) in place. The header's Preview takes every section off the screen (the tile
      too, and the Live picture), Live puts them back and lights; Live again: all back in
      Preview; each section's own Preview | Live switch does the same for it alone; editing a
      staged section (a new pattern, a mask) doesn't show it until it's Live. Black fades
      the screen to black and back. Timer: −1 +1 −5 +10 change the countdown; Heads Up,
      Time's Up and Overtime / Fade Out (one button, Overtime by default) ring and act at
      the warning and at zero; a staged timer doesn't ring. Media: File… and the folder
      above the picture; Stop is outlined; the volume, then Mute (red when muted, moving
      levels while a video plays with sound); clicking a playing video's picture pauses
      it. Masks: the presets and your own shape the same width; the contrast button turns the bars white and back. `seraphim-cli pattern` and
      `timer` put their section Live.
- [ ] **No crash while displays change**: with Seraphim open, Win+P → Duplicate, then
      Extend, then unplug and replug a display (and, in an Apply build, Apply a duplicate
      turned into extend): Seraphim stays open; no crash report at the next start.
- [ ] **What wins**: black out a screen, then start a countdown, show media, then a
      pattern on it: it stays black. Blackout off: the pattern shows, over the countdown
      and media; a mask (2.39:1) added after doesn't cover the pattern. Pattern off: the
      countdown and media with the mask bars.
- [ ] **Sync swatch**: a white edge on all four sides of the screen; in the Show panel
      (and on the tile) the Sync swatch's hand turns once a second, its middle flashing
      at the top.
- [ ] **Clock message**: a countdown with a message: the message stays steady (no
      flicker as the seconds change, over a video too), about two thirds the digits'
      height; a long one (a full sentence) gets smaller to fit, not cut off. The
      display's tile and the widget show the message too.
- [ ] **Checkerboard swatch**: the Show panel's Checkerboard swatch shows its squares in
      the two grays.
- [ ] **Borderless**: right-click a window on a preview → Borderless: the menu item says
      just "Borderless"; open the menu again: icon and text purple. Hover that window in
      the preview: a purple outline (others stay blue). Borderless again: back to normal.
- [ ] **Bell**: the soundboard's bell (Ctrl+1) is short, about two seconds, with no long
      hum after it.
- [ ] **Inspector layout**: Settings starts with MODE (Duplicate, Join With), then ROLE,
      CONNECTION, DISPLAY (Resolution, Native Mode, Refresh Rate, Orientation, Scale).
- [ ] **Shortcuts**: Settings → Shortcuts reads "Widget ↔ Full Window" with a real arrow
      (no box); the log has no "No font has" line.
- [ ] **Exe details**: right-click `seraphim.exe` and `seraphim-cli.exe` → Properties →
      Details: product "Seraphim", the same file and product version on both (as
      `seraphim-cli --version`), a description, copyright, language English (United
      States); `seraphim-cli.exe` shows the ꙮ icon in Explorer.

### Joined displays (new; needs two displays side by side with the same height)
Two identical displays or projectors next to each other (or one above the other, the same
width). Demo mode has a pair, drawn (two projectors, 192 px of overlap). Nothing here changes Windows' display settings.
- [ ] **Join**: select one, Inspector → Mode → Join With lists only the display touching
      it (others don't fit: say if one you expected is missing); pick it. A dashed seam shows
      between them, with no label. The bottom bar says the profile has
      unsaved changes; Save keeps the join; quitting asks first. Restart: still joined.
      Join With → None splits; load the saved profile: joined again.
- [ ] **Windows**: a window on either half, right-click → Maximize (or double-click it on
      the preview): it covers both screens, not the taskbar; again: back where it was.
      Right-click a joined display's number → Bring All Windows Here: windows from other
      displays land on the pair; Minimize All / Restore All take both halves.
- [ ] **Maximize across** (Settings → Application → Maximize across Joined Displays, on): on
      either half, maximize Notepad, a browser and File Explorer with their own button, a
      double-click on the title bar and Win+Up: each covers both halves, no strip of it on
      the display beside the pair. Its own Restore: back at its old place and size, also
      when it came from another display (Win+Shift+arrow, or maximized after a drag).
      Minimize and bring it back: across again. F11 in the browser: say what it does. Drag
      its title bar down: it comes off as usual. A window run as administrator stays on one
      half. Off: Windows' own maximize, one half. With Overlap Desktop on, it stops at the
      picture's far edge, and nothing is lost in the strip.
      With a window across both, move or resize the taskbar, then unplug one half and plug it
      back in: across again each time.
- [ ] **One picture**: Color Bars, Grid on one half: both halves show their
      part of one picture, lines meeting at the seam. A countdown with a message: one
      clock centred across both, the message under it; the tiles and widget show each
      half. A 2.39:1 mask: bars across both. A picture as media: one picture across both.
      Changing any of these from the other half's Show panel changes both.
- [ ] **Overlap** (projectors that blend): Overlap 10 % (or the px field): the picture
      narrows, the strip at the seam shows on both projectors. Checkerboard: the squares
      line up across the seam, their corner in the middle of the pair, and a black-to-white
      ramp runs across the overlap on both projectors. `seraphim-cli screenshot` of each
      half shows its share, the ramp on both.
- [ ] **Fade** (with an Overlap): one projector in standby over PJLink, or its display asleep:
      on the canvas the other's picture fades out over the overlap, also when Windows no longer
      lists the one that's off. Both on: no fade. The screens themselves never change.
- [ ] **Seam Line**: on: a dashed white/black line on both screens at the seam, above a
      pattern, under a blackout; off: gone. Not in screenshots or screen recordings.
      With an overlap: two lines on each screen, at the overlap's two edges; on the
      projected picture both pairs fall on the same two places (the canvas tiles show
      the same two).
- [ ] **Out of line**: move one display (Windows Settings, or in an Apply build) so they no
      longer touch: each shows its own picture again; Join With still shows the partner
      so you can split. Unplug one: the other carries on alone; plug it back: joined.
- [ ] Not yet across a join: video (each screen plays it whole) and Sync (each screen
      its own).

### Apply (Apply builds only; never tried on real displays)
Before you start: note your setup (Windows Settings → Display: each screen's resolution,
refresh, scale, orientation, arrangement, duplicates), close anything important, and have
Win+P at hand. If a screen goes dark and doesn't come back, wait 15 s (it reverts), or press
Win+P → PC screen only, or Win+Ctrl+Shift+B (restarts the graphics driver). Send the log
(`%LOCALAPPDATA%\Seraphim\logs`) after each surprise.
- [ ] **No Apply-off hint**: Apply's tooltip is "Apply the staged changes…", not "Applying
      is switched off".
- [ ] **One small change first**: move a non-primary screen a little, Apply: it moves, the
      Keep dialog counts down from 15 s; wait it out: it goes back by itself. Again, Keep:
      it stays; History lists it with the time.
- [ ] **Revert**: Apply, then Revert at once: back as it was. Esc in the dialog reverts too.
- [ ] **Each kind of change**, one at a time, Kept then undone from History: refresh rate,
      resolution (a smaller one, then native), orientation (portrait and back), scale
      (Windows Settings → Display shows the same %), primary display, HDR on / off on an
      HDR screen.
- [ ] **Duplicate and extend**: duplicate one screen onto another, Apply: both show the same
      desktop; the canvas folds it into a header. Then Duplicate → None (its tile shows
      dimmed until Apply), Apply: it extends where the tile was; Identify after shows its
      own number on it.
- [ ] **Audience screen**: mark a screen as audience, stage a change to it, Apply: Seraphim
      asks first ("Change an audience screen?").
- [ ] **Windows follow**: windows on a screen that moves stay on it; nothing ends up off
      every screen.
- [ ] **Quit during the countdown**: Apply, then quit Seraphim before answering: the old
      setup comes back.
- [ ] **Profiles**: save a profile, change the setup, load it, Apply: the saved setup comes
      back. Unplug and replug a display of the active profile: the profile's setup is
      applied by itself (no countdown) and History lists it, so Undo can take it back.
- [ ] **Refusals**: something Windows won't take (a duplicate across two graphics cards, if
      you have two): an error says why, and nothing changes.
- [ ] **Brightness and contrast** (DDC/CI displays): the Inspector's sliders change the
      display (its own menu agrees); a laptop screen or TV says "Not available".

### New in v0.2.0 (test these first)
What changed for v0.2.0 , in rough order of risk. Each item says
where in the rest of the checklist its details are.
- [ ] **Z-order** (*Window and toolbar*): the full window is never above other apps; Pin
      in the widget keeps the widget on top. Black out a display, click another app on it:
      the app comes above the blackout; click Seraphim: it's above the blackout again.
      Same with a test pattern and a mask. Seraphim is never stuck behind its own overlay.
- [ ] **Screenshots**: Win+Shift+S, Snipping Tool and Print Screen include Seraphim; the
      tile shows a solid marker where Seraphim is (no endless mirror). Settings → Window
      & Tray → Hide from Screen Captures leaves it out again (and the tile outlines it).
      Blackouts, patterns and masks never appear in screenshots.
- [ ] **Staging** (*Editing*): rotate a display to portrait and back without applying:
      nothing staged, the neighbour back where it was. A smaller resolution on the left
      display: the right one moves left and still touches.
- [ ] **Undo / Redo**: each staged edit (drag, mode, rotation, Discard) undoes and redoes
      with the buttons and Ctrl+Z / Ctrl+Y; past them, Undo stages the last applied change.
      History shows "Not applied yet" and a dated divider per apply.
- [ ] **Window menu** (*Interactive mode*): right-click a window on a preview: front, back,
      Maximize / Restore, F11, Shift+F5 (try PowerPoint), Ctrl+L, Minimize, Close. The box
      makes it the double-click action for that app; it's remembered after a restart. An
      app run as administrator has the keystrokes greyed out. Send a window to a display
      with another scale: same size on screen, comes to the front; moved within a display
      it stays where it is in the stack.
- [ ] **Windows menu**: right-click a display's number, title or subtitle: Bring All Windows Here, Minimize
      All, Restore All (restores minimized windows on that display), the window list.
- [ ] **Video**: choose an MP4 in the Show panel's Media section and click its tile:
      it plays on the screen, looping and muted. Without mpv: Windows plays it (the log
      says "playing with Windows"); a WebM or MKV without its codec extension says it
      can't play, once. With `mpv.exe` on PATH: mpv plays both ("playing with mpv"), no
      mpv window or console appears, and the pointer stays hidden. Try each fit and the
      % size, Loop off (stops on its last frame; Play starts it over), Mute off, Play /
      Pause in the window and Space on the screen (both agree), ← → and Shift+← →, Esc.
      Clicking the video never takes the keys away. A countdown with a message on the
      same screen shows over the video, ticks each second, and isn't in screenshots. Drop a video on a tile: it plays
      there, covering. Closing Seraphim leaves no mpv.exe running.
- [ ] **Pictures and animation**: choose a HEIC or AVIF (with the HEIF/AV1 extension
      installed), a TIFF and a big camera RAW: each shows, the window never stalls while
      it loads. An animated GIF, WebP and APNG loop at their own speed on two screens,
      in step. A PNG with see-through parts shows black there.
- [ ] **Crossfades**: switch pattern to pattern and picture to picture on a screen: each
      crossfades over the Fade Time (Settings); the clock ticking and a mask changing
      don't fade. Switching quickly mid-fade carries on from what shows. Sync cuts.
- [ ] **Typed countdowns**: pointer over a tile, type 15 (a hint follows the pointer),
      Enter: a 15-minute countdown starts there. 1830 Enter counts to 18:30; 2460 is
      refused; Backspace and Esc work; moving off the tiles drops what was typed. Same
      in the Clock section's field, which also takes 9:30.
- [ ] **mpv found**: mpv.exe beside Seraphim, then in a folder `mpv-x86_64-…` next to
      Seraphim's folder: the log says "playing with mpv" each time.
- [ ] **Long pause**: pause a video 30 s: the frame stays, memory drops (Task Manager:
      mpv.exe gone). Play (button or Space) carries on from the same spot.
- [ ] **Audio** (*Audio*): mute button: equalizer while playing (stops within half a
      second of silence), speaker when quiet, solid red when muted or at 0 %; unmuting at
      0 % goes to 10 % (button and the Mute key). The volume menu fades over the Fade
      Time. Dragging the slider while muted unmutes. In `--demo`, every audio control
      works.
- [ ] **Show panel**: click a swatch. Move it; select other displays (it follows). Clock: the time with a blinking colon. Countdown 2 min: orange
      at once, red + after zero. Countdown 15 min: orange at 5:00. Until 24:00 near
      midnight. A message under the numbers doesn't move them. Masks: 16:9 on a 16:10
      screen leaves bars, click through them. Patterns: click again to take one away;
      ← → still cycle on the screen; Esc closes and clears the screen.
- [ ] **Audience**: double-click a number: red border and a people mark; the Table
      column agrees. The panic button (top left of the canvas) blacks out only the audience
      screens; Ctrl+Alt+Shift+B does the same from another app. Ctrl+Alt+Shift+K blacks out the
      screen under the pointer. Settings → History → Ask Before Moving a Window onto an
      Audience Screen asks when a window is dropped there.
- [ ] **Fades**: hold an eye for a second (the ring fills): the screen fades to black over
      the Fade Time; again to fade back.
- [ ] **Restart**: with a countdown running, a mask and a blackout, quit and start again:
      all back, the countdown carried on.
- [ ] **seraphim-cli control** (the scripts cover blackout, patterns, timers, screenshots
      and the error codes): `seraphim-cli timer audience start 5m` on an audience screen,
      `seraphim-cli profile load <a saved profile>`; from another user's session it must
      not reach yours.
- [ ] **Find My Mouse** (*Find My Mouse*): shake works by default; Double-Tap Ctrl
      Left/Right/Off works together with shake; the ring is a circle with a crosshair.
- [ ] **Frame rate**: "30 fps adaptive" by default; a still screen's preview drops (Debug's
      FPS line falls), and picks up at once when something moves.
- [ ] **Widget**: buttons never cover previews; the FPS menu; the resize grip; Esc twice
      switches widget ↔ full window; the widget's own outline on its previews. It opens
      small (about 420 points wide), from a maximized window too, and at the size it was
      left the next time.
- [ ] **Settings**: About first, with Check for Updates; the title bar's version
      number opens it. Large section titles with a line; the nav's top border.
- [ ] **Identify**: nickname and model beside the number, and a border round each screen.
- [ ] **Tray menu**: Widget Mode, Minimize, Settings….
- [ ] **Look** (needs eyes on Windows): the pale rectangles behind toolbar icons, lines in
      the canvas grid, the Inspector's tab shift and the Motion pattern's glitch, reported
      before v0.2.0, are still to be checked; the grid lines should be gone.

### Changed by pull request #3
The rest of the checklist covers everything; these are the parts changed by pull
request #3, in rough order of risk.
- [ ] **Previews** (*Previews*): live and clean while typing, during a video, dragging
      windows; the cursor leaves no trails; anything odd clears within 2 s. CPU and memory
      in Task Manager next to an older build if you have one.
- [ ] **Hot-plug** (*Displays*): unplug and replug a display; previews come back (none
      frozen), blackouts stay on their own display, the active profile's layout comes back
      staged.
- [ ] **Audio** (*Audio*): changes from the Windows flyout show at once; volume keys with
      Seraphim in front step 1 % and Windows' flyout doesn't show; with another app in
      front they work as usual; a Bluetooth headset reconnecting keeps working.
- [ ] **Profiles** (*Profiles*): the "unsaved changes" warning, the save prompt on quit,
      two-click Delete, Manage Profiles from the profile button.
- [ ] **Canvas** (*Canvas*): displays touch; labels above, below or inside; duplicates.
- [ ] **Toolbar, inspector, Table** (*Window and toolbar*, *Table editing*): crisp icons,
      nothing overlapping, aligned values and dropdown arrows.
- [ ] **Scale** (*Editing*): the dropdown in the inspector and Table view lists the
      same steps as Windows Settings → Display → Scale; a profile with another scale
      shows as unsaved changes. Stage a lower resolution: the list shortens to what
      Windows offers there (compare after applying), and a bigger staged scale goes back.
- [ ] **Send a window** (*Interactive mode*): drag a window from one preview onto another
      tile; right-click a tile → Bring All Windows Here. Also in the widget.
- [ ] **Sync pattern** (*Test patterns*): the rate matches the display's refresh, the
      hand moves smoothly, missed frames stay near 0 when nothing else is busy.
- [ ] **Docks and dongles** (*Displays*): a display on a USB dock (DisplayLink), a
      USB-C / Thunderbolt dock or a DisplayPort-to-HDMI adapter is named in
      Specs → Connection → Through. The number box is square for all of them. Note what each
      of yours shows.
- [ ] **Mouse between screens** (*Find My Mouse*): with two displays offset (one lower,
      or a smaller one beside a bigger one) and Settings → Shortcuts → Mouse Between
      Screens on Carry across, push the pointer sideways past the end of the shorter
      edge: it lands on the other display's nearest point. With wrap, off the outer edges
      it comes back on the far side. Off: Windows' usual stop. Dragging a window across
      works too; games and remote desktop aren't disturbed.
- [ ] **Start with Windows** (*Settings window*) and **the download** (*Demo mode*).

### Window and toolbar
- [ ] Window opens centred the first time, with rounded corners and no Windows title bar.
- [ ] Drag the toolbar's empty area to move; double-click it to maximize / restore.
- [ ] Resize from every edge and corner.
- [ ] Layout ↔ Table (button and Ctrl+T); Preview (Ctrl+P); Interactive (Ctrl+I, only
      toggles); fps menu; Inspector (Ctrl+J); Show panel (Ctrl+B).
- [ ] In Table, Interactive and fps are hidden; only Preview follows, while it's shown.
- [ ] Table's Inspector: its button above Mute, or Ctrl+J, opens it for the selected row; Queue,
      Discard and Apply line up with it. Closed at first, and remembered apart from Layout's:
      closing it in Table leaves Layout's open, and the other way round, after a restart too.
- [ ] Table's small layout (bottom left): the selected display in the accent, disconnected and
      planned ones dashed, queued moves shown. A click selects a display and scrolls to its row
      (make the window short), clear of the box; a double-click goes to Layout; clicks on the
      box never reach the row under it. Scrolled to the end, + Add Planned Display is in the clear.
- [ ] Table's last row, + Add Planned Display: queues a 24″ Full HD display right of the others and
      selects it; Undo takes it out, Apply saves it. With no setup loaded, today's displays are saved as
      one first.
- [ ] The Inspector's toggle sits at the top of the soundboard column, centred, with a
      short line under it; the sound buttons start below the line and scroll under it.
      The toolbar has the window buttons alone at its right end.
- [ ] Narrow the window: button labels collapse to icons before anything overlaps (the
      buttons never run under the window buttons); widen it and the labels come back.
- [ ] Icons look sharp at 100 %, 125 % and 150 % scaling (not soft or blurry).
- [ ] The version label sits on the SERAPHIM wordmark's baseline.
- [ ] While the session has logged problems, a yellow dot is on the gear, which then
      opens Settings → Debug.
- [ ] Quit and reopen: size, position, view and toggles are restored
      (on another display too, and with mixed scaling if you have it).

### Tray and close button
- [ ] Tray icon is there; left-click restores; right-click → Open Seraphim / Exit.
- [ ] Far-right button (widget icon) hides the window to the tray (stand-in until widget
      mode); the tray brings it back. Exit from the tray quits while hidden.
- [ ] Settings → Application → Close Button = Quit: the toolbar shows widget │ – ☐ ×,
      and × quits.

### Displays (M1)
- [ ] Every display appears with the right number, model, brand, size, port and graphics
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
- [ ] Previews and blackouts after hot-plug: black out a display, unplug another one (so
      Windows renumbers the displays), plug it back: the blackout stays on the same
      display, and every preview is live again (none frozen).
- [ ] Hot-plug: unplug / plug a display, change resolution, scale, orientation or HDR in
      Windows Settings, or switch Win+P modes — Seraphim updates within about a second.

### Canvas
- [ ] Displays touch on the canvas exactly as in Windows (no gaps between rows). Each
      tile's header and spec lines sit above / below it where there's room, else beside
      it (right, then left), else inside the tile on a dark band. Nothing overlaps.
- [ ] Numbers are centred in their boxes; the ☐ / ★ is centred on the name.
- [ ] The subtitle's baseline sits on the number box's bottom edge.
- [ ] Duplicates: a card by their source's labels, with no line to it; in Physical units the
      duplicate's real size shows as a dashed outline over its source.
- [ ] Interactive on: one line "Drag to move / Click to focus / Double-Click to maximize"
      top-left, fading out after 5 s; it comes back only when Interactive is switched on
      again.
- [ ] "AUDIO" label left of the slider. With the output on a display whose EDID says it has
      no audio, the cable, arrow and mute button turn orange, and the mute tip says why.

### Previews (M2)
- [ ] Each tile shows its live screen at the chosen fps; Preview off shows specs inside the boxes.
- [ ] No yellow capture border (Windows may ask once to allow borderless capture).
- [ ] Seraphim's own window shows in its display's preview as an outline with ꙮ (black or
      white depending on the background), not as itself.
- [ ] An HDR display's preview is recognisable (colours may look a little flat and
      highlights may clip: previews are 8-bit on purpose).
- [ ] Previews follow changes cleanly: type in a window, play a video, drag a window
      around. No stale patches or trails; anything odd clears within 2 s.
- [ ] Settings → Previews: background rule (focus another app: previews slow to 1 fps or
      pause), pause when minimized, quality, mouse cursor.
- [ ] Table thumbnails update about once a second.
- [ ] CPU / GPU use in Task Manager stays reasonable at 30 fps; note the numbers, and
      Seraphim's memory (Details tab, "Memory (active private working set)").
- [ ] On a laptop with two GPUs: Task Manager's "GPU engine" column shows Seraphim on the
      integrated GPU (GPU 0), and the discrete GPU isn't woken by it.

### Duplicating (read-only)
- [ ] Win+P → Duplicate (or duplicate one display in Windows Settings): the duplicate
      shows as a bordered header above its source, or under its labels, with no line to it;
      it reads "Duplicates N"; Table's Duplicate column
      shows N; Identify shows both numbers side by side. In Physical units the
      duplicate's real size is a dashed outline over its source.

### Audio
- [ ] Dragging or typing the volume, and the arrow keys (Shift for 10 %) change Windows' volume;
      the Windows flyout, and the volume keys while another app is in front, update
      Seraphim at once.
- [ ] With Seraphim in front, the keyboard's Volume Up / Down move its volume 1 % (Shift:
      10 %) and unmute, Mute toggles mute, and Windows' volume flyout doesn't show. With
      another app in front, the keys work as usual.
- [ ] Mute greys the slider and menu, makes the link dashed.
- [ ] Output menu lists displays with speakers under Displays (with their number) and
      other devices under Other Devices; picking one switches Windows' default output.
- [ ] With a display as output: a link runs from that tile (arrowhead) to the mute button,
      accent when that display is selected. With another device: a round badge above mute,
      bars move while something plays, flat dots when silent.
- [ ] Laptop: the built-in speakers are under Other Devices, not the built-in screen.
- [ ] Table: Audio bar above the bottom bar, the panic button at its left (there without a sound
      output too, and in the narrowest window with both panels open); Sound column marks the output display and
      displays that have speakers.
- [ ] Bluetooth headphones show with the Bluetooth icon (if you have them).

### Profiles
- [ ] With no profiles: greyed "Profile" placeholder and Save. Save asks for a name; the
      file appears in `%APPDATA%\Seraphim\profiles\`.
- [ ] + (Save As) makes a second profile; the profile button's menu lists both.
- [ ] Status line: "matches profile" right after saving; "N unsaved changes" after changing
      something in Windows Settings; "N missing" with a display unplugged.
- [ ] Manage Profiles…: rename (Enter or click away), Save (the current setup into the
      selected profile), Duplicate, Delete, Save as New Profile, each display's Extend
      and position or Duplicate of, Import / Export (round-trip a bundle).
- [ ] Picking a profile **stages** its settings (Queue count goes up); nothing changes on
      screen.
- [ ] Manage Profiles: Delete turns red ("Click again to delete") for 3 s; a second click
      deletes the profile and its file, waiting turns it back. Duplicate, Import…, Export
      All… are labelled. The profile button always has its arrow and lists Manage Profiles….
- [ ] Status: with no profile saved, a yellow warning and "Unsaved setup"; after changing
      something in Windows Settings, "N unsaved changes". Quitting then (×, tray Exit, or
      from widget mode) asks to save: Save updates the profile (or asks for a name) and
      quits, Quit without saving quits, Cancel or Esc stays.
- [ ] Unplug a display that's in the active profile, move things around in Windows, plug it
      back in: the profile's layout comes back staged (applied at once in an Apply build).
      With your own staged edits, nothing is touched. Also on another port or cable.
- [ ] Two identical displays: each keeps its own nickname and profile position, also after
      swapping their cables.
- [ ] Planned displays: right-click two grid dots on a diagonal, then its display button; or
      Table → + Add Planned Display (24″ Full HD beside the others). Its Inspector has
      Physical Size and Match With; Match With lists only connected displays the setup
      doesn't have, and picking one queues it taking the planned one's place ("Matched"
      under its header until Apply or Save).
- [ ] Manage Setups, a setup with displays missing: the button beside "N displays in this
      setup aren't connected" takes them out, planned ones too; the selection clears if it
      was one of them.

### Nicknames, size, copy
- [ ] Text-wrap icon next to the name in the inspector: type a nickname, Enter saves; it
      shows on the canvas, in Table and in Copy; empty + Enter clears it.
- [ ] Physical Size: edit diagonal or width / height (they stay linked); the Physical
      canvas and pixel density follow; the reset icon goes back to EDID. Restart: kept.
- [ ] Specs Copy → Copy as Text / Copy as Markdown both paste sensibly.

### Test patterns
- [ ] Sync (in the pattern picker, or ← → on a pattern): the hand sweeping smoothly,
      digits under the dial with the display's refresh rate (60, 144…) and missed frames
      (amber when not zero). On a second display at a different rate, its own rate shows.
- [ ] Swatch at the top right of the inspector: pick a pattern; it fills that display
      (not shown in Seraphim's preview of it). ← → cycle, Esc closes.
- [ ] Image: Choose… a picture; Tile / Fit / Cover change how it's drawn; Folder opens
      `images\`.
- [ ] Identify's global shortcut works too.

### Editing (staged; Apply is in "Apply" above)
- [ ] Pixels canvas: drag a display; it snaps to touch the others, dashed accent guides
      show aligned edges and centres; it never overlaps. Settings → Canvas → Snap off:
      it still ends touching, without alignment.
- [ ] Release: the Queue count goes up and a dashed BEFORE outline shows where it was.
      Drag it back: the change disappears.
- [ ] Select a display, arrow keys nudge by 1 px, Shift+arrow by the Canvas step; it stays
      in contact (stops rather than detaching). Not while typing a nickname.
- [ ] Physical canvas: tiles can't be dragged.
- [ ] Inspector → Resolution lists the display's modes, largest first, "native" marked;
      Refresh Rate lists the rates for the chosen resolution (59.94 shows as 59.94).
      Compare with Windows Settings → Display → Advanced display.
- [ ] Orientation → Portrait: the tile turns tall at once, the preview turns with it,
      specs turn accent, BEFORE outline shows the old shape, neighbours stay touching.
- [ ] Duplicate → another display: the tile collapses to a floating header over that one.
      Back to None: it gets its tile again. A screen duplicating now and set to None shows
      its picture dimmed until Apply (it still copies its source).
- [ ] HDR switch (HDR displays only) stages HDR on / off. Scale offers the steps Windows allows for that display and stages the pick; a custom
      scale shows without a dropdown.
- [ ] Click ☐ next to a non-primary display's name: it shows ★, the old one ☐.
- [ ] Queue: lists each change ("Display 2 → Portrait"); × removes just that one; Apply
      reads Confirm while the list is open (still disabled); Esc or a click outside closes.
- [ ] Discard drops everything. Unplug a display with staged changes: they're dropped
      (logged), others stay.

### History (fills only in an Apply build)
- [ ] History button opens the list; empty says so. Esc or a click outside closes it.
- [ ] With entries (Apply build only): time, description, Undo → the old setup is staged
      and the Queue list opens. Ctrl+Z does the same for the newest.

### Table editing (staged only)
- [ ] Table: Resolution, Refresh, Orientation, HDR and Duplicate cells open menus; picking
      stages (Queue count, accent text). ☐ in the primary column stages primary.
- [ ] Table layout: compact rows; the blackout eye is the first column; the arrows of a
      column's dropdowns line up; a native resolution is bold; "—" is always grey; the
      search icon after the model sits on the text's baseline.
- [ ] Inspector: Resolution and Native Mode values line up on the left; a native
      resolution is bold; the Settings tab has Copy (text or Markdown, pastes sensibly,
      a duplicate names its source).
- [ ] Inspector and table agree on the staged values.

### DDC/CI (read-only)
- [ ] Inspector → Settings → Display: brightness and contrast meters match the display's
      own menu; Input shows the right input; hovering it lists the display's inputs.
- [ ] Change brightness with the display's buttons: Seraphim follows within ~10 s.
- [ ] Laptop screen / TV / dock: "Not available" with an explanation.
- [ ] Table brightness and contrast columns fill in. Settings → Debug → [DDC/CI] lists each.
- [ ] Nothing about the display changes (Seraphim only reads).
- [ ] **The guard** (nothing crashes in this test). Quit Seraphim. In its data folder make
      `ddc-reading-1.txt` with three lines: `1000 10 1`, your display's model as Settings →
      Debug has it without the dash (`DELA1D2`), `end`; end the last line with Enter. Start
      Seraphim: the Inspector says DDC/CI is turned off for that display and why, the file is
      gone and `seraphim.ddc.toml` lists the model. `seraphim-cli displays --ddc` leaves it
      out. Turn On Again: the sliders are back, after a restart of Seraphim too.
- [ ] While the values are first read, quit Seraphim, then restart the PC: nothing is
      turned off. The same with a Windows restart while Seraphim runs, and with Ctrl+C
      during `seraphim-cli displays --ddc`.
- [ ] Let the displays sleep and wake them: brightness and the inputs are still there, and
      right within about ten seconds.
- [ ] Load a setup with its brightness saved, change the brightness, then unplug that
      display for ten seconds and plug it in: the setup's brightness is back once it answers.
- [ ] Two displays with different brightness: load a setup that swaps their places and has
      a brightness for each, and Apply. Each gets its own.

### Widget mode
- [ ] Widget button (close slot) → small window of previews, no taskbar button, near where
      the window's bottom-right was. Previews run even with Preview off.
- [ ] Hover: Interactive, Pin and back-to-full-window buttons; Pin keeps it on top.
- [ ] Drag to move, resize from edges; double-click → full window at its old size and place
      (maximized again if it was). Tray left-click also returns.
- [ ] Global shortcut (Ctrl+Alt+W) toggles; in the window Ctrl+W toggles and Ctrl+Shift+W quits; works from the tray too.
- [ ] Interactive on (the cursor button at the top left on hover): hover a window in a
      preview to outline it, click to focus, drag to move (onto another tile: sent there),
      double-click to maximize. Dragging the background still moves the widget.
- [ ] Pointer away from the widget: no shadow, no border, no line along its top, square
      corners; hovered, they come back. The same after Pin on and off, a drag, a resize, and
      with Transparent Until Hovered on (restart first): the desktop shows between the tiles,
      and as the pointer leaves the background goes at once, never square-cornered first (leave by
      the top edge too). Back in the full window: border, shadow, rounded corners, resizing and Maximize as before.
- [ ] A display under another (Windows' display settings): its number, eye and Show square are
      below its tile, not on the one above. Touching tiles' borders don't overlap, a red
      (audience) one is whole on all sides.
- [ ] A setup's projector that's off: Power On in the middle of its tile turns it on, then
      the tile counts the time. A display put in Standby (Inspector) that still answers has it
      too, on a tile with only its border. Double-clicking Power On doesn't leave the widget.
- [ ] The widget at the top of a screen, the pointer pushed against the screen's top edge over
      it: its frame and buttons don't flicker, and go once the pointer leaves.
- [ ] Quit from widget mode, restart: the full window's size and place are restored.

### Shortcuts
- [ ] Settings → Shortcuts: click a global key cap, press e.g. Ctrl+Alt+K: it's taken and
      works at once. Esc cancels (Settings stays open). A bare key or Shift+key is refused,
      as is one that's already used (e.g. Ctrl+T). ↺ restores the default.

### Find My Mouse
- [ ] Settings → Shortcuts → Find My Mouse is on, with Left Ctrl twice. Tap Left Ctrl twice
      quickly (from any app): a ring appears on the preview where the pointer is
      (canvas, widget and Table thumbnails). Click anywhere, or press any key: it goes.
- [ ] Show it again and move the mouse: the ring follows; it fades about a second after you
      stop. Moving again while it fades brings it back.
- [ ] Ctrl+C / Ctrl+V, holding Ctrl, or two slow taps don't show it. Right Ctrl twice does
      nothing until Right Ctrl is chosen; then only Right Ctrl works.
- [ ] Choose Shaking the mouse: a quick left-right shake shows it; a fast straight move
      doesn't. At 600 px it shows easily, at 3600 px only with a big shake.
- [ ] Hide Seraphim to the tray (or minimize it), tap Ctrl twice: a ring appears around the
      real pointer and follows it; a click or key ends it, or it fades after you stop
      moving. With On the Screen → Never, nothing appears while hidden. It never shows in
      Seraphim's own previews.
- [ ] Settings → Mouse → On the Screen reads Always (an older settings file that said
      When Seraphim Is Hidden is moved to Always once). With Seraphim in front, tap Ctrl
      twice: a ring round the real pointer too, as well as on the previews.
- [ ] A key set in Settings → Shortcuts → Find My Mouse shows the same ring; with the
      feature off it does nothing.
- [ ] Turn it off: nothing shows it.
- [ ] The big arrow (on the screen and on the previews) and Settings → Previews → Pointer
      in Previews → Larger's arrow take your pointer's colours (Settings → Accessibility
      → Mouse pointer and touch: White, Black, a custom colour); an inverted pointer gives
      black edged in white. A change shows on the previews within two seconds.
- [ ] Larger pointer on a tile, with a pattern, the clock or media on that screen: its
      edge is the Preview colour while the pointer is over the output window (the
      audience doesn't see it), the Live colour over a blackout, a mask bar or Seraphim's
      own window (they do). With nothing on the screen, its own colours.
- [ ] With a blackout or pattern up, Find My Mouse's on-screen arrow stays on top of
      them (it used to go under after a second).
- [ ] Known limit: keys and clicks in an elevated (administrator) window don't reach
      Seraphim's hooks, so they neither show nor dismiss the ring there.

### Usage readout and one instance
- [ ] Settings → Debug → Show Seraphim's CPU and Memory Use (off by default). Top right of
      the canvas, two lines: "CPU 03%" over "RAM 12%" (always two digits); in Table, at the left of the audio bar
      (bottom left without one). Hover: tooltip with MB. Compare with Task Manager (CPU is a
      share of all cores, as in its Processes tab). The Debug report lists it under [Window]
      either way.
- [ ] Start `seraphim.exe` again while it runs (also from the tray-hidden and widget
      states): no second copy; the running one comes to the front as the full window.
      `seraphim.exe --demo` still opens beside it.

### Update check
- [ ] Settings → About → Check for Updates Automatically is on. Debug → [Update check] says what the
      last check found (with no public release yet: "no published release" or an HTTP
      error, which is fine). Turn it off: Debug says "off".
- [ ] (Once a newer release exists) a "•" follows the version in the header; clicking the
      version shows the new version with Update and a release-page button.

### Video player
- [ ] Settings → Show → Video Player: with mpv beside Seraphim it reads Auto (mpv), and the
      mpv row says where it was found, with its folder and Open Folder. Move mpv away, then
      open the Video Player dropdown (or reopen Settings): it reads Auto (Windows), the mpv
      row says "Not found" with Get mpv, and the mpv choice reads "mpv (not found)"
      (picked: yellow note, Windows' player plays). Put it back and open the dropdown:
      found again, a playing video moves to mpv. Settings never stutters while open.
- [ ] Without mpv, start Seraphim, then put mpv in place: choosing a video, a link or a
      camera, or bringing the Show panel's Media section into view (opening the panel, or
      scrolling to Media), or coming back to Seraphim with Settings open, finds it (the link
      field opens up; a video just started moves to mpv). With mpv found, none of these
      look again.
- [ ] Soundboard → Choose a file, and the Show panel's Media → Choose: while the file
      dialog is open, the main window and the Show panel still respond (buttons, Live,
      the timer), and the dialog stays above them, a pinned Seraphim too. Pick a file: it
      lands where asked. Click Choose again while the dialog is open: the dialog comes
      forward (one dialog at a time). Choose a sound for a button while a dropped sound is
      still copying onto it: the button says so.
- [ ] Windows picked with mpv installed: a playing video restarts in Windows' player;
      the Show panel's link field and camera size say they need mpv and that Windows is
      picked. Debug → [Video player] says the choice, where mpv is (no path) and the player.

### Updater (needs two published releases; run the older one from a writable folder)
- [ ] Update: the button counts up the download in %, then says Install and Restart, with
      "Downloaded and checked…" under it. Nothing in Seraphim's folder changed except a
      new `update\` folder.
- [ ] Install and Restart: the window goes, the new version opens within a few seconds,
      with the same settings, profile and show; the old copy and its tray icon go.
      `update\previous\` holds the old exe; your own files in the folder (sounds,
      patterns, a portable `data\`, mpv) are untouched. Settings → About: Previous
      Version, "Updated to …", Go Back to ….
- [ ] Go Back: the old version opens; its About offers the update again.
- [ ] No crash report or "didn't close normally" note after either restart.
- [ ] From a read-only folder (e.g. under Program Files): Update says the folder can't be
      written to. Offline: "The download failed".
- [ ] A development build (no release tag) shows no Update button, only the page link.

### Demo mode
- [ ] The download is one folder: no zip inside, no `.sha256` inside; licences in
      `licenses\`. README.txt starts with "ꙮ SERAPHIM", then the project page, version,
      "built" and the date, and the build; it has a HOW TO USE section.
- [ ] Double-click `seraphim.exe--demo.bat` in the unpacked download (same as `seraphim.exe --demo`): OPERATOR, EPSON L and EPSON R joined, OPERATOR and CONFIDENCE (with a timer) under the middle of them, BACKSTAGE dashed under CONFIDENCE, REMOTE under OPERATOR, and at the right A, FOYER, and TABLET, dashed; both projectors red (audience); the ꙮ all in the Live color; no Main Display switch on A; everything
      clickable; nothing on your real screens changes (Identify and patterns do nothing).
- [ ] EPSON R starts off, dashed, with the disconnected icon for its number: the canvas's grid shows through it, with Power On in its middle, and EPSON L's
      picture fades out over the overlap. Inspector → Mode → Fade off: no fade; on again.
      Click Power On: a count for 6 s, then both pictures whole. PJLink tab → Copy: its name, serial number, address and hours as Markdown; not there on a display with no projector. Standby: off again.
- [ ] Show panel → Media: Bunny.png (the face, close up) and Burrow.mp4 are in the first places. The video on a
      display plays on the canvas, and Pause stops it there.
- [ ] Drag the video player from the main display to a projector and double-click it (Interactive
      on): its film fills both projectors, no taskbar, and shows on the foyer's screen and, under
      the timer, the speaker's. Again: back as it was. The same on the main display.

### Blackout
- [ ] Eye on a canvas header (or inspector, table, widget): that display goes black; clicks
      pass through to what's under it; its preview shows the content dimmed.
- [ ] Seraphim stays above the black. Black out the display Seraphim is on: Minimize is
      disabled (tooltip says why).
- [ ] Open Task Manager: all blackouts disappear and the eyes say they're paused; close it:
      they come back. Quit Seraphim: none remain. Change the display's resolution: the
      blackout follows.

### Interactive mode
- [ ] Drag a window from one preview onto another display's tile: it lands where you drop
      it, scaled to the same share of that screen, fully on it; a maximized window ends
      up maximized there. Dragging within one preview still just moves it.
- [ ] Right-click a tile → Bring All Windows Here: windows from the other displays move
      there at their relative places (administrator windows stay put).
- [ ] Interactive on (Layout, Preview on): a one-line tip top-left that fades after 5 s. Hover a window in a preview:
      accent outline + title. Click: it comes to the front. Double-click: maximize/restore.
- [ ] Drag a window within a preview and onto another display's preview: an outline follows;
      release moves it there. A maximized window ends up maximized on the new display.
- [ ] An admin window (e.g. an elevated terminal): tooltip says Seraphim can't move it.
- [ ] The display tile itself still drags by its header.

### Media per screen, Sync Settings, camera effects, disconnect delay
- [ ] Two screens, a picture Live on the first: open the second in the Show panel, pick a
      video, change its fit, volume and pause. The first doesn't change; going back to it,
      the panel shows its own picture and settings.
- [ ] Space on a screen's video pauses that screen's only. Restart: each screen has its own
      media back.
- [ ] Sync Settings (right of Send Next to Live) on: the other screens match at once, then follow the
      timer, media, masks and patterns, and Live. A blackout stays one screen's. Off: they
      stay as they are, each set on its own again.
- [ ] Sync Settings on: quit, connect another display, start: it matches the display last
      edited.
- [ ] `seraphim-cli media 2 1` changes screen 2 only.
- [ ] A camera with Windows Studio Effects (a PC with an NPU): the Effects button lists
      them, several can be on, the picture shows them (with mpv and Windows' player), and
      they go back to what they were when the camera stops.
- [ ] Pull a display's cable and put it back within 3 s: its tile stays, dashed; after 3 s
      without it the layout closes up. Settings → Debug lists both with their times.
- [ ] The same within 3 s with a scale or resolution staged for it, not applied: it's
      staged again.
- [ ] The pinned widget, Transparent Until Hovered: drag the floating Show panel over it.
      The panel stays solid and above it, also after clicking the widget.
- [ ] In cm / in, the displays are as big as in px, and dragging one shows snap guides.
- [ ] Match a new display with a planned one, change its resolution: a dot after the label.

### Settings window
- [ ] Gear opens it; the left list jumps to sections and follows scrolling.
- [ ] Close and reopen (and restart the app): it opens at the last section.
- [ ] Changes save at once (watch `seraphim.conf.toml`); Reset Defaults restores them.
- [ ] Start with Windows adds / removes `Seraphim.lnk` in the Startup folder (Win+R,
      `shell:startup`) without asking for administrator rights; it's listed in Task
      Manager → Startup apps, and Seraphim starts after signing out and back in.
- [ ] Open Folder opens `%APPDATA%\Seraphim`.
- [ ] Debug shows a full report; the copy button copies it. Check it has no user or
      computer name (paths start `%USERPROFILE%` / `%APPDATA%`), no display serial (EDID
      bytes 12–15 are 00), no device paths or endpoint ids; warnings and errors listed.

- [ ] Windows → Accessibility → Text size at 150% and 225%: the whole UI grows (as far as the
      display has room), live and after a restart; test patterns and screen output don't change.
      Back at 100% it's as before. The window keeps its size across restarts.
- [ ] With Text size raised: Settings, Devices, the floating Show panel, the widget and
      right-click menus open in their places, whole; About's buttons are inside Settings.
- [ ] Display scaling 175% on a 1366×768 display: Settings fits it.
- [ ] With Settings open, minimize Seraphim, hide it to the tray, switch to the widget: Settings
      keeps its height.

### Problems indicator
- [ ] On a clean start, no dot on the gear. Cause a warning (e.g. set a global
      shortcut another app owns, or start with a garbage `seraphim.conf.toml`): a yellow
      dot appears on the gear's corner (Layout and Table); its tooltip counts errors
      and warnings; clicking it opens Settings at Debug, which lists them.

### Robustness
- [ ] Quit, put garbage in `seraphim.conf.toml`, start: defaults are used, the file is renamed
      to `seraphim.conf.toml.bad`, and the log says so.
- [ ] Put `fps = 24` or `revert_seconds = 3` in it: values are corrected and logged.
- [ ] Portable mode: create an empty file named `portable` next to `seraphim.exe`
      (`target\debug\`); settings and logs go to a `data\` folder there.
- [ ] Release build: `cargo build --release -p seraphim-app`, run
      `target\release\seraphim.exe` — no console window; the exe has the ꙮ icon.
