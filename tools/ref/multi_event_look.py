#!/usr/bin/env python3
"""Look of the original against the port's candidate light rigs, per captured event (docs/38 section 15, docs/40 section 27).

usage: python3 -I tools/ref/multi_event_look.py [--render]

Originals: scratchpad/ref/k25/<tag>_2560x1600.png (last frame of a go.py film, idle car on the grid) and scratchpad/ref/d6.png (airport, event 1).
Port: scratchpad/ref/k25/port/<level>_<subtrack>_<rig>_<size>.png, made by --render (ss-native offscreen, truck_03, slot 1, SS_SPAWN_AHEAD=5, tick 180,
SS_RIG = each line of the subtrack). The poses differ (the original car sits on the plate, the port at slot 1 + 5 m), so whole-frame statistics are
reported but the rig is judged on a hand-placed sky box: the chromaticity (log R/G, log B/G) of the box in the original against the same box in each
candidate render; brightness is left out because the exposure is what is being questioned.
"""
import os
import subprocess
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
import compare_look as C

K = os.path.join(ROOT, "scratchpad", "ref", "k25")
GAME = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second"
# tag, what, original frame, original sky box, level, subtrack, predicted rig, alternative rig (the other line of the subtrack), port sky box
CASES = [
    ("e1", "season ep1 ev1 airport A midday", os.path.join(ROOT, "scratchpad/ref/d6.png"), (.30, .55, .02, .16), "airport_test_03", "a", "midday", "sunrise", (.30, .55, .02, .16)),
    ("e2", "season ep1 ev2 downtown A midday", K + "/e2_2560x1600.png", (.24, .42, .06, .20), "downtown", "a", "midday", "sunset_02", (.30, .60, .06, .20)),
    ("q0", "quick play Centre Ville (first line of A)", K + "/q0_2560x1600.png", (.24, .42, .06, .20), "downtown", "a", "midday", "sunset_02", (.30, .60, .06, .20)),
    ("e4", "season ep1 ev4 downtown A sunset_02", K + "/e4_2560x1600.png", (.28, .36, .10, .26), "downtown", "a", "sunset_02", "midday", (.30, .60, .06, .20)),
    ("e3", "season ep1 ev3 downtown C sunrise", K + "/e3_2560x1600.png", (.38, .45, .03, .085), "downtown", "c", "sunrise", "midday_03", (.45, .60, .03, .12)),
    ("q2", "quick play Chantier (first line of C)", K + "/q2_2560x1600.png", (.38, .50, .03, .085), "downtown", "c", "sunrise", "midday_03", (.45, .60, .03, .12)),
    ("q1", "quick play Terminal d'aeroport (first line of A)", K + "/q1_2560x1600.png", (.25, .50, .02, .15), "airport_test_03", "a", "sunrise", "midday", (.30, .55, .02, .16)),
]


def load(p):
    return np.asarray(Image.open(p).convert("RGB"), dtype=float)


def box(a, b):
    h, w = a.shape[:2]
    return a[int(b[2] * h):int(b[3] * h), int(b[0] * w):int(b[1] * w)].reshape(-1, 3).mean(0)


chroma = lambda m: np.array([np.log(m[0] / m[1]), np.log(m[2] / m[1])])
port = lambda lv, sub, rig, size="2560x1600": os.path.join(K, "port", f"{lv}_{sub}_{rig}_{size}.png")


def available():
    return all(os.path.exists(c[2]) and os.path.exists(port(c[4], c[5], c[6])) and os.path.exists(port(c[4], c[5], c[7])) for c in CASES)


def sky(case):
    """(original box mean, [(rig, port box mean, chromaticity distance)] for predicted then alternative)."""
    _, _, orig, ob, lv, sub, pred, alt, pb = case
    o = box(load(orig), ob)
    return o, [(rig, box(load(port(lv, sub, rig)), pb), float(np.linalg.norm(chroma(o) - chroma(box(load(port(lv, sub, rig)), pb))))) for rig in (pred, alt)]


def whole(case, size="2560x1600"):
    """EMD, luma and saturation of the original against the predicted and the alternative render."""
    tag, _, orig, _, lv, sub, pred, alt, _ = case
    if size == "1280x800":
        orig = os.path.join(K, f"{tag}_1280x800.png") if tag != "e1" else os.path.join(ROOT, "scratchpad/A1/orig_idle.png")
    so = C.stats(load(orig))
    out = {}
    for rig in (pred, alt):
        sr = C.stats(load(port(lv, sub, rig, size)))
        out[rig] = (C.emd(so["hist"], sr["hist"]), so["lum"], sr["lum"], so["sat"], sr["sat"])
    return out


def render():
    for lv, sub, rig in sorted({(c[4], c[5], r) for c in CASES for r in (c[6], c[7])}):
        for size in ("1280x800", "2560x1600"):
            out = os.path.join(os.environ.get("TMPDIR", "/tmp"), f"k25_{lv}_{sub}_{rig}_{size}")
            env = dict(os.environ, SS_GAME_DIR=GAME, SS_SPAWN_AHEAD="5", SS_RIG=rig)
            subprocess.run([os.path.join(ROOT, "ss/target/release/ss-native"), "--level", lv, "--subtrack", sub, "--car", "truck_03", "--slot", "1", "--size", size,
                            "--png", "180", "--every", "180", "--out", out], env=env, capture_output=True, text=True, timeout=900)
            os.makedirs(os.path.join(K, "port"), exist_ok=True)
            os.replace(os.path.join(out, "frame_0180.png"), port(lv, sub, rig, size))


if __name__ == "__main__":
    if "--render" in sys.argv:
        render()
    if not available():
        sys.exit("frames missing under scratchpad/ref/k25 (go.py --event/--quick, then --render)")
    for c in CASES:
        o, rows = sky(c)
        print(f"{c[0]} {c[1]}: sky original {np.round(o).astype(int).tolist()}")
        for rig, m, d in rows:
            print(f"   {rig:10s} sky {np.round(m).astype(int).tolist()} chroma distance {d:.3f}")
        for rig, (e, lo, lp, so_, sp) in whole(c).items():
            print(f"   {rig:10s} whole frame EMD {e:.3f} luma {lo:.1f}/{lp:.1f} saturation {so_:.3f}/{sp:.3f}")
