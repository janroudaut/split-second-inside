"""Golden vectors for the car locator of the AI route planner, run by the interpreter on the executable bytes over the object graph of real `.lip` files.

    golden_locate.py write   -> specs/data/ai-golden-locate.tsv
    golden_locate.py check   -> exit 1 when the file differs from what the interpreter produces now

`dist`   0xa1cd30 (squared distance of a point to a link: 0 inside the quad, centre-line offset when the along coordinate is inside, end node otherwise);
`search` 0xa1aab0 (candidates of the box tree, section test, nearest by 3D distance to the link patch, split at a vertical gap of `vgap`);
`global` 0xa1a1a0 (linear scan of every link, early exit under 1e-6);
The box tree below the track object is not rebuilt: the hook of the collector 0xa1a760 appends, in link index order, the links whose box overlaps the cube
of half-size `r` around the point, which is what the tree traversal (`0x577700` on the node boxes, whose leaves are the link boxes) selects.
"""
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
import emu as _emu  # noqa: E402
from emu import f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):
    _emu.ROUND_TRANSCENDENTALS = False
from golden_lane import TRACKS, hx, line, lips  # noqa: E402
from lane_emu import LINKS, LREC, build, call_float  # noqa: E402

OUT_TSV = os.path.join(ROOT, "specs/data/ai-golden-locate.tsv")
TR, ARR, LIST, PT, RES = 0x4D000000, 0x4D100000, 0x4D200000, 0x4C000000, 0x4C000400


def f32add(a, b):
    return f32(a + b)


def setup(lip):
    e, g = build(lip)
    l = g.l
    e.w32(TR + 0x14, l)
    e.w32(TR + 0x18, ARR)
    e.w32(TR + 0x34, 1)
    for i in range(l):
        e.w32(ARR + 4 * i, g.link(i))

    def collect(m):
        q, lst = m.arg(0), m.arg(1)
        cx, cy, cz, r = (m.rf(q + 4 * k) for k in range(4))
        hit = []
        for i in range(l):
            b = [m.rf(LREC + 0x100 * i + 8 + 4 * k) for k in range(3)] + [m.rf(LREC + 0x100 * i + 0x18 + 4 * k) for k in range(3)]
            ok = True
            for ax in range(3):
                c = (cx, cy, cz)[ax]
                if b[ax] >= f32add(c, r) or f32(c - r) > b[3 + ax]:
                    ok = False
            if ok:
                hit.append(i)
        end = lst + 4
        prev = 0
        for n, i in enumerate(hit):
            node = LIST + 12 * n
            m.w32(node, end if n == len(hit) - 1 else node + 12)
            m.w32(node + 4, prev)
            m.w32(node + 8, g.link(i))
            prev = node
        m.w32(lst, LIST if hit else end)
        m.w32(lst + 4, 0)
    e.hook(0xA1A760, collect, pops=8)
    e.hook(0xA2C790, lambda m: None, pops=12)
    return e, g


def p3(e, a, v):
    for k in range(3):
        e.wf(a + 4 * k, v[k])


def idx(e, ptr):
    return 0xFFFFFFFF if ptr == 0 else (ptr - LINKS) // 12


def rows_for(name, lip, r, n):
    e, g = setup(lip)
    out = []
    for _ in range(n):
        li = r.randrange(g.l)
        lat, t = f32(r.uniform(-0.3, 1.3)), f32(r.uniform(-0.3, 1.3))
        P = g.position(e, 0, li, lat, t)
        e.st = []
        e.call(0x4F3430, ecx=P, args=[RES], limit=20000)
        w = [e.rf(RES + 4 * k) for k in range(3)]
        spread = r.choice([0.5, 3.0, 8.0, 20.0])
        pt = [f32(w[0] + r.uniform(-spread, spread)), f32(w[1] + r.choice([r.uniform(-0.8, 0.8), r.uniform(-4, 4), 0.0])), f32(w[2] + r.uniform(-spread, spread))]
        p3(e, PT, pt)
        tag = [("fpx", pt[0]), ("fpy", pt[1]), ("fpz", pt[2])]
        lj = r.randrange(g.l) if r.random() < 0.5 else li
        e.st = []
        d = call_float(e, 0xA1CD30, g.link(lj), [PT])
        out.append(line("dist", [("link", lj)] + tag, [("fd", d)]).replace("dist in", "dist %s in" % name, 1))
        radius, vgap, flag = f32(r.choice([10.0, 10.0, 4.0, 30.0])), f32(r.choice([1.5, 1.5, 0.5, 3.0])), r.choice([1, 1, 0])
        e.w32(RES + 0x20, 0)
        e.w32(RES + 0x24, 0)
        e.st = []
        e.call(0xA1AAB0, ecx=TR, args=[PT, radius, RES + 0x20, RES + 0x24, vgap, flag], limit=3000000)
        out.append(line("search", [("fr", radius), ("fvgap", vgap), ("flag", flag)] + tag, [("near", idx(e, e.r32(RES + 0x20))), ("far", idx(e, e.r32(RES + 0x24)))]).replace("search in", "search %s in" % name, 1))
        e.w32(RES + 0x28, 0)
        e.st = []
        e.call(0xA1A1A0, ecx=TR, args=[PT, RES + 0x28, 0, 0], limit=3000000)
        out.append(line("global", tag, [("link", idx(e, e.r32(RES + 0x28))), ("fd", e.st0)]).replace("global in", "global %s in" % name, 1))
    return out


def desired_rows(name, lip, r, n):
    """`desired`: 0x528570, the offset from the racing line the context wants (ctx+0x6c), for a planner position set in memory."""
    from planner_emu import CTX, PL, build_env
    e, g, env = build_env(lip)
    out = []
    for _ in range(n):
        li = r.randrange(g.l)
        lat, t = f32(r.uniform(-0.2, 1.2)), f32(r.uniform(0.0, 1.0))
        sec = struct.unpack_from("<I", lip, 0x24 + g.n * 0x50 + 0x100 * li + 0xCC)[0]
        e.w32(PL + 0x10, 1)
        e.w32(PL + 0x20, g.section(sec))
        e.wb(PL + 0x50, bytes([1, 0, 0, 0]))
        e.w32(PL + 0x54, g.link(li))
        e.wf(PL + 0x58, lat)
        e.wf(PL + 0x5C, t)
        e.st = []
        e.call(0x528570, ecx=CTX, args=[CAR_STUB, CAR_STUB + 0x400], limit=200000)
        out.append(line("desired", [("link", li), ("flat", lat), ("falong", t)], [("fd", e.rf(CTX + 0x6C))]).replace("desired in", "desired %s in" % name, 1))
    return out


CAR_STUB = 0x4E800000


def build_rows():
    r = random.Random(52)
    rows = []
    for name, lip in lips().items():
        rows += rows_for(name, lip, r, int(os.environ.get("ROWS", "60")))
    r2 = random.Random(53)
    for name, lip in lips().items():
        rows += desired_rows(name, lip, r2, 60)
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build_rows()
    if sys.argv[1:] == ["write"]:
        open(OUT_TSV, "w").write(data)
        print("wrote", OUT_TSV, len(data.splitlines()), "rows")
    elif sys.argv[1:] == ["show"]:
        print(data[:3000])
    else:
        sys.exit(0 if open(OUT_TSV).read() == data else 1)
