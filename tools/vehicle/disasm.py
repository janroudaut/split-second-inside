"""Section-aware access to SplitSecond.exe by virtual address.

CLI: disasm.py 0xSTART 0xEND   -> disassembly of an address range.
read(va, n) refuses addresses beyond the raw data of a section (BSS has no bytes on disk).
"""
import os
import struct
import sys
import capstone

EXE = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BASE = 0x400000
# (name, rva, raw offset, raw size); the first three sections map VA - BASE == file offset
SECTIONS = [(".text", 0x1000, 0x1000, 0x79a000), (".rdata", 0x79b000, 0x79b000, 0x15a000),
            (".data", 0x8f5000, 0x8f5000, 0x70000)]


def exe_present():
    return os.path.exists(EXE)


def load():
    with open(EXE, "rb") as f:
        return f.read()


def section_of(va):
    rva = va - BASE
    for name, r, raw, size in SECTIONS:
        if r <= rva < r + size:
            return name
    return None


def read(data, va, n):
    """Bytes at virtual address va; ValueError when the range leaves the raw data of a section."""
    s = section_of(va)
    if s is None or section_of(va + n - 1) != s:
        raise ValueError("0x%x+%d is not backed by file data" % (va, n))
    return data[va - BASE:va - BASE + n]


def f32(data, va):
    return struct.unpack("<f", read(data, va, 4))[0]


def u32(data, va):
    return struct.unpack("<I", read(data, va, 4))[0]


def disasm(data, start, end):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    return md.disasm(read(data, start, end - start), start)


def function_size(addr):
    """Size from analysis/functions.tsv, extended over a final `ret` the export leaves out (functions that end in a jump table)."""
    import csv
    with open(os.path.join(ROOT, "analysis/functions.tsv")) as f:
        for r in list(csv.reader(f, delimiter="\t"))[1:]:
            if int(r[0], 16) == addr:
                size = int(r[2])
                tail = read(load_cached(), addr + size, 3)
                if tail[0] == 0xC3:
                    return size + 1
                if tail[0] == 0xC2:
                    return size + 3
                return size
    raise KeyError(hex(addr))


_cache = []


def load_cached():
    if not _cache:
        _cache.append(load())
    return _cache[0]


if __name__ == "__main__":
    a, b = int(sys.argv[1], 16), int(sys.argv[2], 16)
    for i in disasm(load(), a, b):
        print("%08x  %-8s %s" % (i.address, i.mnemonic, i.op_str))


def cstr(data, va, limit=160):
    out = bytearray()
    while len(out) < limit:
        b = read(data, va + len(out), 1)[0]
        if b == 0:
            break
        out.append(b)
    return out.decode("latin1")


def tweak_name(data, va):
    """Name of the tweak variable registered for the writable global at va (push va; push name; call 0x487ae0/0x487b40)."""
    p = struct.pack("<I", va)
    t0 = 0x1000
    i = t0
    while True:
        i = data.find(b"\x68" + p + b"\x68", i, t0 + 0x79a000)
        if i < 0:
            return None
        name_va = struct.unpack("<I", data[i + 6:i + 10])[0]
        if data[i + 10] == 0xE8:
            rel = struct.unpack("<i", data[i + 11:i + 15])[0]
            tgt = (i + BASE + 15 + rel) & 0xFFFFFFFF
            if tgt in (0x487ae0, 0x487b40):
                return cstr(data, name_va)
        i += 1
