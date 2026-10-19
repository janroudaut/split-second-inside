"""Golden vectors for the solver-info block of the Havok world constructor 0x62c5c0 (world +0x1a0 .. +0x2c8, docs/25 section 18):
the segment 0x62c954 .. 0x62cbdb run alone on a synthetic cinfo. It writes the tau / damping words, the six 28-byte class records at +0x204 and the step counts.
The cinfo words are random around the shipped values; the bytes run are the executable's."""
import random

from emu import f32
from golden import rnd_f
from disasm import u32
from vmem import Env

WORLD = 0x29000000
CINFO = 0x29100000
STACK = 0x29200000
SI = 0x1A0
NW = 0x128 // 4


def shipped_cinfo():
    e = Env()
    e.call(0x634190, ecx=CINFO)
    e.regs["eax"] = e.regs["ecx"] = CINFO
    e.regs["edx"] = 8
    e.call(u32(e.exe, 0x63416C + 4 * 8), ecx=CINFO)  # solver type 8 (SOLVER_TYPE_8ITERS_HARD) of the jump table at 0x63416c
    e.setf(CINFO, 0x10, [0.0, -16.0, 0.0])
    return [e.r32(CINFO + 4 * k) for k in range(0xC8 // 4)]


def case(r, shipped=False):
    e = Env()
    base = shipped_cinfo()
    for k, w in enumerate(base):
        e.w32(CINFO + 4 * k, w)
    e.wb(WORLD, bytes([0xA5]) * 0x310)
    inp = []
    if not shipped:
        g = [0.0, rnd_f(r, -30, 30), 0.0] if r.random() < 0.6 else [rnd_f(r, -30, 30) for _ in range(3)]
        if r.random() < 0.1:
            g = [0.0, 0.0, 0.0]
        e.setf(CINFO, 0x10, g)
        e.wf(CINFO + 0x24, r.choice([0.0, 1.0, rnd_f(r, 0, 2)]))
        e.wf(CINFO + 0x74, r.choice([0.6, 0.9, rnd_f(r, 0.1, 2.0)]))
        e.wf(CINFO + 0x78, r.choice([1.0, 1.1, rnd_f(r, 0.1, 2.0)]))
        e.w32(CINFO + 0x7C, r.choice([1, 2, 4, 8, 16]))
        e.w32(CINFO + 0x80, r.choice([1, 1, 2, 4]))
        e.wf(CINFO + 0xA8, r.choice([0.0, 1.0, 1.5, rnd_f(r, 0, 4)]))
        e.wb(CINFO + 0x84, bytes([r.randrange(2)]))
        e.wb(CINFO + 0xA4, bytes([r.randrange(2) for _ in range(3)]))
    inp.append(("ig", [e.r32(CINFO + 0x10 + 4 * k) for k in range(3)]))
    inp.append(("ic24", e.r32(CINFO + 0x24)))
    inp.append(("itd", [e.r32(CINFO + 0x74), e.r32(CINFO + 0x78)]))
    inp.append(("iit", [e.r32(CINFO + 0x7C), e.r32(CINFO + 0x80)]))
    inp.append(("ica8", e.r32(CINFO + 0xA8)))
    inp.append(("ib", [e.r32(CINFO + 0x84) & 0xFF, e.r32(CINFO + 0xA4) & 0xFF, (e.r32(CINFO + 0xA4) >> 8) & 0xFF, (e.r32(CINFO + 0xA4) >> 16) & 0xFF]))
    e.regs["esi"] = WORLD
    e.regs["edi"] = CINFO
    e.regs["ebx"] = 0
    e.regs["esp"] = STACK
    e.st = []
    e.stops = {0x62CBDB}
    e.run(0x62C954, 5000)
    out = [("o%03x" % (4 * k), e.r32(WORLD + SI + 4 * k)) for k in range(NW)]
    return inp, out


def class_records(seed=921, n=200):
    r = random.Random(seed)
    return [case(r, shipped=True)] + [case(r) for _ in range(n)]


# ---------------------------------------------------------------- the step prologue 0x6362f0 and the query context 0x637d40
OBJ = 0x29300000
TS = 0x29400000
CTX = 0x29500000


def context_case(r):
    """Words of the solver info the step prologue and the context constructor read, random; outputs: the words the prologue writes into the solver info and the 0x48 bytes of the context."""
    e = Env()
    e.wb(WORLD, bytes([0xA5]) * 0x310)
    e.wb(CTX, bytes([0xA5]) * 0x60)
    e.w32(OBJ + 0xC, WORLD)
    pos = lambda: r.choice([0.0, 0.5, 0.9, 1.1, rnd_f(r, 0.01, 4.0)])
    inp = []
    g = [rnd_f(r, -20, 20), r.choice([-16.0, rnd_f(r, -20, 20)]), rnd_f(r, -20, 20), r.choice([0.0, rnd_f(r, -1, 1)])]
    e.setf(WORLD, 0x10, g)
    inp.append(("ig", g))
    it = r.choice([1, 2, 4, 8, 16])
    e.w32(WORLD + SI + 0x114, it)
    inp.append(("iit", it))
    w = {"s4": pos(), "s8": pos(), "s54": pos(), "s5c": pos(), "s11c": r.choice([1.0, 0.5, 0.25]), "s120": f32(1.0 / it)}
    for k, off in (("s4", 4), ("s8", 8), ("s54", 0x54), ("s5c", 0x5C), ("s11c", 0x11C), ("s120", 0x120)):
        e.wf(WORLD + SI + off, w[k])
        inp.append(("f" + k, w[k]))
    dt = r.choice([f32(1 / 60), f32(1 / 120), f32(1 / 30), rnd_f(r, 0.001, 0.05)])
    ts = [rnd_f(r, 0, 100), rnd_f(r, 0, 100), dt, f32(1.0 / dt)]
    e.setf(TS, 0, ts)
    inp.append(("fts", ts))
    e.regs["ebx"] = OBJ
    e.regs["esi"] = TS
    e.regs["esp"] = STACK
    e.st = []
    e.stops = {0x6363D5}
    e.run(0x636362, 5000)
    e.stops = set()
    e.call(0x637D40, ecx=CTX, args=(WORLD + SI, TS))
    out = [("s%03x" % o, e.r32(WORLD + SI + o)) for o in list(range(0x10, 0x30, 4)) + [0x10C, 0x110]]
    out += [("c%02x" % o, e.r32(CTX + o)) for o in list(range(0, 0x28, 4)) + [0x40, 0x44]]
    return inp, out


def step_context(seed=922, n=200):
    r = random.Random(seed)
    return [context_case(r) for _ in range(n)]
