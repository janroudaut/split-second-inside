"""Golden vectors for the AI follower `SSAI::cFollowCloseRacingLine::update` (`0x522510`) run in the interpreter on a real track.

    golden_follow.py write   -> specs/data/ai-golden-follow.tsv
    golden_follow.py check   -> exit 1 when the file differs from what the interpreter produces now

The track object graph comes from `lane_emu.py`; the follower, its context, the car record and the output record are plain memory at fixed
addresses. Stubs replace what is not transcribed: the obstacle collection `0x520f20` (sets the obstacle offset to -1000 and clears the list),
the obstacle adjustment `0x528cb0` (no obstacle), the avoidance post-process `0x521c50` (returns its look-ahead argument unchanged) and the
race-end test (`0x791a10` large, `0x791be0` = 2). Each row is one update: the car and its navigator position in, the aim point, the
destination speed, the look-ahead and the 25 predicted entries out.
"""
import math
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
import emu as _emu  # noqa: E402
from emu import bits, f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):  # shared interpreter, edited elsewhere: pin the unrounded transcendentals the Rust ports assume
    _emu.ROUND_TRANSCENDENTALS = False
from golden_lane import hx, line  # noqa: E402
from lane_emu import LINKS, build  # noqa: E402

OUT_TSV = os.path.join(ROOT, "specs/data/ai-golden-follow.tsv")
FOL, CTX, OWNER, MGR, PCI, CAR, OUT, STATE, LREC, ROUTE = 0x50000000, 0x51000000, 0x52000000, 0x53000000, 0x54000000, 0x55000000, 0x56000000, 0x57000000, 0x58000000, 0x59000000
CP = STATE + 0x50
START = 0x5A000000
STEPS = 4
TRACKS = (("nem_training", "a"), ("graveyard", "a"), ("docks", "b"), ("powerplant", "b"))


def stubs(e):
    def collect(m):
        m.wf(FOL + 0x17D0, -1000.0)
        m.w32(FOL + 0x17E0, 0)
    e.hook(0x520F20, collect, pops=4)
    e.hook(0x528CB0, lambda m: m.regs.__setitem__("eax", 0), pops=8)

    def avoid(m):
        m.st = [m.rf(m.regs["esp"] + 4)]
    e.hook(0x521C50, avoid, pops=8)
    e.hook(0x791A10, lambda m: m.fpush(m.rf(START)), pops=0)
    e.hook(0x791BE0, lambda m: m.regs.__setitem__("eax", m.r32(START + 4)), pops=0)

    def memcpy(m):
        d, s_, n = m.arg(0), m.arg(1), m.arg(2)
        m.wb(d, m.rb(s_, n))
        m.regs["eax"] = d
    e.hook(0x7577C0, memcpy, pops=0)
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)


def setup(lip, param_cache={}):
    e, g = build(lip)
    stubs(e)
    e.call(0x51F4E0, ecx=0xD726A0, limit=200000)
    return e, g


def p3(e, a, v):
    for k in range(3):
        e.wf(a + 4 * k, v[k])


