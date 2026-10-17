"""Golden vectors for the suspension unit `0x8bd9e0` (ray results, spring impulse, graphical penetration push)."""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from emu import f32  # noqa: E402
from vmem import BODY, CFG, VEH, Env  # noqa: E402

H = VEH + 0x170
S = CFG + 0xCB0
J1 = 0x26000000
ENT = 0x26100000
COLL = 0x27000000


def rnd_f(r, lo, hi, q=64):
    return f32(lo + (hi - lo) * r.randrange(q + 1) / q)


def suspension(seed=17, n=80):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        rec = {"aabb": None, "pos": None}
        e.hook(0x6300D0, lambda e_: rec.__setitem__("aabb", [e_.rf(e_.arg(0) + 4 * k) for k in range(8)]), pops=4)

        def setpos(e_):
            p = [e_.rf(e_.arg(0) + 4 * k) for k in range(4)]
            rec["pos"] = p
            for k in range(4):
                e_.wf(BODY + 0x110 + 4 * k, p[k])
        e.hook(0x6319D0, setpos, pops=4)
        inp = []
        yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.15, 0.15), rnd_f(r, -0.15, 0.15)
        cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
        R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
        for k in range(3):
            for j in range(3):
                e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(R[k][j]))
        cols = [[e.rf(BODY + 0xE0 + 0x10 * k + 4 * j) for j in range(4)] for k in range(3)]
        inp.append(("fcols", [x for row in cols for x in row]))
        origin = [rnd_f(r, -50, 50), rnd_f(r, 0, 5), rnd_f(r, -50, 50), 0.0]
        e.setf(BODY, 0x110, origin)
        com = [f32(origin[0] + 0.1), f32(origin[1] + 0.3), f32(origin[2] - 0.2), 0.0]
        e.setf(BODY, 0x130, com)
        invm = rnd_f(r, 0.0005, 0.002)
        e.wf(BODY + 0x19C, invm)
        invI = [rnd_f(r, 0.0002, 0.001) for _ in range(3)]
        e.setf(BODY, 0x190, invI)
        vel = [rnd_f(r, -4, 4), rnd_f(r, -3, 3), rnd_f(r, -10, 60), 0.0]
        ang = [rnd_f(r, -1, 1), rnd_f(r, -1.5, 1.5), rnd_f(r, -1, 1), 0.0]
        e.setf(BODY, 0x1A0, vel)
        e.setf(BODY, 0x1B0, ang)
        inp += [("forigin", origin), ("fcom", com), ("finvm", invm), ("finvi", invI), ("fvel", vel), ("fang", ang)]
        # settings block
        e.w32(H + 0x1C0, S)
        e.w32(H + 0x1C4, VEH)
        e.w32(H + 0x1CC, 0x28000000)
        sv = {}
        for nm, off, lo, hi in (("spl0", 0x20, 0.2, 0.7), ("spl1", 0x24, 0.2, 0.7), ("rad0", 0x28, 0.25, 0.4), ("rad1", 0x2C, 0.25, 0.4), ("mv0", 0x30, 2, 15), ("mv1", 0x34, 2, 15),
                                ("min0", 0x38, 0.0, 0.3), ("min1", 0x3C, 0.0, 0.3), ("max0", 0x40, 0.3, 0.7), ("max1", 0x44, 0.3, 0.7), ("clip0", 0x170, 0.0, 1.0), ("clip1", 0x174, 0.0, 1.0),
                                ("ride0", 0x178, -0.1, 0.1), ("ride1", 0x17C, -0.1, 0.1), ("dis", 0x188, 0.0, 0.5), ("gfx0", 0x194, -0.05, 0.15), ("gfx1", 0x198, -0.05, 0.15)):
            v = rnd_f(r, lo, hi)
            if nm == "clip0" and r.random() < 0.3:
                v = 0.0
            e.wf(S + off, v)
            inp.append((nm, v))
        for nm, off in (("cf0", 0x50), ("cf1", 0x98), ("cr0", 0xE0), ("cr1", 0x128)):
            e.curve(S + off, [rnd_f(r, 0, 1) for _ in range(10)], rnd_f(r, 0.5, 20) if nm[1] == "r" else 1.0, rnd_f(r, 5, 60) if nm[1] == "f" else rnd_f(r, 0.5, 3))
            n_ = e.r32(S + off + 8)
            inp.append((nm, [e.rf(S + off + 0x20 + 4 * k) for k in range(n_)] + [e.rf(S + off + 0x10), e.rf(S + off + 0x1C)]))
        hubs = [[0.85, 0.32, 1.32, 0.0], [-0.85, 0.32, 1.32, 0.0], [0.92, 0.34, -1.3, 0.0], [-0.92, 0.34, -1.3, 0.0]]
        for k in range(4):
            hubs[k] = [rnd_f(r, -0.1, 0.1) + hubs[k][0], rnd_f(r, -0.05, 0.05) + hubs[k][1] + e.rf(S + (0x20 if k < 2 else 0x24)), rnd_f(r, -0.1, 0.1) + hubs[k][2], 0.0]
            hubs[k] = [f32(x) for x in hubs[k]]
            e.setf(S, 0x1A0 + 0x10 * k, hubs[k])
        inp.append(("hubs", [x for h in hubs for x in h]))
        # roll matrix of the body-roll state (column 1 of three rows is read)
        mat = [rnd_f(r, -0.05, 0.05) for _ in range(12)]
        for k in range(3):
            for j in range(3):
                e.wf(VEH + 0x84C + 0x10 * k + 4 * j, mat[3 * k + j])
        inp.append(("bmat", mat[:9]))
        g186c = r.choice([0, 1, 2, 3, 4, 5])
        e.w32(VEH + 0x186C, g186c)
        inp.append(("i186c", g186c))
        state = 0x1D if r.random() < 0.85 else 0x1A
        v8 = int(r.random() < 0.8)
        e.w32(VEH + 0x67C, state)
        e.wb(VEH + 8, bytes([v8]))
        enable = [int(r.random() < 0.9) for _ in range(4)]
        for k in range(4):
            e.wb(VEH + 0x18AA + k, bytes([enable[k]]))
            e.wb(VEH + 0x18A6 + k, bytes([r.choice([0, 1])]))
        flag = int(r.random() < 0.5)
        inp += [("istate", state), ("iv8", v8), ("ienable", enable), ("iflag", flag)]
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        # hit entries
        e.w32(VEH + 0x1908, J1)
        e.w32(J1 + 4, ENT)
        hits = []
        for k in range(4):
            ent = ENT + 0x60 * k
            hit = r.random() < 0.8
            frac = rnd_f(r, 0.02, 0.98) if hit else 1.0
            nrm = [rnd_f(r, -0.4, 0.4), rnd_f(r, 0.2, 1.0), rnd_f(r, -0.4, 0.4)]
            ln = math.sqrt(sum(x * x for x in nrm))
            nrm = [f32(x / ln) for x in nrm] + [0.0]
            e.setf(ent, 0, nrm)
            e.wf(ent + 0x10, frac)
            nkeys = r.choice([0, 1, 2, 3, 8])
            keys = [r.randrange(0, 1 << 31) if i < nkeys else 0xFFFFFFFF for i in range(8)]
            for i in range(8):
                e.w32(ent + 0x20 + 4 * i, keys[i])
            layer = r.choice([9, 9, 9, 0x13, 3])
            body_present = hit and r.random() < 0.95
            owner = COLL + 0x1000 * k
            c = owner + 0x10
            if body_present:
                e.w32(ent + 0x50, c)
                e.w32(c + 0x1C, (0x12340000 | layer))
                e.wb(c + 0x18, bytes([1]))
                e.wb(c + 0x10, bytes([0xF0]))
                # shape -> table -> records -> material
                sh, tb, rc, mt = owner + 0x200, owner + 0x300, owner + 0x400, owner + 0x800
                e.w32(c, sh)
                e.w32(sh + 0x34, tb)
                shift = 4
                e.w32(tb + 0x18, shift)
                cnt = r.choice([0, 1, 5, 16])
                e.w32(tb + 0x54, cnt)
                e.w32(tb + 0x50, rc)
                for i in range(max(cnt, 1)):
                    mp = mt + 0x20 * i if r.random() < 0.9 else 0
                    e.w32(rc + 0x40 * i + 0xC, mp)
                    if mp:
                        e.w32(mp + 4, r.randrange(0, 26))
                for i in range(1, 6):
                    pass
                ocom = [rnd_f(r, -50, 50) for _ in range(3)] + [0.0]
                e.setf(owner, 0x130, ocom)
                ov = [rnd_f(r, -3, 3) if r.random() < 0.3 else 0.0 for _ in range(3)] + [0.0]
                ow = [rnd_f(r, -1, 1) if r.random() < 0.3 else 0.0 for _ in range(3)] + [0.0]
                e.setf(owner, 0x1A0, ov)
                e.setf(owner, 0x1B0, ow)
                hits.append((hit, frac, nrm, keys, layer, cnt, ocom, ov, ow))
                inp += [("hlayer%d" % k, layer), ("hcnt%d" % k, cnt), ("hocom%d" % k, ocom), ("hov%d" % k, ov), ("how%d" % k, ow)]
                inp.append(("hrec%d" % k, [e.r32(rc + 0x40 * i + 0xC) for i in range(max(cnt, 1))]))
                inp.append(("hmat%d" % k, [e.r32(mt + 0x20 * i + 4) for i in range(max(cnt, 1))]))
            else:
                e.w32(ent + 0x50, 0)
                inp += [("hlayer%d" % k, 0), ("hcnt%d" % k, 0)]
            inp += [("hnrm%d" % k, nrm), ("hfrac%d" % k, frac), ("hkeys%d" % k, keys), ("hbody%d" % k, int(body_present))]
        e.run_fn(0x8BD9E0, ecx=VEH, args=[dt])
        # order of the call: 0x8bd9e0 takes dt as a float argument; the spring needs flag/body from its caller chain
        o = [("fvel", e.getf(BODY, 0x1A0, 4)), ("fang", e.getf(BODY, 0x1B0, 4)), ("forigin", e.getf(BODY, 0x110, 4)),
             ("hw", [e.r32(H + off) for off in range(0, 0x1C0, 4)]),
             ("hh", [e.r32(H + off) for off in range(0x1D0, 0x370, 4)]),
             ("hg", [e.rb(VEH + 0x18A6, 4)[k] for k in range(4)] + [e.rb(VEH + 0x18AA, 4)[k] for k in range(4)]),
             ("hc", [e.r32(VEH + 0x1854)]),
             ("hm", [e.r32(VEH + 0x18E0 + 4 * k) for k in range(8)]),
             ("haabb", rec["aabb"] or [0.0] * 8),
             ("hpos", rec["pos"] or [0.0] * 4), ("hpush", int(rec["pos"] is not None)),
             ("hwake", len([c for c in e.cmds if c[0] == "wake"]))]
        rows.append((inp, o))
    return rows


