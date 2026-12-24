"""Starts Seraphim's demo in Wine on a virtual X display, and works its mouse and keys."""
import os
import shutil
import subprocess
import time
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage
from Xlib import X, XK, display
from Xlib.error import DisplayError
from Xlib.ext import xtest

WORK = Path(os.environ.get("DEMO_WORK", Path.home() / ".cache/seraphim-demo-video"))
DISPLAY = os.environ.get("DEMO_DISPLAY", ":77")
# Taller than the picture: Wine's own taskbar stays below it, out of sight.
SCREEN_W, SCREEN_H, PICTURE_H = 1920, 1140, 1100
KEY = (255, 0, 255)  # the desktop behind the windows, cut out by compose.py
WINDOW = (64, 45, 1856, 1035)  # where the app's window goes: left, top, right, bottom
EDGE = 60  # the widget and the Show panel stay this far from the picture's edges


def wine(*args, wait=True):
    # A clean environment: Wine 9 aborts at start with some inherited variables.
    env = {"HOME": os.environ["HOME"], "PATH": "/usr/bin:/bin", "DISPLAY": DISPLAY,
           "WINEPREFIX": str(WORK / "wine"), "WINEDEBUG": "-all", "WGPU_BACKEND": "vulkan"}
    info = subprocess.run(["pactl", "info"], capture_output=True, text=True).stdout
    for line in info.splitlines():
        if line.startswith("Server String: "):
            env["PULSE_SERVER"] = "unix:" + line.split(": ", 1)[1].removeprefix("unix:")
            env["PULSE_COOKIE"] = str(Path.home() / ".config/pulse/cookie")
    exe = "/usr/lib/wine/wineserver" if args[0] == "wineserver" else "/usr/lib/wine/wine64"
    args = args[1:] if args[0] == "wineserver" else args
    run = subprocess.run if wait else subprocess.Popen
    return run([exe, *args], env=env, cwd=WORK, stdout=subprocess.DEVNULL,
               stderr=subprocess.DEVNULL, start_new_session=True)


class Hands:
    """The pointer and the keys. Every move and click is logged for compose.py."""

    def __init__(self):
        self.d = display.Display(DISPLAY)
        self.root = self.d.screen().root
        self.x, self.y = 960.0, 560.0
        self.path, self.clicks = [], []

    def _to(self, x, y):
        self.x, self.y = x, y
        xtest.fake_input(self.d, X.MotionNotify, x=round(x), y=round(y))
        self.d.sync()
        self.path.append((time.monotonic(), float(x), float(y)))

    def move(self, x, y, secs=None):
        """Glides there, slowing at both ends, on a slightly bent path."""
        x0, y0 = self.x, self.y
        dist = float(np.hypot(x - x0, y - y0))
        secs = secs or min(1.6, .55 + dist / 1100)
        start = time.monotonic()
        while (k := (time.monotonic() - start) / secs) < 1:
            e = k * k * k * (k * (6 * k - 15) + 10)
            bend = np.sin(np.pi * e) * dist * .05
            nx, ny = (-(y - y0) / dist, (x - x0) / dist) if dist else (0, 0)
            self._to(x0 + (x - x0) * e + nx * bend, y0 + (y - y0) * e + ny * bend)
            time.sleep(1 / 90)
        self._to(x, y)

    def button(self, down, which=1):
        xtest.fake_input(self.d, X.ButtonPress if down else X.ButtonRelease, which)
        self.d.sync()
        if which == 1:
            self.clicks.append((time.monotonic(), down))

    def click(self, x, y, secs=None):
        self.move(x, y, secs)
        time.sleep(.3)
        self.button(True)
        time.sleep(.09)
        self.button(False)

    def double_click(self, x, y, secs=None):
        self.move(x, y, secs)
        time.sleep(.3)
        for _ in range(2):
            self.button(True)
            time.sleep(.06)
            self.button(False)
            time.sleep(.09)

    def drag(self, x, y, secs=1.2):
        """From where the pointer is."""
        self.button(True)
        time.sleep(.25)
        self.move(x, y, secs)
        time.sleep(.3)
        self.button(False)

    def scroll(self, notches):
        for _ in range(abs(notches)):
            self.button(True, 5 if notches > 0 else 4)
            self.button(False, 5 if notches > 0 else 4)
            time.sleep(.07)

    def key(self, combo):
        codes = [self.d.keysym_to_keycode(XK.string_to_keysym(k)) for k in combo.split("+")]
        for c in codes:
            xtest.fake_input(self.d, X.KeyPress, c)
        for c in reversed(codes):
            xtest.fake_input(self.d, X.KeyRelease, c)
        self.d.sync()

    def type(self, text):
        for c in text:
            self.key(c)
            time.sleep(.28)

    def grab(self):
        raw = self.root.get_image(0, 0, SCREEN_W, PICTURE_H, X.ZPixmap, 0xFFFFFFFF)
        return np.frombuffer(raw.data, np.uint8).reshape(PICTURE_H, SCREEN_W, 4)[..., 2::-1]

    def save(self, name):
        Image.fromarray(self.grab()).save(WORK / name)


