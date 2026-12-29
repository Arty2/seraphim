# A device as a camera: its camera or its screen on a display

| Status | Designed (2026-12-29), not yet drawn or built; phase 0 comes first |
|---|---|
| Size | Large: a new route into the server, sending from the page, a new kind of media in the app. No new crate |
| Depends on | [remote-control.md](remote-control.md) (the server, HTTPS, joining, Devices), built; mpv on the PC, as links do |
| Related | [virtual-screens.md](virtual-screens.md): the opposite direction. Its live picture (`core/remote/live.rs`) is the model for this one |
| Mockups | `design/mockups/device-camera.html`, to be drawn (phase 1) |
| Breaks a rule | None in AGENTS.md. It changes two decisions in remote-control.md: "No uploads from the device" (8), as live video now comes in, and Watch or Control (5), as Share comes between them. SECURITY.md, "Devices", needs a line |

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

**Not tried:** Safari, Firefox, any phone, real Wi-Fi, H.264 encoding itself, mpv. Phase 0 does.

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

1. The device joins as today, and starts as Watch.
2. On the PC, its row in Devices has **Watch | Share | Control** in place of the Control switch.
3. Set to Share, the page offers Camera (front or back) or Screen. While it shares, it shows its own
   picture, Stop, and whether it's Live on a display.
4. On the PC the device is in the Show panel's Media section, in the camera list under its name.
   Picking it is picking a camera: it waits in Next or goes Live. **Sharing alone never puts
   anything in front of the audience.**
5. Stop, on either side, takes it off at once. If only the link drops, the last picture stays
   while the page tries again, and the PC says the link is lost.

## Decided

By the owner (2026-12-29):

1. **A camera and a screen come together,** in the first release.
2. **Share is a role, one of three:** Watch, Share or Control, set on the PC for each device. A new
   device starts as Watch. So a device shares or controls, not both, and one that shares isn't
   shown a screen meanwhile.
3. **A shared tab's sound is in the first release.** Not a microphone.
4. **It needs mpv,** as links do. Without it the camera list says so.

Following from those, and open to change at the mockup:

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

## Sound

- **Where there is any:** Chrome and Edge on a computer, when a tab is shared and its sound is left
  ticked in the browser's dialog. Firefox and Safari give none; the picture goes without, and the
  page says so. Whole-screen sound, where Chrome offers it, comes along by the same way.
- **One stream.** Raw H.264 has no room for sound or for times, so the pictures and the sound go to
  mpv in one container with both (fragmented MP4, which `core/remote/live.rs` already writes for
  pictures, or Matroska), and mpv keeps them together. That costs a little delay over a picture alone.
- **The page encodes it** with `AudioEncoder`: Opus, or AAC where the browser has it.
- **Heard once.** On several displays, one of them plays it. Media's Mute and volume, the PC's Mute
  and the panic button act on it as on a video's. It's silent while it waits in Next.
- **Not twice in the room:** the page asks the browser to silence the tab on the laptop
  (`suppressLocalAudioPlayback`), where it can.

## How it fits the code

- `seraphim-core`: `video.rs` gets a source for a device (as `camera_source`, `camera_of`), and mpv's
  arguments for it (from standard input, low delay); the container's writer, with sound. `DeviceId` is only this run's, so the
  source needs an id saved with the device. `remote/devices.rs`: `Role::Share` and that id, with
  writer, reader and round-trip test. `control.rs`: `cameras` and `media <n> camera <name>` list
  and take devices too.
- `seraphim-remote`: a route for the video, one for the still. Only from a device whose
  role is Share, with an `Origin` check of its own (`is_from_page` wants JSON) and a body limit of its own
  (`MAX_BODY` is for a line of JSON). What's kept is from the last whole picture on, as `live.rs`
  does the other way, for each player to start from. One sender a device. `me` in the events has
  the role `share` and whether it's Live. Another role, Disconnect and Forget end it.
- `web/`: `share.js`: capture, encode, one `POST` at a time with what's ready, a whole picture
  every second or two and whenever the server asks. `worker.js` lists the file.
- `seraphim-win/video.rs`: mpv started with its standard input open, and a thread that feeds it from
  a short queue, so a stuck mpv holds up nobody. Without mpv the list says it's needed.
- `seraphim-app`: the three-way choice in `views/devices.rs`, devices in `camera_row`, the source handed to
  the output windows, a mark when the link is lost. Its picture is never in Debug or the logs, nor
  the device's name.

## Phases

| | What | Checked by |
|---|---|---|
| 0 | **Try the risky parts,** thrown away after: a bare page and server on real devices; mpv playing pictures and sound from standard input, in each container | A person: an iPhone, an Android phone, a Mac and a Windows laptop; mpv on the show PC; the delay filmed with a clock in shot |
| 1 | Mockup: Devices' Watch \| Share \| Control, the page's Share, the Media section's list | The owner |
| 2 | Core and server: source, role, container, routes, limits, who may send | Linux tests over sockets: not allowed, too large, a slow reader, disconnected midway |
| 3 | The page: Share with a camera, a screen, and a tab's sound | Playwright with Chromium's made-up camera and screen, against the `demo` example |
| 4 | The PC: mpv fed, the list, sound from one display, Next and Live, a lost link, `seraphim-cli` | Clippy here; a person on Windows |
| 5 | SECURITY.md, devices-protocol.md, README, CHANGELOG, TESTING.md; first release | The owner |
| Later | A microphone; a shared picture on other devices; playing without mpv; choosing a device's camera from a Control device | |

Phase 0 decides whether the rest goes on as written. What could change it:

- **A hidden page.** Someone who shares slides leaves the page for them, and browsers slow down
  pages out of sight. In Chrome the frames can be read without the page being drawn
  (`MediaStreamTrackProcessor`); Safari and Firefox may need a worker or another way.
- **Safari's trust** in the certificate for the camera, and whether the browser asks again on
  each visit.
- **A phone** that's turned while it films, gets hot, or locks. The page has to stay open and in
  front.
- **A loop:** a device sharing the page, or the display, that shows its own picture.

## Still open

1. The container, once phase 0 has measured mpv's delay with each.
2. Whether a device set to Share shows anything before it shares, beyond the two buttons (at the mockup).
3. The word for Watch: people read **Mirror** for it today, so the choice may be Mirror | Share | Control
   (at the mockup).
