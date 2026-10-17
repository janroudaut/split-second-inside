"""SPEC mw-1: byte shares drawn in docs/22 (.text by origin; Havok referenced vs never referenced).

  Havok (1,355,901 B) and Quazal (855,740 B) come from check_havok_usage.py / check_network.py; the Scaleform zone
  (0x8e0000..0xa40000) is summed here from analysis/functions.tsv, whose sizes can be truncated: a lower bound.
"""
from common import ROOT, check, done

TEXT, HAVOK, QUAZAL = 7_970_705, 1_355_901, 855_740
HAVOK_C, HAVOK_UNREF = 763_408, 592_493

scaleform = 0
for line in open(ROOT + "/analysis/functions.tsv"):
    p = line.split("\t")
    try:
        a, size = int(p[0], 16), int(p[2])
    except ValueError:
        continue
    if 0x8E0000 <= a < 0xA40000:
        scaleform += size

check("Scaleform zone function bytes (lower bound)", scaleform == 1_374_146, f"{scaleform}")
check("Havok referenced + never referenced equals the Havok blocks", HAVOK_C + HAVOK_UNREF == HAVOK)
rest = TEXT - HAVOK - QUAZAL - scaleform
check("remainder of .text is positive and equals 4,384,918 B", rest == 4_384_918, f"{rest}")
check("shares: Havok 17.0 %, Quazal 10.7 %, Scaleform 17.2 %", [round(100 * x / TEXT, 1) for x in (HAVOK, QUAZAL, scaleform)] == [17.0, 10.7, 17.2])
done()
