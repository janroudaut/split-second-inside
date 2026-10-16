"""SPEC formats-links-1: relations between IRDS, RDHS, SXET and r0108 files.

  - An IRDS record's name "0x........" is the name of an RDHS block of the same archive; its VS group, PS group and
    sampler list equal the block's groups B, D and S4 (the material-specific ones).
  - A sampler's texture hash is the hash field of an SXET table entry (at 0x2c + 0x40*k, followed by 0x0000ffff).
  - An r0108 material key is the key of an IRDS record (same level archive, powerplays archive or resident).
  - File names pair by hash: stem_B = stem_A * 31**k + c (mod 2**32) for (rdhs->irds, k=3), (irds->r0108 powerplays,
    k=2), (r0108->irds resident, k=5); the constants are fitted on the data and then fixed below.
  History: the first IRDS->RDHS test compared names with file stems (0 hits: names are block names, not file hashes);
  the first SXET test used 0xffff0000 instead of 0x0000ffff (0 hits). 2 refinements.
"""
import glob
import os
import struct
import sys
from common import ROOT, check, done
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import irds, rdhs, r0108
from relations import family, scope, name_pairs

OUT = os.path.join(ROOT, "out")


def files(e):
    return sorted(glob.glob(f"{OUT}/**/*.{e}", recursive=True))


R = {}
for f in files("rdhs"):
    for b in rdhs.parse(open(f, "rb").read())["blocks"]:
        R[(scope(f), b["name"])] = b
tex = set()
for f in files("sxet"):
    d = open(f, "rb").read()
    for k in range(struct.unpack_from("<I", d, 0x10)[0]):
        o = 0x2C + 0x40 * k
        if o + 8 <= len(d) and struct.unpack_from("<I", d, o + 4)[0] == 0xFFFF:
            tex.add(struct.unpack_from("<I", d, o)[0])
n = hit = g0 = g1 = g2 = nt = th = 0
ikeys = {}
for f in files("irds"):
    for rec in irds.parse(open(f, "rb").read())["records"]:
        ikeys.setdefault(rec["key"], set()).add(family(scope(f)))
        n += 1
        b = R.get((scope(f), rec["name"]))
        if b:
            hit += 1
            s = lambda es: {(e["name"], e["id"], e["count"]) for e in es}
            g0 += s(rec["g0"]) == s(b["params"][1]["entries"])
            g1 += s(rec["g1"]) == s(b["params"][3]["entries"])
            g2 += {(e["name"], e["slot"]) for e in rec["g2"]} == {(e["name"], e["slot"]) for e in b["samplers"][3]}
        for e in rec["g2"]:
            nt += 1
            th += e["texture"] in tex
check("IRDS record name is an RDHS block of the same archive", hit == n, f"{hit}/{n}")
check("IRDS VS group == block group B", g0 == n, f"{g0}/{n}")
check("IRDS PS group == block group D", g1 == n, f"{g1}/{n}")
check("IRDS samplers == block list S4 (>= 99.9%)", g2 >= 0.999 * n, f"{g2}/{n}")
check("sampler texture hash is an SXET entry hash (>= 99.8%)", th >= 0.998 * nt, f"{th}/{nt}")

tot, found = {}, {}
for f in files("r0108"):
    try:
        r = r0108.parse(open(f, "rb").read())
    except ValueError:
        continue
    kind, lv = family(scope(f))
    for m in r["members"]:
        for e in m["entries"]:
            tot[kind] = tot.get(kind, 0) + 1
            s = ikeys.get(e["material"], set())
            found[kind] = found.get(kind, 0) + any(k in ("niveau", "powerplays", "resident") and v == lv for k, v in s)
for kind, thr in (("niveau", 1.0), ("powerplays", 1.0), ("static", 0.998), ("resident", 0.999)):
    check(f"r0108 material key found in the IRDS of its level/archive ({kind}, >= {thr:.1%})", found[kind] >= thr * tot[kind], f"{found[kind]}/{tot[kind]}")

levels = [f"levels/{x}" for x in os.listdir(f"{OUT}/levels") if os.path.isdir(f"{OUT}/levels/{x}/_unnamed") and not x.endswith((".static", ".stream"))]
pp = [a for a in os.listdir(OUT) if a.endswith("powerplays")]
ok_levels = all(name_pairs("rdhs", "irds", 3, 0xFFFD1F99, [d])[0] == name_pairs("rdhs", "irds", 3, 0xFFFD1F99, [d])[1] for d in levels)
check("rdhs->irds name pairing is exact in every level archive", ok_levels, f"levels={len(levels)}")
h, t = name_pairs("rdhs", "irds", 3, 0xFFFD1F99, levels + ["resident"])
check("rdhs->irds (levels+resident, >= 99%)", h >= 0.99 * t, f"{h}/{t}")
h, t = name_pairs("irds", "r0108", 2, 0x56313, pp)
check("irds->r0108 (powerplays, >= 99.5%)", h >= 0.995 * t, f"{h}/{t}")
h, t = name_pairs("r0108", "irds", 5, 0x39D5CD34, ["resident"])
check("r0108->irds (resident, >= 99%)", h >= 0.99 * t, f"{h}/{t}")
done()
