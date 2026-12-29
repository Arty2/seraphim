# Remote control of the Show panel

| Status | R1–R5 and part of R7 built for v0.5.0, not yet run on Windows |
|---|---|
| Size | Large (new crate, web app, phases R1–R6) |
| Depends on | `seraphim-cli`'s requests (`core/control.rs`): a device sends the same ones |
| Related | [virtual-screens.md](virtual-screens.md) (shares the server, state and clock offset) |
| Mockups | [`design/mockups/show.html`](../../design/mockups/show.html), [`remote-control-join.html`](../../design/mockups/remote-control-join.html) (HTTPS and joining) |

The app's own Show panel work is in
`docs/archive/plan-show-panel.md` (git history, 41ef908).

A phone, tablet or laptop on the same network runs the Show panel and the soundboard from
a web page that Seraphim serves itself. See "As built" for what
differs from the plan. The designs are in
[`design/mockups/show.html`](../../design/mockups/show.html) (render them with
`node design/mockups/show-render.js <folder>`; the PNGs aren't kept in the repository).
The look of today's app is taken from the demo's screenshots (`seraphim.exe --demo --screenshots <dir>`),
not from the older mockups.

Acari's remote pad (github.com/Arty2/acari, `app/js/pad.js`, `remote.js`) is the model
for how a remote behaves: a picture of the screen on top, the controls under it, a
dashed frame and the timer kept going when the link drops, a list of who is connected,
and flashing a device to tell which is which. Acari connects peer to peer through
outside services; Seraphim doesn't. The PC is the server and the devices reach it
directly on the local network, so no discovery, signalling or relay is needed.

## As built

- A device's commands are `seraphim-cli`'s own `control::Request`s, with the ones the page
  needed added (clear, cue, volume, mute, timer add, reset and set); `core/remote/mod.rs`
  lists which a device may send.
- The page follows today's Show panel: the panic button, FTB and Clear Everything over
  Next and Live; under them the Preview toggle, Send Next to Live and Sync Settings
  (`seraphim-cli sync settings`).
- The server answers only addresses of a local network, whatever PIN they have.
- The soundbar is a bar across the top, on every size: Mute and Stop All stay at the
  left; the buttons and the PC's volume, at the right end where there's room, scroll sideways. Under the pictures a phone has a tab each for Timer,
  Media, Masks and Patterns; held sideways, a tablet has every section beside the pictures,
  and under them the displays where they stand, as in the widget, with stills of their desktops at a rate picked under them.
  Clear Everything is as wide as the Live picture, or as Live and Sync Settings together
  where the pictures stand over each other.
- Each volume, the PC's and a video's, is a list (0, 5, 15, 25 … 95, 100 %; a level set on
  the PC in between shows too). Changes and mutes fade over the Fade Time. A script's
  `volume` and `mute` are still at once (`fade` in the request).
- A video on a screen has a seek bar. The state holds where it was, when, and its length;
  the device moves the bar on, so a video that just plays sends nothing (`Played`).
- A device plays a screen's video file itself (`/video/<id>`, in parts; the id tells nothing of the file,
  and only while its screen shows it): virtual-screens.md, "As built".
- Devices use only displays marked for the audience, and virtual screens
  (`Show::is_open_to_devices`). A Control device lists the others greyed out, and
  the server refuses requests for them; no device is told what they show
  (`State::seal`). What would change them along with others is refused too
  (`State::is_shut_to`, `control_from_device`): turning Sync Settings on or off, the panic
  button with no display marked, and Preview off while something waits on one. Black Out
  All Other Screens leaves them alone. With Sync Settings on at the PC, every display is
  set as one, so a change from a device reaches them too, as it does for joined displays.
- The certificate isn't made again when the PC's address changes: a browser remembers it by
  itself, and a new one would bring its warning back. It's renewed in its last month, and
  with New PIN. The new PIN at each start doesn't renew it.
- The devices that joined are in `seraphim.devices.toml`.
- Media, masks and patterns are run from a device: the Media section's four places, a
  video's pause, Loop, Mute, volume and place, fit, size and the ground's color; the mask shapes
  and one of your own; every pattern. The page draws them from small stills (720 × 405 at
  most) the PC already makes for its own previews, named by their contents, so nothing
  tells the file. A Watch device is given only those its own screen shows.
- Not built (R7): Seraphim's folders, a link or a camera chosen on a device, X / Y,
  turn and mirror, Sync's offset, stills of the desktop and of a camera; the sounds and
  the waiting music on a device (decision 6). A device without Screen Wake Lock may go to sleep.
- To check on Windows: TLS with real phones, the firewall's prompt, sleep and Wi-Fi drops
  (TESTING.md, "Devices").

## Decided

