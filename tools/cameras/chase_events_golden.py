"""Golden vectors of the event-driven chase camera paths (docs/27c): the ORIGINAL cChaseCamera::Update run on the interpreter with
subject contact events and the values the game writes into the camera object (free-look stick, interest point, nemesis, powerplay).

    chase_events_golden.py write [--only=a,b]   -> specs/data/chase-ev-<scenario>-<real|pert>.tsv
    chase_events_golden.py check [--only=a,b]   -> exit 1 when a committed file differs from the interpreter

A line is `in dt=.. <subject fields> ev.<offset>=.. => o0..o13 s<offset>=..`: `ev.*` are the camera-object words written before the
update (all of them, every frame; the setters and the director write them every frame), `o*` the camera, `s*` the state words of the
scenario's key ranges. Parameters: the real MuscleChaseLowEnd values (`real`) or the +-25 % perturbation of chase_golden (`pert`);
a scenario may force flags/zero fields on both (coverage overrides, listed in the scenario).
"""
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import chase_golden as G  # noqa: E402
import chase_oracle as C  # noqa: E402
from emu import bits, f32  # noqa: E402

OUT = os.path.join(ROOT, "specs/data")
# (offset, count, kind) of the camera-object words an event frame carries; defaults are the idle values
EV = [(0x218, 3, "f"), (0x228, 3, "f"), (0x238, 3, "f"), (0x248, 1, "f"), (0x260, 1, "b"), (0x261, 1, "b"), (0x262, 1, "b"),
      (0x264, 4, "f"), (0x274, 1, "b"), (0x364, 1, "f"), (0x390, 1, "f"), (0x3A4, 3, "f"), (0x3B4, 3, "f"), (0x3C4, 2, "f")]
EV_DEFAULT = {0x390: [999.0]}
DT = 1 / 60


def hx(v):
    return G.hx(v)


def ev_words(ev):
    """{offset: [values]} -> flat [(offset, kind, value)] covering every EV word."""
    out = []
    for off, n, kind in EV:
        vals = ev.get(off, EV_DEFAULT.get(off, [0] * n))
        for i in range(n):
            out.append((off + 4 * i if kind == "f" else off + i, kind, vals[i]))
    return out


def set_params(text, edits):
    """Forces `group.leaf = value` in a .params text (coverage overrides)."""
    for (group, leaf), value in edits.items():
        g = None
        out = []
        for ln in text.splitlines():
            m = re.match(r"/ChaseCameras/[^/]+\.params/(.*):$", ln)
            if m:
                g = m.group(1)
            m = re.match(r"(\t'\d+;%s' = )(\S+?)( \(\S+, \S+\))?;$" % re.escape(leaf), ln)
            if g == group and m:
                ln = "%s%s%s;" % (m.group(1), value, m.group(3) or "")
            out.append(ln)
        text = "\n".join(out) + "\n"
    return text


class Scenario:
    def __init__(self, frames, keys, edits=None, collision=None):
        self.frames, self.keys, self.edits, self.collision = frames, keys, edits or {}, collision


def drive(n, speed=30.0, yawrate=0.0, hook=None):
    """n frames of a car driving; hook(k, f, ev) may change the subject fields f and the camera words ev of frame k."""
    sim = {"pos": [0.0, 0.5, 0.0], "yaw": 0.0, "speed": speed}
    out = []
    for k in range(n):
        sim["yaw"] += yawrate * DT
        sim["pos"][0] += math.sin(sim["yaw"]) * sim["speed"] * DT
        sim["pos"][2] += math.cos(sim["yaw"]) * sim["speed"] * DT
        sim["yawrate"] = yawrate
        f = G.frame_from(sim)
        ev = {}
        if hook:
            hook(k, f, ev)
        out.append((DT, f, ev))
    return out


def contact(kind, strength, length):
    """Subject contact fields of the strongest contact: `strength` = near_dist (gate > 1), `length` = |near_pos - velocity| (shake size)."""
    def hook(k, f, ev):
        f["near_kind"], f["near_dist"] = kind, strength
        v = f["vel"]
        f["near_pos"] = (v[0] + 0.6 * length, v[1] + 0.0, v[2] + 0.8 * length)
        f["near_rel"] = (0.7, 0.2, 1.5)
    return hook


def pulses(spec):
    """hook applying contact(kind, strength, length) on the listed frame ranges {(a, b): (kind, strength, length)}."""
    def hook(k, f, ev):
        for (a, b), (kind, strength, length) in spec.items():
            if a <= k < b:
                contact(kind, strength, length)(k, f, ev)
    return hook


