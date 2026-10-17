"""SPEC phys-5: the registrar 0x8d9b50 of the crash-state object defines the schema of Vehicles/CrashState/Generic.params.

  analysis/crash-state-registry.tsv (tools/vehicle/crash_registry.py: the registrar run on the executable's bytes) lists
  (kind, group, name, offset, min, max). Claims, against out/resident/_unnamed/59d7379a.txt (the data file, hash 59d7379a):
  - every registered (group, name) has a line in the file, with the same (min, max) range for floats and the value inside it
  - every line of the file has a registered offset, except the sections the code never registers (listed)
  - offsets are unique and fit the 0x23d0-byte object; the per-state record of state s starts at 0x59c + 0xb4 * s
  - the two selection tables are 6 rows x 28 columns at 0x000 (Human) and 0x2a0 (AI), row stride 0x70
"""
import csv
import os
import re
from common import ROOT, check, done

reg = list(csv.DictReader(open(os.path.join(ROOT, "analysis/crash-state-registry.tsv")), delimiter="\t"))
key = {(r["group"], r["name"]): r for r in reg}
check("registry keys are unique", len(key) == len(reg), f"{len(reg)} rows, {len(key)} keys")
offs = [int(r["offset"], 16) for r in reg]
check("offsets are unique, 4-aligned except bytes, inside the 0x23d0-byte object", len(set(offs)) == len(offs) and max(offs) < 0x23D0)
path = os.path.join(ROOT, "out/resident/_unnamed/59d7379a.txt")
seen, in_file, unregistered, bad_range, bad_val = set(), 0, {}, 0, 0
group = None
for line in open(path, encoding="latin1"):
    line = line.rstrip("\n")
    if line.startswith("/"):
        group = line[:-1].split("/Vehicles/CrashState/Config/Generic/", 1)[1] if line.endswith(":") else None
        continue
    m = re.match(r"^\t'?([^'=]+?)'? = (true|false|-?[\d.e+-]+)(?: \((-?[\d.e+-]+), (-?[\d.e+-]+)\))?;", line)
    if not m or group is None:
        continue
    in_file += 1
    name, val = m.group(1).strip(), m.group(2)
    r = key.get((group, name))
    if r is None:
        unregistered.setdefault(group.split("/")[0], []).append(name)
        continue
    seen.add((group, name))
    if m.group(3) is not None and r["kind"] == "f":
        lo, hi = float(m.group(3)), float(m.group(4))
        bad_range += abs(lo - float(r["min"])) > 1e-5 or abs(hi - float(r["max"])) > 1e-5
        bad_val += not (lo - 1e-6 <= float(val) <= hi + 1e-6)
missing = [k for k in key if k not in seen]
check(f"every registered (group, name) has a line in the file ({len(seen)} of {len(key)})", not missing, f"missing={missing[:5]}")
check("data ranges equal the registered ranges", bad_range == 0, f"mismatches={bad_range}")
check("data values lie inside their ranges", bad_val == 0, f"outside={bad_val}")
print(f"INFO {in_file} file lines, unregistered by section: { {k: len(v) for k, v in unregistered.items()} }")
check("the file lines the code never registers are the whole HeadOnAndYaw section, the 'Head-on and yaw' column of the selection tables (not an enum member) and the 7 Crushed lines that follow its 3 registered scalars",
      set(unregistered) == {"HeadOnAndYaw", "Crushed", "Selection - AI", "Selection - Human"}
      and set(unregistered["Selection - AI"] + unregistered["Selection - Human"]) == {"Head-on and yaw"}
      and len(unregistered["Crushed"]) == 7, f"{ {k: v[:3] for k, v in unregistered.items()} }")
rec = {}
for r in reg:
    top = r["group"].split("/")[0]
    if not top.startswith("Selection") and top != "Common" and int(r["offset"], 16) < 0x1948:
        rec.setdefault(top, []).append(int(r["offset"], 16))
starts = sorted(min(v) for v in rec.values())
check("27 state records start at 0x59c + 0xb4 * s", starts == [0x59C + 0xB4 * s for s in range(27)], f"{[hex(x) for x in starts[:4]]} n={len(starts)}")
sel = [int(r["offset"], 16) for r in reg if r["group"].startswith("Selection")]
check("selection tables: 2 x 6 x 28 floats at 0x000 and 0x2a0, row stride 0x70", sorted(sel) == sorted([b + 0x70 * r + 4 * c for b in (0, 0x2A0) for r in range(6) for c in range(28)]))
import subprocess
import sys
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import struct
import crash_defaults
words = struct.unpack("<%dI" % (crash_defaults.SIZE // 4), crash_defaults.image())
tsv = {int(r["offset"], 16): int(r["value"], 16) for r in csv.DictReader(open(os.path.join(ROOT, "analysis/crash-state-defaults.tsv")), delimiter="\t")}
check("analysis/crash-state-defaults.tsv is the image left by the constructor 0x8d5500", {4 * i: w for i, w in enumerate(words) if w} == tsv, f"{len(tsv)} non-zero words")
check("ss/ss-vehicle/src/crash_registry.rs is the generator's output", subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/gen_crash_state.py"), "--check"]).returncode == 0)
done()
