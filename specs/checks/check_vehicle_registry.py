"""SPEC phys-4: the Chassis registrar FUN_008df100 defines the schema of the `Chassis` part of /Vehicles/Config/<name>.

  analysis/vehicle-chassis-registry.tsv lists (group, name, offset in the chassis sub-struct, min, max) as registered by
  the code. Claims:
  - every registered (group, name) exists in the 71 config files
  - for every occurrence IN THE REGISTERED GROUP, the (min, max) range written in the data equals the range registered
    by the code, and the value lies inside it
  - occurrences of a registered name in another group (e.g. `Friction` in the wheels) are counted apart: they are
    name collisions, not part of this schema.
  History: the first version matched by name only (3033 occurrences, 980 of them in other groups) and mixed unrelated fields.
  - the 8 mass-scale fields sit at consecutive offsets 0x60..0x7c, i.e. 0x1180..0x119c once the sub-struct base is
    0x1120, which are the 8 slots read by the contact response (0x8c6e10)
"""
import csv
import os
import re
from common import ROOT, check, done, out_walk

rows = list(csv.DictReader(open(os.path.join(ROOT, "analysis/vehicle-chassis-registry.tsv")), delimiter="\t"))
cfg = [os.path.join(dp, f) for dp, _d, fs in out_walk(os.path.join(ROOT, "out")) for f in fs
       if f.endswith(".txt") and open(os.path.join(dp, f), "rb").read(30).startswith(b"!directory: /Vehicles/Config")]
key = {(r["group"], r["name"]): r for r in rows}
seen = {k: 0 for k in key}
bad_range = bad_value = occ = collisions = 0
names = {r["name"] for r in rows}
for p in cfg:
    group = None
    for line in open(p, encoding="latin1"):
        line = line.rstrip("\n")
        if line.startswith("/"):
            group = line[:-1].split("/Vehicles/Config/", 1)[1].split("/", 1)[-1] if "/Vehicles/Config/" in line else None
            continue
        m = re.match(r"^\t'?(?:\d+;)?([^'=]+?)'? = (-?[\d.e+-]+) \((-?[\d.e+-]+), (-?[\d.e+-]+)\);", line)
        if not m:
            continue
        name, val, lo, hi = m.group(1).strip(), *map(float, m.groups()[1:])
        r = key.get((group, name))
        if r is None:
            collisions += name in names
            continue
        occ += 1
        seen[(group, name)] += 1
        bad_range += abs(lo - float(r["min"])) > 1e-5 or abs(hi - float(r["max"])) > 1e-5
        bad_value += not (lo - 1e-6 <= val <= hi + 1e-6)
check("every registered (group, name) occurs in the configs", all(v > 0 for v in seen.values()), f"missing={[k for k, v in seen.items() if v == 0]}")
check(f"{occ} occurrences in the registered group: the data range equals the code range", bad_range == 0, f"mismatches={bad_range}")
check("every value of those occurrences lies inside its range", bad_value == 0, f"outside={bad_value}")
print(f"INFO {collisions} occurrences of a registered name in another group (name collisions, excluded)")
mass = sorted(int(r["offset"], 16) for r in rows if "Inverse mass scale" in r["name"])
check("the 6 'Inverse mass scale' fields are consecutive at 0x60..0x74", mass == list(range(0x60, 0x78, 4)), f"offsets={[hex(x) for x in mass]}")
check("with the 3 'lighter' fields they fill 0x60..0x80 (0x1180..0x11a0 at base 0x1120)", sorted(int(r["offset"], 16) for r in rows if "Inverse mass" in r["name"] or "lighter" in r["name"]) == list(range(0x60, 0x84, 4)))
done()
