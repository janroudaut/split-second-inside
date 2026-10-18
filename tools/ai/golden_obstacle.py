"""Golden vectors for the obstacle code of the AI follower, run by the interpreter on the executable bytes (never the game).

    golden_obstacle.py write   -> specs/data/ai-golden-obstacle.tsv
    golden_obstacle.py check   -> exit 1 when the file differs from what the interpreter produces now

Leaf rows (plain memory): `sweep` 0x578450 (segment against an oriented box), `cell` 0x528cb0, `pass` 0x528d10, `lanes` 0x5292e0, `cand` 0x520cb0,
`pick` 0x520b50 (the players ahead). Rows on real tracks: `locate` 0xa1a860 (the link under a point), `near` 0x4bd680 (bodies within 100 m) with
`recs` 0x529530 (their boxes), `grid` 0x529000, and `obst`: four updates of the follower 0x522510 with every obstacle function running
(0x520f20, 0x520a30, 0x528cb0, 0x521c50): bodies, rivals and car move between the updates, some updates have no neighbour.

The exe's calls into the physics engine are replaced by what they return: the shape's `getAabb` (vtable slot 0x1c) answers the local box of the body, the
box tree collector `0xa1a6c0` answers the links whose box holds the point (link index order), the weak references of the AI players resolve (0x51a250).
"""
import math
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
from emu import Emu, bits, f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):
    _emu.ROUND_TRANSCENDENTALS = False
from golden_follow import CAR, CP, CTX, FOL, LREC as FLREC, MGR, OUT, OWNER, PCI, ROUTE, START, STATE, p3  # noqa: E402
from golden_lane import hx, line  # noqa: E402
from lane_emu import LINKS, LREC, build  # noqa: E402

OUT_TSV = os.path.join(ROOT, "specs/data/ai-golden-obstacle.tsv")
TRACKS = (("nem_training", "a"), ("graveyard", "a"), ("docks", "b"), ("powerplant", "b"))
STEPS = 4
BOX, PT, DL, GRID, RECS, LST, OUTL = 0x60000000, 0x60000100, 0x60000110, 0x60100000, 0x60200000, 0x60300000, 0x60400000
VEHS, BODIES, SHAPES, VT, FAKE = 0x61000000, 0x62000000, 0x63000000, 0x64000000, 0x65000000
BBS, BBARR, BBX = 0x66000000, 0x66100000, 0x66200000
REG, VTR, REL = 0x66300000, 0x66400000, 0x66500000
TR, LIST = 0x4D000000, 0x4D200000
SCR = STATE + 0x200
AABB = {}


def f(r, a, b):
    return f32(r.uniform(a, b))


def leaf():
    e = Emu()
    e.hook(0x7D8120, lambda m: None, pops=0)
    return e


# --------------------------------------------------------------------------------------------------------------------- leaf rows
def rot_cols(r, yaw_only=False):
    """Three orthonormal columns (binary32) of a random rotation."""
    yaw = r.uniform(-math.pi, math.pi)
    pitch = 0.0 if yaw_only else r.uniform(-0.3, 0.3)
    roll = 0.0 if yaw_only else r.uniform(-0.3, 0.3)
    cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pitch), math.sin(pitch), math.cos(roll), math.sin(roll)
    m = [[cy * cr + sy * sp * sr, sr * cp, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cr * cp, sr * sy + cy * sp * cr], [sy * cp, -sp, cy * cp]]
    return [[f32(m[k][j]) for j in range(3)] for k in range(3)]


def write_box(e, base, center, axes, half):
    p3(e, base, center)
    for k in range(3):
        p3(e, base + 0x10 * (k + 1), axes[k])
    p3(e, base + 0x40, half)


