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
    origin = [rnd_f(r, -50, 50), rnd_f(r, 0, 5), rnd_f(r, -50, 50), 0.0]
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


def common_out(e, o, st=ST):
    o.append(("aabb", e.aabb or [0.0] * 8))
    o.append(("nrays", len(e.rays)))
    for k in range(3):
        fr, to = e.rays[k] if k < len(e.rays) else ([0.0] * 4, [0.0] * 4)
        o += [("rf%d" % k, fr), ("rt%d" % k, to)]
    o.append(("stray", [e.r32(st + 0xC0 + 4 * k) for k in range(24)]))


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


IMPLEMENTED = {0, 1, 2, 3, 4, 5, 6, 7, 14, 15, 25, 0x1A, 0x1B, 0x1D}
OTHER = 0x2C000000


def owner_hex():
    return "\n".join(BASE[i:i + 32].hex() for i in range(0, len(BASE), 32)) + "\n"


def unit_quat(r):
    q = [rnd_f(r, -1, 1) for _ in range(4)]
    n = math.sqrt(sum(x * x for x in q)) or 1.0
    return [f32(x / n) for x in q]


def machine(seed=71, n=260, pool=None):
    """`0x8cd730(ctx)`: dispatcher, common work and the handlers in `IMPLEMENTED`; owner = the base image plus few deltas."""
    r = random.Random(seed)
    rows = []
    tries = 0
    pool = IMPLEMENTED if pool is None else pool
    while len(rows) < n:
        tries += 1
        e = CrashEnv()
        inp, o = [], []
        prev = 0x1D if r.random() < 0.5 else r.choice(sorted(pool - {0x1D}))
        kind = r.choice([0, 1, 2, 2, 3, 4, 5, 7, 7])
        human = r.randrange(2)
        e.w32(ST + 0xC, prev)
        t = r.choice([0.0, rnd_f(r, 0, 3), rnd_f(r, 0, 12)])
        t2 = rnd_f(r, 0, 3)
        e.wf(ST + 0x2C, t)
        e.wf(ST + 0x30, t2)
        e.wb(ST + 0x80, bytes([r.randrange(2)]))
        e.wb(ST + 0x124, bytes([int(r.random() < 0.4)]))
        e.setf(ST, 0x90, [rnd_f(r, -1, 1), rnd_f(r, 0, 2), rnd_f(r, -2, 2), 0.0])
        e.setf(ST, 0xA0, [rnd_f(r, -30, 30) for _ in range(3)])
        for off in (0x81, 0x84, 0x85, 0x86):
            e.wb(ST + off, bytes([int(r.random() < 0.6)]))
        e.wb(ST + 0x83, e.rb(ST + 0x81, 1))
        for off in (0x5C, 0x64):
            e.wf(ST + off, r.choice([-1.0, 1.0]))
        for off in (0x68, 0x70):
            e.wf(ST + off, rnd_f(r, -1.5, 1.5))
        stw = [e.r32(ST + 4 * k) for k in range(0x130 // 4)]
        inp += [("istate_in", stw)]
        # a few deltas on the base image
        for off, lo, hi in ((0x560, 0.2, 2.0), (0x564, 0.0, 0.9), (0x540, -1, 1), (0x544, -1, 1), (0x548, -1, 1)):
            own_f(e, inp, off, rnd_f(r, lo, hi))
        rec = 0x59C + 0xB4 * min(prev, 26) if prev < 27 else 0x59C
        for st_ in range(0, 27):
            rec = 0x59C + 0xB4 * st_
            if r.random() < 0.5:
                own_f(e, inp, rec + 0x98, rnd_f(r, 5, 80))
                own_f(e, inp, rec + 0x9C, rnd_f(r, 0, 80))
        for off in (0x570, 0x574, 0x578, 0x57C, 0x580, 0x584, 0x588, 0x58C, 0x590):
            own_f(e, inp, off, rnd_f(r, 0.1, 3) if off in (0x574, 0x578, 0x57C, 0x580) else rnd_f(r, 10, 85))
        if prev == 0x1D and kind != 7 and r.random() < 0.7:
            target = r.choice(sorted(pool - {0x1D, 0x1B}))
            row = kind + (0 if human else 6)
            table = 0x70 * row if row < 6 else 0x2A0 + 0x70 * (row - 6)
            for i in range(28):
                own_f(e, inp, table + 4 * i, 1.0 if i == target else 0.0)
            rec = 0x59C + 0xB4 * target
            for off, v in ((0xA0, -1000.0), (0xA4, 1000.0), (0xA8, 0.0), (0xAC, 1.0)):
                own_f(e, inp, rec + off, v)
            for k in range(3):
                e.wb(OWN + rec + 0xB0 + k, bytes([1]))
                inp.append(("ownb.%x" % (rec + 0xB0 + k), 1))
        ctx_common(e, r, inp, kind, human)
        if r.random() < 0.7:
            yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.3, 0.3), rnd_f(r, -0.3, 0.3)
            cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
            R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
            for k in range(3):
                e.setf(CTXA, 0x10 * k, [f32(x) for x in R[k]] + [0.0])
        inp.append(("fctxf9", e.getf(CTXA, 0, 3) + e.getf(CTXA, 0x10, 3) + e.getf(CTXA, 0x20, 3)))
        for st_ in (14, 15):
            dl = r.choice([0.0, 0.0, rnd_f(r, 0.05, 1.0)])
            ext_ = 0x183C + 0x68 * st_
            own_f(e, inp, ext_ + 0x5C, dl)
            own_f(e, inp, ext_ + 0x60, dl)
            e.wb(OWN + ext_ + 0x64, bytes([r.randrange(2)]))
            inp.append(("ownb.%x" % (ext_ + 0x64), e.rb(OWN + ext_ + 0x64, 1)[0]))
        e.wf(CTXA + 0x54, r.choice([f32(1 / 60), f32(1 / 30)]))
        inp.append(("fdt", e.rf(CTXA + 0x54)))
        e.w32(CTXA + 0x64, r.choice([0, 0, 1, 4]))
        e.w32(CTXA + 0x6C, r.choice([0, 0, 3]))
        e.wb(CTXA + 0x79, bytes([r.randrange(2)]))
        e.setf(CTXA, 0x30, [rnd_f(r, -5, 5) for _ in range(3)])
        e.setf(CTXA, 0x40, [rnd_f(r, -1, 1) for _ in range(3)])
        inp += [("iwheels", e.r32(CTXA + 0x64)), ("icounter", e.r32(CTXA + 0x6C)), ("iflag79", e.rb(CTXA + 0x79, 1)[0]), ("fv30", e.getf(CTXA, 0x30, 3)), ("fv40", e.getf(CTXA, 0x40, 3))]
        body_frame(e, r, inp)
        q = unit_quat(r)
        e.setf(BODY, 0x150, q)
        vel = [rnd_f(r, -40, 40) for _ in range(3)] + [0.0]
        ang = [rnd_f(r, -8, 8) for _ in range(3)] + [0.0]
        e.setf(BODY, 0x1A0, vel)
        e.setf(BODY, 0x1B0, ang)
        invm = rnd_f(r, 0.0004, 0.003)
        invi = [rnd_f(r, 0.0002, 0.002) for _ in range(3)]
        e.wf(BODY + 0x19C, invm)
        e.setf(BODY, 0x190, invi)
        inp += [("fquat", q), ("fvel", vel), ("fang", ang), ("finvm", invm), ("finvi", invi)]
        event(e, r, inp)
        has_other = r.random() < 0.85
        e.w32(CTXA + 0x5C, OTHER if has_other else 0)
        if has_other:
            yaw = rnd_f(r, -3, 3)
            cy, sy = math.cos(yaw), math.sin(yaw)
            rows_ = [[cy, 0.0, -sy, 0.0], [0.0, 1.0, 0.0, 0.0], [sy, 0.0, cy, 0.0]]
            for k in range(3):
                for j in range(4):
                    e.wf(OTHER + 0xE0 + 0x10 * k + j * 4, f32(rows_[k][j]))
            e.setf(OTHER, 0x110, [rnd_f(r, -60, 60), rnd_f(r, 0, 6), rnd_f(r, -60, 60), 0.0])
            inp.append(("ofr", [e.rf(OTHER + 0xE0 + 4 * k) for k in range(16)]))
        inp.append(("iother", int(has_other)))
        b0 = [rnd_f(r, -2, 0) for _ in range(3)]
        b1 = [rnd_f(r, 0, 2) for _ in range(3)]
        inp += [("fb0", b0), ("fb1", b1)]

        def bounds(e_, b0=b0, b1=b1):
            out = e_.r32(e_.regs["esp"] + 4)
            for k in range(3):
                e_.wf(out + 4 * k, b0[k])
                e_.wf(out + 0x10 + 4 * k, b1[k])
        e.hook(0x8228A0, bounds, pops=8)
        s0 = r.randrange(0, 1 << 30)
        e.w32(RNG, s0)
        inp.append(("irng", s0))
        rays_script(e, r, inp)
        e.run_fn(0x8CD730, ecx=ST, args=[CTXA])
        after = e.r32(ST + 0xC)
        if after not in pool:
            continue
        o.append(("ost", [e.r32(ST + 4 * k) for k in range(0x130 // 4)]))
        o += [("ovel", e.getf(BODY, 0x1A0, 4)), ("oang", e.getf(BODY, 0x1B0, 4)), ("orng", e.r32(RNG))]
        common_out(e, o)
        rows.append((inp, o))
    return rows


def spin(seed=73, n=220):
    """`0x8cabf0(ctx, block)`: keep the body spinning about a frame axis."""
    r = random.Random(seed)
    rows = []
    BLK = ST + 0x200
    for _ in range(n):
        e = CrashEnv()
        inp, o = [], []
        ctx_common(e, r, inp, 7, 1)
        yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.3, 0.3), rnd_f(r, -0.3, 0.3)
        cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
        R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
        if r.random() < 0.6:
            for k in range(3):
                e.setf(CTXA, 0x10 * k, [f32(x) for x in R[k]] + [0.0])
        else:
            for k in range(3):
                e.setf(CTXA, 0x10 * k, [rnd_f(r, -1, 1) for _ in range(3)] + [0.0])
        inp.append(("fctxf9", e.getf(CTXA, 0, 3) + e.getf(CTXA, 0x10, 3) + e.getf(CTXA, 0x20, 3)))
        body_frame(e, r, inp)
        q = unit_quat(r)
        ang = [rnd_f(r, -8, 8) for _ in range(3)] + [0.0]
        invi = [rnd_f(r, 0.0002, 0.002) for _ in range(3)]
        e.setf(BODY, 0x150, q)
        e.setf(BODY, 0x1B0, ang)
        e.setf(BODY, 0x190, invi)
        inp += [("fquat", q), ("fang", ang), ("finvi", invi)]
        axis = r.randrange(3)
        sign = r.choice([-1.0, 1.0])
        revs = rnd_f(r, 0, 1.5)
        thr = rnd_f(r, 0, 1.0)
        hold = rnd_f(r, 0, 2)
        decay = r.choice([0.0, rnd_f(r, 0.1, 2)])
        elapsed = r.choice([rnd_f(r, 0, hold), rnd_f(r, hold, hold + 2), rnd_f(r, 0, 3)])
        ground = r.randrange(2)
        e.w32(BLK, axis)
        for k, v in enumerate((sign, revs, thr, elapsed, hold, decay)):
            e.wf(BLK + 4 + 4 * k, v)
        e.wb(BLK + 0x1C, bytes([ground]))
        flags = [int(r.random() < 0.85) for _ in range(3)]
        e.wb(ST + 0x84, bytes(flags))
        inp += [("iaxis", axis), ("fblk", [sign, revs, thr, elapsed, hold, decay]), ("iground", ground), ("iflags", flags)]
        e.run_fn(0x8CABF0, ecx=ST, args=[CTXA, BLK])
        o += [("oang", e.getf(BODY, 0x1B0, 4)), ("oflags", list(e.rb(ST + 0x84, 3)))]
        rows.append((inp, o))
    return rows


def step(seed=79, n=200):
    """`0x8c0e30(dt)` on a whole vehicle: crash-kind selection, context, the mode machine, centre of mass and damping."""
    from vmem import VEH
    S = VEH + 0x670
    r = random.Random(seed)
    rows = []
    while len(rows) < n:
        e = CrashEnv(st=S)
        e.log = []
        inp, o = [], []
        com_calls = []
        e.hook(0x630F40, lambda e_: com_calls.append([e_.rf(e_.r32(e_.regs["esp"]) + 4 * k) for k in range(4)]), pops=4)
        mode3 = r.randrange(2)
        e.hook(0x791BE0, lambda e_, m3=mode3: setattr(e_, "regs", {**e_.regs, "eax": 3 if m3 else 0}), pops=0)
        b0 = [rnd_f(r, -2, 0) for _ in range(3)]
        b1 = [rnd_f(r, 0, 2) for _ in range(3)]

        def bounds(e_, b0=b0, b1=b1):
            out = e_.r32(e_.regs["esp"] + 4)
            for k in range(3):
                e_.wf(out + 4 * k, b0[k])
                e_.wf(out + 0x10 + 4 * k, b1[k])
        e.hook(0x8228A0, bounds, pops=8)
        inp += [("fb0", b0), ("fb1", b1)]
        state = 0x1D if r.random() < 0.6 else r.choice(sorted(IMPLEMENTED - {0x1D}))
        e.w32(VEH + 0x67C, state)
        gs = r.choice([0, 1, 2, 3, 4, 5, 5])
        e.w32(VEH + 0x186C, gs)
        gobj = r.random() < 0.5
        e.w32(VEH + 0x188C, 0x2D000000 if gobj else 0)
        slot = r.randrange(4)
        e.w32(VEH + 0x1754, slot)
        tbl = 0x2D000000 + slot * 0x1A00
        # the table byte read by the gate: [slot * 0x1a00 + gobj + 0x12430]; the per-slot flag byte: [gobj + slot + 8]
        tb = int(r.random() < 0.3)
        gf = int(r.random() < 0.2)
        if gobj:
            e.wb(0x2D000000 + slot * 0x1A00 + 0x12430, bytes([tb]))
            e.wb(0x2D000000 + slot + 8, bytes([gf]))
        inp += [("istate", state), ("igs", gs), ("igobj", int(gobj)), ("islot", slot), ("itb", tb), ("igf", gf), ("imode3", mode3)]
        flags = {}
        for off in (0x1759, 0x185C, 0x1864, 0x1865, 0x1866, 0x1867, 0x1878, 0x660, 0x8):
            v = int(r.random() < 0.35)
            e.wb(VEH + off, bytes([v]))
            flags[off] = v
        inp.append(("bytes", [flags[k] for k in (0x1759, 0x185C, 0x1864, 0x1865, 0x1866, 0x1867, 0x1878, 0x660, 0x8)]))
        other = r.random() < 0.4
        if other:
            e.w32(VEH + 0x1860, 0x2E000000)
            e.w32(0x2E000000 + 0x584, 0x2F000000)
        e.w32(VEH + 0x1860, 0x2E000000 if other else 0)
        inp.append(("iother", int(other)))
        ev = r.random() < 0.5
        e.w32(VEH + 0x1874, EVA if ev else 0)
        if ev:
            event(e, r, inp)
        inp.append(("iev", int(ev)))
        e.setf(VEH, 0x187C, [rnd_f(r, -20, 20) for _ in range(3)])
        inp.append(("fv187c", e.getf(VEH, 0x187C, 3)))
        e.w32(VEH + 0x1854, r.choice([0, 0, 1, 4]))
        e.w32(VEH + 0x1C, r.choice([0, 0, 2]))
        e.wf(VEH + 0x1894, rnd_f(r, 0, 3))
        e.wf(VEH + 0x17FC, rnd_f(r, 0, 80))
        e.wf(VEH + 0x8C, r.choice([rnd_f(r, 0, 4), 9.0]))
        e.setf(VEH, 0x175C, [rnd_f(r, -50, 50) for _ in range(3)])
        for k in range(3):
            e.setf(VEH, 0x177C + 0x10 * k, [rnd_f(r, -1, 1) for _ in range(3)])
        if r.random() < 0.5:
            e.wf(VEH + 0x1790, rnd_f(r, 0.3, 1.0))
        yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.3, 0.3), rnd_f(r, -0.3, 0.3)
        cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
        R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
        for k in range(3):
            e.setf(VEH, 0x1824 + 0x10 * k, [f32(x) for x in R[k]] + [0.0])
        inp += [("fcnt", [e.r32(VEH + 0x1854), e.r32(VEH + 0x1C)]), ("fgr", [e.rf(VEH + 0x1894), e.rf(VEH + 0x17FC), e.rf(VEH + 0x8C), e.rf(VEH + 0x1790)]),
                ("fpos", e.getf(VEH, 0x175C, 3)), ("fcols", e.getf(VEH, 0x177C, 3) + e.getf(VEH, 0x178C, 3) + e.getf(VEH, 0x179C, 3)), ("fframe9", e.getf(VEH, 0x1824, 3) + e.getf(VEH, 0x1834, 3) + e.getf(VEH, 0x1844, 3))]
        # high-speed settings pointer: [veh+0x830] -> float
        hs = rnd_f(r, 40, 150)
        e.w32(VEH + 0x830, 0x2C100000)
        e.wf(0x2C100000, hs)
        inp.append(("fhs", hs))
        # chassis settings through [veh] = CFG
        from vmem import CFG
        e.w32(VEH, CFG)
        ch = [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -1, 1)]
        e.setf(CFG, 0x1130, ch + [0.0])
        ld, ad = rnd_f(r, 0, 1), rnd_f(r, 0, 1)
        e.wf(CFG + 0x1150, ld)
        e.wf(CFG + 0x1154, ad)
        inp += [("fch", ch + [ld, ad])]
        # the area-of-effect holder words
        for off in (0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C):
            e.wf(VEH + 0x620 + off, rnd_f(r, -2, 2))
        inp.append(("faoe", [e.rf(VEH + 0x620 + off) for off in (0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C)]))
        # state object + body
        e.wf(S + 0x2C, r.choice([0.0, rnd_f(r, 0, 3)]))
        e.wf(S + 0x30, rnd_f(r, 0, 3))
        e.setf(S, 0xA0, [rnd_f(r, -30, 30) for _ in range(3)])
        e.setf(S, 0x90, [rnd_f(r, -1, 1), rnd_f(r, 0, 2), rnd_f(r, -2, 2), 0.0])
        e.wb(S + 0x124, bytes([int(r.random() < 0.3)]))
        stw = [e.r32(S + 4 * k) for k in range(0x130 // 4)]
        inp.append(("istate_in", stw))
        body_frame(e, r, inp)
        q = unit_quat(r)
        vel = [rnd_f(r, -40, 40) for _ in range(3)] + [0.0]
        ang = [rnd_f(r, -8, 8) for _ in range(3)] + [0.0]
        invm = rnd_f(r, 0.0004, 0.003)
        invi = [rnd_f(r, 0.0002, 0.002) for _ in range(3)]
        e.setf(BODY, 0x150, q)
        e.setf(BODY, 0x1A0, vel)
        e.setf(BODY, 0x1B0, ang)
        e.wf(BODY + 0x19C, invm)
        e.setf(BODY, 0x190, invi)
        inp += [("fquat", q), ("fvel", vel), ("fang", ang), ("finvm", invm), ("finvi", invi)]
        rays_script(e, r, inp)
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        s0 = r.randrange(0, 1 << 30)
        e.w32(RNG, s0)
        inp.append(("irng", s0))
        for off in (0x570, 0x574, 0x578, 0x57C, 0x580, 0x584, 0x588, 0x58C, 0x590):
            own_f(e, inp, off, rnd_f(r, 0.1, 3) if off in (0x574, 0x578, 0x57C, 0x580) else rnd_f(r, 10, 85))
        if state == 0x1D and r.random() < 0.7:
            kind_row_choice = r.choice([0, 1, 2, 3, 4, 5])
            human = int(flags[0x8])
            row = kind_row_choice + (0 if human else 6)
            target = r.choice(sorted(IMPLEMENTED - {0x1D, 0x1B}))
            for kind_row in range(12):
                table = 0x70 * kind_row if kind_row < 6 else 0x2A0 + 0x70 * (kind_row - 6)
                for i in range(28):
                    own_f(e, inp, table + 4 * i, 1.0 if i == target else 0.0)
            rec = 0x59C + 0xB4 * target
            for off, v in ((0xA0, -1000.0), (0xA4, 1000.0), (0xA8, 0.0), (0xAC, 1.0)):
                own_f(e, inp, rec + off, v)
            for k in range(3):
                e.wb(OWN + rec + 0xB0 + k, bytes([1]))
                inp.append(("ownb.%x" % (rec + 0xB0 + k), 1))
        e.run_fn(0x8C0E30, ecx=VEH, args=[dt])
        if e.r32(VEH + 0x67C) not in IMPLEMENTED:
            continue
        o.append(("ost", [e.r32(S + 4 * k) for k in range(0x130 // 4)]))
        o += [("ovel", e.getf(BODY, 0x1A0, 4)), ("oang", e.getf(BODY, 0x1B0, 4)), ("orng", e.r32(RNG)),
              ("ofl", [e.rb(VEH + off, 1)[0] for off in (0x1864, 0x1867, 0x186A, 0x1878)]), ("ogs", e.r32(VEH + 0x186C)), ("ostate", e.r32(VEH + 0x67C)), ("ogrip", e.rf(VEH + 0x6A4)),
              ("odamp", [e.rf(BODY + 0x184), e.rf(BODY + 0x188)]), ("ocom", com_calls[-1] if com_calls else [0.0] * 4), ("ncom", len(com_calls)),
              ("oaoe", [e.r32(VEH + 0x620 + off) for off in range(0x20, 0x44, 4)])]
        common_out(e, o, S)
        rows.append((inp, o))
    return rows
