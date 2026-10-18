#!/usr/bin/env python3
"""Region-wise look comparison of two screenshots (original vs reimplementation): measured differences, no similarity claim.

usage: python3 -I tools/ref/compare_look.py ORIGINAL.png RENDER.png [--grid 3x3] [--tsv out.tsv]

Both images are resampled to the same size (the smaller of the two, area filter) and cut into a grid. Per region and for the whole frame:
mean R G B, mean luminance (Rec.601 on 0..255), mean HSV saturation, 8-bin luminance histogram (fraction of pixels), fraction above 0.9
(bloom / blown highlights), fraction below 0.1 (crushed shadows) and edge density (mean Sobel magnitude on luminance, 0..255 scale).
The report prints original, render and the difference render - original; histogram distance is the L1 distance of the cumulative
histograms (earth mover's distance on 8 bins, 0 = identical, 1 = fully opposite). Regions that hold HUD or different geometry are
not masked: compare frames with the same level, slot and camera or read the numbers as global look only.
"""
import sys

import numpy as np
from PIL import Image

BINS = 8


def load(path, size):
    im = Image.open(path).convert("RGB")
    if im.size != size:
        im = im.resize(size, Image.BOX)
    return np.asarray(im, dtype=np.float64)


def luminance(a):
    return a @ np.array([0.299, 0.587, 0.114])


def saturation(a):
    mx, mn = a.max(axis=2), a.min(axis=2)
    return np.where(mx > 0, (mx - mn) / np.maximum(mx, 1e-9), 0.0)


def edges(y):
    gx = y[1:-1, 2:] - y[1:-1, :-2]
    gy = y[2:, 1:-1] - y[:-2, 1:-1]
    return np.sqrt(gx * gx + gy * gy) / 2.0


def stats(a):
    y = luminance(a)
    h, _ = np.histogram(y, bins=BINS, range=(0, 256))
    e = edges(y) if min(y.shape) > 2 else np.zeros(1)
    return {
        "R": a[..., 0].mean(), "G": a[..., 1].mean(), "B": a[..., 2].mean(),
        "lum": y.mean(), "sat": saturation(a / 255.0).mean(),
        "hi": (y > 230).mean(), "lo": (y < 26).mean(), "edge": e.mean(),
        "hist": h / h.sum(),
    }


def emd(h1, h2):
    return float(np.abs(np.cumsum(h1) - np.cumsum(h2)).sum() / (BINS - 1))


def regions(shape, gx, gy):
    h, w = shape[:2]
    for j in range(gy):
        for i in range(gx):
            yield f"r{j}c{i}", (slice(j * h // gy, (j + 1) * h // gy), slice(i * w // gx, (i + 1) * w // gx))


def compare(orig, rend, gx=3, gy=3):
    rows = [("all", stats(orig), stats(rend))]
    for name, (ys, xs) in regions(orig.shape, gx, gy):
        rows.append((name, stats(orig[ys, xs]), stats(rend[ys, xs])))
    return rows


COLS = ["R", "G", "B", "lum", "sat", "hi", "lo", "edge"]


def report(rows):
    out = ["region  " + "  ".join(f"{c:>7}" for c in COLS) + "     emd"]
    for name, o, r in rows:
        out.append(f"{name:<6}O " + "  ".join(f"{o[c]:7.3f}" if c in ("sat", "hi", "lo") else f"{o[c]:7.1f}" for c in COLS))
        out.append(f"{'':<6}R " + "  ".join(f"{r[c]:7.3f}" if c in ("sat", "hi", "lo") else f"{r[c]:7.1f}" for c in COLS) + f"  {emd(o['hist'], r['hist']):7.3f}")
        out.append(f"{'':<6}d " + "  ".join(f"{r[c] - o[c]:+7.3f}" if c in ("sat", "hi", "lo") else f"{r[c] - o[c]:+7.1f}" for c in COLS))
    return "\n".join(out)


def main(argv):
    args = [a for a in argv[1:] if not a.startswith("--")]
    grid, tsv = (3, 3), None
    it = iter(argv[1:])
    for a in it:
        if a == "--grid":
            gx, gy = next(it).split("x")
            grid = (int(gx), int(gy))
        elif a == "--tsv":
            tsv = next(it)
    paths = [a for a in args if a.lower().endswith(".png")]
    if len(paths) != 2:
        print(__doc__)
        return 2
    sizes = [Image.open(p).size for p in paths]
    size = (min(s[0] for s in sizes), min(s[1] for s in sizes))
    orig, rend = load(paths[0], size), load(paths[1], size)
    rows = compare(orig, rend, *grid)
    print(f"{paths[0]} {sizes[0]}  vs  {paths[1]} {sizes[1]}  compared at {size[0]}x{size[1]}")
    print(report(rows))
    if tsv:
        with open(tsv, "w") as f:
            f.write("region\tside\t" + "\t".join(COLS) + "\t" + "\t".join(f"h{i}" for i in range(BINS)) + "\n")
            for name, o, r in rows:
                for side, s in (("original", o), ("render", r)):
                    f.write(f"{name}\t{side}\t" + "\t".join(f"{s[c]:.4f}" for c in COLS) + "\t" + "\t".join(f"{x:.4f}" for x in s["hist"]) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
