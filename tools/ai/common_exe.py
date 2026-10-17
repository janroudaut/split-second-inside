"""Minimal access to SplitSecond.exe on disk (read-only): virtual address -> bytes."""
import struct

EXE = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
d = open(EXE, "rb").read()
pe = struct.unpack_from("<I", d, 0x3C)[0]
nsec = struct.unpack_from("<H", d, pe + 6)[0]
opt = struct.unpack_from("<H", d, pe + 20)[0]
secs = []
for i in range(nsec):
    o = pe + 24 + opt + 40 * i
    vs, va, rs, ro = struct.unpack_from("<IIII", d, o + 8)
    secs.append((0x400000 + va, vs, rs, ro))


def off(va):
    """File offset of a virtual address; None for the zero-filled tail of a section (BSS, beyond the raw size)."""
    for a, vs, rs, ro in secs:
        if a <= va < a + max(vs, rs):
            return ro + va - a if va - a < rs else None
    raise ValueError(hex(va))


def u32(va):
    o = off(va)
    return 0 if o is None else struct.unpack_from("<I", d, o)[0]


def f32(va):
    o = off(va)
    return 0.0 if o is None else struct.unpack_from("<f", d, o)[0]


def cstr(va):
    o = off(va)
    return d[o:d.index(b"\0", o)].decode("latin1")
