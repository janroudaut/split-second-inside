"""SPEC ark-3: the path hash is h = h*31 + c (u32, seed 0) and the frontend archive carries its own path list.

  The entry stored right after the table holds the path list; every listed path must hash to an entry of the table.
"""
from common import GAME, check, done, hash_path, lzss, u32s

path = GAME + "/data/frontendpowerplays.ark"
d = open(path, "rb").read()
n = u32s(d, 8, 1)[0]
ents = [u32s(d, 0x18 + 20 * i, 5) for i in range(n)]
hashes = {e[4] for e in ents}
first = min((e for e in ents if e[2] > 0), key=lambda e: e[1])
names = lzss(d[first[1] + 4 : first[1] + first[2]], u32s(d, first[1], 1)[0]).decode().split("\n")
names = [x for x in names if x]
check("the path-list entry decodes to text paths", len(names) > 0 and all("/" in x for x in names), f"paths={len(names)}")
hit = sum(hash_path(x) in hashes for x in names)
check("every listed path hashes to an entry hash", hit == len(names), f"{hit}/{len(names)}")
check("the table has exactly 2 more entries than paths (the list itself and one other)", n == len(names) + 2, f"entries={n}, paths={len(names)}")
done()
