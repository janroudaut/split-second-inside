"""SPEC ark-1: every .ark has the same header skeleton and a table that fits in the file.

  header words: [0x00010000, 0x10 + 20*count, count, 0x10, 0, 0x10 + 20*count], entries from 0x18.
  entry flags are 0 or 1; stored data lies inside the file; for flag 1 the 4-byte prefix equals the
  table size everywhere except in `.stream.ark`, where the table repeats the stored size.
"""
import mmap
import os
from common import arks, check, done, u32s

files = arks()
bad = {k: 0 for k in ("magic", "w1", "w3", "w4", "w5", "table_fits", "flags", "bounds", "prefix_eq_size_non_stream", "prefix_eq_stored_stream")}
entries = 0
for f in files:
    with open(f, "rb") as fh, mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as m:
        w = u32s(m, 0, 6)
        n = w[2]
        bad["magic"] += w[0] != 0x10000
        bad["w1"] += w[1] != 0x10 + 20 * n
        bad["w3"] += w[3] != 0x10
        bad["w4"] += w[4] != 0
        bad["w5"] += w[5] != w[1]
        bad["table_fits"] += 0x18 + 20 * n > len(m)
        stream = f.endswith(".stream.ark")
        for i in range(n):
            flag, off, stored, size, _h = u32s(m, 0x18 + 20 * i, 5)
            entries += 1
            bad["flags"] += flag not in (0, 1)
            bad["bounds"] += stored > 0 and off + stored > len(m)
            if flag == 1 and stored >= 4:
                prefix = u32s(m, off, 1)[0]
                if stream:
                    bad["prefix_eq_stored_stream"] += prefix == stored
                else:
                    bad["prefix_eq_size_non_stream"] += prefix != size
check(f"{len(files)} archives found (expected 42)", len(files) == 42)
for k in ("magic", "w1", "w3", "w4", "w5", "table_fits", "flags", "bounds"):
    check(f"header/table invariant '{k}' holds on all {entries} entries / {len(files)} archives", bad[k] == 0, f"violations={bad[k]}")
check("non-stream archives: prefix == table size", bad["prefix_eq_size_non_stream"] == 0, f"violations={bad['prefix_eq_size_non_stream']}")
check("stream archives: prefix == stored size never happens (the table repeats stored size, prefix is larger)", bad["prefix_eq_stored_stream"] == 0, f"cases={bad['prefix_eq_stored_stream']}")
done()
