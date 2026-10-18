"""Measures the HUD fit against an original screenshot: centroid and bounding box of the saturated red pixels (the position '8' and the lap '1')
in a crop of the original and in the ss-hud render of the same frame size (`race_frame`, HUD alone on a flat background).
usage: hud_fit.py <original.png> <render.png> [x0 y0 x1 y1]"""
import sys

import numpy as np
from PIL import Image


def clusters(path, crop):
    a = np.array(Image.open(path).convert("RGB").crop(crop)).astype(int)
    m = (a[:, :, 0] > 200) & (a[:, :, 1] < 90) & (a[:, :, 2] < 90)
    ys, xs = np.nonzero(m)
    mid = (crop[2] - crop[0]) // 2
    out = []
    for sel in (xs < mid, xs >= mid):
        if sel.sum() < 20:
            out.append(None)
            continue
        out.append(dict(n=int(sel.sum()), cx=float(xs[sel].mean()) + crop[0], cy=float(ys[sel].mean()) + crop[1], x0=int(xs[sel].min()) + crop[0], x1=int(xs[sel].max()) + crop[0], y0=int(ys[sel].min()) + crop[1], y1=int(ys[sel].max()) + crop[1]))
    return out


if __name__ == "__main__":
    crop = tuple(int(v) for v in sys.argv[3:7]) if len(sys.argv) > 6 else (900, 1180, 1700, 1380)
    for name, p in (("original", sys.argv[1]), ("render", sys.argv[2])):
        print(name, clusters(p, crop))
