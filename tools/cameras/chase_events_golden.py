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


RT_FIELDS = [0xE5C, 0xE60, 0xE64, 0xE6C, 0xE70, 0xE74, 0xE7C, 0xE80, 0xE84, 0xE8C, 0xE90, 0xE94, 0xF2C, 0xF30, 0xF34, 0xF3C, 0xF40, 0xF44]
NEAR = 0.2


class Scenario:
    def __init__(self, frames, keys, edits=None, world=False):
        self.frames, self.keys, self.edits, self.world = frames, keys, edits or {}, world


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
    # (a) bump springs (0xaac610, state 0x2a8): a contact at least 2 s after the previous one; criticality 1 (critical), 0.35 (under-damped
    # nemesis truck); `*_over` forces SpringCriticality 1.6 / 2.5 / 0.7 (over-damped Car, Environment, under-damped Furniture) as coverage
    bk = list(range(0x2A8, 0x2D8, 4))
    over = {("Collision/Bump/Car", "SpringCriticality"): 1.6, ("Collision/Bump/Environment", "SpringCriticality"): 2.5,
            ("Collision/Bump/Furniture", "SpringCriticality"): 0.7}
    bcar = {(130, 134): (0, 6.0, 3.0), (260, 263): (0, 6.0, 1.5), (300, 303): (0, 6.0, 4.0)}
    benv = {(130, 134): (1, 6.0, 2.5), (260, 263): (1, 6.0, 4.0)}
    bmix = {(125, 128): (0, 6.0, 2.5), (255, 258): (1, 6.0, 3.0), (385, 388): (2, 6.0, 3.0), (515, 518): (3, 6.0, 3.0), (645, 648): (3, 6.0, 5.0)}

    def air_flag(k0, flag, air):
        def inner(k, f, ev):
            if k >= k0:
                f["flag_f1"], f["air_time"] = flag, air
        return inner

    def both(h1, h2):
        return lambda k, f, ev: (h1(k, f, ev), h2(k, f, ev))

    S["bump_car"] = Scenario(drive(360, hook=pulses(bcar)), bk)
    S["bump_env"] = Scenario(drive(330, hook=pulses(benv)), bk)
    S["bump_env_flag"] = Scenario(drive(330, hook=both(pulses(benv), air_flag(100, 1, 0.0))), bk)
    S["bump_env_air"] = Scenario(drive(330, hook=both(pulses(benv), air_flag(100, 0, 1.6))), bk)
    S["bump_mix"] = Scenario(drive(720, hook=pulses(bmix)), bk)
    S["bump_mix_over"] = Scenario(drive(720, hook=pulses(bmix)), bk, edits=over)

    # (a) nemesis proximity shake (0xaada70, state 0x390): distance to the nearest nemesis truck (shake inside ShakeMaxDistance = 15),
    # time since a collision (0x3c4) in the grow/decay window; `*_grow` forces a 0.3 s grow time; `nem_bump` adds a nemesis-truck bump
    # (its lateral position feeds the roll through mBankInheritanceFactorFromLateralBump)
    nk = list(range(0x2A8, 0x3D8, 4))

    def nemesis(dist_at, coll_at=None):
        def hook(k, f, ev):
            ev[0x390] = [dist_at(k)]
            if coll_at:
                ev[0x3C4] = [coll_at(k), 0.0]
        return hook

    def dist(k):
        return 20.0 if k < 10 else 14.0 - 12.0 * min(1.0, (k - 10) / 80.0) if k < 140 else 3.0 + (k - 140) * 0.2

    def coll(k):
        return 1000.0 if k < 50 else ((k - 50) % 90) / 60.0

    S["nem_shake"] = Scenario(drive(180, hook=nemesis(dist)), nk)
    S["nem_collision"] = Scenario(drive(220, hook=nemesis(dist, coll)), nk)
    S["nem_collision_grow"] = Scenario(drive(220, hook=nemesis(dist, coll)), nk, edits={("Nemesis Proximity/Collisions", "Time For Collision Shake To Grow"): 0.3})
    S["nem_bump"] = Scenario(drive(300, hook=both(nemesis(lambda k: 8.0, lambda k: 1000.0 if k < 130 else (k - 130) / 60.0), pulses({(130, 134): (3, 6.0, 4.0)}))), nk)

    # (a) powerplay audio shake (0xaadef0, 0xaae270, state 0x348, global 0xd9a4a4); `pp_roll` forces RollScale 0.5 and Smoothing 0.6
    pk = list(range(0x348, 0x368, 4))

    def level(k):
        return 0.0 if k < 10 else min(1.0, 0.5 + (k - 10) * 0.01) if k < 80 else 1.0 if k < 260 else 0.8 if k < 330 else 0.0

    def audio(k, f, ev):
        ev[0x364] = [level(k)]

    S["pp_ramp"] = Scenario(drive(400, hook=audio), pk)
    S["pp_roll"] = Scenario(drive(400, hook=audio), pk, edits={("Shake/PowerplayAudio", "RollScale"): 0.5, ("Shake/PowerplayAudio", "Smoothing"): 0.6})

    # (a) Collision/CarVsVarLean (disabled in the shipped data): forced on, contacts of cars on both sides
    lk = list(range(0x368, 0x384, 4))
    lean = {(10, 13): (0, 6.0, 1.0), (40, 43): (0, 6.0, 1.0), (50, 52): (0, 6.0, 1.0), (120, 123): (0, 6.0, 1.0)}

    def side(k, f, ev):
        f["near_rel"] = (0.7 if k < 45 else -0.7, 0.2, 1.5)

    # (b) interest point (0xaaea90): a point to the side and ahead of the car, weight ramping 0 -> 1 -> 0.4; `interest_wide` forces the
    # rotation limits to 60 degrees (the shipped 25 / 10 clamp most of the sweep)
    ik = list(range(0x134, 0x1B8, 4))

    def interest(k, f, ev):
        w = 0.0 if k < 15 else min(1.0, (k - 15) / 40.0) if k < 120 else 0.4
        px, py, pz = f["pos"]
        side = 12.0 if k < 90 else -9.0
        ev[0x238] = [px + side, py + (3.0 if k < 60 else 0.5), pz + 14.0]
        ev[0x248] = [w]

    S["interest"] = Scenario(drive(180, hook=interest), ik)
    S["interest_wide"] = Scenario(drive(180, hook=interest), ik, edits={("InterestPoint", "Max Rotation Pitch Change"): 60.0, ("InterestPoint", "Max Rotation Yaw Change"): 60.0})

    # (b) camera adjustment (0xa86a60): offset along the camera axes (0x218) and yaw / roll added (0x22c, 0x230)
    def adjust(k, f, ev):
        a = min(1.0, k / 30.0)
        ev[0x218] = [0.5 * a, 0.3 * a, -0.4 * a]
        ev[0x228] = [0.0, 0.2 * a, 0.1 * a]

    S["adjust"] = Scenario(drive(120, hook=adjust), ik)
    # (b) free look (0xaae330, state 0x27c): stick deflections, the look-back button, a stick straight back, the last-input memory
    # (`UseLastInput`) and the capped rate (`UseMaximumRate`); the road is tilted so that the world-up quaternion is not the identity
    fk = list(range(0x1B0, 0x2A8, 4))

    def stick(segs, look_back=None):
        def hook(k, f, ev):
            x = y = 0.0
            for (a, b), (sx, sy) in segs.items():
                if a <= k < b:
                    x, y = sx, sy
            ev[0x264] = [x, y, 0.3, 0.8]
            ev[0x274] = [1 if look_back and look_back[0] <= k < look_back[1] else 0]
            f["frame1"] = (0.15, 0.9887, 0.0)
            f["frame2"] = (0.0, 0.0, 1.0)
        return hook

    segs = {(20, 70): (-0.9, 0.3), (70, 120): (-1.0, -0.4), (120, 160): (0.1, 0.9), (160, 175): (0.5, 0.3), (175, 230): (-0.3, -0.2)}
    S["fl_stick"] = Scenario(drive(260, hook=stick(segs)), fk)
    S["fl_last"] = Scenario(drive(260, hook=stick(segs)), fk, edits={("FreeLook", "UseLastInput"): "true"})
    S["fl_rate"] = Scenario(drive(260, hook=stick(segs)), fk, edits={("FreeLook", "UseMaximumRate"): "true", ("FreeLook", "YawChangeRateMaximum"): 90.0})
    S["fl_back"] = Scenario(drive(200, hook=stick({}, look_back=(30, 110))), fk)
    S["fl_back_stick"] = Scenario(drive(200, hook=stick({(30, 110): (-1.0, 0.05), (110, 130): (-0.9, 0.4)})), fk)
    S["fl_instant"] = Scenario(drive(200, hook=stick(segs)), fk, edits={("FreeLook", "InterpolationTime"): 0.0})

    def air(k, f, ev):
        stick(segs)(k, f, ev)
        if 90 <= k < 150:
            f["air_time"] = (k - 90) / 60.0

    S["fl_air"] = Scenario(drive(220, hook=air), fk)
    # (d) split screen (0x261 / 0x262: 0.9 distance and FoV scales, 1.2 shake scale, pull-back to 6 m) and the degenerate up vector (a
    # vertical view vector ends the update early); the camera is moved forward by `adjust` so that the pull-back fires
    def split(k, f, ev):
        ev[0x261] = [1 if k >= 10 else 0]
        ev[0x262] = [1 if k >= 40 else 0]
        z = 0.0 if k < 20 else 3.0 if k < 60 else 0.5
        ev[0x218] = [0.0, 0.0, z]

    S["split"] = Scenario(drive(100, hook=split), ik)
    vertical = {("BasicPosition", "Distance"): 0.0, ("FocalPoint", "Distance"): 0.0, ("FocalPoint", "Height"): 3.0}
    S["vertical"] = Scenario(drive(40, speed=0.0), ik, edits=vertical)
    # (c) camera collision (0xa87b90, state 0x3d4..0x454): the Havok box cast returns the scripted hits; casts run once the car has been on the
    # ground for 2 s (frame 120), or in free look; with the car airborne and no free look only the third cast runs
    wk = list(range(0x3DC, 0x458, 4))

    def casts(table, base=None):
        def hook(k, f, ev):
            if base:
                base(k, f, ev)
            for (a, b), script in table.items():
                if a <= k < b:
                    ev["casts"] = script
        return hook

    S["cc_none"] = Scenario(drive(200, hook=casts({})), wk, world=True)
    S["cc_hit"] = Scenario(drive(200, hook=casts({(130, 140): [0.5, 0.3], (150, 155): [None, 0.4], (160, 165): [0.25, None], (170, 172): [0.0, 1.0]})), wk, world=True)

    def airborne(k, f, ev):
        if 130 <= k < 190:
            f["air_time"] = 0.5

    S["cc_third"] = Scenario(drive(200, hook=casts({(135, 145): [0.6], (150, 160): [0.0], (165, 170): [1.0]}, airborne)), wk, world=True)
    S["cc_free"] = Scenario(drive(200, hook=casts({(60, 80): [0.5, 0.35], (100, 120): [None, 0.2]}, stick({(50, 150): (-0.9, 0.3)}))), wk, world=True)
    S["cc_speed"] = Scenario(drive(200, speed=60.0, hook=casts({(130, 140): [0.5, 0.3], (150, 160): [0.8]})), wk, world=True)
    S["lean"] = Scenario(drive(220, hook=both(pulses(lean), side)), lk, edits={("Collision/CarVsVarLean", "Enabled"): "true"})
    return S


