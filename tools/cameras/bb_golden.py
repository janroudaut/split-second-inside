"""Golden vectors for the Rust bonnet and bumper cameras: scenarios of a subject (a car) driven through the ORIGINAL camera code.

    bb_golden.py write [--state] [--only=bumper,bonnet] [--scen=rest,...]   -> specs/data/bb-golden-<kind>-<scenario>-<real|pert>.tsv
    bb_golden.py check                                                       -> exit 1 when a committed file differs from the interpreter

A line is `in dt=.. <subject fields that differ from Subject::default()> [pb<off>=<byte> | pf<off>=<f32 bits>: pokes of the camera object before the update] => o0..o13 [s<offset>=..]`, values as hex bit patterns of f32; the first
line `reset o0.. s..` is the state after the reset (0xa92490 / 0xa8d4c0), run on the first subject. `real` is the file of the sandbox car's
class (DefaultBonnet, MusclecarBumper); `pert` is MusclecarBumper / Musclecar_07Bonnet with every float value moved by up to +-25 % inside its range (written to
specs/data/bb-golden-<kind>-params.txt, so no game text is committed). The position of the subject is copied per frame.
"""
import math
import os
import random
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import bb_oracle as B  # noqa: E402
import chase_golden as G  # noqa: E402
from emu import bits, f32  # noqa: E402

