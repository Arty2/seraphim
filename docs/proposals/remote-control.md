# Remote control of the Show panel

| Status | Designed |
|---|---|
| Size | Large (new crate, web app, phases R1–R6) |
| Depends on | The typed operations enum (PLAN.md M9 step 3) |
| Related | [virtual-screens.md](virtual-screens.md) (shares the server, state and clock offset) |
| Mockups | [`design/mockups/show.html`](../../design/mockups/show.html) |

Not scheduled. The app's own Show panel work is in
[plan-show-panel.md](../plan-show-panel.md).

A phone, tablet or laptop on the same network runs the Show panel and the soundboard from
a web page that Seraphim serves itself. Nothing here is built yet. The designs are in
[`design/mockups/show.html`](../../design/mockups/show.html) (render them with
`node design/mockups/show-render.js <folder>`; the PNGs aren't kept in the repository).
The look of today's app is taken from the CI screenshots (`seraphim.exe --screenshots`),
not from the older mockups.

Acari's remote pad (github.com/Arty2/acari, `app/js/pad.js`, `remote.js`) is the model
for how a remote behaves: a picture of the screen on top, the controls under it, a
dashed frame and the timer kept going when the link drops, a list of who is connected,
and flashing a device to tell which is which. Acari connects peer to peer through
outside services; Seraphim doesn't. The PC is the server and the devices reach it
directly on the local network, so no discovery, signalling or relay is needed.

## Decided

1. **A server inside Seraphim, std only.** HTTP/1.1 over `std::net::TcpListener`, written
   by hand, in a new crate `seraphim-remote` that builds and tests on Linux. No HTTP, TLS
   or WebSocket crates (the `deny.toml` rule stays). State goes to a device as
   **Server-Sent Events** (`GET /events`, one long response); a button is a `POST`
   with a small JSON body. Plain HTTP on the local network only.
2. **Off whenever Seraphim starts.** It is switched on under **Devices** in the Show
   panel's title bar, and stops when switched off or when Seraphim quits.
3. **A 4-digit PIN each time.** Chosen at random when the server starts and shown under
   Devices (New PIN makes another and drops every device). A page that loads asks for it;
   nothing is remembered on the device beyond that page's session.
4. **Feature parity with the Show panel and the soundboard**, in a simpler look (see the
   table below). Where something can't work from another device, the table says so.
5. **Files: Seraphim's own folders, links and cameras.** A device can choose from the
   recent media and browse Seraphim's media, sounds and patterns folders, play a video
   link and pick a camera. No uploads from the device, and no access to the rest of the
   PC's disk.
6. **The soundboard stays at the main window's right edge**, as today (see
   plan-show-panel.md). On the remote its buttons carry no labels, as on the PC.
7. **No video streaming.** The pictures are drawn on the device from the screen's state:
   the timer to the second, a still for media, patterns and the desktop, and badges for
   what moves (a video playing, a camera). Streaming can come later.

## The screens (show.html)

