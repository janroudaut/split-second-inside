"""Golden vectors for the engine speed factor of an AI car (docs/30 section 4, docs/44 section 4): the curve evaluator `0x579220` and the tail of `0x4bee50`
(from `0x4bef56` to the store at `veh+0x548`, stopped at `0x4bf029`) with the frame of the real function: skill clamp into `veh+0x1618`, the human flag at `esp+0x13`,
the `+0x169e` flag, the curve at `block + 0x50 + 0x104`, and the replacement by `+0x18` of the component of slot `[0xd02928]` when its `+4` byte is set."""
import random

from emu import f32
from golden import rnd_f
from vmem import VEH, Env

S = 0x7EFF0000                 # frame base: esp at 0x4bef56
BLOCK = 0x2B000000
CURVE = BLOCK + 0x50 + 0x104
CELL = 0x2B100000              # holds the vehicle component pointer chain
PLAYER = 0x2B200000
OBJ = 0x2B300000               # return of 0x4467e0: array of components
COMP = 0x2B400000
SLOT_GLOBAL = 0xD02928
PTRPTR = 0x2B500000


def curve_rows(seed=311, n=400):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        k = r.choice([2, 3, 5, 10, 10, 10, 16])
        samples = [rnd_f(r, 0.0, 2.0) for _ in range(k)]
        if r.random() < 0.3:
            samples = sorted(samples)
        xmax = r.choice([1.0, 1.0, 100.0, 140.0, rnd_f(r, 0.5, 300.0)])
        scale = r.choice([1.0, 1.0, 150.0, rnd_f(r, 0.1, 5.0)])
        e.curve(CURVE, samples, xmax, scale)
        x = r.choice([-1.0, 0.0, 1.0, xmax, f32(xmax * 1.5), rnd_f(r, 0.0, 1.0) * xmax, rnd_f(r, 0.0, 1.0) * xmax, rnd_f(r, -0.5, 1.5) * xmax, 1e-30, f32(xmax * (k - 1) / k)])
        e.call(0x579220, ecx=CURVE, args=[x])
        inp = [("isamples", k), ("fxmax", xmax), ("fscale", scale), ("fx", x)] + [("fs%d" % j, v) for j, v in enumerate(samples)]
        rows.append((inp, [("ofactor", e.st0)]))
    return rows


def factor_rows(seed=313, n=600):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        k = r.choice([10, 10, 10, 2, 5])
        samples = r.choice([[0.6, 0.65, 0.7, 0.75, 0.8, 0.8, 0.85, 0.9, 0.95, 1.0], [1.0] * 10, None])
        if samples is None or len(samples) != k and k != 10:
            samples = [rnd_f(r, 0.0, 2.0) for _ in range(k)]
        k = len(samples)
        xmax, scale = r.choice([(1.0, 1.0), (1.0, 1.0), (rnd_f(r, 0.5, 2.0), rnd_f(r, 0.5, 2.0))])
        e.curve(CURVE, samples, xmax, scale)
        skill = r.choice([0.0, 1.0, 0.8, 0.55, -0.0, -0.3, 1.7, f32(float("inf")), f32(float("-inf")), rnd_f(r, 0.0, 1.0), rnd_f(r, 0.0, 1.0), rnd_f(r, -0.5, 1.5)])
        human = r.choice([0, 0, 1])
        skill_one = r.choice([0, 0, 0, 1])
        has_comp = r.choice([0, 0, 1])
        comp_val = rnd_f(r, 0.0, 2.0)
        slot = r.choice([0, 1, 3])
        e.w32(SLOT_GLOBAL, slot)
        e.w32(PLAYER + 0x24, 0)
        e.wf(PLAYER + 0x24, skill)
        e.wb(VEH + 0x169E, bytes([skill_one]))
        e.wf(VEH + 0x1618, 7.0)
        e.w32(VEH + 0x548, 0xAAAAAAAA)
        e.w32(OBJ + slot * 4 + 4, COMP)
        e.wb(COMP + 4, bytes([has_comp]))
        e.wf(COMP + 0x18, comp_val)
        e.w32(PTRPTR, VEH)
        e.regs["esp"] = S
        e.wb(S, bytes(0x100))
        e.wb(S + 0x13, bytes([human]))
        e.wf(S + 0x28, 1.0)
        e.w32(S + 0x34, PLAYER)
        e.w32(S + 0x1C, PTRPTR)
        e.w32(S + 0x78, BLOCK)
        e.regs["ebp"] = CELL
        e.regs["ebx"] = 0
        e.hook(0x519B50, lambda m: m.regs.__setitem__("eax", VEH), pops=0)
        e.hook(0x4467E0, lambda m: m.regs.__setitem__("eax", OBJ), pops=4)
        e.stops = {0x4BF029}
        e.run(0x4BEF56, 10000)
        out = [("ofactor", e.rf(VEH + 0x548)), ("oskill", e.rf(VEH + 0x1618))]
        inp = [("isamples", k), ("fxmax", xmax), ("fscale", scale), ("fskill", skill), ("ihuman", human), ("iskillone", skill_one), ("icomp", has_comp), ("fcomp", comp_val)] + [("fs%d" % j, v) for j, v in enumerate(samples)]
        rows.append((inp, out))
    return rows
