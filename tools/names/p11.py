"""P11 name rules: explicit paths, car/level template propagation and entry-targeted rules; writes analysis/ark-names-p11.tsv.

Each rule is a stage with a candidate count; entry-targeted rules compare a candidate with the hash of the one entry it
was derived from, so their chance-hit bound is candidates / 2^32. Merge with `python3 tools/names/merge_levels.py
analysis/ark-names-p11.tsv [--apply]`. usage: python3 tools/names/p11.py
"""
import csv
import glob
import os
import re
import sys

import numpy as np

import lib
import resolve
from resolve import CLEAN, R as _R


class R(_R):
    def ok(self, path, x):
        if path.endswith(".rdata"):
            return bool(CLEAN.match(path)) and self.t.get(x, {"bin"}) == {"bin"}
        return super().ok(path, x)

    def add(self, path, method, grade):
        return super().add(path, "P11 " + method, grade)

ROOT = lib.ROOT
OUT = ROOT + "/analysis/ark-names-p11.tsv"
M32 = np.uint64(0xFFFFFFFF)


def table():
    return list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))


def vdb():
    x = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()
    return {a: sorted(set(re.findall(a + r'="([^"]*)"', x))) for a in
            ("ID", "ModelFile", "HumanPhysicsFile", "AIPhysicsFile", "AudioFile", "BumperCamFile", "BonnetCamFile", "ChaseCamFile")}


def contents():
    """{hash: text of the extracted entry} for text entries."""
    out = {}
    for p in glob.glob(ROOT + "/out/**/_unnamed/*.txt", recursive=True):
        out.setdefault(int(os.path.basename(p)[:8], 16), p)
    return out


def hits_vs_target(r, x, dirs_h, dirs_l, dirs, stems, label):
    """Candidate = dir + stem (stem includes extension); returns (path|None, n_candidates)."""
    n = 0
    for s in stems:
        sh, sl = lib.h(s), len(s)
        v = (dirs_h.astype(np.uint64) * np.uint64(pow(31, sl, 1 << 32)) + np.uint64(sh)) & M32
        n += len(v)
        for i in np.nonzero(v == np.uint64(x))[0]:
            p = lib.norm(dirs[i] + s)
            if r.ok(p, x):
                return p, n
    return None, n


