"""Golden vectors for the crash-state machine (classifier 0x8c8e50 + corner test 0x8c85c0, RNG 0x576540, ramps, ...).

Rows use the format of golden.py (`in k=hex ... => k=hex ...`); owner-image words that differ from the base image
`specs/data/crash-state-owner-image.hex` appear as `own.<hexoffset>` keys.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from crashenv import CTXA, EVA, OWN, RNG, ROOT, ST, CrashEnv, owner_bytes  # noqa: E402
from emu import bits, f32  # noqa: E402
from vmem import BODY  # noqa: E402

BASE = owner_bytes()


def rnd_f(r, lo, hi, q=64):
    return f32(lo + (hi - lo) * r.randrange(q + 1) / q)


def own_set(e, inp, off, bits_):
    e.w32(OWN + off, bits_)
    inp.append(("own.%x" % off, bits_))


def own_f(e, inp, off, v):
    own_set(e, inp, off, bits(f32(v)))


def body_frame(e, r, inp, tilt=0.3):
    yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -tilt, tilt), rnd_f(r, -tilt, tilt)
    cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
    R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
    for k in range(3):
        for j in range(3):
            e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(R[k][j]))
    origin = [rnd_f(r, -50, 50), rnd_f(r, 0, 5), rnd_f(r, -50, 50), 1.0]
    e.setf(BODY, 0x110, origin)
    inp.append(("fframe", [e.rf(BODY + 0xE0 + 4 * k) for k in range(16)]))


def unit(r):
    v = [rnd_f(r, -1, 1) for _ in range(3)]
    n = math.sqrt(sum(x * x for x in v)) or 1.0
    return [f32(x / n) for x in v]


def ctx_common(e, r, inp, kind, human):
    e.setf(CTXA, 0x10, unit(r) + [0.0])
    e.setf(CTXA, 0x20, unit(r) + [0.0])
    inp.append(("fctxf", e.getf(CTXA, 0x10, 3) + e.getf(CTXA, 0x20, 3)))
    f60 = rnd_f(r, 20, 120)
    f68 = rnd_f(r, 0, 3)
    e.wf(CTXA + 0x60, f60)
    e.wf(CTXA + 0x68, f68)
    e.w32(CTXA + 0x70, kind)
    e.wb(CTXA + 0x78, bytes([human]))
    e.w32(CTXA + 0x58, BODY)
    e.w32(CTXA + 0x50, EVA)
    inp += [("fctx60", f60), ("fctx68", f68), ("ikind", kind), ("ihuman", human)]


def event(e, r, inp):
    a = [rnd_f(r, -3, 3) for _ in range(3)]
    b = [rnd_f(r, -3, 3) for _ in range(3)]
    d = unit(r)
    for off, v in ((0x30, a), (0x40, b), (0x70, d)):
        e.setf(EVA, off, v)
    side = rnd_f(r, -1, 1)
    e.wf(EVA + 0x10, side)
    inp += [("fev30", a), ("fev40", b), ("fev70", d), ("fev10", side)]


def rays_script(e, r, inp):
    script = []
    for k in range(3):
        hit = r.random() < 0.5
        n = unit(r)
        script.append((hit, n))
        inp += [("rhit%d" % k, int(hit)), ("rn%d" % k, n)]
    e.script = script


def common_out(e, o):
    o.append(("aabb", e.aabb or [0.0] * 8))
    o.append(("nrays", len(e.rays)))
    for k in range(3):
        fr, to = e.rays[k] if k < len(e.rays) else ([0.0] * 4, [0.0] * 4)
        o += [("rf%d" % k, fr), ("rt%d" % k, to)]
    o.append(("stray", [e.r32(ST + 0xC0 + 4 * k) for k in range(24)]))


def corner(seed=61, n=150):
    """`0x8c85c0(ctx)` on the state object: the three corner rays and their verdict."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = CrashEnv()
        inp, o = [], []
        for off in (0x574, 0x578, 0x57C, 0x580, 0x584, 0x588, 0x58C, 0x590):
            own_f(e, inp, off, rnd_f(r, 0.1, 3) if off < 0x584 else rnd_f(r, 10, 85) if off < 0x590 else rnd_f(r, 5, 85))
        ctx_common(e, r, inp, 2, r.randrange(2))
        body_frame(e, r, inp)
        event(e, r, inp)
        e.setf(ST, 0x90, [rnd_f(r, -1, 1), rnd_f(r, 0, 2), rnd_f(r, -2, 2), 0.0])
        inp.append(("fst90", e.getf(ST, 0x90, 4)))
        rays_script(e, r, inp)
        e.run_fn(0x8C85C0, ecx=ST, args=[CTXA])
        o.append(("ral", e.regs["eax"] & 0xFF))
        common_out(e, o)
        rows.append((inp, o))
    return rows


