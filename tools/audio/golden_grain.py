"""Golden vectors for the Tonic grain scheduler: `0x8a2d70` (sweep scheduler) and `0x8a1740` (engine update), docs/42 section 6.4.

Usage: golden_grain.py OUT.tsv. Run with `ulimit -v` and `timeout`; a few seconds. Every number is the bit pattern (hex) of an f32/u32.
"""
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from grain_env import E, GEmu, O, PL, RNG, new, install_hooks  # noqa: E402
from emu import bits, f32  # noqa: E402
from disasm import load_cached  # noqa: E402

J = 0x27000000
INV61 = struct.unpack("<f", load_cached()[0xC32794 - 0x400000:0xC32794 - 0x400000 + 4])[0]


def smooth_of(lens):
    n = len(lens)
    return [f32(float(sum(lens[min(max(i + o, 0), n - 1)] for o in range(-30, 31))) * INV61) for i in range(n)]


def h(x):
    return "%08x" % (bits(x) if isinstance(x, float) else x & 0xFFFFFFFF)


def lens_for(r, n):
    top = r.randrange(2500, 3800)
    low = r.randrange(600, 900)
    return [max(60, int(top - (top - low) * (k / max(1, n - 1)) + r.randrange(-30, 31))) for k in range(n)]


def sched(seed, seqs=24, steps=24):
    r = random.Random(seed)
    out = []
    for q in range(seqs):
        n = r.randrange(12, 160)
        lens = lens_for(r, n)
        sm = smooth_of(lens)
        e = new([lens], [sm], [0])
        jobs, ramps = [], []
        install_hooks(e, jobs, ramps)
        out.append("sweep %d %d %s" % (q, n, " ".join(str(x) for x in lens)))
        target = r.uniform(min(sm), max(sm))
        prev_g = (0.0, 0.0)
        for s in range(steps):
            mode = r.random()
            if mode < 0.15:
                target = r.uniform(min(sm), max(sm))
            else:
                target = max(1.0, target + r.uniform(-40, 40))
            rpm = f32(r.random())
            sm_, em_ = f32(r.choice([1e-4, 1.0, r.random()])), f32(r.choice([1e-4, 1.0, r.random()]))
            free = int(r.random() < 0.12)
            win = r.choice([1, 5, 5, 5, 8, 0])
            g = (f32(r.choice([0.0, 1.0, r.random()])), f32(r.choice([0.0, 1.0, r.random() * 2])))
            e.w32(O, 0)
            e.w32(O + 4, 0)
            for k, v in enumerate((f32(rpm), sm_, em_, f32(target), 0, g[0], g[1])):
                if k == 4:
                    e.w32(J + 4 * k, 0)
                else:
                    e.wf(J + 4 * k, v)
            e.wb(J + 0x1C, bytes([free]))
            e.w32(J + 0x20, win)
            del jobs[:]
            e.call(0x8A2D70, ecx=PL, args=[O, J])
            p = lambda i: e.r32(PL + 4 * i)
            vo = [(p(0xE + 5 * v), p(0xF + 5 * v), p(0x10 + 5 * v), p(0x11 + 5 * v)) for v in range(2)]
            row = ["step", str(q), str(s),
                   "in", h(rpm), h(sm_), h(em_), h(f32(target)), str(free), str(win), h(g[0]), h(g[1]),
                   "out", h(e.r32(O)), ";".join("%d:%d:%d:%s:%s" % (sw, a, c, h(x), h(y)) for sw, a, c, x, y in jobs) or "-",
                   h(p(10)), h(p(9)), h(p(0xB)), h(p(0xD)), h(p(0)), h(p(1)),
                   ";".join(",".join(h(x) for x in v[:4]) for v in vo), h(e.r32(RNG))]
            out.append(" ".join(row))
    return out


def fnum(x):
    return h(f32(x))


