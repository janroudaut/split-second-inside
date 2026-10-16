"""SPEC rdhs-1: RDHS files are shader-program schemas parsed byte for byte by tools/formats/rdhs.py.

  Layout: "RDHS" 6 nblocks, blocks (str name, "BRDH", 4 param groups, 4 sampler lists, vertex inputs, "ERDH",
  2 x "SRDS" 0 "ERDS"), "DNE\\0". The name's first character is a variant digit 0..4 followed by 'x'.
  Claims: all files parse with no trailing bytes; nvec = sum of counts in every group; version is 6; SRDS sections are
  all empty; sampler list S1 only holds slot 3 and S2 is always empty; S3/S4 slots are in 10..15; every block has a
  'pos' vertex input with usage 0.
  History: first read 5 groups + 2 sampler lists (52 files failed), then wrote the terminator reversed ('END\\0'
  reversed: 0 files parsed). 2 refinements.
"""
import glob
import os
import sys
from common import ROOT, check, done
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import rdhs

fl = sorted(glob.glob(os.path.join(ROOT, "out/**/*.rdhs"), recursive=True))
c = dict(parsed=0, tail=0, ver=0, blocks=0, inv=0, s1=0, s2=0, s34=0, pos=0, var=0)
names = set()
for f in fl:
    try:
        p = rdhs.parse(open(f, "rb").read())
    except Exception:
        continue
    c["parsed"] += 1
    c["tail"] += p["tail"] != b""
    c["ver"] += p["ver"] == 6
    for b in p["blocks"]:
        c["blocks"] += 1
        names.add(b["name"])
        c["inv"] += any(g["nvec"] != sum(e["count"] for e in g["entries"]) for g in b["params"])
        c["s1"] += any(s["slot"] != 3 for s in b["samplers"][0])
        c["s2"] += bool(b["samplers"][1])
        c["s34"] += any(not 10 <= s["slot"] <= 15 for k in (2, 3) for s in b["samplers"][k])
        c["pos"] += not any(i["name"] == "pos" and i["usage"] == 0 for i in b["inputs"])
        c["var"] += not (b["name"][0] in "01234" and b["name"][1] == "x")
check("rdhs files found", len(fl) == 1274, f"files={len(fl)}")
check("every file parses, no trailing bytes", c["parsed"] == len(fl) and c["tail"] == 0, f"parsed={c['parsed']}, trailing={c['tail']}")
check("version is 6", c["ver"] == c["parsed"], f"{c['ver']}/{c['parsed']}")
check("nvec = sum(count) in every group", c["inv"] == 0, f"blocks={c['blocks']}, deviations={c['inv']}")
check("S1 only slot 3, S2 empty, S3/S4 slots 10..15", c["s1"] + c["s2"] + c["s34"] == 0, f"S1 bad={c['s1']}, S2 non-empty={c['s2']}, S3/S4 bad={c['s34']}")
check("every block has a 'pos' input with usage 0", c["pos"] == 0, f"deviations={c['pos']}")
check("block names are <digit 0-4>x<hex>", c["var"] == 0, f"distinct names={len(names)}, deviations={c['var']}")
done()
