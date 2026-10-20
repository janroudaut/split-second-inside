"""SPEC phys-3: two different vehicle setting trees exist, and the second one reuses the reflected member names of Havok's vehicle classes.

  A. `/Vehicles/Config/<name>` (71 files): the game's own vehicle config; its names are bound to the code by NAME
     (registered by FUN_008df100 and its 17 sibling registrars, called from FUN_008da2e0).
  B. `/Vehicles/Handling/Default` (ordinal names `NNN;Name`): names mostly absent from the exe because they are the
     reflected member names of Havok's vehicle classes (hkpVehicleData, ...Suspension, ...Transmission...);
     the kit is linked but never constructed (docs/12, docs/19), so tree B is not a running kit's data.
  Name equality is evidence of a shared schema, not proof that every field is used: that belongs to the T12 analysis.
"""
import csv
import os
import re
from common import GAME, ROOT, check, done, out_walk

out = os.path.join(ROOT, "out")
cfg = [os.path.join(dp, f) for dp, _d, fs in out_walk(out) for f in fs
       if f.endswith(".txt") and open(os.path.join(dp, f), "rb").read(30).startswith(b"!directory: /Vehicles/Config")]
check("71 files under /Vehicles/Config", len(cfg) == 71, f"count={len(cfg)}")

default = open(os.path.join(out, "resident/_unnamed/974adf53.txt"), encoding="latin1").read()
check("the Default config (hash of vehicles/handling/configs/default.params) has 24 groups", default.count("\n/") + default.startswith("/") == 24 or len(re.findall(r"^/", default, re.M)) == 24,
      f"groups={len(re.findall(r'^/', default, re.M))}")

reg = []
for r in list(csv.reader(open(os.path.join(ROOT, "analysis/strings.tsv")), delimiter="\t"))[1:]:
    if "008df100" in r[2].split(","):
        reg.append(r[1])
all_cfg = "".join(open(p, encoding="latin1").read() for p in cfg)
in_default = [n for n in reg if n in default]
in_any = [n for n in reg if n in all_cfg]
check("most names registered by FUN_008df100 exist in the Default config", len(in_default) >= 20, f"{len(in_default)}/{len(reg)}")
check("every registered name exists in at least one of the 71 configs", len(in_any) == len(reg), f"{len(in_any)}/{len(reg)}; missing={[n for n in reg if n not in in_any][:3]}")

exe = open(GAME + "/SplitSecond.exe", "rb").read()
rtti = open(os.path.join(ROOT, "analysis/rtti-all.txt")).read()
vk = sorted({m.group(1) for m in re.finditer(r"\.\?AV(hkpVehicle\w+)@@", rtti)})
check("13 distinct hkpVehicle* classes are linked", len(vk) == 13, f"count={len(vk)}")

handling = open(os.path.join(out, "resident/_unnamed/90cdaf0b.txt"), encoding="latin1").read()
pairs = [("maxFrictionSolverMassRatio", "MaxFrictionSolverMassRatio"), ("maxVelocityForPositionalFriction", "MaxVelocityForPositionalFriction"),
         ("downshiftRPM", "DownshiftRPM"), ("clutchDelayTime", "ClutchDelayTime"), ("springLength", "SpringLength"),
         ("wheelChassisMassRatio", "WheelChassisMassRatio"), ("frictionEqualizer", "FrictionEqualizerVsSpeed")]
hit = [h for h, f in pairs if h.encode() in exe and f in handling]
check("Havok vehicle member names found in the exe AND in the Handling file (case-insensitive match)", len(hit) >= 6, f"{len(hit)}/{len(pairs)}: {hit}")
absent = sum(1 for n in re.findall(r"'\d+;([A-Za-z_]+)'", handling) if n.encode() not in exe)
total = len(re.findall(r"'\d+;([A-Za-z_]+)'", handling))
check("most ordinal names of the Handling file are absent from the exe", absent / total > 0.8, f"absent={absent}/{total}")
done()
