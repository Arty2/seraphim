# Plan: the gaps between the show tools

| Status | Draft, 2026-12-22. Nothing here is built; what's agreed is under Decided |
|---|---|
| Follows | [plan-next.md](plan-next.md), whose open Windows checks come first |

Seraphim beside QLab, OBS, vMix, TouchDesigner and PowerToys: what each does better and
should keep, what falls between them, and what to improve or build so that Seraphim fills
it.

## Where Seraphim stands

| Tool | It owns; Seraphim doesn't compete | What it leaves open |
|---|---|---|
| QLab | Cue lists with exact timing, multichannel sound, light. Mac only | A Windows PC with a talk to run: timer, holding picture, a few sounds, in order |
| OBS | Scenes, capture, streaming, recording | The PC around it: which screen is which, what the room sees between scenes, a speaker's timer |
| vMix | Live switching, titles, replay, several outputs | The same, and the PC's own desktop as something to protect |
| TouchDesigner | Generative and interactive visuals, mapping | Setting up and checking the projectors before its window opens, and a way out if it stops |
| PowerToys | One tool per desktop chore: display controls (Power Display), window zones, keeping awake, app layouts, zoom | None of them knows there is an audience, or what is live |

**The gap:** the Windows desktop itself, during a show. The specialized tools each assume
that the screens are right, the PC is quiet, and someone knows what comes next. Seraphim
already knows the screens, the audience and what's live, so it can look after those three.

**The test for a feature:** it belongs here if it needs to know about *the screens, the
audience, or what's live*, and a person can use it without a manual. If it needs a
timeline, a node graph, an encoder or a mixer, it belongs in another tool, and Seraphim's
job is to work well next to it.

## Decided

By the owner, 2026-12-22:

1. Next version: **Keep Awake While Live** and **timer warnings of your own** (1 and 4
   below). The other small ones wait.
2. OSC is **receive only** for now. Nothing new goes out, so AGENTS.md's rule stands.

Still open: which big feature is designed first (Run of Show is suggested).

## Improve what's there

Small to medium; each stands alone.

| # | Change | Today | Gap it fills | Size |
|---|---|---|---|---|
| 1 | **Keep Awake While Live:** the PC and its screens don't sleep while a screen shows something | Seraphim never asks Windows to stay awake: a long countdown can go dark on the PC's own sleep setting | PowerToys Awake is a switch someone has to remember | Small |
| 2 | **Let Captures See This Screen:** a switch per screen | Every output window is hidden from capture, always, so OBS and vMix get nothing of it | Puts Seraphim's timer in a stream. Already "step 0" in [virtual-screens.md](proposals/virtual-screens.md) | Small |
| 3 | **Freeze a display:** the audience keeps a still of the desktop while you change what's behind it | Freeze exists for a camera only | A projector remote's Freeze button; none of the five has it for the desktop | Medium |
| 4 | **Timer warnings of your own:** when it turns orange, and one more warning if wanted; saved lengths to pick from | The orange point is fixed by the countdown's length | Speaker timers are usually agreed as "5 and 1" | Small |
| 5 | **A folder as media:** its pictures in turn, every so many seconds, looping | One picture or video at a time, four places | Sponsor and holding slides without PowerPoint | Medium |
| 6 | **Keep the pointer off audience screens,** unless a key is held | Mouse Assist helps the pointer cross edges; nothing stops it | The stray pointer on the projector | Small–Medium |
| 7 | **Setups put windows back:** a setup remembers which app's window goes on which display, and moves the ones that are open | Setups store displays only; moving windows after Apply is in PLAN.md's v1 scope and not built | PowerToys Workspaces starts apps; this only places them, by display identity, so it survives another port or venue | Medium |
| 8 | **Start in Widget Mode** | Designed: [startup-widget.md](proposals/startup-widget.md) | An unattended show PC | Small |

## Build next

### A. Show Check

One button before doors: a list of what could go wrong, each with a green mark or a way
to fix it.

- Displays: all of the setup's are here, at the right resolution and rate; one is marked
  for the audience; nothing is duplicated by accident.
- PC: on mains power, sleep and screen timeouts, notifications, a restart waiting for
  Windows Update, free disk space, the sound output and its volume.
- Show: every picture, video and sound file opens; mpv is there if something needs it;
  the remote's devices are connected.
- `seraphim-cli check` gives the same as JSON.

It reads and warns; it changes only what the person clicks. Where Windows has no supported
way to change something (Do Not Disturb may be one: to check), it opens the right page of
Windows Settings. **Size: Medium,** mostly reads. No tool in the table does this, and it's
the clearest use of what Seraphim already knows.

### B. Run of Show

An ordered list of steps for a talk, a ceremony or a class. Each step holds what the
screens show, plus sounds to play or stop. **Go** puts the next step Live; the one after
waits in Preview.

- **Made from what's on the screens:** set up Preview as today, then **Add as Step**. No
  new editor to learn; a step can be renamed, reordered, updated or left out.
