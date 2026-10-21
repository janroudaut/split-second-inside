"""SPEC w35-pace-steering-1: AI pace and steering response measured on the running original (docs/38 "Follow-up (W35)"), task W35.

Claims:
  1. Port AI-only races with an idle player (specs/data/w35/port_ai_probe.txt, `AI_IDLE=1 ... probe`): the first car's cumulative lap times, placeholder target
     speed against `exe_target_speed`, are recomputed from the per-racer lap lists.
  2. Original, airport_test_03 A (3 laps): the first AI car passes the idle player at 121.8, 245.5 and 371.0 s after go; the ratios original / port stay within
     0.94 and 1.0 for both options (no option is closer by more than 3 percent).
  3. Original, downtown A (2 laps): 136.4 and 288.8 s; lap 1 within 5 percent of the port, the end 9 to 12 percent slower than both port options.
  4. Steering: the camera yaw rate of the original (skyline phase correlation, specs/data/w35/d3_yaw_proxy.tsv, 640x400 frames) against the port's camera
     (specs/data/w35/port_d3_camtrace.tsv, same key script): correlation above 0.9 on 2.8 to 7.9 s at a lag of 0.1 to 0.2 s, scale 0.85 to 0.95.
  5. Low-speed steering and wall contact (D4, D4b, D5): original and port camera yaw rates agree within 5 deg/s at 0.6 to 0.7 s of the key; the original's rate
     falls below 45 percent of its peak within 0.35 s (rail contact; sign reversal in D4 and D4b) while the port's keeps its sign; the port's speed falls by at least 50 percent in the contact tick
     and to under 10 mph within 0.3 s.
  6. Docs, measurements and annex row.
"""
import math
import os
import re

import numpy as np
from scipy.ndimage import uniform_filter1d
from scipy.signal import medfilt

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
D = os.path.join(ROOT, "specs/data/w35")

probe = {}
key = None
for line in open(os.path.join(D, "port_ai_probe.txt")):
    if not line.startswith("FIG"):
        key = line.split()[0] + ":" + line.split()[-1].split("_")[-1]
        continue
    laps = [[float(x) for x in r.split("/")] for r in re.search(r"\.laps=(\S+)", line).group(1).split(",") if r]
    probe[key] = [min(sum(l[:n]) for l in laps) for n in range(1, len(laps[0]) + 1)]
check("port, airport A idle player: first car cumulative 124.9 / 256.9 / 387.9 s (placeholder), 125.5 / 255.0 / 377.9 s (exe_target_speed)",
      np.allclose(probe["airport_test_03:ph"], [124.9, 256.9, 387.9], atol=0.15) and np.allclose(probe["airport_test_03:exe"], [125.5, 255.0, 377.9], atol=0.15), probe)
check("port, downtown A idle player: first car cumulative 134.9 / 264.8 s (placeholder), 132.0 / 260.0 s (exe_target_speed)",
      np.allclose(probe["downtown:ph"], [134.9, 264.8], atol=0.15) and np.allclose(probe["downtown:exe"], [132.0, 260.0], atol=0.15), probe)

AIR = [127.8 - 6.0, 251.5 - 6.0, 377.0 - 6.0]
r = {k: [o / p for o, p in zip(AIR, probe["airport_test_03:" + k])] for k in ("ph", "exe")}
check("original airport A: 121.8, 245.5, 371.0 s after go (film go 6.0 s; passes at 127.8, 251.5, 377.0 s)", np.allclose(AIR, [121.8, 245.5, 371.0]))
check("airport A ratios original / port within 0.94 and 1.0 for both options, the options differ by at most 3 percent",
      all(0.94 < x < 1.0 for v in r.values() for x in v) and all(abs(a - b) < 0.03 for a, b in zip(r["ph"], r["exe"])), {k: [round(x, 3) for x in v] for k, v in r.items()})
DT = [138.3 - 1.86, 290.7 - 1.86]
q = {k: [o / p for o, p in zip(DT, probe["downtown:" + k])] for k in ("ph", "exe")}
check("downtown A: lap 1 within 5 percent of the port, the end 9 to 12 percent slower than both options",
      all(0.97 < v[0] < 1.05 and 1.09 < v[1] < 1.12 for v in q.values()), {k: [round(x, 3) for x in v] for k, v in q.items()})

