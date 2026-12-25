# Virtual screens: the show on a browser or as NDI

| Status | Timer, clock, message, masks, patterns, stills and blackout built for v0.5.0, video files and the desktop live for v0.5.2, not yet run on Windows; NDI not |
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
it unchanged. Each device that mirrors gets one of its own as it connects, set up in the Inspector; the canvas
has them right of the displays. One that follows a display opens that display's Show
panel. The panic button blacks out one with a show of its own only when it's marked for the
audience: a speaker's timer stays. For
the same reason Sync Settings neither changes one nor is set from one.

**Video files** (v0.5.2). The state names a Live video file by an id that tells nothing of it; the server
sends its parts (`seraphim-remote/src/video.rs`) while a screen the device is told of
shows it. `web/video.js` plays it behind the drawn screen, laid out by the same `lay` as
the still, so the timer, masks and black stay on top. Once a second it's compared with the
PC's place: up to 1.5 s off it plays up to a tenth faster or slower, further off it jumps.
Watch plays it full size, silent until its button is tapped; Control's Live picture always
silent. A file the browser can't play leaves the still and a note. On a virtual screen with
a show of its own nothing on the PC plays the video, so its place is counted from when it
went Live (`core/remote/videos.rs`, `Counted`), with the devices off too. At its end it's
noted as paused, so Play starts it over. For that Windows reads the file's length; where it
can't, the end isn't noted, and turning Loop off after the first round ends it.

**The live picture** (v0.5.2). Where nothing of the show covers an audience display's
desktop, the state names a live picture of it, by an id that tells nothing. While a device
watches it, `seraphim-win/src/live.rs` captures the display (Seraphim's output windows
aren't in captures, so what's sent is what's beneath them) and Windows' own H.264 encoder
makes 30 pictures a second, at most 1280 × 720 and about 4 Mbit/s a device, or 1920 × 1080
and 8 for a virtual screen set to 1080p (`ScreenResolution`). `core/remote/live.rs`
writes them as fragmented MP4, the server hands them on, and `web/live.js` plays them
through Media Source Extensions (`ManagedMediaSource` on an iPhone) behind the drawn
screen. When a timer, media, a pattern or black covers the desktop, it stops being sent.

- The encoder is the one on the processor: it's nearly everywhere and simple to drive. The
  graphics card's would allow 1080p for less; for later, once the cost is measured.
- No sound.
- Not a camera or a web video on a screen: they play in output windows that captures don't
  see. The device shows their icon or still, as before.

## Decided

1. **For a speaker's timer first, then an overflow room.** A tablet or TV showing a
   timer and messages the audience doesn't see comes first: it needs only what the
   remote's first release draws. Video with sound for an overflow room comes next. A
   feed for a stream operator (NDI) isn't scheduled.
2. **A virtual screen is 16:9, landscape or portrait, 720p or 1080p.** A copy of a display is
   720p until 1080p is chosen, as its desktop is sent as video; one with a show of its own is
   1080p. Every device watching it shows the same picture: with bars where its shape differs,
   or cropped (Cover) or stretched, as chosen for the screen; the same goes for the desktop in
   a copy. Devices may also turn it by quarters, for a TV mounted on its side.
3. **The viewer is the remote's Watch role**, and only the PC chooses which screen a
   Watch device shows (remote-control.md, decision 5): a display marked for the audience,
   or a virtual screen. A virtual screen that follows a display goes as that one does.
   The other displays are shown but can't be chosen, on a Control device too.
4. **A video's sound on a Watch device: off until its button is tapped**, on the device
   itself, at the bottom right. The PC's Mute and volume act on it too. A switch per
   device under Devices remains for the sounds and music (remote-control.md, decision 6).
5. **Own show or a copy, chosen per virtual screen.** When it's made: **Own Show** (its
   own timer and message, as for the lectern) or **Follows Screen N** (a live copy of a
   real screen, as for the overflow room).
6. **The overflow room within about half a second.** The device plays the file itself
   and is nudged to the PC's position every few seconds; the rooms can't see each other,
   so a small lag goes unnoticed. Frame-accurate sync (streaming or NDI, a wired
   network) isn't the aim.

## Suggested order

1. **Virtual screens in core** (a `Screen` with no monitor, its own size; "own show" or
   "follows screen N") and on the canvas (a dashed tile, lettered A, B…).
2. **The viewer is the remote's Watch role** (remote-control.md, decision 5): a Watch
   device shows the screen chosen for it under Devices, real or virtual. This proposal
   adds the virtual screens to that choice, not a viewer of its own. Drawn from state:
   timer, clock, message, masks, patterns, pictures.
3. **Video by file, with sound,** on the viewer, with good-enough sync: the overflow
   room. Built.
4. **The live picture** ("As built"). Built, but for cameras and web videos.
5. **NDI out: decided later.** Kept here with the licence question open until someone
   needs it for OBS or vMix (OBS can show a Watch page as a Browser Source meanwhile).

A cheap step 0 worth considering: a setting that leaves one output window *capturable*,
so OBS's own window capture (and its NDI plugin) works today, with no network code.

## Still open

For the manual when the overflow room is built: a hardware answer (a
long HDMI cable, an HDMI-over-IP kit) can suit a fixed venue better.
- A device placed in a setup as an anticipated monitor that duplicates a real screen,
  sized from what its browser reports (anticipated-monitors.md, "Later: remote
  displays"): to be designed with Watch.
