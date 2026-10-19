"""Golden vectors for the Tonic state engine (docs/42 section 8): the parser `0x8560e0` on three real bundles, then the state callbacks on
perturbed copies of those blocks. Usage: golden_state.py OUT.tsv [function...]. Run with `ulimit -v` and `timeout`.

Rows:  base CAR  w0 w1 ... (498 words)      block after the executable's parser read CAR's bundle
       params CAR name=value ...            what the parser was given
       case FN BASE seed | in off=val,... | out off=val,... | rng a,c,d,t | ret eax,st0
"""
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


def main():
    rows, blocks = bases()
    rows += leaves(random.Random(5))
    rows += callback_rows(random.Random(6), blocks, only=set(sys.argv[2:]) or None)
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
