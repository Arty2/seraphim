#!/usr/bin/env python3
"""Makes seraphim-demo.mp4 (1080p, 30 fps, no text burned in) and seraphim-demo.srt in
$DEMO_WORK/out from what record.py and say.py left.

The app's windows are cut out of the take and set on a green that looks scanned from an old
tape, as Windows 11 would show them (round corners, a thin border, a shadow); the pointer, with a ring at each click, is
drawn from the recorded path. `--frame <seconds> <file.png>` saves one frame instead.
"""
import json
import subprocess
import sys
import textwrap
from bisect import bisect_right
from functools import lru_cache
from multiprocessing import Pool

import numpy as np
import soundfile
from PIL import Image, ImageDraw, ImageFont
from scipy.ndimage import gaussian_filter

from drive import EDGE, PICTURE_H, SCREEN_H, SCREEN_W, WORK, windows
from narration import NARRATION, URL

W, H, FPS = 1920, 1080, 30
RADIUS = 11  # Windows 11's 8 px corners at the take's scale
GREEN, GOLD = (82, 93, 52), (212, 168, 48)  # the film opens on one and ends on the other
PAPER, INK = (238, 241, 224), (44, 34, 6)  # the title on green, the address on gold
SCAN = 1.0  # how strong the scanning artifacts are: 0 is a plain colour
LIGHT = "/usr/share/fonts/opentype/inter/Inter-Light.otf"
REGULAR = "/usr/share/fonts/opentype/inter/Inter-Regular.otf"
RING = (76, 194, 255)
LEAD, DISSOLVE = 2.4, 1.6  # the title alone before the voice; title to app
ADDRESS, HOLD = 2.2, 4.0  # gold to the last line; how long the address stays after it

take = json.loads((WORK / "take.json").read_text())
at = {p["name"]: p["at"] for p in take["parts"]}
ZERO = at["open"] - LEAD  # the film's first moment, on record.py's clock
SHOW = at["layout"] - DISSOLVE  # the title gives way to the app
DARK = at["close"]  # the app gives way to gold
SAID = []  # (start, end, text, file), in film time
for part, sentences in zip(take["parts"], (s for _, s in NARRATION)):
    for n, text in enumerate(sentences):
        path = WORK / f"voice/{part['name']}_{n}.wav"
        t = part["at"] + part["starts"][n] - ZERO + (ADDRESS if part["name"] == "close" else 0)
        text = text.replace(" |", "")  # the pauses
        SAID.append((t, t + soundfile.info(path).duration, text, path))
LENGTH = SAID[-1][1] + HOLD
TIMES = [p[0] for p in take["path"]]


def smooth(x):
    x = min(max(x, 0), 1)
    return x * x * (3 - 2 * x)


def tracking(s):
    """The slip of the tape at `s`: its middle row and strength, or None between slips."""
    turn, t = divmod(s + 4.4, 6.5)
    if t > .9:
        return None
    y = np.random.default_rng(int(turn) + 40).uniform(.08, .8) * H
    return y + 130 * t, np.sin(np.pi * t / .9)


