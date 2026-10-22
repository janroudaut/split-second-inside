"""Golden rows for the screens around a race (docs/49 section 5e), run in the interpreter on the bytes of the executable:
the mode word `0x7d5290`, the row comparator `0x7d53f0`, the player-row update `0x7d5c40` (its sort `0x7d5ad0` replaced by a no-op) and the credits
still missing to the next championship threshold `0x775900` (the total `0x7758a0` replaced by the given number).

    golden_e41.py write   -> specs/data/career-screens-golden.tsv
    golden_e41.py check   -> exit 1 when the file differs from what the interpreter produces now

Rows: `word name=<text> => w=<n>`; `less a=<flag>:<kind>:<value hex>:<index> b=... => <0|1>`;
`update word=<n> rows=<flag>:<kind>:<value hex>,.. result=<hex> => rows=...`; `threshold credits=<n> thresholds=<n,..> => <n>`.
kind: `n` none, `t` time, `s` score.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from emu import Emu  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "specs/data/career-screens-golden.tsv")
BLOCK = 0x26000000
STR = 0x27000000
CAREER = 0x28000000
MODE = 0x29000000
KINDS = {"n": 0xFFFFFFFF, "t": 0, "s": 1}
KIND_OF = {v: k for k, v in KINDS.items()}


class Cpu(Emu):
    """The interpreter leaves the flags of `neg` untouched; `0x7d5290` ends on `neg / sbb / neg`."""

    def step(self, i, eip):
        if i.mnemonic == "neg":
            a = self.get(i.operands[0])
            r = -a & 0xFFFFFFFF
            self.put(i.operands[0], r)
            self.flags_sub(0, a, r)
            return eip + i.size
        return super().step(i, eip)


def env():
    e = Cpu()
    e.hook(0x7D5AD0, lambda m: None, pops=0)
    return e


def put_row(e, i, flag, kind, value, order):
    r = BLOCK + 8 + 64 * i
    e.w32(r + 0x28, flag)
    e.w32(r + 0x2C, KINDS[kind])
    e.w32(r + 0x30, value & 0xFFFFFFFF)
    e.w32(r + 0x34, value >> 32)
    e.w32(r + 0x38, order)
    e.w32(r + 0x3C, order)


def get_row(e, i):
    r = BLOCK + 8 + 64 * i
    return (e.r32(r + 0x28), KIND_OF[e.r32(r + 0x2C)], e.r32(r + 0x30) | e.r32(r + 0x34) << 32)


def fmt_rows(rows):
    return ",".join("%d:%s:%x" % x for x in rows)


def word_row(name):
    e = env()
    e.wb(STR, name.encode() + b"\0")
    e.call(0x7D5290, ecx=BLOCK, args=[STR])
    return "word name=%s => w=%d" % (name, e.r32(BLOCK + 0x194C))


def less_row(a, b):
    e = env()
    put_row(e, 0, *a[:3], a[3])
    put_row(e, 1, *b[:3], b[3])
    e.call(0x7D53F0, args=[BLOCK + 8, BLOCK + 8 + 64])
    f = lambda t: "%d:%s:%x:%d" % t
    return "less a=%s b=%s => %d" % (f(a), f(b), e.regs["eax"] & 0xFF)


def update_row(word, rows, result):
    e = env()
    e.w32(0xD64E40, CAREER)
    e.wb(CAREER + 8, b"\0")
    e.w32(MODE, 3)
    e.w32(MODE + 0x9C, 1)
    e.w32(BLOCK + 0x1CF8, MODE)
    e.w32(BLOCK + 0x194C, word)
    e.w32(BLOCK + 0x1948, len(rows))
    for i, (f, k, v) in enumerate(rows):
        put_row(e, i, f, k, v, i)
    e.call(0x7D5C40, ecx=BLOCK, args=[result & 0xFFFFFFFF, result >> 32])
    return "update word=%d rows=%s result=%x => rows=%s" % (word, fmt_rows(rows), result, fmt_rows([get_row(e, i) for i in range(len(rows))]))


def threshold_row(credits, thr):
    e = env()
    e.hook(0x7758A0, lambda m: m.regs.__setitem__("eax", credits), pops=0)
    for i in range(12):
        e.w32(CAREER + 0x80 + 4 * i, thr[i])
    e.call(0x775900, ecx=CAREER, args=[])
    v = e.regs["eax"] & 0xFFFFFFFF
    return "threshold credits=%d thresholds=%s => %d" % (credits, ",".join(map(str, thr)), v - (1 << 32) if v >> 31 else v)


def rows():
    r = random.Random(41)
    names = ["QUICKRACE", "ChampRace", "FINALCHAMPRACE", "TimeTrial", "elimination", "HelicopterSurvival", "HELICOPTERSURVIVE", "HelicopterRevenge", "Nemesis",
             "NemesisSplitScreen", "NEMESISMULTI", "WeeklyChallenge", "BWEEKLYCHALLENGE", "Race", "", "QuickRace2"]
    out = [word_row(n) for n in names]
    vals = [0, 1, 5000, 5000, 99999, 1 << 32, (1 << 32) + 7, 0xFFFFFFFF]
    for _ in range(300):
        a = (r.choice([0, 1, 2]), r.choice("nts"), r.choice(vals), r.randrange(8))
        b = (r.choice([0, 1, 2]), r.choice("nts"), r.choice(vals), r.randrange(8))
        out.append(less_row(a, b))
    for _ in range(300):
        word = r.choice([0, 1, 2, 3, 4, 5, 6, 7, 8])
        n = r.randrange(1, 6)
        pl = r.randrange(n)
        rs = [(0 if i == pl else 1, r.choice("nts" if i == pl else "ts"), r.choice(vals)) for i in range(n)]
        out.append(update_row(word, rs, r.choice(vals + [4999, 5001])))
    for _ in range(80):
        thr = sorted(r.sample(range(100, 3000, 50), 12))
        out.append(threshold_row(r.choice([0, 99, 100, 101, 1500, 2850, 5000] + thr), thr))
    return out


if __name__ == "__main__":
    text = "\n".join(rows()) + "\n"
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(text)
        print("wrote", OUT, text.count("\n"), "rows")
    elif sys.argv[1:] == ["check"]:
        sys.exit(0 if open(OUT).read() == text else 1)
    else:
        print(text[:2000])
