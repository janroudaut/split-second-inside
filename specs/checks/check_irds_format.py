"""SPEC irds-1: IRDS files are material-instance records parsed byte for byte by tools/formats/irds.py.

  Layout: "IRDS" 8 "SSNI" nrec, records (key, str, str, 2 param groups (n, nvec, params), (0, nsamp), samplers), "ESNI",
  optional "PAMS" map. Strings are u32 length (NUL included) + bytes + length%4 zero bytes.
  Claims: every file parses with no trailing bytes; nvec = sum of param counts; the second pair of the last group is
  always 0 before the sampler count; samplers always carry 8 states; class string is always "unnamed"; the header
  constant is always 8; SMAP keys are record keys of the same file.
  History: first read the group pairs as (n, n): 500 files failed (second word is the vec4 total); first read string
  padding as 11 zero bytes: wrong, it is length%4. 2 refinements.
"""
import os
import sys
from common import ROOT, check, done
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import irds

fl = sorted(__import__("glob").glob(os.path.join(ROOT, "out/**/*.irds"), recursive=True))
parsed, fail, tails, hdr8, ns, bad_inv, cls, smap, smap_ok = 0, 0, 0, 0, 0, 0, 0, 0, 0
recs = 0
for f in fl:
    d = open(f, "rb").read()
    try:
        p = irds.parse(d)
    except Exception:
        fail += 1
        continue
    parsed += 1
    tails += p["tail"] != b""
    hdr8 += p["hdr"] == 8
    bad_inv += irds.invariants(p) != 0
    cls += all(r["cls"] == "unnamed" for r in p["records"])
    recs += len(p["records"])
    if p["smap"]:
        smap += 1
        keys = {r["key"] for r in p["records"]}
        smap_ok += p["smap"]["version"] == 1 and all(k in keys for k, _ in p["smap"]["entries"])
check("irds files found", len(fl) == 3899, f"files={len(fl)}")
check("every file parses", fail == 0, f"parsed={parsed}/{len(fl)}")
check("every byte is consumed", tails == 0, f"files with trailing bytes={tails}")
check("header constant is 8", hdr8 == parsed, f"{hdr8}/{parsed}")
check("nvec = sum(count), pad word 0, 8 sampler states", bad_inv == 0, f"files with a deviation={bad_inv}, records={recs}")
check("class string is always 'unnamed'", cls == parsed, f"{cls}/{parsed}")
check("SMAP version 1 and entry keys are record keys of the file", smap_ok == smap and smap > 0, f"{smap_ok}/{smap}")
done()
