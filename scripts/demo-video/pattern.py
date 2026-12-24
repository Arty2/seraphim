#!/usr/bin/env python3
"""Draws the woodcut-style background tiles, which repeat seamlessly.

  linked-rings.svg     rings interlaced in rows
  shippo.svg           "seven treasures", rings on a grid woven with those between them
  linked-seraphim.svg  the app's icon, seven eyes, each linked to the icons around it

Everything is drawn again one tile to every side, so what crosses an edge comes back in on
the other. Same seed, same tiles.  Usage: pattern.py [folder]
"""
import math
import random
import sys
from pathlib import Path

GREEN = ("#525d34", "#eef1e0")  # the ground, and what is printed on it
BLACK = ("#1a1a1a", "#76726a")  # the cream toned down, to stay behind what is on it


def wobble(rng):
    """A hand-cut edge: a few slow waves and a little chatter, closing on itself."""
    waves = [(n, rng.uniform(.5, 1.6), rng.uniform(0, 6.3)) for n in (3, 7, 13, 29, 47)]
    return lambda t: sum(a * math.sin(n * t + p) for n, a, p in waves) * .55


def poly(points):
    return "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in points) + "Z"


def tile(name, w, h, r, width, gap, rings, links, dot=0.0, dots=(),
         least=.2, wear=1, colours=GREEN):
    """`rings`: centres. `links`: (over, under, dx, dy, side), one crossing of two rings, where
    `under` stands dx, dy away and `side` (1, -1) picks the crossing. `dot`: a pupil's radius. `dots`:
    pupils without a ring. `least`: the shortest a crossing's upper arc reaches each way,
    radians. `wear`: how much of the print is missing."""
    ground, ring = colours
    rng = random.Random(7)
    around = [(i * w, j * h) for i in (-1, 0, 1) for j in (-1, 0, 1)]
    edges = [(wobble(rng), wobble(rng)) for _ in rings]
    pupils = [wobble(rng) for _ in rings]

    def near(x, y, reach):
        return -reach < x < w + reach and -reach < y < h + reach

    def band(k, dx, dy, a0=0.0, a1=math.tau, extra=0.0):
        (cx, cy), (out, inn) = rings[k], edges[k]
        n = max(10, int((a1 - a0) / math.tau * 160))
        ts = [a0 + (a1 - a0) * i / n for i in range(n + 1)]

        def side(f, sign):
            rs = [r + sign * (width / 2 + extra) + f(t) for t in ts]
            return [(cx + dx + q * math.cos(t), cy + dy + q * math.sin(t))
                    for q, t in zip(rs, ts)]

        o, i = side(out, 1), side(inn, -1)
        return poly(o) + poly(i[::-1]) if a1 - a0 >= math.tau else poly(o + i[::-1])

    pale, over = [], []
    for k, (cx, cy) in enumerate(rings):
        for dx, dy in around:
            if not near(cx + dx, cy + dy, r + width):
                continue
            pale.append(band(k, dx, dy))
            if dot:
                ts = [math.tau * i / 40 for i in range(40)]
                pale.append(poly([(cx + dx + (dot + pupils[k](t)) * math.cos(t),
                                   cy + dy + (dot + pupils[k](t)) * math.sin(t)) for t in ts]))
    for x, y in dots:
        edge = wobble(rng)
        ts = [math.tau * i / 40 for i in range(40)]
        pale += [poly([(x + dx + (dot + edge(t)) * math.cos(t),
                        y + dy + (dot + edge(t)) * math.sin(t)) for t in ts])
                 for dx, dy in around if near(x + dx, y + dy, 2 * dot)]
    for a, b, ox, oy, side in links:
        (x0, y0), (x1, y1) = rings[a], (rings[b][0] + ox, rings[b][1] + oy)
        d = math.hypot(x1 - x0, y1 - y0)
        half = math.sqrt(r * r - d * d / 4)
        px = (x0 + x1) / 2 + side * half * (y1 - y0) / d
        py = (y0 + y1) / 2 - side * half * (x1 - x0) / d
        t = math.atan2(py - y0, px - x0)
        # The flatter the rings cross, the longer they lie on each other.
        span = min(max(.19 / math.sin(math.acos(1 - d * d / (2 * r * r))), least), .4)
        for dx, dy in around:
            if near(px + dx, py + dy, r):
                over.append((band(a, dx, dy, t - span, t + span, gap),
                             band(a, dx, dy, t - span - .06, t + span + .06)))

    # Speckle: where the block didn't print, in short upright smears.
    specks = []
    for _ in range(round(w * h / 27000 * wear)):
        cx, cy, tall = rng.uniform(0, w), rng.uniform(0, h), rng.uniform(30, 90)
        for _ in range(rng.randint(8, 22)):
            x, y = cx + rng.gauss(0, 13), cy + rng.gauss(0, tall * .5)
            q = rng.uniform(1.2, 4.6)
            pts = [(x + q * rng.uniform(.5, 1.2) * math.cos(k * math.tau / 6),
                    y + q * rng.uniform(.7, 1.9) * math.sin(k * math.tau / 6)) for k in range(6)]
            specks += [poly([(a + dx, b + dy) for a, b in pts]) for dx, dy in around
                       if near(x + dx, y + dy, 10)]

    svg = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" '
           f'width="{w:g}" height="{h:g}">', f'<rect width="{w:g}" height="{h:g}" '
           f'fill="{ground}"/>', f'<g fill="{ring}">', f'<path d="{"".join(specks)}"/>']
    svg += [f'<path fill-rule="evenodd" d="{p}"/>' for p in pale]
    svg.append("</g>")
    svg += [f'<path fill="{ground}" d="{cut}"/><path fill="{ring}" d="{arc}"/>'
            for cut, arc in over]
    svg.append("</svg>")
    path = Path(sys.argv[1] if len(sys.argv) > 1 else ".") / name
    path.write_text("\n".join(svg) + "\n")


