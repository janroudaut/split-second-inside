"""Golden vectors for the contact Jacobian builder 0x6dbee0(constraint, context, header, &cursor) of the Havok island solve (docs/25 section 17).

The images are synthetic; the bytes are the executable's. Outputs: the stream the builder wrote (words from the cursor start), the new cursor, and the constraint image
(the builder writes back into it)."""
import math
import random

from emu import f32
from golden import rnd_f
from vmem import Env

C = 0x28100000          # constraint: 0x30-byte header, 32-byte points, then the property records
CTX = 0x28200000        # builder context
A = 0x28300000          # solver bodies
B = 0x28400000
OUT = 0x28500000        # stream
CUR = 0x28600000        # the cursor variable
CWORDS = 0x50           # constraint words (0x140 bytes)
XWORDS = 0x18           # context words (0x60 bytes)
BWORDS = 0x20           # solver body words (0x80 bytes)
OWORDS = 0xA0           # stream words compared (0x280 bytes); the cursor starts at byte 0x40 so the rows before it exist
CAP = 4                 # capacity word [c+6]: the property records start at c + 0x30 + 32 * CAP


def _crt_sqrt(e):
    x = e.st[0]
    e.st[0] = math.sqrt(x) if x >= 0 else float("nan") if x == x else x


def _body(e, base, r, flag):
    e.wb(base + 1, bytes([flag]))
    inv = [rnd_f(r, 0.0, 3.0), rnd_f(r, 0.0, 3.0), rnd_f(r, 0.0, 3.0), rnd_f(r, 0.0, 1.0)]
    if r.random() < 0.2:
        inv = [0.0] * 4
    e.setf(base, 0x30, inv)
    e.setf(base, 0x40, [rnd_f(r, -5, 5), rnd_f(r, -5, 5), rnd_f(r, -5, 5), 0.0])
    for row in range(3):
        e.setf(base, 0x50 + 0x10 * row, [rnd_f(r, -1, 1), rnd_f(r, -1, 1), rnd_f(r, -1, 1), 0.0])
    return inv


def _vec(r, mag=1.0):
    return [rnd_f(r, -1, 1) * mag for _ in range(3)]


def case(r, n=None, hdr=None, fa=None, fb=None, flags=None, normal=None, avg_small=False, same_pos=False):
    e = Env()
    e.call(0xB77B20)
    e.hook(0x75BBE0, _crt_sqrt, pops=0)
    inp = []
    n = n or r.choice([1, 1, 2, 2, 3, 4])
    hdr = r.randrange(2) if hdr is None else hdr
    fa = r.randrange(2) if fa is None else fa
    fb = r.randrange(2) if fb is None else fb
    stride = r.choice([0x14, 0x18, 0x20])
    e.wb(OUT, bytes([0xA5]) * (OWORDS * 4 + 0x100))
    e.w32(CUR, OUT + 0x40)
    e.w32(CTX + 0x30, A)
    e.w32(CTX + 0x34, B)
    _body(e, A, r, fa)
    _body(e, B, r, fb)
    cx = [rnd_f(r, -1, 1), r.choice([-0.5, 0.0, 0.05, 1.0, rnd_f(r, -3, 3)]), rnd_f(r, 0.1, 2.0), rnd_f(r, 0.5, 2.0), rnd_f(r, 0.0, 1.0), rnd_f(r, 0.1, 1.0)]
    e.wf(CTX + 0x0C, cx[1])
    e.wf(CTX + 0x18, cx[2])
    e.wf(CTX + 0x1C, cx[3])
    e.wf(CTX + 0x20, cx[4] + 0.5)
    e.wf(CTX + 0x24, cx[5])
    e.w32(CTX + 0x48, r.getrandbits(32))
    e.w32(CTX + 0x50, r.getrandbits(32))
    e.w32(CTX + 0x54, r.getrandbits(32))
    e.wb(C, bytes(0x30))
    e.wb(C + 4, n.to_bytes(2, "little"))
    e.wb(C + 6, CAP.to_bytes(2, "little"))
    e.wb(C + 0xA, bytes([stride]))
    axis = r.randrange(3)
    e.wb(C + 0x12, axis.to_bytes(2, "little"))
    cflags = 4 if same_pos else r.choice([0, 4, 4, 0x24, 1])
    e.wb(C + 0x10, cflags.to_bytes(2, "little"))
    e.wf(C + 0x14, r.choice([0.0, 0.5, 2.0]))
    e.setf(C, 0x1C, [rnd_f(r, -1, 1)])
    e.setf(C, 0x24, [rnd_f(r, 0.1, 2.0)])
    e.setf(C, 0x2C, [rnd_f(r, 0.1, 2.0)])
    base_n = normal or _vec(r)
    pos0 = _vec(r, 3.0)
    for k in range(n):
        pos = pos0 if same_pos else _vec(r, 3.0)
        nrm = base_n if r.random() < 0.7 else [f32(x + rnd_f(r, -0.2, 0.2)) for x in base_n]
        if avg_small:
            nrm = [f32(x * (-1) ** k) for x in base_n]
        dist = r.choice([rnd_f(r, -0.05, 0.05), rnd_f(r, -0.5, 0.5), 0.0])
        e.setf(C, 0x30 + 32 * k, pos)
        e.setf(C, 0x40 + 32 * k, nrm + [dist])
    props = []
    for k in range(n):
        pb = C + 0x30 + 32 * CAP + stride * k
        fl = r.choice([0, 0, 1, 2, 3]) if flags is None else flags[k]
        if k == 0:
            fl &= ~2
        idx = r.randrange(256)
        lim = r.choice([0, 0, 1, 5, 20, 63])
        p = r.choice([0.0, rnd_f(r, -1, 1), rnd_f(r, 0, 3), -0.02])
        q = r.choice([rnd_f(r, -1, 1), 0.0, rnd_f(r, 0, 0.5)])
        s = rnd_f(r, 0, 2)
        e.setf(pb, 0, [s])
        e.setf(pb, 4, [q])
        e.wb(pb + 0xC, bytes([idx, 0, lim, fl]))
        e.setf(pb, 0x10, [p])
        props.append([s, q, p, idx | lim << 16 | fl << 24])
    inp.append(("ihdr", hdr))
    inp.append(("xin", [e.r32(CTX + 4 * k) for k in range(XWORDS)]))
    inp.append(("ain", [e.r32(A + 4 * k) for k in range(BWORDS)]))
    inp.append(("bin", [e.r32(B + 4 * k) for k in range(BWORDS)]))
    inp.append(("cin", [e.r32(C + 4 * k) for k in range(CWORDS)]))
    e.run_fn(0x6DBEE0, args=(C, CTX, hdr, CUR))
    cur = e.r32(CUR)
    out = [("cur", cur - OUT)]
    out += [("c%02x" % (4 * k), e.r32(C + 4 * k)) for k in range(CWORDS)]
    out += [("o%03x" % (4 * k), e.r32(OUT + 4 * k)) for k in range(OWORDS)]
    return inp, out


