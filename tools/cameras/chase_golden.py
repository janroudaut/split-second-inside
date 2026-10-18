"""Golden vectors for the Rust chase camera: scenarios of a subject (a car) driven through the ORIGINAL camera code.

    chase_golden.py write [--state]   -> specs/data/chase-golden-<scenario>.tsv  (--state: also every state word, untracked debug files)
    chase_golden.py check             -> exit 1 when a committed file differs from what the interpreter produces now

A line is `in dt=.. <subject fields> => pos.0.. basis.0.. fov fov43 near far [s<offset>=..]`, values as hex bit patterns of f32.
The camera parameters are a deterministic perturbation of the real MuscleChaseLowEnd values (so no game text is stored) written to
specs/data/chase-golden-params.txt in the `.params` format.
"""
import math
import os
import random
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import chase_oracle as C  # noqa: E402
from emu import bits, f32  # noqa: E402

OUT = os.path.join(ROOT, "specs/data")
REAL = os.path.join(ROOT, "out/resident/_unnamed/4b354296.txt")        # MuscleChaseLowEnd, ShakeOriginDistance 0
PERT_BASE = os.path.join(ROOT, "out/resident/_unnamed/dabc883d.txt")   # MuscleChase, ShakeOriginDistance 1
# (name, offset, count, kind) of the subject snapshot (cVehicleSubject 0xc5a15c, fields written by 0xa81c60)
FIELDS = [("pos", 0x04, 3, "f"), ("rot0", 0x14, 3, "f"), ("rot1", 0x24, 3, "f"), ("rot2", 0x34, 3, "f"), ("vel", 0x44, 3, "f"),
          ("angvel", 0x54, 3, "f"), ("frame0", 0x64, 3, "f"), ("frame1", 0x74, 3, "f"), ("frame2", 0x84, 3, "f"),
          ("local_vel", 0x94, 3, "f"), ("wheel_pt", 0xA4, 3, "f"), ("angle", 0xB4, 1, "f"), ("angle_deg", 0xB8, 1, "f"),
          ("air_time", 0xBC, 1, "f"), ("time_to_land", 0xC0, 1, "f"), ("near_rel", 0xC4, 3, "f"), ("near_kind", 0xD4, 1, "i"),
          ("near_dist", 0xD8, 1, "f"), ("near_pos", 0xDC, 3, "f"), ("f_ec", 0xEC, 1, "f"), ("drifting", 0xF0, 1, "b"),
          ("flag_f1", 0xF1, 1, "b"), ("drift_time", 0xF4, 1, "f"), ("f_f8", 0xF8, 1, "f"), ("f_fc", 0xFC, 1, "f")]
STATE = range(0x134, 0x460, 4)
KEYS = (0x134, 0x154, 0x178, 0x19c, 0x1b0, 0x1b4, 0x210, 0x214, 0x24c, 0x250, 0x254, 0x278, 0x2d0, 0x28c, 0x298)


def hx(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)


def perturbed_params(seed=11):
    """The real file with every float/int value moved by up to +-25 % inside its range (curves excluded), as `.params` text."""
    r = random.Random(seed)
    out = []
    for ln in open(PERT_BASE).read().splitlines():
        m = re.match(r"(\t'\d+;.*?' = )(-?[0-9.]+(?:e-?\d+)?)( \((\S+), (\S+)\))?;$", ln)
        if m and "." in m.group(2):
            lo, hi = (float(m.group(4)), float(m.group(5))) if m.group(3) else (-1e9, 1e9)
            v = float(m.group(2))
            v2 = min(hi, max(lo, v * (1 + 0.25 * (2 * r.random() - 1))))
            ln = "%s%s%s;" % (m.group(1), repr(float(f32(v2))), m.group(3) or "")
        out.append(ln)
    return "\n".join(out) + "\n"


def frame_from(sim, drifting=False, drift_time=0.0, air=0.0):
    yaw, pitch, speed, beta = sim["yaw"], sim.get("pitch", 0.0), sim["speed"], sim.get("beta", 0.0)
    sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
    fwd = (sy * cp, sp, cy * cp)
    right = (cy, 0.0, -sy)
    up = (-sy * sp, cp, -cy * sp)
    vy = yaw + beta
    vel = (math.sin(vy) * speed, math.sin(pitch) * speed * (1 if not air else 0) + sim.get("vy", 0.0), math.cos(vy) * speed)
    f = {"pos": sim["pos"], "rot0": right, "rot1": up, "rot2": fwd, "frame0": right, "frame1": up, "frame2": fwd,
         "vel": vel, "angvel": (0.0, sim.get("yawrate", 0.0), 0.0), "local_vel": (math.sin(beta) * speed, 0.0, math.cos(beta) * speed),
         "wheel_pt": (0.0, 0.0, 0.0), "angle": beta, "angle_deg": beta * 57.2957764, "air_time": air, "time_to_land": 0.0,
         "near_rel": (0.0, 0.0, 0.0), "near_kind": 5, "near_dist": 999.0, "near_pos": (0.0, 0.0, 0.0), "f_ec": 0.5,
         "drifting": 1 if drifting else 0, "flag_f1": 0, "drift_time": drift_time if drifting else 0.0, "f_f8": 0.0, "f_fc": 0.0}
    return f


