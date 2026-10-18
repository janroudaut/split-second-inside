"""SPEC names-2 (P11): the name rules derived from the vehicle database, the light rigs and the sibling families.

  analysis/ark-names.tsv rows with method "P11 ..." are re-hashed and counted per rule; each rule's hit rate and chance-hit
  bound come from analysis/ark-names-p11-stages.tsv. Negative results (colour palettes, the kernel open order) are measured too.
"""
import collections
import csv
import glob
import os
import re

from common import ROOT, check, done, hash_path

rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
p11 = [r for r in rows if r["method"].startswith("P11 ")]
by = collections.defaultdict(list)
for r in p11:
    by[r["method"][4:]].append(r["path"])
stages = {s["stage"]: s for s in csv.DictReader(open(ROOT + "/analysis/ark-names-p11-stages.tsv"), delimiter="\t")}
hashes = {int(r["hash"], 16) for r in rows}
vdb = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()


def ids(attr):
    return sorted(set(re.findall(attr + r'="([^"]*)"', vdb)))


check("1,134 rows carry a P11 method (grade A 1,129, B 5) and every one re-hashes to its entry",
      len(p11) == 1134 and collections.Counter(r["grade"] for r in p11) == {"A": 1129, "B": 5}
      and all(hash_path(r["path"]) == int(r["hash"], 16) for r in p11), len(p11))
check("each stage of the run reports as many new names as the table holds rows of its method, except the level propagation (6 found, 5 written: one conflicts with a kept grade B row of another path)",
      all(int(stages[m]["new"]) == len(by[m]) for m in by if m != "template propagation over level") and set(by) <= set(stages)
      and (int(stages["template propagation over level"]["new"]), len(by["template propagation over level"])) == (6, 5))

cams = ids("ChaseCamFile")
cam_paths = {r["path"] for r in rows if r["path"].startswith("vehicles/cameras/chasecameras/")}
check("the 9 ChaseCamFile values of vehicledatabase.xml are 9 resident params entries vehicles/cameras/chasecameras/<name>.params (9 candidates, 9 hits)",
      len(cams) == 9 and cam_paths == {f"vehicles/cameras/chasecameras/{c.lower()}.params" for c in cams} and stages["vehicledatabase ChaseCamFile"]["candidates"] == "9")
want = {"musclechase": "dabc883d", "musclechaselowend": "4b354296", "supercarchase": "cd24fbc5", "supercarchaselowend": "568af01e",
        "supercarhighchase": "41463ee7", "truckchase": "58204bdf", "truck_02chase": "12ad69ae", "unique_01chase": "04258baf", "unique_04chase": "cfae9f32"}
check("the chase-camera hashes quoted by the camera port (dabc883d, 4b354296, cd24fbc5, 568af01e, 41463ee7, 58204bdf) and the three computed ones",
      all(hash_path(f"vehicles/cameras/chasecameras/{n}.params") == int(h, 16) and int(h, 16) in hashes for n, h in want.items()))

mods = [p for p in by["car models bodies/%s/%s_{high,low}.model"]] + by["car models frontend/bodies/%s/%s.model"]
check("musclecar_12: _high and _low bodies and the front-end model are named (3 of the 143 car models: 96 body models for 48 bodies, 47 front-end models)",
      {"vehicles/bodies/musclecar_12/musclecar_12_high.model", "vehicles/bodies/musclecar_12/musclecar_12_low.model", "vehicles/frontend/bodies/musclecar_12/musclecar_12.model"} <= set(mods)
      and (len(by["car models bodies/%s/%s_{high,low}.model"]), len(by["car models frontend/bodies/%s/%s.model"])) == (96, 47)
      and all(r["type"] == "r0108" for r in p11 if r["method"].startswith("P11 car models")))
check("car-model rule hit rate: 143 of 252 candidates (168 body + 84 front-end from 84 vehicle-database ids); bound 0.0004 chance hits",
      (int(stages["car models bodies/%s/%s_{high,low}.model"]["candidates"]) + int(stages["car models frontend/bodies/%s/%s.model"]["candidates"])) == 252
      and float(stages["car models bodies/%s/%s_{high,low}.model"]["chance_hits_bound"]) + float(stages["car models frontend/bodies/%s/%s.model"]["chance_hits_bound"]) < 0.0005)

cfg = by["vehicles/handling/configs/<name>.params"], by["vehicles/handling/configs/<name>.rdata"]
check("Vehicles/Handling/Configs/<name>.params (67) and .rdata (39, the companion of docs/19 section 4) for 69 physics-file names of the vehicle database; the .rdata are bin entries",
      (len(cfg[0]), len(cfg[1])) == (67, 39) and stages["vehicles/handling/configs/<name>.params"]["candidates"] == "69"
      and all(r["type"] == "bin" for r in p11 if r["path"].endswith(".rdata")))
