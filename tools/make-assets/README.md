# make-assets

Makes the sounds and patterns Seraphim ships, in `assets/sounds/` and `assets/patterns/`:

- `01_ding.wav`: one strike of the call bell's gong, rung at a countdown's Heads Up.
- `02_bells.wav`: a theater's electric call bell ringing once, rung at Time's Up.
- `03_announcement.wav`: the three-tone announcement chime.
- `01_black.svg` … `04_color-bars.svg`: the patterns that are pictures (SMPTE RP 219 bars).

The files are committed; run this only to change them, then commit the result:

```
python tools/make-assets/make_assets.py
```

Python 3, standard library only. CI copies both folders into the release zip's `assets\`.