def case(e, g, r, name, lip):
    n, l, c = g.n, g.l, g.c
    secs = [struct.unpack_from("<13I", lip, 0x24 + n * 0x50 + l * 0x100 + 0x34 * i) for i in range(c)]
    li = r.randrange(l)
    sec = struct.unpack_from("<I", lip, 0x24 + n * 0x50 + 0x100 * li + 0xCC)[0]
    route = [sec]
    while True:
        nxt = secs[route[-1]][8:8 + (secs[route[-1]][3] >> 8 & 255)]
        if not nxt or nxt[0] in route:
            break
        route.append(nxt[0])
    lat, t = f32(r.uniform(0.1, 0.9)), f32(r.uniform(0.0, 1.0))
    # car at the bilinear point of the position, heading along the link
    e.st = []
    e.wb(CP, bytes([1, 0, 0, 0]))
    e.w32(CP + 4, g.link(li))
    e.wf(CP + 8, lat)
    e.wf(CP + 0xC, t)
    e.w32(CP + 0x10, ROUTE)
    e.w32(ROUTE, len(route))
    for j, s_ in enumerate(route):
        e.w32(ROUTE + 0x10 + 4 * j, g.section(s_))
    e.call(0x4F3430, ecx=CP, args=[OUT + 0x200], limit=20000)
    pos = [e.rf(OUT + 0x200 + 4 * k) for k in range(3)]
    node = struct.unpack_from("<4f", lip, 0x24 + 0x50 * 0)  # unused
    hx_, hz_ = f32(r.uniform(-1, 1)), f32(r.uniform(-1, 1))
    n_ = (hx_ * hx_ + hz_ * hz_) ** 0.5 or 1.0
    head = [f32(hx_ / n_), 0.0, f32(hz_ / n_)]
    speed = f32(r.choice([20.0, 60.0, 90.0, 140.0, r.uniform(0, 160)]))
    skill = f32(r.choice([0.0, 0.3, 0.55, 0.8, 1.0, r.random()]))
    limit = f32(r.choice([150.0, 10000.0, 120.0]))
    human = r.random() < 0.15
    flag169f = r.random() < 0.2
    desired = f32(r.choice([0.0, 0.0, 0.0, r.uniform(-4, 4)]))
    band = (f32(r.choice([0.1, 0.5, 0.75])), f32(r.choice([0.02, 0.1, 0.25])))
    speeds = r.choice([(50.0, 100.0, 150.0), (r.uniform(35, 80), r.uniform(80, 120), r.uniform(120, 175))])
    speeds = tuple(f32(x) for x in speeds)
    # zero the follower, then fill
    e.wb(FOL, bytes(0x2800))
    e.w32(FOL, 0xBC17B4)
    e.w32(FOL + 4, CTX)
    e.w32(FOL + 0x14, LREC)
    e.w32(CTX + 4, OWNER)
    e.w32(CTX + 0x1C, CAR)
    e.w32(CTX + 0x28, STATE)
    e.wf(CTX + 0x6C, desired)
    e.w32(OWNER + 0xC, MGR)
    e.w32(OWNER + 0x3C0, PCI)
    e.wf(MGR + 0x148, band[0])
    e.wf(MGR + 0x14C, band[1])
    for off, v in zip((0xFC, 0x150, 0x1A4), speeds):
        e.wf(PCI + off, v)
    p3(e, CAR + 8, pos)
    p3(e, CAR + 0x38, head)
    e.wf(CAR + 0x15F8, speed)
    e.wf(CAR + 0x160C, limit)
    e.wf(CAR + 0x1618, skill)
    tweak = f32(r.choice([0.0, 1.0e9, 60.0, 30.0]))
    mode = r.choice([0, 1, 2, 3, 5])
    travelled = f32(r.choice([0.0, 10.0, 50.0, 100.0]))
    e.wf(START, tweak)
    e.w32(START + 4, mode)
    e.wf(CAR + 0x1608, travelled)
    e.wb(CAR + 0x169E, bytes([int(human)]))
    e.wb(CAR + 0x169F, bytes([int(flag169f)]))
    # several updates: the car moves along the track between them (the navigator position advances by 0.5 to 6 m)
    ins = [("link", li), ("flat", lat), ("falong", t), ("nroute", len(route))] + [("rt%d" % k, s_) for k, s_ in enumerate(route)]
    ins += [("fskill", skill), ("flimit", limit), ("human", int(human)), ("f169f", int(flag169f)), ("fdesired", desired), ("fband0", band[0]), ("fband1", band[1]),
            ("fs20", speeds[0]), ("fs40", speeds[1]), ("fs60", speeds[2]), ("ftweak", tweak), ("mode", mode), ("ftrav", travelled)]
    outs = []
    for step in range(STEPS):
        if step > 0:
            d = f32(r.uniform(0.5, 6.0))
            e.st = []
            e.call(0xA46740, ecx=CP, args=[d], limit=2000000)
            e.call(0x4F3430, ecx=CP, args=[OUT + 0x200], limit=20000)
            pos = [e.rf(OUT + 0x200 + 4 * k) for k in range(3)]
            ins_extra = [("fd%d" % step, d)]
            ins += ins_extra
            speed = f32(r.choice([20.0, 60.0, 90.0, 140.0, r.uniform(0, 160)]))
            hx_, hz_ = f32(r.uniform(-1, 1)), f32(r.uniform(-1, 1))
            n_ = (hx_ * hx_ + hz_ * hz_) ** 0.5 or 1.0
            head = [f32(hx_ / n_), 0.0, f32(hz_ / n_)]
            pos = [f32(pos[0] + r.uniform(-0.5, 0.5)), pos[1], f32(pos[2] + r.uniform(-0.5, 0.5))]
        p3(e, CAR + 8, pos)
        p3(e, CAR + 0x38, head)
        e.wf(CAR + 0x15F8, speed)
        ins += [("fpx%d" % step, pos[0]), ("fpy%d" % step, pos[1]), ("fpz%d" % step, pos[2]), ("fhx%d" % step, head[0]), ("fhz%d" % step, head[2]), ("fspeedin%d" % step, speed)]
        ins += [("flat%d" % step, e.rf(CP + 8)), ("falong%d" % step, e.rf(CP + 0xC)), ("link%d" % step, (e.r32(CP + 4) - LINKS) // 12)]
        e.st = []
        e.call(0x522510, ecx=FOL, args=[CAR, OUT], limit=3000000)
        entries = []
        for i in range(25):
            b = FOL + 0x20 + 0x28 * i
            entries += [("s%de%dp%d" % (step, i, k), e.rf(b + 4 * k)) for k in range(3)]
            entries += [("s%de%dd%d" % (step, i, k), e.rf(b + 0x10 + 4 * k)) for k in range(3)]
            entries += [("s%de%ds" % (step, i), e.rf(b + 0x20)), ("s%de%dt" % (step, i), e.rf(b + 0x24))]
        outs += [("s%dfax" % step, e.rf(OUT + 4)), ("s%dfay" % step, e.rf(OUT + 8)), ("s%dfaz" % step, e.rf(OUT + 0xC)), ("s%dfspeed" % step, e.rf(OUT + 0x14)),
                 ("s%dfla" % step, e.rf(OUT + 0x9C))] + entries
    return line("follow", ins, outs).replace("follow in", "follow %s in" % name, 1)


def build_rows():
    import levelark as la  # noqa: E402
    r = random.Random(77)
    rows = []
    for lv, s in TRACKS:
        lip = la.level_arks(lv)["main"].get(f"event/racing/tracklogic/{s}/track.lip")
        e, g = setup(lip)
        for _ in range(int(os.environ.get("ROWS", "15"))):
            rows.append(case(e, g, r, f"{lv}_{s}", lip))
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build_rows()
    if sys.argv[1:] == ["write"]:
        open(OUT_TSV, "w").write(data)
        print("wrote", OUT_TSV, len(data.splitlines()), "rows")
    elif sys.argv[1:] == ["show"]:
        print(data[:3000])
    else:
        sys.exit(0 if open(OUT_TSV).read() == data else 1)