def chassis(f):
    """The car body box (race table words) of a frame: position, axes of the subject, local corners of a 1.8 x 0.9 x 4.3 m body."""
    return list(f["pos"]) + list(f["rot0"]) + list(f["rot1"]) + list(f["rot2"]) + [-0.9, -0.3, -2.1, 0.9, 0.6, 2.2]


def run(params_text, sc):
    e = C.Chase(params_text, hidden=True, world=sc.world)
    S = C.SUBJ
    if sc.world:
        e.wf(C.OUT + 0x64, NEAR)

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
        if sc.world:
            for off, v in zip(RT_FIELDS, chassis(f)):
                e.wf(C.RT + off, v)
            e.script, e.casts, e.cast_i = list(ev.get("casts", [])), [], 0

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
        casts = list(e.casts) if sc.world else []
        rows.append((dt, f, ev, out, [e.r32(C.CAM + a) for a in sc.keys], casts))
    return rows, (reset_out, reset_words)


def line(dt, f, ev, out, words, keys, casts=(), world=False):
    ins = ["dt=" + hx(f32(dt))]
    for name, off, n, kind in G.FIELDS:
        v = f[name]
        v = (v,) if n == 1 else v
        for i in range(n):
            ins.append("%s.%d=%s" % (name, i, hx(f32(v[i]) if kind == "f" else int(v[i]))))
    for off, kind, v in ev_words(ev):
        ins.append("ev.%x=%s" % (off, hx(f32(v)) if kind == "f" else "%08x" % int(v)))
    if world:
        for off, v in zip(RT_FIELDS, chassis(f)):
            ins.append("rt.%x=%s" % (off, hx(f32(v))))
        for i, r in enumerate(ev.get("casts", [])):
            ins.append("cast.%d=%s" % (i, "ffffffff" if r is None else hx(f32(r))))
    outs = ["o%d=%s" % (i, hx(v)) for i, v in enumerate(out)]
    outs += ["cq%d.%d=%s" % (i, j, hx(v)) for i, c in enumerate(casts) for j, v in enumerate(c)]
    outs += ["s%x=%s" % (a, hx(w)) for a, w in zip(keys, words) if w]
    return "in " + " ".join(ins) + " => " + " ".join(outs)


