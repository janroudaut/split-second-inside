"""Golden vectors for the pieces of the Havok island solve 0x6544f0 that can be run alone on a synthetic motion image:
`0x6568f0(timestep, entities, n, 0xd0, out)` ("StBuildAccumulators": one 128-byte accumulator per body, damping applied in place) and
`0x656de0(solverInfo, timestep, accumulators, entities, n, 0xd0)` ("StIntegrate": solver velocities into the motions, positions, quaternions, deactivation counters).
The body images are synthetic; the bytes are the executable's."""
import random

from emu import f32, bits
from golden import rnd_f
from vmem import Env
import golden_motion as gm

M = gm.M
ARR = gm.ARR
TS = 0x27100000          # timestep: t0 at +0, dt at +8 (t0, t1, dt, 1/dt)
ACC = 0x27400000         # accumulator array
OUTA = 0x27500000
SI = 0x27600000          # solver info (world + 0x1a0)
FILL = 0xA5A5A5A5
TYPES = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
INMASS = [0.0, 0.0, 0.002, 0.01, 0.5, 4.0, float("inf")]


def _motion(e, r, inp):
    """Random motion image at M: matrix, transforms, damping, inverse mass / inertia, velocities."""
    def F(key, off, vals):
        e.setf(M, off, vals)
        inp.append((key, list(vals) if isinstance(vals, (list, tuple)) else vals))
    q = gm.quat(r)
    F("fquat", 0x80, q)
    F("fpq", 0x70, gm.quat(r))
    F("fpos", 0x60, [rnd_f(r, -500, 500), rnd_f(r, -50, 50), rnd_f(r, -500, 500), rnd_f(r, 0, 4)])
    F("fprev", 0x50, [rnd_f(r, -500, 500), rnd_f(r, -50, 50), rnd_f(r, -500, 500), rnd_f(r, 0, 4)])
    rot = [rnd_f(r, -1, 1) for _ in range(12)]
    F("frot", 0x10, rot)
    F("forg", 0x40, [rnd_f(r, -500, 500), rnd_f(r, -50, 50), rnd_f(r, -500, 500), rnd_f(r, 0, 4)])
    F("fcom", 0x90, [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -1, 1), 0.0])
    F("fb0", 0xB0, r.choice([0.0, 0.5, 1.0, 3.0, 10.0]))
    pool = [0.0, 0.05, 0.1, 0.5, 2.0, 5.0, 100.0, float("nan"), float("inf")]
    F("fdamp", 0xB4, [r.choice(pool), r.choice(pool)])
    F("fim", 0xC0, [rnd_f(r, 0, 3), rnd_f(r, 0, 3), rnd_f(r, 0, 3), r.choice(INMASS)])
    mag = r.choice([0.0, 0.01, 1.0, 10.0, 60.0, 400.0, 3000.0, 2.0e6])
    wmag = r.choice([0.0, 0.01, 0.5, 3.0, 20.0, 150.0, 900.0, 2.0e6])
    F("fvel", 0xD0, [rnd_f(r, -1, 1) * mag, rnd_f(r, -1, 1) * mag, rnd_f(r, -1, 1) * mag, 0.0])
    F("fang", 0xE0, [rnd_f(r, -1, 1) * wmag, rnd_f(r, -1, 1) * wmag, rnd_f(r, -1, 1) * wmag, 0.0])
    return q


def _step(e, r, inp):
    dt = r.choice([f32(1 / 60), f32(1 / 120), f32(1 / 30), 0.5, rnd_f(r, 0.001, 0.05)])
    t0 = rnd_f(r, 0, 100)
    v = [t0, f32(t0 + dt), dt, f32(1.0 / dt)]
    e.setf(TS, 0, v)
    inp.append(("fstep", v))
    return dt


def accumulators(seed=901, n=400):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Env()
        e.w32(ARR, M - 0xD0)
        e.wb(ACC, bytes([0xA5]) * 0x100)
        inp = []
        typ = r.choice(TYPES)
        e.wb(M + 8, bytes([typ]))
        inp.append(("itype", typ))
        _motion(e, r, inp)
        e.wb(M + 0xBE, bytes([r.randrange(8)]))
        inp.append(("ibe", e.rb(M + 0xBE, 1)[0]))
        # interpolation between the two transforms: t0 inside and outside [prev time, pos time]
        _step(e, r, inp)
        e.run_fn(0x6568F0, args=(TS, ARR, 1, 0xD0, ACC))
        out = [("a%02x" % o, e.r32(ACC + o)) for o in range(0, 0x80, 4)]
        out += [("m%02x" % o, e.r32(M + o)) for o in (0xD0, 0xD4, 0xD8, 0xDC, 0xE0, 0xE4, 0xE8, 0xEC)]
        out.append(("ret", e.eax - ACC))
        rows.append((inp, out))
    return rows


def _acc(e, r, inp):
    """Accumulator after the solver: final velocities at +0x10 / +0x20, averaged ones at +0x40 / +0x50, inverse inertia is read from the motion."""
    mags = [0.0, 0.01, 1.0, 10.0, 60.0, 400.0, 3000.0, 2.0e6, float("inf"), float("nan")]
    wm = [0.0, 0.01, 0.5, 3.0, 20.0, 150.0, 900.0, 2.0e6]

    def vec(key, off, mag):
        v = [rnd_f(r, -1, 1) * mag for _ in range(3)] + [rnd_f(r, -1, 1) * r.choice([0.0, 1.0])]
        if r.random() < 0.02:
            v[r.randrange(3)] = r.choice([float("nan"), float("inf"), -float("inf")])
        v = [f32(x) for x in v]
        for k, x in enumerate(v):
            e.wf(ACC + off + 4 * k, x)
        inp.append((key, v))
    vec("facc10", 0x10, r.choice(mags[:8]))
    vec("facc20", 0x20, r.choice(wm))
    vec("facc40", 0x40, r.choice(mags[:8] + mags[:5]))
    vec("facc50", 0x50, r.choice(wm))


