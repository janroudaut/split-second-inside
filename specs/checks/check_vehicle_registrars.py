"""SPEC phys-5: the 17 other vehicle registrars called by FUN_008da2e0 describe the settings of /Vehicles/Config/<name>.

  analysis/vehicle-registry-all.tsv is produced by tools/vehicle/registry_extract.py from the code of SplitSecond.exe
  (registrar, sub-block base in the vehicle object, group path, name, kind, field offset, min, max). Measured claims:
  - the table is exactly what the extractor reads in the exe; its Chassis rows are those of vehicle-chassis-registry.tsv plus Mass
  - FUN_008da2e0 calls the 17 functions (18 calls, 8e29b0 twice with arg 0 / 1) at the bases listed in the extractor
  - the fields of a sub-block never overlap; 14 of 17 sub-blocks end (rounded up to 4) exactly where the next starts,
    the 3 others leave a gap of 0x54 (Suspension), 4 (Steering) and 4 (Chassis) bytes
  - every registered scalar or curve exists in the 71 config files by (group, name), except the surface-material template,
    whose 12 materials are checked apart
  - the (min, max) in the data equals the registered one, except for 10 closed-list settings (360 occurrences)
  - 6 settings hold values outside the registered range in the shipped data (136 occurrences)
  - inside a data group the lines follow the registration order
  - a curve record holds 3 (min, max) pairs equal to the ranges of its 3 data lines (values, `_<x>Max`, `_<y>Scale`),
    except for 7 closed-list curves
  - 3 names are registered twice in their group (OverSteer/SkidAngleToReduceSteering, BodyRoll/{Pitch,Roll}/MaxVelocity)
  - the float tweak-variable setter (0x487540) stores without comparing to min/max
  Not measured here (see docs/19): the cause of the exceptions, what the loader does with ranges.
"""
import csv
import os
import re
import subprocess
import sys
from collections import defaultdict
from common import ROOT, GAME, check, done, out_walk

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import registry_extract as rx

tsv = os.path.join(ROOT, "analysis/vehicle-registry-all.tsv")
rows = list(csv.DictReader(open(tsv), delimiter="\t"))
check("the table is exactly what the extractor reads in the exe", open(tsv).read().rstrip("\n") == "\n".join(rx.table()), f"{len(rows)} rows")

chassis = [r for r in rows if r["registrar"] == "0x8df100" and r["kind"] == "float"]
ref = list(csv.DictReader(open(os.path.join(ROOT, "analysis/vehicle-chassis-registry.tsv")), delimiter="\t"))
key = lambda g, n, o, a, b: (g, re.sub(r"^\d+;", "", n), int(o, 16), float(a), float(b))
check("Chassis rows == the 30 settings of vehicle-chassis-registry.tsv + Mass (+0x0, 1..4000, name stored as a data pointer)",
      sorted(key(r["group"], r["name"], r["field_offset"], r["min"], r["max"]) for r in chassis)
      == sorted([key(r["group"], r["name"], r["offset"], r["min"], r["max"]) for r in ref] + [("Chassis", "Mass", 0, 1.0, 4000.0)]), f"{len(chassis)} vs {len(ref)}")

dis = subprocess.run(["objdump", "-d", "-M", "intel", "--start-address=0x8da2e0", "--stop-address=0x8da52c", GAME + "/SplitSecond.exe"],
                     capture_output=True, text=True).stdout.splitlines()
ins = [l.split("\t")[2].strip() for l in dis if l.count("\t") >= 2]
calls = []
for i, t in enumerate(ins):
    m = re.match(r"call\s+0x([0-9a-f]+)$", t)
    if m and int(m.group(1), 16) in rx.REGISTRARS:
        b = next(re.match(r"lea\s+ecx,\[esi\+(0x[0-9a-f]+)\]", x).group(1) for x in reversed(ins[:i]) if re.match(r"lea\s+ecx,\[esi\+0x", x))
        axle = next((x[-1] for x in ins[i - 5:i] if re.match(r"push\s+0x[01]$", x)), None) if int(m.group(1), 16) == 0x8E29B0 else None
        calls.append((int(m.group(1), 16), int(b, 16), axle))
want = [(r, b, None if a is None else str(a)) for r, (_s, bs) in rx.REGISTRARS.items() for b, a in bs]
check("FUN_008da2e0 calls 18 registrars at the bases of the extractor", sorted(calls, key=str) == sorted(want, key=str), f"{len(calls)} calls")

SIZE = {"float": 4, "bool": 1, "vec3": 12, "curve": 72}
blocks = defaultdict(list)
for r in rows:
    blocks[(int(r["vehicle_offset"].split("#")[0], 16), r["vehicle_offset"])].append((int(r["field_offset"], 16), SIZE[r["kind"]]))
