# Videos in sync, and subtitles

| Status | Designed (decided 2026-12-25; nothing built) |
|---|---|
| Size | Medium (the clock, the lengths and the subtitles are small; trying it on real displays isn't) |
| Depends on | mpv, for both |
| Related | [virtual-screens.md](virtual-screens.md) (devices play a video by themselves) |
| Mockups | design/mockups/video-sync.html |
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
6. A loop starts over by the clock for all of them, not by each player's own `loop-file`.
7. Subtitles are kept per display, as its other media settings are: none, a file beside the video with its name
   (`film.el.srt`), a track in the video, or a file picked; the row has Carbon's `text-link`. A picked file is a personal path: never in logs.
   Given to mpv as `sub-add`.
8. When several displays play the same file, turning it on mutes all but the panel's display; any can be
   unmuted. Displays with different files keep their sound.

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
- How close it gets isn't measured. Displays with different refresh rates can't change
  picture at the same instant: up to one refresh apart is the best there is.
- Whether virtual screens take part: a device plays its own copy, so later, if at all.
