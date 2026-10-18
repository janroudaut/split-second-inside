"""Golden vectors for the Havok single-object integration `0x655670(solverInfo, stepInfo, gravityDt, bodies, n, 0xd0)`: the step the
island routine 0x6362f0 ("TtSingleObj") and the setup job 0x65a9d0 ("StSingleObj") give to an island without constraints.
It adds the world's gravity * dt to the linear velocity (dynamic types), applies the damping `max(0, 1 - c dt)` and then does the work of 0x655040.
Motion types 0..5 (dynamic), 6 (keyframed), 7 (fixed), 9 (character); type 8 (gyroscopic term) and the deactivation bookkeeping are not covered."""
import random

from emu import f32, bits
from golden import rnd_f
from vmem import Env
import golden_motion as gm

M, ARR, INFO = gm.M, gm.ARR, gm.INFO
GDT = 0x27200000
SI = 0x27300000
OUT = gm.OUT_WORDS


def single_step(seed=811, n=400):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.w32(ARR, M - 0xD0)
        e.wb(SI, bytes(0x400))
        inp = []

        def F(key, off, vals):
            e.setf(M, off, vals)
            inp.append((key, list(vals) if isinstance(vals, (list, tuple)) else vals))
        mag = r.choice([0.0, 0.01, 1.0, 10.0, 60.0, 400.0, 3000.0])
        wmag = r.choice([0.0, 0.01, 0.5, 3.0, 20.0, 150.0, 900.0])
        F("fpos", 0x60, [rnd_f(r, -500, 500), rnd_f(r, -50, 50), rnd_f(r, -500, 500), rnd_f(r, 0, 1)])
        F("fquat", 0x80, gm.quat(r))
        F("fcom", 0x90, r.choice([[0.0, 0.0, 0.0], [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -1, 1)]]))
        F("fvel", 0xD0, [rnd_f(r, -1, 1) * mag, rnd_f(r, -1, 1) * mag, rnd_f(r, -1, 1) * mag, 0.0])
        F("fang", 0xE0, [rnd_f(r, -1, 1) * wmag, rnd_f(r, -1, 1) * wmag, rnd_f(r, -1, 1) * wmag, 0.0])
        e.wb(M + 0xBC, bytes([r.choice([150, 180, 200, 215, 230]), r.choice([150, 180, 200, 215, 230])]))
        inp.append(("ilimits", int.from_bytes(e.rb(M + 0xBC, 2), "little")))
        dt = r.choice([f32(1 / 60), f32(1 / 120), f32(1 / 30), 0.5, rnd_f(r, 0.001, 0.05)])
        t0 = rnd_f(r, 0, 100)
        e.setf(INFO, 0, [t0, f32(t0 + dt), dt, f32(1.0 / dt)])
        inp.append(("fstep", [t0, f32(t0 + dt), dt, f32(1.0 / dt)]))
        typ = r.choice([0, 1, 2, 3, 4, 5, 6, 7, 9])
        e.wb(M + 8, bytes([typ]))
        inp.append(("itype", typ))
        pool = [0.0, 0.05, 0.1, 0.5, 2.0, 5.0, 100.0, float("nan"), float("inf")]
        damp = [r.choice(pool), r.choice(pool)]
        F("fdamp", 0xB4, damp)
        g = [rnd_f(r, -1, 1) * r.choice([0.0, 0.3, 5.0]), rnd_f(r, -20, 0), rnd_f(r, -1, 1) * r.choice([0.0, 0.3]), 0.0]
        e.setf(GDT, 0, g)
        inp.append(("fgrav", g))
        if r.random() < 0.03:
            e.wf(M + 0xD0, float("nan"))
            inp[3] = ("fvel", [float("nan")] + inp[3][1][1:])
        e.run_fn(0x655670, args=(SI, INFO, GDT, ARR, 1, 0xD0))
        rows.append((inp, [("o%02x" % off, e.r32(M + off)) for off in OUT]))
    return rows
