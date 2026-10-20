#!/usr/bin/env python3
"""T28 (docs/47 section 2.7): the scrambled liveries of the front-end car were 32-bit indices read as 16-bit ones.

The index buffer of a `vehicles/frontend/bodies/<car>/<car>.model` holds 16-bit indices, except for the draws of more than 65,535 indices (truck_03: the
body, 130,908), which hold 32-bit ones (values below 65,536 followed by a zero half-word). Read as 16 bits they give triangles fanning to vertex 0:
the streaks across the hood and the livery that looked scrambled. `ss-scene` rewrites those draws as 16-bit indices (`WIDE_DRAW`).

Measured on crops of the car (2560 x 1600 coordinates of the captures of `scratchpad/R27/orig`): mean absolute luma step along x and y.
The renders use the paraboloid stand-in for the environment (`SS_FE_ENV=analytic`): the front-end `ReflectionMap` of X30 has crisp reflections that double the luma steps with no scrambling.
Skipped when the captures, the game folder or the release `ss-native` are absent.
"""
import os
import subprocess
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402

ORIG = os.path.join(ROOT, "scratchpad/R27/orig")
BIN = os.path.join(ROOT, "ss/target/release/ss-native")
if not (os.path.exists(os.path.join(ORIG, "vs2.png")) and os.path.exists(os.path.join(ORIG, "car2_a.png")) and os.path.exists(BIN) and os.path.isdir(GAME)):
    print("SKIP captures, game folder or ss-native absent")
    sys.exit(0)
from PIL import Image  # noqa: E402

OUT = os.path.join(os.environ.get("TMPDIR", "/tmp"), "t28_livery")
LUMA = np.array([0.299, 0.587, 0.114])


def stats(path, box):
    im = np.asarray(Image.open(path).convert("RGB"), float)
    k = im.shape[1] / 2560
    x0, y0, x1, y1 = (int(v * 1.28 * k) for v in box)
    luma = im[y0:y1, x0:x1] @ LUMA
    return luma.mean(), np.abs(np.diff(luma, axis=1)).mean(), np.abs(np.diff(luma, axis=0)).mean()


def render(car):
    d = os.path.join(OUT, car)
    os.makedirs(d, exist_ok=True)
    subprocess.run([BIN, "--fe-layer", "FE_vehicle_select", "--car", car, "--size", "2560x1600", "--out", d], env=dict(os.environ, SS_GAME_DIR=GAME, SS_FE_ENV="analytic"), capture_output=True, check=True)
    return os.path.join(d, "fe_fe_vehicle_select.png")


for car, orig, box in (("truck_03", "vs2.png", (720, 540, 1180, 630)), ("supercar_04", "car2_a.png", (900, 640, 1100, 760))):
    o, p = stats(os.path.join(ORIG, orig), box), stats(render(car), box)
    check(f"{car}: the livery crop is not scrambled (luma steps along x and y at most 1.3 times the original's)", p[1] <= 1.3 * o[1] and p[2] <= 1.3 * o[2], f"port {p[1]:.2f} {p[2]:.2f}, original {o[1]:.2f} {o[2]:.2f}")
    check(f"{car}: the mean luma of the crop is within 35 percent of the original's", abs(p[0] - o[0]) <= 0.35 * o[0], f"port {p[0]:.0f}, original {o[0]:.0f}")
done()
