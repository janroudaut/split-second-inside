# 03 — Hashes and file names

## The name table
`frontendpowerplays.ark`: the entry placed right after the table is a list of paths (one per line); it
decompresses fine. All 19 names are readable (`ui/frontend/powerplays/timelines/fe_*_t.xml`…).

## The hash function
A battery of classic hashes (CRC32 and variants, FNV-1/1a, djb2, sdbm, one-at-a-time, murmur2, multiplicative
ones) was tested against the 20 known hashes, over several normalizations (case, `/` vs `\`, prefix).
- First round (CRC/FNV/djb2…): **no result**.
- Second round with `h*m + c` families and seeds: **`h = h*31 + c` (u32, seed 0)**, 19 names out of 19.
  That is Java's `String.hashCode()`, applied to the path as is.

## The other `.ark` files have no name table
An earlier reading assumed that "the entry at the minimum offset" was always the name list. On the 8 other
archives it is not: it is an arbitrary data file, and the empty entries have offset 0, so they must be excluded.
Result: 15,199 hashes without a name.

## Dictionary resolution (`tools/names.py`, `tools/names2.py`)
- ASCII strings extracted from all the decompressed files + the exe: 490 paths recovered.
- Combining "known folders x file names found": +104. **594 / 15,199 in total.**
- Why so few: texture/mesh names do not appear in clear text in the data, they are referenced by hash.
  Searching further by dictionary has a low yield; the real source is the exe's code (which hashes paths built at
  run time).

```mermaid
pie showData title Hashes resolved to names (15,199)
  "Name table + extracted strings" : 490
  "Known folders × names found" : 104
  "Still anonymous" : 14605
```

Resulting table: `ssark/names.tsv` (hash → path).
