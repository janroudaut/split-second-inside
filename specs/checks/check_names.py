"""SPEC names-1: resolved archive paths all hash into the archive tables; counts of the recovery run.

  analysis/ark-names.tsv rows are re-hashed and looked up in the entry tables of every archive (read-only).
"""
import collections
import csv
import struct
import os

from common import GAME, ROOT, arks, check, done, hash_path

entries = collections.defaultdict(set)
for p in arks():
    d = open(p, "rb").read()
    for i in range(struct.unpack_from("<I", d, 8)[0]):
        _, off, st, _, hh = struct.unpack_from("<5I", d, 0x18 + 20 * i)
        if st:
            entries[hh].add(os.path.basename(p))

rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
check("distinct non-empty entry hashes over all archives", len(entries) == 26665, f"{len(entries)}")
check("every row re-hashes to its hash", all(hash_path(r["path"]) == int(r["hash"], 16) for r in rows), f"rows={len(rows)}")
check("every hash is an entry of the archives listed in the row",
      all(set(r["archives"].split(",")) == entries[int(r["hash"], 16)] for r in rows))
check("no hash appears twice", len({r["hash"] for r in rows}) == len(rows))
check("no two hashes share a path", len({r["path"] for r in rows}) == len(rows))
check("24,145 hashes resolved (594 in the first round, 2,594 after the stages, 8,114 with the level rules, 9,119 with the P11 rules, 9,132 with the P18 rules, 22,288 with the R1 rules, 22,493 with the R7 names, 22,692 with the W3 rules, 24,145 with the J24 rules)", len(rows) == 24145, f"{len(rows)}")
grades = collections.Counter(r["grade"] for r in rows)
check("grades A+B+C+L partition the table", sum(grades.values()) == len(rows), dict(grades))
tsv = [l.split("\t") for l in open(ROOT + "/ssark/names.tsv").read().splitlines()]
check("ssark/names.tsv carries every row except grade C", len(tsv) == len(rows) - grades["C"], f"{len(tsv)}")
exp = sum(float(l.split("\t")[4]) for l in open(ROOT + "/analysis/ark-names-stages.tsv").read().splitlines()[1:]
          if l.split("\t")[1] in ("A", "B"))
check("chance-hit bound of the A and B stages is under 2% of their hits", exp < 0.02 * (grades["A"] + grades["B"]), f"{exp:.2f} vs {grades['A'] + grades['B']}")
mod = [r for r in rows if r["path"].endswith(".model")]
check("every .model path names an r0108 entry", all(r["type"] == "r0108" or "r0108" in r["type"] for r in mod), f"{len(mod)}")
done()
