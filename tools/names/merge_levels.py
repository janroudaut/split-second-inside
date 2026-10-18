"""Merges analysis/ark-names-levels.tsv (or the table given as first argument, e.g. ark-names-p11.tsv) into analysis/ark-names.tsv and ssark/names.tsv (idempotent, hash order kept).

Dry run by default: prints what would change. `--apply` writes. The 8 hash-validated names that contradict grade C rows
of ark-names.tsv are not in the levels table (see tools/names/levels.py stderr); removing those chance hits is a separate
decision. A row that meets an existing row of an equal or higher grade (L ranks above A) with another path is never written; a lower-grade row (C, or B against A) is replaced. After `--apply` rerun
`python3 specs/checks/check_names.py` and `check_doc_figures.py`: the counts of docs/03 move (stream group 8 -> 5,413 resolved).
"""
import collections
import glob
import os
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


RANK = {"C": 0, "B": 1, "A": 2}
GAME = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second"


def entry_archives():
    """hash -> sorted archives holding a non-empty entry with that hash (the levels table lists one archive per row)."""
    out = collections.defaultdict(set)
    for p in glob.glob(GAME + "/data/**/*.ark", recursive=True):
        d = open(p, "rb").read()
        for i in range(struct.unpack_from("<I", d, 8)[0]):
            _, _, st, _, hh = struct.unpack_from("<5I", d, 0x18 + 20 * i)
            if st:
                out[hh].add(os.path.basename(p))
    return out


def main():
    apply = "--apply" in sys.argv
    arch = entry_archives()
    src = [a for a in sys.argv[1:] if not a.startswith("--")]
    main_p, lev_p, ss_p = ROOT + "/analysis/ark-names.tsv", src[0] if src else ROOT + "/analysis/ark-names-levels.tsv", ROOT + "/ssark/names.tsv"
    head, *old = open(main_p).read().splitlines()
    rows = {r.split("\t")[0]: r for r in old}
    new = open(lev_p).read().splitlines()[1:]
    added = replaced = 0
    for r in new:
        h = r.split("\t")[0]
        f = r.split("\t")
        f[6] = ",".join(sorted(arch[int(h, 16)]))
        r = "\t".join(f)
        if h in rows:
            if rows[h].split("\t")[1] == r.split("\t")[1]:
                if RANK.get(rows[h].split("\t")[5], 9) <= RANK[f[5]]:
                    rows[h] = r
                continue
            if RANK.get(rows[h].split("\t")[5], 9) >= RANK[f[5]]:
                print("KEEP (existing row is not of a lower grade):", rows[h].split("\t")[:2], "vs", r.split("\t")[1])
                continue
            print(f"REPLACE grade {rows[h].split(chr(9))[5]}", rows[h].split("\t")[:2], "->", r.split("\t")[1])
            replaced += 1
        else:
            added += 1
        rows[h] = r
    print(f"{added} added, {replaced} replaced")
    if not apply:
        print("dry run; pass --apply to write")
        return
    out = [rows[h] for h in sorted(rows)]
    open(main_p, "w").write("\n".join([head] + out) + "\n")
    open(ss_p, "w").write("".join(f"{r.split(chr(9))[0]}\t{r.split(chr(9))[1]}\n" for r in out if r.split("\t")[5] != "C"))


if __name__ == "__main__":
    main()
