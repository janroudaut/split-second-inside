"""SPEC names-6 (J24): new derivation rules against the 3,973 entries anonymous after W3, and what stays anonymous.

  analysis/ark-names-j24.tsv (written by tools/names/j24.py) is merged into analysis/ark-names.tsv and ssark/names.tsv by
  tools/names/merge_levels.py: 1,453 rows (1,424 grade A, 29 grade B). Each row re-hashes to the hash of an entry that was
  anonymous, its path is unique, and no other row has that path.
"""
import collections
import csv
import glob
import os
import re
import struct
import subprocess

from common import GAME, ROOT, arks, check, done, hash_path

rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
by = {r["hash"]: r for r in rows}
j24 = [r for r in rows if r["method"].startswith("J24 ")]
src = list(csv.DictReader(open(ROOT + "/analysis/ark-names-j24.tsv"), delimiter="\t"))
st = list(csv.DictReader(open(ROOT + "/analysis/ark-names-j24-stages.tsv"), delimiter="\t"))

entries = collections.defaultdict(set)
for p in arks():
    with open(p, "rb") as f:
        n = struct.unpack_from("<I", f.read(24), 8)[0]
        f.seek(24)
        tab = f.read(20 * n)
    for i in range(n):
        _, _, s, _, hh = struct.unpack_from("<5I", tab, 20 * i)
        if s:
            entries[hh].add(os.path.basename(p))

check("1,453 rows carry a J24 method (1,424 grade A, 29 grade B), none grade C, and every one re-hashes to its entry",
      len(j24) == 1453 and collections.Counter(r["grade"] for r in j24) == {"A": 1424, "B": 29} and all(hash_path(r["path"]) == int(r["hash"], 16) for r in j24), len(j24))
check("the J24 table is merged as written (same hashes, paths, grades, archives)",
      {(r["hash"], r["path"], r["grade"], r["archives"]) for r in src} == {(r["hash"], r["path"], r["grade"], r["archives"]) for r in j24})
check("every J24 hash is an entry of the archives listed in its row", all(set(r["archives"].split(",")) == entries[int(r["hash"], 16)] for r in j24))
others = [r for r in rows if not r["method"].startswith("J24 ")]
check("the J24 hashes were anonymous (22,692 other rows), no J24 path is the path of another row, no path or hash repeats",
      len(others) == 22692 and not ({r["path"] for r in j24} & {r["path"] for r in others}) and len({r["path"] for r in rows}) == len(rows) == len({r["hash"] for r in rows}))
check("by group: resident 1,209, level 150, powerplays 78, seclusion 16",
      collections.Counter(r["group"] for r in j24) == {"resident": 1209, "level": 150, "powerplays": 78, "seclusion": 16})
tsv = [l.split("\t") for l in open(ROOT + "/ssark/names.tsv").read().splitlines()]
grades = collections.Counter(r["grade"] for r in rows)
check("24,145 of 26,665 hashes resolved (90.5 %), 2,520 anonymous; grades A 22,011, B 1,425, L 528, C 181; ssark/names.tsv keeps the 23,964 non-C rows",
      (len(entries), len(rows), len(entries) - len(rows)) == (26665, 24145, 2520) and dict(grades) == {"A": 22011, "B": 1425, "L": 528, "C": 181}
      and round(100 * len(rows) / len(entries), 1) == 90.5 and len(tsv) == len(rows) - grades["C"] == 23964 and {a[0]: a[1] for a in tsv} == {r["hash"]: r["path"] for r in rows if r["grade"] != "C"})

# --- the table of rules ----------------------------------------------------------------------------------------------
check("the stage table sums to the 1,453 rows and each stage grade follows its chance-hit bound (A under 0.05, B under 1)",
      sum(int(s["new"]) for s in st) == 1453 and all(s["grade"] == ("A" if float(s["chance_hits_bound"]) < 0.05 else "B" if float(s["chance_hits_bound"]) < 1 else "C") for s in st))
new = {s["stage"]: int(s["new"]) for s in st}
check("rows per rule: car families 468 (mid 188, xlow 186, bodypaint 47, damagemap 47), takedown cameras 81, level params 45, directory x basename 57, seclusion 16, level folder 7",
      [new["car family _mid"], new["car family _xlow"], new["car family _bodypaint"], new["car family _damagemap"], new["level takedown camera files"],
       new["level params families"], new["directory x repeated basename"], new["seclusion files"], new["level folder added or removed"]] == [188, 186, 47, 47, 81, 45, 57, 16, 7], new)
check("sibling extensions: .low.textures 193, .streamtex 47, .deform 47, .parts 46, .phys 46, .mcl 22, .tex.crcs 5, .rdata 3 (the others 0)",
      {k[len("sibling extension "):]: v for k, v in new.items() if k.startswith("sibling extension ") and v} ==
      {".low.textures": 193, ".streamtex": 47, ".deform": 47, ".parts": 46, ".phys": 46, ".mcl": 22, ".tex.crcs": 5, ".rdata": 3}, new)
