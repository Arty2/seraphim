#!/usr/bin/env python3
"""Makes Seraphim's shipped sounds and pattern pictures.

    python tools/make-assets/make_assets.py

writes assets/sounds/*.wav and assets/patterns/*.svg in the repository. Those files are
committed and shipped in the release zip as they are (Seraphim reads them, it doesn't
make them); run this only to change them, then commit what it wrote. Standard library
only, so any Python 3.9+ runs it.
"""

import math
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOUNDS = ROOT / "assets" / "sounds"
PATTERNS = ROOT / "assets" / "patterns"

# --- Sounds -------------------------------------------------------------------------------

RATE = 44_100
# The loudest sample, of full scale (about -4.4 dBFS): headroom so a player's resampling
# and volume never clip a peak.
PEAK = 0.6
# The last stretch of every sound fades to silence, seconds, so it never ends on a click.
TAIL_FADE = 0.08
TAU = math.tau


def silence(secs):
    return [0.0] * int(secs * RATE)


def add_at(out, src, at, gain=1.0):
    """Adds `src` into `out` from sample `at`, scaled by `gain`, growing `out` as needed."""
    if len(out) < at + len(src):
        out.extend([0.0] * (at + len(src) - len(out)))
    for i, v in enumerate(src):
        out[at + i] += v * gain


def finish(samples):
    """Scales so the loudest sample is PEAK, and fades out the last TAIL_FADE."""
    loudest = max((abs(v) for v in samples), default=0.0)
    if loudest > 0:
        samples = [v * PEAK / loudest for v in samples]
    tail = min(int(TAIL_FADE * RATE), len(samples))
    start = len(samples) - tail
    for i in range(tail):
        samples[start + i] *= 1.0 - i / tail
    return samples


def wav(path, samples):
    """16-bit mono PCM WAV."""
    data = b"".join(
        struct.pack("<h", int(max(-1.0, min(1.0, v)) * 32767)) for v in samples
    )
    header = (
        b"RIFF"
        + struct.pack("<I", 36 + len(data))
        + b"WAVEfmt "
        + struct.pack("<IHHIIHH", 16, 1, 1, RATE, RATE * 2, 2, 16)
        + b"data"
        + struct.pack("<I", len(data))
    )
    path.write_bytes(header + data)


# The call bell's two gongs: their strike notes, a major third apart (G5 and E5), and
# their overtones (ratio, level), inharmonic as a bell's are. The ding is one strike of
# the higher gong, so the two sound alike.
GONG_HIGH = 783.99  # G5
GONG_LOW = 659.25  # E5
GONG_PARTIALS = [(1.0, 1.0), (2.76, 0.4), (5.40, 0.15), (8.93, 0.06)]


def gong(freq, t):
    return sum(level * math.sin(TAU * freq * ratio * t) for ratio, level in GONG_PARTIALS)


def ding():
    """One strike of the call bell's higher gong, left to ring out over two seconds."""
    decay = 2.0
    secs = 2.0
    out = []
    for i in range(int(secs * RATE)):
        t = i / RATE
        attack = min(t / 0.002, 1.0)
        out.append(attack * math.exp(-t * decay) * gong(GONG_HIGH, t))
    return out


def bells():
    """A theater's electric call bell ringing once, the call before the curtain: a
    clapper striking two gongs in turn (G5, E5) about twenty times a second for a
    second and a half, each strike setting its gong ringing again, then left to die
    away once the current stops."""
    secs = 1.5
    strikes_per_sec = 21.0
    decay = 7.0  # how fast a gong dies between strikes, and after
    after = 0.8  # the ringing out once the bell stops
    out = []
    amps = [0.0, 0.0]
    next_strike = 0.0
    which = 0
    for i in range(int((secs + after) * RATE)):
        t = i / RATE
        amps = [a * math.exp(-decay / RATE) for a in amps]
        if t < secs and t >= next_strike:
            amps[which] = min(amps[which] + 0.6, 1.0)
            which = 1 - which
            next_strike += 1.0 / strikes_per_sec
        out.append(amps[0] * gong(GONG_HIGH, t) + amps[1] * gong(GONG_LOW, t))
    return out


def tone(freq, secs, decay):
    """A tone that rings and fades: `freq` Hz with a few overtones, `secs` long."""
    out = []
    for i in range(int(secs * RATE)):
        t = i / RATE
        env = math.exp(-t * decay) * min(t * 400.0, 1.0)
        out.append(
            env
            * (
                math.sin(TAU * freq * t)
                + 0.4 * math.sin(TAU * freq * 2.76 * t)
                + 0.2 * math.sin(TAU * freq * 5.4 * t)
            )
        )
    return out


