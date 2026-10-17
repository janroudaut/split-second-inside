"""Archive path recovery: runs every stage, writes analysis/ark-names.tsv and ssark/names.tsv.

A candidate path is accepted only if (1) its hash is an entry hash, (2) its extension agrees with the sniffed type
of that entry, (3) the level it names agrees with the archives holding the entry. Each stage reports how many
candidates it tried: with N target hashes the expected number of chance hits is candidates x N / 2^32, so wide
stages are confined to a small vocabulary and grade B; targeted stages (one file, one hash) are grade A.

usage: python3 tools/names/resolve.py [--no-write]
"""
import collections
import csv
import glob
import os
import re
import sys

import lib
import numpy as np

ROOT = lib.ROOT
LEVELS = ["airport_test_03", "docks", "downtown", "end_sequence", "graveyard", "nem_downtown", "nem_graveyard",
          "nem_storm", "nem_training", "nem_warehouse", "powerplant"]
TYPED = {".model.stream": {"bin"}, ".model": {"r0108"}, ".shaderinst": {"irds"}, ".shaders": {"rdhs"},
         ".fxc": {"cxf"}, ".textures": {"sxet"}}
TEXT_EXT = [".params", ".xml", ".txt", ".gfx", ".powerplays", ".triggers", ".entities", ".data", ".crcs", ".gbx",
            ".fev", ".fsb", ".rdata", ".maincoll", ".hkcoll", ".highlighttags", ".ark", ".bik", ".csv", ".tex.crcs",
            ".texture.crcs", ".streamtex", ".hk", ".stream"]
CLEAN = re.compile(r"^[a-z0-9_][a-z0-9_.\-]*(/[a-z0-9_.\-]+)*$")
PREFIX = re.compile(r"^[^|]*\|")
FMT = re.compile(r"%[0-9.]*[sd]")


SNIFF = {".params": b"!directory", ".xml": b"<", ".fsb": b"FSB4", ".fev": b"FEV1", ".gfx": b"GFX",
         ".triggers": None, ".entities": None}


def heads():
    """{hash: first bytes of the extracted payload}."""
    out = {}
    for p in glob.glob(ROOT + "/out/**/_unnamed/*", recursive=True):
        out.setdefault(int(os.path.basename(p)[:8], 16), open(p, "rb").read(16))
    return out


class R:
    def __init__(self):
        self.u = lib.universe()
        self.t = lib.exts()
        self.head = heads()
        self._n = {}
        self.F = lib.Finder(self.u)
        self.found = {}
        self.stats = []
        self.rejected = collections.Counter()

    def ok(self, path, x):
        if not CLEAN.match(path) or not re.search(r"[a-z]", path.rsplit("/", 1)[-1]):
            return False
        types = self.t.get(x, set())
        for ext, ts in TYPED.items():
            if path.endswith(ext):
                if not types & ts:
                    self.rejected["type"] += 1
                    return False
                break
        else:
            if types and types <= {t for ts in TYPED.values() for t in ts}:
                self.rejected["type"] += 1
                return False
        m = SNIFF.get(os.path.splitext(path)[1])
        if m and x in self.head and not self.head[x].startswith(m):
            self.rejected["content"] += 1
            return False
        lv = set(path.split("/")) & set(LEVELS)
        if lv:
            for a in self.u[x]:
                if a != "resident.ark" and not any(l in a for l in lv):
                    self.rejected["archive"] += 1
                    return False
        return True

    def add(self, path, method, grade):
        path = lib.norm(path)
        x = lib.h(path)
        if x in self.u and x not in self.found and self.ok(path, x):
            self.found[x] = (path, method, grade)
            return True
        return False

    def targets_for(self, ext):
        """Unresolved entries that a path with this extension could name (type and content sniff)."""
        if ext not in self._n:
            n = 0
            for x in self.u:
                if x in self.found:
                    continue
                types = self.t.get(x, set())
                ts = TYPED.get(ext)
                if ts is not None and not types & ts:
                    continue
                if ts is None and types and types <= {t for v in TYPED.values() for t in v}:
                    continue
                m = SNIFF.get(ext)
                if m and x in self.head and not self.head[x].startswith(m):
                    continue
                n += 1
            self._n[ext] = n
        return self._n[ext]

    def stage(self, name, grade, paths, candidates, targets):
        """Feed already-built path strings; records the stage statistics."""
        e = candidates * targets / 2**32
        if grade == "auto":
            grade = "A" if e < 0.05 else "B" if e < 1 else "C"
        n = sum(self.add(p, name, grade) for p in paths)
        self.stats.append((name, grade, n, candidates, e))
        print(f"{name:34s} {grade} +{n:5d}  candidates {candidates:>13,}  chance hits <= {e:.2f}", flush=True)

    def cross(self, name, grade, *parts, targets=None):
        """Cross product of part lists; every concatenation is a candidate."""
        targets = targets if targets is not None else len(self.u)
        c = 1
        for p in parts:
            c *= len(p)
        hits = []
        for tup in self.F.cross(*parts):
            hits.append("".join(p[i] for p, i in zip(parts, tup)))
        self.stage(name, grade, hits, c, targets)

    def left(self):
        return {x for x in self.u if x not in self.found}


def strings():
    rows = list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]
    return [r[1] for r in rows]


def clean_variants(s):
    s = PREFIX.sub("", s) if "|" in s else s
    out = {s}
    for k in (1, 2):  # glued length-prefix byte in front
        out.add(s[k:])
    return {lib.norm(v.strip()) for v in out if v}