tt = [s for s in st if s["stage"].startswith("text tokens")]
check("text-file tokens as package stems: 330 rows where 10 or more stems hit in a directory, 40 where one token hits in 3 or more directories; the decoy run (entry hashes shifted by 0x9e3779b9) gives 0 false rows in both shapes",
      sorted(int(s["new"]) for s in tt) == [40, 330] and all("0 false rows" in s["note"] for s in tt) and all(s["grade"] == "A" for s in tt), [(s["new"], s["note"]) for s in tt])
check("the 29 grade B rows are 11 `.mcl` and 5 `.tex.crcs` siblings and 6 repeated file names (children of grade B rows) and the 7 level-folder rows (rule bound), and say so in their method",
      collections.Counter(re.sub(r" \[grade B.*", "", r["method"]) for r in j24 if r["grade"] == "B") == collections.Counter({"J24 sibling extension .mcl of resolved stems": 11, "J24 sibling extension .tex.crcs of resolved stems": 5, "J24 resolved directory x file name repeated in >= 5 directories": 6, "J24 resolved path with the environments/levels/<level>/ folder added or removed": 7})
      and all("[grade B:" in r["method"] for r in j24 if r["grade"] == "B"))

# --- content filters ----------------------------------------------------------------------------------------------------
files = {}
for p in glob.glob(ROOT + "/out/*/_unnamed/*") + glob.glob(ROOT + "/out/levels/*/_unnamed/*"):
    files.setdefault(int(os.path.basename(p)[:8], 16), p)
TYPED = {".model.stream": "bin", ".model": "r0108", ".shaderinst": "irds", ".shaders": "rdhs", ".fxc": "cxf", ".textures": "sxet"}
bad = []
for r in j24:
    p, h = r["path"], int(r["hash"], 16)
    f = files.get(h)
    ext = next((e for e in sorted(TYPED, key=len, reverse=True) if p.endswith(e)), None)
    if ext and (f is None or not f.endswith("." + TYPED[ext])):
        bad.append(p)
    if f and p.endswith(".params") and not open(f, "rb").read(16).startswith(b"!directory"):
        bad.append(p)
    if f and p.endswith(".xml") and not open(f, "rb").read(16).startswith(b"<"):
        bad.append(p)
check("content filters of resolve.R.ok: a typed extension names an entry of that sniffed type (never an entry without payload), `.params` starts with `!directory`, `.xml` with `<`", not bad, bad[:3])
td = [r for r in j24 if "takedownsequences" in r["method"]]
heads = [open(files[int(r["hash"], 16)], "rb").read(300).split(b"\n")[0].decode("latin1").strip().rsplit("/", 1)[-1].lower() for r in td]
check("81 level takedown camera files, and the leaf of each `!directory:` header is the file stem",
      len(td) == 81 and heads == [r["path"].rsplit("/", 1)[1][:-7] for r in td])
stx = [r for r in j24 if r["path"].endswith(".streamtex")]
check("47 `.streamtex` rows (vehicles/frontend/bodies/<car>/<car>) are `u32 size | DDS` payloads, the layout of docs/47 section 5.1",
      len(stx) == 47 and all(open(files[int(r["hash"], 16)], "rb").read(8)[4:8] == b"DDS " for r in stx))
check("every one of the 16 entries of seclusion.ark is named (`environments/levels/<level>/subtracks/<k>/<level>_<k>.seclusion`)",
      sum(1 for h, a in entries.items() if a == {"seclusion.ark"}) == 16 and all(by[f"{h:08x}"]["path"].endswith(".seclusion") for h, a in entries.items() if a == {"seclusion.ark"}))

# --- what the car families prove and what they do not ----------------------------------------------------------------------
cars = sorted({r["path"].split("/")[2] for r in rows if r["path"].startswith("vehicles/bodies/") and r["grade"] in ("A", "L")})
fam = {s: {c for c in cars if any(r["path"].startswith(f"vehicles/bodies/{c}/{c}{s}.") for r in j24)} for s in ("_mid", "_xlow", "_bodypaint", "_damagemap")}
check("each car-family suffix names a package in 46 to 47 of the 50 body directories, and the four members of a `_mid` / `_xlow` package share one stem hash",
      {k: len(v) for k, v in fam.items()} == {"_mid": 47, "_xlow": 47, "_bodypaint": 47, "_damagemap": 47}
      and all(len({(((int(r["hash"], 16) - hash_path(e)) * pow(pow(31, len(e), 1 << 32), -1, 1 << 32)) & 0xFFFFFFFF)
                   for r in j24 for e in [".fxc", ".model", ".shaders", ".shaderinst"] if r["path"] == f"vehicles/bodies/{c}/{c}{s}{e}"}) == 1
              for s in ("_mid", "_xlow") for c in fam[s]), {k: len(v) for k, v in fam.items()})
exe = open(GAME + "/SplitSecond.exe", "rb").read()
at = exe.find(b"XLow\x00")
check("the suffix spellings are attested in the executable: the string table `XLow`, `Low`, `Mid`, `High` after the format `%s/%s_%s` (file offset 0x7a59a4), and the format strings `%s/%s_bodyPaint`, `Vehicles/Bodies/%s/%s_damageMap`",
      at == 0x7A59A4 and exe[at : at + 24] == b"XLow\x00\x00\x00\x00Low\x00Mid\x00High\x00\x00\x00\x00" and b"%s/%s_bodyPaint\x00" in exe and b"Vehicles/Bodies/%s/%s_damageMap\x00" in exe, hex(at))
