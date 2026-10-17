#!/usr/bin/env python3
"""Scene motion from a `ref.sh burst -Region` capture: frame changes per second and vertical scroll between consecutive frames.

Usage: flow.py <dir> <prefix> <log.tsv>  ->  TSV on stdout: index, t_ms, changed (0/1), dy (px, phase correlation), dx.
The region is a patch of road, so |dy| per second of the changed frames is proportional to the car speed (relative curve only)."""
import sys

import numpy as np
from PIL import Image

d, pre, log = sys.argv[1:4]
t = [int(l.split("\t")[1]) for l in open(log).read().splitlines() if l.split("\t")[0].isdigit() and len(l.split("\t")) == 2]


def load(i):
    return np.asarray(Image.open(f"{d}/{pre}_{i:03d}.png").convert("L"), dtype=np.float32)


def shift(a, b):
    w = np.outer(np.hanning(a.shape[0]), np.hanning(a.shape[1]))
    fa, fb = np.fft.fft2((a - a.mean()) * w), np.fft.fft2((b - b.mean()) * w)
    r = np.fft.ifft2(fa.conj() * fb / (np.abs(fa.conj() * fb) + 1e-6)).real
    y, x = np.unravel_index(r.argmax(), r.shape)
    return (y if y <= a.shape[0] // 2 else y - a.shape[0]), (x if x <= a.shape[1] // 2 else x - a.shape[1])


prev = load(0)
for i in range(1, len(t)):
    cur = load(i)
    ch = int(np.abs(cur - prev).mean() > 0.5)
    dy, dx = shift(prev, cur) if ch else (0, 0)
    print(f"{i}\t{t[i]}\t{ch}\t{dy}\t{dx}")
    prev = cur
