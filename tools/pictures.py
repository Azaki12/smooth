"""Makes the pictures of the README and the guide: `python tools/pictures.py [name…]`, after `cargo build`.

Smooth draws every view itself (`smooth --render`), with the day of a made-up person. Nothing of the computer it runs on
gets into a picture: no desktop, no windows, no names, no accounts. Only the icons of programs that every Windows has are
taken from it, and the clipboard scene shows the wallpapers that come with Windows. Look at each picture before it is committed all the same.

Needs Pillow and numpy.
"""
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
EXE = ROOT / "target" / "debug" / "smooth.exe"
OUT = ROOT / "docs" / "images"
SCALE = 1.5
# What `--render` leaves around a view.
MARGIN = 40

# Spots of colour on a ground: where, how wide, which.
DARK = ("#0d1020", [(0.10, 0.15, 0.30, "#4a35c8"), (0.42, 0.95, 0.28, "#1b63d8"), (0.62, 0.35, 0.22, "#8a35b5"), (0.92, 0.10, 0.28, "#c8437c"), (1.00, 0.62, 0.20, "#f0885a")])
LIGHT = ("#ece6ef", [(0.08, 0.20, 0.30, "#fbc5a6"), (0.40, 0.95, 0.28, "#c2e2ee"), (0.60, 0.40, 0.24, "#dcc4f6"), (0.95, 0.15, 0.30, "#bccdfd"), (1.00, 0.85, 0.24, "#feb0c0")])
ACCENT = {True: "#8b7cff", False: "#7a5cf0"}

# Name: size, dark, and the views with the upper left corner of each. `None` centres it in that direction.
SCENES = {
    "dark": (1920, 1080, True, [("tray-quick", 84, "bar"), ("home", 580, "bar"), ("start", 1170, "bar"), ("bar", 0, "edge")]),
    "light": (1920, 1080, False, [("weather", 50, "bar"), ("notes", 490, "bar"), ("search", 986, "bar"), ("bar", 0, "edge")]),
    "customize": (1920, 1000, True, [("customize", None, 190), ("customize-bar", 0, "edge")]),
    "profiles": (1920, 960, True, [("folder", 80, 110), ("menu-profiles", 80, 480), ("widget-gpu", 460, 200), ("settings-spaces", 930, 120), ("bar-profile", 0, "edge")]),
    "stacked": (1920, 260, True, [("bar-stacked", 0, "edge")]),
    "words": (1400, 960, True, [("words", None, None)]),
    "side": (1540, 1080, True, [("tray-bar edge=left", 0, 0), ("home", 120, None), ("tray-quick", 640, None), ("widget-ai", 1086, None)]),
    "pill": (1240, 470, True, [("pill-toast", 60, 50), ("pill-music", 560, 58), ("pill-timer", 900, 58), ("pill-call", 60, 200), ("pill-alarm", 560, 200), ("pill-next", 60, 358), ("pill-volume", 400, 358), ("pill-code", 720, 358), ("pill-agent", 940, 358)]),
    "clipboard": (1500, 694, True, [("clips", 70, None), ("pill-shot", 1100, 120), ("shot", 1005, 260)]),
    "widgets": (2030, 660, True, [("widget-ai", 50, 50), ("widget-disk", 484, 50), ("widget-cpu", 864, 50), ("widget-screentime", 1234, 50), ("widget-network", 1620, 50)]),
    "clock": (1640, 860, True, [("settings-clock", 60, None), ("clock", 1010, 90), ("clock-yellow-round-bold", 1010, 260), ("clock-bare-large-thin", 1000, 420), ("clock-georgia-twelve-short", 1010, 660), ("clock-analog-seconds", 1360, 90), ("clock-analog-ticks-alone", 1360, 320)]),
    "snippet": (1560, 700, True, [("clips-styled", 40, None), ("snippet-styled", 900, None)]),
    "board": (1440, 700, True, [("board-picture", 50, None), ("board-narrow-pictures", 900, None), ("board-small", 1300, None)]),
    "notes": (1700, 780, True, [("stickies-wide", 50, 40), ("pill-note", 60, 640), ("stickies-alarm", 650, None), ("stickies-more", 1000, None), ("stickies-history", 1350, None)]),
    "startup": (1120, 860, True, [("manager-startup", None, None)]),
    "debloat": (1120, 860, True, [("manager-debloat", None, None)]),
    "floating": (1440, 860, True, [("manager-floating", 50, None), ("battery", 1100, 120), ("battery-charging", 1100, 300), ("battery-warn", 1100, 480), ("battery-low", 1100, 660)]),
    "arabic": (1920, 1080, True, [("tray-quick ar", 1454, "bar"), ("home ar", 880, "bar"), ("start ar", 110, "bar"), ("bar ar", 0, "edge")]),
    "manager": (1500, 860, True, [("manager", 50, None), ("gadget", 1090, 90), ("gadget-small", 1310, 700)]),
}


def colour(s):
    return np.array([int(s[i : i + 2], 16) for i in (1, 3, 5)], float)


def ground(w, h, dark):
    base, spots = DARK if dark else LIGHT
    y, x = np.mgrid[0:h, 0:w]
    x, y = x / w, y / h
    px = np.ones((h, w, 3)) * colour(base)
    for cx, cy, r, c in spots:
        a = np.exp(-(((x - cx) ** 2 + (y - cy) ** 2 * 0.6) / (2 * r * r)) * 1.6)[..., None]
        px = px * (1 - a) + colour(c) * a
    # Without a little noise the soft colours show steps.
    px += np.random.default_rng(1).uniform(-1.0, 1.0, px.shape)
    return Image.fromarray(px.clip(0, 255).astype("uint8"))


def render(view, out, dark, wall=None):
    args = [str(EXE), "--render", view.split()[0], str(out), *view.split()[1:], f"scale={SCALE}", f"accent={ACCENT[dark]}"]
    args += [] if dark else ["light"]
    args += [f"wall={wall}"] if wall else []
    said = subprocess.run(args, capture_output=True, text=True, check=True, env=dict(os.environ, SMOOTH_HOME=str(out.parent))).stderr
    if said.strip():
        print(view, said.strip())
    return Image.open(out).convert("RGB")


def scene(name, tmp):
    w, h, dark, views = SCENES[name]
    k = lambda v: round(v * SCALE)
    back = ground(k(w), k(h), dark)
    whole = back.copy()
    # Those are drawn right up to the edges of the screen.
    is_bar = lambda v: "bar" in v.split()[0].split("-")
    for i, (view, x, y) in enumerate(views):
        size = render(view, tmp / f"{name}{i}.png", dark).size
        m = 0 if is_bar(view) else k(MARGIN)
        left = (k(w) - size[0]) // 2 if x is None else k(x) - m
        top = {None: (k(h) - size[1]) // 2, "edge": k(h) - size[1], "bar": k(h) - k(74) - size[1] + m}[y] if y is None or isinstance(y, str) else k(y) - m
        box = (left, top, left + size[0], top + size[1])
        # It lies on what is already there, so that shadows meet.
        wall = tmp / f"{name}{i}-wall.png"
        whole.crop(box).save(wall)
        whole.paste(render(view, tmp / f"{name}{i}.png", dark, wall), box[:2])
    whole.save(OUT / f"{name}.jpg", quality=88, optimize=True, progressive=True)
    return f"{name}.jpg {whole.size} {(OUT / f'{name}.jpg').stat().st_size // 1024} KB"


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as t, ThreadPoolExecutor(3) as pool:
        for line in pool.map(lambda n: scene(n, Path(t)), sys.argv[1:] or SCENES):
            print(line)