def scenarios():
    S = {}
    dt = 1 / 60

    def drive(n, f):
        sim = {"pos": [0.0, 0.5, 0.0], "yaw": 0.0, "speed": 0.0}
        fr = []
        for k in range(n):
            f(sim, k)
            sim["pos"][0] += math.sin(sim["yaw"] + sim.get("beta", 0.0)) * sim["speed"] * dt
            sim["pos"][2] += math.cos(sim["yaw"] + sim.get("beta", 0.0)) * sim["speed"] * dt
            fr.append((dt, sim))
        return fr

    def build(n, f, flags=None):
        sim = {"pos": [0.0, 0.5, 0.0], "yaw": 0.0, "speed": 0.0}
        out = []
        for k in range(n):
            extra = f(sim, k) or {}
            sim["pos"][0] += math.sin(sim["yaw"] + sim.get("beta", 0.0)) * sim["speed"] * dt
            sim["pos"][2] += math.cos(sim["yaw"] + sim.get("beta", 0.0)) * sim["speed"] * dt
            out.append((dt, frame_from(sim, **extra)))
        return out

    S["rest"] = build(60, lambda s, k: None)

    def accel(s, k):
        s["speed"] = min(60.0, k * 0.25)
    S["accel"] = build(300, accel)

    def sweep(s, k):
        s["speed"] = 30.0
        s["yawrate"] = 0.6 * math.sin(k / 40.0)
        s["yaw"] += s["yawrate"] * dt
    S["sweep"] = build(400, sweep)

    def slide(s, k):
        s["speed"] = 35.0
        s["beta"] = 0.5 * min(1.0, k / 60.0) * (1 if (k // 200) % 2 == 0 else -1)
        s["yawrate"] = 0.4
        s["yaw"] += s["yawrate"] * dt * (1 if (k // 200) % 2 == 0 else -1)
        return {"drifting": abs(s["beta"]) > 0.2, "drift_time": k * dt}
    S["slide"] = build(400, slide)

    def hill(s, k):
        s["speed"] = 25.0
        s["pitch"] = 0.25 * math.sin(k / 50.0)
    S["hill"] = build(300, hill)

    def jump(s, k):
        s["speed"] = 40.0
        air = 0.0
        if 100 <= k < 160:
            air = (k - 100) * dt
            s["vy"] = 6.0 - 12.0 * (k - 100) * dt
            s["pos"][1] += s["vy"] * dt
            s["pitch"] = 0.15 * math.sin((k - 100) / 20.0)
        else:
            s["pitch"] = 0.0
            s["vy"] = 0.0
        return {"air": air}
    S["jump"] = build(250, jump)
    return S


def run(params_text, frames, state=False, collision=False):
    e = C.Chase(params_text, collision=collision)
    S = C.SUBJ

    def put(f):
        for name, off, n, kind in FIELDS:
            v = f[name]
            v = (v,) if n == 1 else v
            for i in range(n):
                if kind == "f":
                    e.wf(S + off + 4 * i, v[i])
                elif kind == "i":
                    e.w32(S + off + 4 * i, v[i])
                else:
                    e.wb(S + off + i, bytes([v[i]]))
    rows = []
    put(frames[0][1])
    e.call(C.RESET, ecx=C.CAM, limit=2000000)
    o = C.OUT
    reset_out = [e.rf(o + 4 + 4 * i) for i in range(3)] + [e.rf(o + b + 4 * i) for b in (0x14, 0x24, 0x34) for i in range(3)] + [e.rf(o + 0x44), e.rf(o + 0x48)]
    reset_words = ([e.r32(C.CAM + a) for a in STATE], reset_out) if state else None
    for dt, f in frames:
        put(f)
        e.call(C.UPDATE, ecx=C.CAM, args=[f32(dt)], limit=2000000)
        o = C.OUT
        out = [e.rf(o + 4 + 4 * i) for i in range(3)] + [e.rf(o + b + 4 * i) for b in (0x14, 0x24, 0x34) for i in range(3)]
        out += [e.rf(o + 0x44), e.rf(o + 0x48)]
        words = [e.r32(C.CAM + a) for a in (STATE if state else KEYS)]
        rows.append((dt, f, out, words))
    return rows, reset_words


def line(dt, f, out, words):
    ins = ["dt=" + hx(f32(dt))]
    for name, off, n, kind in FIELDS:
        v = f[name]
        v = (v,) if n == 1 else v
        for i in range(n):
            ins.append("%s.%d=%s" % (name, i, hx(f32(v[i]) if kind == "f" else int(v[i]))))
    outs = ["o%d=%s" % (i, hx(v)) for i, v in enumerate(out)]
    keys = STATE if len(words) == len(STATE) else KEYS
    outs += ["s%x=%s" % (a, hx(w)) for a, w in zip(keys, words) if w or keys is KEYS]
    return "in " + " ".join(ins) + " => " + " ".join(outs)


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "write"
    state = "--state" in sys.argv
    os.makedirs(OUT, exist_ok=True)
    params = perturbed_params()
    files = {os.path.join(OUT, "chase-golden-params.txt"): params}
    only = [a.split("=")[1] for a in sys.argv if a.startswith("--only=")]
    for name, frames in scenarios().items():
        if only and name not in only[0].split(","):
            continue
        for tag, ptxt in (("real", open(REAL).read()), ("pert", params)):
            if "--real-only" in sys.argv and tag != "real":
                continue
            if tag == "real" and name not in ("accel", "sweep", "slide") and not state:
                continue
            rows, rw = run(ptxt, frames, state=state)
            txt = "\n".join(line(*r) for r in rows) + "\n"
            if rw is not None:
                txt = "reset " + " ".join("o%d=%s" % (i, hx(v)) for i, v in enumerate(rw[1])) + " " + " ".join("s%x=%s" % (a, hx(w)) for a, w in zip(STATE, rw[0]) if w) + "\n" + txt
            files[os.path.join(OUT, "chase-golden-%s-%s%s.tsv" % (name, tag, ".state" if state else ""))] = txt
    for path, txt in files.items():
        if mode == "write":
            open(path, "w").write(txt)
        elif not os.path.exists(path) or open(path).read() != txt:
            print("differs:", path)
            sys.exit(1)


if __name__ == "__main__":
    main()