def announcement():
    """Three rising tones (G4, C5, E5), as a theater's or a station's announcement."""
    step = int(0.55 * RATE)
    out = []
    for k, f in enumerate([392.0, 523.25, 659.25]):
        add_at(out, tone(f, 1.6, 2.2), k * step)
    return out


# --- Patterns ------------------------------------------------------------------------------

VIEW_W, VIEW_H = 1920, 1080


def hexrgb(rgb):
    return "#%02x%02x%02x" % tuple(rgb)


def svg(body):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEW_W} {VIEW_H}" '
        'preserveAspectRatio="none" shape-rendering="crispEdges">\n'
        f"{body}</svg>\n"
    )


def solid(rgb):
    return svg(f'  <rect width="{VIEW_W}" height="{VIEW_H}" fill="{hexrgb(rgb)}"/>\n')


def smpte_bars():
    """SMPTE RP 219 HD color bars, full-range RGB: (x, y, w, h, fill) as fractions of the
    screen; fill an RGB triple or "ramp"."""
    l75, grey40, grey15 = 191, 102, 38
    side = 1 / 8
    c = (1 - 2 * side) / 7
    rows = [0, 7 / 12, 8 / 12, 9 / 12, 1]
    out = []

    def row(r, parts):
        x = 0.0
        for w, fill in parts:
            out.append((x, rows[r], w, rows[r + 1] - rows[r], fill))
            x += w

    row(0, [(side, (grey40,) * 3)]
        + [(c, rgb) for rgb in [(l75, l75, l75), (l75, l75, 0), (0, l75, l75), (0, l75, 0),
                                (l75, 0, l75), (l75, 0, 0), (0, 0, l75)]]
        + [(side, (grey40,) * 3)])
    row(1, [(side, (0, 255, 255)), (c, (255,) * 3), (6 * c, (l75,) * 3), (side, (0, 0, 255))])
    row(2, [(side, (255, 255, 0)), (7 * c, "ramp"), (side, (255, 0, 0))])
    row(3, [(side, (grey15,) * 3), (1.5 * c, (0,) * 3), (2 * c, (255,) * 3),
            (5 / 6 * c, (0,) * 3), (c / 3, (0,) * 3), (c / 3, (0,) * 3), (c / 3, (5,) * 3),
            (c / 3, (0,) * 3), (c / 3, (10,) * 3), (c, (0,) * 3), (side, (grey15,) * 3)])
    return out


def color_bars():
    def n(v):
        s = f"{v:.3f}".rstrip("0").rstrip(".")
        return s

    body = (
        "  <!-- SMPTE RP 219 HD color bars, full-range RGB -->\n"
        '  <defs><linearGradient id="ramp"><stop offset="0" stop-color="#000"/>'
        '<stop offset="1" stop-color="#fff"/></linearGradient></defs>\n'
    )
    for x, y, w, h, fill in smpte_bars():
        f = "url(#ramp)" if fill == "ramp" else hexrgb(fill)
        body += (
            f'  <rect x="{n(x * VIEW_W)}" y="{n(y * VIEW_H)}" '
            f'width="{n(w * VIEW_W)}" height="{n(h * VIEW_H)}" fill="{f}"/>\n'
        )
    return svg(body)


# --- The Grid: a framing chart ------------------------------------------------------------

# Simple one-stroke digits for the chart's numbers (SVGs are drawn without fonts here),
# each in a box 0.6 wide and 1 tall, y down.
DIGIT_PATHS = {
    "1": "M0.14 0.2 L0.34 0 L0.34 1",
    "2": "M0.04 0.24 C0.04 -0.04 0.56 -0.06 0.56 0.26 C0.56 0.5 0.04 0.7 0.04 1 L0.58 1",
    "3": "M0.05 0.1 C0.18 -0.04 0.55 -0.02 0.55 0.25 C0.55 0.42 0.4 0.47 0.25 0.47 "
         "C0.42 0.47 0.58 0.55 0.58 0.74 C0.58 1.04 0.18 1.04 0.04 0.9",
    "4": "M0.44 1 L0.44 0 L0.02 0.7 L0.6 0.7",
    "5": "M0.54 0 L0.1 0 L0.06 0.44 C0.2 0.37 0.58 0.36 0.58 0.7 C0.58 1.04 0.18 1.04 0.04 0.9",
    "6": "M0.5 0.04 C0.24 -0.02 0.04 0.24 0.04 0.64 C0.04 0.9 0.18 1 0.32 1 "
         "C0.5 1 0.58 0.86 0.58 0.68 C0.58 0.5 0.46 0.4 0.32 0.4 C0.17 0.4 0.04 0.5 0.04 0.64",
    "-": "M0.04 0.55 L0.3 0.55",
}
LABEL_H = 22  # a number's height, chart units
# A character's width (of the height): a digit's, the minus sign's; and the gap after.
CHAR_W = {"-": 0.34}
DIGIT_W = 0.6
CHAR_GAP = 0.12