overlaps, tiled, bases = 0, [], sorted(blocks)
for i, k in enumerate(bases):
    iv = sorted(set(blocks[k]))
    overlaps += sum(a[0] + a[1] > b[0] for a, b in zip(iv, iv[1:]))
    end = -(-max(o + s for o, s in iv) // 4) * 4
    if i + 1 < len(bases):
        tiled.append((hex(k[0]), bases[i + 1][0] - k[0] - end))
check("no two fields of a sub-block overlap (float 4, bool 1, vec3 12, curve 72 bytes)", overlaps == 0, f"overlaps={overlaps}")
loose = {b: gap for b, gap in tiled if gap}
check("14 of the 17 sub-blocks followed by another end exactly where the next starts (4-byte rounding); gaps: Suspension 0x54, Steering 4, Chassis 4",
      len(tiled) == 17 and loose == {"0xcb0": 0x54, "0xea0": 4, "0x1120": 4}, f"gaps={loose}")

cfg = [os.path.join(dp, f) for dp, _d, fs in out_walk(os.path.join(ROOT, "out")) for f in fs
       if f.endswith(".txt") and open(os.path.join(dp, f), "rb").read(30).startswith(b"!directory: /Vehicles/Config")]
files = []
for p in cfg:
    grp, g = None, {}
    for line in open(p, encoding="latin1"):
        line = line.rstrip("\n")
        if line.startswith("/"):
            rest = line[:-1].split("/Vehicles/Config/", 1)[1]
            grp = rest.split("/", 1)[1] if "/" in rest else ""
            continue
        m = re.match(r"^\t'(?:(\d+);)?(.*)' = (.*?)(?: \((-?[\d.e+-]+), (-?[\d.e+-]+)\))?;$", line)
        if m and grp is not None:
            g.setdefault(grp, []).append((int(m.group(1)) if m.group(1) else None, m.group(2), m.group(3), float(m.group(4)) if m.group(4) else None, float(m.group(5)) if m.group(5) else None))
    files.append(g)
check("71 config files read", len(files) == 71)

bare = lambda n: re.sub(r"^\d+;", "", n)
seen = {(r["group"], bare(r["name"])) for r in rows if r["kind"] in ("float", "curve")}
data_keys = {(grp, l[1]) for g in files for grp, ls in g.items() for l in ls}
miss = sorted(k for k in seen if k not in data_keys)
check("every registered float/curve is in the data, except the surface-material template", [m[0] for m in miss] == ["HandlingModifiers/SurfaceMaterials/_"] * 2, f"missing={miss}")
mat = {(grp, l[1]): l[3:] for g in files for grp, ls in g.items() for l in ls if grp.startswith("HandlingModifiers/SurfaceMaterials/handling")}
groups = {k[0] for k in mat}
check("12 material groups, each with Friction (0,1) and Drag (0,50)",
      len(groups) == 12 and all(mat.get((g, "Friction")) == (0.0, 1.0) and mat.get((g, "Drag")) == (0.0, 50.0) for g in groups), f"{len(groups)} groups")

floats = defaultdict(list)
for r in rows:
    if r["kind"] == "float":
        floats[(r["group"], bare(r["name"]))].append((float(r["min"]), float(r["max"])))
diff, same, outs, stale = defaultdict(int), 0, defaultdict(int), [0, 0]
for g in files:
    for grp, ls in g.items():
        for _o, n, v, lo, hi in ls:
            if (grp, n) in floats and lo is not None:
                if any(abs(lo - a) < 1e-5 * max(1, abs(a)) and abs(hi - b) < 1e-5 * max(1, abs(b)) for a, b in floats[(grp, n)]):
                    same += 1
                    try:
                        if not (lo - 1e-6 <= float(v) <= hi + 1e-6):
                            outs[(grp, n)] += 1
                    except ValueError:
                        pass
                else:
                    diff[(grp, n)] += 1
                    try:
                        out_data = not (lo - 1e-6 <= float(v) <= hi + 1e-6)
                        stale[0] += out_data
                        stale[1] += out_data and any(a - 1e-6 <= float(v) <= b + 1e-6 for a, b in floats[(grp, n)])
                    except ValueError:
                        pass
OLD = {("AreaOfEffect", "SideAcceleration"), ("BodyRoll/Pitch", "DriftSpringStrength"), ("BodyRoll/Pitch", "SpringStrength"),
       ("BodyRoll/Roll", "DriftSpringStrength"), ("BodyRoll/Roll", "SpringStrength"), ("Front Wheels", "LatAdhesiveLimit"),
       ("Front Wheels", "LongAdhesiveLimit"), ("Rear Wheels", "LatAdhesiveLimit"), ("Rear Wheels", "LongAdhesiveLimit"),
       ("WeightTransfer/LongSensitivity", "LongAccelSensitivity")}
check("the data range equals the code range, except for 10 settings", set(diff) == OLD, f"equal={same} different={sum(diff.values())} extra={sorted(set(diff) - OLD)}")
OUT = {("VelocityAssist", "MaxSideSpeedAtZeroScale"), ("VelocityAssist", "MaxSideSpeedAtFullScale"), ("AreaOfEffect", "DriftYaw"),
       ("Drift/SlipSpeedsToApplyEffects", "RearLatSlipToApplyAdhesiveLimitScale"), ("HighSpeedEffects", "mHighSpeedMPH"),
       ("WeightTransfer/LongSensitivity", "MaxLongSensitivity")}
check("among the occurrences with a different range, values outside the data range and inside the registered one exist", stale[1] > 0, f"outside-data-range={stale[0]} of which inside-code-range={stale[1]}")
check("values outside their registered range exist in the shipped data: 6 settings (the shipped values are not limited to the range)", set(outs) == OUT, f"occurrences={sum(outs.values())} extra={sorted(set(outs) - OUT)}")

bad_order = lines = 0
for g in files:
    for grp, ls in g.items():
        reg = [bare(r["name"]) for r in rows if r["group"] == grp and r["kind"] in ("float", "curve", "bool")]
        pos = -1
        for _o, n, _v, _a, _b in ls:
            if re.search(r"_[^_]*(Max|Scale)$", n) and n.rsplit("_", 1)[0] in reg:
                continue
            nxt = [i for i, x in enumerate(reg) if x == n and i > pos]
            lines += 1
            if nxt:
                pos = nxt[0]
            else:
                bad_order += n in reg
check("inside each data group, lines follow the registration order", bad_order == 0, f"lines={lines} out-of-order={bad_order}")

ok, bad, badc = 0, 0, defaultdict(int)
for r in rows:
    if r["kind"] != "curve":
        continue
    cols, v = re.match(r"cols=(.*?) v=(.*)$", r["extra"]).groups()
    cols, v = cols.split("|"), [float(x) if x else None for x in v.split(",")]
    if len(cols) < 3:
        continue
    n = bare(r["name"])
    for g in files:
        a = g.get(r["group"], [])
        d = {x[1]: x[3:] for x in a}
        if n in d and f"{n}_{cols[1]}Max" in d and f"{n}_{cols[2]}Scale" in d:
            got = (d[n], d[f"{n}_{cols[1]}Max"], d[f"{n}_{cols[2]}Scale"])
            if all(x is None or x == y for x, y in zip(v[:6], [z for pr in got for z in pr])):
                ok += 1
            else:
                bad += 1
                badc[(r["group"], n)] += 1
OLDC = {("Engine", "RearSlipToApplySkidAccelCurve"), ("Brake", "BrakingVsSpeed"), ("Brake", "SpeedToExtraBrakeTurningTorque"),
        ("Rear Wheels", "DriftAngleToDownforceScale"), ("Front Wheels", "DriftAngleToDownforceScale"), ("Steering", "TimeSteeringToSensitivity"),
        ("Steering/SteeringDrag", "SpeedToMaxSteeringDragCurve")}
check("curve record = ranges of the 3 data lines (values, x max, y scale), except for 7 curves", set(badc) == OLDC and ok > 3000, f"same={ok} different={bad} extra={sorted(set(badc) - OLDC)}")
dup = defaultdict(int)
for r in rows:
    if r["name"] and r["kind"] != "curve":
        dup[(r["registrar"], r["group"], bare(r["name"]))] += 1
dups = {(k[1], k[2]) for k, v in dup.items() if v > 1}
two = {d: sum(sum(1 for l in g.get(d[0], []) if l[1] == d[1]) == 2 for g in files) for d in dups}
check("3 names are registered twice in their group at different offsets (matching by name alone is ambiguous); the data has 2 lines for them in most files",
      dups == {("Steering/OverSteer", "SkidAngleToReduceSteering"), ("BodyRoll/Roll", "MaxVelocity"), ("BodyRoll/Pitch", "MaxVelocity")} and all(v >= 60 for v in two.values()), f"files-with-2-lines={two}")
setter = subprocess.run(["objdump", "-d", "-M", "intel", "--start-address=0x487540", "--stop-address=0x48754c", GAME + "/SplitSecond.exe"],
                        capture_output=True, text=True).stdout
body = [l.split("\t")[2].strip() for l in setter.splitlines() if l.count("\t") >= 2]
check("the float tweak-variable setter (vtable 0xbb2468, slot 6) stores the value without comparing it to min/max",
      body == ["mov    eax,DWORD PTR [ecx+0x4]", "fld    DWORD PTR [esp+0x10]", "fstp   DWORD PTR [eax]", "ret    0x14"], f"{body}")
done()
