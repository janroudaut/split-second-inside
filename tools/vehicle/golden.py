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


FILES = {"collision": lambda: render(collision())}


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    for name, gen in FILES.items():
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
