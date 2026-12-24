#!/usr/bin/env python3
"""Plays the demo and records it: $DEMO_WORK/take.mkv, app.wav (its sound) and take.json.

Each part of narration.py has its actions here. A part starts once the one before has both
finished its actions and had time to be spoken; take.json keeps when each began, the
pointer's path and the clicks, for compose.py. `--stills` saves a picture after each part
instead, without waiting for the voice, to check the places clicked after an app update.
"""
import json
import subprocess
import sys
import threading
import time
import wave

import soundfile

import drive
from narration import NARRATION

BREATH = .95  # between sentences
REST = 1.1  # between parts

# Places in the app's window, as they are in a --stills picture.
VIEW, INTERACTIVE, TO_WIDGET = (441, 84), (740, 84), (1821, 84)
TIMER_FIELD, NEXT_ON = (300, 607), (186, 439)
HILL_TITLE, HILL_DROP = (1640, 490), (1085, 392)
MAXIMIZE_TICK = (1428, 772)  # in the menu a right-click at HILL_TITLE opens
# Display 1's mark (the audience sees it) and its eye (blackout).
MARK, EYE = (967, 341), (1220, 349)
# The Show panel: the button that detaches it, where it is held and put, then its close button.
DETACH, PANEL_GRIP, PANEL_PUT, PANEL_CLOSE = (543, 161), (430, 161), (990, 141), (1163, 144)
# In the Show panel, scrolled to its end.
PANEL, COLOR_BARS, PATTERN_LIVE = (400, 800), (457, 832), (532, 707)
# The panic button, with the Show panel gone (it is closed for the widget).
SHOW_PANEL, MUSIC, PANIC = (107, 161), (107, 288), (181, 924)

# The Inspector, with the Show panel gone, and display 2 with the Inspector open.
INSPECTOR, INSPECTOR_OPEN, DISPLAY_2 = (1813, 161), (1387, 161), (1210, 560)
SETTINGS, SPECS = (1484, 267), (1572, 267)
ORIENTATION, PORTRAIT, APPLY, DISCARD = (1719, 845), (1668, 681), (1772, 1002), (1667, 1002)
BRIGHTNESS, DIMMER = (1736, 758), (1650, 758)  # its slider, with the settings scrolled down


def is_full(h):
    found = drive.windows(h.grab())
    return bool(found) and found[0][2] - found[0][0] > 1000


def switch(h, place, full, secs):
    """Clicks `place(h)` until the app is in its full window, or in the widget: now and then
    Wine doesn't hear a click."""
    for _ in range(3):
        h.click(*place(h), secs)
        for _ in range(8):
            time.sleep(.2)
            if is_full(h) == full:
                return
    raise SystemExit("the app didn't change between its window and the widget")


def is_blue(h, x, y, size):
    """Whether something in this square has the app's blue: a button that's on, a tick."""
    part = h.grab()[y:y + size, x:x + size].astype(int)
    return ((part[..., 2] > 200) & (part[..., 0] < 100)).sum() > 20


def open_panel(h):
    x, y = SHOW_PANEL
    for _ in range(3):
        if is_blue(h, x - 24, y - 24, 48):
            return
        h.click(x, y, .4)
        h.move(x + 700, y + 40, .3)
        time.sleep(1)
    raise SystemExit("the Show panel didn't open")


def to_widget(h, secs):
    switch(h, lambda _: TO_WIDGET, False, secs)


def to_full(h, secs):
    def button(h):
        x0, y0, x1, _ = min(drive.windows(h.grab()), key=lambda w: -w[0])
        return x1 - 36, y0 + 34
    switch(h, button, True, secs)


def part_open(h):
    h.move(1240, 990, 2.5)


def part_layout(h):
    h.move(790, 460, 1.8)
    h.move(1090, 520, 1.3)
    h.move(1560, 560, 1.4)
    h.move(1000, 730, 1.6)


def part_table(h):
    h.click(*VIEW)
    time.sleep(1.6)
    h.move(900, 310, 1.2)
    h.move(900, 480, 2.2)


