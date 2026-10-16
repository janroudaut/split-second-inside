"""Class hierarchy from the MSVC RTTI of the exe (32-bit: absolute pointers).

  CompleteObjectLocator (COL) at vtable[-1]:  +0x10 -> ClassHierarchyDescriptor (CHD)
  CHD:  +0 signature, +4 attributes, +8 numBaseClasses, +0xc -> array of BaseClassDescriptor pointers
  BaseClassDescriptor (BCD):  +0 -> TypeDescriptor (name at +8), +4 numContainedBases, +8..0x10 PMD, +0x14 attributes
  The first BCD of a CHD is the class itself; the others are all its ancestors (direct and indirect).
Writes analysis/rtti-hierarchy.tsv: class, ancestors (comma separated, in descriptor order).
"""
import re
import struct
import sys

EXE = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]


def main(out_path):
    d = open(EXE, "rb").read()

    def off(va):
        for v, f, s in SECS:
            if v <= va < v + s:
                return f + va - v
        return None

    def u32(va):
        o = off(va)
        return struct.unpack_from("<I", d, o)[0] if o is not None else None

    def type_name(td_va):
        o = off(td_va + 8)
        s = d[o:o + 300].split(b"\0")[0].decode("latin1")
        return s[4:-2] if s.startswith(".?AV") and s.endswith("@@") else s

    cols = {}
    rdata = d[0x79B000:0x79B000 + 0x159837]
    for line in open("analysis/rtti-all.txt"):
        if line.startswith(".?AV"):
            name, td, col, vt = line.split()
            cols[int(col, 16)] = name
    rows = []
    for col in cols:
        chd = u32(col + 0x10)
        if chd is None:
            continue
        n, arr = u32(chd + 8), u32(chd + 12)
        if n is None or arr is None or not 0 < n < 64:
            continue
        names = []
        for i in range(n):
            bcd = u32(arr + 4 * i)
            names.append(type_name(u32(bcd)))
        rows.append((names[0], names[1:]))
    rows = sorted(set((a, tuple(b)) for a, b in rows))
    with open(out_path, "w") as f:
        f.write("class\tancestors\n")
        for a, b in rows:
            f.write(f"{a}\t{','.join(b)}\n")
    print(len(rows), "classes with a hierarchy written to", out_path)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "analysis/rtti-hierarchy.tsv")
