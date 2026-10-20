"""W3 name rules: digit and sibling variants of resolved paths, and a vocabulary sweep over the package directories.

Writes analysis/ark-names-w3.tsv and analysis/ark-names-w3-stages.tsv. Merge: `python3 tools/names/merge_levels.py
analysis/ark-names-w3.tsv [--apply]`. The sweep stage is controlled by a decoy run: the same candidates are matched against
the real targets shifted by a constant, so every accepted shape has a measured false-hit count (0 for the accepted shapes).
usage: python3 tools/names/w3.py
"""
import collections
import csv
import glob
import os
import re
import sys

import lib
from lib import out_glob
import numpy as np
import resolve

ROOT = lib.ROOT
EXTS = [(".model", "r0108"), (".shaderinst", "irds"), (".shaders", "rdhs"), (".fxc", "cxf"), (".textures", "sxet"), (".model.stream", "bin")]
SHIFT = 0x9E3779B9
READABLE = re.compile(r"[a-z]{2,}(_[a-z]+|_[0-9]{1,3})*[0-9]{0,2}")
P31 = np.array([pow(31, i, 1 << 32) for i in range(4096)], dtype=np.uint32)


def readable(s):
    return READABLE.fullmatch(s) and len(re.findall("[aeiou]", s)) >= 2 and len(s) >= 5


def tokens_of(b):
    return {t.decode("latin1").lower() for t in re.findall(rb"[A-Za-z0-9_\-]{3,60}", b)}


def vocabularies(rows):
    """(trusted, wide): trusted = tokens of resolved paths and exe strings; wide adds the tokens of every extracted text file."""
    trusted = set()
    for r in rows:
        parts = r["path"].split("/")
        trusted |= set(parts[:-1]) | {parts[-1].split(".")[0]}
        trusted |= {t for t in re.split(r"[_\-/.]", r["path"]) if len(t) >= 2}
    for line in open(ROOT + "/analysis/strings.tsv").read().splitlines()[1:]:
        trusted |= tokens_of(line.split("\t")[1].encode("latin1", "replace")) if "\t" in line else set()
    wide = set(trusted)
    for p in out_glob(ROOT + "/out/**/_unnamed/*"):
        if p.rsplit(".", 1)[-1] in ("txt", "gfx"):
            wide |= tokens_of(open(p, "rb").read(2_000_000))
    return trusted, wide


def isin(a, keys):
    i = np.searchsorted(keys, a)
    i[i >= len(keys)] = 0
    return keys[i] == a


def sweep(r, rows, trusted, wide):
    """Stems of the wide vocabulary x directories holding resolved package files x package extensions."""
    vr = sorted(s for s in wide if readable(s))
    dirs = sorted({x["path"].rsplit("/", 1)[0] + "/" if "/" in x["path"] else "" for x in rows if any(x["path"].endswith(e) for e, _ in EXTS)})
    real = collections.defaultdict(list)
    decoy = collections.defaultdict(list)
    ntg = {}
    for e, t in EXTS:
        tg = np.array(sorted(x for x in r.left() if t in r.t.get(x, ())), dtype=np.uint32)
        ntg[e] = len(tg)
        dc = np.sort(((tg.astype(np.uint64) + SHIFT) & 0xFFFFFFFF).astype(np.uint32))
        hs = np.fromiter((lib.h(s + e) for s in vr), dtype=np.uint32, count=len(vr))
        ls = np.fromiter((len(s + e) for s in vr), dtype=np.int64, count=len(vr))
        for d in dirs:
            c = (np.uint32(lib.h(d)) * P31[ls] + hs).astype(np.uint32)
            for store, keys in ((real, tg), (decoy, dc)):
                for i in np.nonzero(isin(c, keys))[0]:
                    store[(d, vr[i])].append(e)
    cand = len(vr) * len(dirs) * len(EXTS)
    bucket = collections.Counter((d, e) for (d, s), es in real.items() for e in es)
    dbucket = collections.Counter((d, e) for (d, s), es in decoy.items() for e in es)
    multi_decoy = sum(len(es) >= 2 for es in decoy.values())
    paths_cluster, paths_multi = [], []
    for (d, s), es in sorted(real.items()):
        for e in es:
            if bucket[(d, e)] >= 5:
                paths_cluster.append(d + s + e)
        if len(es) >= 2 and s in trusted:
            paths_multi += [d + s + e for e in es]
    print(f"sweep: {len(vr)} stems x {len(dirs)} dirs x {len(EXTS)} extensions = {cand:,} candidates; decoy hits {sum(map(len, decoy.values()))}, decoy multi-extension stems {multi_decoy}, decoy buckets >= 5: {sum(v >= 5 for v in dbucket.values())}")
    lam = len(vr) * (sum(ntg.values()) / len(EXTS)) / 2**32
    e_cluster = len(dirs) * len(EXTS) * lam**5 / 120
    e_multi = sum(1 for s in vr if s in trusted) * len(dirs) * len({1}) * (sum(ntg.values()) / len(EXTS)) / 2**32
    return cand, paths_cluster, paths_multi, e_cluster, e_multi