def scan_paths():
    """Path-like strings of the extracted data (text-ish files only)."""
    pat = re.compile(rb"[A-Za-z0-9_.\-/\\ ]{5,200}")
    paths = set()
    for p in glob.glob(ROOT + "/out/**/*", recursive=True):
        if not os.path.isfile(p) or os.path.getsize(p) > 30_000_000 or p.rsplit(".", 1)[-1] in ("r0108", "bin", "sxet"):
            continue
        for m in pat.findall(open(p, "rb").read()):
            if b"/" in m or b"\\" in m:
                s = lib.norm(m.decode("latin1").strip())
                if CLEAN.match(s):
                    paths.add(s)
    return paths


def path_lists():
    """Files that are NUL- or newline-separated lists of paths (frontend-style name tables)."""
    out = set()
    for p in glob.glob(ROOT + "/out/**/_unnamed/*.txt", recursive=True):
        b = open(p, "rb").read()
        if b[:1] in b"<!{[" or b"\n" not in b[:5000]:
            continue
        ls = [l.strip() for l in b.decode("latin1").replace("\r", "").split("\n") if l.strip()]
        if len(ls) >= 3 and sum("/" in l for l in ls) >= 0.8 * len(ls):
            out |= {lib.norm(l) for l in ls}
    return out


def dirlists():
    """NUL-separated name lists (files called dirlist in the game): returns {basename}."""
    names = set()
    for p in glob.glob(ROOT + "/out/**/e48e91f7.txt", recursive=True):
        names |= {lib.norm(x) for x in open(p, "rb").read().decode("latin1").split("\0") if x}
    return names


def directory_txt():
    sec, cur = {}, None
    for l in open(ROOT + "/out/resident/directory.txt").read().split("\n"):
        l = l.rstrip("\r")
        if l.startswith("-"):
            cur = l[1:]
            sec[cur] = []
        elif l.startswith("\t") and not l.strip().startswith(":"):
            sec[cur].append(l.strip())
    return sec


def dirs_of(paths):
    d = {""}
    for p in paths:
        parts = p.split("/")[:-1]
        for i in range(1, len(parts) + 1):
            d.add("/".join(parts[:i]) + "/")
    return d


def write(r):
    rows = []
    for x, (path, method, grade) in sorted(r.found.items()):
        arks = sorted(r.u[x])
        grp = sorted({lib.group(a) for a in arks})
        rows.append((f"{x:08x}", path, "+".join(grp), "+".join(sorted(r.t.get(x, {"?"}))), method, grade, ",".join(arks)))
    with open(ROOT + "/analysis/ark-names.tsv", "w") as f:
        f.write("hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives\n")
        f.writelines("\t".join(r_) + "\n" for r_ in rows)
    with open(ROOT + "/analysis/ark-names-stages.tsv", "w") as f:
        f.write("stage\tgrade\tnew\tcandidates\tchance_hits_bound\n")
        for st in r.stats:
            f.write(f"{st[0]}\t{st[1]}\t{st[2]}\t{st[3]}\t{st[4]:.4f}\n")
    with open(ROOT + "/ssark/names.tsv", "w") as f:
        f.writelines(f"{r_[0]}\t{r_[1]}\n" for r_ in rows if r_[5] != "C")


def main():
    r = R()
    N = len(r.u)
    print("entries (distinct non-empty hashes):", N)

    # 1. legacy table, kept only when it looks like a path
    leg = [l.rstrip("\n").split("\t")[1] for l in open(ROOT + "/analysis/ark-names-legacy.tsv")]
    r.stage("legacy table (shape-filtered)", "L", [p for p in leg if "/" in p or re.search(r"\.[a-z]{2,6}$", p)], len(leg), 0)

    # 2. literals of the executable
    lits = set()
    for s in strings():
        lits |= clean_variants(s)
    r.stage("exe string literals", "auto", lits, len(lits), N)

    # 3. path lists shipped in the archives
    pl = path_lists()
    r.stage("path-list files", "A", pl, len(pl), N)

    # 4. paths found in the data x resource extensions
    dp = sorted(scan_paths() | pl | lits)
    exts = [""] + list(TYPED) + TEXT_EXT
    dpc = [p for p in dp if CLEAN.match(p)]
    for ext in exts:
        r.cross("data paths x " + (ext or "(none)"), "auto", dpc, [ext], targets=r.targets_for(ext))

    # 5. format strings with role vocabularies
    sec = directory_txt()
    lev = LEVELS
    sub = sorted({y.lower() for k, v in sec.items() if "Subtracks" in k for y in v})
    veh = [x.lower() for x in sec["Vehicles/Bodies/*"]]
    gm = [x[:-7].lower() for k in ("GameLogic/GameModes/*.params", "GameLogic/DifficultyModifiers/*.params",
                                  "GameLogic/Nemesis/*.params") for x in sec[k]]
    rb = [x[:-7].lower() for x in sec["Generic/Params/RigidBodies/*.params"]]
    from templates import expand
    expand(r, dict(lev=lev, sub=sub, veh=veh, gm=gm, rb=rb), strings())

    # 6. level dirlist x directories x extensions
    from closure import run as closure
    closure(r, dirlists(), sec)

    print("rejected by the type/archive checks:", dict(r.rejected))
    if "--no-write" not in sys.argv:
        write(r)
    return r


if __name__ == "__main__":
    main()
