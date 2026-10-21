"""Golden vectors for the curvature of the lane ahead of a respot point (docs/51 section 6.19), produced by the interpreter `tools/vehicle/emu.py` run on the executable
bytes over the object graph of real `.lip` files (`lane_emu.build`).

    golden_curvature.py write   -> specs/data/ai-golden-curvature.tsv
    golden_curvature.py check   -> exit 1 when the file differs from what the interpreter produces now

`tan`   0xa1c650 (the derivative of the Hermite centre line of a link at a fraction).
`walk`  0xa1c780 (the link and fraction a distance on, the successor with the straightest tangent at a fork; `olink` is ffffffff where the exe returns null).
`curv`  0x439210 (through 0x49ca80): the weighted angles between the tangents at the point and 10, 50 and 100 m on, with the tweaks of the file (cells `0xd6afcc..0xd6afe0`).
`proj`  0xa1d460 (the fraction of the projection of a point on a segment).
`aisp`  0x439400 for a car that is not a human, with no lead racer (the vehicle input holds -1 at `+0x20`): the node's `Respot Speed Overwrite`, else word 1 of its extra, else the
        car's top speed (`0x8bc120` hooked), then the smaller of that and the curve `0xd6b070` at the curvature of the lane at the point.
Rows are `name track in k=v ... => k=v ...` as tools/ai/golden_respot.py.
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
from emu import Halt, f32  # noqa: E402
from golden_lane import TRACKS, line, lips  # noqa: E402
from lane_emu import LINKS, build  # noqa: E402

OUT = os.path.join(ROOT, "specs/data/ai-golden-curvature.tsv")
NONE = 0xFFFFFFFF
FRAC, PT, VEC, CUR, VI, VEH, FLAG, THIS = 0x50030000, 0x50030100, 0x50030200, 0xD6B070, 0x50050000, 0x50051000, 0x50052000, 0x50053000
CURVE = [30.0, 27.0, 23.0, 19.0, 13.0, 9.0, 6.0, 4.0, 3.0, 3.0]
CELLS = (0xD6AFCC, 0xD6AFD4, 0xD6AFDC, 0xD6AFD0, 0xD6AFD8, 0xD6AFE0)  # distance 0..2, weight 0..2


def setup(e, dist, weight):
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)
    for a, v in zip(CELLS, list(dist) + list(weight)):
        e.wf(a, v)
    e.wb(0xD6AFC9, b"\x00")


def curve(e, samples, xmax, scale):
    n = len(samples)
    e.w32(CUR + 8, n)
    e.w32(CUR + 0xC, CUR + 0x20)
    for k, v in enumerate(samples):
        e.wf(CUR + 0x20 + 4 * k, v)
    step = f32(xmax / (n - 1))
    e.wf(CUR + 0x10, xmax)
    e.wf(CUR + 0x14, step)
    e.wf(CUR + 0x18, f32(1.0 / step))
    e.wf(CUR + 0x1C, scale)


def idx(p):
    return NONE if p == 0 else (p - LINKS) // 12


def rows_for(name, lip, r, n):
    e, g = build(lip)
    rows = []
    for _ in range(n):
        li = r.randrange(g.l)
        t = f32(r.choice([0.0, 1.0, r.random(), r.random()]))
        dist = [f32(r.choice([10.0, 10.0, r.uniform(1, 30)])), f32(r.choice([50.0, 50.0, r.uniform(31, 80)])), f32(r.choice([100.0, 100.0, r.uniform(81, 200)]))]
        weight = [f32(r.choice([0.5, r.random()])), f32(r.choice([0.3, r.random()])), f32(r.choice([0.2, r.random()]))]
        setup(e, dist, weight)
        try:
            e.st = []
            e.call(0xA1C650, ecx=g.link(li), args=[VEC, t], limit=20000)
            tx, tz = e.rf(VEC), e.rf(VEC + 4)
            rows.append(line("tan " + name, [("ilink", li), ("ft", t)], [("fx", tx), ("fz", tz)]))
            d = f32(r.choice([r.uniform(0, 30), r.uniform(0, 150)]))
            e.wf(FRAC, t)
            e.st = []
            e.call(0xA1C780, ecx=g.link(li), args=[FRAC, d, 0], limit=400000)
            got = idx(e.regs["eax"])
            rows.append(line("walk " + name, [("ilink", li), ("ft", t), ("fd", d)], [("olink", got), ("ft2", e.rf(FRAC) if got != NONE else 0.0)]))
            e.st = []
            e.call(0x439210, args=[g.link(li), t], limit=2_000_000)
            rows.append(line("curv " + name, [("ilink", li), ("ft", t)] + [("fd%d" % k, dist[k]) for k in range(3)] + [("fw%d" % k, weight[k]) for k in range(3)], [("fc", e.st0)]))
            a = [f32(r.uniform(-50, 50)) for _ in range(3)]
            b = [f32(a[k] + r.uniform(-30, 30)) for k in range(3)]
            p = [f32(a[k] + r.uniform(-30, 30)) for k in range(3)]
            for k in range(3):
                e.wf(PT + 4 * k, a[k])
                e.wf(PT + 0x10 + 4 * k, b[k])
                e.wf(PT + 0x20 + 4 * k, p[k])
            e.st = []
            e.call(0xA1D460, args=[PT, PT + 0x10, PT + 0x20, PT + 0x30], limit=2000)
            rows.append(line("proj " + name, [("fa%d" % k, a[k]) for k in range(3)] + [("fb%d" % k, b[k]) for k in range(3)] + [("fp%d" % k, p[k]) for k in range(3)], [("ft", e.st0)]))
            top = f32(r.choice([100.0, r.uniform(40, 160)]))
            samples = [f32(x * r.choice([1.0, r.uniform(0.3, 1.5)])) for x in CURVE]
            curve(e, samples, 1.0, 1.0)
            node = struct.unpack_from("<3f", lip, 0x24 + 0x50 * struct.unpack_from("<I", lip, 0x24 + 0x50 * g.n + 0x100 * li)[0] + 0x10)
            pt = [f32(node[k] + r.uniform(-3, 3)) for k in range(3)]
            e.hook(0x8BC120, lambda m, v=top: m.fpush(v), pops=0)
            e.w32(VI + 4, VEH)
            e.w32(VI + 0x20, 0xFFFFFFFF)
            e.wb(VI + 0x41, b"\x00")
            e.st = []
            e.call(0x439400, ecx=THIS, args=[g.link(li), pt[0], pt[1], pt[2], 0.0, VI, 0, FLAG], limit=2_000_000)
            rows.append(line("aisp " + name, [("ilink", li), ("ftop", top)] + [("fd%d" % k, dist[k]) for k in range(3)] + [("fw%d" % k, weight[k]) for k in range(3)] + [("fp%d" % k, pt[k]) for k in range(3)] + [("fs%d" % k, samples[k]) for k in range(10)], [("fspeed", e.st0)]))
        except (Halt, NotImplementedError):
            continue
    return rows


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    r = random.Random(38)
    text = ""
    for name, lip in lips().items():
        text += "\n".join(rows_for(name, lip, r, 90)) + "\n"
    if mode == "write":
        open(OUT, "w").write(text)
        print("wrote", OUT, text.count("\n"))
    else:
        same = os.path.exists(OUT) and open(OUT).read() == text
        print("ok" if same else "DIFFERS")
        sys.exit(0 if same else 1)


main()
