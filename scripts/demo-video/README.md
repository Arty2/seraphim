# The demo video

Makes the narrated show-and-tell video of Seraphim (1080p, 30 fps) and its subtitles (SRT),
from a released build in `--demo`. It runs on Linux without a screen, under Wine; nothing is
built. Tried on Ubuntu 24.04 with v0.5.8-beta.

```
export DEMO_WORK=~/.cache/seraphim-demo-video   # everything it downloads and makes goes here
bash setup.sh v0.5.8-beta                       # once, or again for another release
py=$DEMO_WORK/venv/bin/python
$py say.py                # the narration
$py record.py --stills    # a picture after each part: look at them before a real take
$py record.py             # the take, as long as the film
$py compose.py            # out/seraphim-demo.mp4 and out/seraphim-demo.srt
```

The video isn't kept in the repository.

| File | |
| --- | --- |
| `narration.py` | The words, and the address at the end. A `\|` is a pause |
| `say.py` | The voice: which, how fast, how light. `--check` has a speech recognizer write down what it hears (`CHECK=1 bash setup.sh` first) |
| `record.py` | What the pointer does in each part, and where the buttons are |
| `drive.py` | Starts the app in Wine; its window's size and place; mouse and keys |
| `compose.py` | The look: green and gold with their scanning artifacts (`SCAN` is how strong), round corners, shadow, pointer and click rings, title, fades, sound levels, subtitles. `--frame 31.5 a.png` saves one frame |
| `pattern.py` | Draws the background tiles, `linked-seraphim.svg` and `linked-rings.svg`. The film no longer uses them; both repeat seamlessly and are kept for other uses |

## Changing it

- **Words or voice:** `say.py`, `record.py`, `compose.py`. The take waits for each sentence, so
  a new narration needs a new take. Listen to the voice before recording.
- **Look only:** `compose.py`.
- **A new release:** `setup.sh <tag>`, then `record.py --stills`. If a button moved, correct its
  place at the top of `record.py`, in the pixels of the stills.

## Decisions

- The narrator is dry, slow and grave, after the manner of Werner Herzog's narrations: long
  pauses, a trace of an accent, a light voice. It's a stock voice (Kokoro's Michael,
  Apache-2.0), not a copy of anybody's, and the video shouldn't say it's his.
- The film opens on plain green, which starts to look like a scanned tape (scan lines, a
  rolling band, grain, dropouts, a slip of the tracking now and then) as the name fades in.
  After the panic button it fades to gold, for the address, and ends on plain gold.
- The scanning artifacts are on the ground and the lettering only, never on the app.
- No taskbar. The widget and other small windows stay `EDGE` away from the picture's edges.
- The Show panel is closed before the widget opens: it would float at the edge beside it.
- The layout is in real sizes (cm). In pixels, at this window size, the captions under
  displays 2 and 4 overlap.
- The waiting music is the app's own, a new piece in each take. In `--demo` the panic button
  leaves the sound alone, so `compose.py` fades it out there, as the real one mutes it.
- What isn't the app's: the pointer, its rings, the round corners, the border and the shadow
  are drawn afterwards (Wine has none of Windows 11's), and Inter stands in for Segoe UI.