def contact(seed=911, n=700):
    r = random.Random(seed)
    rows = [case(r) for _ in range(n)]
    for npts in (1, 2, 3):
        for fa in (0, 1):
            for fb in (0, 1):
                for hdr in (0, 1):
                    rows.append(case(r, n=npts, hdr=hdr, fa=fa, fb=fb))
    for axis_n in ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [0.6, -0.8, 0.0], [0.0, 0.6, -0.8], [0.3, 0.2, 0.9]):
        for _ in range(8):
            rows.append(case(r, normal=axis_n))
    for _ in range(40):
        rows.append(case(r, n=2, avg_small=True))
    for npts in (2, 3):
        for _ in range(6):
            rows.append(case(r, n=npts, same_pos=True))
    return rows


# ---------------------------------------------------------------- the post-processing 0x65e760 (modifier atoms, 2 x 2 blocks)
ATOM = 0x28700000
STREAM_ROW = {0x0F: 0x30, 0x10: 0x30, 0x11: 0x30, 0x12: 0x30, 0x13: 0x70, 0x14: 0x70, 0x15: 0x70}
SWORDS = 0x60           # stream words compared (the header, up to four rows)


def post_case(r, kinds=None):
    """A constraint of n points with modifier atoms, a stream of rows of the given types after a 16-byte header, then the post-processing."""
    e = Env()
    e.call(0xB77B20)
    e.w32(CTX + 0x30, A)
    e.w32(CTX + 0x34, B)
    _body(e, A, r, r.randrange(2))
    _body(e, B, r, r.randrange(2))
    e.wf(CTX + 0x20, rnd_f(r, 0.3, 1.5))
    n = r.choice([2, 3, 4])
    stride = r.choice([0x14, 0x18, 0x20])
    e.wb(C, bytes(0x30))
    e.wb(C + 4, n.to_bytes(2, "little"))
    e.wb(C + 6, CAP.to_bytes(2, "little"))
    e.wb(C + 0xA, bytes([stride]))
    mode = r.choice(["all", "all", "all", "none", "mixed"])
    for k in range(n):
        pos = _vec(r, 3.0)
        nrm = _vec(r)
        e.setf(C, 0x30 + 32 * k, pos)
        e.setf(C, 0x40 + 32 * k, nrm + [rnd_f(r, -0.2, 0.2)])
    atoms = []
    j = 0
    for k in range(n):
        ptr = 0 if mode == "none" or (mode == "mixed" and r.random() < 0.4) else ATOM + 0x20 * k
        e.w32(C + 0x30 + 32 * CAP + stride * j + 8, ptr)
        if ptr:
            j += 1
        en = 0 if r.random() < 0.2 else 1
        e.wb(ATOM + 0x20 * k, bytes([0, 0, 0, 0, en, r.choice([0, r.randrange(64)]), r.choice([0, r.randrange(64), 255])]))
    if mode == "mixed":
        pass
    kinds = kinds or r.choice([[0x0F], [0x0F, 0x0F], [0x13], [0x0F, 0x13], [0x13, 0x0F], [0x0F, 0x0F, 0x0F], [0x10, 0x13], [0x0F, 0x11, 0x0F], [0x13, 0x13], [0x15], [0x0F, 0x14]])
    e.wb(OUT, bytes([0xA5]) * (SWORDS * 4 + 0x100))
    off = 0x10
    for t in kinds:
        vals = [rnd_f(r, -2, 2) for _ in range(STREAM_ROW[t] // 4)]
        for k in range(len(vals)):
            e.wf(OUT + off + 4 * k, vals[k])
        e.wb(OUT + off, bytes([t]))
        off += STREAM_ROW[t]
    end = OUT + off
    inp = [("ihdr", mode == "mixed")]
    inp.append(("xin", [e.r32(CTX + 4 * k) for k in range(XWORDS)]))
    inp.append(("ain", [e.r32(A + 4 * k) for k in range(BWORDS)]))
    inp.append(("bin", [e.r32(B + 4 * k) for k in range(BWORDS)]))
    inp.append(("cin", [e.r32(C + 4 * k) for k in range(CWORDS)]))
    inp.append(("atm", [e.r32(ATOM + 4 * k) for k in range(8 * 4)]))
    inp.append(("sin", [e.r32(OUT + 4 * k) for k in range(SWORDS)]))
    inp.append(("send", end - OUT))
    e.run_fn(0x65E760, args=(C, CTX, OUT, end))
    out = [("s%03x" % (4 * k), e.r32(OUT + 4 * k)) for k in range(SWORDS)]
    return inp, out


def post(seed=912, n=500):
    r = random.Random(seed)
    rows = [post_case(r) for _ in range(n)]
    for kinds in ([0x0F, 0x0F], [0x13], [0x14], [0x0F, 0x13], [0x13, 0x0F]):
        for _ in range(20):
            rows.append(post_case(r, kinds=kinds))
    return rows


# ---------------------------------------------------------------- the entry gate 0x6e29b0(mode, component): the Havok key check
KEYSTR = 0xBCA558
KEYWORD = 0xBCA570
PRODUCTS = 0xBFDD7C


def key_hash(text, product):
    h = 0
    raw = text.encode()
    for ch in (list(raw[1:]) + [0]) if raw else []:
        h = (h * 23 + (ch - 256 if ch > 127 else ch)) & 0xFFFFFFFF
    return (h ^ product) & 0x7FFFFFFF


def gate_case(r, shipped=False):
    """One call of the gate; `mode` is its only argument (the product class the caller asks for)."""
    e = Env()
    products = [e.r32(PRODUCTS + 4 * k) for k in range(12)]
    first = r.choice(["CLIENT", "PhAn", "X"])
    mid = r.choice(["PhAn", "Prime", "FX", "Abc"])
    last = r.choice(["BlackRockSS", "x", "Zed9"])
    text = "%s.%s.%s" % (first, mid, last)
    if shipped:
        text = "CLIENT.PhAn.BlackRockSS"
        first, mid, last = text.split(".")
    p = r.randrange(12)
    word = key_hash(last, products[p])
    if shipped:
        word = e.r32(KEYWORD)
    kind = r.choice(["match", "match", "wrong", "time", "late", "early"]) if not shipped else "match"
    now = r.choice([1700000000, 0x01000000, 0x7FFFFF00])
    if kind == "wrong":
        word ^= 1 << r.randrange(31)
    elif kind in ("time", "late", "early"):
        # bit 31 set: the low bits ^ product is an expiry time
        expiry = {"time": now + r.randrange(1, 0x209A5AC), "late": now + 0x209A5AD + r.randrange(50), "early": now - r.randrange(0, 50)}[kind] & 0x7FFFFFFF
        word = (expiry ^ products[p]) & 0x7FFFFFFF | 0x80000000
    mode = r.choice([0, 1, 2, 3, 4, 5])
    if shipped:
        mode = 0
    if r.random() < 0.05:
        text = "NOPE"
    raw = text.encode()[:23] + b"\0"
    e.wb(KEYSTR, raw + bytes(24 - len(raw)))
    e.w32(KEYWORD, word)
    log = []
    e.hook(0x75BEF9, lambda emu: (log.append("t"), emu.regs.__setitem__("eax", now)), pops=0)
    e.hook(0x669950, lambda emu: log.append("r"), pops=0)
    e.run_fn(0x6E29B0, args=(mode,))
    inp = [("ikey", list(int.from_bytes(raw.ljust(24, b"\0")[k:k + 4], "little") for k in range(0, 24, 4))), ("iword", word), ("imode", [mode, now])]
    out = [("ok", e.eax & 0xFF), ("nrep", log.count("r")), ("ntime", log.count("t"))]
    return inp, out


def gate(seed=913, n=300):
    r = random.Random(seed)
    rows = [gate_case(r, shipped=True)] + [gate_case(r) for _ in range(n)]
    return rows
