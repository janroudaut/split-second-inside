"""Markdown tables of analysis/vehicle-registry-all.tsv with the `Default` values: registry_md.py > tables.md"""
import csv
import os
import re
import statistics
import sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.append(ROOT + "/specs/checks")
from common import out_walk  # noqa: E402
rows = list(csv.DictReader(open(os.path.join(ROOT, "analysis/vehicle-registry-all.tsv")), delimiter="\t"))
default, grp = {}, None
for line in open(os.path.join(ROOT, "out/resident/_unnamed/974adf53.txt"), encoding="latin1"):
    line = line.rstrip("\n")
    if line.startswith("/"):
        grp = line[:-1].split("/Vehicles/Config/Default", 1)[1].lstrip("/")
    elif (m := re.match(r"^\t'(?:\d+;)?(.*)' = (.*?)(?: \(.*\))?;$", line)) and grp is not None:
        default.setdefault((grp, m.group(1)), m.group(2))


vals = defaultdict(list)
for dp, _d, fs in out_walk():
    for f in fs:
        p = os.path.join(dp, f)
        if f.endswith(".txt") and open(p, "rb").read(30).startswith(b"!directory: /Vehicles/Config"):
            g = None
            for line in open(p, encoding="latin1"):
                if line.startswith("/"):
                    rest = line[:-2].split("/Vehicles/Config/", 1)[1]
                    g = rest.split("/", 1)[1] if "/" in rest else ""
                elif (m := re.match(r"^\t'(?:\d+;)?(.*)' = (-?[\d.e+-]+)(?: \(.*\))?;$", line)):
                    vals[(g, m.group(1))].append(float(m.group(2)))


def med(k):
    v = vals.get(k)
    return "%.6g" % statistics.median(v) if v else ""


def short(v):
    return v if len(v) < 24 else v[:21] + "..."


names = {}
for r in rows:
    t = names.setdefault((r["registrar"], r["vehicle_offset"]), [])
    if r["group"].split("/")[0] not in t:
        t.append(r["group"].split("/")[0])
names = {k: " + ".join(v) for k, v in names.items()}
bases = sorted(names, key=lambda k: int(k[1].split("#")[0], 16))
rows = [r for r in rows if not r["vehicle_offset"].endswith("#1")]
for i, k in enumerate(bases):
    size = int(bases[i + 1][1].split("#")[0], 16) - int(k[1].split("#")[0], 16) if i + 1 < len(bases) else None
    if k[1].endswith("#1"):
        continue
    title = names[k] if "#" not in k[1] else "Rear Wheels (`+0x910`, arg 0) et Front Wheels (`+0xae0`, arg 1), schémas identiques"
    print(f"\n#### `{k[0]}` @ `+{k[1].split('#')[0]}` : {title}" + (f" ({size:#x} octets)" if size else ""))
    print("\n| Groupe | Réglage | Déc. | Type | Min / max | `Default` | Médiane |\n|---|---|---|---|---|---|---|")
    for r in (x for x in rows if (x["registrar"], x["vehicle_offset"]) == k):
        n = re.sub(r"^\d+;", "", r["name"])
        g = r["group"]
        if r["kind"] == "curve":
            c, v = re.match(r"cols=(.*?) v=(.*)", r["extra"]).groups()
            c, v = c.split("|"), v.split(",")
            rng = f"y {v[0]}..{v[1]} ; {c[1]} 0..{v[3]} ; {c[2]} 0..{v[5]}"
        else:
            rng = f"{r['min']} .. {r['max']}" if r["min"] else ""
        kind = {"curve": "courbe 10 pts", "vec3": "vecteur 3", "float": "flottant", "bool": "booléen"}[r["kind"]]
        d = default.get((r["group"], n), "")
        print(f"| {g} | {n} | {r['field_offset']} | {kind} | {rng} | {short(d) if r['kind'] != 'curve' else ''} | {med((r['group'], n)) if r['kind'] == 'float' else ''} |")
