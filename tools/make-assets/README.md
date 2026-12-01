# make-assets

Makes the sounds and patterns Seraphim ships, in `assets/sounds/` and `assets/patterns/`:

- `01_ding.wav`: one strike of the call bell's gong, rung at a countdown's Heads Up.
- `02_bells.wav`: a theater's electric call bell ringing once, rung at Time's Up.
- `03_announcement.wav`: the three-tone announcement chime.
- `01_grid.svg` … `05_gray-50.svg`: the patterns that are pictures: a framing chart, SMPTE RP 219 bars, white, black, 50 % gray. 00 (Sync) and 06 (Outline) are drawn by Seraphim.
- `01_ding.wav` and `02_bells.wav` use the call bell's two gongs, G5 and E5.

The files are committed; run this only to change them, then commit the result:

```
python tools/make-assets/make_assets.py
```

Python 3, standard library only. CI copies both folders into the release zip's `assets\`.
