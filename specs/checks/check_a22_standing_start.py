"""SPEC a22-standing-start-1: the standing-start gap of the Tornado (docs/38 "A22"), task A22.

Claims:
  1. Exe: a local human's engine speed factor (`veh+0x548`, the divisor of the engine curve argument) is 1.0: `0x4bee50` keeps the local 1.0 and only calls the
     skill curve `0x579220` when its flag byte is 0; the only other source, the slot `0x16` object (`cLessonsOutput`, vtable `0xba5f74`), is reset with `+0x18` =
     1.0 (`0x424c80`) and written only with 1.0 (`0x424e30`).
  2. Data: no level packfile of the 11 levels names a `HandlingModifierBox` class (76 packfiles scanned, 10 `RespotBoxExportUserData` as the positive control), and
     the `hkHBXs` path never exists (docs/34), so no acceleration box is ever instantiated.
  3. Port: the from-rest runs of docs/38 B3 start with a fall (wheels in the air for 14 ticks, 0.25 s); from a settled car the Tornado covers 1.56, 6.5, 15.3 m
     after 1, 2, 3 s of throttle.
  4. Calibration: six port frames of the start gantry (post-to-post width, 1280x800) fit `width * tan(fov / 2) = K / D` with a residual under 3 percent.
  5. Original: with five widths of the original's gantry (film L1) the distance covered from the plate lags the settled port by at most 0.5 s at 1 s and at most
     0.25 s from 2 s on, under three field-of-view readings; the old 0.85 ratio came from the fall and from the plate offset.
  6. Docs, measurements and annex row.
"""
import csv
import math
import os
import re
import subprocess
import tempfile

import numpy as np

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n].hex()
    check("0x4bee50 default factor: float 1.0 at 0xba0b20 loaded into the local variable", at(0xBA0B20, 4) == "0000803f" and at(0x4BEF11, 8) == "f30f1005200bba00")
    check("0x4bee50 calls the skill curve 0x579220 only when the local flag byte is 0 (cmp [esp+0x13], 0; jne)", at(0x4BEFBB, 7) == "807c2413007524" and at(0x4BEFDD, 1) == "e8")
    check("0x4bee50 stores the factor at veh+0x548 (fstp 0x4bf00f / movss 0x4bf021)", at(0x4BF00F, 6) == "d99a48050000" and at(0x4BF021, 8) == "f30f118048050000")
    check("cLessonsOutput reset 0x424c80: +0x18 = [0xba0b20] (1.0), +4 = 0", at(0x424C80, 8) == "f30f1005200bba00" and at(0x424CBB, 5) == "f30f114118" and at(0x424C92, 3) == "884104")
    check("cLessonsOutput 0x424e30: +4 from the global byte 0xd69418, +0x18 from the 1.0 constant", at(0x424E45, 5) == "a01894d600" and at(0x424E54, 3) == "884604"
          and at(0x424E64, 8) == "f30f1005200bba00" and at(0x424E78, 5) == "f30f114618")
    check("the slot id of the object is the constant 0x16 written by its constructor 0x425080", at(0x42509E, 10) == "c7052829d00016000000")

    import sys
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import levelark as la
    if la.present():
        n = {"HandlingModifierBox": 0, "RespotBoxExportUserData": 0, "files": 0}
        for l in la.LEVELS:
            A = la.level_arks(l)
            paths = [("main", f"physics/{l}.hkcoll"), ("main", f"physics/{l}.hkrbxs")]
            for s in la.SUBS:
                paths += [("main", f"subtracks/{s}/tl.hkcoll"), ("main", f"subtracks/{s}/{l}.hkrbs"), ("main", f"subtracks/{s}/{l}.hkpps"),
                          ("pp", f"environments/levels/{l}/subtracks/{s}/{l}.hkpps")]
            for arch, p in paths:
                d = A[arch].get(p)
                if d is None:
                    continue
                n["files"] += 1
                for k in ("HandlingModifierBox", "RespotBoxExportUserData"):
                    n[k] += k.encode() in d
            check(f"{l}: no hkHBXs file", not A["main"].has(f"physics/{l}.hkhbxs"))
        check("76 packfiles scanned, none names HandlingModifierBox, the 10 respot files name their class", n == {"HandlingModifierBox": 0, "RespotBoxExportUserData": 10, "files": 76}, n)
else:
    print("SKIP game folder absent (claims 1 and 2)")

sim = rd("ss/ss-vehicle/src/sim.rs")
check("the port feeds the engine a constant factor 1.0 (right for a human, the AI skill curve is not applied)", "v548: 1.0" in sim and sim.count("v548") == 3)

