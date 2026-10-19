"""Golden vectors for the Tonic post-sum DSP (docs/42 section 8.2): biquad setters `0x8b22d0` / `0x8b2500`, the effect-node
processor `0x8b4590` for the low-pass, band-pass and saturator units, and the parameter update `0x8a1400`.

Usage: golden_dsp.py OUT.tsv. Run with `ulimit -v` and `timeout`. Every number is the bit pattern (hex) of an f32/u32.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from dsp_env import B, DEmu, N, unit_setup  # noqa: E402
from emu import bits, f32  # noqa: E402

E = 0x20000000
O = 0x21000000
N2 = N + 0x100
N3 = N + 0x200


def h(x):
    return "%08x" % (bits(x) if isinstance(x, float) else x & 0xFFFFFFFF)


def words(e, base, n):
    return ",".join(h(e.r32(base + 4 * k)) for k in range(n))


def coefs(r):
    out = []
    for kind in ("lp", "bp"):
        for _ in range(60):
            rate = r.choice([44100, 21000, 48000, 22050])
            fr = f32(r.choice([r.uniform(20, 9000), r.uniform(0, 30), r.uniform(rate * 0.4, rate), -5.0]))
            q = f32(r.choice([r.uniform(0.2, 4), 0.7071, 1.0]))
            e = DEmu()
            unit_setup(e, kind, fr, q, rate)
            out.append("coef %s %d %s %s %s %s %s" % (kind, rate, h(fr), h(q), words(e, N + 8, 8)[:0] + words(e, N + 8 + 0x10, 5), h(e.r32(N + 8 + 0x34)), h(e.r32(N + 8 + 0x3C))))
    return out


def node_seqs(r, count=24):
    out = []
    for q in range(count):
        kind = ("lp", "bp", "sat")[q % 3]
        e = DEmu()
        U = N + 8
        if kind == "sat":
            e.w32(N, 2)
            e.w32(N + 4, 0xFFFFFFFF)
            e.call(0x8AFC10, ecx=U)
            head = "sat"
        else:
            rate = r.choice([44100, 21000])
            fr, qq = f32(r.uniform(60, 8000)), f32(r.uniform(0.3, 3))
            unit_setup(e, kind, fr, qq, rate)
            head = "%s %d %s %s" % (kind, rate, h(fr), h(qq))
        out.append("unit %d %s" % (q, head))
        for blk in range(4):
            wet, gain = f32(r.choice([1.0, r.random(), 0.0])), f32(r.choice([r.uniform(0, 1.5), 1.0, 0.0]))
            amt = f32(r.random())
            if kind == "sat":
                e.call(0xB21D10, ecx=U, args=[bits(amt)], ret_n=4)
                e.call(0x7793B0, ecx=U, args=[bits(gain)], ret_n=4)
                e.call(0xB21D60, ecx=U, args=[bits(wet)], ret_n=4)
                params = (amt, gain, wet)
            else:
                e.call(0x8B0760, ecx=U, args=[bits(gain)], ret_n=4)
                e.call(0x8B2280, ecx=U, args=[bits(wet)], ret_n=4)
                params = (gain, wet)
            n = r.choice([1, 2, 3, 63, 64, 65, 100, 128, 200, r.randrange(1, 260)])
            scale = 2.0 if kind == "sat" else 1.0
            x = [f32(r.uniform(-scale, scale)) for _ in range(n)]
            for k in range(n):
                e.wf(B + 4 * k, x[k])
            e.call(0x8B4590, ecx=N, args=[B, n], ret_n=8)
            y = [e.rf(B + 4 * k) for k in range(n)]
            nw = 6 if kind == "sat" else 0x10
            out.append("blk %d %d %s | %s | %s | %s" % (q, blk, " ".join(h(p) for p in params), " ".join(h(v) for v in x), " ".join(h(v) for v in y),
                                                        words(e, U, 4) + ";" + words(e, U + 0x24, 4) if kind != "sat" else words(e, U, 5)))
    return out


def chain(r, count=10):
    out = []
    for q in range(count):
        e = DEmu()
        for node in (N, N2, N3):
            e.w32(node + 4, 0xFFFFFFFF)
        e.w32(N, 0)
        e.w32(N2, 0)
        e.w32(N3, 2)
        e.call(0x8B0700, ecx=N + 8)
        e.call(0x8B0700, ecx=N2 + 8)
        e.call(0x8AFC10, ecx=N3 + 8)
        e.w32(E + 0x2E8, N)
        e.w32(E + 0x2EC, N2)
        e.w32(E + 0x2F0, N3)
        e.w32(E + 0x2E4, 0x1234)
        largest = r.randrange(1500, 4200)
        e.w32(E + 0x278, largest)
        # offsets: 0x228 lp gain, 0x22c lp dry, 0x230 lp q, 0x234 lp base, 0x238 bp gain, 0x23c bp dry, 0x240 bp q, 0x244 bp base, 0x248 sat gain, 0x24c sat mix, 0x250 sat amount
        offs = (0x228, 0x22C, 0x230, 0x234, 0x238, 0x23C, 0x240, 0x244, 0x248, 0x24C, 0x250)
        vals = [f32(r.uniform(0, 2.0)), f32(r.random()), f32(r.uniform(0.3, 1)), f32(r.uniform(100, 400)), f32(r.uniform(0, 4.0)), f32(r.random()),
                f32(r.uniform(0.3, 1)), f32(r.uniform(1000, 4000)), f32(r.uniform(0, 1.4)), f32(r.random()), f32(r.random())]
        for o, v in zip(offs, vals):
            e.wf(E + o, v)
        rate = r.choice([44100, 21000, 48000])
        out.append("chain %d %d %d %s" % (q, largest, rate, " ".join(h(v) for v in vals)))
        for step in range(8):
            blk = r.choice([r.randrange(200, 1500), r.randrange(600, 4000), 755, 3624])
            e.w32(O, blk)
            e.call(0x8A1400, ecx=E, args=[O, rate], ret_n=8)
            row = ["cstep", str(q), str(step), str(blk), "|", words(e, N + 8, 4), words(e, N + 8 + 0x10, 5), words(e, N + 8 + 0x24, 4), h(e.r32(N + 8 + 0x34)), h(e.r32(N + 8 + 0x38)), h(e.r32(N + 8 + 0x3C)),
                   "|", words(e, N2 + 8 + 0x10, 5), words(e, N2 + 8 + 0x24, 4), h(e.r32(N2 + 8 + 0x34)), h(e.r32(N2 + 8 + 0x38)), h(e.r32(N2 + 8 + 0x3C)),
                   "|", words(e, N3 + 8, 6), h(e.r32(O + 0x3D60))]
            out.append(" ".join(row))
    return out


def speakers(r):
    """`0xa08100` (decibels to linear, pow hooked) and the slew `0x8a8290` on an object at G."""
    out = []
    e = DEmu()

    def pw(x):
        y, b = x.st.pop(0), x.st.pop(0)
        x.st.insert(0, f32(b ** y))
    e.hook(0x757BB0, pw)
    for db in (-4.0, 0.0, -60.0, -7.0, -5.0, 60.0, -100.0, 100.0, 3.3, -17.25):
        e.call(0xA08100, args=[bits(f32(db))], ret_n=4)
        out.append("db %s %s" % (h(f32(db)), h(f32(e.st[0]))))
        e.st.pop(0)
    G = 0x22000000
    for q in range(12):
        e = DEmu()
        cur = [f32(r.choice([1.0, r.random() * 2, 0.0])) for _ in range(6)]
        tgt = [f32(r.choice([0.63, 0.0, 1.0, r.random() * 2])) for _ in range(6)]
        snap = r.random() < 0.3
        for k in range(6):
            e.wf(G + 0x100 + 4 * k, cur[k])
            e.wf(G + 0x118 + 4 * k, tgt[k])
        e.wb(G + 0x130, bytes([int(snap)]))
        rows = []
        for step in range(30):
            e.call(0x8A8290, ecx=G)
            rows.append(",".join(h(e.r32(G + 0x100 + 4 * k)) for k in range(6)))
        out.append("slew %d %d %s | %s | %s" % (q, int(snap), ",".join(h(v) for v in cur), ",".join(h(v) for v in tgt), " ".join(rows)))
    return out


def main():
    r = random.Random(11)
    rows = coefs(r) + node_seqs(r) + chain(r) + speakers(r)
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
