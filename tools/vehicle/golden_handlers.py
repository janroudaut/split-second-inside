"""Golden vectors for the multi-phase crash handlers `0x8cb190` (states 8-13), `0x8cbf60` (16-21), `0x8cca40` (22-24).

Each row calls the handler directly on a state object with a chosen phase (`st+0x10`), a record whose thresholds are drawn so that
every branch is reached both ways, and a random body. Keys follow golden_crash.py so the Rust side reuses its row decoders.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from crashenv import CTXA, EVA, OWN, ST, CrashEnv  # noqa: E402
from emu import bits, f32  # noqa: E402
from golden_crash import body_frame, ctx_common, event, own_f, own_set, rays_script, rnd_f, unit_quat  # noqa: E402
from vmem import BODY  # noqa: E402

BASE_REC = 0x1794
REC_STRIDE = 0x74


def frame_rows(r, e, inp, valid=0.7):
    if r.random() < valid:
        yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.3, 0.3), rnd_f(r, -0.3, 0.3)
        cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
        R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
        for k in range(3):
            e.setf(CTXA, 0x10 * k, [f32(x) for x in R[k]] + [0.0])
    inp.append(("fctxf9", e.getf(CTXA, 0, 3) + e.getf(CTXA, 0x10, 3) + e.getf(CTXA, 0x20, 3)))


def body_common(r, e, inp, speed=None, along_row=None):
    """Body state; `speed` m/s and, when `along_row` names a row of the body frame, a velocity at a random angle to it."""
    body_frame(e, r, inp)
    along = e.getf(BODY, 0xE0 + 0x10 * along_row, 3) if along_row is not None else None
    q = unit_quat(r)
    e.setf(BODY, 0x150, q)
    if speed is None:
        speed = rnd_f(r, 0, 40)
    if along is not None and r.random() < 0.6:
        th = r.uniform(0, math.pi / 2) * r.choice([-1, 1])
        a = along
        helper = [0.0, 1.0, 0.0] if abs(a[1]) < 0.9 else [1.0, 0.0, 0.0]
        p = [a[1] * helper[2] - a[2] * helper[1], a[2] * helper[0] - a[0] * helper[2], a[0] * helper[1] - a[1] * helper[0]]
        n = math.sqrt(sum(x * x for x in p)) or 1.0
        p = [x / n for x in p]
        vel = [f32(speed * (math.cos(th) * a[i] + math.sin(th) * p[i])) for i in range(3)] + [0.0]
    else:
        d = [rnd_f(r, -1, 1) for _ in range(3)]
        n = math.sqrt(sum(x * x for x in d)) or 1.0
        vel = [f32(speed * x / n) for x in d] + [0.0]
    ang = [rnd_f(r, -8, 8) for _ in range(3)] + [0.0]
    invm = rnd_f(r, 0.0004, 0.003)
    invi = [rnd_f(r, 0.0002, 0.002) for _ in range(3)]
    e.setf(BODY, 0x1A0, vel)
    e.setf(BODY, 0x1B0, ang)
    e.wf(BODY + 0x19C, invm)
    e.setf(BODY, 0x190, invi)
    inp += [("fquat", q), ("fvel", vel), ("fang", ang), ("finvm", invm), ("finvi", invi)]


def ctx_env(r, e, inp, kind):
    human = r.randrange(2)
    ctx_common(e, r, inp, kind, human)
    frame_rows(r, e, inp)
    e.wf(CTXA + 0x54, r.choice([f32(1 / 60), f32(1 / 30)]))
    inp.append(("fdt", e.rf(CTXA + 0x54)))
    e.w32(CTXA + 0x64, r.choice([0, 0, 1, 4]))
    e.w32(CTXA + 0x6C, r.choice([0, 0, 3]))
    e.wb(CTXA + 0x79, bytes([r.randrange(2)]))
    e.setf(CTXA, 0x30, [rnd_f(r, -5, 5) for _ in range(3)])
    e.setf(CTXA, 0x40, [rnd_f(r, -1, 1) for _ in range(3)])
    inp += [("iwheels", e.r32(CTXA + 0x64)), ("icounter", e.r32(CTXA + 0x6C)), ("iflag79", e.rb(CTXA + 0x79, 1)[0]), ("fv30", e.getf(CTXA, 0x30, 3)), ("fv40", e.getf(CTXA, 0x40, 3))]
    event(e, r, inp)
    rays_script(e, r, inp)


def state_words(r, e, inp, state, phase, extra=None):
    e.w32(ST + 0xC, state)
    e.w32(ST + 0x10, phase)
    e.w32(ST + 0x24, r.choice([0, 0, 1, 2, 3]))
    e.wb(ST + 0x28, bytes([r.randrange(2)]))
    e.wf(ST + 0x2C, r.choice([0.0, rnd_f(r, 0, 3)]))
    e.wf(ST + 0x30, rnd_f(r, 0, 3))
    for off in (0x5C, 0x60, 0x64):
        e.wf(ST + off, r.choice([-1.0, 1.0]))
    for off in (0x68, 0x6C, 0x70):
        e.wf(ST + off, r.choice([0.0, rnd_f(r, -2.5, 2.5)]))
    e.wf(ST + 0x7C, r.choice([0.0, rnd_f(r, 0, 3)]))
    for off in (0x81, 0x83, 0x84, 0x85, 0x86):
        e.wb(ST + off, bytes([int(r.random() < 0.6)]))
    for off in (0x74, 0x78):
        e.wf(ST + off, r.choice([0.0, rnd_f(r, 0, 2)]))
    if extra:
        extra(e)
    inp.append(("istate_in", [e.r32(ST + 4 * k) for k in range(0x130 // 4)]))


def run_rows(addr, seed, n, make):
    r = random.Random(seed)
    rows = []
    hist = {}
    while len(rows) < n:
        e = CrashEnv()
        inp, o = [], []
        key = make(r, e, inp)
        entering = r.randrange(2)
        e.run_fn(addr, ecx=ST, args=[CTXA, entering])
        inp.append(("ientering", entering))
        o.append(("ost", [e.r32(ST + 4 * k) for k in range(0x130 // 4)]))
        o += [("ovel", e.getf(BODY, 0x1A0, 4)), ("oang", e.getf(BODY, 0x1B0, 4))]
        rows.append((inp, o))
        after = e.r32(ST + 0x10)
        hist[(key, after)] = hist.get((key, after), 0) + 1
    if os.environ.get("HIST"):
        for k in sorted(hist):
            print(k, hist[k], file=sys.stderr)
    return rows


def record_deltas(r, e, inp, rec, fields):
    for off, kind, lo, hi in fields:
        if kind == "f":
            own_f(e, inp, rec + off, rnd_f(r, lo, hi))
        elif kind == "i":
            own_set(e, inp, rec + off, r.randint(int(lo), int(hi)))
        else:
            e.wb(OWN + rec + off, bytes([r.randrange(2)]))
            inp.append(("ownb.%x" % (rec + off), e.rb(OWN + rec + off, 1)[0]))


YAWROLL_FIELDS = [(0x00, "f", 0, 5), (0x04, "f", 0, 5), (0x08, "f", 0, 5),
                  (0x10, "f", 0, 5), (0x14, "f", 0, 5), (0x18, "f", 0, 10), (0x1C, "f", 0, 10),
                  (0x20, "f", 0, 5), (0x24, "f", 0, 5), (0x28, "f", 0, 10), (0x2C, "f", 0, 10),
                  (0x30, "f", 0, 5), (0x34, "f", 0, 5), (0x38, "f", 0, 10), (0x3C, "f", 0, 10),
                  (0x40, "f", 1, 45), (0x44, "f", 0.01, 30), (0x48, "f", 0.1, 10), (0x4C, "f", 0, 1), (0x50, "f", 0, 10), (0x54, "i", 1, 4),
                  (0x58, "f", 45, 89), (0x5C, "f", 0, 1), (0x60, "f", 0, 10), (0x64, "f", 0, 3), (0x68, "f", 0, 3), (0x6C, "f", 0, 3),
                  (0x70, "b", 0, 1), (0x71, "b", 0, 1)]


def yawroll(seed=101, n=360):
    """`0x8cb190(ctx, entering)`: yaw then roll, states 8 to 13, four phases."""
    def make(r, e, inp):
        s = r.randrange(8, 14)
        rec = BASE_REC + REC_STRIDE * s
        phase = r.choice([0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 3, 4])
        record_deltas(r, e, inp, rec, YAWROLL_FIELDS)
        kind = r.choice([2, 1, 0, 0, 3, 5])
        ctx_env(r, e, inp, kind)
        thr = [e.rf(OWN + rec + 0x40) * f32(0.44694445), e.rf(OWN + rec + 0x44) * f32(0.44694445)][1 if phase else 0]
        sp = r.choice([rnd_f(r, 0, 1) * thr, thr * rnd_f(r, 1.0, 4), rnd_f(r, 0, 40)])
        body_common(r, e, inp, speed=sp, along_row=2 if phase == 1 else None)
        state_words(r, e, inp, s, phase)
        return (s, phase, kind)
    return run_rows(0x8CB190, seed, n, make)


ROLL_BASE = 0x173C
ROLL_STRIDE = 0x78


def roll(seed=103, n=420):
    """`0x8cbf60(ctx, entering)`: rolls with a flip, states 16 to 21."""
    def make(r, e, inp):
        s = r.randrange(16, 22)
        rec = ROLL_BASE + ROLL_STRIDE * s
        fields = [(o, "f", 0, 5) for o in range(0, 0x30, 4)] + [
            (0x30, "f", 0, 10), (0x34, "f", 0, 3), (0x38, "f", 0, 3), (0x3C, "f", 0, 1), (0x40, "f", 0, 5), (0x44, "f", 0, 90), (0x48, "f", 0, 100),
            (0x4C, "f", 0, 3), (0x50, "f", 0, 3), (0x54, "f", 0, 3), (0x58, "f", 0, 5), (0x68, "f", 0, 1), (0x64, "f", 0, 5), (0x74, "b", 0, 1)]
        record_deltas(r, e, inp, rec, fields)
        fd = r.choice([0.0, 0.0, rnd_f(r, 0.01, 1.2)])
        rd = r.choice([0.0, 0.0, rnd_f(r, 0.01, 1.2)])
        d0 = rnd_f(r, 0.0, 1.0)
        d1 = f32(d0 + r.choice([0.0, rnd_f(r, 0.0, 2.5)]))
        for off, v in ((0x6C, fd), (0x70, rd), (0x5C, d0), (0x60, d1)):
            own_f(e, inp, rec + off, v)
        kind = r.choice([2, 2, 1, 0, 3, 5])
        ctx_env(r, e, inp, kind)
        body_common(r, e, inp)
        state_words(r, e, inp, s, 0)
        phase = (e.rb(ST + 0x81, 1)[0], e.rb(ST + 0x83, 1)[0], e.rb(ST + 0x78, 1)[0])
        t = r.choice([0.0, rnd_f(r, 0, 1.2), rnd_f(r, 0.3, 3.0), d0 + rnd_f(r, 0.0, 1.0)])
        e.wf(ST + 0x2C, f32(t))
        inp[-1] = ("istate_in", [e.r32(ST + 4 * k) for k in range(0x130 // 4)])
        return (s, phase)
    return run_rows(0x8CBF60, seed, n, make)


CORNER_BASE = 0x131C
CORNER_STRIDE = 0xA8


def cornerroll(seed=107, n=520):
    """`0x8cca40(ctx, entering)`: corner rolls, states 22 to 24."""
    def make(r, e, inp):
        s = r.randrange(22, 25)
        rec = CORNER_BASE + CORNER_STRIDE * s
        fields = [(o, "f", 0, 5) for o in range(0, 0x30, 4)] + [
            (0x30, "f", 0, 1), (0x34, "f", 0, 1), (0x38, "f", 0, 100), (0x3C, "f", 0, 100), (0x40, "f", 0, 2), (0x44, "f", 0, 3), (0x48, "f", 0, 80),
            (0x4C, "f", 5, 70), (0x50, "f", 5, 70), (0x54, "f", 5, 70), (0x68, "f", 0, 3), (0x6C, "f", 0, 3), (0x70, "f", 0, 3), (0x74, "f", 0, 30),
            (0x78, "f", 0, 2), (0x7C, "f", 0, 2), (0x80, "f", 0, 2), (0x84, "f", 0, 2), (0x88, "f", 0, 2), (0x8C, "f", 0, 2), (0x90, "f", 0, 2),
            (0x94, "f", 0, 2), (0x98, "f", 0, 2), (0x9C, "f", 5, 70), (0xA0, "f", 0, 1), (0xA4, "b", 0, 1)]
        record_deltas(r, e, inp, rec, fields)
        own_f(e, inp, 0x574, rnd_f(r, 0.1, 3))
        ctx_env(r, e, inp, 2)
        # pre-crash velocity and a current velocity near it most of the time
        d = [rnd_f(r, -1, 1) for _ in range(3)]
        n_ = math.sqrt(sum(x * x for x in d)) or 1.0
        bsp = r.choice([0.0, rnd_f(r, 5, 45), rnd_f(r, 5, 45)])
        bvec = [f32(bsp * x / n_) for x in d]
        sp = rnd_f(r, 0, 45)
        body_common(r, e, inp, speed=sp, along_row=None)
        if r.random() < 0.65 and bsp > 0:
            th = r.uniform(0, 0.9) * r.choice([-1, 1])
            a = [x / n_ for x in d]
            helper = [0.0, 1.0, 0.0] if abs(a[1]) < 0.9 else [1.0, 0.0, 0.0]
            p = [a[1] * helper[2] - a[2] * helper[1], a[2] * helper[0] - a[0] * helper[2], a[0] * helper[1] - a[1] * helper[0]]
            pn = math.sqrt(sum(x * x for x in p)) or 1.0
            vel = [f32(sp * (math.cos(th) * a[i] + math.sin(th) * p[i] / pn)) for i in range(3)] + [0.0]
            e.setf(BODY, 0x1A0, vel)
            inp.append(("fvel", vel))
        def extra(e_):
            e_.setf(ST, 0xB0, bvec + [r.choice([0.0, 0.0, rnd_f(r, -1, 1)])])
            for off in (0x68, 0x6C, 0x70):
                e_.wf(ST + off, r.choice([0.0, rnd_f(r, -2.5, 2.5)]))
            e_.wf(ST + 0x7C, r.choice([0.0, 0.0, rnd_f(r, 0.01, 1)]))
        state_words(r, e, inp, s, 0, extra)
        return (s, e.rb(ST + 0x85, 1)[0], e.r32(ST + 0x7C) != 0)
    return run_rows(0x8CCA40, seed, n, make)


NEW_STATES = set(range(8, 14)) | set(range(16, 25)) | {0x1D}


def machine2(seed=109, n=260):
    """The dispatcher `0x8cd730` over the states of the three multi-phase handlers (entering, common ramps, next update)."""
    import golden_crash
    return golden_crash.machine(seed=seed, n=n, pool=NEW_STATES)


def draft_feed(seed=113, n=240):
    """`0x8d1510(delta, cos, speed_a, speed_b, other)`: the proximity feed of the draft component; `acos` (0x757e40) is hooked with its own formula."""
    from vmem import VEH, Env
    import math as m_
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()

        def acos_hook(e_):
            x = e_.st[0]
            a = f32(1.0 + x)
            b = f32(1.0 - x)
            s = f32(m_.sqrt(f32(a * b)))
            e_.st[0] = f32(m_.atan2(s, x))
        e.hook(0x757E40, acos_hook, pops=0)
        D = VEH + 0x5D8
        V = VEH + 0x900
        inp = []
        ln = r.choice([0.0, rnd_f(r, 0.0, 2.0), rnd_f(r, 1.0, 30.0), rnd_f(r, 1.0, 30.0), rnd_f(r, 25.0, 45.0)])
        d = [rnd_f(r, -1, 1) for _ in range(3)]
        nn = m_.sqrt(sum(x * x for x in d)) or 1.0
        vec = [f32(ln * x / nn) for x in d]
        e.setf(V, 0, vec)
        cos = r.choice([rnd_f(r, 0.9, 1.0), rnd_f(r, 0.95, 1.0), rnd_f(r, -1.1, 1.1)])
        sa, sb = r.choice([rnd_f(r, 40, 90), rnd_f(r, 61, 90), rnd_f(r, 61, 90)]), r.choice([rnd_f(r, 40, 90), rnd_f(r, 61, 90), rnd_f(r, 61, 90)])
        other = r.choice([0, 3, 9])
        cur = r.choice([[99999.0] * 3, [99999.0] * 3, [rnd_f(r, 0, 30) for _ in range(3)]])
        e.setf(D, 0x28, cur)
        e.w32(D + 0x14, 0xFFFFFFFF)
        e.setf(D, 0x18, [0.0, 0.0, 0.0])
        inp += [("fvec", vec), ("fcos", cos), ("fsa", sa), ("fsb", sb), ("iother", other), ("fcur", cur)]
        e.run_fn(0x8D1510, ecx=D, args=[V, cos, sa, sb, other])
        o = [("ocur", e.getf(D, 0x28, 3)), ("ovec", e.getf(D, 0x18, 3)), ("oother", e.r32(D + 0x14))]
        rows.append((inp, o))
    return rows


def box_push(seed=127, n=200):
    """`0x8d1700(veh, arg, dt)` on the handling holder: the slow-down (kind 0) and acceleration box pushes along the body's forward axis."""
    from vmem import HOLD, VEH, Env
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        H = HOLD + 0x7A0
        CFGH = HOLD + 0x2000
        e.w32(H, CFGH)
        kind = r.choice([0, 1])
        t34 = rnd_f(r, 0, 60)
        t38 = rnd_f(r, 0, 60)
        t3c = r.choice([0.0, 0.0, rnd_f(r, 0, 5)])
        dec, acc = rnd_f(r, 0, 10), rnd_f(r, 0, 10)
        e.w32(H + 0x30, kind)
        e.wf(H + 0x34, t34)
        e.wf(H + 0x38, t38)
        e.wf(H + 0x3C, t3c)
        e.wf(CFGH + 0x60, dec)
        e.wf(CFGH + 0x64, acc)
        speed = r.choice([rnd_f(r, 0, 40), rnd_f(r, 0, 40), t34 * 0.4469 + rnd_f(r, -3, 3)])
        e.wf(VEH + 0x17FC, speed)
        arg = r.choice([rnd_f(r, -1, 2), rnd_f(r, 0, 1)])
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        body_frame(e, r, [])
        invm = rnd_f(r, 0.0004, 0.003)
        e.wf(BODY + 0x19C, invm)
        vel = [rnd_f(r, -30, 30) for _ in range(3)] + [0.0]
        e.setf(BODY, 0x1A0, vel)
        rows_ = [e.getf(BODY, 0xE0 + 0x10 * k, 4) for k in range(3)]
        inp = [("ikind", kind), ("fh", [t34, t38, t3c]), ("fcfg", [dec, acc]), ("fspeed", speed), ("farg", arg), ("fdt", dt), ("finvm", invm), ("fvel", vel), ("frows", rows_[0] + rows_[1] + rows_[2])]
        e.run_fn(0x8D1700, ecx=H, args=[VEH, arg, dt])
        rows.append((inp, [("ovel", e.getf(BODY, 0x1A0, 4)), ("oang", e.getf(BODY, 0x1B0, 4))]))
    return rows