def sweep_rows(r, n):
    out = []
    for _ in range(n):
        e = leaf()
        center = [f(r, -50, 50), f(r, -5, 5), f(r, -50, 50)]
        axes = rot_cols(r, r.random() < 0.5)
        half = [f(r, 0.5, 2.0), f(r, 0.5, 1.5), f(r, 1.5, 4.0)]
        write_box(e, BOX, center, axes, half)
        mode = r.random()
        # a point at a random place around the box and a segment of about 10 m, aimed at the box or not
        off = [f(r, -12, 12), f(r, -4, 4), f(r, -12, 12)]
        p = [f32(center[k] + off[k]) for k in range(3)]
        if mode < 0.1:
            p = [f32(center[k] + f(r, -0.3, 0.3)) for k in range(3)]
        d = [f32(-off[k] * f(r, 0.0, 2.0) + f(r, -1.0, 1.0)) for k in range(3)] if mode < 0.8 else [f(r, -10, 10), f(r, -2, 2), f(r, -10, 10)]
        if r.random() < 0.05:
            d = [0.0, 0.0, 0.0]
        p3(e, PT, p)
        p3(e, DL, d)
        e.st = []
        e.call(0x578450, args=[BOX, PT, DL], limit=20000)
        i = [("fc%d" % k, center[k]) for k in range(3)] + [("fa%d%d" % (k, j), axes[k][j]) for k in range(3) for j in range(3)] + [("fh%d" % k, half[k]) for k in range(3)]
        i += [("fp%d" % k, p[k]) for k in range(3)] + [("fd%d" % k, d[k]) for k in range(3)]
        out.append(line("sweep", i, [("ft", e.st0)]))
    return out


def fill_grid(e, r, ids_blobs):
    """Cells of a grid at GRID from blobs `(id, row0, row1, col0, col1)`; record k at RECS + 0x60 k holds its id at +0x50."""
    e.wb(GRID, bytes(0x720))
    for k, (ident, r0, r1, c0, c1) in enumerate(ids_blobs):
        e.w32(RECS + 0x60 * k + 0x50, ident)
    cells = [0] * 150
    for k, (ident, r0, r1, c0, c1) in enumerate(ids_blobs):
        for row in range(r0, r1 + 1):
            for col in range(c0, c1 + 1):
                if cells[row * 15 + col] == 0:
                    cells[row * 15 + col] = k + 1
    for i, k in enumerate(cells):
        e.w32(GRID + 12 * i, RECS + 0x60 * (k - 1) if k else 0)
    return cells


def random_blobs(r):
    blobs = []
    for k in range(r.choice([1, 1, 2, 3, 4])):
        r0 = r.randrange(10)
        c0 = r.randrange(15)
        blobs.append((0x1000 + k, r0, min(9, r0 + r.randrange(4)), c0, min(14, c0 + r.randrange(6))))
    if r.random() < 0.1:
        blobs.append((0x2000, 0, 9, 0, 14))
    return blobs


def grid_rows(r, n):
    out = []
    for _ in range(n):
        e = leaf()
        blobs = random_blobs(r)
        cells = fill_grid(e, r, blobs)
        full = int(all(cells)) if r.random() < 0.7 else r.randrange(2)
        e.wb(GRID + 0x708, bytes([full]))
        gi = [("full", full)] + [("c%d" % i, (e.r32(e.r32(GRID + 12 * i) + 0x50) if e.r32(GRID + 12 * i) else 0)) for i in range(150)]
        along, lat = f(r, -5, 110), f(r, -0.3, 1.3)
        e.st = []
        e.call(0x528CB0, ecx=GRID, args=[along, lat], limit=2000)
        ptr = e.eax
        out.append(line("cell", gi + [("falong", along), ("flat", lat)], [("id", e.r32(ptr + 0x50) if ptr else 0)]))
        b = r.choice(blobs)
        k = blobs.index(b)
        mode = r.randrange(2)
        e.st = []
        e.call(0x528D10, ecx=GRID, args=[RECS + 0x60 * k, mode], limit=20000)
        out.append(line("pass", gi + [("target", b[0]), ("mode", mode)], [("fres", e.st0)]))
        e.w32(OUTL, 7)
        e.st = []
        e.call(0x5292E0, ecx=GRID, args=[OUTL], limit=20000)
        cnt = e.r32(OUTL)
        out.append(line("lanes", gi, [("n", cnt)] + [("fl%d" % j, e.rf(OUTL + 0x10 + 4 * j)) for j in range(cnt)]))
    return out


