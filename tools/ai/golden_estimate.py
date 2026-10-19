"""Golden vectors for the powerplay target estimator 0x448fe0 and its callees, produced by the interpreter `tools/vehicle/emu.py` run on the
executable bytes over the AI track graph of real `.lip` files (`tools/ai/lane_emu.py`).

    golden_estimate.py write   -> specs/data/powerplay-golden-estimate.tsv
    golden_estimate.py check   -> exit 1 when the file differs from what the interpreter produces now

Rows are `name track in k=v ... => k=v ...` (hex f32 bit patterns for `f` keys, hex integers otherwise):
  norm   0x430d70   normalise a vector in place (zero length gives zero)
  cp     0x577440   parameter and closest point of a line to a point
  sph    0x4485f0   swept point against a sphere (esi = start, edi = sphere centre and radius)
  box    0x448a10   swept point against an oriented box (eax = start)
  adv    0x49be40   point after a travel time along the route links, at a lateral fraction of the track
  est    0x448fe0   the estimator: best zone of a candidate, the weight and the two outputs
The acos of 0x757e40 is replaced by the binary64 libm value, as in the other AI goldens.
Zone record of the candidate block (relative to the zone, at candidate + 0x74 + 0x60 k): +0 start, +4 end, +8 centre, +0x18 / +0x28 / +0x38 rows of
the rotation, +0x48 half extents, +0x58 box byte (0: sphere), +0x5c extra radius; the count word is at candidate + 0xc74.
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
import emu as _emu  # noqa: E402
from emu import bits, f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):
    _emu.ROUND_TRANSCENDENTALS = False
from lane_emu import LINKS, SEX, build, call_float  # noqa: E402

OUT = os.path.join(ROOT, "specs/data/powerplay-golden-estimate.tsv")
TRACKS = (("docks", "a"), ("downtown", "a"), ("graveyard", "a"), ("powerplant", "b"), ("nem_training", "a"))
M = 0x4C000000  # scratch: inputs and outputs
CAND = 0x4D000000
UNSET = 0xDEADBEEF


def hx(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)


def line(name, track, i, o):
    return "%s %s in %s => %s" % (name, track, " ".join("%s=%s" % (k, hx(v)) for k, v in i), " ".join("%s=%s" % (k, hx(v)) for k, v in o))


def p3(e, a, v):
    for k in range(3):
        e.wf(a + 4 * k, v[k])


def g3(e, a):
    return [e.rf(a + 4 * k) for k in range(3)]


def keys(prefix, v):
    return [("%s%d" % (prefix, k), v[k]) for k in range(len(v))]


def hook_acos(e):
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)


def world(e, g, li, lat, t, k=0):
    P = g.position(e, k, li, lat, t)
    e.st = []
    e.call(0x4F3430, ecx=P, args=[M + 0x800], limit=20000)
    return g3(e, M + 0x800)


def lip_nexts(lip, n, li):
    base = 0x24 + n * 0x50 + 0x100 * li
    cnt = lip[base + 0xF1]
    return list(struct.unpack_from("<%dI" % cnt, lip, base + 0xE0))


def ahead(lip, g, e, li, steps, r):
    """World point of a link `steps` links further along a random next chain, at a random lateral and along fraction."""
    for _ in range(steps):
        nx = lip_nexts(lip, g.n, li)
        if not nx:
            break
        li = r.choice(nx)
    return world(e, g, li, f32(r.uniform(0, 1)), f32(r.uniform(0, 1)))


def closed_sections(lip, g, e, r, li):
    """Closes a random part of the sections the next chains of link `li` reach (weight word 0 of the section extra set to 0.0), returns their indices."""
    secs, frontier, seen = [], [li], set()
    for _ in range(6):
        nxt = []
        for x in frontier:
            for y in lip_nexts(lip, g.n, x):
                if y not in seen:
                    seen.add(y)
                    nxt.append(y)
                    secs.append(struct.unpack_from("<I", lip, 0x24 + g.n * 0x50 + 0x100 * y + 0xCC)[0])
        frontier = nxt
    secs = sorted(set(secs))
    shut = sorted(r.sample(secs, min(len(secs), r.choice([0, 0, 1, 2, 3, 5])))) if secs else []
    for sct in shut:
        e.wf(SEX + 0x10 * sct, 0.0)
    return shut


def reopen(e, shut):
    for sct in shut:
        e.wf(SEX + 0x10 * sct, 1.0)


def scenario_pos(e, g, r, li):
    w = world(e, g, li, f32(r.uniform(-0.05, 1.05)), f32(r.uniform(-0.05, 1.05)))
    return [f32(w[0] + r.uniform(-2, 2)), f32(w[1] + r.uniform(-1, 1)), f32(w[2] + r.uniform(-2, 2))]


def basic_rows(r):
    rows = []
    e = _emu.Emu()
    for _ in range(60):
        v = [f32(r.choice([0.0, r.uniform(-50, 50), r.uniform(-1e-3, 1e-3)])) for _ in range(3)]
        p3(e, M, v)
        e.st = []
        e.call(0x430D70, ecx=M, limit=5000)
        rows.append(line("norm", "-", keys("fv", v), keys("fo", g3(e, M))))
    for _ in range(120):
        a, b, c = ([f32(r.uniform(-20, 20)) for _ in range(3)] for _ in range(3))
        if r.random() < 0.2:
            b = list(a)
        p3(e, M, a)
        p3(e, M + 0x10, b)
        p3(e, M + 0x20, c)
        e.wb(M + 0x30, bytes(16))
        e.st = []
        e.call(0x577440, args=[M, M + 0x10, M + 0x20, M + 0x30], limit=5000)
        rows.append(line("cp", "-", keys("fa", a) + keys("fb", b) + keys("fc", c), [("ft", e.st0)] + keys("fo", g3(e, M + 0x30))))
    return rows


def yaw_rot(r):
    a = r.uniform(0, 2 * math.pi)
    s, c = f32(math.sin(a)), f32(math.cos(a))
    rows = [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]]
    if r.random() < 0.3:
        t = r.uniform(-0.4, 0.4)
        st_, ct = f32(math.sin(t)), f32(math.cos(t))
        rows = [[c, 0.0, -s], [f32(s * st_), ct, f32(c * st_)], [f32(s * ct), f32(-st_), f32(c * ct)]]
    return rows


def sweep_rows(r):
    rows = []
    e = _emu.Emu()
    hook_acos(e)
    for _ in range(300):
        start = [f32(r.uniform(-30, 30)) for _ in range(3)]
        d = [f32(r.choice([0.0, r.uniform(-40, 40)])) for _ in range(3)]
        centre = [f32(start[k] + r.uniform(-25, 25)) for k in range(3)]
        rad = f32(r.choice([0.5, 2.0, 5.0, 12.0, 30.0]))
        p3(e, M, start)
        p3(e, M + 0x10, d)
        p3(e, M + 0x20, centre)
        e.wf(M + 0x2C, rad)
        e.w32(M + 0x40, UNSET)
        e.w32(M + 0x44, UNSET)
        e.regs["esi"], e.regs["edi"] = M, M + 0x20
        e.st = []
        e.call(0x4485F0, args=[M + 0x10, M + 0x40, M + 0x44], limit=20000)
        rows.append(line("sph", "-", keys("fs", start) + keys("fd", d) + keys("fc", centre) + [("frad", rad)],
                         [("ret", e.regs["eax"] & 0xFF), ("o0", e.r32(M + 0x40)), ("o1", e.r32(M + 0x44))]))
    for _ in range(500):
        start = [f32(r.uniform(-30, 30)) for _ in range(3)]
        d = [f32(r.choice([0.0, r.uniform(-60, 60)])) for _ in range(3)]
        centre = [f32(start[k] + r.uniform(-30, 30)) for k in range(3)]
        ext = [f32(r.choice([0.5, 2.0, 6.0, 15.0, 40.0])) for _ in range(3)]
        rot = yaw_rot(r)
        # box struct as 0x432920 builds it: centre, three rows at +0x10 / +0x20 / +0x30, half extents at +0x40
        p3(e, M, centre)
        for k in range(3):
            p3(e, M + 0x10 * (k + 1), rot[k])
        p3(e, M + 0x40, ext)
        p3(e, M + 0x80, start)
        p3(e, M + 0x90, d)
        e.w32(M + 0xA0, UNSET)
        e.w32(M + 0xB0, UNSET)
        e.regs["eax"] = M + 0x80
        e.st = []
        e.call(0x448A10, args=[M, M + 0x90, M + 0xA0, M + 0xB0], limit=50000)
        rows.append(line("box", "-", keys("fs", start) + keys("fd", d) + keys("fc", centre) + keys("fe", ext) + [("fr%d%d" % (a, b), rot[a][b]) for a in range(3) for b in range(3)],
                         [("ret", e.regs["eax"] & 0xFF), ("o0", e.r32(M + 0xA0)), ("o1", e.r32(M + 0xB0))]))
    for _ in range(200):
        ext = [f32(r.choice([1.0, 3.0, 8.0])) for _ in range(3)]
        centre = [f32(r.choice([-5.0, 0.0, 5.0])) for _ in range(3)]
        rot = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        ax = r.randrange(3)
        start = list(centre)
        start[ax] = f32(centre[ax] + r.choice([-1, 1]) * ext[ax])
        for k in range(3):
            if k != ax:
                start[k] = f32(centre[k] + r.choice([-1, 1]) * r.choice([0.0, ext[k] * 0.5, ext[k] * 2.0]))
        d = [f32(r.choice([0.0, -3.0, 3.0, 12.0, -12.0])) for _ in range(3)]
        p3(e, M, centre)
        for k in range(3):
            p3(e, M + 0x10 * (k + 1), rot[k])
        p3(e, M + 0x40, ext)
        p3(e, M + 0x80, start)
        p3(e, M + 0x90, d)
        e.w32(M + 0xA0, UNSET)
        e.w32(M + 0xB0, UNSET)
        e.regs["eax"] = M + 0x80
        e.st = []
        e.call(0x448A10, args=[M, M + 0x90, M + 0xA0, M + 0xB0], limit=50000)
        rows.append(line("box", "-", keys("fs", start) + keys("fd", d) + keys("fc", centre) + keys("fe", ext) + [("fr%d%d" % (a, b), rot[a][b]) for a in range(3) for b in range(3)],
                         [("ret", e.regs["eax"] & 0xFF), ("o0", e.r32(M + 0xA0)), ("o1", e.r32(M + 0xB0))]))
    return rows


def route_rows(r):
    rows = []
    for name, lip in lips().items():
        e, g = build(lip)
        hook_acos(e)
        n, l = g.n, g.l
        for _ in range(80):
            li = r.randrange(l)
            pos = scenario_pos(e, g, r, li)
            lat = f32(r.choice([0.0, 0.5, 1.0, r.uniform(-0.2, 1.2)]))
            t = f32(r.choice([0.0, 0.01, 0.5, 2.0, 6.0, 15.0]))
            v = f32(r.choice([0.0, 5.0, 20.0, 45.0, 90.0]))
            vt = f32(r.choice([0.0, 20.0, 45.0, 90.0, 140.0]))
            c = r.choice([(70.0, 120.0, 70.0, 120.0), (0.1, 0.3, 120.0, 70.0), (0.0, 1.0, 100.0, 40.0), (0.2, 0.2, 90.0, 30.0)])
            shut = closed_sections(lip, g, e, r, li)
            p3(e, M, pos)
            e.wb(M + 0x20, bytes(16))
            e.w32(M + 0x40, UNSET)
            e.regs["eax"] = 0
            e.st = []
            e.call(0x49BE40, args=[M, g.link(li), lat, t, v, vt, c[0], c[1], c[2], c[3], M + 0x20, M + 0x40], limit=400000)
            out = g3(e, M + 0x20)
            ol = e.r32(M + 0x40)
            reopen(e, shut)
            rows.append(line("adv", name, [("link", li)] + keys("fp", pos) + [("flat", lat), ("ft", t), ("fv", v), ("fvt", vt)] + keys("fc", list(c)) + [("ncl", len(shut))] + [("cl%d" % k, x) for k, x in enumerate(shut)],
                             keys("fo", out) + [("olink", (ol - LINKS) // 12 if ol else 0xFFFFFFFF)]))
    return rows


def est_rows(r):
    rows = []
    for name, lip in lips().items():
        e, g = build(lip)
        hook_acos(e)
        n, l = g.n, g.l
        for k in range(90):
            li = r.randrange(l)
            pos = scenario_pos(e, g, r, li)
            cnt = r.choice([0, 1, 1, 2, 3, 5])
            e.wb(CAND, bytes(0xD00))
            e.w32(CAND + 0xC74, cnt)
            zones = []
            for z in range(cnt):
                zb = CAND + 0x74 + 0x60 * z
                ts = f32(r.choice([0.0, 0.5, 1.5, 3.0, 6.0]))
                te = f32(ts + r.choice([0.5, 1.0, 3.0, 8.0]))
                c = ahead(lip, g, e, li, r.choice([0, 1, 2, 4, 8, 14]), r) if r.random() < 0.85 else [f32(p + r.uniform(-300, 300)) for p in pos]
                rot = yaw_rot(r)
                ext = [f32(r.choice([-1, 1]) * r.choice([1.0, 4.0, 10.0, 25.0])) for _ in range(3)]
                isbox = r.choice([0, 1, 1])
                rad = f32(r.choice([0.0, 0.0, 3.0, 8.0]))
                e.wf(zb, ts)
                e.wf(zb + 4, te)
                p3(e, zb + 8, c)
                for j in range(3):
                    p3(e, zb + 0x18 + 0x10 * j, rot[j])
                p3(e, zb + 0x48, ext)
                e.wb(zb + 0x58, bytes([isbox]))
                e.wf(zb + 0x5C, rad)
                zones.append((ts, te, c, rot, ext, isbox, rad))
            speed = f32(r.choice([0.0, 8.0, 30.0, 60.0, 95.0]))
            a4 = f32(r.choice([0.0, 25.0, 60.0, 100.0]))
            a5 = f32(r.choice([0.0, 0.0, 0.5, 3.0]))
            open_ = r.random() < 0.3
            shut = closed_sections(lip, g, e, r, li)
            p3(e, M, pos)
            nul8, nul9 = r.random() < 0.15, r.random() < 0.15
            e.w32(M + 0x40, UNSET)
            e.w32(M + 0x44, UNSET)
            e.st = []
            e.call(0x448FE0, args=[M, g.link(li), speed, a4, a5, CAND, 0, 0 if nul8 else M + 0x40, 0 if nul9 else M + 0x44], limit=2000000)
            ret = e.regs["eax"] & 0xFFFFFFFF
            reopen(e, shut)
            ins = [("ncl", len(shut))] + [("cl%d" % k, x) for k, x in enumerate(shut)] + [("link", li)] + keys("fp", pos) + [("fspeed", speed), ("fa4", a4), ("fa5", a5), ("n8", int(nul8)), ("n9", int(nul9)), ("count", cnt)]
            for z, (ts, te, c, rot, ext, isbox, rad) in enumerate(zones):
                ins += [("fts%d" % z, ts), ("fte%d" % z, te)] + keys("fc%d_" % z, c) + [("fr%d_%d%d" % (z, a, b), rot[a][b]) for a in range(3) for b in range(3)]
                ins += keys("fe%d_" % z, ext) + [("box%d" % z, isbox), ("frad%d" % z, rad)]
            rows.append(line("est", name, ins, [("ret", ret), ("o8", e.r32(M + 0x40)), ("o9", e.r32(M + 0x44))]))
    return rows


_L = {}


def lips():
    if not _L:
        import levelark as la  # noqa: E402
        for lv, s in TRACKS:
            _L[f"{lv}_{s}"] = la.level_arks(lv)["main"].get(f"event/racing/tracklogic/{s}/track.lip")
    return _L


def build_all():
    r = random.Random(77)
    return "\n".join(basic_rows(r) + sweep_rows(r) + route_rows(r) + est_rows(r)) + "\n"


if __name__ == "__main__":
    data = build_all()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