def _row(r, typ=None, lane=None, val=None, zero_quat=False):
    e = Env()
    e.call(0xB77B20)      # static initialiser of the reset vector at 0xd7a6d0
    e.w32(ARR, M - 0xD0)
    inp = []
    if typ is None:
        typ = r.choice(TYPES)
    e.wb(M + 8, bytes([typ]))
    inp.append(("itype", typ))
    _motion(e, r, inp)
    if zero_quat:
        e.setf(M, 0x80, [0.0, 0.0, 0.0, 0.0])
        inp[1] = ("fquat", [0.0, 0.0, 0.0, 0.0])
    cls = r.randrange(4)
    e.wb(M + 0xBE, bytes([cls]))
    inp.append(("ibe", cls))
    lim = [r.choice([0, 20, 60, 100, 127, 150, 200]), r.choice([0, 20, 60, 100, 127, 150, 200])]
    e.wb(M + 0xBC, bytes(lim))
    inp.append(("ilimits", lim[0] | lim[1] << 8))
    _acc(e, r, inp)
    if lane is not None:
        key, off = ("facc40", 0x40) if lane < 4 else ("facc50", 0x50)
        for k, (kk, v) in enumerate(inp):
            if kk == key:
                v = list(v)
                v[lane % 4] = val
                inp[k] = (kk, v)
                e.wf(ACC + off + 4 * (lane % 4), val)
    _step(e, r, inp)
    cnt = r.choice([0, 1, 2, 3, 3, 3, 7, 7, 11, 15, 15, 15, 15, 31, 0xFE, 0xFF, 0xFF, r.randrange(256)])
    e.wb(M + 9, bytes([cnt]))
    inp.append(("icnt", cnt))
    hist = [r.randrange(1 << 16) if r.random() < 0.3 else r.choice([0, 0x7F, 0x40, 0x3F, 0x4040, 0x8000 | 0x41]) for _ in range(2)]
    for k in range(2):
        e.wb(M + 0xA + 2 * k, hist[k].to_bytes(2, "little"))
    inp.append(("ihist", hist))
    refpos = []
    for k in range(2):
        p = e.getf(M, 0x60, 3)
        if r.random() < 0.7:
            p = [f32(x + r.choice([0.0, 0.0, 0.01, 0.5, 20.0])) for x in p]
        v = p + [r.choice([0.0, 0.5, 1e3, 1e8, float("nan")])]
        e.setf(M, 0xF0 + 16 * k, v)
        refpos.append(v)
    inp.append(("fref0", refpos[0]))
    inp.append(("fref1", refpos[1]))
    refq = [r.getrandbits(32) if r.random() < 0.5 else 0x80808080 + r.choice([0, 0x01000000, 0x00010000, 0x7F000000]) & 0xFFFFFFFF for _ in range(2)]
    q = e.getf(M, 0x80, 4)
    if r.random() < 0.6:
        refq[r.randrange(2)] = _pack([f32(x + r.choice([0.0, 0.005])) for x in q], e)
    for k in range(2):
        e.w32(M + 0x110 + 4 * k, refq[k])
    inp.append(("iq", refq))
    sipos = [r.choice([0.0, 1e-6, 1e-4, 0.01, 0.25, 4.0, float("nan")]) for _ in range(2)]
    siq = [r.choice([0, 0x3A83, 0x3C23, 0x3D4C, 0x3F80, 0x7FC0, 0xBF80]) for _ in range(2)]
    sib = [r.randrange(4), r.randrange(4)]
    rec = SI + 0x64 + 28 * cls
    for k in range(2):
        e.wf(rec + 0x10 + 4 * k, sipos[k])
        e.wb(rec + 0x18 + 2 * k, siq[k].to_bytes(2, "little"))
        e.wb(SI + 0x125 + k, bytes([sib[k]]))
    inp.append(("sipos", sipos))
    inp.append(("siq", siq))
    inp.append(("sib", sib))
    e.run_fn(0x656DE0, args=(SI, TS, ACC, ARR, 1, 0xD0))
    offs = [0x8, 0xC] + list(range(0x10, 0x90, 4)) + [0xA0, 0xA4, 0xA8, 0xAC] + list(range(0xD0, 0xF0, 4)) + list(range(0xF0, 0x118, 4))
    out = [("o%02x" % o, e.r32(M + o)) for o in offs]
    out.append(("ret", e.eax))
    return inp, out


def integrate(seed=902, n=600):
    """Random rows, then targeted ones: every lane of the two averaged velocity vectors NaN or infinite (sanity reset), a zero quaternion (norm 0)."""
    r = random.Random(seed)
    rows = [_row(r) for _ in range(n)]
    for typ in (2, 0):
        for lane in range(8):
            for val in (float("nan"), float("inf"), 5.0e6):
                rows.append(_row(r, typ=typ, lane=lane, val=val))
    for typ in (2, 3, 6):
        rows.append(_row(r, typ=typ, zero_quat=True))
    return rows


def _pack(q, e):
    e2 = Env()
    for k, x in enumerate(q):
        e2.wf(0x28000000 + 4 * k, x)
    e2.run_fn(0x6679F0, args=(0x28000000,))
    return e2.eax
