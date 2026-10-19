"""Golden rows for the local leaderboard cache (docs/49 section 5c): the string hash `0x530450` and the record update `0x795b60`,
run in the interpreter on the bytes of the executable.

    golden_records.py write   -> specs/data/career-records-golden.tsv
    golden_records.py check   -> exit 1 when the file differs from what the interpreter produces now

Row formats: `hash name=<text> => h=<hex8>` and
`update boards=<A,B> table=<slot:lh:rs,..> name=<text> score=<hex16> => table=<slot:lh:rs,..>` (non-empty slots only, hex).
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from emu import Emu  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "specs/data/career-records-golden.tsv")
MGR = 0x26000000            # the object behind [0xd64e38]; the record table sits at MGR + 0x2e0
TABLE = MGR + 0x2e0
STR = 0x27000000
STRIDE = 0x1660
SLOTS = 100
MINUS_ONE = 0xBF800000


def names():
    xml = open(os.path.join(ROOT, "out/resident/ui/network/leaderboard_def.xml"), encoding="latin1").read()
    import re
    xml = re.sub(r"<!--.*?-->", "", xml, flags=re.S)
    return re.findall(r'<Leaderboard Name="([^"]+)"', xml)


def env():
    e = Emu()
    e.hook(0x7D8120, lambda m: None, pops=0)
    e.hook(0xA12220, lambda m: setattr_eax(m, 0), pops=0)
    e.hook(0xA12250, lambda m: setattr_eax(m, 0), pops=4)
    e.hook(0x4126D0, lambda m: None, pops=4)
    e.w32(0xD64E38, MGR)
    e.w32(0xD64E00, MGR + 0x100000)
    return e


def setattr_eax(m, v):
    m.regs["eax"] = v


def cstr(e, at, s):
    e.wb(at, s.encode("latin1") + b"\0")
    return at


def load_boards(e, boards):
    e.w32(MGR + 0x2C4, len(boards))
    for i, b in enumerate(boards):
        e.w32(MGR + 0x134 + 4 * i, cstr(e, STR + 0x100 * i, b))


def load_table(e, tbl):
    for s in range(SLOTS):
        r = TABLE + s * STRIDE
        e.w32(r, 0)
        e.w32(r + 4, 0)
        e.w32(r + 0x30, 0)
        e.w32(r + 0x34, 0)
        e.w32(r + 0x38, MINUS_ONE)
        e.w32(r + 0x1658, MINUS_ONE)
    for s, lh, rs in tbl:
        r = TABLE + s * STRIDE
        e.w32(r, lh & 0xFFFFFFFF)
        e.w32(r + 4, lh >> 32)
        e.w32(r + 0x30, rs & 0xFFFFFFFF)
        e.w32(r + 0x34, rs >> 32)
        e.w32(r + 0x38, 0)
        e.w32(r + 0x1658, 0)


def dump_table(e):
    out = []
    for s in range(SLOTS):
        r = TABLE + s * STRIDE
        lh = e.r32(r) | e.r32(r + 4) << 32
        rs = e.r32(r + 0x30) | e.r32(r + 0x34) << 32
        if e.r32(r + 0x1658) != MINUS_ONE:
            out.append((s, lh, rs))
    return out


def fmt_table(t):
    return ",".join("%d:%x:%x" % x for x in t) or "-"


def hash_row(name):
    e = env()
    cstr(e, STR, name)
    e.call(0x530450, args=[STR, 0])
    return "hash name=%s => h=%08x" % (name, e.regs["eax"] & 0xFFFFFFFF)


def update_row(boards, tbl, name, score):
    score &= (1 << 64) - 1
    e = env()
    load_boards(e, boards)
    load_table(e, tbl)
    cstr(e, STR + 0x8000, name)
    e.call(0x795B60, ecx=TABLE, args=[STR + 0x8000, score & 0xFFFFFFFF, score >> 32])
    return "update boards=%s table=%s name=%s score=%016x => table=%s" % (",".join(boards), fmt_table(tbl) if tbl else "-", name, score, fmt_table(dump_table(e)))


def rows():
    r = random.Random(24)
    allb = names()
    out = [hash_row(n) for n in allb]
    out += [hash_row(s) for s in ["", "a", "A", "Downtown", "docks_a_quickrace", "ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ", "TrackRecords"]]
    h = lambda n: int(hash_row(n).split("h=")[1], 16)
    for _ in range(160):
        boards = r.sample(allb, r.choice([1, 2, 5, 39]))
        name = r.choice(boards + [r.choice(allb), r.choice(boards).lower(), "NOT_A_BOARD"])
        slots = r.sample(range(SLOTS), r.choice([0, 1, 3, 12]))
        tbl = sorted((s, h(r.choice(allb)), r.choice([1, 99999000, 1 << 33, 0xFFFFFFFFFFFFFFFF, 5000])) for s in slots)
        if tbl and r.random() < 0.6:
            s, _, rs = tbl[0]
            tbl[0] = (s, h(name), rs)
        score = r.choice([0, 1, 99_990_000, 99_999_999, 5000, 4999, 0xFFFFFFFFFFFFFFFF, 0xFFFFFFFF80000000, 1 << 32, tbl[0][2] if tbl else 7, (tbl[0][2] + 1) if tbl else 8, (tbl[0][2] - 1) if tbl else 9])
        out.append(update_row(boards, tbl, name, score))
    full = [(s, h(allb[s % len(allb)]) + (s // len(allb) + 1) * 0x100, 1000 + s) for s in range(SLOTS)]
    for name, sc in [("NEM_STORM_A_NEMESIS", 9), ("DOCKS_A_QUICKRACE", 5000), (allb[3], 1)]:
        out.append(update_row(allb, full, name, sc))
    gap = [(s, h(allb[s]), 777 + s) for s in range(0, 40, 2)] + [(s, 0x1234 + s, 3) for s in range(40, SLOTS)]
    out.append(update_row(allb, gap, "DOWNTOWN_A_TIMETRIAL", 123456))
    return out


if __name__ == "__main__":
    text = "\n".join(rows()) + "\n"
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(text)
        print("wrote", OUT, text.count("\n"), "rows")
    elif sys.argv[1:] == ["check"]:
        sys.exit(0 if open(OUT).read() == text else 1)
    else:
        sys.exit(__doc__)
