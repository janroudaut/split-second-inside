"""Golden vectors for the AI control chain, run on the bytes of the executable with tools/vehicle/emu.py (never the game).

    golden_control.py write   -> specs/data/ai-golden-control.tsv
    golden_control.py check   -> exit 1 when the file differs from what the interpreter produces now

Functions: steering demand 0x5243e0, pedals 0x524710, PI steering 0x524870. Row format as tools/vehicle/golden.py:
`in k=v ... => k=v ...` (hex f32 bit patterns for `f` keys, hex integers otherwise). Controller objects are built at fixed addresses;
the tweak globals keep their `.data` values, `KI` and `KD` (BSS) are 0 as in the exe.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
from emu import Emu, bits, f32  # noqa: E402

OUT = os.path.join(ROOT, "specs/data/ai-golden-control.tsv")
INP, TGT, CTL, THR, BRK = 0x20000000, 0x21000000, 0x22000000, 0x23000000, 0x23000010


def new():
    e = Emu()
    # CRT acos at 0x757e40 (x87 with fwait): replaced by libm in binary64, as the interpreter does for the other transcendentals
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)
    return e


def hx(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)


def line(i, o):
    return "in " + " ".join("%s=%s" % kv_hex(k, v) for k, v in i) + " => " + " ".join("%s=%s" % kv_hex(k, v) for k, v in o)


def kv_hex(k, v):
    return k, hx(v)


def q(r, lo, hi, n=256):
    return f32(lo + (hi - lo) * r.randrange(n + 1) / n)


def demand(r, n):
    rows = []
    for _ in range(n):
        e = new()
        pos = [q(r, -500, 500), q(r, -500, 500)]
        head = [q(r, -1, 1), q(r, -1, 1)] if r.random() < 0.9 else [0.0, 0.0]
        tgt = [pos[0] + q(r, -60, 60), pos[1] + q(r, -60, 60)] if r.random() < 0.95 else pos
        if r.random() < 0.5:
            s = q(r, 10, 60)
            tgt = [f32(pos[0] + head[0] * s + q(r, -1, 1) * 4), f32(pos[1] + head[1] * s + q(r, -1, 1) * 4)]
        for off, v in ((0x8, pos[0]), (0x10, pos[1]), (0x38, head[0]), (0x40, head[1])):
            e.wf(INP + off, v)
        e.wf(TGT + 4, tgt[0])
        e.wf(TGT + 0xC, tgt[1])
        e.call(0x5243E0, args=[INP, TGT])
        rows.append(line([("fposx", pos[0]), ("fposz", pos[1]), ("fhx", head[0]), ("fhz", head[1]), ("ftx", tgt[0]), ("ftz", tgt[1])], [("fdemand", e.st0)]))
    return "demand", rows


def pedals(r, n):
    rows = []
    for _ in range(n):
        e = new()
        speed = q(r, 0, 150) if r.random() < 0.95 else q(r, 0, 0.02)
        fwd = q(r, -2, 2)
        limit = q(r, 20, 160)
        dest = limit if r.random() < 0.1 else q(r, 0, 200)
        over = r.random() < 0.05
        for off, v in ((0x15F8, speed), (0x1648, fwd), (0x160C, limit)):
            e.wf(INP + off, v)
        e.wf(TGT + 0x14, dest)
        e.wf(TGT + 0xBC, q(r, 0, 1))
        e.wf(TGT + 0xC0, q(r, 0, 1))
        e.wb(TGT + 0xBA, bytes([1 if over else 0]))
        e.w32(CTL + 0x50, 10)
        e.call(0x524710, ecx=CTL, args=[INP, TGT, 0, 0, THR, BRK])
        rows.append(line([("fspeed", speed), ("ffwd", fwd), ("flimit", limit), ("fdest", dest), ("over", int(over)), ("fot", e.rf(TGT + 0xBC)), ("fob", e.rf(TGT + 0xC0))], [("fthrottle", e.rf(THR)), ("fbrake", e.rf(BRK))]))
    return "pedals", rows


def pi(r, n):
    """A controller object per row; history of `cnt` errors, then three consecutive calls to follow the FIFO."""
    rows = []
    for _ in range(n):
        e = new()
        e.wb(CTL + 0x98, bytes([1]))
        cnt = 10
        hist = [q(r, -1, 1) if r.random() < 0.7 else 0.0 for _ in range(cnt)]
        e.w32(CTL + 0x10, cnt)
        for k, v in enumerate(hist):
            e.wf(CTL + 0x20 + 4 * k, v)
        e.wf(CTL, 10.0)
        e.wf(CTL + 4, q(r, 0, 0.5) if r.random() < 0.3 else 0.0)
        steps = []
        ins = [("cnt", cnt)] + [("fh%d" % k, v) for k, v in enumerate(hist)] + [("fki", e.rf(CTL + 4))]
        outs = []
        for s in range(3):
            pos = [q(r, -500, 500), q(r, -500, 500)]
            head = [q(r, -1, 1), q(r, -1, 1)]
            tgt = [pos[0] + q(r, -60, 60), pos[1] + q(r, -60, 60)]
            if r.random() < 0.5:
                sc = q(r, 10, 60)
                tgt = [f32(pos[0] + head[0] * sc + q(r, -1, 1) * 4), f32(pos[1] + head[1] * sc + q(r, -1, 1) * 4)]
            yaw, dt, dem = q(r, -3, 3), q(r, 0.005, 0.05), q(r, 0, 1)
            for off, v in ((0x8, pos[0]), (0x10, pos[1]), (0x38, head[0]), (0x40, head[1]), (0x1634, yaw), (0x4, dt)):
                e.wf(INP + off, v)
            e.wf(TGT + 4, tgt[0])
            e.wf(TGT + 0xC, tgt[1])
            e.call(0x524870, ecx=CTL, args=[INP, TGT, dem])
            ins += [("fpx%d" % s, pos[0]), ("fpz%d" % s, pos[1]), ("fhx%d" % s, head[0]), ("fhz%d" % s, head[1]), ("ftx%d" % s, tgt[0]), ("ftz%d" % s, tgt[1]), ("fyaw%d" % s, yaw), ("fdt%d" % s, dt), ("fdem%d" % s, dem)]
            outs.append(("fout%d" % s, e.st0))
            e.fstack = []
        rows.append(line(ins, outs))
    return "pi", rows


def build():
    r = random.Random(13)
    rows = []
    for fn in (demand, pedals, pi):
        name, rs = fn(r, 60)
        rows += ["%s %s" % (name, x) for x in rs]
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
