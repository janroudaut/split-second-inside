"""Golden vectors for the barrels of Survival (docs/51 section 6.20), produced by running the ORIGINAL bytes in tools/vehicle/emu.py.

    golden_d41.py write   -> specs/data/modes-golden-barrel*.tsv
    golden_d41.py check   -> exit 1 when a file differs from what the interpreter produces now

`barrelcount`  0x503040 (number to throw of a pool at a pool level).
`barrelready`  0x502bc0 (the fire clock against the interval, with the level event answered by a hook: sudden-death flag, level, gain).
`barrelend`    0x503230 (the pool has thrown its number), same hooks.
`target`       0x4ee0a0, progress branch (modes 2, 3 and 4 of the target selection): `0x4edb10` answers the wrapped progress difference.
Same line format as golden_n32.py.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT_DIR = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT_DIR, "tools/vehicle"))
from emu import Emu, f32  # noqa: E402
from golden import line, rnd_f  # noqa: E402

OUT = os.path.join(ROOT_DIR, "specs/data")
POOL, CFG, TRUCK, TRUCK_STATE, ENEMY = 0x48000000, 0x48010000, 0x48020000, 0x48030000, 0x48040000


def ftol_(m):
    v = m.fpop()
    m.regs["eax"] = 0x80000000 if (math.isnan(v) or math.isinf(v) or abs(v) >= 2 ** 31) else int(v) & 0xFFFFFFFF


def pool(e, r, initial, rate, mx, fi, fd, fm):
    e.w32(POOL + 0x4AC, CFG)
    e.w32(CFG + 4, initial & 0xFFFFFFFF)
    e.wf(CFG + 8, rate)
    e.w32(CFG + 0xC, mx & 0xFFFFFFFF)
    e.wf(CFG + 0x10, fi)
    e.wf(CFG + 0x14, fd)
    e.wf(CFG + 0x18, fm)
    e.hook(0x7567E0, ftol_, pops=0)


def level_event(e, sd, level, gain):
    """The level event of `0x4e4140`: vtable word, sudden-death byte at +4, level at +8, levels gained since sudden death at +0xc."""
    def query(m):
        p = m.r32(m.regs["esp"])
        m.wb(p + 4, bytes([sd]))
        m.w32(p + 8, level & 0xFFFFFFFF)
        m.w32(p + 0xC, gain & 0xFFFFFFFF)

    e.hook(0x4F68B0, lambda m: None, pops=0)
    e.hook(0x4F6850, lambda m: None, pops=0)
    e.hook(0x4E4140, query, pops=8)


def count_rows(seed=4101, n=600):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        initial = r.choice([0, 1, 3, 8, r.randrange(0, 10)])
        rate = r.choice([0.0, 0.6, 1.0, 2.0, rnd_f(r, 0.0, 2.0)])
        mx = r.choice([0, 6, 8, 16, r.randrange(0, 20)])
        level = r.choice([0, 1, 2, 5, 12, 40, 1000, r.randrange(0, 60)])
        pool(e, r, initial, rate, mx, 0, 0, 0)
        e.call(0x503040, ecx=POOL, args=[level])
        rows.append(line([("iinit", initial), ("frate", rate), ("imax", mx), ("ilevel", level)], [("onumber", e.regs["eax"])]))
    return rows


def ready_rows(seed=4102, n=800):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        fi = r.choice([0.0, 0.3, 0.3, rnd_f(r, 0.0, 1.0)])
        fd = r.choice([0.0, 0.025, 0.0, rnd_f(r, 0.0, 0.2)])
        fm = r.choice([0.2, 0.3, rnd_f(r, 0.0, 1.0)])
        sd, level, gain = r.choice([0, 0, 1]), r.choice([0, 1, 4, 12, 30]), r.choice([0, 1])
        clock = r.choice([0.0, 0.2, 0.25, 0.3, 0.31, 0.5, rnd_f(r, 0.0, 1.0)])
        pool(e, r, 0, 0.0, 0, fi, fd, fm)
        e.w32(POOL + 0x2D8, TRUCK)
        e.wf(POOL + 0x2DC, clock)
        level_event(e, sd, level, gain)
        e.call(0x502BC0, ecx=POOL)
        got = e.regs["eax"] & 0xFF
        rows.append(line([("ffi", fi), ("ffd", fd), ("ffm", fm), ("isd", sd), ("ilevel", level), ("igain", gain), ("fclock", clock)], [("oready", got)]))
    return rows


def end_rows(seed=4103, n=800):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        initial = r.choice([0, 1, 3, 8])
        rate = r.choice([0.0, 0.6, 1.0, 2.0])
        mx = r.choice([0, 6, 8, 16])
        sd, level, gain = r.choice([0, 0, 1]), r.choice([0, 1, 4, 12, 30]), r.choice([0, 1])
        thrown = r.choice([0, 1, 2, 3, 6, 8, 16, r.randrange(0, 20)])
        pool(e, r, initial, rate, mx, 0, 0, 0)
        e.w32(POOL + 0x2D8, TRUCK)
        e.w32(POOL + 0x4B0, thrown)
        level_event(e, sd, level, gain)
        e.call(0x503230, ecx=POOL)
        got = e.regs["eax"] & 0xFF
        rows.append(line([("iinit", initial), ("frate", rate), ("imax", mx), ("isd", sd), ("ilevel", level), ("igain", gain), ("ithrown", thrown)], [("oend", got)]))
    return rows


def target_rows(seed=4104, n=1000):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        mode = r.choice([2, 3, 3, 4])
        p = r.choice([0.0, 0.01, 0.05, 0.3, 0.49, 0.5, 0.7, 0.95, -0.02, -0.3, rnd_f(r, -0.6, 0.6, 1000)])
        length = r.choice([1459.0, 1903.0, rnd_f(r, 800.0, 2500.0)])
        lo = r.choice([0.0, 0.0, rnd_f(r, 0.0, 200.0)])
        hi = r.choice([175.0, 300.0, rnd_f(r, 0.0, 400.0)])
        e.w32(TRUCK + 4, TRUCK_STATE)
        e.w32(TRUCK_STATE + 0x1A0, ENEMY)
        s = ENEMY + 0x27CC
        e.w32(s + 0x14, mode)
        e.wf(s + 8, lo)
        e.wf(s + 0xC, hi)
        e.wf(s + 0x10, 1.0e9)
        e.w32(0xD70858, ENEMY + 0x1000)
        e.wf(ENEMY + 0x1000 + 0x20, length)
        other = ENEMY + 0x2000
        e.wb(other + 0x165, bytes([0]))
        e.wb(other + 0x11, bytes([0]))
        e.hook(0x4EDB10, lambda m, p=p: (m.fpush(p)), pops=4)
        e.call(0x4EE0A0, ecx=TRUCK, args=[other])
        rows.append(line([("imode", mode), ("fp", p), ("flen", length), ("fmin", lo), ("fmax", hi)], [("ovalid", e.regs["eax"] & 0xFF)]))
    return rows


FILES = {"barrelcount": count_rows, "barrelready": ready_rows, "barrelend": end_rows, "target": target_rows}


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    for name, fn in FILES.items():
        path = os.path.join(OUT, "modes-golden-%s.tsv" % name)
        text = "\n".join(fn()) + "\n"
        if mode == "write":
            open(path, "w").write(text)
            print("wrote", path, text.count("\n"))
        else:
            same = os.path.exists(path) and open(path).read() == text
            print(name, "ok" if same else "DIFFERS")
            bad += not same
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
