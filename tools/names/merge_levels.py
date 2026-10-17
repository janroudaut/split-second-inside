"""Merges analysis/ark-names-levels.tsv into analysis/ark-names.tsv and ssark/names.tsv (idempotent, hash order kept).

Dry run by default: prints what would change. `--apply` writes. The 8 hash-validated names that contradict grade C rows
of ark-names.tsv are not in the levels table (see tools/names/levels.py stderr); removing those chance hits is a separate
decision. A row in the levels table that meets a non-C row with another path is never written. After `--apply` rerun
`python3 specs/checks/check_names.py` and `check_doc_figures.py`: the counts of docs/03 move (stream group 8 -> 5,413 resolved).
"""
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def main():
    apply = "--apply" in sys.argv
    main_p, lev_p, ss_p = ROOT + "/analysis/ark-names.tsv", ROOT + "/analysis/ark-names-levels.tsv", ROOT + "/ssark/names.tsv"
    head, *old = open(main_p).read().splitlines()
    rows = {r.split("\t")[0]: r for r in old}
    new = open(lev_p).read().splitlines()[1:]
    added = replaced = 0
    for r in new:
        h = r.split("\t")[0]
        if h in rows:
            if rows[h].split("\t")[1] == r.split("\t")[1]:
                continue
            if rows[h].split("\t")[5] != "C":
                print("KEEP (existing row is not grade C):", rows[h].split("\t")[:2], "vs", r.split("\t")[1])
                continue
            print("REPLACE grade C", rows[h].split("\t")[:2], "->", r.split("\t")[1])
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
