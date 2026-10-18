"""Golden vectors for the Havok motion integration step `0x655040(stepInfo, bodies, n, 0xd0)` (hkSweptTransformUtil-style
`stepMotionState`) run on the original bytes: position, quaternion, velocity clamps, swept-rotation words, rotation matrix, origin."""
import math
import random
import struct

from emu import f32, bits
from golden import rnd_f
from vmem import Env

M = 0x26000000       # motion object (body + 0xd0)
ARR = 0x27000000     # array of body pointers
INFO = 0x27100000    # step info: t0, t1, dt, 1/dt
OUT_WORDS = list(range(0x10, 0x40, 4)) + [0x40, 0x44, 0x48, 0x4C, 0x50, 0x54, 0x58, 0x5C, 0x60, 0x64, 0x68, 0x6C, 0x70, 0x74, 0x78, 0x7C, 0x80, 0x84, 0x88, 0x8C,
                                           0xA0, 0xA4, 0xA8, 0xAC, 0xD0, 0xD4, 0xD8, 0xDC, 0xE0, 0xE4, 0xE8, 0xEC]


def quat(r):
    q = [r.uniform(-1, 1) for _ in range(4)]
    n = math.sqrt(sum(x * x for x in q))
    return [f32(x / n) for x in q]


def motion_step(seed=401, n=300):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.w32(ARR, M - 0xD0)
        inp = []

        def F(key, off, vals):
            e.setf(M, off, vals)
            inp.append((key, list(vals) if isinstance(vals, (list, tuple)) else vals))
        mag = r.choice([0.0, 0.01, 1.0, 10.0, 60.0, 400.0, 3000.0])
        wmag = r.choice([0.0, 0.01, 0.5, 3.0, 20.0, 150.0, 900.0])
        F("fpos", 0x60, [rnd_f(r, -500, 500), rnd_f(r, -50, 50), rnd_f(r, -500, 500), rnd_f(r, 0, 1)])
        F("fquat", 0x80, quat(r))
        F("fcom", 0x90, r.choice([[0.0, 0.0, 0.0], [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -1, 1)]]))
        F("fvel", 0xD0, [rnd_f(r, -1, 1) * mag, rnd_f(r, -1, 1) * mag, rnd_f(r, -1, 1) * mag, 0.0])
        F("fang", 0xE0, [rnd_f(r, -1, 1) * wmag, rnd_f(r, -1, 1) * wmag, rnd_f(r, -1, 1) * wmag, 0.0])
        e.wb(M + 0xBC, bytes([r.choice([150, 180, 200, 215, 230]), r.choice([150, 180, 200, 215, 230])]))
        inp.append(("ilimits", int.from_bytes(e.rb(M + 0xBC, 2), "little")))
        dt = r.choice([f32(1 / 60), f32(1 / 120), f32(1 / 30), rnd_f(r, 0.001, 0.05)])
        t0 = rnd_f(r, 0, 100)
        e.setf(INFO, 0, [t0, f32(t0 + dt), dt, f32(1.0 / dt)])
        inp.append(("fstep", [t0, f32(t0 + dt), dt, f32(1.0 / dt)]))
        if r.random() < 0.03:
            e.wf(M + 0xD0, float("nan"))
            inp[3] = ("fvel", [float("nan")] + inp[3][1][1:])
        e.run_fn(0x655040, args=(INFO, ARR, 1, 0xD0))
        out = [("o%02x" % off, e.r32(M + off)) for off in OUT_WORDS]
        rows.append((inp, out))
    return rows
