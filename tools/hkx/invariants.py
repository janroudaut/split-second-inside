#!/usr/bin/env python3
"""Checks on all .w57 files the layout invariants assumed by hkx (python3 tools/hkx/invariants.py [out])."""
import collections, glob, struct, sys

root = sys.argv[1] if len(sys.argv) > 1 else "out"
c = collections.Counter()
for f in sorted(glob.glob(f"{root}/**/*.w57", recursive=True)):
    d = open(f, "rb").read()
    ns = struct.unpack_from("<I", d, 0x14)[0]
    c["fichiers"] += 1
    c[f"nsections={ns}"] += 1
    c[f"header 0x38..0x40 = ff*8: {d[0x38:0x40] == b'\xff' * 8}"] += 1
    c[f"contentsOffset={struct.unpack_from('<I', d, 0x1c)[0]}"] += 1
    c[f"classNamesSection={struct.unpack_from('<I', d, 0x20)[0]}"] += 1
    for i in range(ns):
        a = 0x40 + i * 0x30
        s, lo, gl, vi, ex, im, en = struct.unpack_from("<7I", d, a + 0x14)
        name = d[a:a + 19].split(b"\0")[0].decode()
        c[f"{name}: terminateur octet 19 = {d[a + 19]:#x}"] += 1
        c[f"{name}: exports==imports==end: {ex == im == en}"] += 1
        c[f"{name}: fin fichier alignée: {s + en <= len(d)}"] += 1
        for tn, o, e, n in (("local", lo, gl, 2), ("global", gl, vi, 3), ("virtual", vi, ex, 3)):
            p = s + o
            while p + 4 * n <= s + e and struct.unpack_from("<I", d, p)[0] != 0xFFFFFFFF:
                row = struct.unpack_from(f"<{n}I", d, p)
                if tn == "global":
                    c[f"{name}: global -> section {row[1]}"] += 1
                    c["global: dst dans la section"] += row[2] < struct.unpack_from("<I", d, 0x40 + row[1] * 0x30 + 0x18)[0]
                if tn == "local":
                    c["local: src et dst alignés 4"] += (row[0] % 4 == 0 and row[1] % 4 == 0)
                    c["local: total"] += 1
                p += 4 * n
            rest = d[p:s + e]
            c[f"{name}: padding {tn} = ff: {all(b == 0xFF for b in rest)}"] += 1
for k in sorted(c):
    print(f"{c[k]:7d}  {k}")