def cand_rows(r, n):
    out = []
    for _ in range(n):
        e = leaf()
        desired = f(r, -6, 6)
        vals = [f(r, -8, 8) for _ in range(r.randrange(0, 5))]
        # the list as built by successive inserts
        e.w32(OUTL, 0)
        e.st = []
        for v in vals:
            e.call(0x520CB0, ecx=0, args=[v, desired, OUTL], limit=5000)
        cnt = e.r32(OUTL)
        x = f(r, -8, 8)
        e.st = []
        e.call(0x520CB0, ecx=0, args=[x, desired, OUTL], limit=5000)
        out.append(line("cand", [("fdesired", desired), ("n", len(vals))] + [("fv%d" % j, vals[j]) for j in range(len(vals))] + [("fx", x)],
                        [("n2", e.r32(OUTL))] + [("fo%d" % j, e.rf(OUTL + 0x10 + 4 * j)) for j in range(e.r32(OUTL))]))
    return out


def pick_rows(r, n):
    """0x520b50 over players built in memory: progress at +0x70, the car's own at +0x1608; `owner+0x1c` is the index."""
    out = []
    for _ in range(n):
        e = leaf()
        e.w32(0xD72810, 3)
        e.wf(0xD72814, 25.0)
        own = r.randrange(0, 9)
        travelled = f(r, 0, 500)
        spread = r.choice([15, 40, 80, 150])
        players = []
        for k in range(8):
            if r.random() < 0.08:
                players.append(None)
                continue
            players.append(f32(travelled + r.uniform(-spread, spread * 1.5)))
        # players array of 8 pointers; the owner index limits the scan as `[owner+0x1c]`
        arr = BBARR
        for k, pr in enumerate(players):
            if pr is None:
                e.w32(arr + 4 * k, 0)
            else:
                e.w32(arr + 4 * k, BBS + 0x100 * k)
                e.wf(BBS + 0x100 * k + 0x70, pr)
        e.w32(CAR + 0x1608, bits(travelled))
        e.w32(FOL + 4, CTX)
        e.w32(CTX + 4, OWNER)
        e.w32(OWNER + 0x1C, own)
        e.w32(OUTL, 99)
        e.st = []
        e.call(0x520B50, ecx=FOL, args=[CAR, arr, OUTL], limit=20000)
        cnt = e.r32(OUTL)
        i = [("own", own), ("ftrav", travelled)] + [("fp%d" % k, pr if pr is not None else 0.0) for k, pr in enumerate(players)] + [("np%d" % k, int(pr is not None)) for k, pr in enumerate(players)]
        out.append(line("pick", i, [("n", cnt)] + [("o%d" % j, e.r32(OUTL + 0x10 + 4 * j)) for j in range(cnt)]))
    return out


# --------------------------------------------------------------------------------------------------------------------- track environment
def setup(lip):
    e, g = build(lip)
    l = g.l
    e.w32(TR + 0x14, l)
    e.w32(TR + 0x18, 0x4D100000)
    e.w32(TR + 0x34, 1)
    for i in range(l):
        e.w32(0x4D100000 + 4 * i, g.link(i))

    def collect_point(m):
        q, lst = m.arg(0), m.arg(1)
        pt = [m.rf(q + 4 * k) for k in range(3)]
        hit = []
        for i in range(l):
            b = [m.rf(LREC + 0x100 * i + 8 + 4 * k) for k in range(3)] + [m.rf(LREC + 0x100 * i + 0x18 + 4 * k) for k in range(3)]
            if all(not (b[k] > pt[k]) and not (pt[k] > b[3 + k]) for k in range(3)):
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
        m.regs["eax"] = 1
    e.hook(0xA1A6C0, collect_point, pops=8)
    e.hook(0xA2C790, lambda m: None, pops=12)

    def memcpy(m):
        d, s_, n = m.arg(0), m.arg(1), m.arg(2)
        m.wb(d, m.rb(s_, n))
        m.regs["eax"] = d
    e.hook(0x7577C0, memcpy, pops=0)
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)
    e.hook(0x791A10, lambda m: m.fpush(m.rf(START)), pops=0)
    e.hook(0x791BE0, lambda m: m.regs.__setitem__("eax", m.r32(START + 4)), pops=0)
    e.hook(0x7D8120, lambda m: None, pops=0)
    e.hook(0x756F90, lambda m: m.regs.__setitem__("esp", m.regs["esp"] - m.regs["eax"]), pops=0)

    def weak(m):
        this, a, b, c = m.regs["ecx"], m.arg(0), m.arg(1), m.arg(2)
        m.w32(this, a)
        m.w32(this + 4, b)
        m.w32(this + 8, c)
        m.regs["eax"] = this
    e.hook(0x51A250, weak, pops=12)

    def get_aabb(m):
        lo, hi = AABB[m.regs["ecx"]]
        out = m.arg(2)
        for k in range(3):
            m.wf(out + 4 * k, lo[k])
            m.wf(out + 0x10 + 4 * k, hi[k])
        m.wf(out + 0xC, 0.0)
        m.wf(out + 0x1C, 0.0)
    e.hook(FAKE, get_aabb, pops=12)
    e.w32(VT + 0x1C, FAKE)
    e.hook(REL, lambda m: None, pops=8)
    e.w32(REG, VTR)
    e.w32(VTR + 0x20, REL)
    e.call(0x51F4E0, ecx=0xD726A0, limit=200000)
    return e, g


