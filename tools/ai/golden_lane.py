"""Golden vectors for the lane geometry of the AI track, produced by the interpreter `tools/vehicle/emu.py` run on the executable bytes.

    golden_lane.py write   -> specs/data/ai-golden-lane.tsv
    golden_lane.py check   -> exit 1 when the file differs from what the interpreter produces now

Rows are `name in k=v ... => k=v ...` (hex f32 bit patterns for `f` keys, hex integers otherwise), as tools/ai/golden_control.py.
`rot`: `0x5010f0(out, quaternion, vector)` on node quaternions of the 18 tracks (x, y, z, w at node +0), vectors (1,0,0) and (0,0,1).
The interpreter file `tools/vehicle/emu.py` is shared and edited by other work: its state is recorded in `specs/data/ai-golden-lane.tsv` by the
output itself, so a drift in the interpreter shows up in `check`.
"""
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
import emu as _emu  # noqa: E402
from emu import Emu, bits, f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):  # shared interpreter, edited elsewhere: pin the unrounded transcendentals the Rust ports assume
    _emu.ROUND_TRANSCENDENTALS = False

OUT = os.path.join(ROOT, "specs/data/ai-golden-lane.tsv")
Q, V, O = 0x20000000, 0x20000100, 0x20000200


def hx(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)


def line(name, i, o):
    return "%s in %s => %s" % (name, " ".join("%s=%s" % (k, hx(v)) for k, v in i), " ".join("%s=%s" % (k, hx(v)) for k, v in o))


def node_quats():
    import levelark as la  # noqa: E402
    out = []
    for lv, subs in (("airport_test_03", "a"), ("docks", "abc"), ("downtown", "abc"), ("end_sequence", "a"), ("graveyard", "ab"), ("nem_downtown", "a"),
                     ("nem_graveyard", "ab"), ("nem_storm", "a"), ("nem_training", "a"), ("nem_warehouse", "a"), ("powerplant", "ab")):
        ark = la.level_arks(lv)["main"]
        for s in subs:
            d = ark.get(f"event/racing/tracklogic/{s}/track.lip")
            n = struct.unpack_from("<I", d, 24)[0]
            for i in range(n):
                out.append(struct.unpack_from("<4f", d, 0x24 + 0x50 * i))
    return out


def rot_rows(r):
    qs = node_quats()
    pitched = [q for q in qs if abs(q[0]) > 0.01]
    flat = [q for q in qs if abs(q[0]) <= 0.01]
    nonunit = [q for q in qs if abs(sum(x * x for x in q) - 1) > 0.01]
    pick = r.sample(flat, 25) + r.sample(pitched, 25) + r.sample(nonunit, 10)
    rows = []
    for q in pick:
        for v in ((1.0, 0.0, 0.0), (0.0, 0.0, 1.0)):
            e = Emu()
            for k, x in enumerate(q):
                e.wf(Q + 4 * k, x)
            for k, x in enumerate(v):
                e.wf(V + 4 * k, x)
            e.call(0x5010F0, args=[O, Q, V], limit=5000)
            rows.append(line("rot", [("fq%d" % k, q[k]) for k in range(4)] + [("fv%d" % k, v[k]) for k in range(3)], [("fr%d" % k, e.rf(O + 4 * k)) for k in range(3)]))
    return rows


TRACKS = (("nem_training", "a"), ("docks", "b"), ("graveyard", "a"), ("powerplant", "b"), ("airport_test_03", "a"))


def lips():
    import levelark as la  # noqa: E402
    out = {}
    for lv, s in TRACKS:
        out[f"{lv}_{s}"] = la.level_arks(lv)["main"].get(f"event/racing/tracklogic/{s}/track.lip")
    return out


def p3(e, a, v):
    for k in range(3):
        e.wf(a + 4 * k, v[k])


