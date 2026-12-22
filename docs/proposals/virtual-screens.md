# Virtual screens: the show on a browser or as NDI

| Status | Timer, clock, message, masks, patterns, stills and blackout built for v0.4.22, not yet run on Windows; video and NDI not |
|---|---|
| Size | Large: a new kind of screen in core and on the canvas, shown through the remote's Watch role; video with sound after; NDI not scheduled |
| Depends on | [remote-control.md](remote-control.md) R1–R3 (operations enum, server, state and clock offset): that proposal builds them, this one reuses them |
| Related | [remote-control.md](remote-control.md) |
| Mockups | [`design/mockups/virtual-screens.html`](../../design/mockups/virtual-screens.html) (sketches A–D) |
| Breaks a rule | Browser: none beyond the remote's server. NDI: a proprietary runtime DLL, network announcements (mDNS), and the GPL question (below) |

## Why

A screen that has no monitor behind it, shown somewhere else: a timer on a tablet at
the lectern, a TV in the green room, the overflow room, or a feed into OBS, vMix or a
switcher. The remote-control proposal sends *controls* to a device; this sends the
*output*.

## The key point from the code

Seraphim's output windows are capture-excluded (`WDA_EXCLUDEFROMCAPTURE`), so mirroring
a real monitor with Windows.Graphics.Capture wouldn't show the timer. Today there is no
workaround at all: an OBS window capture of an output window is blank. But
`show::compose` already draws a screen's picture (pattern, media, clock, mask) as BGRA at
any size, in core, with no window. So a virtual screen is a `Screen` with no monitor:
composed in memory, or not composed at all and described as state.

## Options weighed

| | Browser, drawn from state | Browser, streamed pixels | NDI |
|---|---|---|---|
| Timer, clock, message, masks, patterns | Best: sharp at any size, bytes per second, exact to the PC's clock | OK; text blurs at low bitrate | Good |
| Pictures | Send the file once | Fine | Fine |
| Video file | The device plays the file itself; drift of 50–150 ms; codecs depend on the device | MJPEG: tens of Mbit/s at 1080p, too much for venue Wi-Fi; H.264 through WebCodecs, now that it's HTTPS | Fine on a wired network |
| Camera, desktop, link | Not possible | Yes, 150–400 ms late | Yes, 1–3 frames late |
| Who can watch | Any browser | Any browser | OBS, vMix, NDI Studio Monitor, switchers, some TVs |
| Cost on the show PC | Almost nothing | Capture and encode per screen | Compose and encode (SpeedHQ, CPU) per frame |
| Fits the rules | Yes, it's the remote's server | Needs an encoder: WIC JPEG or Media Foundation H.264 (both Windows APIs, no crates) | No (see "Breaks a rule") |

**Frame rate.** For cards and timers it doesn't matter: the face changes once a second
and the device draws it, so it's as smooth as the device. Fades (Preview → Live) are
CSS. Frame rate only matters for video, cameras and the desktop, which is where every
option costs something.

**Video.** `compose` takes a media frame already; for a virtual screen the frames would
come from Media Foundation's source reader (already used for video previews) rather than
mpv, which draws only into its own window. Audio sync on a remote device is the hard
part and is left out at first.

## Browser gotchas

