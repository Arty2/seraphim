# A device as a camera: its camera or its screen on a display

| Status | **Built** (2026-12-29, after v0.6.2-beta, in no build yet), without a mockup first, as the owner asked. Tried with Chromium and mpv on Linux; **not run on Windows, a phone, Safari, Firefox or real Wi-Fi** |
|---|---|
| Size | Large: a new route into the server, sending from the page, a new kind of media in the app. No new crate |
| Depends on | [remote-control.md](remote-control.md) (the server, HTTPS, joining, Devices), built; mpv on the PC, as links do |
| Related | [virtual-screens.md](virtual-screens.md): the opposite direction. Its live picture (`core/remote/live.rs`) is the model for this one |
| Mockups | None drawn |
| Breaks a rule | None in AGENTS.md. It changes two decisions in remote-control.md: "No uploads from the device" (8), as live video now comes in, and Watch or Control (5), as Share comes between them |

## Why

Today a device shows what the PC sends, or steers it. This is the other way round: a speaker's
laptop puts its slides on the projector with no cable or adapter, or a phone is a camera for
the room. The device joins as any does, on the same network, by the QR code or the address and
PIN, and installs nothing.

## What can send what

| Device | Its camera | Its screen |
|---|---|---|
| Laptop or PC: Chrome, Edge, Firefox, Safari | Yes | Yes: a tab, a window or the whole screen, picked in the browser's own dialog |
| Android phone or tablet | Yes in Chrome; Firefox to be checked | **No**: its browsers don't offer it |
| iPhone, iPad | Yes | **No**: Safari doesn't offer it, nor can any other browser there |

A phone's screen would need an app of its own, or AirPlay or Miracast: not in this proposal. The
page asks the browser what it has, and doesn't offer Screen where there's none.

The browser always asks the person at the device first. The PC can allow a device to share and
stop it, but never start it: a screen can't be shared without a tap there, each time.

## Tried (2026-12-29, Chromium 159 on Linux)

A page over HTTPS with a certificate nobody vouches for, its warning clicked through, under the
Content-Security-Policy the remote sends today:

- It counts as a secure context. `getUserMedia` and `getDisplayMedia` both gave a picture (made-up
  camera, permission granted by a flag).
- `VideoEncoder` is there and says it takes H.264 at 1280 × 720.
- Encoded video (VP8 in this try) sent as one `POST` after another arrived whole, with a median of
  3 ms each inside one machine.

Then, with what's built, the same browser and mpv 0.37 on Linux:

- A made-up camera at 1920 × 1080 and a real shared tab with a tone, as H.264, the tab's sound as Opus:
  the film read back whole. A static page, and a page behind another tab, go on being sent.
- mpv, fed film at the speed it's made, stays 0.2 s behind it, 0.35 s with sound. A picture that
  turns from wide to tall in the middle plays on. After a second with nothing, mpv plays a little
  faster until it has caught up. A shared tab that says nothing would hold the pictures up for good:
  silence is written in its place.
- The camera over a real tab: about 20 pictures a second with a slide that stands still, 30 with a page
  that moves, also from a page behind the shared tab.
- Another role, both ways between all three: the page changes at once and lets go of the camera.

**Not tried:** Windows, Safari, Firefox, any phone, real Wi-Fi, a graphics chip's encoder, and the
delay from the lens to the display.

## Options weighed

| How the picture reaches the PC | For | Against |
|---|---|---|
| **WebCodecs: H.264 in `POST`s** | Low delay; uses the server, cookie and TLS there are; the PC only hands it on | Browsers without a video encoder are left out |
| `MediaRecorder` in `POST`s | Works in more browsers | Later by its chunks; WebM or MP4 depending on the browser. A fallback, if phase 0 shows a need |
| WebRTC | Lowest delay, adapts to bad Wi-Fi | Needs ICE, DTLS and SRTP: a large network library, which `deny.toml` rules out, or far too much to write by hand |
| An app on the device (NDI, RTSP) | Phones' screens too | Something to install on each device |

| What draws it on the display | For | Against |
|---|---|---|
| **mpv, fed through its standard input** | mpv already draws links and cameras, so fit, size, turn, mirror, masks and timer work as they do there; nothing listens on a port | Needs mpv |
| Windows' own decoder, drawn by Seraphim | No mpv | A second video path to write and keep, with much `unsafe`. Later, if people ask |

## How it works for people

1. The device joins as today, and starts as Mirror.
2. On the PC, its row in Devices has **Mirror | Share | Control** in place of the Control switch. Control is red, and takes a second click, Confirm.
3. Set to Share, the page offers Camera (front or back) or Screen. While it shares, it shows its own
   picture, Stop, and whether it's Live on a display.
4. On the PC the device is in the Show panel's Media section, in the camera list under its name.
   Picking it is picking a camera: it waits in Next or goes Live. **Sharing alone never puts
   anything in front of the audience.**
5. Stop, on either side, takes it off at once. If only the link drops, the last picture stays
   while the page tries again, and the PC says the link is lost.
6. **Another role while the page is open:** the page goes over to it at once, by itself, as if the
   device had just joined with it. What it shared stops and the camera is let go; a video, a desktop
   or full screen it had ends; nothing of the last role stays in the page.
