"""SPEC names-5 (W3): digit and sibling variants of resolved paths, a decoy-controlled vocabulary sweep, and the signatures of what stays anonymous.

  analysis/ark-names-w3.tsv (written by tools/names/w3.py) is merged into analysis/ark-names.tsv: 199 rows, 59 grade A and 140 grade B.
  analysis/ark-names-r7.tsv (211 grade A rows) is merged too.
"""
import collections
import csv
import glob
import os
import struct
import subprocess

from common import GAME, ROOT, arks, check, done, hash_path

rd = lambda p: open(os.path.join(ROOT, p)).read()
rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
by = {r["hash"]: r for r in rows}
w3 = [r for r in rows if r["method"].startswith("W3 ")]
src = list(csv.DictReader(open(ROOT + "/analysis/ark-names-w3.tsv"), delimiter="\t"))
check("199 rows carry a W3 method (59 A, 140 B) and every one re-hashes to its entry",
      len(w3) == 199 and collections.Counter(r["grade"] for r in w3) == {"A": 59, "B": 140} and all(hash_path(r["path"]) == int(r["hash"], 16) for r in w3), len(w3))
check("the W3 table is merged as written (same hashes, paths, grades)", {(r["hash"], r["path"], r["grade"]) for r in src} == {(r["hash"], r["path"], r["grade"]) for r in w3})
r7 = list(csv.DictReader(open(ROOT + "/analysis/ark-names-r7.tsv"), delimiter="\t"))
check("the 211 R7 rows are merged with the same paths, grade A", len(r7) == 211 and all(by[r["hash"]]["path"] == r["path"] and by[r["hash"]]["grade"] == "A" for r in r7))

fam = collections.Counter(r["method"][3:30] for r in w3)
check("rows by rule: digit variants 66, sibling extensions 54, sweep clusters 59, sweep stems 20", sorted(fam.values()) == [20, 54, 59, 66], dict(fam))
paths = {r["path"] for r in w3}
check("the sweep clusters are 50 physicsdebris models (r0108) and 9 `<level>_po.textures` files at the archive root",
      sum(p.startswith("physicsdebris/") and p.endswith(".model") for p in paths) == 50 and sum(p.endswith("_po.textures") and "/" not in p for p in paths) == 9)
check("sectors/<level>.{fxc,shaderinst,shaders,textures} for the 11 levels with a sector table",
      sum(p.startswith("sectors/") for p in paths) == 44 and {p.rsplit(".", 1)[1] for p in paths if p.startswith("sectors/")} == {"fxc", "shaderinst", "shaders", "textures"})
check("the sweep stems hitting five extensions are skydome/skydome and ui/frontend/models/{fe_good_clouds,placeholder,supercar_09}",
      {p.rsplit(".", 1)[0] for p in paths if "W3 vocabulary sweep, stems" in by[f"{hash_path(p):08x}"]["method"]} == {"skydome/skydome", "ui/frontend/models/fe_good_clouds", "ui/frontend/models/placeholder", "ui/frontend/models/supercar_09"})

st = {s["stage"]: s for s in csv.DictReader(open(ROOT + "/analysis/ark-names-w3-stages.tsv"), delimiter="\t")}
check("stages: digit variants 951,890 candidates / 66 hits / bound 0.92 (B); siblings 112,840 / 54 / 0.11 (B); sweep 113,152,464 candidates, clusters 59 (A), stems 20 (B)",
      [(s["candidates"], s["new"], s["grade"]) for s in st.values()] == [("951890", "66", "B"), ("112840", "54", "B"), ("113152464", "59", "A"), ("113152464", "20", "B")]
      and [round(float(s["chance_hits_bound"]), 2) for s in st.values()] == [0.92, 0.11, 0.0, 0.82], [s["chance_hits_bound"] for s in st.values()])
check("every stage grade follows its bound (A under 0.05, B under 1)", all(s["grade"] == ("A" if float(s["chance_hits_bound"]) < 0.05 else "B") for s in st.values()))
r = subprocess.run(["python3", ROOT + "/tools/names/merge_levels.py", ROOT + "/analysis/ark-names-w3.tsv"], capture_output=True, text=True)
check("merging the table again adds and replaces nothing (idempotent)", "0 added, 0 replaced" in r.stdout, r.stdout[-80:])

# what is left, by first bytes of the extracted payload (anonymous set before W3 = current anonymous set + the W3 hashes)
files = {}
for p in glob.glob(ROOT + "/out/**/_unnamed/*", recursive=True):
    files.setdefault(int(os.path.basename(p)[:8], 16), p)
uni = set()
for p in arks():
    d = open(p, "rb").read()
    for i in range(struct.unpack_from("<I", d, 8)[0]):
        _, _, s, _, hh = struct.unpack_from("<5I", d, 0x18 + 20 * i)
        if s:
            uni.add(hh)
anon = uni - {int(r["hash"], 16) for r in rows}
j24 = {int(r["hash"], 16) for r in rows if r["method"].startswith("J24 ")}
check("26,665 entries, 24,145 resolved (22,692 before the J24 rules), 2,520 anonymous (3,973 before)", (len(uni), len(rows), len(anon), len(j24)) == (26665, 24145, 2520, 1453))
if files:
    pre = anon | j24 | {int(r["hash"], 16) for r in w3}
    sig = [b"FEV1", b"FSB4", b"RIFF", b"DDS ", b"BIK", b"OggS", b"TONIC", b"<?xml", b"<Root", b"{", b"!directory"]
    c = collections.Counter()
    for h in pre:
        if h in files:
            b = open(files[h], "rb").read(64)
            c[next((s.decode() for s in sig if b.startswith(s)), "other")] += 1
    check("the 4,172 hashes anonymous after R7: no FEV1, FSB4, RIFF, DDS, BIK, OggS, TONIC or JSON header; 535 `<Root` and 2 `<?xml` (XML), 463 `!directory` (settings), 51 without extracted payload",
          len(pre) == 4172 and c["<Root"] == 535 and c["<?xml"] == 2 and c["!directory"] == 463 and not any(c[s.decode()] for s in sig[:7] + sig[9:10]) and sum(h not in files for h in pre) == 51, dict(c))
done()