ss = os.path.join(ROOT, "ss")
native = ss + "/target/release/ss-native"
env = dict(os.environ, SS_GAME_DIR=GAME)
if os.path.exists(exe_path) and os.path.exists(native):
    tmp = tempfile.mkdtemp(prefix="a22-", dir=os.environ.get("TMPDIR", "/tmp"))

    def trace(name, script, ticks, extra=None):
        out = os.path.join(tmp, name)
        r = subprocess.run([native, "--level", "airport_test_03", "--car", "truck_03", "--slot", "1", "--script", script, "--ticks", str(ticks), "--camtrace", out],
                           env=dict(env, **(extra or {})), capture_output=True, text=True)
        assert r.returncode == 0, r.stderr[-300:]
        return list(csv.DictReader(open(out), delimiter="\t"))

    rep = os.path.join(tmp, "replay.tsv")
    subprocess.run([native, "--level", "airport_test_03", "--car", "truck_03", "--slot", "1", "--script", "0:0,1,0", "--ticks", "100", "--replay", rep], env=env, capture_output=True, text=True)
    rows = [l.split("\t") for l in open(rep).read().splitlines()[1:]]
    check("from-rest run at tick 0: wheels in the air for ticks 1 to 14, grounded at tick 15 (0.25 s of fall)", [r[10] for r in rows[:14]] == ["0"] * 14 and rows[14][10] != "0", [r[10] for r in rows[:16]])

    settled = trace("settled.tsv", "0:0,0,0;1.5:0,1,0", 330, {"SS_SPAWN_AHEAD": "18"})
    t0 = 90
    x0, z0 = float(settled[t0]["car_x"]), float(settled[t0]["car_z"])
    T = np.array([(i - t0) / 60 for i in range(t0, len(settled))])
    S = np.array([math.hypot(float(settled[i]["car_x"]) - x0, float(settled[i]["car_z"]) - z0) for i in range(t0, len(settled))])
    V = np.array([float(settled[i]["mph"]) for i in range(t0, len(settled))])
    s_at = lambda t: float(np.interp(t, T, S))
    check("settled Tornado: 1.56, 6.5, 15.3 m after 1, 2, 3 s of throttle (5 percent)", all(abs(s_at(t) - w) < 0.05 * w for t, w in ((1, 1.56), (2, 6.51), (3, 15.33))), [round(s_at(t), 2) for t in (1, 2, 3)])
    check("the settled car is at rest when the throttle starts (under 0.5 mph)", float(settled[t0]["mph"]) < 0.5, settled[t0]["mph"])

    ct = trace("full.tsv", "0:0,1,0", 330)
    mph = np.array([float(r["mph"]) for r in ct])
    fov = np.array([float(r["fov_deg"]) for r in ct])
    order = np.argsort(mph)
    fov_of = lambda v: float(np.interp(v, mph[order], fov[order]))
    PORT_W = {30: 280, 150: 311, 180: 352, 210: 415, 240: 518, 270: 756}
    cam = lambda i: np.array([float(ct[i]["cam_x"]), float(ct[i]["cam_z"])])
    fw = np.array([float(ct[30]["fwd_x"]), float(ct[30]["fwd_z"])])
    fw /= np.linalg.norm(fw)
    xs = [float(np.dot(cam(i) - cam(30), fw)) for i in PORT_W]
    ys = [1 / (w * math.tan(math.radians(float(ct[i]["fov_deg"])) / 2)) for i, w in PORT_W.items()]
    m, b = np.polyfit(xs, ys, 1)
    K = -1 / m
    D30 = b * K
    res = max(abs(m * x + b - y) / y for x, y in zip(xs, ys))
    check("gantry width law width * tan(fov/2) = K / D: residual under 3 percent over six frames, K about 6090, D(tick 30) about 46 m", res < 0.03 and 5900 < K < 6300 and 44 < D30 < 48, (round(res, 4), round(K), round(D30, 1)))

    ORIG = [(0.98, 470), (1.48, 505), (1.97, 560), (2.5, 687)]
    W0 = 463
    Dd = lambda w, f: K / (w * math.tan(math.radians(f) / 2))
    lags = {}
    scen = {"fov 50.5 constant": lambda t: 50.5, "fov of the port's law at the port's speed": lambda t: fov_of(float(np.interp(t, T, V))), "fov 43.5 constant (plate on the lap line)": lambda t: 43.5}
    for name, ff in scen.items():
        D0 = Dd(W0, ff(0.0))
        lags[name] = [t - float(np.interp(D0 - Dd(w, ff(t)), S, T)) for t, w in ORIG]
    flat = [v for v in lags.values()]
    check("original against the settled port: lag at 1 s within -0.1 and 0.5 s, from 2 s on within -0.1 and 0.3 s, in the three readings",
          all(-0.1 < l[0] < 0.5 and all(-0.1 < x < 0.3 for x in l[2:]) for l in flat), {k: [round(x, 2) for x in v] for k, v in lags.items()})
else:
    print("SKIP game folder or release ss-native absent (claims 3 to 5)")

d38, ms = rd("docs/38-reference-captures.md"), rd("tools/ref/measurements.tsv")
check("docs/38 has the A22 section, uses no first person there", "### Follow-up (A22)" in d38 and not re.search(r"\b(I|we|my|our)\b", d38.split("### Follow-up (A22)")[1].split("\n## ")[0]))
check("measurements.tsv carries the A22 rows", "launch_a22_original_gantry_width" in ms and "launch_a22_port_settled" in ms)
check("the annex lists this check", "check_a22_standing_start.py" in rd("docs/review/17-annexes.md"))
done()
