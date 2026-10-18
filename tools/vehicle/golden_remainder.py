"""Golden vectors for the vehicle remainder of task R3: the debris accumulator `0x8d2600` and the car-to-car proximity pass `0x8c3b30`."""
import random

from emu import f32
from golden import rnd_f
from vmem import BODY, VEH, Env

COLL = 0x2A000000     # collision holder (veh + 0x59c)
MAN = 0x2B000000      # proximity manager: slots at +4 .. +0x80
CAR = 0x2C000000      # 32 car objects, stride 0x10000


def debris(seed=211, n=200):
    """`0x8d2600(holder, a, b, dir)`: the hit count, the largest value and the sum of `clamp01(-0 - dir . forward)`."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.w32(COLL + 4, VEH)
        fwd = [rnd_f(r, -1, 1) for _ in range(3)]
        e.setf(BODY, 0x100, fwd + [0.0])
        dr = [rnd_f(r, -1, 1) for _ in range(3)] + [0.0]
        e.setf(0x2A100000, 0, dr)
        cnt, mx, sm = r.randrange(0, 5), r.choice([0.0, rnd_f(r, 0, 1)]), r.choice([0.0, rnd_f(r, 0, 3)])
        e.w32(COLL + 8, cnt)
        e.wf(COLL + 0x14, mx)
        e.wf(COLL + 0x20, sm)
        e.run_fn(0x8D2600, ecx=COLL, args=[0, 0, 0x2A100000])
        rows.append(([("ffwd", fwd), ("fdir", dr[:3]), ("icount", cnt), ("fmax", mx), ("fsum", sm)], [("ocount", e.r32(COLL + 8)), ("omax", e.rf(COLL + 0x14)), ("osum", e.rf(COLL + 0x20))]))
    return rows


def proximity(seed=223, n=120):
    """`0x8c3b30(manager)`: for every ordered pair of cars the offer made to `0x8d1510` (recorded by a hook), in call order."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        calls = []

        def feed(e_):
            sp = e_.regs["esp"]
            ptr = e_.r32(sp)
            calls.append((e_.regs["ecx"], [e_.rf(ptr + 4 * k) for k in range(3)], e_.rf(sp + 4), e_.rf(sp + 8), e_.rf(sp + 12), e_.r32(sp + 16)))
        e.hook(0x8D1510, feed, pops=0x14)
        present = [r.random() < (0.12 if r.random() < 0.5 else 0.3) for _ in range(32)]
        if sum(present) < 2:
            present[r.randrange(32)] = present[r.randrange(32)] = True
        inp = []
        cars = []
        for k in range(32):
            if not present[k]:
                continue
            base = CAR + 0x10000 * k
            e.w32(MAN + 4 + 4 * k, base)
            pos = [rnd_f(r, -40, 40), rnd_f(r, -2, 2), rnd_f(r, -40, 40)]
            if r.random() < 0.1 and cars:
                pos = list(cars[-1][1])
            fwd = [rnd_f(r, -1, 1) for _ in range(3)]
            sp = rnd_f(r, 0, 60)
            e.setf(base, 0x175C, pos)
            e.setf(base, 0x179C, fwd)
            e.wf(base + 0x17FC, sp)
            cars.append((k, pos, fwd, sp))
            inp += [("islot%d" % k, 1), ("fpos%d" % k, pos), ("ffwd%d" % k, fwd), ("fspd%d" % k, sp)]
        e.run_fn(0x8C3B30, ecx=MAN)
        out = [("ocalls", len(calls))]
        for j, (ecx, d, c, sa, sb, ident) in enumerate(calls):
            out += [("oto%d" % j, (ecx - 0x5D8 - CAR) // 0x10000), ("odelta%d" % j, d), ("ocos%d" % j, c), ("ospa%d" % j, sa), ("ospb%d" % j, sb), ("oid%d" % j, ident)]
        rows.append((inp, out))
    return rows
