"""SPEC phys-1: replaying the table initialiser at 0x7d9b20 gives the collision type matrix we documented.

  The matrix is 32 x 32 `u32`, filled at run time (it is in the zero-initialised part after `.data`, so it cannot be
  read from the file). The initialiser clears it, writes 34 cells, then mirrors every non-zero cell onto its transpose.
"""
import os
from common import ROOT, check, done

BASE = 0xD830C0
CELLS = {
    0xD83264: 2, 0xD833E4: 2, 0xD83DE4: 2, 0xD832AC: 2, 0xD83E4C: 2, 0xD83E30: 2, 0xD838E4: 0x12, 0xD83580: 0x12,
    0xD833DC: 8, 0xD83454: 8, 0xD8328C: 5, 0xD832A0: 10, 0xD832BC: 9, 0xD832D0: 1, 0xD83348: 3, 0xD83380: 4,
    0xD83400: 4, 0xD838D8: 4, 0xD8335C: 4, 0xD83384: 6, 0xD8340C: 5, 0xD83420: 10, 0xD833D8: 1, 0xD833D0: 1,
    0xD83E0C: 5, 0xD83E20: 10, 0xD83E3C: 9, 0xD831E4: 0xB, 0xD8320C: 0xC, 0xD831C8: 0xD, 0xD83220: 0xE,
    0xD83CE4: 0xF, 0xD83D0C: 0x10, 0xD83D20: 0x11,
}
t = [0] * 1024
for a, v in CELLS.items():
    t[(a - BASE) // 4] = v
p5, p1 = 32, 1
while p1 < 1025:
    p3 = p5
    for _ in range(8):
        for off, dst in ((-1, -32), (0, 0), (1, 32), (2, 64)):
            if t[p1 + off]:
                t[p3 + dst] = t[p1 + off]
        p1 += 4
        p3 += 128
    p5 += 1
m = [t[r * 32:(r + 1) * 32] for r in range(32)]
check("34 cells are written by the initialiser", len(CELLS) == 34)
check("the replayed matrix is symmetric", all(m[r][c] == m[c][r] for r in range(32) for c in range(32)))
pairs = {(r, c): m[r][c] for r in range(32) for c in range(r, 32) if m[r][c]}
check("30 distinct layer pairs", len(pairs) == 30, f"pairs={len(pairs)}")
check("17 distinct non-zero types, none equal to 7", len({v for v in pairs.values()}) == 17 and 7 not in pairs.values(), f"types={sorted(set(pairs.values()))}")
check("only 15 layers are used", len({x for p in pairs for x in p}) == 15)
saved = [[int(x) for x in l.split("\t")] for l in open(os.path.join(ROOT, "analysis/collision-type-matrix.tsv"))]
check("the saved analysis/collision-type-matrix.tsv equals the replay", saved == m)
done()