def scenarios():
    S = {}
    # (a) contact shakes: Car (kind 0), Environment (1), Collidable (2, never produced by a vehicle), and a mix; the roll scales are 0 in
    # the data, so `*_roll` forces RollScale 0.5 and Smoothing 0.6 on the three groups
    ck = list(range(0x2D8, 0x340, 4))
    roll = {(g, "RollScale"): 0.5 for g in ("Shake/Collisions_Car", "Shake/Collisions_Environment", "Shake/Collisions_Collidable")}
    roll.update({(g, "Smoothing"): 0.6 for g in ("Shake/Collisions_Car", "Shake/Collisions_Environment", "Shake/Collisions_Collidable")})
    car = {(10, 14): (0, 5.0, 0.4), (40, 44): (0, 5.0, 2.5), (70, 72): (0, 1.5, 0.15)}
    env = {(10, 14): (1, 5.0, 3.0), (40, 44): (1, 5.0, 10.0), (70, 72): (1, 9.0, 25.0)}
    col = {(10, 14): (2, 5.0, 0.2), (40, 44): (2, 5.0, 0.3), (70, 72): (2, 9.0, 0.9)}
    mix = {(10, 13): (0, 5.0, 0.8), (13, 16): (1, 6.0, 12.0), (20, 24): (2, 5.0, 0.5), (24, 27): (0, 5.0, 3.0)}
    def drifting(a, b, inner):
        def hook(k, f, ev):
            inner(k, f, ev)
            if a <= k < b:
                f["drifting"], f["drift_time"], f["angle_deg"], f["angle"] = 1, (k - a) * DT, 12.0, 0.2094
        return hook

    S["coll_drift"] = Scenario(drive(110, hook=drifting(5, 60, pulses(env))), ck)
    for name, spec in (("coll_car", car), ("coll_env", env), ("coll_col", col), ("coll_mix", mix)):
        S[name] = Scenario(drive(110, hook=pulses(spec)), ck)
        S[name + "_roll"] = Scenario(drive(110, hook=pulses(spec)), ck, edits=roll)
    return S


def run(params_text, sc):
    e = C.Chase(params_text, collision=sc.collision is not None, hidden=True)
    S = C.SUBJ

    def put(f, ev):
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
        for off, kind, v in ev_words(ev):
            if kind == "f":
                e.wf(C.CAM + off, v)
            else:
                e.wb(C.CAM + off, bytes([v]))

    rows = []
    put(sc.frames[0][1], sc.frames[0][2])
    e.call(C.RESET, ecx=C.CAM, limit=2000000)
    o = C.OUT
    reset_out = [e.rf(o + 4 + 4 * i) for i in range(3)] + [e.rf(o + b + 4 * i) for b in (0x14, 0x24, 0x34) for i in range(3)] + [e.rf(o + 0x44), e.rf(o + 0x48)]
    reset_words = [e.r32(C.CAM + a) for a in sc.keys]
    for dt, f, ev in sc.frames:
        put(f, ev)
        e.call(C.UPDATE, ecx=C.CAM, args=[f32(dt)], limit=2000000)
        o = C.OUT
        out = [e.rf(o + 4 + 4 * i) for i in range(3)] + [e.rf(o + b + 4 * i) for b in (0x14, 0x24, 0x34) for i in range(3)]
        out += [e.rf(o + 0x44), e.rf(o + 0x48)]
        rows.append((dt, f, ev, out, [e.r32(C.CAM + a) for a in sc.keys]))
    return rows, (reset_out, reset_words)


def line(dt, f, ev, out, words, keys):
    ins = ["dt=" + hx(f32(dt))]
    for name, off, n, kind in G.FIELDS:
        v = f[name]
        v = (v,) if n == 1 else v
        for i in range(n):
            ins.append("%s.%d=%s" % (name, i, hx(f32(v[i]) if kind == "f" else int(v[i]))))
    for off, kind, v in ev_words(ev):
        ins.append("ev.%x=%s" % (off, hx(f32(v)) if kind == "f" else "%08x" % int(v)))
    outs = ["o%d=%s" % (i, hx(v)) for i, v in enumerate(out)]
    outs += ["s%x=%s" % (a, hx(w)) for a, w in zip(keys, words) if w]
    return "in " + " ".join(ins) + " => " + " ".join(outs)


def texts(only=None):
    params = G.perturbed_params()
    files = {}
    for name, sc in scenarios().items():
        if only and name not in only:
            continue
        for tag, base in (("real", open(G.REAL).read()), ("pert", params)):
            ptxt = set_params(base, sc.edits) if sc.edits else base
            rows, (ro, rw) = run(ptxt, sc)
            txt = "".join("edit %s|%s=%s\n" % (g, l, v) for (g, l), v in sc.edits.items())
            txt += "keys %x-%x\n" % (sc.keys[0], sc.keys[-1] + 4)
            txt += "reset " + " ".join("o%d=%s" % (i, hx(v)) for i, v in enumerate(ro)) + " " + " ".join(
                "s%x=%s" % (a, hx(w)) for a, w in zip(sc.keys, rw) if w) + "\n"
            txt += "\n".join(line(dt, f, ev, out, w, sc.keys) for dt, f, ev, out, w in rows) + "\n"
            files[os.path.join(OUT, "chase-ev-%s-%s.tsv" % (name, tag))] = txt
    return files


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "write"
    only = [a.split("=")[1].split(",") for a in sys.argv if a.startswith("--only=")]
    for path, txt in texts(only[0] if only else None).items():
        if mode == "write":
            open(path, "w").write(txt)
        elif not os.path.exists(path) or open(path).read() != txt:
            print("differs:", path)
            sys.exit(1)


if __name__ == "__main__":
    main()