def texts(only=None):
    """Yields (path, text) per scenario file."""
    params = G.perturbed_params()
    for name, sc in scenarios().items():
        if only and name not in only:
            continue
        for tag, base in (("real", open(G.REAL).read()), ("pert", params)):
            ptxt = set_params(base, sc.edits) if sc.edits else base
            rows, (ro, rw) = run(ptxt, sc)
            txt = "".join("edit %s|%s=%s\n" % (g, l, v) for (g, l), v in sc.edits.items())
            txt += "keys %x-%x\n" % (sc.keys[0], sc.keys[-1] + 4)
            txt += "world %s\n" % NEAR if sc.world else ""
            txt += "reset " + " ".join("o%d=%s" % (i, hx(v)) for i, v in enumerate(ro)) + " " + " ".join(
                "s%x=%s" % (a, hx(w)) for a, w in zip(sc.keys, rw) if w) + "\n"
            txt += "\n".join(line(dt, f, ev, out, w, sc.keys, c, sc.world) for dt, f, ev, out, w, c in rows) + "\n"
            yield os.path.join(OUT, "chase-ev-%s-%s.tsv" % (name, tag)), txt


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "write"
    only = [a.split("=")[1].split(",") for a in sys.argv if a.startswith("--only=")]
    for path, txt in texts(only[0] if only else None):
        if mode == "write":
            open(path, "w").write(txt)
        elif not os.path.exists(path) or open(path).read() != txt:
            print("differs:", path)
            sys.exit(1)


if __name__ == "__main__":
    main()