def lane_rows(r):
    import struct
    sys.path.insert(0, HERE)
    from lane_emu import LINKS, build, call_float  # noqa: E402
    rows = []
    for name, lip in lips().items():
        e0, g = build(lip)
        n, l, c = g.n, g.l, g.c
        for _ in range(30):
            li = r.randrange(l)
            lat, t = f32(r.uniform(-0.1, 1.1)), f32(r.uniform(-0.1, 1.1))
            dy = f32(r.uniform(-2, 2))
            e = e0
            # a point of the link: the exe's own bilinear patch gives it
            P = g.position(e, 0, li, lat, t)
            e.st = []
            e.call(0x4F3430, ecx=P, args=[0x4C000100], limit=20000)
            w = [e.rf(0x4C000100 + 4 * k) for k in range(3)]
            rows.append(line("world", [("tag", 0), ("link", li), ("flat", lat), ("falong", t)], [("fx", w[0]), ("fy", w[1]), ("fz", w[2])]).replace("world in", "world %s in" % name, 1))
            pt = [f32(w[0] + r.uniform(-3, 3)), f32(w[1] + dy), f32(w[2] + r.uniform(-3, 3))]
            p3(e, 0x4C000000, pt)
            e.st = []
            a = call_float(e, 0xA1BA70, g.link(li), [0x4C000000])
            lt = call_float(e, 0xA1BD40, g.link(li), [0x4C000000])
            rows.append(line("plane", [("link", li), ("fpx", pt[0]), ("fpy", pt[1]), ("fpz", pt[2])], [("falong", a), ("flat", lt)]).replace("plane in", "plane %s in" % name, 1))
            q = f32(r.uniform(-0.2, 1.2))
            ln = call_float(e, 0xA1BFD0, g.link(li), [q])
            rest = call_float(e, 0xA1D180, g.link(li), [q])
            rows.append(line("len", [("link", li), ("flat", q)], [("flen", ln), ("frest", rest)]).replace("len in", "len %s in" % name, 1))
            ni = r.randrange(n)
            outs = []
            for k, ea in enumerate((0xA1D6D0, 0xA1D760, 0xA1DB10)):
                e.st = []
                e.call(ea, ecx=g.node(ni), args=[0x4C000200], limit=20000)
                outs += [("fo%d%d" % (k, j), e.rf(0x4C000200 + 4 * j)) for j in range(3)]
            fr = call_float(e, 0xA1D880, g.node(ni))
            outs.append(("ffrac", fr))
            rows.append(line("node", [("node", ni)], outs).replace("node in", "node %s in" % name, 1))
            # offset_m and set_offset
            e.st = []
            om = call_float(e, 0xA1DF40, P)
            P2 = g.position(e, 1, li, lat, t)
            blend, off = f32(r.choice([1.0, 0.5, 0.3])), f32(r.uniform(-8, 8))
            e.st = []
            e.call(0xA1DE40, ecx=P2, args=[blend, off], limit=20000)
            rows.append(line("offset", [("link", li), ("flat", lat), ("falong", t), ("fblend", blend), ("foff", off)], [("fom", om), ("fnewlat", e.rf(P2 + 8))]).replace("offset in", "offset %s in" % name, 1))
        # advance along a route (0xa46740): sections chained by the first next section from the section of the link, closed or not
        secs = [struct.unpack_from("<13I", lip, 0x24 + n * 0x50 + l * 0x100 + 0x34 * i) for i in range(c)]
        for _ in range(40):
            li = r.randrange(l)
            sec = struct.unpack_from("<I", lip, 0x24 + n * 0x50 + 0x100 * li + 0xCC)[0]
            route = [sec]
            while True:
                nxt = secs[route[-1]][8:8 + (secs[route[-1]][3] >> 8 & 255)]
                if not nxt or nxt[0] in route:
                    break
                route.append(nxt[0])
            if r.random() < 0.3 and len(route) > 2:
                route = route[:r.randrange(2, len(route) + 1)]
            lat, t = f32(r.uniform(0.0, 1.0)), f32(r.uniform(0.0, 1.0))
            d = f32(r.choice([2.0, 10.0, 10.0, 25.0, 70.0, 300.0, 1500.0]))
            e = e0
            P = g.position(e, 2, li, lat, t, route)
            e.st = []
            e.call(0xA46740, ecx=P, args=[d], limit=2000000)
            out_link = (e.r32(P + 4) - LINKS) // 12
            ins = [("link", li), ("flat", lat), ("falong", t), ("fd", d), ("nroute", len(route))] + [("rt%d" % k, s_) for k, s_ in enumerate(route)]
            rows.append(line("adv", ins, [("olink", out_link), ("flat", e.rf(P + 8)), ("falong", e.rf(P + 0xC))]).replace("adv in", "adv %s in" % name, 1))
    return rows


def build():
    r = random.Random(31)
    return "\n".join(rot_rows(r) + lane_rows(r)) + "\n"


if __name__ == "__main__":
    data = build()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
