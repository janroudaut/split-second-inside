"""Settings readers of one vehicle method.

  xref_settings.py 0xFUNC [--this K] [--arg N=K ...]

0xFUNC is a function of analysis/functions.tsv. --this K: ecx is the vehicle member at +K
(0 = the vehicle itself); --arg N=K: stack argument N (0-based) is the vehicle member at +K.
The vehicle binder 0x8bd830 stores, in the first dword of some members, a pointer to a
sub-block of the configuration object (PTRS below). Registers are tagged while linear code
loads those pointers, and every memory operand based on a configuration pointer is mapped to
the registry row at that absolute configuration offset. Linear sweep: branches are ignored.
"""
import argparse
import csv
import capstone
from capstone import x86_const as X
from disasm import ROOT, function_size, load, read

# vehicle member offset -> configuration sub-block base (bind function 0x8bd830)
PTRS = {0x0: 0x0, 0xa0: 0xac, 0x100: 0x48c, 0x130: 0xcc, 0x15c: 0x7d8, 0x330: 0xcb0,
        0x550: 0xea0, 0x580: 0x1120, 0x58c: 0x1200, 0x598: 0x1210, 0x59c: 0x12a0,
        0x610: 0x1378, 0x620: 0x13c4, 0x7a0: 0x13d4, 0x830: 0x143c, 0x83c: 0x1448, 0x87c: 0x1490}
KIND_SIZE = {"curve": 72, "vec3": 12, "bool": 1}


def registry():
    rows = []
    with open(ROOT + "/analysis/vehicle-registry-all.tsv") as f:
        for r in csv.DictReader(f, delimiter="\t"):
            base = int(r["vehicle_offset"].split("#")[0], 16)
            a = base + int(r["field_offset"], 16)
            rows.append((a, KIND_SIZE.get(r["kind"], 4), r))
    return rows


def name_at(rows, a):
    for off, size, r in rows:
        if off <= a < off + size:
            return "%s/%s%s" % (r["group"], r["name"], "" if off == a else "+0x%x" % (a - off))
    return "?"


def analyse(data, rows, start, this, args=None):
    args = args or {}
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.detail = True
    tag = {}
    if this is not None:
        tag[X.X86_REG_ECX] = ("obj", this)
    esp = 0
    stack_ok = True
    seen = {}
    for i in md.disasm(read(data, start, function_size(start)), start):
        for op in i.operands:
            if op.type == X.X86_OP_MEM and op.mem.index == 0 and op.mem.base in tag:
                t = tag[op.mem.base]
                if t[0] == "cfg":
                    seen.setdefault((t[1] + op.mem.disp, i.mnemonic == "lea"), []).append(i.address)
        _, written = i.regs_access()
        new = {}
        if i.mnemonic in ("mov", "lea") and len(i.operands) == 2 and i.operands[0].type == X.X86_OP_REG:
            dst, src = i.operands
            if i.mnemonic == "mov" and src.type == X.X86_OP_REG and src.reg in tag:
                new[dst.reg] = tag[src.reg]
            elif src.type == X.X86_OP_MEM and src.mem.index == 0:
                b = src.mem.base
                if b in tag and tag[b][0] == "obj":
                    off = tag[b][1] + src.mem.disp
                    if i.mnemonic == "lea":
                        new[dst.reg] = ("obj", off)
                    elif off in PTRS:
                        new[dst.reg] = ("cfg", PTRS[off])
                elif b in tag and tag[b][0] == "cfg" and i.mnemonic == "lea":
                    new[dst.reg] = ("cfg", tag[b][1] + src.mem.disp)
                elif b in (X.X86_REG_EBP, X.X86_REG_ESP) and i.mnemonic == "mov":
                    n = None
                    if b == X.X86_REG_EBP:
                        n = (src.mem.disp - 8) // 4
                    elif stack_ok:
                        n = (src.mem.disp - esp - 4) // 4
                    if n in args and n >= 0:
                        new[dst.reg] = ("obj", args[n])
        if i.mnemonic == "add" and len(i.operands) == 2 and i.operands[0].type == X.X86_OP_REG \
                and i.operands[1].type == X.X86_OP_IMM and i.operands[0].reg in tag \
                and tag[i.operands[0].reg][0] == "cfg":
            new[i.operands[0].reg] = ("cfg", tag[i.operands[0].reg][1] + i.operands[1].imm)
            tag.pop(i.operands[0].reg)
        # esp tracking until the first call / jump
        if stack_ok:
            if i.mnemonic == "push":
                esp -= 4
            elif i.mnemonic == "pop":
                esp += 4
            elif i.mnemonic in ("sub", "add") and i.operands[0].type == X.X86_OP_REG \
                    and i.operands[0].reg == X.X86_REG_ESP and i.operands[1].type == X.X86_OP_IMM:
                esp += (-1 if i.mnemonic == "sub" else 1) * i.operands[1].imm
            elif i.mnemonic == "call" or i.mnemonic.startswith("j"):
                stack_ok = False
        for w in written:
            tag.pop(w, None)
        tag.update(new)
    return seen


def run(start, this, args):
    rows = registry()
    seen = analyse(load(), rows, start, this, args)
    for (a, is_lea), addrs in sorted(seen.items()):
        print("cfg+0x%-5x %s%-60s %s" % (a, "lea " if is_lea else "    ", name_at(rows, a),
                                         " ".join("%x" % x for x in addrs[:3])))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("func")
    ap.add_argument("--this", type=lambda s: int(s, 16))
    ap.add_argument("--arg", action="append", default=[])
    a = ap.parse_args()
    args = {int(x.split("=")[0]): int(x.split("=")[1], 16) for x in a.arg}
    run(int(a.func, 16), a.this, args)
