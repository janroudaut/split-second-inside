"""SPEC names-4 (R1): sector models and streams, wheel models, powerplay model packages, PhysicsInstances, debris, pps, light rig files.

  analysis/ark-names-r1.tsv (written by tools/names/r1.py) is merged into analysis/ark-names.tsv: 13,156 rows, all grade A.
"""
import csv
import collections
import os
import re
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path
import levelark as la

rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
r1 = [r for r in rows if r["method"].startswith("R1 ")]
src = list(csv.DictReader(open(ROOT + "/analysis/ark-names-r1.tsv"), delimiter="\t"))
check("13,156 rows carry an R1 method, all grade A, and every one re-hashes to its entry",
      len(r1) == 13156 and {r["grade"] for r in r1} == {"A"} and all(hash_path(r["path"]) == int(r["hash"], 16) for r in r1), len(r1))
check("the R1 table is merged as written (same hashes, paths, grades)", {(r["hash"], r["path"], r["grade"]) for r in src} == {(r["hash"], r["path"], r["grade"]) for r in r1})
by = collections.Counter(r["method"][3:].split(" ")[0] + " " + r["group"] for r in r1)
check("rows by family: static 3,176, stream 1,585, powerplays 6,758, resident 1,621, level 16",
      collections.Counter(r["group"] for r in r1) == {"static": 3176, "stream": 1585, "powerplays": 6758, "resident": 1621, "level": 16}, dict(by))

# sector rule, recomputed from the archives: every static model and every stream entry of every level is named <sector>_rig<k>...
names = {r["path"] for r in rows}
tot = {"static": 0, "stream": 0}
ok = {"static": 0, "stream": 0}
kmax = 0
for l in la.LEVELS:
    d = la.level_arks(l)["main"].get(f"sectors/{l}.sectorinfo")
    secs = [d[12 + 532 * i : 12 + 532 * i + 64].split(b"\0")[0].decode() for i in range(struct.unpack_from("<I", d, 8)[0])]
    for kind, arks in (("static", la.level_arks(l)["static"]), ("stream", la.level_arks(l)["stream"])):
        for h in arks.entries:
            pass
    st, sm = la.level_arks(l)["static"], la.level_arks(l)["stream"]
    cand_static = {hash_path(f"{s}_rig{k}{v}.model") for s in secs for k in range(10) for v in ("l", "md")}
    cand_stream = {hash_path(f"{s}_rig{k}md.model.stream") for s in secs for k in range(10)}
    tot["static"] += len(st.entries)
    ok["static"] += len(set(st.entries) & cand_static)
    sm_tex = {hash_path(f"{l}.streamtex.{i:03d}") for i in range(2000)}
    tot["stream"] += len(set(sm.entries) - sm_tex)
    ok["stream"] += len(set(sm.entries) & cand_stream)
    for s in secs:
        for k in range(10):
            if hash_path(f"{s}_rig{k}md.model") in st.entries:
                kmax = max(kmax, k)
check("every entry of the 11 static archives (8,424) and every non-texture entry of the 11 stream archives names a sector part <sector>_rig<k>{l,md}.model[.stream]; k never exceeds 5",
      ok == tot and tot["static"] == 8424 and kmax == 5, (ok, tot, kmax))
exe = open(os.path.join(GAME, "SplitSecond.exe"), "rb").read()
check("the exe holds the literals of the rules: CityStatic|%s_rig%d, %sMD.model.stream, L.model, MD, mcl, %s.tex.crcs, Vehicles/Bodies/%s/%s_whls, Environments/Objects/PhysicsInstances/%s/%s, /materials.shaders",
      all(x in exe for x in (b"CityStatic|%s_rig%d\0", b"%sMD.model.stream\0", b"L.model\0", b"MD\0\0L.model", b"\0mcl\0", b"%s.tex.crcs\0", b"Vehicles/Bodies/%s/%s_whls\0", b"Environments/Objects/PhysicsInstances/%s/%s\0", b"/materials.shaders\0")))
# powerplay package: model, mcl, tex.crcs of one stem hash to three distinct entries
pp = [r for r in r1 if r["group"] == "powerplays" and r["path"].endswith(".model")]
have = {r["path"] for r in r1}
full = [r for r in pp if r["path"][:-6] + ".mcl" in have and r["path"][:-6] + ".tex.crcs" in have]
check("powerplay packages: 1,590 model names are new in R1 and 1,560 of them have both the .mcl (IRDS) and the .tex.crcs (bin) in the same rows (the others lack one of the two entries)",
      (len(pp), len(full)) == (1590, 1560), (len(pp), len(full)))
st = {s["stage"]: s for s in csv.DictReader(open(ROOT + "/analysis/ark-names-r1-stages.tsv"), delimiter="\t")}
check("stages: sector models 6,640 candidates, 3,182 hits, bound 0.0106; sector streams 3,320 / 1,589 / 0.0079; wheels 2,100 / 1,185 / 0.0130; all A",
      [(st[k]["candidates"], st[k]["new"], st[k]["chance_hits_bound"], st[k]["grade"]) for k in st if k.startswith(("sector", "wheel"))] ==
      [("6640", "3182", "0.0106", "A"), ("3320", "1589", "0.0079", "A"), ("2100", "1185", "0.0130", "A")])
check("every stage is grade A (joint bounds for the package stages)", {s["grade"] for s in st.values()} == {"A"}, len(st))
r = subprocess.run(["python3", ROOT + "/tools/names/merge_levels.py", ROOT + "/analysis/ark-names-r1.tsv"], capture_output=True, text=True)
check("merging the table again adds and replaces nothing (idempotent)", "0 added, 0 replaced" in r.stdout, r.stdout[-80:])
rd = lambda p: open(os.path.join(ROOT, p)).read()
check("docs/03 has the R1 section and docs/review/17-annexes the annex row", "## Sector parts, wheels, powerplay packages and props (R1)" in rd("docs/03-names-and-hashes.md") and "check_names_r1.py" in rd("docs/review/17-annexes.md"))
done()