def linked_rings():
    w, h = 840, 1120
    # Three rings; the tile's other half mirrors them, so the rows touch.
    top = [(230, 340), (745, 340), (486, 215)]
    links = []
    for a, b, dx, side in [(0, 2, 0, 1), (2, 0, 0, 1), (2, 1, 0, 1), (1, 2, 0, 1),
                           (1, 0, w, 1), (0, 1, -w, 1)]:
        links += [(a, b, dx, 0, side), (a + 3, b + 3, dx, 0, -side)]
    rings = top + [(x, h - y) for x, y in top]
    tile("linked-rings.svg", w, h, 200, 42, 9, rings, links)


def shippo():
    w = 604
    r = .44 * w
    rings = [(w / 4, w / 4), (w * 3 / 4, w * 3 / 4)]
    # Each ring goes over the first of its two crossings with every neighbour, and under the
    # second: over, under, over, all the way round.
    links = []
    for ox in (0, -w):
        for oy in (0, -w):
            links += [(0, 1, ox, oy, 1), (1, 0, -ox, -oy, 1)]
    tile("shippo.svg", w, w, r, .062 * w, 6, rings, links, least=.125, wear=2.2,
         colours=BLACK)


def linked_seraphim():
    # In the units of the icon (assets/icon/seraphim.svg, 32 wide), times `k`. Its eyes stand
    # further apart than the icon's, with finer bands: each has space around it.
    k = 22
    step, r, width, dot = 10.25 * k, 4.3 * k, 1.12 * k, 1.5 * k
    reach = 6.9 * k  # between linked eyes: the band just clears the other's pupil
    w = 2 * step + reach
    h = w * math.sqrt(3)
    centres = [(w / 4, h / 4), (w * 3 / 4, h * 3 / 4)]
    rings, links = [], []
    for cx, cy in centres:
        rings += [(cx, cy)] + [(cx + step * math.cos(i * math.pi / 3),
                                cy + step * math.sin(i * math.pi / 3)) for i in range(6)]
    # A pupil alone in each green gap, between three icons.
    dots = [(cx, cy + s * w / math.sqrt(3)) for cx, cy in centres for s in (1, -1)]
    # Each icon's eye at angle i meets the opposite eye (i + 3) of the icon on that side.
    for me in (0, 1):
        for i in (0, 1, 2):
            a = i * math.pi / 3
            tx, ty = centres[me][0] + w * math.cos(a), centres[me][1] + w * math.sin(a)
            you = me if i == 0 else 1 - me
            dx, dy = round((tx - centres[you][0]) / w) * w, round((ty - centres[you][1]) / h) * h
            mine, yours = me * 7 + 1 + i, you * 7 + 1 + i + 3
            links += [(mine, yours, dx, dy, 1), (yours, mine, -dx, -dy, 1)]
    tile("linked-seraphim.svg", w, h, r, width, .38 * k, rings, links, dot, dots)


linked_rings()
shippo()
linked_seraphim()
