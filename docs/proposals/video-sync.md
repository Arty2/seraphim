# Videos in sync, and subtitles

| Status | Built (v0.6.2), to be tried on real displays |
|---|---|
| Size | Medium (the clock, the lengths and the subtitles are small; trying it on real displays isn't) |
| Depends on | mpv, for both |
| Related | [virtual-screens.md](virtual-screens.md) (devices play a video by themselves) |
| Mockups | in git history: `design/mockups/video-sync.html` at 7738a57 |
| Breaks a rule | none |

## Why
One film on several displays, each with subtitles in another language, or a film cut into one
file per display. Today each display's video has a player and a clock of its own: started a
moment apart, they stay apart. The owner's
[lightbox-player](https://github.com/Arty2/lightbox-player) does this for one room with a script.

## Options weighed
- **As lightbox-player does it:** one MPlayer per screen, the first sending its position over UDP
  and `socat` copying that to a port for each of the others. It works, but that protocol is for
  players on different PCs: here it would add a program, a firewall question and packets to
  read in every player, and mpv doesn't have it.
- **Steer the mpv players there are, by the PC's clock:** Seraphim already has a control pipe to each
  mpv and asks each for its position every `END_POLL` (`win/video.rs`). All open paused at
  the same place and are let go together; after that, each answer is compared with where the
  video should be by now, and one that has drifted plays very slightly faster or slower (mpv's `speed`)
  until it's back. No new process, port or dependency, and next to no work.
- **Decode once, show it on several displays:** the only way to save the decoding itself, for displays that show the
  same file. mpv draws in one window, so the others would need a live copy of it (a DWM thumbnail, or a
  capture), without its subtitles, which would then be drawn by Seraphim. Worth trying if
  several 4K players prove too much for a PC; it doesn't help with different files.

## Decided
1. The second option. The reference is the PC's clock, not one of the players, so a display that's
   unplugged or stops doesn't hold back the others.
2. One switch for all displays, **Play in Sync**, an icon in the Media section's play row, with Carbon's
   `network-time-protocol`; the panel doesn't list the displays that take part. On the canvas, a display's show square
   has the same icon in place of the video's while it's in sync, and its tip says why when it isn't. It's apart from Sync
   Settings, which sets the entire show together, not only the video. Displays join by their video's length alone: Live, played by mpv,
   from a file. Two groups of different lengths each keep their own time.
3. The same length means the video tracks' lengths, at most one frame apart. The file's own length
   won't do: a sound track that ends a little later changes it.
4. Play, pause, stop, jumps and Loop go to the whole group. Volume, Mute, fit, position, turning and
   subtitles stay each display's.
5. Turning it on moves the others to the panel's display. A small drift is corrected by speed; a large one
   (after a stall, or on joining) by one exact seek.
6. A loop starts over by the clock for all of them: each mpv is told to end with the picture (`end`), so a longer
   sound track doesn't hold one back, and loops by itself there; what's left is corrected as any drift.
7. Subtitles are kept per display, as its other media settings are: none, a file beside the video with its name
   (`film.el.srt`), a track in the video, or a file picked; the row has Carbon's `text-link`. A picked file is a personal path: never in logs.
   Given to mpv as `sub-add`.
8. When several displays play the same file, turning it on mutes all but the panel's display; any can be
   unmuted. Displays with different files keep their sound.

## Measured
Three players on Linux (2026-12-25, mpv 0.37, no real displays or sound cards), numbered frames filmed off the screen at
100 to 120 pictures a second:

| | 25 fps | 60 fps |
|---|---|---|
| lightbox-player's way (MPlayer over UDP) | same frame 99 % of the time | 1 frame (17 ms) behind |
| mpv, each by itself, as before | 125 to 283 ms apart | 158 to 333 ms apart |
| mpv by the PC's clock | same frame 98 %, else 1 apart | same frame 100 % |

With three different files of the same length, one with a longer sound track, opened 5 and 12 s apart: together in 1 s, and
within one frame from then on, also over loops, a pause and jumps (a jump takes half a second). The accuracy
comes from correcting all the time, not from the socket; with the switch off nothing of it runs.

## How it fits the code
- core: `video_sync` (who is in a group, where a video should be, seek or nudge or leave alone), pure and tested;
  `show::Media` gains the subtitles, `settings` the switch.
- win: `video.rs` notes when each position was answered, and gains the speed, the exact seek and the subtitles;
  the video track's length and frame rate are read with it.
- app: `views/pattern_window/media.rs`, `app/screen_media.rs` for the group's play and pause, `views/patterns.rs` (`swatch`) for the show square.

## Phases
| | What | Checked by |
|---|---|---|
| 1 | Subtitles, per display | core tests, by eye |
| 2 | The clock on two displays, its drift logged | a film of numbered frames, filmed with a phone |
| 3 | The switch, the show square's icon, Next, Loop | the mockup |

## Still open
- How close it gets on Windows, with real displays and sound outputs. Displays with different refresh rates can't change
  picture at the same instant: up to one refresh apart is the best there is.
- Only MP4 and MOV say how long the picture track is (`core/mp4.rs`); for other files the file's own length is compared.
- Whether virtual screens take part: a device plays its own copy, so later, if at all.
