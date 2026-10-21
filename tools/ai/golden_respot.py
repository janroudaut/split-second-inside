"""Golden vectors for the link search of the respot (docs/51 section 6.18), produced by the interpreter `tools/vehicle/emu.py` run on the executable bytes over
the object graph of real `.lip` files (`lane_emu.build`).

    golden_respot.py write   -> specs/data/ai-golden-respot.tsv
    golden_respot.py check   -> exit 1 when the file differs from what the interpreter produces now

`opn`    0x4496a0 (start node allows a respot), 0x44aa60 (nearest open section, three argument sets), 0x44b400 (walk to a link that allows a respot) and 0x44b5a0
         (the link the search starts from) on a random pattern of open and closed sections (the section extras are rewritten per row from `iseed`, `ipct`).
`slot`   0x449a10 (the spot on a link at an along fraction, in a free lateral slot among the cars).
`choose` 0x44ac20 (the candidate loop) with the ground ray 0x449580 and the clearance test 0x449e50 hooked: both answer from a hash of their inputs, which the Rust test
         repeats, so the rows pin the loop, the lateral slot, the lift along the normal and the successor choice.
Rows are `name track in k=v ... => k=v ...` as tools/ai/golden_lane.py.
"""
import math
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
sys.path.insert(0, HERE)
import emu as _emu  # noqa: E402
from emu import Halt, bits, f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):
    _emu.ROUND_TRANSCENDENTALS = False
from golden_lane import TRACKS, hx, line, lips  # noqa: E402
from lane_emu import LINKS, SEX, build  # noqa: E402

OUT = os.path.join(ROOT, "specs/data/ai-golden-respot.tsv")
CARS, CAR, OUTP, OUTD, PT, MOVED, VEC = 0x50000000, 0x50010000, 0x50020000, 0x50020100, 0x50020200, 0x50020300, 0x50020400
NONE = 0xFFFFFFFF


def ftol(m):
    v = m.fpop()
    m.regs["eax"] = 0x80000000 if (math.isnan(v) or math.isinf(v) or abs(v) >= 2 ** 31) else int(v) & 0xFFFFFFFF


def hooks(e):
    e.hook(0x7567E0, ftol, pops=0)
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)


def mix(a, b):
    x = (a * 0x9E3779B1 + b * 0x85EBCA6B + 0x27D4EB2F) & 0xFFFFFFFF
    x ^= x >> 15
    x = (x * 0x2C1B3C6D) & 0xFFFFFFFF
    x ^= x >> 12
    return x


def ground_of(px, py, pz):
    """(hit?, hit y, normal) of the hooked ray from the bits of the point: the Rust test repeats it."""
    h = mix(mix(bits(px), bits(py)), bits(pz))
    ok = h % 5 != 0
    y = f32(py - 0.5 + (h >> 8 & 0xFF) / 255.0)
    nx, nz = f32(((h >> 4 & 0xFF) - 128) / 1024.0), f32(((h >> 12 & 0xFF) - 128) / 1024.0)
    ny = f32(0.9 + (h >> 20 & 0xF) / 160.0)
    return ok, y, (nx, ny, nz)


def clear_of(link, px, py, pz):
    return mix(link, mix(bits(px), bits(pz))) % 3 == 0


def pattern(e, g, seed, pct):
    """Rewrites the first extra float and the byte `+0xd` of every section extra; returns nothing (the Rust side repeats `mix`)."""
    for s in range(g.c):
        v = mix(seed, s)
        if v % 100 >= pct:
            f0 = 1.0
        else:
            f0 = (0.0, 0.005, 0.0005, 0.0)[v >> 8 & 3]
        e.wf(SEX + 0x10 * s, f0)
        e.wb(SEX + 0x10 * s + 0xD, bytes([1 if (v >> 16) % 3 == 0 else 0]))


def idx(p):
    return NONE if p == 0 else (p - LINKS) // 12


def run(e, addr, args, limit=60_000):
    e.st = []
    e.call(addr, args=args, limit=limit)
    return e.regs["eax"]


def opn_rows(r, name, lip, n=140):
    e, g = build(lip)
    hooks(e)
    rows = []
    for _ in range(n):
        seed, pct = r.randrange(1 << 30), r.choice([0, 10, 30, 60, 90])
        pattern(e, g, seed, pct)
        li = r.randrange(g.l)
        try:
            outs = [("ook", run(e, 0x4496A0, [g.link(li)]) & 0xFF)]
            for k, (p, q) in enumerate(((0, 0), (1, 0), (1, 1))):
                outs.append(("ofo%d" % k, idx(run(e, 0x44AA60, [g.link(li), p, q]))))
            outs.append(("owalk", idx(run(e, 0x44B400, [g.link(li)]))))
            outs.append(("oopn", idx(run(e, 0x44B5A0, [g.link(li)]))))
        except (Halt, NotImplementedError):
            continue
        rows.append(line("opn " + name, [("iseed", seed), ("ipct", pct), ("ilink", li)], outs).replace("opn " + name + " in", "opn %s in" % name, 1))
    return rows


def cars_setup(e, pts):
    e.w32(CARS, 0)
    for i, p in enumerate(pts):
        e.w32(CARS + 4 + 4 * i, CAR + 0x2000 * i)
        for k in range(3):
            e.wf(CAR + 0x2000 * i + 0x175C + 4 * k, p[k])


def node_pos(lip, n, i):
    return struct.unpack_from("<3f", lip, 0x24 + 0x50 * i + 0x10)