7. After Stop, the display it was on goes black, not back to the desktop, and has the device's picture
   again as soon as it shares. The page says so before anyone taps Camera or Screen: "On a display now".

## Decided

By the owner (2026-12-29):

1. **A camera and a screen come together,** in the first release.
2. **Share is a role, one of three:** Mirror, Share or Control, set on the PC for each device. A new
   device starts as Mirror (`watch` in the code and in what's sent). So a device shares or controls, not both, and one that shares isn't
   shown a screen meanwhile.
3. **A shared tab's sound is in the first release.** Not a microphone.
4. **It needs mpv,** as links do. Without it the camera list says so.

Following from those:

5. **It's a camera to the rest of Seraphim**, a new source beside `av://dshow`, so what works on a
   camera works on it, on any number of displays and joined pairs.
6. **It sends all the while it shares,** so going Live is at once. At most 1080p at 30 pictures a
   second; about 4 to 8 Mbit/s, as the PC's live picture takes.
7. **When the network is slow, pictures are dropped,** never queued: late is worse than rough.
8. **A small still about once a second** (JPEG, made by the page) goes along, for the Show panel's
   pictures. Seraphim still decodes no video itself.
9. **Nothing is recorded or written to disk,** and other devices aren't sent it at first: they
   show the camera mark, as for any camera.
10. **Aim: under half a second** from the device to the display on good Wi-Fi. Fine for slides and a
    wide shot; not for a speaker's face beside their own voice.

## The camera over the screen

By the owner (2026-12-29). While a computer shares its screen, **Camera** beside Stop puts its camera in
a corner, and takes it off again. Where is chosen on the PC, for each device, under Remote Devices, and is saved
with the device (`Layout` in core's `remote/devices.rs`): a row of icons, one for each of the four corners (bottom right at
first; a quarter of the width at most) and side by side, and **Swap**, the camera large and the screen small. The row
is there only while the device sends both: each body says what's in it (`Sends`), which **Shares** and the badge show too. The
page makes one picture of the two (`compose` in `share.js`), so the PC gets one film as ever, and the page
shows just what's sent. Only the device can switch its camera on.

**Turned** (by the owner, 2026-12-29): a button in the **Shares** row turns the camera a quarter clockwise at each press, by itself
or over the screen, never the screen. It's in `Layout` too (`turns`); the page turns what it sends, so every display and the still
have it. The device itself shows its camera as it is: the turn is the operator's. Media's own rotation is a display's, by any angle.

## Sound

- **Where there is any:** Chrome and Edge on a computer, when a tab is shared and its sound is left
  ticked in the browser's dialog. Firefox and Safari give none; the picture goes without (Debug on the
  device says so). The whole screen's sound isn't asked for.
- **One stream.** Raw H.264 has no room for sound or for times, so the pictures and the sound go to
  mpv in one container with both, Matroska, and mpv keeps them together. That costs a little delay
  over a picture alone.
- **The page encodes it** with `AudioEncoder`, as Opus.
- **Heard once.** On several displays, one of them plays it. Media's Mute and volume, the PC's Mute
  and the panic button act on it as on a video's. It's silent while it waits in Next.
- **Not twice in the room:** the page asks the browser to silence the tab on the laptop
  (`suppressLocalAudioPlayback`), where it can.

## How it fits the code

- `seraphim-core`: `remote/share.rs` reads what the page sends (`units`), writes the Matroska film for one
  player (`Film`) and says how fast a late one plays (`speed`). `video.rs`: the source `device:<key>`
  (`device_source`, `is_live`) and mpv's arguments for it. `remote/devices.rs`: `Role::Share`, and
  `Device::key`, the start of the token's hash, which is saved already and gets nobody in.
- `seraphim-remote`: `src/share.rs`: `POST /share/start`, `/share/send/<run>/<camera, screen or both>`, `/share/still/<run>` and
  `/share/stop`, only from a device whose role is Share, each with an `Origin` check, and a longer body only
  for it. What's kept is from the whole picture before the last on, 24 MB at most. `Server::film` is it for one player,
  which starts at the last whole picture and skips to it when it falls behind.
- `web/share.js`: captures, encodes, and sends one body at a time with all that waits. It's its own worker
  too, as a timer in a hidden page hardly runs. Its tests are in `share.test.mjs`.
- `seraphim-win/video.rs`: `Feed`; the thread `mpv-feed` writes it to mpv's standard input.
- `seraphim-app`: `app/shares.rs`; `role_row` in `views/devices.rs`; the devices in `camera_row`. The
  Show panel's picture is the small still.
- `seraphim-cli`: `cameras` and `media <n> camera <name>` list and take devices too.

## Later

A microphone; a shared picture on other devices; playing without mpv; choosing a device's camera from
a Control device; the small picture smoother than one a second.

## To find out on real devices

- **A hidden page** in Safari and Firefox, which have no `MediaStreamTrackProcessor` in a page: they
  send only while the page is in front.
- **Safari's trust** in the certificate for the camera, and whether the browser asks again on
  each visit.
- **A phone** that's turned while it films, gets hot, or locks. The page has to stay open and in
  front.
- **A loop:** a device sharing the page, or the display, that shows its own picture.