def main():
    r = R()
    rows = table()
    for t in rows:
        if (t["grade"] not in ("B", "C") or t["method"].startswith("level rule")) and not t["method"].startswith("P11 "):
            r.found[int(t["hash"], 16)] = (t["path"], t["method"], t["grade"])
    N = len(r.u)
    db = vdb()

    # 1. explicit paths verified by hash
    cams = db["ChaseCamFile"]
    r.stage("vehicledatabase ChaseCamFile", "A", [f"vehicles/cameras/chasecameras/{c}.params" for c in cams], len(cams), r.targets_for(".params"))
    cars = sorted({c.lower() for c in db["ID"] + db["ModelFile"]})
    suf = ["_high.model", "_low.model"]
    r.stage("car models bodies/%s/%s_{high,low}.model", "A", [f"vehicles/bodies/{c}/{c}{s}" for c in cars for s in suf], 2 * len(cars), r.targets_for(".model"))
    r.stage("car models frontend/bodies/%s/%s.model", "A", [f"vehicles/frontend/bodies/{c}/{c}.model" for c in cars], len(cars), r.targets_for(".model"))
    r.stage("Vehicles/CrashState/Generic.params", "A", ["vehicles/crashstate/generic.params"], 1, r.targets_for(".params"))
    sky = set()
    for p in glob.glob(ROOT + "/out/**/_unnamed/*.txt", recursive=True):
        sky.update(m.lower() for m in re.findall(rb"Filename = ([A-Za-z0-9_]+);", open(p, "rb").read()) for m in [m.decode()])
    r.stage("skydome/<Filename>.model", "A", [f"skydome/{s}.model" for s in sky], len(sky), r.targets_for(".model"))
    rigs = set()
    for l in open(ROOT + "/out/resident/environments/subtracklightrigs.txt"):
        if l.count(":") == 2:
            rigs.add(l.split(":")[2].strip().lower())
    r.stage("lightrigs/<rig>/<rig>.params", "A", [f"lightrigs/{g}/{g}.params" for g in rigs], len(rigs), r.targets_for(".params"))
    r.stage("lightrigs/<rig>/<rig> variants", "A",
            [f"lightrigs/{g}/{g}{e}" for g in rigs for e in (".lights", ".gbx", "")] + ["lightrigs/lightrignames.names", "params/lightrigdefaults.params"],
            3 * len(rigs) + 2, N)

    # 2. car-id and level propagation of the resolved paths
    allc = sorted({c.lower() for k in ("ID", "ModelFile", "HumanPhysicsFile", "AIPhysicsFile") for c in db[k]} | set(cars))
    cars = sorted(set(cars) | set(allc))
    carre = re.compile("|".join(sorted(map(re.escape, cars), key=len, reverse=True)))
    def prop(tag):
        for label, toks, rx in (("car id", cars, carre), ("level", resolve.LEVELS, re.compile("|".join(sorted(resolve.LEVELS, key=len, reverse=True))))):
            tm = {}
            for x, (p, m, g) in list(r.found.items()):
                if g in ("A", "B") and rx.search(p):
                    tm[rx.sub("\0", p)] = 1
            temps = [t for t in tm if t.count("\0") in (1, 2)]
            paths = [t.replace("\0", c) for t in temps for c in toks] if label == "car id" else [t.replace("\0", c) for t in temps for c in toks]
            r.stage(f"template propagation over {label}{tag}", "auto", paths, len(paths), N)

    prop('')

    # 3. per-car config files named by the physics-file ids and by the Config/Coronas headers
    cont = contents()
    heads = {}
    for x, p in cont.items():
        m = re.match(rb"!directory: /([^\r\n]*)", open(p, "rb").read(400))
        if m:
            heads[x] = [s.lower() for s in m.group(1).decode("latin1").strip("/").split("/")]
    cfg = sorted({n.lower() for k in ("HumanPhysicsFile", "AIPhysicsFile") for n in db[k]}
                 | {h[2] for h in heads.values() if h[:2] == ["vehicles", "config"] and len(h) == 3})
    r.stage("vehicles/handling/configs/<name>.params", "A", [f"vehicles/handling/configs/{n}.params" for n in cfg], len(cfg), r.targets_for(".params"))
    r.stage("vehicles/handling/configs/<name>.rdata", "A", [f"vehicles/handling/configs/{n}.rdata" for n in cfg], len(cfg), r.targets_for(".rdata"))
    r.stage("vehicles/bodies/<car>/coronas.params", "A", [f"vehicles/bodies/{c}/coronas.params" for c in allc], len(allc), r.targets_for(".params"))

    # 4. entry-targeted: directory header of a params entry x known dirs (levels and car ids exchanged) x stems of its segments
    lvl = resolve.LEVELS
    lre = re.compile("|".join(sorted(lvl, key=len, reverse=True)))
    kd = set(resolve.dirs_of(p for p, _, _ in r.found.values()))
    for d in list(kd):
        if lre.search(d):
            kd |= {lre.sub(l, d) for l in lvl}
        if carre.search(d):
            kd |= {carre.sub(c, d) for c in cars}
    known_dirs = sorted(kd)
    dh = np.array([lib.h(d) for d in known_dirs], dtype=np.uint32)
    new = tried = 0
    for x in sorted(r.left()):
        if x not in heads:
            continue
        segs = heads[x]
        stems = set()
        toks = segs + ["_".join(segs[i:]) for i in range(1, len(segs))]
        for ext in (".params", ".xml", ".txt", ""):
            for a in toks:
                stems.add(a + ext)
                for b in segs:
                    stems.add(f"{a}_{b}{ext}")
        dyn = ["/".join(segs[:k]) + "/" for k in range(len(segs))] + ["/".join(segs[:k]) + "/" for k in range(1, len(segs))]
        dyn += ["cameras/" + d for d in dyn] + [f"environments/levels/{l}/cameras/{d}" for l in lvl for d in ("",) + tuple(dyn[:3])]
        dyn = sorted(set(dyn) - kd)
        dd = np.array([lib.h(d) for d in dyn], dtype=np.uint32)
        p, n = hits_vs_target(r, x, np.concatenate([dh, dd]), None, known_dirs + dyn, sorted(stems), "hdr")
        tried += n
        if p and r.add(p, "directory header x known dirs x stems", "A"):
            new += 1
    r.stats.append(("directory header x known dirs x stems", "A", new, tried, tried / 2**32))
    print("header rule", new, tried)
    # 5. sibling extensions of the stems found by this run
    ext_all = [e for e in resolve.TEXT_EXT + list(resolve.TYPED) if e]
    for rnd in range(2):
        stems = sorted({p.split(".")[0] for x, (p, m, g) in r.found.items() if m.startswith("P11 ") and "." in p.rsplit("/", 1)[-1]})
        before = len(r.found)
        for e in ext_all:
            r.cross(f"sibling {e} of P11 stems r{rnd}", "auto", stems, [e], targets=r.targets_for(e))
        if len(r.found) == before:
            break
    prop(" (after siblings)")
    stems = sorted({p.split(".")[0] for x, (p, m, g) in r.found.items() if m.startswith("P11 ") and "." in p.rsplit("/", 1)[-1]})
    for e in ext_all:
        r.cross(f"sibling {e} of P11 stems r2", "auto", stems, [e], targets=r.targets_for(e))
    return r


def write(r):
    rows = []
    for x, (path, method, grade) in sorted(r.found.items()):
        if not method.startswith("P11 "):
            continue
        arks = sorted(r.u[x])
        grp = sorted({lib.group(a) for a in arks})
        rows.append((f"{x:08x}", path, "+".join(grp), "+".join(sorted(r.t.get(x, {"?"}))), method, grade, ",".join(arks)))
    with open(OUT, "w") as f:
        f.write("hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives\n")
        f.writelines("\t".join(x) + "\n" for x in rows)
    return rows


if __name__ == "__main__":
    r = main()
    rows = write(r)
    with open(ROOT + "/analysis/ark-names-p11-stages.tsv", "w") as f:
        f.write("stage\tgrade\tnew\tcandidates\tchance_hits_bound\n")
        for st in r.stats:
            f.write(f"{st[0]}\t{st[1]}\t{st[2]}\t{st[3]}\t{st[4]:.4f}\n")
    print(len(rows), "new rows ->", OUT)