def part_audience(h):
    h.click(*VIEW)
    time.sleep(.6)
    h.move(1100, 480, 1.4)
    time.sleep(2.2)
    h.click(*MARK, 1.4)


def part_blackout(h):
    h.click(*EYE, 1.4)
    time.sleep(1)
    h.move(1250, 640, 1.6)


def part_interactive(h):
    h.click(*INTERACTIVE)
    h.move(*HILL_TITLE, 1.3)
    time.sleep(.3)
    h.drag(*HILL_DROP, 2.4)
    time.sleep(.5)
    h.click(*HILL_DROP, .1)  # to the front


def part_maximize(h):
    h.double_click(*HILL_DROP, .1)
    time.sleep(1.8)
    h.click(*INTERACTIVE, 1.6)


def part_reveal(h):
    h.click(*EYE, 1.4)
    time.sleep(.8)
    h.move(1250, 640, 1.6)


def part_timer(h):
    h.click(*TIMER_FIELD, 1.2)
    time.sleep(.3)
    h.type("15")
    time.sleep(.3)
    h.key("Return")
    time.sleep(.6)
    h.move(1010, 690, 1.4)


def part_next(h):
    h.click(*NEXT_ON)
    time.sleep(.3)
    h.move(*PANEL, .8)
    h.scroll(26)
    time.sleep(.7)
    h.click(*COLOR_BARS)


def part_live(h):
    h.click(*PATTERN_LIVE, 1.2)
    time.sleep(.5)
    h.move(1130, 690, 1.6)


def part_music(h):
    h.click(*MUSIC, 1.4)


def part_detach(h):
    h.click(*DETACH, 1.4)
    time.sleep(1.2)
    h.move(*PANEL_GRIP, .9)
    time.sleep(.3)
    h.drag(*PANEL_PUT, 2.6)
    time.sleep(.5)
    h.move(1010, 470, 1.4)


def part_widget(h):
    to_widget(h, 1.8)
    time.sleep(1.4)


def part_inspector(h):
    h.click(*PANEL_CLOSE, 1.4)
    time.sleep(.6)
    to_full(h, 1.4)
    time.sleep(.8)
    h.click(*INSPECTOR, 1)
    time.sleep(.5)
    h.click(*DISPLAY_2, 1.2)


def part_specs(h):
    h.click(*SPECS, 1.2)
    time.sleep(.3)
    h.move(1700, 440, 1)  # its serial number and when it was made


def part_turn(h):
    h.click(*SETTINGS, 1)
    h.click(*ORIENTATION, 1.2)
    time.sleep(.3)
    h.click(*PORTRAIT, .7)
    time.sleep(1.2)
    h.move(*APPLY, 1.6)
    time.sleep(2.6)
    h.click(*DISCARD, 1)
    time.sleep(.4)


def part_light(h):
    h.move(1480, 720, 1)
    h.scroll(12)
    time.sleep(.6)
    h.move(*BRIGHTNESS, 1)
    time.sleep(.2)
    h.drag(*DIMMER, 1.6)


def part_panic(h):
    h.click(*INSPECTOR_OPEN, 1.2)
    time.sleep(.5)
    h.click(*PANIC, 1.6)


def part_dark(h):
    time.sleep(.4)


def part_close(h):
    pass


def place_widget(h):
    """Off camera: puts the widget off the edges, where the app opens it again later."""
    h.click(*SHOW_PANEL, .3)
    time.sleep(.6)
    to_widget(h, .3)
    time.sleep(.6)
    x0, y0, x1, y1 = min(drive.windows(h.grab()), key=lambda w: -w[0])
    # Its lower part is under the picture's edge: its height is measured once it's moved.
    h.move(x0 + 200, y0 + 40, .3)
    time.sleep(.4)
    h.drag(x0 + 200 - (x1 - (1920 - drive.EDGE)), y0 - 110, .8)
    time.sleep(.6)
    x0, y0, x1, y1 = min(drive.windows(h.grab()), key=lambda w: -w[0])
    h.move(x0 + 200, y0 + 40, .2)
    time.sleep(.4)
    h.drag(x0 + 200 + (1920 - drive.EDGE - x1), y0 + 40 + (1080 - drive.EDGE - y1), .6)
    time.sleep(.6)
    to_full(h, .4)
    time.sleep(.6)
    open_panel(h)


