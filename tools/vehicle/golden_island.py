"""Golden vectors for the pieces of the Havok island solve 0x6544f0 that can be run alone on a synthetic motion image:
`0x6568f0(timestep, entities, n, 0xd0, out)` ("StBuildAccumulators": one 128-byte accumulator per body, damping applied in place) and
`0x656de0(solverInfo, timestep, accumulators, entities, n, 0xd0)` ("StIntegrate": solver velocities into the motions, positions, quaternions, deactivation counters).
The body images are synthetic; the bytes are the executable's."""
import math
import random
import struct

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


# ---------------------------------------------------------------- the solver 0x6bf460
STREAM = ACC + 0x1000


def _crt_sqrt(e):
    x = e.st[0]
    e.st[0] = math.sqrt(x) if x >= 0 else float("nan") if x == x else x


def _solver_env(r, inp, nbody, steps, micro):
    """Solver info and accumulator array as 0x6544f0 lays them out: a zero accumulator of kind 1, the bodies, a terminator of kind 3."""
    e = Env()
    e.call(0xB77B20)
    e.hook(0x75BBE0, _crt_sqrt, pops=0)  # the C runtime sqrt (switches the control word to 53 bits, fsqrt, restores it); the caller stores the result as binary32
    e.wb(0xD7BFF8, bytes([1]))           # the entry gate of 0x6bf460 (0x6e29b0(0) answered once, docs/25 section 16.4)
    e.wb(ACC, bytes([0xA5]) * 0x1000)
    e.wb(SI, bytes([0xA5]) * 0x200)
    e.w32(SI + 0x114, steps)
    e.w32(SI + 0x118, micro)
    inp.append(("isteps", [steps, micro]))
    pool = [0.5, 1.0, 4.0, 20.0, 200.0, float("nan")]
    sv = [rnd_f(r, 0.0, 30.0), rnd_f(r, 0.5, 1.5), rnd_f(r, 0.5, 1.5), rnd_f(r, 0.0, 1.0)]
    e.wf(SI + 0x0, r.choice(pool) if r.random() < 0.8 else sv[0])
    g = [0.0, rnd_f(r, -4, 0), 0.0, 0.0] if r.random() < 0.7 else [rnd_f(r, -1, 1) for _ in range(4)]
    e.setf(SI, 0x10, g)
    e.wf(SI + 0x30, rnd_f(r, 0.0, 1.0))
    e.wf(SI + 0x40, rnd_f(r, 0.5, 2.0))
    e.wf(SI + 0x120, r.choice([0.125, 0.25, 1.0, rnd_f(r, 0.1, 1.0)]))
    inp.append(("fsi0", e.rf(SI)))
    inp.append(("fsig", g))
    inp.append(("fsik", [e.rf(SI + 0x30), e.rf(SI + 0x40), e.rf(SI + 0x120)]))
    recs = []
    for c in range(4):
        rec = [rnd_f(r, 0.0, 2.0), rnd_f(r, 0.0, 2.0), rnd_f(r, 0.0, 1.0), rnd_f(r, 0.0, 12.0), 0.0, 0.0, 0.0]
        if r.random() < 0.3:
            rec[3] = rec[0] = 0.0
        e.setf(SI, 0x64 + 28 * c, rec[:4])
        recs += rec[:4]
    inp.append(("frec", recs))
    e.wb(ACC, bytes([KIND_ZERO]))
    return e


KIND_ZERO = 1


def _body(e, r, inp, idx, kind):
    base = ACC + 0x80 * idx
    flag = r.randrange(2)
    e.wb(base, bytes([kind, flag]))
    e.w32(base + 4, r.randrange(4))
    mag = r.choice([0.0, 0.05, 0.5, 3.0, 25.0, 400.0])
    for off in (0x10, 0x20):
        v = [f32(rnd_f(r, -1, 1) * mag) for _ in range(4)]
        if r.random() < 0.05:
            v[r.randrange(3)] = r.choice([float("nan"), float("inf"), 5.0e6])
        for k in range(4):
            e.wf(base + off + 4 * k, v[k])
        inp.append(("fb%d_%x" % (idx, off), v))
    inp.append(("ib%d" % idx, [kind, e.r32(base + 4), flag]))
    s = [rnd_f(r, -2, 2) for _ in range(8)]
    for k in range(8):
        e.wf(base + 0x40 + 4 * k, s[k])