def near_link(lip, g, li, r, spread):
    """A point near the start of link li: its start node position plus a random offset."""
    a = struct.unpack_from("<I", lip, 0x24 + 0x50 * g.n + 0x100 * li)[0]
    p = node_pos(lip, g.n, a)
    return [f32(p[0] + r.uniform(-spread, spread)), f32(p[1] + r.uniform(-1, 1)), f32(p[2] + r.uniform(-spread, spread))]


def slot_rows(r, name, lip, n=160):
    e, g = build(lip)
    hooks(e)
    rows = []
    for _ in range(n):
        li = r.randrange(g.l)
        ncars = r.choice([0, 1, 3, 6, 8])
        own = r.randrange(max(ncars, 1))
        crash = near_link(lip, g, li, r, 6.0)
        cars = [near_link(lip, g, li, r, r.choice([2.0, 6.0, 12.0])) for _ in range(ncars)]
        along = f32(r.choice([0.0, 0.0, r.uniform(0, 1)]))
        cars_setup(e, cars)
        for k in range(3):
            e.wf(OUTP + 4 * k, 12345.0 + k)
        try:
            ok = run(e, 0x449A10, [own, OUTP, g.link(li), along, ncars, crash[0], crash[1], crash[2], 0, CARS]) & 0xFF
        except (Halt, NotImplementedError):
            continue
        ins = [("ilink", li), ("fa", along), ("iown", own), ("icars", ncars)] + [("fc%d" % k, crash[k]) for k in range(3)]
        for i, p in enumerate(cars):
            ins += [("fq%d%d" % (i, k), p[k]) for k in range(3)]
        rows.append(line("slot " + name, ins, [("ook", ok)] + [("fo%d" % k, e.rf(OUTP + 4 * k)) for k in range(3)]).replace("slot " + name + " in", "slot %s in" % name, 1))
    return rows


def choose_rows(r, name, lip, n=100):
    e, g = build(lip)
    hooks(e)
    rows = []

    def ray(m):
        px, py, pz = m.rf(m.arg(1)), m.rf(m.arg(1) + 4), m.rf(m.arg(1) + 8)
        ok, y, n = ground_of(px, py, pz)
        if ok:
            m.wf(m.arg(2), y)
            for k in range(3):
                m.wf(m.arg(3) + 4 * k, n[k])
        m.regs["eax"] = int(ok)

    def clear(m):
        li = (m.arg(0) - LINKS) // 12
        m.regs["eax"] = int(clear_of(li, m.rf(m.arg(1)), m.rf(m.arg(1) + 4), m.rf(m.arg(1) + 8)))

    e.hook(0x449580, ray, pops=0)
    e.hook(0x449E50, clear, pops=0)
    e.hook(0x5311C0, lambda m: None, pops=0)
    for _ in range(n):
        seed, pct = r.randrange(1 << 30), r.choice([0, 0, 10, 40])
        pattern(e, g, seed, pct)
        li = r.randrange(g.l)
        ncars = r.choice([0, 2, 5, 8])
        own = r.randrange(max(ncars, 1))
        crash = near_link(lip, g, li, r, 6.0)
        cars = [near_link(lip, g, li, r, r.choice([2.0, 6.0, 12.0])) for _ in range(ncars)]
        cars_setup(e, cars)
        e.wf(MOVED, 0.0)
        for k in range(3):
            e.wf(OUTP + 4 * k, 0.0)
            e.wf(OUTD + 4 * k, 0.0)
        try:
            res = run(e, 0x44AC20, [own, OUTP, OUTD, g.link(li), ncars, crash[0], crash[1], crash[2], 0, 0x111, 0x222, g.link(li), MOVED, CARS], limit=2_500_000)
        except (Halt, NotImplementedError):
            continue
        ins = [("iseed", seed), ("ipct", pct), ("ilink", li), ("iown", own), ("icars", ncars)] + [("fc%d" % k, crash[k]) for k in range(3)]
        for i, p in enumerate(cars):
            ins += [("fq%d%d" % (i, k), p[k]) for k in range(3)]
        outs = [("olink", idx(res))] + [("fo%d" % k, e.rf(OUTP + 4 * k)) for k in range(3)] + [("fmoved", e.rf(MOVED))]
        rows.append(line("choose " + name, ins, outs).replace("choose " + name + " in", "choose %s in" % name, 1))
    return rows


def build_rows():
    r = random.Random(3501)
    rows = []
    for name, lip in lips().items():
        for kind in (opn_rows, slot_rows, choose_rows):
            rows += kind(r, name, lip)
            print(name, kind.__name__, len(rows), file=sys.stderr, flush=True)
    return "\n".join(rows) + "\n"


def quick():
    """The first rows of each kind of the first track, regenerated in a few seconds: a prefix of what `write` produced."""
    r = random.Random(3501)
    name, lip = next(iter(lips().items()))
    got = opn_rows(r, name, lip) + slot_rows(r, name, lip, 25) + choose_rows(r, name, lip, 6)
    want = open(OUT).read().splitlines()
    first = {k: [l for l in want if l.startswith(k + " ")][:len(v)] for k, v in (("opn", [1] * 140), ("slot", [1] * 25), ("choose", [1] * 6))}
    mine = {k: [l for l in got if l.startswith(k + " ")] for k in first}
    return all(mine[k][:20] == first[k][:20] and len(mine[k]) >= 5 for k in first), {k: len(v) for k, v in mine.items()}


if __name__ == "__main__":
    if sys.argv[1:] == ["quick"]:
        ok, n = quick()
        print("quick", "ok" if ok else "differs", n)
        sys.exit(0 if ok else 1)
    data = build_rows()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
