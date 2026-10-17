#!/usr/bin/env python3
"""Screen classifier for the original's UI from client screenshots (2560x1600), used by to_race.py.

A screen is a band of the frame plus a template: the mask of its bright pixels (text, icons). A shot matches when most template pixels are
bright in the shot's band, which tolerates the animated backgrounds. Templates are cut from game screenshots, so they live in
scratchpad/ref/tpl/ (git-ignored); `screens.py learn <name> <png>` creates one, `screens.py classify <png>...` prints the scores."""
import os
import sys

import numpy as np
from PIL import Image

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
TPL = os.path.join(ROOT, "scratchpad", "ref", "tpl")
BANDS = {  # name: (x0, y0, x1, y1) in client pixels
    "title": (700, 1330, 1860, 1420), "main": (150, 1240, 1000, 1480), "episode": (150, 1240, 1000, 1480),
    "event": (150, 1240, 1000, 1480), "vehicle": (150, 1240, 1000, 1480), "brief": (2000, 1400, 2500, 1520),
    "pause": (100, 500, 800, 1100), "hud": (900, 1230, 1700, 1330),
}
LEVELS, MATCH = {"title": 110, "main": 170}, 0.75


def mask(png, name):
    im = Image.open(png).convert("L")
    return np.asarray(im.crop(BANDS[name])) > LEVELS.get(name, 190)


def score(png, name):
    t = np.load(os.path.join(TPL, name + ".npy"))
    return float((mask(png, name) & t).sum() / max(t.sum(), 1))


def classify(png):
    s = {n: score(png, n) for n in BANDS if os.path.exists(os.path.join(TPL, n + ".npy"))}
    best = max(s, key=s.get) if s else None
    return (best if best and s[best] >= MATCH else "unknown"), s


if __name__ == "__main__":
    if sys.argv[1] == "learn":
        os.makedirs(TPL, exist_ok=True)
        np.save(os.path.join(TPL, sys.argv[2] + ".npy"), mask(sys.argv[3], sys.argv[2]))
    else:
        for p in sys.argv[2:]:
            c, s = classify(p)
            print(os.path.basename(p), c, " ".join(f"{n}={v:.2f}" for n, v in s.items()))