fe = open(ROOT + "/out/resident/ui/frontend/frontendmapv2.xml", "rb").read().decode("latin1")
names = {m.lower() for m in re.findall(r'fileName="([^"]*)"', fe)}
ui = {r["path"][len("ui/frontend/models/"):].rsplit(".", 1)[0] for r in j24 if r["path"].startswith("ui/frontend/models/")}
check("the 308 `ui/frontend/models/` rows are 62 stems (two members without extracted payload, `.model` and `.shaderinst` of two stems, stay anonymous), all of them `fileName` values of the named file ui/frontend/frontendmapv2.xml (62 distinct values once the case is dropped)",
      sum(1 for r in j24 if r["path"].startswith("ui/frontend/models/")) == 308 and len(ui) == 62 and ui == names, (len(ui), len(names)))

r = subprocess.run(["python3", ROOT + "/tools/names/merge_levels.py", ROOT + "/analysis/ark-names-j24.tsv"], capture_output=True, text=True)
check("merging the table again adds and replaces nothing (idempotent)", "0 added, 0 replaced" in r.stdout, r.stdout[-60:])

# --- what stays anonymous ------------------------------------------------------------------------------------------------------
anon = [h for h in entries if f"{h:08x}" not in by]
cls = collections.Counter()
sub = collections.Counter()
for h in anon:
    f = files.get(h)
    g = "resident" if "resident.ark" in entries[h] else "level" if any(not a.endswith("powerplays.ark") for a in entries[h]) else "powerplays"
    t = f.rsplit(".", 1)[-1] if f else "none"
    cls[(g, t)] += 1
    if f and t == "txt":
        b = open(f, "rb").read(40)
        sub["empty root xml" if b.startswith(b'<Root FileVersion="0.1000000"/>') else "xml" if b.startswith((b"<Root", b"<?xml")) else "settings tree" if b.startswith(b"!directory") else "other text"] += 1
    if f and t == "bin" and open(f, "rb").read(8)[4:8] == b"DDS ":
        sub["streamtex"] += 1
check("2,520 hashes stay anonymous (26,665 - 24,145)", len(anon) == 2520 and sum(cls.values()) == 2520)
check("anonymous by group and sniffed type: resident text 789, sxet 153, cxf 216, rdhs 217, irds 214, r0108 215, bin 79, gfx 22, no payload 22; level text 140, bin 149, sxet 59, cxf/irds/rdhs 57 each, r0108 39, w57 1; powerplays text 24, no payload 10",
      cls == collections.Counter({("resident", "txt"): 789, ("resident", "sxet"): 153, ("resident", "cxf"): 216, ("resident", "rdhs"): 217, ("resident", "irds"): 214,
                                  ("resident", "r0108"): 215, ("resident", "bin"): 79, ("resident", "gfx"): 22, ("resident", "none"): 22, ("powerplays", "none"): 10,
                                  ("level", "txt"): 140, ("level", "bin"): 149, ("level", "sxet"): 59, ("level", "cxf"): 57, ("level", "irds"): 57, ("level", "rdhs"): 57,
                                  ("level", "r0108"): 39, ("level", "w57"): 1, ("powerplays", "txt"): 24}), dict(cls))
inv = lambda e: pow(pow(31, len(e), 1 << 32), -1, 1 << 32)
stem_sx = {((h - hash_path(".textures")) * inv(".textures")) & 0xFFFFFFFF for h in anon if files.get(h, "").endswith(".sxet")}
stem_st = [((h - hash_path(".streamtex")) * inv(".streamtex")) & 0xFFFFFFFF for h in anon if files.get(h, "").endswith(".bin") and open(files[h], "rb").read(8)[4:8] == b"DDS "]
check("anonymous text: 336 settings trees, 264 xml, 254 empty `<Root FileVersion=\"0.1000000\"/>` files (33 bytes), 99 other text; 40 anonymous `streamtex` payloads, and the stem of each (hash minus `.streamtex`) is the stem of an anonymous `.textures` set (40 of 40)",
      dict(sub) == {"settings tree": 336, "xml": 264, "empty root xml": 254, "other text": 99, "streamtex": 40} and len(stem_st) == 40 and all(s in stem_sx for s in stem_st), dict(sub))
exes = ["%s/%s/%s.parts", "%s/%s/%s.phys", "%s/%s/%s.deform", "%s.low.textures", "Vehicles/Bodies/%s/%s.rdata", "%s(noassert)|%s/%s.streamtex", "Seclusion(noassert)|Environments/Levels/%s/Subtracks/%s/%s_%s.seclusion"]
check("the sibling and seclusion rules follow format strings of the executable: " + ", ".join(exes), all(e.encode() + b"\x00" in exe for e in exes), [e for e in exes if e.encode() + b"\x00" not in exe])
done()
