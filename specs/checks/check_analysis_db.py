"""SPEC db-1: analysis/analysis.sqlite (derived by tools/db/build.py, git-ignored) agrees with the TSV sources. Skips when absent."""
import os
import sqlite3
from common import ROOT, check, done

path = ROOT + "/analysis/analysis.sqlite"
if not os.path.exists(path):
    print("SKIP analysis.sqlite absent (python3 tools/db/build.py)")
    done()
db = sqlite3.connect(path)
n = lambda q: db.execute(q).fetchone()[0]
tsv = lambda f: sum(1 for _ in open(ROOT + "/analysis/" + f)) - 1
check("functions rows match functions.tsv (unique addresses)", n("select count(*) from functions") <= tsv("functions.tsv") and n("select count(*) from functions") > 45000)
check("calls rows match calls.tsv", n("select count(*) from calls") == tsv("calls.tsv"))
check("the main-loop update 0x4b2670 has a direct call xref", n("select count(*) from xrefs where dst=0x4b2670 and kind='call'") >= 1)
check("every call edge of calls.tsv with a code target is a call or jmp xref in the disassembly (>= 95 %)",
      n("select count(*) from calls c where c.dst is not null and exists(select 1 from xrefs x where x.dst=c.dst and x.kind in ('call','jmp'))") >= 0.95 * n("select count(*) from calls where dst is not null"))
check("the disassembly covers most of .text (>= 1.5 million instructions)", n("select count(*) from insns") > 1_500_000)
done()
