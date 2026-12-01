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


def ding():
    """A desk bell's ding: one bright strike of a small brass bell, its overtones
    inharmonic as a bell's are, dying away over a second and a half."""
    freq = 1318.5  # E6
    # (ratio to the strike note, level, how much faster than it fades)
    partials = [(1.0, 1.0, 1.0), (2.32, 0.45, 1.6), (4.25, 0.25, 2.4), (6.63, 0.12, 3.5)]
    decay = 2.2
    secs = 1.6
    out = []
    for i in range(int(secs * RATE)):
        t = i / RATE
        attack = min(t / 0.0015, 1.0)
        v = sum(
            level * math.exp(-t * decay * fade) * math.sin(TAU * freq * ratio * t)
            for ratio, level, fade in partials
        )
        # The strike's metallic tick, gone within ~20 ms.
        v += 0.3 * math.exp(-t * 180) * math.sin(TAU * freq * 5.9 * t)
        out.append(v * attack)
    return out


def call_bell_ring(secs):
    """An electric call bell ringing for `secs`: a clapper striking a small gong about
    twenty times a second, each strike setting it ringing again, then left to die away
    once the current stops."""
    freq = 1046.5  # C6, a bright gong
    partials = [(1.0, 1.0), (2.76, 0.5), (5.40, 0.25), (8.93, 0.12)]
    strikes_per_sec = 21.0
    decay = 9.0  # how fast the gong dies between strikes, and after
    after = 0.6  # the ringing out once the bell stops
    out = []
    amp = 0.0
    next_strike = 0.0
    for i in range(int((secs + after) * RATE)):
        t = i / RATE
        amp *= math.exp(-decay / RATE)
        if t < secs and t >= next_strike:
            amp = min(amp + 0.55, 1.0)
            next_strike += 1.0 / strikes_per_sec
        tone = sum(level * math.sin(TAU * freq * ratio * t) for ratio, level in partials)
        out.append(amp * tone)
    return out


def bells():
    """Three rings of a theater's electric call bell, a short pause between them: the
    call before the curtain."""
    ring = call_bell_ring(1.1)
    step = int(1.6 * RATE)
    out = []
    for k in range(3):
        add_at(out, ring, k * step)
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


def main():
    SOUNDS.mkdir(parents=True, exist_ok=True)
    PATTERNS.mkdir(parents=True, exist_ok=True)
    for name, make in [("01-ding.wav", ding), ("02-bells.wav", bells),
                       ("03-announcement.wav", announcement)]:
        wav(SOUNDS / name, finish(make()))
        print("wrote", (SOUNDS / name).relative_to(ROOT))
    for name, text in [("01-black.svg", solid((0, 0, 0))), ("02-gray-50.svg", solid((128,) * 3)),
                       ("03-white.svg", solid((255,) * 3)), ("04-color-bars.svg", color_bars())]:
        (PATTERNS / name).write_text(text, encoding="utf-8", newline="\n")
        print("wrote", (PATTERNS / name).relative_to(ROOT))


if __name__ == "__main__":
    main()
