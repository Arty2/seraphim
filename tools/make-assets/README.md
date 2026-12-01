# make-assets

Makes the sounds and patterns Seraphim ships, in `assets/sounds/` and `assets/patterns/`:

- `01-ding.wav`: a desk-bell ding, rung at a countdown's Heads Up.
- `02-bells.wav`: three electric theater bells, rung at Time's Up.
- `03-announcement.wav`: the three-tone announcement chime.
- `01-black.svg` … `04-color-bars.svg`: the patterns that are pictures (SMPTE RP 219 bars).

The files are committed; run this only to change them, then commit the result:

```
python tools/make-assets/make_assets.py
```

Python 3, standard library only. CI copies both folders into the release zip's `assets\`.
