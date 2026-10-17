"""Builds analysis/analysis.sqlite (derived, git-ignored) from analysis/*.tsv and a linear disassembly of .text.

Tables: functions, calls, strings, insns(addr,size,mnem,ops), xrefs(src,kind,dst). Query with: python3 tools/q.py sql "SELECT ..."
xrefs kinds: call, jmp, jcc (relative targets), imm (immediate operand), mem (absolute displacement operand).
"""
import csv, os, sqlite3, struct, sys, time

import capstone
from capstone import x86

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EXE = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
BASE, TEXT_VA, TEXT_RAW, TEXT_SIZE = 0x400000, 0x1000, 0x1000, 0x799F91
IMAGE_END = BASE + 0xD93000


def tsv(name):
    with open(os.path.join(ROOT, "analysis", name), newline="") as f:
        rows = list(csv.reader(f, delimiter="\t"))
    return rows[0], rows[1:]


def main(out):
    t0 = time.time()
    if os.path.exists(out):
        os.remove(out)
    db = sqlite3.connect(out)
    db.executescript("""
    CREATE TABLE functions(addr INTEGER PRIMARY KEY, name TEXT, size INTEGER, calls_to INTEGER);
    CREATE TABLE calls(src INTEGER, dst INTEGER, ext TEXT);
    CREATE TABLE strings(addr INTEGER PRIMARY KEY, value TEXT, ref_functions TEXT);
    CREATE TABLE insns(addr INTEGER PRIMARY KEY, size INTEGER, mnem TEXT, ops TEXT);
    CREATE TABLE xrefs(src INTEGER, kind TEXT, dst INTEGER);
    """)
    _, rows = tsv("functions.tsv")
    db.executemany("INSERT OR IGNORE INTO functions VALUES(?,?,?,?)",
                   [(int(r[0], 16), r[1], int(r[2]), int(r[3]) if len(r) > 3 and r[3] else 0) for r in rows if r and r[0]])
    _, rows = tsv("calls.tsv")
    def hexor(v):
        try:
            return int(v, 16), None
        except ValueError:
            return None, v

    db.executemany("INSERT INTO calls VALUES(?,?,?)", [(hexor(r[0])[0], *hexor(r[1])) for r in rows if len(r) >= 2 and r[0] and r[1] and hexor(r[0])[0] is not None])
    _, rows = tsv("strings.tsv")
    db.executemany("INSERT OR IGNORE INTO strings VALUES(?,?,?)", [(int(r[0], 16), r[1], r[2] if len(r) > 2 else "") for r in rows if r and r[0]])

    exe = open(EXE, "rb").read()
    code = exe[TEXT_RAW:TEXT_RAW + TEXT_SIZE]
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.detail = True
    ins, xr = [], []
    jcc = {"jo", "jno", "jb", "jae", "je", "jne", "jbe", "ja", "js", "jns", "jp", "jnp", "jl", "jge", "jle", "jg", "jecxz", "loop", "loope", "loopne"}
    pos = 0
    while pos < len(code):
        got = False
        for i in md.disasm(code[pos:], BASE + TEXT_VA + pos):
            got = True
            a = i.address
            ins.append((a, i.size, i.mnemonic, i.op_str))
            m = i.mnemonic
            for op in i.operands:
                if op.type == x86.X86_OP_IMM:
                    v = op.imm & 0xFFFFFFFF
                    if m == "call":
                        xr.append((a, "call", v))
                    elif m == "jmp":
                        xr.append((a, "jmp", v))
                    elif m in jcc:
                        xr.append((a, "jcc", v))
                    elif BASE <= v < IMAGE_END:
                        xr.append((a, "imm", v))
                elif op.type == x86.X86_OP_MEM and op.mem.base == 0 and op.mem.index == 0 and BASE <= (op.mem.disp & 0xFFFFFFFF) < IMAGE_END:
                    xr.append((a, "mem", op.mem.disp & 0xFFFFFFFF))
            pos = a - (BASE + TEXT_VA) + i.size
        if not got:
            pos += 1
        if len(ins) > 200000:
            db.executemany("INSERT INTO insns VALUES(?,?,?,?)", ins); ins.clear()
            db.executemany("INSERT INTO xrefs VALUES(?,?,?)", xr); xr.clear()
            print(f"{pos:#x}/{len(code):#x} {time.time() - t0:.0f}s", flush=True)
    db.executemany("INSERT INTO insns VALUES(?,?,?,?)", ins)
    db.executemany("INSERT INTO xrefs VALUES(?,?,?)", xr)
    db.executescript("""
    CREATE INDEX calls_dst ON calls(dst); CREATE INDEX calls_src ON calls(src);
    CREATE INDEX xrefs_dst ON xrefs(dst); CREATE INDEX xrefs_src ON xrefs(src);
    CREATE INDEX insns_mnem ON insns(mnem);
    """)
    db.commit()
    print("insns", db.execute("select count(*) from insns").fetchone()[0], "xrefs", db.execute("select count(*) from xrefs").fetchone()[0], f"{time.time() - t0:.0f}s")


if __name__ == "__main__":
    main(os.path.join(ROOT, "analysis", "analysis.sqlite"))
