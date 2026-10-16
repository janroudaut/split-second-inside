"""SPEC phys-2: the rewind system is built as documented in docs/13.

  - 11 subsystem constructors call the base constructor 0x7bd9c0, and each is called only from 0x4ab900
  - each subsystem vtable has exactly 4 virtual slots (destructor + 3 operations)
"""
import csv
import os
import struct
from common import GAME, ROOT, check, done

edges = [(a, b) for a, b in csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t")][1:]
callers = {}
for a, b in edges:
    callers.setdefault(b, set()).add(a)
hx = lambda v: f"{v:08x}"
base_callers = callers.get(hx(0x7BD9C0), set())
ctors = {c for c in base_callers if c.lower() != hx(0x7BD9F0)}
check("0x7bd9c0 has 11 callers", len(base_callers) == 11, f"callers={sorted(base_callers)}")
only = [c for c in base_callers if callers.get(c, set()) != {hx(0x4AB900)}]
check("each of them is called only from 0x4ab900", not only, f"others={only}")

exe = open(GAME + "/SplitSecond.exe", "rb").read()
rdata, rbase = exe[0x79B000:0x79B000 + 0x159837], 0xB9B000
vtables = {"Vehicle": 0xC19A94, "SICO": 0xC19A80, "COCO": 0xC19A6C, "COCTL": 0xC19A1C, "NonCritical": 0xC19A08,
           "PlayerInput": 0xC199DC, "Powerplay": 0xC199F4, "Timeline": 0xBCDA34, "Nemesis": 0xC199B0,
           "Audio": 0xBB78F0, "MovingAssets": 0xC199C8}
sizes = {}
for name, vt in vtables.items():
    n = 0
    while True:
        v = struct.unpack_from("<I", rdata, vt - rbase + 4 * n)[0]
        if not (0x401000 <= v < 0xB9B000):
            break
        n += 1
    sizes[name] = n
check("the 11 subsystem vtables have exactly 4 slots each", all(n == 4 for n in sizes.values()), f"sizes={sizes}")
done()
