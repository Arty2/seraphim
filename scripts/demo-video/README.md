# The demo video

Makes the narrated show-and-tell video of Seraphim (1080p, 30 fps) and its subtitles (SRT),
from a build in `--demo`. It runs on Linux without a screen, under Wine; nothing is
built. Tried on Ubuntu 24.04 with a build of v0.5.9, whose demo has the two projectors.

```
export DEMO_WORK=~/.cache/seraphim-demo-video   # everything it downloads and makes goes here
bash setup.sh <tag or folder>                    # v0.5.9 or later: a release's tag, or an unpacked build
py=$DEMO_WORK/venv/bin/python
$py say.py                # the narration
$py record.py --stills    # a picture after each part (3 minutes): look before a real take
$py record.py             # the take, as long as the film
$py compose.py            # out/seraphim-demo.mp4 and out/seraphim-demo.srt
```

The video isn't kept in the repository.

| File | |
| --- | --- |
| `narration.py` | The words. A `\|` is a pause |
| `say.py` | The voice: which, how fast, how light. `--check` has a speech recognizer write down what it hears (`CHECK=1 bash setup.sh` first) |
| `record.py` | What the pointer does in each part, and where the buttons are |
| `drive.py` | Starts the app in Wine; its window's size and place; mouse and keys |
| `compose.py` | The look: background, fades, logo, round corners, shadow, pointer and click rings, sound levels, subtitles. `--frame 31.5 a.png` saves one frame |
| `pattern.py` | Draws background tiles for other uses: `shippo.svg`, `linked-seraphim.svg` and `linked-rings.svg`. All repeat seamlessly; the film uses none |

## Changing it

- **Words or voice:** `say.py`, `record.py`, `compose.py`. The take waits for each sentence, so
  a new narration needs a new take. Listen to the voice before recording.
- **Look only:** `compose.py`.
- **A new release:** `setup.sh <tag>`, then `record.py --stills`. If a button moved, correct its
  place at the top of `record.py`, in the pixels of the stills. `PANEL_H` in `compose.py` is
  the detached Show panel's height.

## Decisions

- The narrator is dry, slow and grave, after the manner of Werner Herzog's narrations: long
  pauses, a trace of an accent, a light voice. It's a stock voice (Kokoro's Michael,
  Apache-2.0), not a copy of anybody's, and the video shouldn't say it's his.
- The background is plain petrol blue. The film fades in from black, and out to black at the
  end, where the app's logo stands in the middle for the last line. No name, no address, no
  effects on the picture.
- The demo's displays are a small hall: the operator's portrait and main displays, and two
  projectors on the right.
- Both projectors are marked for the audience and blacked out before a window is moved there.
  It fills one in the dark, and only then does the picture come back. The panic button darkens
  just those two, as they are marked.
- The Show panel stays closed, for a larger canvas, until the right projector's Show button
  opens it: the timer and the color bars are then on that projector.
- A double-click on a video player sends it F11, its own full screen, which the demo's drawn
  windows don't act on. So before the film starts, `record.py` ticks Maximize for it in the
  window's menu, as anybody can.
- The Inspector comes after the widget, with the Show panel closed: the canvas has room, and
  only then does a click select a display. The turned display is discarded, not applied: the
  demo applies without asking to keep the change, which the real app does.
- No taskbar. The widget and other small windows stay `EDGE` away from the picture's edges.
- The Show panel, detached, is dragged clear of the widget's corner before the widget opens,
  and closed after it.
- The waiting music is the app's own, a new piece in each take. In `--demo` the panic button
  leaves the sound alone, so `compose.py` quiets it there, as the real one mutes it.
- What isn't the app's: the pointer, its rings, the round corners, the border and the shadow
  are drawn afterwards (Wine has none of Windows 11's), and Inter stands in for Segoe UI.
