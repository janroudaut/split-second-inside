"""The AI route planner (`SSAI::cRoutePlanner`, vtable 0xbc4e3c) and its car record rebuilt in the interpreter's memory, so that the executable's own
code (update 0x52dcc0 -> 0xa486d0, hypotheses 0x52e170/0x52e370/0xa48ba0, route extension 0xa48af0, fork choice 0xa48f70 with the weight 0x52e5b0) runs on
the object graph of real `.lip` files (never the game).

    e, g, env = build_env(lip)
    env.reset(link, lateral, along)          # planner.Init(position)
    env.update(car)                          # SSAI update 0x52dcc0 for a car record

Memory: planner PL, query Q, car record CAR, owner context CTX, manager MGR, hypothesis array HYP, tree object TR (box tree replaced by two hooks that
return the links whose box overlaps a cube or contains a point, in link index order), the shared random object RNG.
"""
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import emu as _emu  # noqa: E402
from emu import f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):
    _emu.ROUND_TRANSCENDENTALS = False
from lane_emu import LINKS, LREC, build  # noqa: E402

PL, QRY, CAR, CTX, OWN, MGR, HYP, TR, ARR, LIST, RNG, TMP = 0x4E000000, 0x4E100000, 0x4E200000, 0x4E300000, 0x4E400000, 0x4E500000, 0x4E600000, 0x4D000000, 0x4D100000, 0x4D200000, 0x4E700000, 0x4C000800
VT_PLANNER = 0xBC4E3C
RNG_SEED, RNG_MULT = 0x075BCD15, 0x01DF5E0D


class Env:
    def __init__(self, e, g):
        self.e, self.g = e, g

    # ----------------------------------------------------------------- planner state
    def route(self):
        e = self.e
        n = e.r32(PL + 0x10)
        return [(e.r32(PL + 0x20 + 4 * i) - 0x44000000) // 8 for i in range(n)]

    def pos(self):
        e = self.e
        if not e.rb(PL + 0x50, 1)[0]:
            return None
        return ((e.r32(PL + 0x54) - LINKS) // 12, e.rf(PL + 0x58), e.rf(PL + 0x5C))

    def hyps(self):
        e = self.e
        return [((e.r32(e.r32(PL + 0x70) + 16 * i + 4) - LINKS) // 12, e.rf(e.r32(PL + 0x70) + 16 * i + 8), e.rf(e.r32(PL + 0x70) + 16 * i + 12)) for i in range(e.r32(PL + 0x6C))]

    def set_car(self, pos, vel, fwd, dt, skill, f169d=0, f16a0=0, crowd=()):
        e = self.e
        for k in range(3):
            e.wf(CAR + 8 + 4 * k, pos[k])
            e.wf(CAR + 0x48 + 4 * k, vel[k])
            e.wf(CAR + 0x38 + 4 * k, fwd[k])
        e.wf(CAR + 4, dt)
        e.wf(CAR + 0x1618, skill)
        e.wb(CAR + 0x169D, bytes([f169d]))
        e.wb(CAR + 0x16A0, bytes([f16a0]))
        e.wb(CAR + 0x15F0, bytes([len(crowd)]))
        for i, r in enumerate(crowd):
            b = CAR + 0x12F0 + 0x60 * i
            e.w32(b + 0x10, len(r))
            for j, s in enumerate(r):
                e.w32(b + 0x20 + 4 * j, self.g.section(s))

    def update(self, limit=20_000_000):
        e = self.e
        e.st = []
        e.call(0x52DCC0, ecx=PL, args=[CAR], limit=limit)

    def init(self, pos, limit=20_000_000):
        """planner.Init (vtable slot 1, 0xa494a0): tree, then the point."""
        e = self.e
        e.st = []
        e.call(0xA494A0, ecx=PL, args=[TR, pos[0], pos[1], pos[2]], limit=limit)


def build_env(lip):
    e, g = build(lip)
    l = g.l
    e.w32(TR + 0x14, l)
    e.w32(TR + 0x18, ARR)
    e.w32(TR + 0x34, 1)
    for i in range(l):
        e.w32(ARR + 4 * i, g.link(i))

    def lst(m, hit, count_at):
        end = count_at + 4
        prev = 0
        for n, i in enumerate(hit):
            node = LIST + 12 * n
            m.w32(node, end if n == len(hit) - 1 else node + 12)
            m.w32(node + 4, prev)
            m.w32(node + 8, g.link(i))
            prev = node
        m.w32(count_at, LIST if hit else end)
        m.w32(count_at + 4, 0)
        m.w32(end + 4, prev)
        m.w32(count_at + 0x1C, len(hit))

    def box(m, i):
        return [m.rf(LREC + 0x100 * i + 8 + 4 * k) for k in range(3)] + [m.rf(LREC + 0x100 * i + 0x18 + 4 * k) for k in range(3)]

    def collect_cube(m):
        q, lt = m.arg(0), m.arg(1)
        cx, cy, cz, r = (m.rf(q + 4 * k) for k in range(4))
        hit = []
        for i in range(l):
            b = box(m, i)
            if all(not (b[ax] >= f32((cx, cy, cz)[ax] + r) or f32((cx, cy, cz)[ax] - r) > b[3 + ax]) for ax in range(3)):
                hit.append(i)
        lst(m, hit, lt)
    e.hook(0xA1A760, collect_cube, pops=8)

    def collect_point(m):
        q, lt = m.arg(0), m.arg(1)
        x, z = m.rf(q), m.rf(q + 4)
        hit = [i for i in range(l) if not (box(m, i)[0] > x or x > box(m, i)[3] or box(m, i)[2] > z or z > box(m, i)[5])]
        lst(m, hit, lt)
    e.hook(0xA1A7D0, collect_point, pops=8)
    e.hook(0xA2C790, lambda m: None, pops=12)
    e.hook(0x811D20, lambda m: None, pops=4)
    e.hook(0x7D8120, lambda m: None, pops=0)
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)

    # planner object
    e.wb(PL, bytes(0x100))
    e.w32(PL, VT_PLANNER)
    e.w32(PL + 0x30, PL + 0x10)
    e.w32(PL + 0x64, TR)
    e.w32(PL + 0x68, 16)
    e.w32(PL + 0x70, HYP)
    e.wf(PL + 0x74, 100.0)
    e.w32(PL + 0x80, RNG_SEED)
    e.w32(PL + 0x84, RNG_MULT)
    e.w32(PL + 0x88, QRY)
    e.w32(PL + 0x90, CTX)
    e.wf(PL + 0x94, -1000.0)
    e.w32(PL + 0x60, PL + 0x10)
    # owner context / car / manager (as golden_follow.py)
    e.w32(CTX + 4, OWN)
    e.w32(CTX + 0x1C, CAR)
    e.w32(CTX + 0x28, PL)
    e.w32(OWN + 0xC, MGR)
    e.w32(RNG, RNG_SEED)
    e.w32(RNG + 4, RNG_MULT)
    e.w32(CAR + 0x58, RNG)
    return e, g, Env(e, g)
