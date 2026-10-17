"""Globals referenced by a function: globals.py 0xFUNC  (absolute memory operands in .rdata/.data)."""
import sys
import capstone
from capstone import x86_const as X
from disasm import function_size, load, read, section_of, f32, u32, tweak_name


def globals_of(data, start, size=None):
    size = size or function_size(start)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.detail = True
    out = {}
    for i in md.disasm(read(data, start, size), start):
        for op in i.operands:
            if op.type == X.X86_OP_MEM and op.mem.base == 0 and op.mem.index == 0 and op.mem.disp:
                va = op.mem.disp & 0xFFFFFFFF
                if va >= 0xb9b000:
                    out.setdefault(va, []).append(i.address)
    return out


def describe(data, va):
    s = section_of(va)
    if s is None:
        return "bss/unbacked"
    name = tweak_name(data, va) if s == ".data" else None
    return "%s f32=%.9g u32=0x%x%s" % (s, f32(data, va), u32(data, va), "  tweak=" + name if name else "")


if __name__ == "__main__":
    data = load()
    for va, addrs in sorted(globals_of(data, int(sys.argv[1], 16)).items()):
        print("0x%x %s  at %s" % (va, describe(data, va), " ".join("%x" % a for a in addrs[:3])))
