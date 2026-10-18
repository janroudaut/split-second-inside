"""Golden vectors for the AI route planner (`SSAI::cRoutePlanner::Update`, 0x52dcc0 and everything it calls) run in the interpreter on real tracks.

    golden_planner.py write   -> specs/data/ai-golden-planner.tsv
    golden_planner.py check   -> exit 1 when the file differs from what the interpreter produces now

A run drives one planner along a lane: a reference position advances along the planner's own route (so forks are the planner's choice), the car is
put at its bilinear point with a lateral offset, sometimes kicked off the lane for a few steps (dead reckoning, relocation, re-seeding), and the
planner is updated at 60 Hz. Rows: `pinit` (the state after the executable's own `Init` 0xa494a0: route, position, hypotheses), then one `pstep` per
update (inputs: position, velocity, heading, skill, flags; outputs: route, position, hypotheses, flags, generator state).
"""
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
from emu import f32  # noqa: E402
from golden_lane import hx, lips  # noqa: E402
from planner_emu import CAR, PL, RNG, build_env  # noqa: E402

OUT_TSV = os.path.join(ROOT, "specs/data/ai-golden-planner.tsv")
TRACKS = (("nem_training", "a"), ("docks", "b"), ("graveyard", "a"), ("powerplant", "b"), ("airport_test_03", "a"))
STEPS = int(os.environ.get("STEPS", "500"))
RUNS = int(os.environ.get("RUNS", "3"))


def state(env, e):
    """name=value list of the planner after an update."""
    route = env.route()
    pos = env.pos()
    hy = env.hyps()
    out = [("nroute", len(route))] + [("rt%d" % k, s) for k, s in enumerate(route)]
    out += [("valid", int(pos is not None)), ("link", pos[0] if pos else 0), ("flat", pos[1] if pos else 0.0), ("falong", pos[2] if pos else 0.0)]
    out += [("nh", len(hy))] + [("hl%d" % k, h[0]) for k, h in enumerate(hy)] + [("hlat%d" % k, h[1]) for k, h in enumerate(hy)] + [("hal%d" % k, h[2]) for k, h in enumerate(hy)]
    out += [("chg", e.rb(PL + 0x7C, 1)[0]), ("fork", e.rb(PL + 0x7D, 1)[0]), ("facc", e.rf(PL + 0x78)), ("ftimer", e.rf(PL + 0x94)), ("rng", e.r32(RNG))]
    return out


def fmt(kv):
    return " ".join("%s=%s" % (k, hx(v)) for k, v in kv)


def run(name, lip, r, ri):
    e, g, env = build_env(lip)
    n, l, c = g.n, g.l, g.c
    secs = [struct.unpack_from("<13I", lip, 0x24 + n * 0x50 + l * 0x100 + 0x34 * i) for i in range(c)]
    link = r.randrange(l)
    lat0, t0 = 0.5, f32(r.uniform(0, 1))
    P = g.position(e, 5, link, lat0, t0)

    def world(lat_off):
        e.wf(P + 8, f32(0.5 + lat_off))
        e.st = []
        e.call(0x4F3430, ecx=P, args=[0x4C000100], limit=20000)
        out = [e.rf(0x4C000100 + 4 * k) for k in range(3)]
        e.wf(P + 8, 0.5)
        return out

    skill = f32(r.choice([0.0, 0.4, 0.8, 1.0]))
    flags = r.choice([(0, 0), (0, 0), (1, 0), (0, 1)])
    w = world(0.0)
    car = dict(pos=w, vel=(0.0, 0.0, 10.0), fwd=(0.0, 0.0, 1.0), dt=f32(1 / 60), skill=skill, f169d=flags[0], f16a0=flags[1])
    env.set_car(car["pos"], car["vel"], car["fwd"], car["dt"], skill, flags[0], flags[1])
    env.init(w)
    rows = []
    ins = [("fpx", w[0]), ("fpy", w[1]), ("fpz", w[2]), ("fskill", skill), ("f169d", flags[0]), ("f16a0", flags[1])]
    rows.append("pinit %s %d in %s => %s" % (name, ri, fmt(ins), fmt(state(env, e))))
    kick = 0
    kick_kind = 0
    for k in range(STEPS):
        cur = (e.r32(P + 4) - 0x42000000) // 12
        cs = struct.unpack_from("<I", lip, 0x24 + n * 0x50 + 0x100 * cur + 0xCC)[0]
        pr = env.route()
        rr = pr[pr.index(cs):] if cs in pr else [cs]
        while len(rr) < 30:
            rr.append(secs[rr[-1]][8] if secs[rr[-1]][3] >> 8 & 255 else rr[-1])
        e.w32(P + 0x10, 0x4B000000)
        e.w32(0x4B000000, len(rr))
        for j, s in enumerate(rr):
            e.w32(0x4B000000 + 0x10 + 4 * j, g.section(s))
        step = f32(r.choice([0.6, 1.2, 1.2, 2.0, 3.0]))
        e.st = []
        e.call(0xA46740, ecx=P, args=[step], limit=2000000)
        if kick == 0 and r.random() < 0.03:
            kick, kick_kind = r.randrange(1, 4), r.randrange(7)
        lat_off = 0.0
        dy = 0.0
        if kick:
            kick -= 1
            lat_off = [0.4, -0.4, 0.0, 0.0, 3.0, -3.0, 6.0][kick_kind] * (1 + kick)
            dy = [0.0, 0.0, 3.0, 40.0, 0.0, 0.0, 0.0][kick_kind]
        else:
            lat_off = f32(r.uniform(-0.05, 0.05))
        w = world(lat_off)
        w[1] = f32(w[1] + dy + r.uniform(-0.3, 0.3))
        vz = f32(r.choice([20.0, 30.0, 45.0]))
        vel = (f32(r.uniform(-1, 1)), 0.0, vz)
        hx_, hz_ = f32(r.uniform(-0.3, 0.3)), 1.0
        env.set_car(w, vel, (hx_, 0.0, hz_), f32(1 / 60), skill, flags[0], flags[1])
        env.update()
        ins = [("fpx", w[0]), ("fpy", w[1]), ("fpz", w[2]), ("fvx", vel[0]), ("fvz", vel[2]), ("fhx", hx_)]
        rows.append("pstep %s %d %d in %s => %s" % (name, ri, k, fmt(ins), fmt(state(env, e))))
    return rows


def build_rows():
    r = random.Random(1234)
    rows = []
    for lv, s in TRACKS:
        lip = lips()[f"{lv}_{s}"]
        for ri in range(RUNS):
            rows += run(f"{lv}_{s}", lip, r, ri)
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build_rows()
    if sys.argv[1:] == ["write"]:
        open(OUT_TSV, "w").write(data)
        print("wrote", OUT_TSV, len(data.splitlines()), "rows", len(data), "bytes")
    elif sys.argv[1:] == ["show"]:
        print(data[:2500])
    else:
        sys.exit(0 if open(OUT_TSV).read() == data else 1)