OUT = os.path.join(ROOT, "specs/data")
UNN = B.UNN
ID3 = [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
DEFAULT = {"rot0": ID3[0], "rot1": ID3[1], "rot2": ID3[2], "frame0": ID3[0], "frame1": ID3[1], "frame2": ID3[2], "near_kind": 5, "near_dist": 999.0, "f_ec": 0.5}
# the file the perturbation starts from: the sandbox car's bumper file; for the bonnet Musclecar_07Bonnet (live FOV curve, Pitch factor 1,
# which DefaultBonnet lacks)
PERT_BASE = {"bonnet": "cf07854f", "bumper": "f219ddbb"}
# state words compared by the Rust test (the evolving ones; --state writes all of them for debugging)
STATE_RANGE = range(0x134, 0x2A0, 4)


def perturbed(text, seed):
    """`text` with every float value moved by up to +-25 % inside its range (curves excluded), as `.params` text."""
    r = random.Random(seed)
    out = []
    for ln in text.splitlines():
        m = re.match(r"(\t'\d+;.*?' = )(-?[0-9.]+(?:e-?\d+)?)( \((\S+), (\S+)\))?;$", ln)
        if m and "." in m.group(2):
            lo, hi = (float(m.group(4)), float(m.group(5))) if m.group(3) else (-1e9, 1e9)
            v = float(m.group(2))
            v2 = min(hi, max(lo, v * (1 + 0.25 * (2 * r.random() - 1))))
            ln = "%s%s%s;" % (m.group(1), repr(float(f32(v2))), m.group(3) or "")
        out.append(ln)
    return "\n".join(out) + "\n"


def scenarios(kind="bumper"):
    S, dt = {}, 1 / 60

    def build(n, f):
        sim = {"pos": [0.0, 0.5, 0.0], "yaw": 0.0, "speed": 0.0}
        out = []
        for k in range(n):
            extra = f(sim, k) or {}
            sim["pos"][0] += math.sin(sim["yaw"] + sim.get("beta", 0.0)) * sim["speed"] * dt
            sim["pos"][2] += math.cos(sim["yaw"] + sim.get("beta", 0.0)) * sim["speed"] * dt
            fr = G.frame_from(sim, **extra)
            fr["pos"] = tuple(sim["pos"])
            out.append((dt, fr))
        return out

    S["rest"] = build(30, lambda s, k: None)

    def accel(s, k):
        s["speed"] = min(60.0, k * 0.25)
        s["yaw"] += 0.3 * math.sin(k / 50.0) * dt
    S["accel"] = build(240, accel)

    def slide(s, k):
        s["speed"] = 35.0
        s["beta"] = 0.5 * min(1.0, k / 60.0) * (1 if (k // 150) % 2 == 0 else -1)
        s["yawrate"] = 0.4
        s["yaw"] += s["yawrate"] * dt * (1 if (k // 150) % 2 == 0 else -1)
        return {"drifting": abs(s["beta"]) > 0.2, "drift_time": k * dt}
    S["slide"] = build(300, slide)

    def hill(s, k):
        s["speed"] = 25.0
        s["pitch"] = 0.25 * math.sin(k / 50.0)
    S["hill"] = build(240, hill)

    def jump(s, k):
        s["speed"] = 40.0
        air = 0.0
        if 60 <= k < 120:
            air = (k - 60) * dt
            s["vy"] = 6.0 - 12.0 * (k - 60) * dt
            s["pos"][1] += s["vy"] * dt
            s["pitch"] = 0.15 * math.sin((k - 60) / 20.0)
        else:
            s["pitch"] = 0.0
            s["vy"] = 0.0
        return {"air": air}
    S["jump"] = build(200, jump)

    def sweep(s, k):
        s["speed"] = 30.0
        s["yawrate"] = 0.6 * math.sin(k / 40.0)
        s["yaw"] += s["yawrate"] * dt
    S["sweep"] = build(300, sweep)

    # the director's setters, as pokes of the camera object: (frame, offset, 'b' byte | 'f' float). Bumper: 0x179 horizontal split screen,
    # 0x17c / 0x180 the look-around stick, 0x18c rear view. Bonnet: 0x18c rear view.
    pokes = {
        "bumper": [(60, 0x179, "b", 1), (120, 0x179, "b", 0), (130, 0x17C, "f", -1.0), (170, 0x17C, "f", 0.0), (170, 0x180, "f", 1.0),
                   (210, 0x180, "f", -1.0), (250, 0x180, "f", 0.0), (250, 0x18C, "b", 1), (280, 0x18C, "b", 0)],
        "bonnet": [(60, 0x18C, "b", 1), (120, 0x18C, "b", 0), (180, 0x18C, "b", 1), (230, 0x18C, "b", 0)],
    }[kind]

    def look(s, k):
        s["speed"] = 25.0 + 10.0 * math.sin(k / 30.0)
        s["yawrate"] = 0.5 * math.sin(k / 25.0)
        s["yaw"] += s["yawrate"] * dt
        s["beta"] = 0.15 * math.sin(k / 20.0)
        return {}
    fr = build(300, look)
    for k, off, t, v in pokes:
        fr[k][1].setdefault("poke", []).append((off, t, v))
    fr[0][1]["prepoke"] = [(0x18C, "b", 1)] if kind == "bonnet" else [(0x179, "b", 1)]
    S["look"] = fr
    if kind == "bonnet":
        # a subject that knows its time to landing (a vehicle's is always 0) with sane InAirCourseFollow settings: the in-air course blend
        fr = build(200, jump)
        for _, f in fr:
            if f["air_time"] > 0:
                f["time_to_land"] = 0.3
        S["air"] = fr
    return S


def put(e, f):
    S = B.SUBJ
    for name, off, n, kind in G.FIELDS:
        v = f[name]
        v = (v,) if n == 1 else v
        for i in range(n):
            if kind == "f":
                e.wf(S + off + 4 * i, v[i])
            elif kind == "i":
                e.w32(S + off + 4 * i, v[i])
            else:
                e.wb(S + off + i, bytes([v[i]]))


def run(kind, params_text, frames, state=False):
    e = B.BB(kind, params_text)
    put(e, frames[0][1])
    for off, t, v in frames[0][1].get("prepoke", []):
        e.wb(B.CAM + off, bytes([v]))
    e.reset()
    keys = STATE_RANGE
    rw = (e.pose(), [e.r32(B.CAM + a) for a in keys])
    rows = []
    for dt, f in frames:
        put(e, f)
        for off, t, v in f.get("poke", []):
            if t == "b":
                e.wb(B.CAM + off, bytes([v]))
            else:
                e.wf(B.CAM + off, v)
        e.update(dt)
        rows.append((dt, f, e.pose(), [e.r32(B.CAM + a) for a in keys]))
    return rows, rw


def hx(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)


def line(dt, f, out, words, keys=STATE_RANGE):
    ins = ["dt=" + hx(f32(dt))]
    for name, off, n, kind in G.FIELDS:
        v = f[name]
        v = (v,) if n == 1 else v
        d = DEFAULT.get(name, (0.0,) * n if n > 1 else 0)
        d = (d,) if n == 1 else d
        for i in range(n):
            x = f32(v[i]) if kind == "f" else int(v[i])
            if kind == "f":
                if bits(x) == bits(f32(d[i])):
                    continue
            elif x == d[i]:
                continue
            ins.append("%s.%d=%s" % (name, i, hx(x)))
    ins += ["p%s%x=%s" % (t, off, hx(f32(v)) if t == "f" else "%02x" % v) for off, t, v in f.get("poke", [])]
    outs = ["o%d=%s" % (i, hx(v)) for i, v in enumerate(out)]
    outs += ["s%x=%s" % (a, hx(w)) for a, w in zip(keys, words) if w]
    return "in " + " ".join(ins) + " => " + " ".join(outs)


AIR = {"MinimumOffUpAngle": "5.0", "MinimumTimeToLanding": "0.0", "InterpolationRate": "4.0"}


def with_air(text):
    """The perturbed bonnet file with live InAirCourseFollow settings (the shipped ones are the integer -2147483648)."""
    out, g = [], None
    for ln in text.splitlines():
        m = re.match(r"/\w+Cameras/[^/]+\.params/(.*):$", ln)
        g = m.group(1) if m else g
        m = re.match(r"(\t'\d+;(\w+)' = )(\S+)( \(\S+, \S+\))?;$", ln)
        if g == "InAirCourseFollow" and m:
            ln = "%s%s%s;" % (m.group(1), AIR[m.group(2)], m.group(4) or "")
        out.append(ln)
    return "\n".join(out) + "\n"


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "write"
    only = [a.split("=")[1].split(",") for a in sys.argv if a.startswith("--only=")]
    scen = [a.split("=")[1].split(",") for a in sys.argv if a.startswith("--scen=")]
    state = "--state" in sys.argv
    files = {}
    for kind in ("bonnet", "bumper"):
        if only and kind not in only[0]:
            continue
        real = open(os.path.join(UNN, B.FILES[kind]["real"] + ".txt")).read()
        params = perturbed(open(os.path.join(UNN, PERT_BASE[kind] + ".txt")).read(), 11)
        files[os.path.join(OUT, "bb-golden-%s-params.txt" % kind)] = params
        if kind == "bonnet":
            files[os.path.join(OUT, "bb-golden-bonnet-air-params.txt")] = with_air(params)
        for name, frames in scenarios(kind).items():
            if scen and name not in scen[0]:
                continue
            sets = (("pert", with_air(params)),) if name == "air" else (("real", real), ("pert", params))
            for tag, ptxt in sets:
                rows, rw = run(kind, ptxt, frames)
                pre = ["q%s%x=%02x" % (t, off, v) for off, t, v in frames[0][1].get("prepoke", [])]
                outs = ["o%d=%s" % (i, hx(v)) for i, v in enumerate(rw[0])] + ["s%x=%s" % (a, hx(w)) for a, w in zip(STATE_RANGE, rw[1]) if w]
                txt = " ".join(["reset"] + pre + outs) + "\n"
                txt += "\n".join(line(*r) for r in rows) + "\n"
                files[os.path.join(OUT, "bb-golden-%s-%s-%s%s.tsv" % (kind, name, tag, ".state" if state else ""))] = txt
    for path, txt in files.items():
        if mode == "write":
            open(path, "w").write(txt)
        elif not os.path.exists(path) or open(path).read() != txt:
            print("differs:", path)
            sys.exit(1)


if __name__ == "__main__":
    main()