def _skeleton_row(r, kinds=None, lane=None, val=None):
    inp = []
    nbody = r.randrange(1, 4)
    steps = r.choice([1, 2, 3, 8, 0])
    micro = r.choice([1, 1, 2, 0])
    if lane is not None:
        steps, micro, nbody = 1, 1, 1
    e = _solver_env(r, inp, nbody, steps, micro)
    for i in range(nbody):
        _body(e, r, inp, i + 1, kinds[i] if kinds else r.choice([0, 0, 1, 2]))
    if lane is not None:
        off = 0x10 if lane < 4 else 0x20
        e.wf(ACC + 0x80 + off + 4 * (lane % 4), val)
        for k, (key, v) in enumerate(inp):
            if key == "fb1_%x" % off:
                v = list(v)
                v[lane % 4] = val
                inp[k] = (key, v)
    e.wb(ACC + 0x80 * (nbody + 1), bytes([3]))
    e.wb(STREAM, bytes(16))
    inp.append(("nbody", nbody))
    e.run_fn(0x6BF460, args=(SI, STREAM, ACC, 0x27800000))
    out = [("a%d_%02x" % (i, o), e.r32(ACC + 0x80 * i + o)) for i in range(nbody + 2) for o in range(0, 0x80, 4)]
    out.append(("ret", e.eax))
    return inp, out


def solve_skeleton(seed=903, n=500):
    """Random islands, then every lane of the two velocities of a full and of a character accumulator NaN, infinite or 5e6."""
    r = random.Random(seed)
    rows = [_skeleton_row(r) for _ in range(n)]
    for kind in (0, 2):
        for lane in range(8):
            for val in (float("nan"), float("inf"), 5.0e6):
                rows.append(_skeleton_row(r, kinds=[kind], lane=lane, val=val))
    return rows


# ---------------------------------------------------------------- the row handlers of 0x6bf460
RES = 0x27800000
ELEM_SIZE = {0x0F: 0x30, 0x10: 0x30, 0x11: 0x30, 0x12: 0x30, 0x13: 0x70, 0x14: 0x70, 0x15: 0x70, 0x16: 0x90}


def _elem(r, ty):
    """Random bytes of an element of type `ty`: floats everywhere, the type in the low byte of the first dword (the builder overwrites that byte)."""
    n = ELEM_SIZE[ty]
    vals = []
    for k in range(n // 4):
        v = rnd_f(r, -2, 2)
        if r.random() < 0.01:
            v = r.choice([float("nan"), float("inf")])
        vals.append(v)
    return vals


def _row_case(r, tys):
    """A solve of one pair of bodies with the elements `tys` in the stream (types repeated as given), steps = micro = 1."""
    inp = []
    e = _solver_env(r, inp, 2, 1, 1)
    kinds = [0, r.choice([0, 0, 1])]
    for i in range(2):
        _body(e, r, inp, i + 1, kinds[i])
        base = ACC + 0x80 * (i + 1)
        inv = [rnd_f(r, 0.0, 2.0), rnd_f(r, 0.0, 2.0), rnd_f(r, 0.0, 2.0), rnd_f(r, 0.0, 1.0)]
        if kinds[i] == 1 and r.random() < 0.5:
            inv = [0.0] * 4
        for k in range(4):
            e.wf(base + 0x30 + 4 * k, inv[k])
        inp.append(("finv%d" % i, inv))
    e.wb(ACC + 0x80 * 3, bytes([3]))
    # stream: header (type 1, accumulator slots 1 and 2, or swapped), elements, end
    swap = r.random() < 0.3
    hdr = bytearray(16)
    hdr[0] = 1
    hdr[1] = r.randrange(256)
    hdr[4:6] = (2 if swap else 1).to_bytes(2, "little")
    hdr[6:8] = (1 if swap else 2).to_bytes(2, "little")
    hdr[8:16] = bytes(r.randrange(256) for _ in range(8))
    stream = bytearray(hdr)
    inp.append(("hdr", [int.from_bytes(hdr[k:k + 4], "little") for k in (0, 4, 8, 12)]))
    for n, ty in enumerate(tys):
        vals = _elem(r, ty)
        raw = bytearray(b"".join(struct.pack("<f", x) for x in vals))
        raw[0] = ty
        if ty == 24:
            raw[0x10:0x14] = r.choice([0, 1]).to_bytes(4, "little")  # the accumulator selector is a 0 / 1 flag
        stream += raw
        inp.append(("el%d" % n, [int.from_bytes(raw[k:k + 4], "little") for k in range(0, len(raw), 4)]))
    stream += bytes(16)
    e.wb(STREAM, bytes(stream))
    res = [rnd_f(r, -1, 1) for _ in range(12)]
    for k, x in enumerate(res):
        e.wf(RES + 4 * k, x)
    inp.append(("fres", res))
    inp.append(("nel", len(tys)))
    e.run_fn(0x6BF460, args=(SI, STREAM, ACC, RES))
    out = [("a%d_%02x" % (i, o), e.r32(ACC + 0x80 * i + o)) for i in range(4) for o in range(0, 0x80, 4)]
    out += [("r%d" % k, e.r32(RES + 4 * k)) for k in range(12)]
    out.append(("ret", e.eax))
    return inp, out


def solve_rows(seed=904, n=60):
    """One file for every ported row type: n cases of 1 to 3 elements of the type, mixed with its neighbours of the same handler."""
    r = random.Random(seed)
    rows = []
    for ty in sorted(ELEM_SIZE):
        for _ in range(n):
            tys = [r.choice([ty, ty]) for _ in range(r.randrange(1, 4))]
            rows.append(_row_case(r, tys))
    return rows