def place_body(e, k, pos, cols, lo, hi):
    b = BODIES + k * 0x200
    sh = SHAPES + 0x20 * k
    e.w32(b + 0x10, sh)
    e.w32(sh, VT)
    for c in range(3):
        p3(e, b + 0xE0 + 0x10 * c, cols[c])
    p3(e, b + 0x110, pos)
    AABB[sh] = (lo, hi)
    return b


def route_of(lip, g, r, li):
    n, l, c = g.n, g.l, g.c
    secs = [struct.unpack_from("<13I", lip, 0x24 + n * 0x50 + l * 0x100 + 0x34 * i) for i in range(c)]
    sec = struct.unpack_from("<I", lip, 0x24 + n * 0x50 + 0x100 * li + 0xCC)[0]
    route = [sec]
    while True:
        nxt = secs[route[-1]][8:8 + (secs[route[-1]][3] >> 8 & 255)]
        if not nxt or nxt[0] in route:
            break
        route.append(nxt[0])
    return route


def set_route(e, g, route):
    e.w32(ROUTE, len(route))
    for j, s_ in enumerate(route):
        e.w32(ROUTE + 0x10 + 4 * j, g.section(s_))


def world_of(e, pos_addr, out=OUT + 0x300):
    e.st = []
    e.call(0x4F3430, ecx=pos_addr, args=[out], limit=20000)
    return [e.rf(out + 4 * k) for k in range(3)]