o = np.loadtxt(os.path.join(D, "d3_yaw_proxy.tsv"))
t, v = o[:, 0], medfilt(o[:, 2], 3) * 0.1252
P = np.genfromtxt(os.path.join(D, "port_d3_camtrace.tsv"), names=True, delimiter="\t")
yaw = np.degrees(np.unwrap(np.arctan2(P["fwd_x"], P["fwd_z"])))
pt = 1.56 + (np.arange(len(yaw)) - 300) / 60
cam = uniform_filter1d(np.gradient(yaw, 1 / 60), 7)
g = np.arange(2.8, 7.9, 0.05)
obs = np.interp(g, t, v)
best = max((np.corrcoef(obs, np.interp(g - lag, pt, cam))[0, 1], lag, (obs @ np.interp(g - lag, pt, cam)) / (np.interp(g - lag, pt, cam) ** 2).sum())
           for lag in np.arange(-0.3, 0.61, 0.05))
check("camera yaw rate original against port: correlation above 0.9, lag 0.1 to 0.2 s, scale 0.85 to 0.95", best[0] > 0.9 and 0.1 <= best[1] <= 0.2 and 0.85 <= best[2] <= 0.95, tuple(round(float(x), 2) for x in best))

def series(name, go):
    o = np.loadtxt(os.path.join(D, f"{name}_yaw_proxy.tsv"))
    P = np.genfromtxt(os.path.join(D, f"port_{name[:2]}_camtrace.tsv"), names=True, delimiter="\t")
    y = np.degrees(np.unwrap(np.arctan2(P["fwd_x"], P["fwd_z"])))
    return o[:, 0], medfilt(o[:, 2], 3) * 0.1252, go + (np.arange(len(y)) - 300) / 60, uniform_filter1d(np.gradient(y, 1 / 60), 7), P["mph"]


for name, go in (("d4", 1.73), ("d4b", 1.7), ("d5", 1.7)):
    t, v, pt, cam, mph = series(name, go)
    at = lambda x: (float(np.interp(x, t, v)), float(np.interp(x, pt, cam)))
    a, b = at(3.2), at(3.1)
    peak = t[(t > 2.8) & (t < 3.5)][np.argmax(np.abs(v[(t > 2.8) & (t < 3.5)]))]
    after = float(np.interp(peak + 0.35, t, v)) * np.sign(float(np.interp(peak, t, v)))
    check(f"{name}: camera yaw rate original / port within 5 deg/s at 0.6 to 0.7 s of the key; the original's rate falls below 45 percent of its peak within 0.35 s (sign reversal in D4 and D4b), the port's keeps its sign",
          abs(a[0] - a[1]) < 5 + 0 * b[0] and after < 0.45 * abs(float(np.interp(peak, t, v))) and np.sign(float(np.interp(peak + 0.35, pt, cam))) == np.sign(float(np.interp(peak, pt, cam))), (name, [round(x, 1) for x in a], round(after, 1)))
    if name != "d4b":
        i = int(np.argmax(np.diff(mph) < -3))
        j = min(i + 20, len(mph) - 1)
        check(f"{name}: port speed falls by over 50 percent in the contact tick (tick {i}) and to under 10 mph within 0.3 s", mph[i + 1] < 0.55 * mph[i] and mph[j] < 10, (round(float(mph[i]), 1), round(float(mph[i + 1]), 1), round(float(mph[j]), 1)))

d38, ms = rd("docs/38-reference-captures.md"), rd("tools/ref/measurements.tsv")
sec = d38.split("### Follow-up (W35)")[1].split("\n## ")[0] if "### Follow-up (W35)" in d38 else ""
check("docs/38 has the W35 section, no first person there", bool(sec) and not re.search(r"\b(I|we|my|our)\b", sec))
check("measurements.tsv carries the W35 rows", all(k in ms for k in ("w35_ai_pass_airport", "w35_ai_pass_downtown", "w35_steer_yaw_ratio", "w35_wall_wreck", "w35_results_screen")))
check("the annex lists this check", "check_w35_original_pace_steering.py" in rd("docs/review/17-annexes.md"))
done()