def upd(seed, seqs=20, steps=24):
    """0x8a1740 with two sweeps (or one): rpm and load filters, mixes, idle layer, block length, pitch, then 0x8a2d70 per sweep."""
    r = random.Random(seed)
    out = []
    for q in range(seqs):
        single = r.random() < 0.15
        kinds = [0] if single else [0, 1]
        ns = [r.randrange(14, 150) for _ in kinds]
        lens = [lens_for(r, n) for n in ns]
        sm = [smooth_of(l) for l in lens]
        e = new(lens, sm, kinds)
        jobs, ramps = [], []
        install_hooks(e, jobs, ramps)

        def pw(x):
            y, b = x.st.pop(0), x.st.pop(0)
            x.st.insert(0, f32(b ** y))
        e.hook(0x757BB0, pw)
        extent = [(min(l[0], l[-1]), max(l[0], l[-1])) for l in lens]
        small, large = min(x[0] for x in extent[:1]), max(x[1] for x in extent[:1])
        tun = dict(rate=f32(r.choice([1.0, 0.05, 0.3])), lrate=f32(r.choice([1.0, 0.1, 0.5])), exh=f32(r.choice([1.0, r.random()])),
                   eng=f32(r.choice([1.0, r.random()])), mas=f32(r.choice([1.0, r.random()])),
                   acc=(f32(r.random()), f32(r.random())), ovr=(f32(r.random()), f32(r.random())), idl=(f32(r.random()), f32(r.random())),
                   win=r.choice([1, 5, 5]), pit=f32(r.choice([0.0, 0.0, r.uniform(-6, 6)])), prate=f32(r.choice([0.1, 1.0])))
        e.wf(E + 4, tun["rate"])
        e.wf(E + 8, tun["exh"])
        e.wf(E + 0xC, tun["eng"])
        e.wf(E + 0x10, tun["mas"])
        e.wf(E + 0x18, tun["lrate"])
        e.wf(E + 0x20, tun["pit"])
        e.wf(E + 0x24, tun["prate"])
        for k, v in enumerate(tun["acc"] + tun["ovr"] + tun["idl"]):
            e.wf(E + 0x208 + 4 * k, v)
        e.w32(E + 0x220, tun["win"])
        e.w32(E + 0x26C, len(kinds))
        e.w32(E + 0x278, large)
        e.w32(E + 0x280, small)
        e.wf(E + 0x27C, f32(1.0 / large))
        e.wf(E + 0x284, f32(1.0 / small))
        e.wf(E + 0x28C, 0.0)
        e.wf(E + 0x290, -1.0)
        e.wf(E + 0x294, -1.0)
        e.wf(E + 0x298, 0.0)
        out.append("engine %d %s | %s | %s" % (q, " ".join(str(k) for k in kinds), " ".join("%d:%s" % (len(l), ",".join(str(x) for x in l)) for l in lens),
                   " ".join(h(tun[k]) if not isinstance(tun[k], tuple) else ",".join(h(v) for v in tun[k]) for k in ("rate", "lrate", "exh", "eng", "mas", "acc", "ovr", "idl")) + " %d %s %s" % (tun["win"], h(tun["pit"]), h(tun["prate"]))))
        rpm, load = r.random(), r.random()
        for s in range(steps):
            rpm = min(1.0, max(0.0, rpm + r.uniform(-0.15, 0.15))) if r.random() < 0.85 else r.random()
            load = min(1.0, max(0.0, load + r.uniform(-0.3, 0.3))) if r.random() < 0.7 else r.choice([0.0, 1.0, r.random()])
            if r.random() < 0.15:
                rpm = r.uniform(0.0, 0.12)
            rpm, load = f32(rpm), f32(load)
            e.wf(E + 0, rpm)
            e.wf(E + 0x14, load)
            e.w32(O, 0)
            e.w32(O + 4, 0)
            e.wb(O + 0x2788, b"\xaa")
            e.wb(O + 0x27EC, b"\xaa")
            del jobs[:]
            del ramps[:]
            e.call(0x8A1740, ecx=E, args=[O, 0, 0])
            row = ["step", str(q), str(s), "in", h(rpm), h(load), "out", str(e.r32(O)),
                   ";".join("%d:%d:%d:%s:%s" % (sw, a, c, h(x), h(y)) for sw, a, c, x, y in jobs) or "-",
                   "%x,%x" % (e.rb(O + 0x2788, 1)[0], e.rb(O + 0x27EC, 1)[0]),
                   ";".join("%x:%s:%s:%d" % (t - O, h(a), h(b), n) for t, a, b, n in ramps) or "-",
                   ",".join(h(e.r32(E + o)) for o in (0x28C, 0x290, 0x294, 0x298, 0x29C)),
                   ",".join(h(e.r32(PL + 100 * k + 0x60)) for k in range(len(kinds))), h(e.r32(RNG))]
            out.append(" ".join(row))
    return out


def main():
    rows = sched(1) + upd(2)
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