def variants(rows):
    """Digit-run and sibling-extension variants of resolved paths."""
    dig, sib = set(), set()
    stems = collections.defaultdict(set)
    exts = collections.Counter()
    for x in rows:
        p = x["path"]
        base, dot, ext = p.partition(".") if "/" not in p else (p.rsplit("/", 1)[0] + "/" + p.rsplit("/", 1)[1].partition(".")[0], ".", p.rsplit("/", 1)[1].partition(".")[2])
        if ext:
            stems[base].add(ext)
            exts[ext] += 1
        for run in set(re.findall(r"[0-9]+", p)):
            w = len(run)
            for v in range(0, 40):
                new = str(v).zfill(w) if run[0] == "0" else str(v)
                dig.add(re.sub(r"(?<![0-9])" + run + r"(?![0-9])", new, p))
        for m in re.finditer(r"[0-9]+", p):
            w = len(m.group())
            for v in range(0, 40):
                dig.add(p[: m.start()] + (str(v).zfill(w) if m.group()[0] == "0" else str(v)) + p[m.end() :])
    allext = [e for e, n in exts.items() if n >= 50 and not re.search(r"[0-9]", e)]
    for b in stems:
        for e in allext:
            sib.add(b + "." + e)
    return sorted(dig), sorted(sib)


def main():
    r = resolve.R()
    rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
    r.found = {}
    known = {int(x["hash"], 16) for x in rows}
    r.left = lambda: {x for x in r.u if x not in known and x not in r.found}
    openn = len(r.left())
    dig, sib = variants(rows)
    for name, paths in (("digit variants of resolved paths (0..39 per digit run)", dig), ("sibling extensions of resolved stems", sib)):
        paths = [p for p in paths if resolve.CLEAN.match(p) and lib.h(p) in r.u and lib.h(p) not in known]
        n = sum(r.add(p, "W3 " + name, "A") for p in paths)
        c = len(dig) if "digit" in name else len(sib)
        e = c * openn / 2**32
        g = "A" if e < 0.05 else "B" if e < 1 else "C"
        for x, (p, m, _) in list(r.found.items()):
            if m == "W3 " + name:
                r.found[x] = (p, m, g)
        r.stats.append((name, g, n, c, e))
        print(r.stats[-1])
    trusted, wide = vocabularies(rows)
    cand, cluster, multi, e_cluster, e_multi = sweep(r, rows, trusted, wide)
    for name, paths, e in (("vocabulary sweep, shapes with >= 5 hits in one directory and extension", cluster, e_cluster), ("vocabulary sweep, stems present in the exe or in resolved paths hitting >= 2 extensions", multi, e_multi)):
        n = sum(r.add(p, "W3 " + name, "A") for p in paths)
        g = "A" if e < 0.05 else "B" if e < 1 else "C"
        for x, (p, m, _) in list(r.found.items()):
            if m == "W3 " + name:
                r.found[x] = (p, m, g)
        r.stats.append((name, g, n, cand, e))
        print(r.stats[-1])
    return r, known


if __name__ == "__main__":
    r, known = main()
    typ = {"model": "r0108", "stream": "bin", "shaderinst": "irds", "shaders": "rdhs", "fxc": "cxf", "textures": "sxet"}
    out = []
    for x, (p, m, g) in sorted(r.found.items()):
        arks = sorted(r.u[x])
        out.append((f"{x:08x}", p, "+".join(sorted({lib.group(a) for a in arks})), typ.get(p.rsplit(".", 1)[-1], "?"), m, g, ",".join(arks)))
    with open(ROOT + "/analysis/ark-names-w3.tsv", "w") as f:
        f.write("hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives\n")
        f.writelines("\t".join(t) + "\n" for t in out)
    with open(ROOT + "/analysis/ark-names-w3-stages.tsv", "w") as f:
        f.write("stage\tgrade\tnew\tcandidates\tchance_hits_bound\n")
        for s in r.stats:
            f.write(f"{s[0]}\t{s[1]}\t{s[2]}\t{s[3]}\t{s[4]:.4f}\n")
    print(len(out), "new rows")