def rng(seed=63, n=60):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = CrashEnv()
        inp = []
        s = r.randrange(0, 1 << 30) if r.random() < 0.9 else 0x075BCD15
        m = r.choice([0x01DF5E0D, 0x01DF5E0D, r.randrange(1, 1 << 30)])
        e.w32(RNG, s)
        e.w32(RNG + 4, m)
        scale = r.choice([0.999, 1.0, rnd_f(r, 0.1, 3)])
        inp += [("istate", s), ("imult", m), ("fscale", f32(scale))]
        e.run_fn(0x576540, ecx=RNG, args=[f32(scale)])
        rows.append((inp, [("fret", f32(e.st[0])), ("ostate", e.r32(RNG))]))
    return rows


def ramps(seed=65, n=120):
    """`0x8d5290` (ramp) and `0x8d5410` (three ramps)."""
    r = random.Random(seed)
    rows = []
    for k in range(n):
        e = CrashEnv()
        inp, o = [], []
        base = ST + 0x200
        w = [rnd_f(r, 0, 2) for _ in range(12)]
        for j, x in enumerate(w):
            e.wf(base + 4 * j, x)
        t = rnd_f(r, 0, 6)
        inp += [("fw", w), ("ft", t)]
        if k % 2 == 0:
            e.run_fn(0x8D5290, ecx=base, args=[t])
            o.append(("fr", f32(e.st[0])))
        else:
            out = ST + 0x300
            e.run_fn(0x8D5410, ecx=base, args=[out, t])
            o.append(("fv", e.getf(ST, 0x300, 3)))
        rows.append((inp, o))
    return rows


def classify(seed=67, n=160):
    """`0x8c8e50(ctx)`: the weighted draw. Weights, trigger windows and flags of the owner are re-drawn per row."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = CrashEnv()
        inp, o = [], []
        kind = r.choice([0, 1, 2, 2, 2, 3, 4, 5])
        human = r.randrange(2)
        row = kind + (0 if human else 6)
        table = (0 if row < 6 else 0x2A0 + 0x70 * (row - 6)) + (0x70 * row if row < 6 else 0)
        zero_all = r.random() < 0.05
        for i in range(28):
            w = 0.0 if zero_all or r.random() < 0.55 else rnd_f(r, 0, 1)
            own_f(e, inp, table + 4 * i, w)
            rec = 0x59C + 0xB4 * i
            own_f(e, inp, rec + 0xA0, rnd_f(r, 0, 30) if r.random() < 0.7 else 0.0)
            own_f(e, inp, rec + 0xA4, rnd_f(r, 20, 200) if r.random() < 0.7 else 200.0)
            own_f(e, inp, rec + 0xA8, rnd_f(r, 0, 0.6) if r.random() < 0.7 else 0.0)
            own_f(e, inp, rec + 0xAC, rnd_f(r, 0.4, 1.0) if r.random() < 0.7 else 1.0)
            for k in range(3):
                e.wb(OWN + rec + 0xB0 + k, bytes([r.randrange(2)]))
                inp.append(("ownb.%x" % (rec + 0xB0 + k), e.rb(OWN + rec + 0xB0 + k, 1)[0]))
        for off in (0x570, 0x574, 0x578, 0x57C, 0x580, 0x584, 0x588, 0x58C, 0x590):
            own_f(e, inp, off, rnd_f(r, 0.1, 3) if off in (0x574, 0x578, 0x57C, 0x580) else rnd_f(r, 10, 85))
        ctx_common(e, r, inp, kind, human)
        body_frame(e, r, inp)
        event(e, r, inp)
        e.setf(ST, 0x90, [rnd_f(r, -1, 1), rnd_f(r, 0, 2), rnd_f(r, -2, 2), 0.0])
        vel = [rnd_f(r, -30, 30) for _ in range(3)]
        e.setf(ST, 0xA0, vel)
        c8 = r.randrange(2)
        e.wb(ST + 0x8C, bytes([c8]))
        f120 = rnd_f(r, -50, 150)
        e.wf(ST + 0x120, f120)
        s0 = r.randrange(0, 1 << 30)
        e.w32(RNG, s0)
        inp += [("fst90", e.getf(ST, 0x90, 4)), ("fst_a0", vel), ("ist8c", c8), ("fst120", f120), ("irng", s0)]
        rays_script(e, r, inp)
        e.run_fn(0x8C8E50, ecx=ST, args=[CTXA])
        o.append(("iret", e.regs["eax"]))
        o += [("ost8c", e.rb(ST + 0x8C, 1)[0]), ("ost120", e.rf(ST + 0x120)), ("orng", e.r32(RNG))]
        common_out(e, o)
        rows.append((inp, o))
    return rows
