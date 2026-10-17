#!/usr/bin/env python3
"""Frame cadence from a `ref.sh cadence` TSV (index, time_us, hash of a screen region).

Usage: cadence.py file.tsv   ->  grabs, mean grab ms, distinct-frame changes per second, median/p90 gap between changes (ms).
Limit: the grab itself takes ~9 ms, so gaps below ~10 ms are not resolvable and a static region under-counts."""
import statistics
import sys

rows = [l.split("\t") for l in open(sys.argv[1]).read().splitlines()[1:]]
t = [int(r[1]) for r in rows]
h = [r[2] for r in rows]
ch = [i for i in range(1, len(h)) if h[i] != h[i - 1]]
gaps = sorted((t[b] - t[a]) / 1000 for a, b in zip(ch, ch[1:]))
span = (t[-1] - t[0]) / 1e6
print(f"grabs={len(rows)} grab_ms={span * 1000 / len(rows):.2f} changes_per_s={len(ch) / span:.2f} "
      f"gap_median_ms={statistics.median(gaps):.1f} gap_p90_ms={gaps[int(len(gaps) * .9)]:.1f}")
