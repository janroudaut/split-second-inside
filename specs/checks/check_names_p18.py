"""SPEC names-3 (P18): nine camera files of the vehicle database and four paths written in the exe's strings.

  analysis/ark-names-p18.tsv (written by tools/names/p18.py) is merged into analysis/ark-names.tsv: 13 rows, grade A, resident only.
"""
import csv
import os
import re
import subprocess

from common import GAME, ROOT, check, done, hash_path

rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
p18 = [r for r in rows if r["method"].startswith("P18 ")]
src = list(csv.DictReader(open(ROOT + "/analysis/ark-names-p18.tsv"), delimiter="\t"))
check("13 rows carry a P18 method, all grade A and resident, and every one re-hashes to its entry",
      len(p18) == 13 and {r["grade"] for r in p18} == {"A"} and {r["group"] for r in p18} == {"resident"} and all(hash_path(r["path"]) == int(r["hash"], 16) for r in p18), len(p18))
check("the P18 table is merged as written (same hashes, paths, grades)", {(r["hash"], r["path"], r["grade"]) for r in src} == {(r["hash"], r["path"], r["grade"]) for r in p18})
vdb = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()
ids = lambda a: sorted(set(re.findall(a + r'="([^"]*)"', vdb)))
bon, bum = ids("BonnetCamFile"), ids("BumperCamFile")
cams = {r["path"] for r in p18 if r["path"].startswith("vehicles/cameras/")}
check("the 3 BonnetCamFile and 6 BumperCamFile values of vehicledatabase.xml are the 9 camera paths, each in its own directory",
      (len(bon), len(bum)) == (3, 6) and cams == {f"vehicles/cameras/bonnetcameras/{c.lower()}.params" for c in bon} | {f"vehicles/cameras/bumpercameras/{c.lower()}.params" for c in bum})
txt = all(open(f"{ROOT}/out/resident/_unnamed/{r['hash']}.txt", errors="replace").read(20).startswith("!directory") for r in p18 if r["path"].startswith("vehicles/cameras/"))
check("each camera entry is a parameter-tree text file", txt)
exe = open(os.path.join(GAME, "SplitSecond.exe"), "rb").read()
sh = sorted(r["path"] for r in p18 if r["path"].startswith("global_shader_combos/"))
check("the 4 shader-combo paths are literals of the exe, and the entries are CXF and RDHS", len(sh) == 4 and all(p.encode() in exe.lower() for p in sh)
      and [open(f"{ROOT}/out/resident/{p}", "rb").read(4) for p in sh] == [b"CXF\0", b"RDHS", b"CXF\0", b"RDHS"], sh)
st = {s["stage"]: s for s in csv.DictReader(open(ROOT + "/analysis/ark-names-p18-stages.tsv"), delimiter="\t")}
a, b = st["vehicledatabase BonnetCamFile and BumperCamFile"], st["exe string paths"]
check("stages: 18 candidates for 9 names (bound 0.0001); 7,361 candidates for 4 names (bound 0.0457, under the 0.05 of grade A)",
      (a["candidates"], a["new"], a["chance_hits_bound"], b["candidates"], b["new"], b["chance_hits_bound"]) == ("18", "9", "0.0001", "7361", "4", "0.0457"))
r = subprocess.run(["python3", ROOT + "/tools/names/merge_levels.py", ROOT + "/analysis/ark-names-p18.tsv"], capture_output=True, text=True)
check("merging the table again adds and replaces nothing (idempotent)", "0 added, 0 replaced" in r.stdout, r.stdout[-80:])
rd = lambda p: open(os.path.join(ROOT, p)).read()
check("docs/03 has the P18 section and docs/review/17-annexes the annex row", "## Camera files and exe path strings (P18)" in rd("docs/03-names-and-hashes.md") and "check_names_p18.py" in rd("docs/review/17-annexes.md"))
done()
