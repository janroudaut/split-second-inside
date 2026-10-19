"""Golden vectors for the Tonic state engine (docs/42 section 8): the parser `0x8560e0` on three real bundles, then the state callbacks on
perturbed copies of those blocks. Usage: golden_state.py OUT.tsv [function...]. Run with `ulimit -v` and `timeout`.

Rows:  base CAR  w0 w1 ... (498 words)      block after the executable's parser read CAR's bundle
       params CAR name=value ...            what the parser was given
       case FN BASE seed | in off=val,... | out off=val,... | rng a,c,d,t | ret eax,st0
"""
import math
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import state_env as S  # noqa: E402
from emu import bits, f32  # noqa: E402

CARS = ("supercar_04", "muscle_03", "truck_03")
OWNER = S.OWNER


def h(v):
    return "%08x" % (v & 0xFFFFFFFF)


def words(b):
    return struct.unpack("<%dI" % (len(b) // 4), bytes(b))


def bases():
    out, blocks = [], {}
    for car in CARS:
        e, params, used = S.slot_for(car)
        blocks[car] = (words(e.block()), params)
        out.append("params %s %s" % (car, " ".join("%s=%s" % (k, h(bits(f32(v)))) for k, v in sorted(params.items()))))
        out.append("base %s %s" % (car, " ".join(h(w) for w in blocks[car][0])))
    return out, blocks


def vals(r, n):
    return [f32(r.choice([0.0, 1.0, -1.0, 1000.0, 6000.0, r.uniform(-2, 3), r.uniform(0, 8000), r.uniform(0, 160), r.random()])) for _ in range(n)]


def leaves(r):
    """Pure helpers: clamp01, rpm and speed scales, lerp, the rpm clamp, and the two settings-dependent ramps."""
    out = []
    e = S.SEmu()
    for fn, name in ((0x85D440, "clamp01"), (0x85D470, "rpm_to_unit"), (0x85D4C0, "unit_to_rpm"), (0x85D4E0, "speed_to_unit"), (0x85D590, "clamp_rpm")):
        for x in vals(r, 40):
            e.call(fn, args=[bits(x)])
            out.append("leaf %s %s %s" % (name, h(bits(x)), h(bits(f32(e.st.pop(0))))))
    for _ in range(60):
        a, b, t = vals(r, 3)
        e.call(0x85D520, args=[bits(a), bits(b), bits(t)])
        out.append("leaf lerp %s %s %s %s" % (h(bits(a)), h(bits(b)), h(bits(t)), h(bits(f32(e.st.pop(0))))))
    return out


# ----------------------------------------------------------------------------------------------------------------- callbacks
RNG_ADDR = {"gear": S.RNG_A, "pop": 0xD427E4, "limiter": 0xD427EC, "trigger": 0xD42120}
TRIGGERS = (0x4B0, 0x4D8, 0x500, 0x528, 0x550, 0x578, 0x5A0, 0x5C8, 0x5F0, 0x618)
RPMS = (0x684, 0x6A0, 0x6B0, 0x6B4, 0x6B8, 0x700, 0x6FC, 0x748)
SPEEDS = (0x474, 0x74C, 0x750, 0x6C4, 0x6C8, 0x7AC, 0x688, 0x758)
TIMES = (0x6A8, 0x6AC, 0x708, 0x720, 0x724, 0x740, 0x73C, 0x6D4)
FLAGS = (0x6F0, 0x6F4, 0x6F8, 0x704, 0x70C)
CB = 0x41000000
CTX = 0x42000000
FUNCS = {
    # name: (address, args, thiscall pop)
    "nd_pre_update": (0x85D910, "ctx", 4), "nd_update": (0x85E850, "ctx", 4), "nd_post_update": (0x85E4A0, "ctx", 4),
    "gear_setup0": (0x85D610, "ctx0", None), "gear_setup1": (0x85D610, "ctx1", None),
    "limiter_can_enter": (0x85E970, "ctx", 4), "limiter_can_exit": (0x85E9C0, "ctx", 4), "limiter_update": (0x85EA20, "ctx", 4),
    "skid_can_enter": (0x85ED80, "ctx", 4), "skid_update": (0x85EDD0, "ctx", 4), "skid_can_exit": (0x85EE30, "ctx", 4),
    "up_can_enter": (0x85EE70, "ctx", 4), "up_enter": (0x85EF00, "ctx", 4), "up_update": (0x85F010, "ctx", 4), "shift_can_exit": (0x85F110, "ctx", 4), "up_exit": (0x85F150, "ctx", 4),
    "down_can_enter": (0x85F1C0, "ctx", 4), "down_enter": (0x85F290, "ctx", 4), "down_update": (0x85F330, "ctx", 4), "down_exit": (0x85F460, "ctx", 4),
    "wobble_enter": (0x85F500, "ctx", 4), "wobble_can_exit": (0x85F5B0, "ctx", 4), "wobble_update": (0x85F610, "ctx", 4),
}


def draw_state(r, base, fn=''):
    """A random runtime state on top of a parsed block: every word from 0x470 up that the callbacks write or read, except the parsed ones."""
    count = base[0x33C // 4]
    d = {}
    parsed = set()
    for t in TRIGGERS:
        parsed.update(range(t, t + 0x20, 4))
    for off in range(0x470, S.SLOT_SIZE, 4):
        if off in parsed or off in (0x7B0, 0x7B4, 0x7B8, 0x7BC, 0x794, 0x798, 0x79C) or 0x4B0 <= off < 0x4B0 + 4 and False:
            continue
        x = r.random()
        if off in RPMS:
            v = r.uniform(1000, 6000)
        elif off in SPEEDS:
            v = r.uniform(0, 150)
        elif off == 0x754:
            v = r.uniform(80, 200)
        elif off == 0x6DC:
            v = r.uniform(0.005, 0.05)
        elif off in TIMES:
            v = r.uniform(-0.5, 2.0) if off != 0x6D4 else r.uniform(-1, 2)
        elif off in (0x71C, 0x718):
            v = r.uniform(0, 16)
        elif off == 0x698:
            d[off] = r.randrange(1, max(2, count + 1))
            continue
        elif off == 0x7C4:
            d[off] = r.randrange(0, 6)
            continue
        elif off == 0x49C:
            d[off] = r.choice([0, 0, 1, 0x100, 0x101])
            continue
        elif off == 0x6D8:
            v = r.uniform(10, 30)
        elif off in FLAGS or off == 0x494:
            v = r.choice([0.0, 1.0, 1.0])
        elif off == 0x490:
            v = r.choice([0.0, 0.0, 1.0, 0.5])
        elif x < 0.12:
            v = 0.0
        elif x < 0.2:
            v = 1.0
        elif x < 0.7:
            v = r.random()
        else:
            v = r.uniform(0, 2)
        d[off] = bits(f32(v))
    for t in TRIGGERS:
        d[t + 0x20] = r.choice([0, 0, 1])
        d[t + 0x24] = bits(f32(r.choice([0.0, 1.0, r.random()])))
    fl = lambda off: struct.unpack("<f", struct.pack("<I", base[off // 4]))[0]
    if fn == "limiter_update":
        if r.random() < 0.5:
            d[0x704] = bits(1.0)
            d[0x708] = bits(f32(r.uniform(-0.3, 0.2)))
            d[0x700] = bits(f32(r.uniform(4000, 6000)))
            d[0x6FC] = bits(f32(r.uniform(4000, 6000)))
        else:
            d[0x704] = bits(0.0)
            d[0x684] = bits(f32(r.uniform(fl(0x24C), 6000)))
            d[0x6D4] = bits(f32(r.uniform(-0.3, 0.3)))
            d[0x480] = bits(f32(r.choice([-1.0, 0.5, 0.0])))
            d[0x6D8] = bits(f32(r.choice([10.0, 12.0, 25.0, 30.0])))
    if r.random() < 0.3:
        d[0x6A4] = r.choice([0, 0, bits(f32(r.random()))])
    if fn in ("nd_update", "nd_post_update") and r.random() < 0.3:
        d[0x4] = bits(float(r.choice([2, 3, 5, 6])))
    if fn == "nd_update" and r.random() < 0.5:
        d[0x478] = bits(f32(r.uniform(0, 0.2)))
        d[0x684] = bits(f32(r.uniform(fl(0x294), 6000)))
        d[0x49C] = r.choice([0, 0, 1])
    if fn.startswith("gear_setup") or r.random() < 0.15:
        g = r.randrange(0, 7)
        for off in (0x340 + 0x2C * g + 0xC, 0x340 + 0x2C * g + 0x10):
            d[off] = bits(f32(r.uniform(-600, 600)))
        d[0x758] = bits(f32(r.uniform(0, 140)))
        d[0x754] = bits(f32(r.uniform(80, 200)))
    return d


class Tracked(S.SEmu):
    """Records which words of the slot a call reads and writes."""

    track = False

    def __init__(self):
        super().__init__()
        self.reads, self.writes = set(), set()

    def rb(self, a, n):
        if self.track and S.SLOT <= a < S.SLOT + S.SLOT_SIZE:
            self.reads.update(range(((a - S.SLOT) // 4) * 4, a - S.SLOT + n, 4))
        return super().rb(a, n)

    def wb(self, a, data):
        if self.track and S.SLOT <= a < S.SLOT + S.SLOT_SIZE:
            self.writes.update(range(((a - S.SLOT) // 4) * 4, a - S.SLOT + len(data), 4))
        return super().wb(a, data)


def run_case(fn, base, perturb, rngs):
    e = Tracked()
    blk = list(base)
    for off, v in perturb.items():
        blk[off // 4] = v
    e.set_block(struct.pack("<%dI" % len(blk), *blk))
    for name, a in RNG_ADDR.items():
        e.w32(a, rngs[name])
    addr, args, pop = FUNCS[fn]
    called = []
    e.hook(0x8AA3E0, lambda x: called.append(1), pops=4)
    a = {"ctx": [CTX], "ctx0": [CTX, 0], "ctx1": [CTX, 1]}[args]
    e.track = True
    e.call(addr, ecx=CB, args=a, ret_n=pop)
    e.track = False
    out = words(e.block())
    touched = e.reads | e.writes
    used = {o: v for o, v in perturb.items() if o in touched}
    diff = {o: out[o // 4] for o in sorted(e.writes)}
    return used, diff, {n: e.r32(ad) for n, ad in RNG_ADDR.items()}, e.regs["eax"] & 0xFF, len(called)


def callback_rows(r, blocks, per=40, only=None):
    out = []
    for fn in FUNCS:
        if only and fn not in only:
            continue
        for k in range({"limiter_update": 150, "nd_update": 80}.get(fn, per)):
            car = CARS[k % len(CARS)]
            base = blocks[car][0]
            pert = draw_state(r, base, fn)
            rngs = {n: r.randrange(1, 1 << 30) for n in RNG_ADDR}
            used, diff, rng_out, ret, req = run_case(fn, base, pert, rngs)
            out.append("case %s %s | in %s | out %s | rng %s | rng2 %s | ret %d %d" % (
                fn, car, ",".join("%x=%s" % (o, h(v)) for o, v in sorted(used.items())), ",".join("%x=%s" % (o, h(v)) for o, v in sorted(diff.items())),
                ",".join(h(rngs[n]) for n in RNG_ADDR), ",".join(h(rng_out[n]) for n in RNG_ADDR), ret, req))
    return out


# ----------------------------------------------------------------------------------------------------------------- machine
M_ADDR = 0x43000000
INP = 0x42100000
PLAYER = 0x42200000
G_ADDR = 0x46000000
STATE_NAMES = ("NormalDriving", "Skidding", "RevLimiter", "GearUpWobble", "GearChangeUp", "GearChangeDown")
VTABLES = (0xC29E78, 0xC29ED8, 0xC29EA8, 0xC29F68, 0xC29F08, 0xC29F38)
PRIORITY = (0.0, 0.0, 0.0, 1.0, 0.0, 0.0)
IS_AND = (0.0, 1.0, 1.0, 0.0, 0.0, 0.0)
DEPTH = (1, 2, 2, 2, 2, 2)
INPUTS = (0x474, 0x478, 0x47C, 0x480, 0x488, 0x490, 0x494, 0x498, 0x49C, 0x6DC, 0x74C, 0x750, 0x754, 0x758, 0x7AC)


def st_addr(i):
    return 0x44000000 + i * 0x200


def fab_machine(e, machine=None):
    """The tree `0x8aa000` builds from Engine_States.xml, laid out in memory by hand, with the first state entered by the executable's own code."""
    M_ADDR = machine if machine is not None else globals()["M_ADDR"]
    e.w32(M_ADDR + 0x24, 1)
    e.w32(M_ADDR + 0x28, 0x43001000)
    e.w32(0x43001000, 0)
    e.w32(0x43001004, st_addr(0))
    e.w32(G_ADDR + 8, 0x46001000)
    for i in range(6):
        a = st_addr(i)
        cb = 0x45000000 + i * 0x20
        e.w32(cb, VTABLES[i])
        e.w32(a, M_ADDR)
        e.w32(a + 4, G_ADDR)
        e.w32(a + 0x28, cb)
        e.wf(a + 0x140, PRIORITY[i])
        e.wf(a + 0x144, IS_AND[i])
        e.wf(a + 0x148, 0.0)
        e.w32(a + 0x14C, DEPTH[i])
    nd = st_addr(0)
    e.w32(nd + 0x90, 5)
    e.w32(nd + 0x94, 0x47000000)
    for k in range(5):
        e.w32(0x47000000 + 8 * k, 0)
        e.w32(0x47000000 + 8 * k + 4, st_addr(k + 1))
    e.w32(nd + 0x9C, G_ADDR)
    e.hook(0x8AA3E0, lambda x: e.w32(G_ADDR + 0x10, st_addr(3)), pops=4)
    e.call(0x8AB4C0, ecx=G_ADDR, args=[nd], ret_n=4)


def machine_state(e):
    n = e.r32(G_ADDR + 4)
    arr = e.r32(G_ADDR + 8)
    act = [(e.r32(arr + 8 * k + 4) - 0x44000000) // 0x200 for k in range(n)]
    flags = [e.rb(st_addr(i) + 0x150, 1)[0] for i in range(6)]
    return act, flags


def machine_rows(r, blocks, seqs=16, frames=50):
    out = []
    for q in range(seqs):
        car = CARS[q % 3]
        base = blocks[car][0]
        e = Tracked()
        pert = draw_state(r, base)
        for off in list(pert):
            if off not in INPUTS:
                del pert[off]
        pert.update({0x6F0: 0, 0x698: 1, 0x6F8: 0, 0x6F4: 0, 0x704: 0})
        blk = list(base)
        for off, v in pert.items():
            blk[off // 4] = v
        e.set_block(struct.pack("<%dI" % len(blk), *blk))
        rngs = {n: r.randrange(1, 1 << 30) for n in RNG_ADDR}
        for n, a in RNG_ADDR.items():
            e.w32(a, rngs[n])
        fab_machine(e)
        out.append("seq %d %s | in %s | rng %s" % (q, car, ",".join("%x=%s" % (o, h(v)) for o, v in sorted(pert.items())), ",".join(h(rngs[n]) for n in RNG_ADDR)))
        prev = words(e.block())
        phase, turns = r.uniform(0, 6.28), r.choice([1, 2, 3])
        for f in range(frames):
            p = draw_state(r, base)
            ins = {o: v for o, v in p.items() if o in INPUTS}
            speed = max(0.0, 70 + 75 * math.sin(phase + 6.2832 * turns * f / frames))
            ins[0x6DC] = bits(f32(r.uniform(0.02, 0.15)))
            ins[0x474] = bits(f32(speed))
            ins[0x74C] = bits(f32(speed + r.choice([0.0, r.uniform(-3, 3), r.uniform(-3, 3), 20.0])))
            ins[0x750] = bits(f32(speed - r.uniform(0, 5)))
            ins[0x754] = bits(f32(120.0))
            ins[0x758] = bits(f32(speed * 120.0 / 150.0))
            ins[0x478] = bits(f32(r.choice([0.0, 0.1, r.random(), 1.0, 1.0])))
            ins[0x49C] = 0
            ins[0x490] = 0
            if f == 0:
                ins[0x744] = bits(f32(r.uniform(0.0, 3.0)))
            for off, v in ins.items():
                e.w32(S.SLOT + off, v)
            for call in (0x8A89B0, 0x8A89E0, 0x8A8A10):
                e.call(call, ecx=M_ADDR)
            now = words(e.block())
            act, flags = machine_state(e)
            before = list(prev)
            for o, v in ins.items():
                before[o // 4] = v
            diff = {i * 4: now[i] for i in range(len(now)) if now[i] != before[i]}
            out.append("frame %d %d | in %s | out %s | active %s | flags %s | rng %s" % (
                q, f, ",".join("%x=%s" % (o, h(v)) for o, v in sorted(ins.items())), ",".join("%x=%s" % (o, h(v)) for o, v in sorted(diff.items())),
                ",".join(map(str, act)), "".join(str(x) for x in flags), ",".join(h(e.r32(a)) for a in RNG_ADDR.values())))
            prev = now
    return out


# ----------------------------------------------------------------------------------------------------------------- full frame
def update_rows(r, blocks, seqs=8, frames=50):
    """0x8576e0 itself: intake, player status, machine, block build, on a hand-laid owner object, frame after frame."""
    out = []
    ctor = S.SEmu()
    ctor.call(0x89FA30, ecx=0x50000000)
    default_block = words(ctor.rb(0x50000000, 0x260))
    for q in range(seqs):
        car = CARS[q % 3]
        base = blocks[car][0]
        e = Tracked()
        e.set_block(struct.pack("<%dI" % len(base), *base))
        for n, a in RNG_ADDR.items():
            e.w32(a, 0)
        rngs = {n: r.randrange(1, 1 << 30) for n in RNG_ADDR}
        for n, a in RNG_ADDR.items():
            e.w32(a, rngs[n])
        owner = S.OWNER
        doubled = int(r.random() < 0.25)
        e.wb(owner, bytes([doubled]))
        e.wb(owner + 0x188, b"\x01")
        e.wb(owner + 0x189, b"\x01")
        e.w32(owner + 0x18C, 0)
        fab_machine(e, machine=owner + 0xA4)
        dts = []
        e.hook(0x406400, lambda x: None)
        e.hook(0x406420, lambda x: None)
        e.hook(0x40E3B0, lambda x: None)
        e.hook(0x89FD90, lambda x: None)
        e.hook(0x405430, lambda x: x.st.insert(0, dts[-1]))
        status = []
        e.hook(0x89F870, lambda x: x.wf(x.arg(0), status[-1]), pops=4)
        blockbuf = []
        e.hook(0x89F860, lambda x: blockbuf.append(x.rb(x.arg(0), 0x260)), pops=4)
        out.append("useq %d %s | doubled %d | rng %s | slot %s" % (q, car, doubled, ",".join(h(rngs[n]) for n in RNG_ADDR), " ".join(h(w) for w in base[:0])))
        phase, turns = r.uniform(0, 6.28), r.choice([1, 2])
        prev_slot = words(e.block())
        prev_owner = words(e.rb(owner, 0xA4))
        rpm_u = 0.0
        for f in range(frames):
            speed = max(0.0, 70 + 75 * math.sin(phase + 6.2832 * turns * f / frames))
            inp = {
                0x00: r.choice([0, 0, 0, 1, 2]),
                0x04: bits(f32(r.choice([0.0, 0.2, r.random(), 1.0, 1.0]))),
                0x08: bits(f32(r.choice([0.0, 0.0, 0.0, r.random()]))),
                0x0C: bits(f32(r.uniform(-1, 1))),
                0x10: bits(f32(speed)),
                0x14: bits(200.0), 0x18: 0, 0x1C: bits(130.0),
                0x20: bits(f32(r.choice([0.0, 0.0, r.random()]))),
                0x24: bits(f32(r.choice([0.5, r.random()]))),
                0x28: bits(f32(r.choice([0.0, 0.0, 0.0, 1.0]))),
                0x2C: bits(f32(r.random())),
                0x30: bits(f32(r.choice([0.0, 0.0, 0.0, 1.0]))),
                0x3C: bits(0.5),
            }
            if f == 0:
                inp[0x14] = bits(200.0)
            bytes_ = {0x38: int(r.random() < 0.05), 0x39: r.choice([0, 0, 1]), 0x3A: int(r.random() < 0.1), 0x40: 0}
            for off, v in inp.items():
                e.w32(INP + off, v)
            for off, v in bytes_.items():
                e.wb(INP + off, bytes([v]))
            dt = f32(r.uniform(0.02, 0.1))
            dts.append(dt)
            status.append(f32(min(1.0, max(0.0, rpm_u + r.uniform(-0.05, 0.05)))))
            e.call(0x8576E0, ecx=owner, args=[INP, PLAYER, 0], ret_n=0xC)
            slot_now = words(e.block())
            owner_now = words(e.rb(owner, 0xA4))
            blk = words(blockbuf[-1])
            rpm_u = struct.unpack("<f", struct.pack("<I", blk[0]))[0]
            act, flags = machine_state(e)
            sd = {i * 4: slot_now[i] for i in range(len(slot_now)) if slot_now[i] != prev_slot[i]}
            od = {i * 4: owner_now[i] for i in range(len(owner_now)) if owner_now[i] != prev_owner[i]}
            bd = {i * 4: blk[i] for i in range(len(blk)) if blk[i] != default_block[i]}
            fmt = lambda d: ",".join("%x=%s" % (o, h(v)) for o, v in sorted(d.items()))
            out.append("uframe %d %d | in %s | bytes %s | dt %s | rpm %s | slot %s | owner %s | block %s | active %s | flags %s | rng %s" % (
                q, f, fmt(inp), ",".join("%x=%d" % (o, v) for o, v in sorted(bytes_.items())), h(bits(dt)), h(bits(status[-1])), fmt(sd), fmt(od), fmt(bd),
                ",".join(map(str, act)), "".join(str(x) for x in flags), ",".join(h(e.r32(a)) for a in RNG_ADDR.values())))
            prev_slot, prev_owner = slot_now, owner_now
    return out


def main():
    rows, blocks = bases()
    rows += leaves(random.Random(5))
    rows += callback_rows(random.Random(6), blocks, only=set(sys.argv[2:]) or None)
    rows += machine_rows(random.Random(7), blocks)
    rows += update_rows(random.Random(8), blocks)
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