check("per-car coronas.params: 30 of 109 candidates; Vehicles/CrashState/Generic.params: 1 of 1",
      len(by["vehicles/bodies/<car>/coronas.params"]) == 30 and by["Vehicles/CrashState/Generic.params"] == ["vehicles/crashstate/generic.params"])

sky = set()
for p in glob.glob(ROOT + "/out/**/_unnamed/*.txt", recursive=True):
    sky |= {m.decode().lower() for m in re.findall(rb"Filename = ([A-Za-z0-9_]+);", open(p, "rb").read())}
check("skydome/<Filename>.model: the 11 distinct Filename values of the light-rig params are 11 r0108 entries (the sky domes of docs/40)",
      len(sky) == 11 and sorted(by["skydome/<Filename>.model"]) == sorted(f"skydome/{s}.model" for s in sky))
rigs = {l.split(":")[2].strip().lower() for l in open(ROOT + "/out/resident/environments/subtracklightrigs.txt") if l.count(":") == 2}
check("lightrigs/<rig>/<rig>.params: 10 of the 12 rig names of subtracklightrigs.txt are entries (green and test are not), plus params/lightrigdefaults.params",
      len(rigs) == 12 and sorted(by["lightrigs/<rig>/<rig>.params"]) == sorted(f"lightrigs/{g}/{g}.params" for g in rigs - {"green", "test"})
      and by["lightrigs/<rig>/<rig> variants"] == ["params/lightrigdefaults.params"] and stages["lightrigs/<rig>/<rig>.params"]["candidates"] == "12")

sib = {k: len(v) for k, v in by.items() if k.startswith("sibling ")}
check("sibling rule: the stems of the rules above gain .model.stream 47, .shaderinst 163, .shaders 163, .fxc 162, .textures 70 (605 names from 5 x 438 candidates, bound under 0.002)",
      sib == {"sibling .model.stream of P11 stems r0": 47, "sibling .shaderinst of P11 stems r0": 163, "sibling .shaders of P11 stems r0": 163,
              "sibling .fxc of P11 stems r0": 162, "sibling .textures of P11 stems r0": 70}
      and sum(float(stages[k]["chance_hits_bound"]) for k in sib) < 0.002 and all(stages[k]["candidates"] == "438" for k in sib))
check("propagation: a path template learned from resolved names (car id or level replaced by a slot) adds 61 names over car ids (9, then 52 after the siblings) and 5 over levels",
      (len(by["template propagation over car id"]), len(by["template propagation over car id (after siblings)"]), len(by["template propagation over level"])) == (9, 52, 5))
check("directory-header rule: a params entry starts with !directory: /A/B/name; 152 headed unresolved entries are named from known directories x header stems (21,513,152 candidates, one target each, bound 0.005)",
      len(by["directory header x known dirs x stems"]) == 152 and stages["directory header x known dirs x stems"]["candidates"] == "21513152"
      and float(stages["directory header x known dirs x stems"]["chance_hits_bound"]) < 0.01)
tot = sum(float(s["chance_hits_bound"]) for s in stages.values())
check("the summed chance-hit bound of all P11 stages is under 0.2 for 1,134 hits (0.13 of it from the two level and car propagation stages)", tot < 0.2, f"{tot:.4f}")

pal = [f"vehicles/colorpalettes/{c.lower()}/{n:02d}" for c in ids("ID") + ids("ModelFile") for n in range(32)] + [f"vehicles/colorpalettes/{c.lower()}/size" for c in ids("ID")]
check("colour palettes are parameter-tree nodes of vehiclecolors.params, not archive entries: 0 of %d palette paths hash to an entry" % len(pal),
      not any(hash_path(p) in hashes for p in pal))

import sys
sys.path.insert(0, ROOT + "/tools/names")
import lib

U = lib.universe()
op = [l.rstrip("\n").split("\t")[1] for l in open(ROOT + "/tools/ref/open-order.tsv")]
under = [p for p in op if p.startswith("\\data\\")]
inu = [p for p in under if lib.h(lib.norm(p[len("\\data\\"):])) in U]
check("kernel open order: 274 paths opened (230 under \\data), 4 of them (shaders/deform.ops, .ovs, skin.ops, .ovs) are archive entries and were already named; 0 new names",
      len(op) == 274 and len(under) == 230 and len(inu) == 4 and all(lib.h(lib.norm(p[6:])) in hashes for p in inu), (len(op), len(under), len(inu)))
done()
