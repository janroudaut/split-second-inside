#!/usr/bin/env python3
"""First-open order of files by the busiest process in a Microsoft-Windows-Kernel-File CSV (event 12 = create).
usage: open_order.py kfile.csv out.tsv   (tracerpt CSV from trace_kernel_file.ps1)"""
import collections, csv, re, sys

rows = []
for line in open(sys.argv[1], encoding="latin1", errors="replace"):
    if not line.startswith("Microsoft-Windows-Kernel-File"):
        continue
    p = [x.strip() for x in next(csv.reader([line], skipinitialspace=True))]
    if p[2] != "12":
        continue
    path = [x for x in p if re.match(r"^\\Device\\|^[A-Za-z]:\\", x)]
    rows.append((int(p[16]), p[9], path[-1] if path else p[-1]))
game = [r for r in rows if "Split Second" in r[2]]
pid = collections.Counter(r[1] for r in game).most_common(1)[0][0]
seen, t0 = set(), None
with open(sys.argv[2], "w") as w:
    for t, p, f in sorted(rows):
        if p != pid:
            continue
        t0 = t0 or t
        if f not in seen:
            seen.add(f)
            w.write(f"{(t - t0) / 1e7:.3f}\t{f.split('Split Second')[-1]}\n")
