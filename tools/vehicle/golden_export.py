"""Golden vectors for the export pass 0x6dd940(solverInfo, results, stream, accumulators) of the Havok island solve (docs/25 section 18): it walks the stream the solver
walked and writes, per row, the accumulated impulse and a residual into the property records of the contacts (or the friction cache of the constraint), and counts the
rows that reached 0.99 of their impulse limit (events written over the stream from +0x10). Synthetic images; the bytes are the executable's."""
import random
import struct

from emu import f32
from golden import rnd_f
from vmem import Env
import golden_island as gi

SI, ACC, STREAM, RES = gi.SI, gi.ACC, gi.STREAM, gi.RES
OUTP = 0x27900000          # property array of the header
OUTF = 0x27A00000          # friction caches, 0x40 bytes per element
SIZES = {0x0F: 0x30, 0x10: 0x30, 0x11: 0x30, 0x12: 0x30, 0x13: 0x70, 0x14: 0x70, 0x15: 0x70, 0x16: 0x90}
PTR_WORD = {0x15: 26, 0x16: 35}
NRES = {0x0F: 1, 0x10: 1, 0x11: 1, 0x12: 1, 0x13: 2, 0x14: 2, 0x15: 3, 0x16: 4}


def case(r, tys):
    e = Env()
    inp = []
    e.wb(SI, bytes([0xA5]) * 0x200)
    e.wb(ACC, bytes([0xA5]) * 0x400)
    e.wb(OUTP, bytes([0xA5]) * 0x100)
    e.wb(OUTF, bytes([0xA5]) * 0x400)
    e.wb(STREAM, bytes([0x5A]) * 0x400)
    vals = {"s50": rnd_f(r, 0.5, 2.0), "s58": rnd_f(r, 0.5, 6.0), "s10c": r.choice([f32(1 / 480), f32(1 / 60), rnd_f(r, 0.001, 0.05)])}
    for key, off in (("s50", 0x50), ("s58", 0x58), ("s10c", 0x10C)):
        e.wf(SI + off, vals[key])
        inp.append(("f" + key, vals[key]))
    it = r.choice([1, 8])
    e.w32(SI + 0x114, it)
    inp.append(("iit", it))
    for i in (1, 2):
        base = ACC + 0x80 * i
        e.wb(base, bytes([r.choice([0, 0, 1])]))
        for off in (0x10, 0x20):
            v = [rnd_f(r, -3, 3) for _ in range(4)]
            for k in range(4):
                e.wf(base + off + 4 * k, v[k])
            inp.append(("fb%d_%x" % (i, off), v))
        inv = [rnd_f(r, 0.0, 2.0) for _ in range(4)]
        for k in range(4):
            e.wf(base + 0x30 + 4 * k, inv[k])
        inp.append(("finv%d" % i, inv))
        pos = [rnd_f(r, -4, 4) for _ in range(4)]
        for k in range(4):
            e.wf(base + 0x40 + 4 * k, pos[k])
        inp.append(("fpos%d" % i, pos))
        rot = [rnd_f(r, -1, 1) for _ in range(12)]
        for k in range(12):
            e.wf(base + 0x50 + 4 * k, rot[k])
        inp.append(("frot%d" % i, rot))
    hdr = bytearray(16)
    hdr[0] = 1
    stride = r.choice([0x14, 0x18, 0x10])
    hdr[1] = stride
    hdr[4:6] = (1).to_bytes(2, "little")
    hdr[6:8] = (2).to_bytes(2, "little")
    hdr[8:12] = (0 if r.random() < 0.1 else OUTP).to_bytes(4, "little")
    hdr[12:16] = r.randrange(1 << 32).to_bytes(4, "little")
    stream = bytearray(hdr)
    inp.append(("hdr", [int.from_bytes(hdr[k:k + 4], "little") for k in (0, 4, 8, 12)]))
    for n, ty in enumerate(tys):
        words = []
        for k in range(SIZES[ty] // 4):
            v = rnd_f(r, -2, 2)
            if r.random() < 0.01:
                v = r.choice([float("nan"), float("inf")])
            words.append(v)
        raw = bytearray(b"".join(struct.pack("<f", x) for x in words))
        raw[0] = ty
        if ty in (0x11, 0x12):
            lim = r.choice([0.5, 1.0, 3.0, 100.0])
            raw[0x2C:0x30] = struct.pack("<f", lim)
        if ty in PTR_WORD:
            raw[4 * PTR_WORD[ty]:4 * PTR_WORD[ty] + 4] = (OUTF + 0x40 * n).to_bytes(4, "little")
        stream += raw
        inp.append(("el%d" % n, [int.from_bytes(raw[k:k + 4], "little") for k in range(0, len(raw), 4)]))
    stream += bytes(16)
    e.wb(STREAM, bytes(stream))
    res = []
    for k in range(16):
        v = rnd_f(r, -3, 3)
        if k < 4 and r.random() < 0.3:
            v = r.choice([0.0, 1.0, 5.0, 200.0])
        res.append(v)
        e.wf(RES + 4 * k, v)
    inp.append(("fres", res))
    inp.append(("nel", len(tys)))
    e.run_fn(0x6DD940, args=(SI, RES, STREAM, ACC))
    out = [("w%02x" % (4 * k), e.r32(OUTP + 4 * k)) for k in range(0x40)]
    out += [("g%03x" % (4 * k), e.r32(OUTF + 4 * k)) for k in range(0x40 * 2)]
    out += [("e%02x" % (4 * k), e.r32(STREAM + 4 * k)) for k in range(0x10 // 4 + 4 * 4)]
    out.append(("ret", e.eax))
    return inp, out


def export_rows(seed=924, n=40):
    r = random.Random(seed)
    rows = []
    for ty in sorted(SIZES):
        for _ in range(n):
            tys = [ty] * r.randrange(1, 4)
            if r.random() < 0.3:
                tys += [r.choice(sorted(SIZES))]
            rows.append(case(r, tys[:4]))
    return rows
