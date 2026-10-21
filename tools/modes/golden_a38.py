"""Golden vectors for the visibility queries of the AI respot gate (docs/51 section 6.19), produced by running the ORIGINAL bytes in tools/vehicle/emu.py.

    golden_a38.py write   -> specs/data/modes-golden-arrival.tsv, modes-golden-nearplayer.tsv
    golden_a38.py check   -> exit 1 when a file differs from what the interpreter produces now

`arrival`     0x431050 (the humans' state), 0x430e50 (view of a point) and 0x431120 (the car's own approach flag and time) over up to three racers, some not human, some under 1 m/s.
`nearplayer`  0x439800 over up to eight racers with rider states 0 to 5 (the component graph is rebuilt with the global slot numbers of the constructors).
Same line format as golden_e34.py.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT_DIR = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT_DIR, "tools/vehicle"))
from emu import Emu, f32  # noqa: E402
from golden import line, rnd_f  # noqa: E402

OUT = os.path.join(ROOT_DIR, "specs/data")
W, G, ARR, C, B, E, EI = 0x50000000, 0x50001000, 0x50002000, 0x50030000, 0x50040000, 0x50050000, 0x50051000
G_IN, G_OUT, G_STATE = 0xD02D78, 0xD02CCC, 0xD02BB4
SLOT_IN, SLOT_OUT, SLOT_STATE = 3, 5, 7
CUTOFF, MIN_TIME, ARC = 0xD03DA8, 0xD066F0, 0xD066F4


def vehicle(e, i, **kw):
    v = 0x50010000 + 0x1000 * i
    e.w32(ARR + 4 * i, v)
    out, inp, st, blk = v + 0x500, v + 0x400, v + 0x600, v + 0x700
    e.w32(v + 0x80 + SLOT_OUT * 4, out)
    e.w32(v + 0x80 + SLOT_IN * 4, inp)
    e.w32(v + 0xA4 + SLOT_STATE * 4, st)
    e.w32(st + 0x2C, blk)
    e.w32(blk + 4, kw.get("state", 0))
    e.wb(inp + 0xC, bytes([1 if kw.get("human") else 0]))
    for k in range(3):
        e.wf(out + 4 + 4 * k, kw["pos"][k])
        e.wf(out + 0x14 + 4 * k, kw["vel"][k])
        if "dir" in kw:
            e.wf(out + 0x34 + 4 * k, kw["dir"][k])


def graph(e, n, own=0, own_human=False):
    e.w32(G_IN, SLOT_IN)
    e.w32(G_OUT, SLOT_OUT)
    e.w32(G_STATE, SLOT_STATE)
    e.w32(G + 0x58, n)
    e.w32(G + 0x1C, ARR)
    e.w32(E + 4, G)
    e.w32(E + 0x118, own)
    e.w32(E + 0x80 + SLOT_IN * 4, EI)
    e.wb(EI + 0xC, bytes([1 if own_human else 0]))
    e.w32(C + 0x30, E)
    e.w32(C + 0x2C, B)


def vec(r, s, q=64):
    return [rnd_f(r, -s, s, q) for _ in range(3)]


def arrival_rows(n=300):
    r = random.Random(38)
    rows = []
    for _ in range(n):
        cnt = r.choice([1, 1, 2, 3])
        racers = []
        for _k in range(cnt):
            scale = r.choice([0.4, 2.0, 30.0, 30.0])
            racers.append(dict(human=r.random() < 0.85, pos=vec(r, r.choice([15, 100])), vel=vec(r, scale), dir=vec(r, 1)))
        p = vec(r, r.choice([15, 120]))
        e = Emu()
        graph(e, cnt)
        e.wf(CUTOFF, 2.0)
        for k, h in enumerate(racers):
            vehicle(e, k, **h)
        out = 0x50060000
        e.st = []
        e.call(0x431050, ecx=C)
        e.st = []
        e.call(0x430E50, ecx=B, args=list(p))
        view = e.st0
        e.st = []
        e.call(0x431120, ecx=C, args=[p[0], p[1], p[2], 0.0, out + 8, out + 0xC, out + 0x10, out + 0x14, out + 0x18])
        ins = [("icount", cnt)]
        for k, h in enumerate(racers):
            ins += [("ihuman%d" % k, int(h["human"]))] + [("fpos%d%d" % (k, a), h["pos"][a]) for a in range(3)]
            ins += [("fvel%d%d" % (k, a), h["vel"][a]) for a in range(3)] + [("fdir%d%d" % (k, a), h["dir"][a]) for a in range(3)]
        ins += [("fp%d" % a, p[a]) for a in range(3)]
        rows.append(line(ins, [("fview", f32(view)), ("iflag", e.rb(out + 0xC, 1)[0]), ("fsec", e.rf(out + 0x10))]))
    return rows


def near_rows(n=400):
    r = random.Random(39)
    rows = []
    for _ in range(n):
        cnt = r.choice([2, 4, 8])
        own = r.randrange(cnt)
        racers = [dict(state=r.choice([0, 0, 0, 1, 2, 3, 4, 5]), pos=vec(r, r.choice([20, 60])), vel=vec(r, r.choice([1, 15, 30]))) for _ in range(cnt)]
        p = vec(r, 30)
        h = vec(r, 1)
        ln = sum(x * x for x in h) ** 0.5 or 1.0
        h = [f32(x / ln) for x in h]
        spd = rnd_f(r, 0, 40)
        min_t, arc = r.choice([(0.75, 30.0), (1.5, 30.0), (3.0, 0.5), (5.0, 1.0)])
        e = Emu()
        graph(e, cnt, own)
        e.wf(MIN_TIME, min_t)
        e.wf(ARC, arc)
        for k, x in enumerate(racers):
            vehicle(e, k, **x)
        e.st = []
        e.call(0x439800, ecx=C, args=[p[0], p[1], p[2], 0.0, h[0], h[1], h[2], 0.0, spd])
        ins = [("icount", cnt), ("iown", own), ("fmin", min_t), ("farc", arc), ("fspeed", spd)]
        ins += [("fp%d" % a, p[a]) for a in range(3)] + [("fh%d" % a, h[a]) for a in range(3)]
        for k, x in enumerate(racers):
            ins += [("istate%d" % k, x["state"])] + [("fpos%d%d" % (k, a), x["pos"][a]) for a in range(3)] + [("fvel%d%d" % (k, a), x["vel"][a]) for a in range(3)]
        rows.append(line(ins, [("inear", e.eax & 0xFF)]))
    return rows


FILES = {"arrival": arrival_rows, "nearplayer": near_rows}


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    for name, fn in FILES.items():
        path = os.path.join(OUT, "modes-golden-%s.tsv" % name)
        text = "\n".join(fn()) + "\n"
        if mode == "write":
            open(path, "w").write(text)
            print("wrote", path, text.count("\n"))
        else:
            same = os.path.exists(path) and open(path).read() == text
            print(name, "ok" if same else "DIFFERS")
            bad += not same
    sys.exit(1 if bad else 0)


main()