| `?s=` | What |
|---|---|
| `devices` | Devices (a button in the Show panel's title row): on/off, the address, a QR code, the PIN, the devices connected (flash, disconnect) |
| `phone-pin` | The page before the PIN, and after three wrong ones |
| `phone` | Phone: Timer, and Media with a video Live |
| `phone-more` | Phone: Masks & Patterns, and the soundboard |
| `phone-files` | Phone: choosing media from Seraphim's folders; a link or a camera |
| `tablet` | Tablet, landscape: pictures │ sections │ sounds |
| `states` | What a picture shows in each case, and with the connection lost |

On a phone the screen's pictures and its Preview | Live switch stay on top. The four
tabs underneath are Timer, Media, Masks & Patterns and Sounds. A red dot on a tab means
that section is Live. On a tablet held sideways, and on a laptop, the layout follows the
docked panel instead: pictures on the left, the sections in the middle and the sounds on
the right. A device chooses its screen itself, and that doesn't change the selection on
the PC.

## Parity with the Show panel

| On the PC | On the remote |
|---|---|
| Screen picker ▾ | Same (all screens; the device keeps its own choice) |
| Pin, Dock / Float, Close | — (these are the PC window's own controls) |
| Preview and Live pictures | Drawn on the device (see "Pictures") |
| Preview \| Live for the screen; Black | Same. A long press on Black covers every other screen (the eye's right-click) |
| Each section's Preview \| Live, Reset | Same |
| Timer: typed length or time, Set (Enter twice), Clear | Same; Enter on the device's keyboard works as on the PC |
| Reset, Timer / Clock / Stopwatch, Start / Pause, Lap | Same |
| −1 +1 −5 +10; Heads Up, Time's Up, Overtime | Same |
| Message, recent messages ▾, Send / Hide | Same |
| Media: Choose… | **Folders** (Seraphim's media folder) and Recent |
| Media: drop a file | — (add files on the PC; they show up under Folders) |
| Show in Folder | — (it would open Explorer on the PC) |
| Play / Pause, Loop, Mute, seeking with ← → | Same; seeking with −10 s / +10 s buttons |
| Fit, size %, X / Y offset, rotation | Same, as buttons and number fields |
| Camera and camera size; a link; Download | Same (they need mpv on the PC, as there) |
| Masks: presets, a shape of your own, white | Same |
| Patterns: built-in and your own (07–99); Sync's ↑ / ↓ offset | Same |
| Keys over the panel (Insert, Page Up, Home, End, Delete, Shift+Space…) | The same keys on a device with a keyboard (tablet or laptop) |
| Soundboard: play, stop, Loop, back one in a playlist, Stop All (Ctrl+0), volume | Tap: play / stop; hold: Play, Loop, Stop, Back; Stop All; volume |
| Soundboard: Replace…, a file dropped on a slot | Replace from Seraphim's sounds folder; no drop |
| Devices (server, PIN, who's connected) | — (on the PC only, deliberately) |

## Pictures

- **The timer is exact.** The device gets the screen's `Clock` (mode, `ends_at`,
  `paused_at`, total, laps), its message and the flags, never a rendered picture. It
  draws the face itself, a second at a time, from the PC's clock: on connecting, and
  then every minute, it measures the offset between its clock and the PC's (several
  round trips, keeping the one with the shortest delay, as NTP does). The face logic
  (`show::Face`: digits, `+`, band, PAUSED) is ported to the page, and core writes test
  vectors (`clock + now → face`) that the page's tests must match, so the two can't
  drift apart.
- **Media is a still** with badges: the picture itself; for a video, a frame (the one the
  recent list already makes), ▶ or ❚❚, position / length, Loop and Mute, and a progress
  bar moved on by the device from the last position and the playing flag; for a camera,
  a still and CAMERA.
- **Patterns** are their tile images. **Masks** are drawn as bars. **Black** is black.
- **The desktop under everything** is a small still of the screen (the preview capture,
  about 640 px wide, JPEG), sent every 5 s while some device is looking at that screen
  and right after a change, with its age shown on it. That is the most it is ever sent;
  no capture runs while no device is connected.
- **Connection lost:** the frame goes dashed, the timer keeps counting from the last
  state, and the buttons are off until the PC answers again (the page retries by
  itself). Unlike Acari, the remote never keeps a timer of its own: the PC holds the
  show.

## How it fits the code

- `seraphim-core`: the wire types (state snapshot, commands, versions), the PIN and
  attempt counting, a small HTTP request parser with limits. Pure and tested on Linux.
- `seraphim-remote` (new): the listener thread, connections, SSE, sessions, the embedded
  web files (`include_str!`). Tested on Linux with real sockets.
- `seraphim-app`: switches the server on and off, sends it a snapshot when the show
  changes (not every frame), and runs the commands it gets through the same typed
  operations the UI and `seraphim-cli` use (PLAN.md M9 step 3: build that enum first).
  No blocking on the UI thread: the server talks to the app over channels.
- `seraphim-win`: the PC's addresses on the private network, and nothing else. Windows
  asks once whether to let Seraphim through its firewall, the first time it listens.
- **The web app:** plain HTML, CSS and ES modules embedded in the exe. No build step, no
  framework, nothing loaded from another host. Its CSP allows scripts from Seraphim only.
  Text from the PC (names, messages, files) goes into the page through `textContent`, as
  in Acari. Its words come from the same Fluent file as the app's, so they read the same.

## Security

- Off by default; listening only while switched on. Port 7420 (changeable in Settings)
  on the addresses of private networks; never on a network Windows calls public.
- The PIN gets a device a random session token (a cookie), kept until the page closes,
  the device is disconnected, or New PIN. Three wrong PINs from one address: a minute's
  wait, then it doubles. 10,000 PINs can't be tried in a show's length.
- Every command is checked as a CLI request is: bounded size, known screens only, paths
  only inside Seraphim's folders. Changing the display setup (Apply) isn't offered. Every
  command is logged in Settings → Debug, without personal data.
- Plain HTTP: someone on the same network could read the traffic. That's stated under
  Devices. HTTPS would need a certificate the phone trusts, which a local server can't
  get easily; left for later.

## Phases

| | What | Checked by |
|---|---|---|
| R1 | The typed operations enum (M9 step 3), the UI and the CLI moved onto it | core and CLI tests |
| R2 | `seraphim-remote`: HTTP, SSE, PIN, sessions, limits | Linux tests over sockets |
| R3 | Snapshot and commands, clock offset, face vectors from core | core tests, golden files |
| R4 | The web app (phone, tablet), stills and badges | Playwright against R2 on Linux, fed by a demo show |
| R5 | Devices in the app: switch, address, QR (core draws it), PIN, devices list, flash | `--demo`, Windows test pass |
| R6 | README, CHANGELOG, TESTING.md (two phones, Wi-Fi drop, firewall prompt, sleep) | a person on Windows |

## Still open

- Whether a device can follow the PC's selected screen (a "Follow" choice beside the
  picker), for one operator moving between the PC and a tablet.
- A per-device read-only mode, for a stage manager who only watches.
- The desktop still's rate (5 s) and size, once it is measured on a 4-screen PC.