1. **A server inside Seraphim, std only, over HTTPS.** HTTP/1.1 over
   `std::net::TcpListener`, written by hand, in a new crate `seraphim-remote` that builds
   and tests on Linux. TLS comes from Windows itself (Schannel, in `seraphim-win`), not a
   crate: no HTTP, TLS or WebSocket crates (the `deny.toml` rule stays). State goes to a
   device as **Server-Sent Events** (`GET /events`, one long response); a button is a
   `POST` with a small JSON body. See "HTTPS" below.
2. **Switched on under Devices; at start, as it was.** The switch is in **Devices**, first in
   the toolbar; the server stops when switched off or when Seraphim
   quits. Settings → Remote, **At Start**: Last State (the default: on again if it was on
   when Seraphim quit, so a tablet reconnects by itself), Off or On. A dot
   on the Devices button shows it's listening.
3. **A 4-digit PIN, scanned or typed.** Chosen at random when the server starts and
   shown under Devices, where New PIN (Carbon `renew`) replaces it: the old PIN and QR
   code stop working. It also makes a new certificate and ends every connection: devices
   stay joined, and are back once they reload and accept the warning. The QR code opens the address
   with the PIN after `#`, which lets the device straight in; the address typed by hand
   opens a page that asks for the PIN. See "Joining" below.
4. **Every device is remembered.** It joins by the QR link, or when the PIN's fourth digit
   is typed, and gets in again without either until it's disconnected or forgotten under
   Devices; the device itself has nothing to set. Devices lists every device, connected
   or not, each with a link (Carbon `link`, `unlink`) that disconnects it and
   lets it in again. See "Devices that joined" below.
5. **Watch or Control, per device, set on the PC** (Devices has a **Control** switch: off, it's Watch). Every device joins with the same
   PIN and starts as **Watch**: it shows one screen full size (a real one or a virtual
   one, [virtual-screens.md](virtual-screens.md)), chosen for it under Devices (as built, always a
   virtual one of its own, which Mirror has duplicate a display), and no
   controls. Only the PC chooses its screen; the device can't switch. A Control device
   switches screens itself, with its own picker, and doesn't follow the PC's. **Control** is
   switched on per device under Devices; it gets the Show panel and the soundboard. A
   device keeps its role and screen.
   Since then the choice is **Mirror | Share | Control**: Mirror is Watch, and a device that shares
   sends its camera or its screen ([device-camera.md](device-camera.md)).
6. **Sound on a device: a switch per device, off by default.** With it on, the
   soundboard and the waiting music also play on that device (Watch or Control). The
   page needs a tap before a browser lets it play, and the sound trails the PC's by a
   fraction of a second; the PC plays as ever.
7. **First release: the timer, Black and the soundboard.** Control covers the timer
   (timer, clock, stopwatch, adjustments, warnings), the message, Black, each section's
   Preview | Live and the soundboard. Media, files, masks and patterns come in a second
   release, to parity with the Show panel (see the table below; where something can't
   work from another device, it says so).
8. **Files: Seraphim's own folders, links and cameras.** A device can choose from the
   recent media and browse Seraphim's media, sounds and patterns folders, play a video
   link and pick a camera. No uploads from the device (but for what one that shares sends, live), and no access to the rest of the
   PC's disk.
9. **The soundboard stays at the main window's right edge**, as today (see
   plan-show-panel.md, git history at 41ef908). On the remote its buttons carry no labels, as on the PC.
10. **No video streaming.** The pictures are drawn on the device from the screen's state:
   the timer to the second, a still for media, patterns and the desktop, and badges for
   what moves (a camera). A video file is the exception since v0.5.2: the device plays it.
   So is an audience display's desktop, live (virtual-screens.md, "As built").

## The screens (show.html)

| `?s=` | What |
|---|---|
| `devices` | Devices (first in the toolbar): on/off, the address, a QR code, the PIN, the devices (reveal, disconnect, forget); it can be pinned on top, turning it off takes two clicks, and the PIN hides once a device is in |
| `phone-pin` | The page before the PIN, and after three wrong ones |

The newer sketches in [`remote-control-join.html`](../../design/mockups/remote-control-join.html)
replace the top of `devices` and `phone-pin`: Devices as the QR code with the address and
PIN beside it, and the PIN page as the logo, a field for a nickname, and four digit fields,
with no other text.
| `phone` | Phone: Timer, and Media with a video Live |
| `phone-more` | Phone: masks, patterns and the soundboard |
| `phone-files` | Phone: choosing media from Seraphim's folders; a link or a camera |
| `tablet` | Tablet, landscape: pictures │ sections, the sounds over both |
| `states` | What a picture shows in each case, and with the connection lost |