def set_double_click(h):
    """Off camera: a double-click on the video's window maximizes it, as on most windows. For
    a video player it's F11 otherwise, which the demo's drawn windows don't act on."""
    h.click(*INTERACTIVE, .4)
    x, y = MAXIMIZE_TICK
    for ticked in False, True:  # the menu closes at each click; open again, it shows the tick
        h.move(*HILL_TITLE, .4)
        time.sleep(.3)
        h.button(True, 3)
        h.button(False, 3)
        time.sleep(1)
        if ticked and not is_blue(h, x - 14, y - 14, 28):
            raise SystemExit("the window menu's Maximize wasn't ticked")
        h.click(x, y, .4)
        time.sleep(.6)
    h.click(*INTERACTIVE, .4)
    time.sleep(.5)


def spoken(part, sentences):
    """When each sentence starts, from the part's beginning, and how long all of it takes."""
    at, starts = 0.0, []
    for n in range(len(sentences)):
        starts.append(at)
        at += soundfile.info(drive.WORK / f"voice/{part}_{n}.wav").duration + BREATH
    return starts, at - BREATH


class Sound(threading.Thread):
    """The app's sound; `began` is when the first of it arrived."""

    def __init__(self):
        super().__init__(daemon=True)
        self.began, self.going = None, True

    def run(self):
        p = subprocess.Popen(["parec", "-d", "demo_out.monitor", "--rate=48000",
                              "--latency-msec=20"], stdout=subprocess.PIPE)
        with wave.open(str(drive.WORK / "app.wav"), "wb") as f:
            f.setnchannels(2)
            f.setsampwidth(2)
            f.setframerate(48000)
            while self.going and (data := p.stdout.read(3840)):
                self.began = self.began or time.monotonic()
                f.writeframes(data)
        p.kill()


def main():
    stills = "--stills" in sys.argv
    h = drive.start()
    place_widget(h)
    set_double_click(h)
    open_panel(h)
    h.move(1700, 1000, .3)
    h.path.clear()
    h.clicks.clear()
    acts = {name: globals()["part_" + name] for name, _ in NARRATION}
    if stills:
        for name, _ in NARRATION:
            acts[name](h)
            time.sleep(1.2)
            h.save(f"still-{name}.png")
        drive.stop()
        return
    sound = Sound()
    sound.start()
    film = subprocess.Popen(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0",
         "-framerate", "30", "-video_size", f"{drive.SCREEN_W}x{drive.SCREEN_H}",
         "-i", drive.DISPLAY, "-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0",
         str(drive.WORK / "take.mkv")], stdin=subprocess.PIPE)
    time.sleep(2)
    # A mark below the picture that compose.py finds, to match the film's time with ours.
    mark = h.root.create_window(1880, drive.SCREEN_H - 30, 30, 20, 0, 24,
                                background_pixel=0x00FF00, override_redirect=True)
    mark.map()
    h.d.sync()
    marked = time.monotonic()
    time.sleep(.5)
    parts = []
    for name, sentences in NARRATION:
        starts, secs = spoken(name, sentences)
        began = time.monotonic()
        parts.append({"name": name, "at": began, "starts": starts})
        acts[name](h)
        time.sleep(max(0, began + secs - time.monotonic()) + REST)
        print(f"{name}: {time.monotonic() - began:.1f} s ({secs:.1f} spoken)", flush=True)
    end = time.monotonic()
    time.sleep(2)
    sound.going = False
    film.communicate(b"q")
    drive.stop()
    (drive.WORK / "take.json").write_text(json.dumps(
        {"marked": marked, "sound": sound.began, "end": end, "parts": parts,
         "path": h.path, "clicks": h.clicks}))


main()