def scanned(colour, s, strength):
    """The picture's ground at film time `s`: `colour` as an old scanner or tape shows it.

    Scan lines, a bright band rolling down, grain, short dropouts, and now and then a slip
    of the tracking. The same `s` gives the same picture, whichever process draws it.
    """
    colour = np.array(colour, np.float32)
    k = SCAN * strength
    if k <= 0:
        return np.broadcast_to(colour, (H, W, 3)).copy()
    rng = np.random.default_rng(round(s * FPS))
    y = np.arange(H, dtype=np.float32)
    lines = np.where(y % 4 < 2, .05, -.09)
    roll = (y - (s * 150) % (H + 700) + 350) / 120  # the band, from above to below the picture
    band = .17 * np.exp(-np.where(roll > 0, roll * 3, roll) ** 2)
    hum = .022 * np.sin(y / 97 - s * 2.1) + rng.normal(0, .005)
    light = np.repeat((lines + band + hum)[:, None], W, 1)
    grain = rng.normal(0, .035, (H // 2, W // 4)).astype(np.float32)
    light += grain.repeat(2, 0).repeat(4, 1)
    slip = tracking(s)
    spots = [(rng.uniform(0, H), rng.uniform(.10, .30)) for _ in range(rng.poisson(5))]
    if slip:
        mid, much = slip
        light += (.10 * much * np.exp(-((y - mid) / 34) ** 2))[:, None]
        spots += [(rng.normal(mid, 20), rng.uniform(.15, .6) * much) for _ in range(70)]
    for row, bright in spots:  # dropouts: a bright start with a tail
        row = int(row) // 2 * 2
        if 0 <= row < H - 1:
            x, long = int(rng.uniform(-100, W)), int(rng.uniform(30, 420))
            x0, x1 = max(x, 0), min(x + long, W)
            if x0 < x1:
                light[row:row + 2, x0:x1] += bright * (1 - (np.arange(x0, x1) - x) / long)
    return colour * (1 + k * light[..., None])


def words(text, font, size, spacing):
    """Where a line of letterspaced text in the middle covers the picture, 0 to 1."""
    img = Image.new("L", (W, H))
    draw, face = ImageDraw.Draw(img), ImageFont.truetype(font, size)
    wide = sum(draw.textlength(c, face) + spacing for c in text) - spacing
    x = (W - wide) / 2
    for c in text:
        draw.text((x, H / 2), c, 255, face, anchor="lm")
        x += draw.textlength(c, face) + spacing
    return np.asarray(img).astype(np.float32) / 255


def written(ground, cover, colour, s, k):
    """`ground` with text in `colour`, `k` of the way in, on the same scan lines."""
    if k <= 0:
        return ground
    slip = tracking(s)
    if slip:  # the slip pulls the rows it crosses sideways
        y = np.arange(H)
        pull = 16 * SCAN * slip[1] * np.exp(-((y - slip[0]) / 26) ** 2)
        cover = cover.copy()
        for row in np.where(pull > .5)[0]:
            cover[row] = np.roll(cover[row], int(pull[row]))
    line = np.where(np.arange(H) % 4 < 2, 1, 1 - .13 * SCAN)[:, None, None]
    a = cover[..., None] * k
    return ground * (1 - a) + np.array(colour, np.float32) * line * a


def rounded(w, h, grow=0):
    big = Image.new("L", (w * 4, h * 4))
    ImageDraw.Draw(big).rounded_rectangle((0, 0, w * 4 - 1, h * 4 - 1), (RADIUS + grow) * 4, 255)
    return np.asarray(big.resize((w, h), Image.BOX)).astype(np.float32) / 255


@lru_cache(8)
def stage(places):
    """What windows at `places` do to the ground: how much of it their shadows leave, and
    where their borders are."""
    shade = np.zeros((H, W), np.float32)
    for x, y, w, h in places:
        top = y + 14
        shade[top:min(top + h, H), x:x + w] = 1
    left = 1 - .62 * gaussian_filter(shade, 22)[..., None]
    border = np.zeros((H, W, 1), np.float32)
    for x, y, w, h in places:
        edge = rounded(w + 2, h + 2, 1)[..., None]
        area = border[y - 1:y + h + 1, x - 1:x + w + 1]
        area[:] = np.maximum(area, edge)
    return left * (1 - border), border * np.array((72, 74, 70), np.float32)


mask = lru_cache(8)(lambda w, h: rounded(w, h)[..., None])


def draw_over(out, img, x, y):
    """An RGBA image over `out`, cut at the edges."""
    a = np.asarray(img).astype(np.float32)
    x0, y0 = max(x, 0), max(y, 0)
    x1, y1 = min(x + a.shape[1], W), min(y + a.shape[0], H)
    if x0 < x1 and y0 < y1:
        a = a[y0 - y:y1 - y, x0 - x:x1 - x]
        alpha = a[..., 3:] / 255
        out[y0:y1, x0:x1] = out[y0:y1, x0:x1] * (1 - alpha) + a[..., :3] * alpha


def pointer(out, t):
    i = max(bisect_right(TIMES, t) - 1, 0)
    _, x, y = take["path"][i]
    x, y = x + SHIFT[0], y + SHIFT[1]
    # Rings: one opening at each press, and a steady one while the button is held.
    size, ss = 150, 3
    rings = Image.new("RGBA", (size * ss, size * ss))
    draw, held = ImageDraw.Draw(rings), None
    ox, oy = int(x) - size // 2, int(y) - size // 2
    cx, cy = (x - ox) * ss, (y - oy) * ss

    def ring(r, wide, alpha, fill=0):
        box = [v * 1.0 for v in (cx - r * ss, cy - r * ss, cx + r * ss, cy + r * ss)]
        draw.ellipse(box, fill=(*RING, int(fill)) if fill else None,
                     outline=(*RING, int(alpha)), width=round(wide * ss))

    for when, down in take["clicks"]:
        if when > t:
            break
        held = when if down else None
        if down and t - when < .75:
            k = (t - when) / .75
            ring(14 + 46 * (1 - (1 - k) ** 3), 5 - 3 * k, 255 * (1 - k), 90 * (1 - k))
    if held and t - held > .2:
        ring(24, 3.5, 230, 45)
    if rings.getbbox():
        draw_over(out, rings.resize((size, size), Image.BOX), ox, oy)
    ss, k = 4, 1.55
    arrow = [(0, 0), (0, 16.4), (3.8, 12.9), (6.4, 18.8), (9.1, 17.6), (6.5, 11.9), (11.7, 11.6)]
    fx, fy = x - int(x), y - int(y)
    img = Image.new("RGBA", (40 * ss, 50 * ss))
    pts = [((px * k + 6 + fx) * ss, (py * k + 6 + fy) * ss) for px, py in arrow]
    draw = ImageDraw.Draw(img)
    draw.line(pts + pts[:2], (20, 22, 18, 255), round(3.4 * ss), "curve")
    draw.polygon(pts, (255, 255, 255, 255))
    draw_over(out, img.resize((40, 50), Image.BOX), int(x) - 6, int(y) - 6)


def app(raw, t, ground):
    """The take's frame, set on `ground`."""
    global SEEN
    found = tuple(windows(raw)) or SEEN
    SEEN = found
    places, cuts = [], []
    for x0, y0, x1, y1 in found:
        y0 += 1  # the window frame's own top line, which Wine shows white
        x, y = x0 + SHIFT[0], y0 + SHIFT[1]
        w, h = x1 - x0, y1 - y0
        if w < 1000:  # the widget and the Show panel: never at the picture's edge
            h = min(h, H - 2 * EDGE)
            x = min(max(x, EDGE), W - EDGE - w)
            y = min(max(y, EDGE), H - EDGE - h)
        places.append((int(x), int(y), int(w), int(h)))
        cuts.append(raw[y0:y0 + h, x0:x1])
    left, border = stage(tuple(places))
    out = ground * left + border
    for (x, y, w, h), cut in zip(places, cuts):
        m = mask(w, h)
        out[y:y + h, x:x + w] = out[y:y + h, x:x + w] * (1 - m) + cut * m
    pointer(out, t)
    return out


def frame(raw, n):
    s = n / FPS
    t = ZERO + s
    if t >= DARK + 1.6:  # gold, plain again at the very end
        leaving = smooth((s - LENGTH + 1.6) / 1.0)
        gold = scanned(GOLD, s, 1 - leaving)
        return written(gold, END, INK, s, smooth((t - DARK - 2.0) / 1.2) * (1 - leaving))
    green = scanned(GREEN, s, smooth(s / 1.2))  # plain at the very start
    k = smooth((t - SHOW) / DISSOLVE)
    out = written(green, TITLE, PAPER, s, smooth((s - .7) / 1.4) * (1 - k))
    if k:
        out = out * (1 - k) + app(raw, t, green) * k
    gold = smooth((t - DARK) / 1.5)
    return out * (1 - gold) + scanned(GOLD, s, 1) * gold if gold else out


def reader(first, count):
    size = f"scale={SCREEN_W}:{SCREEN_H}"
    return subprocess.Popen(
        ["ffmpeg", "-loglevel", "error", "-ss", f"{max(first, 0) / FPS + .001:.3f}",
         "-i", str(WORK / "take.mkv"), "-frames:v", str(count), "-vf", size, "-r", str(FPS),
         "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)


def read(pipe):
    data = pipe.stdout.read(SCREEN_W * SCREEN_H * 3)
    if len(data) < SCREEN_W * SCREEN_H * 3:
        return None
    return np.frombuffer(data, np.uint8).reshape(SCREEN_H, SCREEN_W, 3)


def set_up():
    global TITLE, END, SHIFT, SEEN, OFFSET
    TITLE = words("SERAPHIM", LIGHT, 92, 22)
    END = words(URL, REGULAR, 54, 1.5)
    # The frame where the mark appears, so film frame n is take frame n + OFFSET.
    src = reader(0, 5 * FPS)
    n = 0
    while (raw := read(src))[SCREEN_H - 20, 1895].tolist() != [0, 255, 0]:
        n += 1
    src.kill()
    OFFSET = round(n - (take["marked"] - ZERO) * FPS)
    SEEN = tuple(windows(raw[:PICTURE_H]))
    x0, y0, x1, y1 = SEEN[0]
    SHIFT = ((W - x1 - x0) // 2, (H - y1 - y0 - 1) // 2)  # its window, in the middle


def render(job):
    k, first, last = job
    set_up()
    path = WORK / f"segment{k}.mp4"
    src = reader(first + OFFSET, last - first)
    ahead = -(first + OFFSET) if first + OFFSET < 0 else 0
    enc = subprocess.Popen(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
         "-video_size", f"{W}x{H}", "-framerate", str(FPS), "-i", "-",
         "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-c:v", "libx264",
         "-preset", "fast", "-crf", "17", "-pix_fmt", "yuv420p", "-colorspace", "bt709",
         "-color_primaries", "bt709", "-color_trc", "bt709", "-threads", "1", str(path)],
        stdin=subprocess.PIPE)
    raw = None
    for n in range(first, last):
        if n - first >= ahead:
            got = read(src)
            raw = raw if got is None else got
        img = frame(raw[:PICTURE_H] if raw is not None else None, n)
        enc.stdin.write(np.clip(img + .5, 0, 255).astype(np.uint8).tobytes())
    enc.stdin.close()
    enc.wait()
    src.kill()
    return path


def sound(path):
    rate = 48000
    voice = np.zeros(int(LENGTH * rate), np.float32)
    for start, _, _, file in SAID:
        a = soundfile.read(file, dtype="float32")[0]
        i = int(start * rate)
        voice[i:i + len(a)] += a[:len(voice) - i]
    music = np.zeros((len(voice), 2), np.float32)
    a = soundfile.read(WORK / "app.wav", dtype="float32")[0]
    i = int((take["sound"] - ZERO) * rate)
    a, i = (a[-i:], 0) if i < 0 else (a, i)
    a = a[:len(music) - i]
    music[i:i + len(a)] = a
    # The app's sound steps back while the narrator speaks, and leaves with the picture.
    # (The panic button has muted it before; the demo leaves the PC's own mute alone.)
    speaking = gaussian_filter((np.abs(voice[::480]) > .01).astype(np.float32), 25)
    level = np.interp(np.arange(len(voice)), np.arange(len(speaking)) * 480,
                      .5 - .34 * np.clip(speaking * 1.6, 0, 1))
    panic = [t for t, down in take["clicks"] if down and t < at["dark"]][-1] - ZERO
    s = np.arange(len(voice)) / rate
    level *= np.clip(1 - (s - panic) / 1.2, 0, 1)
    soundfile.write(path, voice[:, None] + music * level[:, None], rate)


def subtitles(path):
    def stamp(s):
        ms = round(s * 1000)
        return f"{ms // 3600000:02}:{ms // 60000 % 60:02}:{ms // 1000 % 60:02},{ms % 1000:03}"

    out = []
    for i, (start, end, text, _) in enumerate(SAID):
        until = min(end + .6, SAID[i + 1][0] - .08 if i + 1 < len(SAID) else end + 2)
        lines = textwrap.wrap(text, 42)
        if len(lines) == 2:  # even halves rather than a word on its own
            lines = textwrap.wrap(text, len(text) // 2 + 6)
        out.append(f"{i + 1}\n{stamp(start)} --> {stamp(until)}\n" + "\n".join(lines) + "\n")
    path.write_text("\n".join(out), encoding="utf-8")


def main():
    if "--frame" in sys.argv:
        secs, file = sys.argv[sys.argv.index("--frame") + 1:][:2]
        set_up()
        n = round(float(secs) * FPS)
        raw = read(reader(n + OFFSET, 1))
        raw = raw[:PICTURE_H] if raw is not None else None  # past the end of the take
        img = np.clip(frame(raw, n), 0, 255).astype(np.uint8)
        Image.fromarray(img).save(file)
        return
    out = WORK / "out"
    out.mkdir(exist_ok=True)
    total, jobs = round(LENGTH * FPS), 16
    cuts = [round(total * k / jobs) for k in range(jobs + 1)]
    with Pool(4) as pool:
        parts = pool.map(render, [(k, cuts[k], cuts[k + 1]) for k in range(jobs)], 1)
    (WORK / "segments.txt").write_text("".join(f"file '{p}'\n" for p in parts))
    sound(WORK / "mix.wav")
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0",
         "-i", str(WORK / "segments.txt"), "-i", str(WORK / "mix.wav"), "-c:v", "copy",
         "-af", "loudnorm=I=-16:TP=-1.5:LRA=11", "-ar", "48000", "-c:a", "aac", "-b:a", "192k",
         "-movflags", "+faststart", str(out / "seraphim-demo.mp4")], check=True)
    for p in parts:
        p.unlink()
    subtitles(out / "seraphim-demo.srt")
    print(f"{out}/seraphim-demo.mp4, {LENGTH:.1f} s")


if __name__ == "__main__":
    main()