On a phone the screen's pictures and its Preview | Live switch stay on top. The five
tabs underneath are Timer, Media, Masks, Patterns and Debug; the sounds are a bar at the top. A red dot on a display's square, or on a tab, means
something there is Live. On a tablet held sideways, and on a laptop, the layout follows the
docked panel instead: pictures on the left, the sections on the right, the sounds still
across the top. A device chooses its screen itself, and that doesn't change the selection on
the PC.

## Parity with the Show panel

| On the PC | On the remote |
|---|---|
| Screen picker ▾ | Same on a Control device (all screens, real and virtual; it switches by itself and keeps its own choice, not following the PC's). A Watch device has none |
| Pin, Dock / Float, Close | — (these are the PC window's own controls) |
| Preview and Live pictures | Drawn on the device (see "Pictures") |
| Blackout, FTB, Clear All; Preview \| Live for the screen | Same. A long press on FTB covers every other screen (its right-click) |
| Each section's Preview \| Live, Clear | Same |
| Timer: typed length or time, Set (Enter twice), Clear | Same; Enter on the device's keyboard works as on the PC |
| Reset, Timer / Clock / Stopwatch, Start / Pause, Lap | Same |
| −1 +1 −5 +10; Heads Up, Time's Up, Overtime | Same |
| Message, recent messages ▾, Send / Hide | Same |
| Media: Choose… | **Folders** (Seraphim's media folder) and Recent |
| Media: drop a file | — (add files on the PC; they show up under Folders) |
| Show in Folder | — (it would open Explorer on the PC) |
| Play / Pause, Loop, Mute, seeking with ← → | Same; seeking with a bar |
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
- `seraphim-win`: the PC's network addresses, and nothing else. Windows asks once
  whether to let Seraphim through its firewall, the first time it listens; both Private
  and Public need ticking there, since the server listens on any network.
- **The web app:** plain HTML, CSS and ES modules embedded in the exe. No build step, no
  framework, nothing loaded from another host. Its CSP allows scripts from Seraphim only.
  Text from the PC (names, messages, files) goes into the page through `textContent`, as
  in Acari. Its words come from the same Fluent file as the app's, so they read the same.

## HTTPS

Under Devices, one line in grey: "Browsers show a security warning the first time they
connect, because Seraphim uses its own certificate." The certificate's
fingerprint is under it. The README says the same (below).

**Feasible, with one catch: trust.** The TLS itself is Windows' own Schannel (SSPI:
`AcquireCredentialsHandle`, `AcceptSecurityContext`, `EncryptMessage` /
`DecryptMessage`), behind a safe stream type in `seraphim-win`; the `windows` crate is
already a dependency, so nothing new enters `deny.toml`. `seraphim-remote` serves any
`Read + Write` stream, so its tests run on Linux over plain sockets, and the TLS layer is
tested on Windows.

The catch is the certificate. A phone trusts a certificate only from a public authority,
for a public name, and those can't be had for `192.168.1.20`. The ways round it:

| | No warning on the phone | Works with no internet | Costs |
|---|---|---|---|
| **A. Seraphim's own certificate** (self-signed) | No: one "not private" page per device and address, then it's remembered | Yes | Nothing to run; a warning to explain |
| B. A local authority installed on each phone | Yes | Yes | Installing and trusting a profile in the phone's settings; a key on the PC that could sign any site unless name-constrained |
| C. A public name per PC with a real certificate (as Plex's `plex.direct`) | Yes | **No**: the PC needs internet to get and renew it, the phone to look the name up | **Ruled out:** a DNS and certificate service the project would have to run and keep up |

**Decided: A.** The certificate is made once per install, and again with New PIN (`CertCreateSelfSignCertificate`,
ECDSA P-256, kept in the user's certificate store, not a file), for the PC's
`<name>.local` and its private addresses then. Devices shows its fingerprint (short, in groups) for anyone who
wants to compare.

- **One port.** A plain-HTTP request on 7420 (its first byte isn't a TLS handshake's
  0x16) gets a redirect to `https://` and nothing else, so a typed address without
  `https://` still lands.
- **What HTTPS buys besides privacy:** a secure context, so the page can keep the
  screen awake (Screen Wake Lock), use WebCrypto, and, for virtual screens, decode video
  with WebCodecs. Whether a page whose certificate warning was clicked through counts as
  a secure context differs by browser: check Chrome on Android, Safari on iPhone and
  iPad, and Firefox in R2 before relying on any of these (fallbacks: a muted looping
  video keeps a screen awake).

## Joining

The QR code, and the link Devices copies, read `https://192.168.1.20:7420/#4817`: the
address, then the PIN after `#`. The address alone, typed, opens the PIN page. There a device may
get a nickname, which Devices lists it by; without one it's called by its browser, as by the link,
which asks for nothing. The PC can rename it either way, and that name stays.

- **Assumed: a fairly private network** (the venue's or the team's own Wi-Fi, not a
  public hotspot), whatever Windows calls it: venues' networks are usually marked
  Public, so the server doesn't go by that. Four digits are enough there, with the
  attempt limits below.
- **Why after `#`:** a browser never sends the part after `#` in a request, so the PIN
  is in no request line, log or `Referer`. The page reads it, sends it in a `POST` body
  (inside TLS) for a session cookie, then removes it from the address
  (`history.replaceState`), so it isn't left in the history, a bookmark or a synced tab.
  A wrong or old PIN in the link opens the PIN page.
- **It's HTTPS that keeps the PIN from being read** on the network; the `#` keeps it out
  of logs and history. Over plain HTTP the page would still have to send it in the clear.
- The QR code is drawn by core (as planned for R5) and shown only on the PC's own
  screen, under Devices, never on an output screen.

## Devices that joined

- **On the device:** a cookie holding a random token of 128 bits, `Secure; HttpOnly;
  SameSite=Strict`, renewed on each visit, kept for 400 days (the most browsers allow).
  The page itself stores nothing of the show, and empties its hidden parts too once the
  device is out, or no longer controls. Where the browser trusts the certificate, a
  service worker (`web/worker.js`) keeps the page's own files, the ones anyone may have before
  joining, so it opens without the PC and Debug is there. Chrome refuses it on a certificate
  whose warning was only clicked through; the page then works as without it, and an open one
  goes on.
- **On the PC:** `seraphim.devices.toml` in the settings folder (`schema_version`,
  written with `settings::write_atomic`): per device a name (from the browser, then
  editable under Devices), first and last seen, and a SHA-256 hash of the token, never
  the token. Settings → Debug shows only how many there are.
- **Disconnect** (under Devices) ends the device's session at once and keeps it out: by its
  cookie wherever it is, and by its address, so another browser on it can't join with the PIN
  either. Its entry stays, with that address, over restarts too. Let in again, it only mirrors, on a
  new screen. **Forget**, there while it's away, deletes the entry: it may join with the
  PIN. An address the router gives to another device later is refused too, unless the
  disconnected one has been seen elsewhere since. A device that changes both its address and
  its browser counts as new; New PIN keeps that one out. New PIN doesn't touch the devices
  that joined.
- **Limits:** the browser keeps the cookie for that exact address, so a device has to
  join again when the PC's address changes (another venue's network); so does a
  private browsing window. The PC's `<name>.local` address avoids the first where the
  device can resolve it (iPhone and iPad can, Android only in part).

## Security

- Listening only while switched on (see decision 2). Port 7420 (changeable in
  Settings), on every network the PC is on, whether Windows calls it Private or Public;
  the PIN and HTTPS are the protection. A new device can only watch until it's given
  Control on the PC.
- The PIN gets a device a random session token (a cookie), kept until the device is forgotten, and
  refused while it's disconnected. Three wrong PINs
  from one address: a minute's wait, then it doubles. 10,000 PINs can't be tried in a show's length.
- Every command is checked as a CLI request is: bounded size, known screens only, paths
  only inside Seraphim's folders. Changing the display setup (Apply) isn't offered. Every
  command is logged in Settings → Debug, without personal data.
- HTTPS only (below): the PIN, the session cookie and the show's state
  can't be read or changed by others on the network. The cookie is `Secure; HttpOnly;
  SameSite=Strict`.

## Phases

| | What | Checked by |
|---|---|---|
| R1 | The typed operations enum (M9 step 3), the UI and the CLI moved onto it | core and CLI tests |
| R2 | `seraphim-remote`: HTTP, SSE, PIN (typed or from the link), sessions, limits; Schannel TLS and the certificate in `seraphim-win`; the HTTP → HTTPS redirect | Linux tests over sockets; TLS tests on Windows; which browsers give a secure context after the warning |
| R3 | Snapshot and commands, clock offset, face vectors from core | core tests, golden files |
| R4 | The web app: Watch (one screen full size) and Control (timer, message, Black, Preview \| Live, soundboard) | Playwright against R2 on Linux, fed by a demo show |
| R5 | Devices in the app: switch, address, QR (core draws it), PIN and New PIN, devices with Watch / Control, their screen and Sound, Disconnect, flash; Settings → Remote, At Start | `--demo`, Windows test pass |
| R6 | README, CHANGELOG, TESTING.md (two phones, Wi-Fi drop, firewall prompt, sleep); **first release** | a person on Windows |
| R7 | Second release: media (stills and badges), files, masks, patterns, to parity | as R4–R6 |

## Still open

- The desktop still: every 5 s, about 640 px wide, only while a device looks at that
  screen (decided for now); its rate and size to be measured on a 4-screen PC.
- A device placed in a setup as an anticipated monitor that duplicates a real screen,
  sized from what its browser reports (anticipated-monitors.md, "Later: remote
  displays"): to be designed with Watch.