def case(e, g, r, name, lip, scenario):
    """One scenario: STEPS updates of the follower with bodies and rivals."""
    n, l, c = g.n, g.l, g.c
    li = r.randrange(l)
    route = route_of(lip, g, r, li)
    lat, t = f(r, 0.1, 0.9), f(r, 0.0, 0.9)
    e.st = []
    e.wb(CP, bytes([1, 0, 0, 0]))
    e.w32(CP + 4, g.link(li))
    e.wf(CP + 8, lat)
    e.wf(CP + 0xC, t)
    e.w32(CP + 0x10, ROUTE)
    set_route(e, g, route)
    pos = world_of(e, CP)
    hx_, hz_ = f(r, -1, 1), f(r, -1, 1)
    nn = (hx_ * hx_ + hz_ * hz_) ** 0.5 or 1.0
    head = [f32(hx_ / nn), 0.0, f32(hz_ / nn)]
    skill = f32(r.choice([0.0, 0.3, 0.55, 0.8, 1.0, r.random()]))
    limit = f32(r.choice([150.0, 10000.0, 120.0]))
    human = r.random() < 0.1
    flag169f = r.random() < 0.2
    desired = f32(r.choice([0.0, 0.0, 0.0, r.uniform(-4, 4)]))
    band = (f32(r.choice([0.1, 0.5, 0.75])), f32(r.choice([0.02, 0.1, 0.25])))
    speeds = tuple(f32(x) for x in r.choice([(50.0, 100.0, 150.0), (r.uniform(35, 80), r.uniform(80, 120), r.uniform(120, 175))]))
    tweak = f32(r.choice([0.0, 1.0e9, 60.0, 30.0]))
    mode = r.choice([0, 1, 2, 3, 5])
    travelled = f32(r.choice([0.0, 10.0, 50.0, 100.0, r.uniform(0, 400)]))
    index = r.randrange(0, 9)
    box = (f(r, -1.1, -0.8), f(r, 0.0, 0.3), f(r, -2.5, -2.0), f(r, 0.8, 1.1), f(r, 1.0, 1.8), f(r, 2.0, 2.6))
    e.wb(FOL, bytes(0x2800))
    e.w32(FOL, 0xBC17B4)
    e.w32(FOL + 4, CTX)
    e.w32(FOL + 0x14, FLREC)
    e.w32(CTX + 4, OWNER)
    e.w32(CTX + 0x1C, CAR)
    e.w32(CTX + 0x28, STATE)
    e.wf(CTX + 0x6C, desired)
    e.w32(OWNER + 0xC, MGR)
    e.w32(OWNER + 0x3C0, PCI)
    e.w32(OWNER + 0x1C, index)
    e.wf(MGR + 0x148, band[0])
    e.wf(MGR + 0x14C, band[1])
    e.w32(MGR + 0x4C, TR)
    e.w32(MGR + 0xC, REG)
    e.w32(MGR + 0x14, 8)
    e.w32(MGR + 0x18, BBARR)
    e.w32(MGR + 0x48, BBX)
    e.w32(BBX + 0x98, 8)
    e.w32(MGR + 0xA10, 0)
    for off, v in zip((0xFC, 0x150, 0x1A4), speeds):
        e.wf(PCI + off, v)
    e.wb(CAR, bytes(0x1700))
    for k, v in enumerate((box[0], box[1], box[2])):
        e.wf(CAR + 0x1660 + 4 * k, v)
    for k, v in enumerate((box[3], box[4], box[5])):
        e.wf(CAR + 0x1670 + 4 * k, v)
    e.wf(CAR + 0x160C, limit)
    e.wf(CAR + 0x1618, skill)
    e.wf(START, tweak)
    e.w32(START + 4, mode)
    e.wf(CAR + 0x1608, travelled)
    e.wb(CAR + 0x169E, bytes([int(human)]))
    e.wb(CAR + 0x169F, bytes([int(flag169f)]))
    ins = [("link", li), ("flat", lat), ("falong", t), ("nroute", len(route))] + [("rt%d" % k, s_) for k, s_ in enumerate(route)]
    ins += [("fskill", skill), ("flimit", limit), ("human", int(human)), ("f169f", int(flag169f)), ("fdesired", desired), ("fband0", band[0]), ("fband1", band[1]),
            ("fs20", speeds[0]), ("fs40", speeds[1]), ("fs60", speeds[2]), ("ftweak", tweak), ("mode", mode), ("ftrav", travelled), ("index", index)]
    ins += [("fbox%d" % k, box[k]) for k in range(6)]
    # the bodies: ahead of the car on the route, some beside it, some far
    nb = r.choice([0, 1, 2, 2, 3, 4, 5, 6]) if scenario == 0 else r.choice([1, 2, 3])
    bodies = []
    for k in range(nb):
        kind = r.random()
        ahead = f(r, -8, 95) if kind < 0.85 else f(r, 90, 160)
        blat = f(r, 0.0, 1.0)
        yaw_only = r.random() < 0.6
        cols = rot_cols(r, yaw_only)
        lo = [f(r, -1.0, -0.8), f(r, -0.5, 0.3), f(r, -2.4, -2.0)]
        hi = [f(r, 0.8, 1.0), f(r, 0.8, 1.6), f(r, 2.0, 2.5)]
        bodies.append({"ahead": ahead, "lat": blat, "cols": cols, "lo": lo, "hi": hi, "speed": f(r, 0, 3.5)})
    rivals = []
    for k in range(8):
        rivals.append(None if r.random() < 0.08 else (f32(travelled + r.uniform(-12, 40)), f(r, -6, 6)))
    for k in range(8):
        if rivals[k] is None:
            e.w32(BBARR + 4 * k, 0)
        else:
            e.w32(BBARR + 4 * k, BBS + 0x100 * k)
            e.wf(BBS + 0x100 * k + 0x70, rivals[k][0])
            e.wf(BBS + 0x100 * k + 0x54, rivals[k][1])
    ins += [("nb", len(bodies))]
    ins += [("rv%d" % k, int(rivals[k] is not None)) for k in range(8)]
    ins += [("frvp%d" % k, rivals[k][0] if rivals[k] else 0.0) for k in range(8)] + [("frvd%d" % k, rivals[k][1] if rivals[k] else 0.0) for k in range(8)]
    outs = []
    for step in range(STEPS):
        if step > 0:
            d = f(r, 0.5, 6.0)
            e.st = []
            e.call(0xA46740, ecx=CP, args=[d], limit=2000000)
            ins.append(("fd%d" % step, d))
            pos = world_of(e, CP)
            hx_, hz_ = f(r, -1, 1), f(r, -1, 1)
            nn = (hx_ * hx_ + hz_ * hz_) ** 0.5 or 1.0
            head = [f32(hx_ / nn), 0.0, f32(hz_ / nn)]
            pos = [f32(pos[0] + r.uniform(-0.5, 0.5)), pos[1], f32(pos[2] + r.uniform(-0.5, 0.5))]
            travelled = f32(travelled + d)
            e.wf(CAR + 0x1608, travelled)
            for k in range(8):
                if rivals[k] is not None:
                    rivals[k] = (f32(rivals[k][0] + f(r, -1, 4)), f32(rivals[k][1] + f(r, -1, 1)))
                    e.wf(BBS + 0x100 * k + 0x70, rivals[k][0])
                    e.wf(BBS + 0x100 * k + 0x54, rivals[k][1])
            ins += [("frvp%d_%d" % (k, step), rivals[k][0] if rivals[k] else 0.0) for k in range(8)] + [("frvd%d_%d" % (k, step), rivals[k][1] if rivals[k] else 0.0) for k in range(8)]
        speed = f32(r.choice([20.0, 60.0, 90.0, 140.0, r.uniform(0, 160)]))
        p3(e, CAR + 8, pos)
        p3(e, CAR + 0x38, head)
        e.wf(CAR + 0x15F8, speed)
        ins += [("fpx%d" % step, pos[0]), ("fpy%d" % step, pos[1]), ("fpz%d" % step, pos[2]), ("fhx%d" % step, head[0]), ("fhz%d" % step, head[2]), ("fspeedin%d" % step, speed)]
        ins += [("flat%d" % step, e.rf(CP + 8)), ("falong%d" % step, e.rf(CP + 0xC)), ("link%d" % step, (e.r32(CP + 4) - LINKS) // 12)]
        # the bodies of this step: a point of the lane `ahead` metres along the route, then a world position
        active = [b for b in bodies] if not (step == 2 and scenario == 1) else []
        e.wb(VEHS, bytes(0x404))
        placed = []
        for k, b in enumerate(active):
            b["ahead"] = f32(b["ahead"] + b["speed"] * 0.2 * (step > 0))
            e.wb(SCR, bytes([1, 0, 0, 0]))
            e.w32(SCR + 4, e.r32(CP + 4))
            e.wf(SCR + 8, e.rf(CP + 8))
            e.wf(SCR + 0xC, e.rf(CP + 0xC))
            e.w32(SCR + 0x10, ROUTE)
            if b["ahead"] > 0:
                e.st = []
                e.call(0xA46740, ecx=SCR, args=[b["ahead"]], limit=2000000)
            e.wf(SCR + 8, b["lat"])
            w = world_of(e, SCR)
            lo, hi = b["lo"], b["hi"]
            bp = place_body(e, k, [f32(w[0]), f32(w[1]), f32(w[2])], b["cols"], lo, hi)
            e.w32(VEHS + 4 * k, bp)
            placed.append((bp, w))
        e.wb(VEHS + 0x400, struct.pack("<H", len(active)))
        ins += [("nb%d" % step, len(active))]
        for k, b in enumerate(active):
            ins += [("fbp%d_%d%d" % (step, k, j), e.rf(BODIES + 0x200 * k + 0x110 + 4 * j)) for j in range(3)]
            ins += [("fbc%d_%d%d%d" % (step, k, a, j), e.rf(BODIES + 0x200 * k + 0xE0 + 0x10 * a + 4 * j)) for a in range(3) for j in range(3)]
            ins += [("fbl%d_%d%d" % (step, k, j), b["lo"][j]) for j in range(3)] + [("fbh%d_%d%d" % (step, k, j), b["hi"][j]) for j in range(3)]
        # neighbours of the car: 0x4bd680 fills car+0x60 / +0x12e0
        e.st = []
        e.call(0x4BD680, args=[VEHS, MGR, CAR], limit=2000000)
        nbn = struct.unpack("<H", e.rb(CAR + 0x12E0, 2))[0]
        outs += [("s%dnn" % step, nbn)] + [("s%dn%d" % (step, k), (e.r32(CAR + 0x60 + 4 * k) - BODIES) // 0x200) for k in range(nbn)]
        e.st = []
        e.call(0x522510, ecx=FOL, args=[CAR, OUT], limit=30000000)
        entries = []
        for i in range(25):
            b = FOL + 0x20 + 0x28 * i
            entries += [("s%de%dp%d" % (step, i, k), e.rf(b + 4 * k)) for k in range(3)]
            entries += [("s%de%dd%d" % (step, i, k), e.rf(b + 0x10 + 4 * k)) for k in range(3)]
            entries += [("s%de%ds" % (step, i), e.rf(b + 0x20)), ("s%de%dt" % (step, i), e.rf(b + 0x24))]
        cells = []
        for i in range(150):
            ptr = e.r32(FOL + 0x10B0 + 12 * i)
            cells.append(("s%dc%d" % (step, i), ((e.r32(ptr + 0x50) - BODIES) // 0x200 + 1) if ptr else 0))
        nl = e.r32(FOL + 0x17E0)
        listed = [("s%dnl" % step, nl)]
        for i in range(nl):
            b = FOL + 0x17F0 + 0x58 * i
            listed += [("s%dl%did" % (step, i), (e.r32(b + 0x50) - BODIES) // 0x200), ("s%dl%dhi" % (step, i), e.r32(b + 0x54))]
            listed += [("s%dl%dc%d" % (step, i, k), e.rf(b + 4 * k)) for k in range(3)] + [("s%dl%da%d%d" % (step, i, a, k), e.rf(b + 0x10 * (a + 1) + 4 * k)) for a in range(3) for k in range(3)]
            listed += [("s%dl%dh%d" % (step, i, k), e.rf(b + 0x40 + 4 * k)) for k in range(3)]
        nr = e.r32(FOL + 0x2720)
        outs += [("s%dfax" % step, e.rf(OUT + 4)), ("s%dfay" % step, e.rf(OUT + 8)), ("s%dfaz" % step, e.rf(OUT + 0xC)), ("s%dfspeed" % step, e.rf(OUT + 0x14)),
                 ("s%dfla" % step, e.rf(OUT + 0x9C)), ("s%dfob" % step, e.rf(FOL + 0x17D0)), ("s%dflag" % step, e.rb(FOL + 0x1DB8, 1)[0] if False else e.rb(FOL + 0x10B0 + 0x708, 1)[0]),
                 ("s%dnr" % step, nr)] + [("s%dr%d" % (step, j), e.r32(FOL + 0x2730 + 4 * j)) for j in range(min(nr, 8))] + cells + listed + entries
    return line("obst", ins, outs).replace("obst in", "obst %s in" % name, 1)


# --------------------------------------------------------------------------------------------------------------------- rows on tracks
def locate_rows(e, g, r, name, lip, n):
    out = []
    for _ in range(n):
        li = r.randrange(g.l)
        lat, t = f(r, -0.1, 1.1), f(r, -0.1, 1.1)
        P = g.position(e, 0, li, lat, t)
        w = world_of(e, P)
        pt = [f32(w[0] + r.uniform(-1.5, 1.5)), f32(w[1] + r.choice([0.0, r.uniform(-2, 2)])), f32(w[2] + r.uniform(-1.5, 1.5))]
        p3(e, PT, pt)
        e.st = []
        e.call(0xA1A860, ecx=TR, args=[PT, 0, 1], limit=30000000)
        link = e.eax
        out.append(line("locate", [("fpx", pt[0]), ("fpy", pt[1]), ("fpz", pt[2])], [("link", 0xFFFFFFFF if link == 0 else (link - LINKS) // 12)]).replace("locate in", "locate %s in" % name, 1))
    return out


def build_rows():
    r = random.Random(91)
    rows = sweep_rows(r, 400) + grid_rows(r, 120) + cand_rows(r, 80) + pick_rows(r, 120)
    import levelark as la  # noqa: E402
    for lv, s in TRACKS:
        lip = la.level_arks(lv)["main"].get(f"event/racing/tracklogic/{s}/track.lip")
        e, g = setup(lip)
        name = f"{lv}_{s}"
        rows += locate_rows(e, g, r, name, lip, int(os.environ.get("LROWS", "40")))
        for k in range(int(os.environ.get("ROWS", "20"))):
            rows.append(case(e, g, r, name, lip, k % 2))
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
