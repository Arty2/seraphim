#!/usr/bin/env python3
"""Makes seraphim-demo.mp4 (1080p, 30 fps, no text burned in) and seraphim-demo.srt in
$DEMO_WORK/out from what record.py and say.py left.

The app's windows are cut out of the take and set on petrol blue, as Windows 11 would show
them (round corners, a thin border, a shadow); the pointer, with a ring at each click, is
drawn from the recorded path. `--frame <seconds> <file.png>` saves one frame instead.
"""
import io
import json
import subprocess
import sys
import textwrap
from bisect import bisect_right
from functools import lru_cache
from multiprocessing import Pool
from pathlib import Path

import cairosvg
import numpy as np
import soundfile
from PIL import Image, ImageDraw
from scipy.ndimage import gaussian_filter

from drive import EDGE, PICTURE_H, SCREEN_H, SCREEN_W, WORK, windows
from narration import NARRATION

LOGO = Path(__file__).parents[2] / "assets/icon/seraphim-app.svg"
W, H, FPS = 1920, 1080, 30
PETROL = (16, 72, 88)
RADIUS = 11  # Windows 11's 8 px corners at the take's scale
RING = (76, 194, 255)
PANEL_H = 880  # the Show panel's height once it's detached, in the take
LEAD = 2.0  # before the voice
BLACK, FADE_IN = .5, 3.0  # black at first, then how slowly the picture comes
FADE_OUT = 1.8  # the picture to black, at the end
LOGO_AT, LOGO_FADE = 1.6, 1.4  # the logo: after the picture starts to go; how slowly
PAUSE, HOLD = 3.8, 3.4  # at the end: before the last line, and after it

take = json.loads((WORK / "take.json").read_text())
at = {p["name"]: p["at"] for p in take["parts"]}
ZERO = at["open"] - LEAD  # the film's first moment, on record.py's clock
DARK = at["close"]  # the picture starts to go
SAID = []  # (start, end, text, file), in film time
for part, sentences in zip(take["parts"], (s for _, s in NARRATION)):
    for n, text in enumerate(sentences):
        path = WORK / f"voice/{part['name']}_{n}.wav"
        t = part["at"] + part["starts"][n] - ZERO + (PAUSE if part["name"] == "close" else 0)
        text = text.replace(" |", "")  # the pauses
        SAID.append((t, t + soundfile.info(path).duration, text, path))
LENGTH = SAID[-1][1] + HOLD
END = ZERO + LENGTH
TIMES = [p[0] for p in take["path"]]


def closing():
    """The app's logo in the middle of a black picture."""
    png = cairosvg.svg2png(url=str(LOGO), output_width=1200, output_height=1200)
    logo = Image.open(io.BytesIO(png)).resize((300, 300), Image.BOX)
    out = np.zeros((H, W, 3), np.float32)
    draw_over(out, logo, (W - 300) // 2, (H - 300) // 2)
    return out


def rounded(w, h, grow=0):
    big = Image.new("L", (w * 4, h * 4))
    ImageDraw.Draw(big).rounded_rectangle((0, 0, w * 4 - 1, h * 4 - 1), (RADIUS + grow) * 4, 255)
    return np.asarray(big.resize((w, h), Image.BOX)).astype(np.float32) / 255


@lru_cache(8)
def stage(places):
    """The background with the windows' shadows and borders, for windows at `places`."""
    out = BACK.copy()
    shade = np.zeros((H, W), np.float32)
    for x, y, w, h in places:
        top = y + 14
        shade[top:min(top + h, H), x:x + w] = 1
    out *= 1 - .62 * gaussian_filter(shade, 22)[..., None]
    for x, y, w, h in places:
        edge = rounded(w + 2, h + 2, 1)[..., None]
        area = out[y - 1:y + h + 1, x - 1:x + w + 1]
        area[:] = area * (1 - edge) + np.array((72, 74, 70), np.float32) * edge
    return out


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


def floating(raw, main):
    """The Show panel's rectangle while it floats over the main window, found by the line
    Wine draws along its top: there's no key colour around it to find it by."""
    x0, y0, x1, _ = main
    part = raw[y0 + 40:, x0 + 40:x1 - 40].astype(np.int16)
    white = (part.min(2) > 215) & (part.max(2) < 240)
    for y in np.where(white.sum(1) > 490)[0]:
        edges = np.flatnonzero(np.diff(np.concatenate(([0], white[y], [0]))))
        n = int(np.argmax(edges[1::2] - edges[::2]))
        left, right = edges[2 * n], edges[2 * n + 1]
        if 497 < right - left < 505:
            left, top = x0 + 40 + int(left), y0 + 40 + int(y)
            return left, top, left + int(right - edges[2 * n]), top + PANEL_H
    return None


def lay_over(out, cut, x, y):
    """A window in front of another: its shadow, border and round corners."""
    h, w = cut.shape[:2]
    shade = np.zeros((H, W), np.float32)
    shade[y + 14:y + 14 + h, x:x + w] = 1
    out *= 1 - .62 * gaussian_filter(shade, 22)[..., None]
    edge = rounded(w + 2, h + 2, 1)[..., None]
    area = out[y - 1:y + h + 1, x - 1:x + w + 1]
    area[:] = area * (1 - edge) + np.array((72, 74, 70), np.float32) * edge
    m = mask(w, h)
    out[y:y + h, x:x + w] = out[y:y + h, x:x + w] * (1 - m) + cut * m


def app(raw, t):
    """The take's frame, set on the background."""
    global SEEN, WHOLE
    found = tuple(windows(raw)) or SEEN
    SEEN = found
    places, cuts = [], []
    alone = found[0][2] - found[0][0] < 1000  # the main window is the widget now
    over = None if alone else floating(raw, found[0])
    # Caught half drawn, as it's dragged or as the main window goes: the frame before stays.
    if over:
        WHOLE = raw, over, 0
    elif WHOLE and not alone and WHOLE[2] < 5:
        raw, over, _ = WHOLE
        WHOLE = raw, over, WHOLE[2] + 1
    if over:  # no trace of that line at the round corners
        x0, y0, x1, _ = over
        raw = raw.copy()
        raw[y0 - 1:y0 + 2, x0 - 1:x1 + 1] = raw[y0 - 2, x0 - 1:x1 + 1]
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
    out = stage(tuple(places)).copy()
    for (x, y, w, h), cut in zip(places, cuts):
        m = mask(w, h)
        out[y:y + h, x:x + w] = out[y:y + h, x:x + w] * (1 - m) + cut * m
    if over:
        x0, y0, x1, y1 = over
        lay_over(out, raw[y0 + 2:y1, x0:x1], x0 + SHIFT[0], y0 + 2 + SHIFT[1])
    pointer(out, t)
    return out


def frame(raw, n):
    def eased(k):
        k = min(max(k, 0), 1)
        return k * k * (3 - 2 * k)

    t = ZERO + n / FPS
    light = eased((t - ZERO - BLACK) / FADE_IN) * eased(1 - (t - DARK) / FADE_OUT)
    if light:
        return app(raw, t) * light
    return CLOSING * eased((t - DARK - LOGO_AT) / LOGO_FADE) * eased((END - t - .3) / LOGO_FADE)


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
    global BACK, CLOSING, SHIFT, SEEN, WHOLE, OFFSET
    WHOLE = None
    BACK = np.full((H, W, 3), PETROL, np.float32)
    CLOSING = closing()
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
