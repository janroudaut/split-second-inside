"""Golden vectors for the Rust ports: random inputs run through the ORIGINAL bytes with the interpreter `emu.py`.

    golden.py write   -> specs/data/vehicle-golden-<name>.tsv
    golden.py check   -> exit 1 when a file differs from what the interpreter produces now

Line format: `in k=v ... => k=v ...`, values are hex bit patterns of f32 (`f`-prefixed keys) or hex integers.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from emu import bits, f32  # noqa: E402
from vmem import BODY, CFG, HOLD, MGR, VEH, Env  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "specs/data")


def hx(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)


def line(i, o):
    return "in " + " ".join("%s=%s" % (k, hx(v)) for k, v in i) + " => " + " ".join("%s=%s" % (k, hx(v)) for k, v in o)


def rnd_f(r, lo, hi, q=64):
    return f32(lo + (hi - lo) * r.randrange(q + 1) / q)


# ---------------------------------------------------------------- collision 0x8d2720
def collision(seed=7, n=80):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        S = CFG + 0x12A0
        e.curve(S + 0x0, [0.0, rnd_f(r, 0, 20), rnd_f(r, 0, 40), rnd_f(r, 0, 60), rnd_f(r, 20, 100)], 180.0, 1.0)
        e.curve(S + 0x7C, [rnd_f(r, 0, 30) for _ in range(5)], 180.0, rnd_f(r, 0.5, 2))
        inp = []

        def F(key, off, lo, hi, base=S):
            v = rnd_f(r, lo, hi)
            e.wf(base + off, v)
            inp.append((key, v))
            return v
        F("fc48", 0x48, 0, 1)
        F("fc4c", 0x4C, 0, 1)
        F("fc50", 0x50, 0, 1)
        F("fc58", 0x58, 0, 8)
        F("fcc4", 0xC4, 0.5, 10)
        F("fcc8", 0xC8, 0.5, 10)
        F("fccc", 0xCC, 0.5, 10)
        F("fcd4", 0xD4, 0.8, 1)
        # curves are sampled again by the Rust side from these seeds
        inp.append(("curve0", [e.rf(S + 0x20 + 4 * k) for k in range(5)]))
        inp.append(("curve7c", [e.rf(S + 0x7C + 0x20 + 4 * k) for k in range(5)]))
        inp.append(("fscale7c", e.rf(S + 0x7C + 0x1C)))
        e.w32(HOLD, S)
        mass_inv = rnd_f(r, 0.0005, 0.004)
        e.wf(BODY + 0x19C, mass_inv)
        inp.append(("fmassinv", mass_inv))
        # orientation: yaw + a little pitch about the world up
        import math
        yaw = rnd_f(r, -3, 3)
        c, s = math.cos(yaw), math.sin(yaw)
        cols = [[c, 0, -s, 0], [0, 1, 0, 0], [s, 0, c, 0]]
        for k in range(3):
            for j in range(4):
                e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(cols[k][j]))
        inp.append(("fcols", [e.rf(BODY + 0xE0 + 0x10 * k + 4 * j) for k in range(3) for j in range(4)]))
        vel = [rnd_f(r, -30, 30), rnd_f(r, -2, 2), rnd_f(r, -30, 30), 0.0]
        ang = [rnd_f(r, -2, 2), rnd_f(r, -3, 3), rnd_f(r, -2, 2), 0.0]
        for k in range(4):
            e.wf(BODY + 0x1A0 + 4 * k, vel[k])
            e.wf(BODY + 0x1B0 + 4 * k, ang[k])
        inp.append(("fvel", vel))
        inp.append(("fang", ang))
        # vehicle fields
        st67c = 0x1D if r.random() < 0.85 else 0x1A
        wheels = 4 if r.random() < 0.85 else 3
        e.w32(VEH + 0x67C, st67c)
        e.w32(VEH + 0x1854, wheels)
        wh, ch = r.random() < 0.4, r.random() < 0.3
        inp += [("i67c", st67c), ("iwheels", wheels), ("bworld", int(wh)), ("bcar", int(ch))]
        e.wb(VEH + 0x30, bytes([wh]))
        e.wb(VEH + 0x31, bytes([ch]))
        for key, off, lo, hi in (("f88", 0x88, 0, 1.5), ("f90", 0x90, 0, 1.5), ("f84", 0x84, 0, 1.5)):
            v = rnd_f(r, lo, hi) if r.random() < 0.8 else 0.0
            e.wf(VEH + off, v)
            inp.append((key, v))
        sn = rnd_f(r, -0.6, 0.6)
        e.wf(VEH + 0x1724, sn)
        inp.append(("f1724", sn))
        f1758 = int(r.random() < 0.5)
        e.wb(VEH + 0x1758, bytes([f1758]))
        upd = r.choice([0, 1, 2])
        e.w32(VEH + 0x2C, upd)
        v4 = r.choice([0, 1])
        e.w32(VEH + 4, v4)
        for key, off, lo, hi in (("f64", 0x64, -3, 3), ("f68", 0x68, -3, 3), ("f6c", 0x6C, -3, 3), ("f74", 0x74, -1, 1), ("f78", 0x78, -1, 1), ("f7c", 0x7C, -1, 1),
                                 ("f175c", 0x175C, -3, 3), ("f1760", 0x1760, -3, 3), ("f1764", 0x1764, -3, 3), ("f177c", 0x177C, -1, 1), ("f1780", 0x1780, -1, 1),
                                 ("f1784", 0x1784, -1, 1), ("f17fc", 0x17FC, 0, 60), ("f14c", 0x14C, -8, 3), ("f150", 0x150, 0, 4)):
            v = rnd_f(r, lo, hi)
            e.wf(VEH + off, v)
            inp.append((key, v))
        slot = r.randrange(32)
        inp += [("b1758", f1758), ("iupd", upd), ("iveh4", v4), ("islot", slot)]
        e.w32(VEH + 0x1754, slot)
        e.w32(VEH + 0x188C, 0)
        # state of the holder
        counts = [r.choice([0, 0, 1, 3]) for _ in range(3)]
        mags = [rnd_f(r, 0, 12) for _ in range(3)]
        timer = r.choice([-1.0, -1.0, 0.0, 0.3, 0.75])
        for k in range(3):
            e.w32(HOLD + 8 + 4 * k, counts[k])
            e.wf(HOLD + 0x20 + 4 * k, mags[k])
            e.wf(HOLD + 0x14 + 4 * k, 5.0)
        e.wf(HOLD + 0x38, timer)
        inp += [("icounts", counts), ("fmags", mags), ("ftimer", timer)]
        rear = [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -3, -1)]
        front = [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, 1, 3)]
        if r.random() < 0.05:
            front = list(rear)
        for k in range(3):
            e.wf(MGR + 0x00 + 4 * k, rear[k])
            e.wf(MGR + 0x10 + 4 * k, front[k])
        inp += [("frear", rear), ("ffront", front)]
        fwd = rnd_f(r, -10, 90)
        gate = r.choice([0.0, 2.0, 6.0, 12.0])
        catch_en = r.choice([0, 1])
        catch_f = rnd_f(r, 0.2, 3)
        e.wf(MGR + 0x20, catch_f)
        dt = r.choice([f32(1 / 60), f32(1 / 30), 0.05])
        inp += [("ffwd", fwd), ("fgate", gate), ("icatch", catch_en), ("fcatchf", catch_f), ("fdt", dt)]
        # wheels for 0x8bdef0: wheel k settings pointer, direction vectors
        for k in range(4):
            w = VEH + 0x8E0 + 0x390 * k
            e.w32(w + 0x40, CFG + 0x1000 + 0x100 * k)
            e.wf(CFG + 0x1000 + 0x100 * k + 0xE0, 1.0)
            e.wf(w + 0x48, 0.0)
        for base in (VEH + 0x8F0, VEH + 0x1010):
            e.setf(base, 0, [0.0, 0.0, 1.0])
        e.run_fn(0x8D2720, ecx=HOLD, args=[VEH, MGR, MGR + 0x10, fwd, gate, e.rf(VEH + 0x150), MGR + 0x20, catch_en, dt])
        # NB: arg order of the stack: veh, rear, front, fwd, gate, veh+0x150, catch ptr, flag, dt
        o = [("fvel", e.getf(BODY, 0x1A0, 4)), ("fang", e.getf(BODY, 0x1B0, 4)), ("f138", e.rf(VEH + 0x138)), ("f14c", e.rf(VEH + 0x14C)),
             ("i1860", e.r32(VEH + 0x1860)), ("b185c", e.rb(VEH + 0x185C, 1)[0]),
             ("icounts", [e.r32(HOLD + 8 + 4 * k) for k in range(3)]), ("fmags", e.getf(HOLD, 0x20, 3)), ("fpend", e.getf(HOLD, 0x14, 3)),
             ("fratios", e.getf(HOLD, 0x2C, 3)), ("ftimer", e.rf(HOLD + 0x38)),
             ("naoe", sum(1 for c in e.cmds if c[0] == "aoe"))]
        for c in e.cmds:
            if c[0] == "aoe":
                o.append(("aoe", [c[2][0], c[2][1], unbits_(c[2][4]), unbits_(c[2][5]), unbits_(c[2][7]), unbits_(c[2][9])] + list(c[3])))
        rows.append((inp, o))
    return rows


# ---------------------------------------------------------------- drive torque and tyre forces 0x8bff30 (-> 0x8ce010, 0x8ce780, 0x8cdaa0)
def wheel_settings(e, r, base, front):
    """Fill a `Wheels` settings block (cfg+0x910 rear / +0xae0 front) with random values; returns the dict of inputs."""
    out = {}
    e.curve(base + 0x00, [rnd_f(r, 0, 1.2) for _ in range(10)], 1.0, 1.0)
    e.curve(base + 0x70, [rnd_f(r, 0, 1.2) for _ in range(10)], 1.0, 1.0)
    e.curve(base + 0xF8, [f32(10000.0 * k / 9) for k in range(10)], 10000.0, r.choice([1.0, 1.0, 0.5, 0.2]))
    e.curve(base + 0x140, [rnd_f(r, 0, 1) for _ in range(6)], 200.0, rnd_f(r, 0.5, 2))
    e.curve(base + 0x188, [rnd_f(r, 0, 1) for _ in range(6)], 90.0, rnd_f(r, 0.5, 2))
    e.wf(base + 0xE0, 1.0)
    for off, lo, hi in ((0xE4, 5, 120), (0xE8, 0.5, 2), (0xEC, 0.5, 2)):
        e.wf(base + off, rnd_f(r, lo, hi))
    for off in (0x00, 0x70, 0xF8, 0x140, 0x188):
        n = e.r32(base + off + 8)
        out["c%x" % off] = [e.rf(base + off + 0x20 + 4 * k) for k in range(n)] + [e.rf(base + off + 0x10), e.rf(base + off + 0x1C)]
    out["e4"], out["e8"], out["ec"] = e.rf(base + 0xE4), e.rf(base + 0xE8), e.rf(base + 0xEC)
    return out


def drive(seed=11, n=60):
    import math
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.hook(0x757E40, lambda e_: e_.st.__setitem__(0, math.acos(max(-1.0, min(1.0, e_.st[0])))), pops=0)
        inp = []
        yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.15, 0.15), rnd_f(r, -0.15, 0.15)
        cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
        # rows: lateral, up, forward (right-handed, y up)
        R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
        for k in range(3):
            for j in range(3):
                e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(R[k][j]))
        cols = [[e.rf(BODY + 0xE0 + 0x10 * k + 4 * j) for j in range(4)] for k in range(3)]
        inp.append(("fcols", [x for row in cols for x in row]))
        com = [rnd_f(r, -50, 50), rnd_f(r, 0, 5), rnd_f(r, -50, 50)]
        e.setf(BODY, 0x130, com + [0.0])
        inp.append(("fcom", com))
        invm = rnd_f(r, 0.0005, 0.002)
        e.wf(BODY + 0x19C, invm)
        invI = [rnd_f(r, 0.0002, 0.001) for _ in range(3)]
        e.setf(BODY, 0x190, invI)
        inp += [("finvm", invm), ("finvi", invI)]
        vel = [rnd_f(r, -4, 4), rnd_f(r, -1, 1), rnd_f(r, -10, 60), 0.0]
        # velocity given in world: rotate local (lat, up, fwd) by the rows
        loc = vel[:3]
        vw = [f32(sum(loc[k] * cols[k][j] for k in range(3))) for j in range(3)] + [0.0]
        ang = [rnd_f(r, -1, 1), rnd_f(r, -1.5, 1.5), rnd_f(r, -1, 1), 0.0]
        e.setf(BODY, 0x1A0, vw)
        e.setf(BODY, 0x1B0, ang)
        inp += [("fvel", vw), ("fang", ang)]
        # settings
        eng = CFG + 0x48C
        e.w32(VEH + 0x100, eng)
        rp, fp = rnd_f(r, 0, 1), rnd_f(r, 0, 1)
        e.wf(eng + 0x280, rp)
        e.wf(eng + 0x284, fp)
        inp += [("frp", rp), ("ffp", fp)]
        ps = {}
        for name, base in (("rear", CFG + 0x910), ("front", CFG + 0xAE0)):
            ps[name] = wheel_settings(e, r, base, name == "front")
            for key, v in ps[name].items():
                inp.append((name + "." + key, v))
        for k in range(4):
            w = VEH + 0x8E0 + 0x390 * k
            e.run_fn(0x8CDA00, ecx=w)
            e.w32(w + 0x40, CFG + (0x910 if k >= 2 else 0xAE0))
            e.w32(w + 0xAC, k)
        # vehicle fields
        wheels_on = r.choice([0, 1, 2, 3, 4, 4, 4])
        e.w32(VEH + 0x1854, wheels_on)
        inp.append(("iwheels", wheels_on))
        for key, off, lo, hi in (("e108", 0x108, 0, 1), ("e10c", 0x10C, 0, 1), ("e110", 0x110, 0, 1), ("f134", 0x134, 0, 1), ("b160", 0x160, 0, 3000), ("b164", 0x164, 0, 3000),
                                 ("f1724", 0x1724, -0.5, 0.5), ("f564", 0x564, 0, 90), ("f6a4", 0x6A4, 0.5, 1.2), ("m7a4", 0x7A4, 0.3, 1.2), ("m7a8", 0x7A8, 0.3, 1.2),
                                 ("m7ac", 0x7AC, 0.3, 1.2), ("m7b0", 0x7B0, 0.3, 1.2), ("ld0", 0xC0, 1000, 6000), ("ld1", 0xC4, 1000, 6000), ("ld2", 0xC8, 1000, 6000), ("ld3", 0xCC, 1000, 6000)):
            v = rnd_f(r, lo, hi)
            e.wf(VEH + off, v)
            inp.append((key, v))
        cnt = r.choice([0, 0, 1, 3])
        e.w32(VEH + 0x1C, cnt)
        wh, ch = int(r.random() < 0.3), int(r.random() < 0.3)
        e.wb(VEH + 0x30, bytes([wh]))
        e.wb(VEH + 0x31, bytes([ch]))
        b12d = r.choice([0, 1])
        e.wb(VEH + 0x12D, bytes([b12d]))
        gr = [r.choice([0, 1]) for _ in range(4)]
        for k in range(4):
            e.wb(VEH + 0x18A6 + k, bytes([gr[k]]))
        inp += [("icnt", cnt), ("bworld", wh), ("bcar", ch), ("b12d", b12d), ("bground", gr)]
        mounts = [(-0.8, 1.3), (0.8, 1.3), (-0.8, -1.3), (0.8, -1.3)]
        for k in range(4):
            lat, lon = mounts[k]
            org = [com[j] + lat * cols[0][j] + 0.3 * cols[1][j] + lon * cols[2][j] for j in range(3)]
            org = [f32(x) for x in org] + [0.0]
            dirv = [f32(-cols[1][j] + rnd_f(r, -0.05, 0.05)) for j in range(3)] + [0.0]
            ln = rnd_f(r, 0.3, 0.9)
            e.setf(VEH, 0x340 + 0x10 * k, org)
            e.setf(VEH, 0x420 + 0x10 * k, dirv)
            e.wf(VEH + 0x400 + 4 * k, ln)
            nrm = [rnd_f(r, -0.2, 0.2), 1.0, rnd_f(r, -0.2, 0.2), 0.0]
            e.setf(VEH, 0x460 + 0x10 * k, nrm)
            inp += [("org%d" % k, org), ("dir%d" % k, dirv), ("len%d" % k, ln), ("nrm%d" % k, nrm)]
            e.wf(VEH + 0x8E0 + 0x390 * k + 0x48, rnd_f(r, -20, 80))
            e.wf(VEH + 0x8E0 + 0x390 * k + 0x84, rnd_f(r, -2, 2))
            inp += [("spin%d" % k, e.rf(VEH + 0x8E0 + 0x390 * k + 0x48)), ("xspin%d" % k, e.rf(VEH + 0x8E0 + 0x390 * k + 0x84))]
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        e.run_fn(0x8BFF30, ecx=VEH, args=[dt])
        o = [("fvel", e.getf(BODY, 0x1A0, 4)), ("fang", e.getf(BODY, 0x1B0, 4))]
        for k in range(4):
            w = VEH + 0x8E0 + 0x390 * k
            o.append(("w%d" % k, [e.r32(w + 4 * j) for j in range(0xA4 // 4)] + [e.r32(w + 0x2F8), e.r32(w + 0x2FC)]))
        rows.append((inp, o))
    return rows


# ---------------------------------------------------------------- engine 0x8bdbb0 -> 0x8d0af0, 0x8d0530, 0x8d0720
def engine(seed=5, n=120):
    import math
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.hook(0x757E40, lambda e_: e_.st.__setitem__(0, math.acos(max(-1.0, min(1.0, e_.st[0])))), pops=0)
        inp = []
        yaw = rnd_f(r, -3, 3)
        c, s_ = math.cos(yaw), math.sin(yaw)
        cols = [[c, 0, -s_, 0], [0, 1, 0, 0], [s_, 0, c, 0]]
        for k in range(3):
            for j in range(4):
                e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(cols[k][j]))
        inp.append(("fcols", [e.rf(BODY + 0xE0 + 0x10 * k + 4 * j) for k in range(3) for j in range(4)]))
        com = [rnd_f(r, -20, 20), rnd_f(r, 0, 3), rnd_f(r, -20, 20)]
        e.setf(BODY, 0x130, com + [0.0])
        invm = rnd_f(r, 0.0005, 0.002)
        e.wf(BODY + 0x19C, invm)
        invI = [rnd_f(r, 0.0002, 0.001) for _ in range(3)]
        e.setf(BODY, 0x190, invI)
        vel = [rnd_f(r, -5, 5), rnd_f(r, -1, 1), rnd_f(r, -15, 60), 0.0]
        ang = [rnd_f(r, -1, 1), rnd_f(r, -2, 2), rnd_f(r, -1, 1), 0.0]
        e.setf(BODY, 0x1A0, vel)
        e.setf(BODY, 0x1B0, ang)
        inp += [("fcom", com), ("finvm", invm), ("finvi", invI), ("fvel", vel), ("fang", ang)]
        eng = CFG + 0x48C
        e.w32(VEH + 0x100, eng)
        names = (("c50", 0x50), ("cc0", 0xC0), ("c130", 0x130), ("c1a0", 0x1A0), ("c210", 0x210), ("c288", 0x288), ("c2d0", 0x2D0))
        for nm, off in names:
            e.curve(eng + off, [rnd_f(r, 0, 40) for _ in range(10)], rnd_f(r, 5, 200), rnd_f(r, 0.5, 2))
            n_ = e.r32(eng + off + 8)
            inp.append((nm, [e.rf(eng + off + 0x20 + 4 * k) for k in range(n_)] + [e.rf(eng + off + 0x10), e.rf(eng + off + 0x1C)]))
        for nm, off, lo, hi in (("p280", 0x280, 0, 1), ("p284", 0x284, 0, 1), ("t318", 0x318, 0, 5), ("t31c", 0x31C, 0, 5), ("t320", 0x320, 0, 5), ("h324", 0x324, 0, 1),
                                ("h328", 0x328, 0, 100000), ("h32c", 0x32C, 0, 400), ("h330", 0x330, 0, 1), ("h334", 0x334, 0, 1), ("g338", 0x338, 0, 30), ("g33c", 0x33C, 0, 30),
                                ("g340", 0x340, 0, 40000), ("g344", 0x344, 0, 1), ("g348", 0x348, 0, 2)):
            v = rnd_f(r, lo, hi)
            e.wf(eng + off, v)
            inp.append((nm, v))
        # input state
        st = rnd_f(r, -1, 1)
        p18 = r.choice([0.0, 0.05, 0.15, 0.6, 1.0])
        p38 = r.choice([0.0, 0.05, 0.1, 0.15, 0.25, 0.6, 1.0])
        e.wf(VEH + 0x500, st)
        e.wf(VEH + 0x518, p18)
        e.wf(VEH + 0x538, p38)
        inp += [("fsteer", st), ("fp18", p18), ("fp38", p38)]
        # wheels
        for k in range(4):
            w = VEH + 0x8E0 + 0x390 * k
            e.w32(w + 0x40, CFG + (0x910 if k >= 2 else 0xAE0))
        e.wf(CFG + 0x910 + 0xE0, 1.0)
        sp2, sp3 = rnd_f(r, -10, 80), rnd_f(r, -10, 80)
        sl2, sl3 = rnd_f(r, -5, 5), rnd_f(r, -5, 5)
        e.wf(VEH + 0x1048, sp2)
        e.wf(VEH + 0x13D8, sp3)
        e.wf(VEH + 0x1064, sl2)
        e.wf(VEH + 0x13F4, sl3)
        inp += [("fsp2", sp2), ("fsp3", sp3), ("fsl2", sl2), ("fsl3", sl3)]
        mid = [rnd_f(r, -20, 20), rnd_f(r, 0, 3), rnd_f(r, -20, 20)]
        e.setf(MGR, 0, mid)
        inp.append(("fmid", mid))
        for nm, off, lo, hi in (("v14c", 0x14C, -8, 3), ("t1890", 0x1890, 0, 5), ("t8c", 0x8C, 0, 5), ("v1924", 0x1924, 0, 5), ("f548", 0x548, 0.5, 2)):
            v = r.choice([rnd_f(r, lo, hi), rnd_f(r, lo, hi), 0.0]) if nm in ("t1890", "t8c") else rnd_f(r, lo, hi)
            e.wf(VEH + off, v)
            inp.append((nm, v))
        state = 0x1D if r.random() < 0.8 else 0x1A
        e.w32(VEH + 0x67C, state)
        inp.append(("i67c", state))
        # holder state: 8d04e0 constructor + random continuation
        e.run_fn(0x8D04E0, ecx=VEH + 0x100)
        e.w32(VEH + 0x100, eng)
        e.wf(VEH + 0x114, rnd_f(r, 0.5, 2))
        hold = {"f20": rnd_f(r, 0, 1), "f28": rnd_f(r, 0, 1)}
        e.wf(VEH + 0x120, hold["f20"])
        e.wf(VEH + 0x128, hold["f28"])
        b2c, b2d, b2e = int(r.random() < 0.3), int(r.random() < 0.3), int(r.random() < 0.1)
        e.wb(VEH + 0x12C, bytes([b2c]))
        e.wb(VEH + 0x12D, bytes([b2d]))
        e.wb(VEH + 0x12E, bytes([b2e]))
        inp += [("fspeedscale", e.rf(VEH + 0x114)), ("hf20", hold["f20"]), ("hf28", hold["f28"]), ("hb2c", b2c), ("hb2d", b2d), ("hb2e", b2e)]
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        e.run_fn(0x8BDBB0, ecx=VEH, args=[MGR, dt])
        o = [("fang", e.getf(BODY, 0x1B0, 4)), ("fvel", e.getf(BODY, 0x1A0, 4)),
             ("hf", [e.rf(VEH + 0x100 + off) for off in (8, 0xC, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x24, 0x28)]),
             ("hb", [e.rb(VEH + 0x100 + off, 1)[0] for off in (0x2C, 0x2D, 0x2E)])]
        rows.append((inp, o))
    return rows


# ---------------------------------------------------------------- Nemesis truck update 0x7d4740
def truck(seed=3, n=120):
    import math
    r = random.Random(seed)
    rows = []
    M, BL, ST = 0x10000000, 0x22000000, 0x27000000
    for _ in range(n):
        e = Env()
        e.hook(0x757E40, lambda e_: e_.st.__setitem__(0, math.acos(max(-1.0, min(1.0, e_.st[0])))), pops=0)
        e.hook(0x82FDD0, lambda e_: None, pops=0)
        e.hook(0x82FA50, lambda e_: None, pops=4)
        calls_b13030 = []
        e.hook(0xB13030, lambda e_: calls_b13030.append((e_.arg(0), e_.arg(1), e_.arg(2), e_.arg(3), [e_.rf(e_.arg(0) + 4 * k) for k in range(3)], [e_.rf(e_.arg(1) + 4 * k) for k in range(4)])), pops=0)
        calls_830 = []
        e.hook(0x830BD0, lambda e_: calls_830.append(e_.regs["ecx"]), pops=4)
        inp = []
        yaw, pit = rnd_f(r, -3, 3), rnd_f(r, -0.2, 0.2)
        cy, sy, cp, sp = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit)
        R = [[cy, 0, -sy], [sy * sp, cp, cy * sp], [sy * cp, -sp, cy * cp]]
        for k in range(3):
            for j in range(3):
                e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(R[k][j]))
        inp.append(("fbody", [e.rf(BODY + 0xE0 + 0x10 * k + 4 * j) for k in range(3) for j in range(4)]))
        pos = [rnd_f(r, -100, 100), rnd_f(r, 0, 5), rnd_f(r, -100, 100), 0.0]
        e.setf(BODY, 0x110, pos)
        quat = [rnd_f(r, -1, 1) for _ in range(4)]
        e.setf(BODY, 0x150, quat)
        vel = [rnd_f(r, -8, 8), rnd_f(r, -2, 2), rnd_f(r, -5, 40), 0.0] if r.random() < 0.85 else [rnd_f(r, -1, 1), 0.0, rnd_f(r, -1, 1), 0.0]
        ang = [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -1, 1), 0.0]
        e.setf(BODY, 0x1A0, vel)
        e.setf(BODY, 0x1B0, ang)
        mt = r.choice([0, 0, 7])
        e.wb(BODY + 0xD8, bytes([mt]))
        e.wf(BODY + 0x19C, 0.001)
        inp += [("fpos", pos), ("fquat", quat), ("fvel", vel), ("fang", ang), ("imt", mt)]
        # settings
        e.wf(ST + 0x0, rnd_f(r, 500, 3000))
        e.wf(ST + 0x4, rnd_f(r, 5, 35))
        e.wf(ST + 0x8, rnd_f(r, 50, 200))
        e.wf(ST + 0x15C, rnd_f(r, 0, 1))
        for nm, off in (("c0c", 0xC), ("c54", 0x54), ("c114", 0x114)):
            e.curve(ST + off, [rnd_f(r, 0, 40) for _ in range(10)], rnd_f(r, 5, 200), rnd_f(r, 0.5, 2))
        inp += [("s0", e.rf(ST)), ("s4", e.rf(ST + 4)), ("s8", e.rf(ST + 8)), ("s15c", e.rf(ST + 0x15C))]
        for nm, off in (("c0c", 0xC), ("c54", 0x54), ("c114", 0x114)):
            n_ = e.r32(ST + off + 8)
            inp.append((nm, [e.rf(ST + off + 0x20 + 4 * k) for k in range(n_)] + [e.rf(ST + off + 0x10), e.rf(ST + off + 0x1C)]))
        # model
        e.w32(M + 0x00, BODY)
        e.w32(M + 0xD4, BL)
        e.w32(M + 0x120, ST)
        enabled = int(r.random() < 0.95)
        e.wb(M + 0x18, bytes([enabled]))
        for nm, off, lo, hi in (("m70", 0x70, -1, 1), ("m74", 0x74, 0, 1), ("m78", 0x78, 0, 1), ("mc0", 0xC0, 3, 8), ("mc4", 0xC4, -30, 30), ("mdc", 0xDC, 0, 50)):
            v = rnd_f(r, lo, hi)
            e.wf(M + off, v)
            inp.append((nm, v))
        b7d, b7e = int(r.random() < 0.3), int(r.random() < 0.5)
        e.wb(M + 0x7D, bytes([b7d]))
        e.wb(M + 0x7E, bytes([b7e]))
        f04 = r.randrange(5)
        e.w32(M + 4, f04)
        frame = [rnd_f(r, -1, 1) for _ in range(12)]
        e.setf(M, 0xE0, frame[0:4])
        e.setf(M, 0xF0, frame[4:8])
        e.setf(M, 0x100, frame[8:12])
        rows_prev = [rnd_f(r, -1, 1) for _ in range(9)]
        for k in range(3):
            e.setf(M, 0x80 + 0x10 * k, rows_prev[3 * k:3 * k + 3])
        children = [int(r.random() < 0.5) for _ in range(4)]
        for k in range(4):
            e.w32(M + 0x110 + 4 * k, 0x44000000 + 0x1000 * k if children[k] else 0)
        inp += [("ien", enabled), ("ib7d", b7d), ("ib7e", b7e), ("if04", f04), ("fframe", frame), ("frows", rows_prev), ("ichildren", children)]
        # block
        weights = []
        for k in range(4):
            w = r.choice([0.0, rnd_f(r, 0, 6000)])
            e.wf(BL + 0x1B4 + 0x70 * k, w)
            force = [rnd_f(r, -30, 30) for _ in range(4)]
            arm = [rnd_f(r, -3, 3) for _ in range(4)]
            pt = [rnd_f(r, -3, 3) for _ in range(4)]
            e.setf(BL, 0x160 + 0x70 * k, force)
            e.setf(BL, 0x170 + 0x70 * k, arm)
            e.setf(BL, 0x50 + 0x10 * k, pt)
            inp += [("w%d" % k, w), ("force%d" % k, force), ("arm%d" % k, arm), ("pt%d" % k, pt)]
        tq = [rnd_f(r, -50, 50) for _ in range(4)]
        e.setf(BL, 0x3A0, tq)
        inp.append(("ftq", tq))
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        e.run_fn(0x7D4740, ecx=M, args=[dt])
        o = [("fvel", e.getf(BODY, 0x1A0, 4)), ("fang", e.getf(BODY, 0x1B0, 4)), ("ftq", e.getf(BL, 0x3A0, 4)),
             ("m14", e.rf(M + 0x14)), ("m20", e.getf(M, 0x20, 4)), ("m30", e.getf(M, 0x30, 4)), ("m40", e.getf(M, 0x40, 4)), ("m60", e.getf(M, 0x60, 3)),
             ("m80", e.getf(M, 0x80, 3) + e.getf(M, 0x90, 3) + e.getf(M, 0xA0, 3)), ("mb0", e.getf(M, 0xB0, 3)), ("mc4", e.rf(M + 0xC4)), ("mc8", e.rf(M + 0xC8)),
             ("md8", e.rf(M + 0xD8)), ("mdc", e.rf(M + 0xDC)), ("nb13", len(calls_b13030)), ("n830", len(calls_830))]
        if calls_b13030:
            c = calls_b13030[0]
            o += [("b13pos", c[4]), ("b13quat", c[5]), ("b13inv", c[2]), ("b13f04", c[3])]
        rows.append((inp, o))
    return rows


def u32_(va):
    from disasm import load_cached as load, u32
    return u32(load(), va)


def unbits_(u):
    import struct
    return struct.unpack("<f", struct.pack("<I", u))[0]


def flat(kv):
    out = []
    for k, v in kv:
        if isinstance(v, list):
            for j, x in enumerate(v):
                out.append(("%s.%d" % (k, j), x))
        else:
            out.append((k, v))
    return out


def render(rows):
    return "\n".join(line(flat(i), flat(o)) for i, o in rows) + "\n"


def _susp():
    import golden_susp
    return render(golden_susp.suspension())


def _snap():
    import golden_susp
    return render(golden_susp.snapshot())


def _more(name):
    def f():
        import golden_susp
        return render(getattr(golden_susp, name)())
    return f


def _clear():
    import golden_susp
    return render(golden_susp.clearance())


def _crash(name):
    def f():
        import golden_crash
        return render(getattr(golden_crash, name)())
    return f


FILES = {"collision": lambda: render(collision()), "drive": lambda: render(drive()), "engine": lambda: render(engine()), "truck": lambda: render(truck()), "suspension": _susp, "snapshot": _snap, "clearance": _clear, "hungup": _more("hung_up"), "draft": _more("draft"), "areaeffect": _more("area_effect"), "greasedwall": _more("greased_wall"), "dicking": _more("dicking"), "contact": _more("contact_events"), "crashcorner": _crash("corner"), "crashrng": _crash("rng"), "crashramps": _crash("ramps"), "crashclassify": _crash("classify"), "crashmachine": _crash("machine"), "crashspin": _crash("spin"), "crashstep": _crash("step"), "crashowner": lambda: __import__("golden_crash").owner_hex()}


def _handlers(name):
    def f():
        import golden_handlers
        return render(getattr(golden_handlers, name)())
    return f


FILES["debris"] = lambda: render(__import__("golden_remainder").debris())
FILES["proximity"] = lambda: render(__import__("golden_remainder").proximity())
FILES["motionstep"] = lambda: render(__import__("golden_motion").motion_step())
FILES["singlestep"] = lambda: render(__import__("golden_single").single_step())
FILES["integrate"] = lambda: render(__import__("golden_island").integrate())
FILES["solve-skeleton"] = lambda: render(__import__("golden_island").solve_skeleton())
FILES["solve-rows"] = lambda: render(__import__("golden_island").solve_rows())
FILES["accumulators"] = lambda: render(__import__("golden_island").accumulators())
FILES["jacobian-contact"] = lambda: render(__import__("golden_jacobian").contact())
FILES["jacobian-post"] = lambda: render(__import__("golden_jacobian").post())
FILES["havok-key"] = lambda: render(__import__("golden_jacobian").gate())
FILES["step-context"] = lambda: render(__import__("golden_class").step_context())
FILES["new-points"] = lambda: render(__import__("golden_contact").new_points())
FILES["export-rows"] = lambda: render(__import__("golden_export").export_rows())
FILES["solve-joints"] = lambda: render(__import__("golden_joints").solve_joints())
FILES["solve-steps"] = lambda: render(__import__("golden_joints").solve_steps())
FILES["class-records"] = lambda: render(__import__("golden_class").class_records())
FILES["ai-curve"] = lambda: render(__import__("golden_aifactor").curve_rows())
FILES["ai-speed-factor"] = lambda: render(__import__("golden_aifactor").factor_rows())
FILES.update({"crashyawroll": _handlers("yawroll"), "crashroll": _handlers("roll"), "crashcorner2": _handlers("cornerroll"), "crashmachine2": _handlers("machine2"), "draftfeed": _handlers("draft_feed"), "boxpush": _handlers("box_push")})


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    only = sys.argv[2:]
    for name, gen in FILES.items():
        if only and name not in only:
            continue
        path = os.path.join(OUT, "vehicle-golden-%s.tsv" % name)
        text = gen()
        if mode == "write":
            open(path, "w").write(text)
            print("wrote", path, len(text.splitlines()), "lines")
        else:
            same = os.path.exists(path) and open(path).read() == text
            print(("OK   " if same else "DIFF ") + path)
            bad += not same
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