def windows(frame):
    """The rectangles of the windows over the key colour, largest first."""
    mask = ~((frame[..., 0] > 250) & (frame[..., 1] < 5) & (frame[..., 2] > 250))
    labels, _ = ndimage.label(mask[::2, ::2])
    out = []
    for ys, xs in ndimage.find_objects(labels):
        x0, x1 = max(xs.start * 2 - 2, 0), min(xs.stop * 2 + 2, frame.shape[1])
        y0, y1 = max(ys.start * 2 - 2, 0), min(ys.stop * 2 + 2, frame.shape[0])
        part = mask[y0:y1, x0:x1]
        rows, cols = np.where(part.mean(1) > .5)[0], np.where(part.mean(0) > .5)[0]
        if len(rows) > 60 and len(cols) > 60:
            out.append((x0 + cols[0], y0 + rows[0], x0 + cols[-1] + 1, y0 + rows[-1] + 1))
    return sorted(out, key=lambda r: -(r[2] - r[0]) * (r[3] - r[1]))


def start():
    """The app running, with its window at WINDOW."""
    if subprocess.run(["pactl", "info"], capture_output=True).returncode:
        subprocess.run(["pulseaudio", "--start", "--exit-idle-time=-1"], check=True)
    sinks = subprocess.run(["pactl", "list", "short", "sinks"], capture_output=True, text=True)
    if "demo_out" not in sinks.stdout:
        subprocess.run(["pactl", "load-module", "module-null-sink", "sink_name=demo_out"],
                       check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["pactl", "set-default-sink", "demo_out"], check=True)
    try:
        display.Display(DISPLAY).close()
    except (OSError, DisplayError):
        subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", f"{SCREEN_W}x{SCREEN_H}x24"],
                         start_new_session=True, stderr=subprocess.DEVNULL)
        time.sleep(1.5)
    wine("wineserver", "-k")
    time.sleep(.5)
    # The demo's settings folder is named after its process, whose number comes round again.
    for old in (WORK / "wine/drive_c/users").glob("*/Temp/seraphim-demo-*"):
        shutil.rmtree(old)
    exe = "Z:" + str(WORK / "app/seraphim.exe").replace("/", "\\")
    wine("explorer", f"/desktop=demo,{SCREEN_W}x{SCREEN_H}", exe, "--demo", wait=False)
    hands = Hands()
    for _ in range(60):
        time.sleep(.5)
        found = windows(hands.grab())
        if found and found[0][2] - found[0][0] > 800:
            break
    else:
        raise SystemExit("the app's window didn't open")
    time.sleep(2)
    x0, y0, _, _ = windows(hands.grab())[0]
    grip = (x0 + 1240, y0 + 14)  # the title bar, right of its buttons
    hands.move(*grip, .2)
    hands.drag(grip[0] + WINDOW[0] - x0, grip[1] + WINDOW[1] - y0, .5)
    time.sleep(.6)
    _, _, x1, y1 = windows(hands.grab())[0]
    hands.move(x1 - 3, y1 - 3, .4)
    hands.drag(WINDOW[2] - 3, WINDOW[3] - 3, .6)
    time.sleep(1)
    time.sleep(1)
    # Real sizes (cm) instead of pixels: at this window size, the captions under displays 2
    # and 4 run into each other in pixels.
    hands.move(691, 161, .4)
    time.sleep(.5)
    before = hands.grab()[140:185, 665:725]
    for _ in range(4):  # the first click after a resize can go unheard
        hands.click(691, 161, .2)
        time.sleep(1)
        after = hands.grab()[140:185, 665:725]
        if np.abs(after[:, -3:].astype(int) - before[:, -3:]).sum() > 500:  # "cm" is wider
            break
    hands.path.clear()
    hands.clicks.clear()
    return hands


def stop():
    wine("wineserver", "-k")