- Served over HTTPS with Seraphim's own certificate (remote-control.md, "HTTPS"): one
  warning per device, then **Screen Wake Lock** and **WebCodecs** are there if the
  browser counts the page as a secure context after the warning (to check per browser;
  a muted looping video keeps a screen awake otherwise). WebCodecs makes streamed H.264
  (Media Foundation's encoder on the PC) an option for video and cameras.
- **iPhone Safari can't make a page full screen** (only a video). "Add to Home
  Screen" gives a full-screen web app; whether that works over plain HTTP needs checking.
- Smart TV browsers are old and slow; the page must be plain (no modules needed for
  the viewer, or a fallback).
- A TV remote can't type a PIN: the QR code's link, PIN included (remote-control.md, "Joining"),
  covers phones and tablets; a TV's browser needs the link typed once, or a remembered
  device.

## NDI: what it would take

- The NDI runtime is Vizrt's, closed source. Load `Processing.NDI.Lib.x64.dll` at run
  time if NDI Tools is installed; don't ship it. The free SDK sends full-bandwidth NDI
  (about 100+ Mbit/s at 1080p: wired networks); sending NDI|HX (H.264) needs the paid
  Advanced SDK.
- It announces itself on the network (mDNS) while on, and listens: against "the only
  network traffic is the update check and the remote, on demand". Off by default, as
  the remote.
- **GPL v3:** combining the app with a proprietary library needs an explicit exception
  from the copyright holders (an "additional permission" under GPL v3 §7), or NDI
  lives in a separate helper exe that receives frames over a pipe. Decide before code.
- NDI® trademark wording in the UI and About, per the SDK licence.
- Wins: alpha (a timer as a key over a camera in OBS), discovery with no URL typed,
  frame-accurate video, audio along.

## As built

`core/virtuals.rs` and `show.rs` (saved in `seraphim.show.toml`), `app/virtuals.rs`,
`views/virtual_screens.rs`. In the app one stands as a display that nothing on the desktop
has, as a disconnected display's stand-in does, so the Show panel, FTB and Preview work on
it unchanged. Added and set up under Devices, or in the Inspector when selected; the canvas
has them right of the displays. One that follows a display opens that display's Show
panel. The panic button blacks out one with a show of its own only when it's marked for the
audience: a speaker's timer stays. For
the same reason Sync Settings neither changes one nor is set from one.

## Decided

1. **For a speaker's timer first, then an overflow room.** A tablet or TV showing a
   timer and messages the audience doesn't see comes first: it needs only what the
   remote's first release draws. Video with sound for an overflow room comes next. A
   feed for a stream operator (NDI) isn't scheduled.
2. **A virtual screen is 16:9, landscape or portrait.** Set when it's made: 1920 × 1080
   by default, or 1080 × 1920 turned. Every device watching it shows the same picture,
   fitted with bars where its shape differs, as Seraphim's own tile does.
3. **The viewer is the remote's Watch role**, and only the PC chooses which screen a
   Watch device shows (remote-control.md, decision 5).
4. **Sound on a Watch device: a switch per device, off by default** (remote-control.md,
   decision 6). It's there for the overflow room; the page needs a tap before it plays,
   and the sound trails the PC's by a fraction of a second.
5. **Own show or a copy, chosen per virtual screen.** When it's made: **Own Show** (its
   own timer and message, as for the lectern) or **Follows Screen N** (a live copy of a
   real screen, as for the overflow room).
6. **The overflow room within about half a second.** The device plays the file itself
   and is nudged to the PC's position every few seconds; the rooms can't see each other,
   so a small lag goes unnoticed. Frame-accurate sync (streaming or NDI, a wired
   network) isn't the aim.

## Suggested order

1. **Virtual screens in core** (a `Screen` with no monitor, its own size; "own show" or
   "follows screen N") and on the canvas (a dashed tile, V1, V2…).
2. **The viewer is the remote's Watch role** (remote-control.md, decision 5): a Watch
   device shows the screen chosen for it under Devices, real or virtual. This proposal
   adds the virtual screens to that choice, not a viewer of its own. Drawn from state:
   timer, clock, message, masks, patterns, pictures.
3. **Video by file, with sound,** on the viewer, with good-enough sync: the overflow
   room.
4. **NDI out: decided later.** Kept here with the licence question open until someone
   needs it for OBS or vMix (OBS can show a Watch page as a Browser Source meanwhile).
5. **Streamed pixels** only if someone needs a camera or the desktop on a phone.

A cheap step 0 worth considering: a setting that leaves one output window *capturable*,
so OBS's own window capture (and its NDI plugin) works today, with no network code.

## Still open

For the manual when the overflow room is built: a hardware answer (a
long HDMI cable, an HDMI-over-IP kit) can suit a fixed venue better.
- A device placed in a setup as an anticipated monitor that duplicates a real screen,
  sized from what its browser reports (anticipated-monitors.md, "Later: remote
  displays"): to be designed with Watch.