def label(text, cx, cy):
    """`text` centered on (cx, cy): a black box behind it, then its strokes."""
    widths = [CHAR_W.get(ch, DIGIT_W) for ch in text]
    w = (sum(widths) + CHAR_GAP * (len(text) - 1)) * LABEL_H
    out = (f'    <rect x="{cx - w / 2 - 5:g}" y="{cy - LABEL_H / 2 - 5:g}" '
           f'width="{w + 10:g}" height="{LABEL_H + 10:g}" fill="#000"/>\n')
    x = cx - w / 2
    for ch, cw in zip(text, widths):
        out += (f'    <path transform="translate({x:g} {cy - LABEL_H / 2:g}) scale({LABEL_H})" '
                f'd="{DIGIT_PATHS[ch]}"/>\n')
        x += (cw + CHAR_GAP) * LABEL_H
    return out


def grid():
    """A framing chart on a square grid, as a camera operator's: a 16:10 frame (dashed),
    4:3-ish, 16:9 and 2.39:1 boxes, the axes numbered every 1.8 squares, the diagonals,
    a circle touching the frame's top and bottom and a small one on a diagonal. Drawn at
    its own shape in the middle of the screen (squares stay square); the grid fills the
    rest."""
    unit = 180  # one numbered step on the axes, chart units
    labels = ""
    for k in range(1, 7):
        for sign in (1, -1):
            n = f"{'-' if sign < 0 else ''}{k}"
            labels += label(n, sign * k * unit, 0)
            # Up is positive.
            labels += label(n, 0, -sign * k * unit)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1200 -750 2400 1500" preserveAspectRatio="xMidYMid meet">
  <!-- A framing chart: square grid, frame, aspect boxes, axes, diagonals, circles -->
  <defs>
    <pattern id="square-grid" x="0" y="0" width="100" height="100" patternUnits="userSpaceOnUse">
      <path d="M 100 0 L 0 0 0 100" fill="none" stroke="#7a7a7a" stroke-width="2.5"/>
    </pattern>
  </defs>
  <rect x="-5000" y="-5000" width="10000" height="10000" fill="#000000"/>
  <rect x="-5000" y="-5000" width="10000" height="10000" fill="url(#square-grid)"/>
  <rect x="-1200" y="-750" width="2400" height="1500" fill="none" stroke="#ffffff" stroke-width="5" stroke-dasharray="24 16"/>
  <line x1="-5000" y1="0" x2="5000" y2="0" stroke="#9e9e9e" stroke-width="3"/>
  <line x1="0" y1="-5000" x2="0" y2="5000" stroke="#9e9e9e" stroke-width="3"/>
  <g fill="none" stroke="#b0b0b0" stroke-width="0.12" stroke-linecap="round" stroke-linejoin="round">
{labels}  </g>
  <rect x="-900" y="-750" width="1800" height="1500" fill="none" stroke="#00ffff" stroke-width="7"/>
  <rect x="-1200" y="-675" width="2400" height="1350" fill="none" stroke="#d400d4" stroke-width="7"/>
  <rect x="-1200" y="-502.5" width="2400" height="1005" fill="none" stroke="#00e600" stroke-width="7"/>
  <line x1="-1200" y1="-750" x2="1200" y2="750" stroke="#c81e1e" stroke-width="4"/>
  <line x1="-1200" y1="750" x2="1200" y2="-750" stroke="#c81e1e" stroke-width="4"/>
  <circle cx="0" cy="0" r="750" fill="none" stroke="#c81e1e" stroke-width="4.5"/>
  <circle cx="400" cy="-250" r="100" fill="none" stroke="#c81e1e" stroke-width="4"/>
</svg>
"""


def main():
    SOUNDS.mkdir(parents=True, exist_ok=True)
    PATTERNS.mkdir(parents=True, exist_ok=True)
    for name, make in [("01_ding.wav", ding), ("02_bells.wav", bells),
                       ("03_announcement.wav", announcement)]:
        wav(SOUNDS / name, finish(make()))
        print("wrote", (SOUNDS / name).relative_to(ROOT))
    # Numbered in the order ← → goes through the patterns: 00 Sync (drawn by Seraphim),
    # these, then Outline (drawn by Seraphim).
    for name, text in [("01_grid.svg", grid()), ("02_color-bars.svg", color_bars()),
                       ("03_white.svg", solid((255,) * 3)), ("04_black.svg", solid((0, 0, 0))),
                       ("05_gray-50.svg", solid((128,) * 3))]:
        (PATTERNS / name).write_text(text, encoding="utf-8", newline="\n")
        print("wrote", (PATTERNS / name).relative_to(ROOT))


if __name__ == "__main__":
    main()
