"""P18 name rules: the bonnet and bumper camera files of the vehicle database, and every path the exe's strings spell that is still unnamed.

Writes analysis/ark-names-p18.tsv and analysis/ark-names-p18-stages.tsv. Merge: `python3 tools/names/merge_levels.py analysis/ark-names-p18.tsv [--apply]`
(idempotent). A candidate is accepted only if its hash is the hash of an entry; the stage lines carry the chance-hit bound candidates x targets / 2^32.
usage: python3 tools/names/p18.py
"""
import csv
import re

import lib

ROOT = lib.ROOT
KNOWN = {int(r["hash"], 16) for r in csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t")}
TYPE = {"params": "txt", "fxc": "cxf", "shaders": "rdhs", "xml": "txt", "txt": "txt"}


def vdb(attr):
    x = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()
    return sorted(set(re.findall(attr + r'="([^"]*)"', x)))


def main():
    u = lib.universe()
    rows, stages = [], []

    def stage(name, grade, cands):
        new = []
        for c in sorted(set(cands)):
            x = lib.h(c)
            if x in u and x not in KNOWN:
                new.append((x, c))
        bound = len(set(cands)) * len(u) / 2**32
        stages.append((name, grade, len(new), len(set(cands)), bound))
        for x, c in new:
            arks = sorted(u[x])
            ext = c.rsplit(".", 1)[-1]
            rows.append((f"{x:08x}", c, "+".join(sorted({lib.group(a) for a in arks})), TYPE.get(ext, "?"), "P18 " + name, grade, ",".join(arks)))

    dirs = ["vehicles/cameras/bonnetcameras/", "vehicles/cameras/bumpercameras/"]
    stage("vehicledatabase BonnetCamFile and BumperCamFile", "A", [lib.norm(d + v + ".params") for d in dirs for v in vdb("BonnetCamFile") + vdb("BumperCamFile")])
    cands = set()
    for r in csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"):
        if len(r) < 2:
            continue
        s = re.sub(r"^(Resident\(noassert\)\||Resident\||data\||\(noassert\)\|)", "", r[1]).replace("\\", "/")
        if ("/" in s or "." in s) and len(s) < 200 and "%" not in s:
            cands.add(lib.norm(s))
    stage("exe string paths", "A", cands)
    return rows, stages


if __name__ == "__main__":
    rows, stages = main()
    with open(ROOT + "/analysis/ark-names-p18.tsv", "w") as f:
        f.write("hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives\n")
        f.writelines("\t".join(r) + "\n" for r in sorted(rows))
    with open(ROOT + "/analysis/ark-names-p18-stages.tsv", "w") as f:
        f.write("stage\tgrade\tnew\tcandidates\tchance_hits_bound\n")
        for s in stages:
            f.write(f"{s[0]}\t{s[1]}\t{s[2]}\t{s[3]}\t{s[4]:.4f}\n")
    print(len(rows), "new rows")
    for s in stages:
        print(s)
