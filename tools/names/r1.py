"""R1 name rules (round 2): sector models, level debris and powerplay shader sets, and the rules added below.

Writes analysis/ark-names-r1.tsv and analysis/ark-names-r1-stages.tsv. Merge: `python3 tools/names/merge_levels.py
analysis/ark-names-r1.tsv [--apply]` (idempotent). A candidate is accepted only if its hash is the hash of an entry whose
sniffed type fits the extension; each stage carries the chance-hit bound candidates x targets / 2^32 (targets = unresolved
entries the extension could name), graded A under 0.05, B under 1, C above.
usage: python3 tools/names/r1.py
"""
import csv
import os
import re
import struct
import sys

import lib
import resolve

ROOT = lib.ROOT
sys.path.insert(0, ROOT + "/specs/checks")
import levelark as la  # noqa: E402

LV = la.LEVELS
resolve.TYPED.update({".mcl": {"irds"}, ".tex.crcs": {"bin"}, ".lights": {"bin"}})
PKG = {
    "resident": [("r0108", ".model"), ("irds", ".shaderinst"), ("rdhs", ".shaders"), ("cxf", ".fxc"), ("sxet", ".textures")],
    "powerplays": [("r0108", ".model"), ("irds", ".mcl"), ("bin", ".tex.crcs")],
}
LVP = ["airport_test_03", "docks", "downtown", "end_sequence", "graveyard", "powerplant"]


