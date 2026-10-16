#!/usr/bin/env python3
"""Inventory of the .w57 files: python3 tools/hkx/inventory.py [out_root]  (needs hkx/target/debug/hkx-dump)."""
import collections, glob, re, subprocess, sys

root = sys.argv[1] if len(sys.argv) > 1 else "out"
files = sorted(glob.glob(f"{root}/**/*.w57", recursive=True))
out = subprocess.run(["hkx/target/debug/hkx-dump", *files], capture_output=True, text=True).stdout

blocks = re.split(r"(?m)^(?=\S)", out)
ok = err = 0
objs = collections.Counter(); nfiles = collections.Counter(); roots = collections.Counter()
ver = collections.Counter(); tags = collections.Counter(); sizes = []; nobj_sec = collections.Counter()
for b in blocks:
    if not b.strip():
        continue
    if "\tERREUR\t" in b:
        err += 1; print("ERREUR", b.strip()); continue
    m = re.match(r"(\S+): (\S+) v(\d+) tag=(\d+) size=(\d+) sections=(\d+) racine=(\S+)", b)
    ok += 1
    ver[m[2]] += 1; tags[m[4]] += 1; sizes.append(int(m[5])); roots[m[7]] += 1
    seen = set()
    for sec, cls, n in re.findall(r"obj s(\d) (\S+) x(\d+)", b):
        if sec == "2" or True:
            objs[(sec, cls)] += int(n); nfiles[(sec, cls)] += 1
sizes.sort()
print(f"fichiers: {len(files)} ok={ok} erreurs={err}")
print("versions:", dict(ver), "userTag:", dict(tags))
print(f"tailles: min={sizes[0]} med={sizes[len(sizes)//2]} max={sizes[-1]} total={sum(sizes)}")
print("racines:", dict(roots))
print("section\tclasse\tobjets\tfichiers")
for (s, c), n in sorted(objs.items(), key=lambda kv: (kv[0][0] != "2", -kv[1])):
    print(f"{s}\t{c}\t{n}\t{nfiles[(s, c)]}")