- **It's also an agenda:** a step can have a speaker or title and a length. The speaker's
  screen shows this item, the next one and the time; the operator sees how far ahead or
  behind the event runs.
- **Going on:** by hand, or when its countdown or video ends. No pre-wait, post-wait,
  groups or timeline: that's QLab.
- **Going back:** Back returns to the step before. Panic works as ever and doesn't lose
  the place.
- From the keyboard (a presenter's clicker too, if chosen), `seraphim-cli go | back | step 4`,
  and a Control device. The list is one file, so it can be copied to a spare PC.

In the code: a step stores each screen's `show::Screen` layers and a few
`control::Request`s, in `seraphim-core`, tested without Windows. To work out first: what a
running clock, Sync Settings and a missing display mean for a stored step. **Size:
Large.** Needs a proposal and mockups before code (AGENTS.md).

### C. Connections: work with the others

`seraphim-cli` already covers Stream Deck buttons on the same PC. What's missing is the
language show tools speak.

1. **OSC in** (UDP, off by default): `/seraphim/go`, `/seraphim/timer/1/start 900`,
   `/seraphim/panic`. The same checked `Request`s as the remote's, and no more than a
   Control device may send. QLab on a Mac, TouchDesigner or a lighting desk can then run
   Seraphim. OSC has no password, so: this PC only unless a sender's address is allowed.
2. **OSC out:** a Run of Show step sends a message to an address the person typed, so
   "Interval" also reaches TouchDesigner or QLab.
3. **OBS and vMix, directly:** change scene with a step. OBS has a WebSocket server built
   in (port 4455, with a password), vMix a local web API (port 8088). Later, and only if
   OSC through another program isn't enough.

1 and 2 need `std::net::UdpSocket` only, no new crate. 2 and 3 send something
out, which AGENTS.md doesn't allow: not now (Decided, 2). **Size: Small–Medium**
for 1.

### D. Show a window on a screen

A live copy of one window or display as a screen's media, cropped, sized and masked like
any other: slides on the projector while notes stay on the laptop, a browser without its
frame, one app on three screens. OBS's projectors do this only by way of a scene. It also
answers [borderless-windows.md](proposals/borderless-windows.md) (its second option), and
the capture and repaint exist for Overlap Desktop (`seraphim-win/src/overlap.rs`). It's a
copy: slightly late, not clickable, and protected video stays black. Freeze (3 above) is
this with one frame, so build them together. **Size: Medium–Large.**

### Kept from the present plans

- [device-control.md](proposals/device-control.md): projectors on and off over PJLink. It
  gains from this plan: Show Check can say a projector is off, a first step can switch it
  on.
- [virtual-screens.md](proposals/virtual-screens.md): video for an overflow room.

## Suggested order

| Stage | What | Why here |
|---|---|---|
| 0 | Run TESTING.md on Windows with two or more displays, and fix what turns up | The last recorded run is of 2026-11-25; remote devices, virtual screens and much else have never run on Windows. Everything below stands on them |
| 1 | Improvements 1 and 4, in the next version; then 2, 6, 8 | Small, useful alone, no new ideas to learn |
| 2 | Show Check (A) | Medium, low risk, sets Seraphim apart |
| 3 | Run of Show (B) | The largest gain; its mockups can start during stage 1 |
| 4 | OSC in (C1) | Worth most once there is a Go to trigger |
| 5 | Window on a screen and Freeze (D, 3), a folder as media (5), windows in setups (7) | Each on its own, in any order |
| Later | PJLink, overflow video, OSC out, OBS and vMix directly | When someone needs them |

If only two are built: **Keep Awake While Live** now, and **Run of Show** as the next big
feature.

## Not doing

- Streaming, recording, scene mixing, transitions beyond a fade: OBS, vMix.
- Titles and lower thirds: OBS, vMix. The message stays a note to a person.
- Timelines, multichannel sound, light cues, timecode: QLab.
- Warping, software edge blending, shaders: TouchDesigner. Seraphim gives the patterns to
  line it up.
- Window zones, starting apps, color picking, zoom and drawing: PowerToys.
- NDI: still undecided, for the reasons in virtual-screens.md.

## To check before building

- A Watch page as an OBS Browser Source: virtual-screens.md suggests it, but the page
  has Seraphim's own certificate, which OBS may refuse. If it does, improvement 2 is the
  only way in.
- Whether mpv or Windows' player already keeps the PC awake while a video plays (the
  timer and pictures have nothing that would).
- How notifications can be read and silenced on Windows 11 24H2 with supported calls.

## Sources

Seraphim's side is from the code and docs at v0.5.1. The rest, looked up on 2026-12-22:
[PowerToys Power Display](https://learn.microsoft.com/en-us/windows/powertoys/power-display),
[QLab cue sequences](https://qlab.app/docs/v5/fundamentals/cue-sequences/),
[obs-websocket](https://github.com/obsproject/obs-websocket),
[vMix's web API](https://forums.vmix.com/posts/t18712-HTTP-API-Shortcuts), read as search
extracts except obs-websocket. What the table says of the tools beyond these is general
knowledge, not checked against their current manuals.