class R(resolve.R):
    """Resolver that also pins the archive group of the sector rules."""

    want = None

    def __init__(self):
        super().__init__()
        self.known = {int(x["hash"], 16) for x in csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t") if not x["method"].startswith("R1 ")}

    def open_entry(self, x, t, group):
        return x in self.u and x not in self.known and x not in self.found and t in self.t.get(x, ()) and any(lib.group(a) == group for a in self.u[x])

    def stem_stage(self, name, group, stems, min_members=2):
        """A stem is accepted when at least min_members files of its package hash into unresolved entries of the group; the bound is the joint one (two independent matches)."""
        primary = sum(1 for x in self.u if self.open_entry(x, PKG[group][0][0], group))
        stems = sorted({lib.norm(s) for s in stems})
        n = 0
        for s in stems:
            mem = [(lib.h(s + e), s + e) for t, e in PKG[group] if self.open_entry(lib.h(s + e), t, group)]
            if len(mem) >= min_members:
                n += sum(self.add(p, name, "A") for _, p in mem)
        e = len(stems) * (primary / 2**32) * ((len(PKG[group]) - 1) * primary / 2**32)
        g = "A" if e < 0.05 else "B" if e < 1 else "C"
        for x, (p, m, gr) in list(self.found.items()):
            if m == "R1 " + name:
                self.found[x] = (p, m, g)
        self.stats.append((name, g, n, len(stems), e))
        print(f"{name:50s} {g} +{n:5d}  candidates {len(stems):>13,}  chance hits <= {e:.4f}", flush=True)

    def add(self, path, method, grade):
        return super().add(path, "R1 " + method, grade)


def sector_names(level):
    d = la.level_arks(level)["main"].get(f"sectors/{level}.sectorinfo")
    n = struct.unpack_from("<I", d, 8)[0]
    return [d[12 + 532 * i : 12 + 532 * i + 64].split(b"\0")[0].decode() for i in range(n)]


def car_ids():
    x = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()
    return sorted({v.lower() for v in re.findall(r'(?:ID|ModelFile)="([^"]*)"', x)})


def powerplay_refs():
    """Relative powerplay model paths (level and generic/ stripped) spelled in timelines, havok packfiles and moving_assets.xml."""
    rel = set()
    A = "powerplays/animations/"
    pp = la.powerplays()
    names = [x["path"] for x in csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t") if x["path"].startswith("powerplays/timelines/") or x["path"].endswith("moving_assets.xml")]
    texts = [pp.get(p) for p in names]
    for l in LVP:
        main = la.level_arks(l)["main"]
        texts.append(main.get("moving_assets.xml"))
        texts += [main.get(f"subtracks/{s}/{l}.hkpps") for s in la.SUBS]
    for d in texts:
        if not d:
            continue
        found = re.findall(rb'Effect_Name="([^"]*)"', d) + re.findall(rb"[A-Za-z0-9_:/\\.\-]*[Aa]nimations[/\\][A-Za-z0-9_/\\.\-]+", d)
        found += [m[1] + m[0] for m in re.findall(rb'<INSTANCE Name="([^"]*)" Path="([^"]*)"', d)]
        for f in found:
            f = f.decode("latin1").replace("\\", "/").lower()
            m = re.search(r"animations/(.*)$", f)
            if not m:
                continue
            parts = re.sub(r"_animation$", "", m.group(1)).strip("/").split("/")
            if parts[0] in LVP:
                parts = parts[1:]
            if parts and parts[0] == "generic":
                parts = parts[1:]
            if len(parts) >= 2:
                rel.add("/".join(parts))
    return sorted(rel)


def physics_instance_names():
    """Identifier-like tokens of the level rigid-body packfiles (instanceName of the prop groups)."""
    out = set()
    for l in LVP + ["nem_downtown", "nem_graveyard", "nem_storm", "nem_training", "nem_warehouse"]:
        main = la.level_arks(l)["main"]
        for s in la.SUBS:
            d = main.get(f"subtracks/{s}/{l}.hkrbs")
            if d:
                out |= {m.group(0).decode().lower() for m in re.finditer(rb"[A-Za-z0-9_\-]{3,60}", d)}
    return sorted(out)


def main():
    r = R()
    sectors = sorted({s for l in LV for s in sector_names(l)})
    rigs = range(10)

    r.want = {"static", "stream"}
    mdl = [f"{s}_rig{k}{v}.model" for s in sectors for k in rigs for v in ("l", "md")]
    stm = [f"{s}_rig{k}md.model.stream" for s in sectors for k in rigs]
    r.stage("sector model <sector>_rig<k>{l,md}.model", "auto", mdl, len(mdl), r.targets_for(".model"))
    r.stage("sector stream <sector>_rig<k>md.model.stream", "auto", stm, len(stm), r.targets_for(".model.stream"))
    r.want = None

    debris = ["physicsdebris/" + f for f in ("materials.shaders", "materials.fxc", "materials.textures", "materials.shaderinst", "backed.hk", "nonbacked.hk")]
    r.stage("PhysicsDebris materials and hk files", "auto", debris, len(debris) * 5, len(r.u))

    pps = [f"powerplays/animations/{l}/{l}_pps.{e}" for l in LV for e in ("fxc", "shaders", "shaderinst", "textures")]
    r.stage("powerplay system shader set <level>_pps", "auto", pps, len(pps), len(r.u))

    cars = car_ids()
    wheels = [f"vehicles/bodies/{c}/{c}_{w}_{l}.{e}" for c in cars for w in ("fw", "bw") for l in ("high", "mid", "low") for e in ("model", "shaders", "fxc", "shaderinst")]
    wheels += [f"vehicles/bodies/{c}/{c}_whls.textures" for c in cars]
    r.stage("wheel models <car>_{fw,bw}_{high,mid,low} and <car>_whls.textures", "auto", wheels, len(wheels), len(r.u))

    rel = powerplay_refs()
    stems = [f"powerplays/animations/{l}/{g}{x}" for x in rel for l in LVP for g in ("", "generic/")] + [f"powerplays/animations/{x}" for x in rel]
    r.stem_stage("powerplay model names from timelines, packfiles and moving_assets", "powerplays", stems)

    r.stem_stage("powerplay model parts <name><k>, k = 0..9", "powerplays", [x + str(k) for x in stems for k in range(10)])

    rigs = sorted({p["path"].split("/")[1] for p in csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t") if p["path"].startswith("lightrigs/")})
    lights = [f"lightrigs/{g}/{g}.lights" for g in rigs]
    r.stage("light rig .lights files", "auto", lights, len(lights), len(r.u))

    inst = physics_instance_names()
    r.stem_stage("PhysicsInstances/<n>/<n>", "resident", [f"environments/objects/physicsinstances/{n}/{n}" for n in inst])
    return r


if __name__ == "__main__":
    r = main()
    known = r.known
    typ = {"params": "txt", "fxc": "cxf", "shaders": "rdhs", "xml": "txt", "txt": "txt", "model": "r0108", "stream": "bin", "shaderinst": "irds", "textures": "sxet", "hk": "w57", "lights": "bin", "mcl": "irds", "crcs": "bin"}
    rows = []
    for x, (p, m, g) in sorted(r.found.items()):
        if x in known:
            continue
        arks = sorted(r.u[x])
        rows.append((f"{x:08x}", p, "+".join(sorted({lib.group(a) for a in arks})), typ.get(p.rsplit(".", 1)[-1], "?"), m, g, ",".join(arks)))
    with open(ROOT + "/analysis/ark-names-r1.tsv", "w") as f:
        f.write("hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives\n")
        f.writelines("\t".join(t) + "\n" for t in rows)
    with open(ROOT + "/analysis/ark-names-r1-stages.tsv", "w") as f:
        f.write("stage\tgrade\tnew\tcandidates\tchance_hits_bound\n")
        for s in r.stats:
            f.write(f"{s[0]}\t{s[1]}\t{s[2]}\t{s[3]}\t{s[4]:.4f}\n")
    print(len(rows), "new rows")