def snapshot(seed=23, n=100):
    """`0x8be590`: the kinematic snapshot, the ground frame of `0x8be1d0` and the ground-state tail."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.hook(0x8BC000, lambda e_: None, pops=0)
        e.hook(0x758980, lambda e_: e_.st.__setitem__(0, f32(math.acos(max(-1.0, min(1.0, e_.st[0]))))), pops=0)
        inp = []
        yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.3, 0.3), rnd_f(r, -0.3, 0.3)
        cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
        R = [[cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp]]
        if r.random() < 0.1:
            R[2] = [0.0, 0.0, 0.0]
        for k in range(3):
            for j in range(3):
                e.wf(BODY + 0xE0 + 0x10 * k + 4 * j, f32(R[k][j]))
        cols = [[e.rf(BODY + 0xE0 + 0x10 * k + 4 * j) for j in range(4)] for k in range(3)]
        origin = [rnd_f(r, -50, 50), rnd_f(r, 0, 5), rnd_f(r, -50, 50), 0.0]
        e.setf(BODY, 0x110, origin)
        speed_case = r.choice([0, 1, 1, 2, 3])
        vel = [0.0, 0.0, 0.0, 0.0] if speed_case == 0 else [rnd_f(r, -4, 4), rnd_f(r, -2, 2), rnd_f(r, -10, 60), 0.0] if speed_case != 2 else [rnd_f(r, -0.2, 0.2), 0.0, rnd_f(r, -0.2, 0.2), 0.0]
        ang = [rnd_f(r, -1, 1), rnd_f(r, -1.5, 1.5), rnd_f(r, -1, 1), 0.0]
        e.setf(BODY, 0x1A0, vel)
        e.setf(BODY, 0x1B0, ang)
        pl = [rnd_f(r, -5, 5) for _ in range(3)]
        pa = [rnd_f(r, -2, 2) for _ in range(3)]
        e.setf(VEH, 0x17BC, pl)
        e.setf(VEH, 0x17CC, pa)
        inp += [("fcols", [x for row in cols for x in row]), ("forigin", origin), ("fvel", vel), ("fang", ang), ("fpl", pl), ("fpa", pa)]
        # snapshot columns of the previous update are stale input of 0x8bc000 only; frame rows keep their old value when no wheel is down
        old = [rnd_f(r, -1, 1) for _ in range(9)]
        for k in range(3):
            e.setf(VEH, 0x1824 + 0x10 * k, old[3 * k:3 * k + 3])
        inp.append(("fold", old))
        count = r.choice([0, 1, 2, 3, 4, 4])
        e.w32(VEH + 0x1854, count)
        gr = [int(r.random() < 0.7) for _ in range(4)]
        for k in range(4):
            e.wb(VEH + 0x18A6 + k, bytes([gr[k]]))
            d = [rnd_f(r, -0.1, 0.1), -1.0, rnd_f(r, -0.1, 0.1), 0.0]
            nn = [rnd_f(r, -0.5, 0.5), rnd_f(r, 0.3, 1.0), rnd_f(r, -0.5, 0.5), 0.0]
            e.setf(VEH, 0x420 + 0x10 * k, d)
            e.setf(VEH, 0x460 + 0x10 * k, nn)
            inp += [("dir%d" % k, d), ("nrm%d" % k, nn)]
        inp += [("igr", gr), ("icount", count)]
        # snapshot columns written by the previous update (read by the forward fallback only after being overwritten: kept for completeness)
        state = r.choice([0, 1, 2, 3, 4])
        e.w32(VEH + 0x186C, state)
        tm = [rnd_f(r, 0, 0.6) for _ in range(3)]
        e.wf(VEH + 0x1890, tm[0])
        e.wf(VEH + 0x1894, tm[1])
        e.wf(VEH + 0x1898, tm[2])
        cs, cp_ = rnd_f(r, 0, 1.5), rnd_f(r, 0, 1.0)
        e.wf(VEH + 0x1900, cs)
        e.wf(VEH + 0x1904, cp_)
        inp += [("istate", state), ("ftm", tm), ("fcs", cs), ("fcp", cp_)]
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        e.run_fn(0x8BE590, ecx=VEH, args=[dt])
        o = [("pos", e.getf(VEH, 0x175C, 3)), ("cols", e.getf(VEH, 0x177C, 3) + e.getf(VEH, 0x178C, 3) + e.getf(VEH, 0x179C, 3)),
             ("lin", e.getf(VEH, 0x17BC, 3)), ("ang", e.getf(VEH, 0x17CC, 3)), ("plin", e.getf(VEH, 0x17DC, 3)), ("pang", e.getf(VEH, 0x17EC, 3)),
             ("spd", e.rf(VEH + 0x17FC)), ("angle", e.rf(VEH + 0x1800)), ("loc", e.getf(VEH, 0x1804, 3)), ("dirn", e.getf(VEH, 0x1814, 3)),
             ("frame", e.getf(VEH, 0x1824, 3) + e.getf(VEH, 0x1834, 3) + e.getf(VEH, 0x1844, 3)),
             ("ostate", e.r32(VEH + 0x186C)), ("otm", [e.rf(VEH + 0x1890), e.rf(VEH + 0x1894), e.rf(VEH + 0x1898), e.rf(VEH + 0x1904)])]
        rows.append((inp, o))
    return rows


def clearance(seed=29, n=80):
    """`0x8bfd60`: ground timers and the wheel clearances from the two ray jobs."""
    r = random.Random(seed)
    rows = []
    J2 = 0x26200000
    FROM, TO, ENT2 = 0x26300000, 0x26310000, 0x26400000
    for _ in range(n):
        e = Env()
        inp = []
        e.w32(VEH, CFG)
        rad = [rnd_f(r, 0.25, 0.4), rnd_f(r, 0.25, 0.4)]
        e.wf(CFG + 0xCB0 + 0x28, rad[0])
        e.wf(CFG + 0xCB0 + 0x2C, rad[1])
        count = r.choice([0, 1, 2, 3, 4, 4])
        e.w32(VEH + 0x1854, count)
        tm = [rnd_f(r, 0, 1) for _ in range(3)]
        e.wf(VEH + 0x1890, tm[0])
        e.wf(VEH + 0x1894, tm[1])
        e.wf(VEH + 0x1898, tm[2])
        e.wf(VEH + 0x1900, rnd_f(r, 0, 2))
        inp += [("rad", rad), ("icount", count), ("ftm", tm), ("fsum", e.rf(VEH + 0x1900))]
        e.w32(VEH + 0x1908, J1)
        e.w32(J1 + 4, ENT)
        e.w32(VEH + 0x190C, J2)
        e.w32(J2 + 4, ENT2)
        e.w32(J2 + 0x24, FROM)
        e.w32(J2 + 0x30, TO)
        b1, b2, fr, fro, to = [], [], [], [], []
        for k in range(4):
            h1 = int(r.random() < 0.4)
            h2 = int(r.random() < 0.7)
            e.w32(ENT + 0x60 * k + 0x50, 0x1000 if h1 else 0)
            e.w32(ENT2 + 0x60 * k + 0x50, 0x2000 if h2 else 0)
            f = rnd_f(r, 0, 1)
            e.wf(ENT2 + 0x60 * k + 0x10, f)
            a = [rnd_f(r, -3, 3) for _ in range(3)] + [0.0]
            b = [a[j] + rnd_f(r, -50, 50) for j in range(3)] + [0.0]
            e.setf(FROM, 0x10 * k, a)
            e.setf(TO, 0x10 * k, b)
            b1.append(h1)
            b2.append(h2)
            fr.append(f)
            fro.append(a)
            to.append(b)
        inp += [("ih1", b1), ("ih2", b2), ("ffr", fr), ("ffrom", [x for v in fro for x in v]), ("fto", [x for v in to for x in v])]
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        inp.append(("fdt", dt))
        e.run_fn(0x8BFD60, ecx=VEH, args=[dt])
        o = [("otm", [e.rf(VEH + 0x1890), e.rf(VEH + 0x1894), e.rf(VEH + 0x1898), e.rf(VEH + 0x1900)]), ("oclr", [e.rf(VEH + 0x18D0 + 4 * k) for k in range(4)])]
        rows.append((inp, o))
    return rows
