"""SPEC phase2-P2: the ss-shader crate parses, translates and validates every SM3 bytecode of the data.

  - the corpus (all .cxf of out/ plus the two .fxc containers) is 75,262 bytecodes, 3,992 distinct, measured here in Python
  - the Rust opcode histogram of the parsed programs equals the Python one (independent walkers)
  - 75,262 / 75,262 parse, translate to WGSL and validate with naga; no unsupported construct remains
  - the Rust interpreter equals tools/shaders/sm3sim.py on random inputs (golden vectors made here)
  - the translated WGSL, run on a real adapter (compute pass), equals the interpreter on texture-free shaders
  - the figures quoted in docs/24-shader-pipeline.md are the measured ones
"""
import collections
import glob
import hashlib
import os
import re
import subprocess
import sys
from common import ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
sys.path.insert(0, os.path.dirname(__file__))
import d3d9dis as D  # noqa: E402
import shader_golden  # noqa: E402

SKIP = {31, 47, 48, 81, 82, 83, 0xFFFE}

files = glob.glob(f"{ROOT}/out/**/*.cxf", recursive=True) + glob.glob(f"{ROOT}/out/resident/global_shader_combos/*.fxc")
total, distinct, hist = 0, set(), collections.Counter()
for f in files:
    for _, b in D.scan(open(f, "rb").read()):
        total += 1
        distinct.add(hashlib.md5(b).digest())
        t = D.tokens(b)
        i = 1
        while i < len(t):
            op = t[i] & 0xFFFF
            if op == 0xFFFF:
                break
            if op == 0xFFFE:
                i += 1 + ((t[i] >> 16) & 0x7FFF)
                continue
            if op not in SKIP:
                hist[D.OPS[op]] += 1
            i += 1 + ((t[i] >> 24) & 15)
check("corpus: 75262 bytecodes, 3992 distinct", total == 75262 and len(distinct) == 3992, f"total={total}, distinct={len(distinct)}")

golden = os.path.join(ROOT, "ss/target/ss_shader_golden.txt")
n_sh, n_cases = shader_golden.generate(golden)
check("golden vectors made with sm3sim.py (245 shaders, 490 cases)", (n_sh, n_cases) == (245, 490), f"shaders={n_sh}, cases={n_cases}")

env = dict(os.environ, SS_SHADER_GOLDEN=golden, CARGO_BUILD_JOBS="3", CARGO_TARGET_DIR=f"{ROOT}/ss/target")
r = subprocess.run(["nice", "cargo", "test", "--offline", "-p", "ss-shader", "--", "--nocapture", "--test-threads=1"], cwd=f"{ROOT}/ss", env=env, capture_output=True, text=True)
out = r.stdout + r.stderr
check("cargo test -p ss-shader passes", r.returncode == 0, out[-400:] if r.returncode else "")

m = re.search(r"COVERAGE total=(\d+) distinct=(\d+) parsed=(\d+) translated=(\d+) validated=(\d+)", out)
cov = tuple(map(int, m.groups())) if m else None
check("Rust: 75262 parsed, 75262 translated, 75262 validated by naga", cov == (75262, 3992, 75262, 75262, 75262), str(cov))
check("no unsupported construct and no validation error", "UNSUPPORTED {}" in out and "INVALID {}" in out and "PARSE_ERRORS {}" in out, "")
m = re.search(r"OPS \[(.*)\]", out)
rust = {k: int(v) for k, v in re.findall(r'\("(\w+)", (\d+)\)', m.group(1))} if m else {}
check("Rust opcode histogram equals the Python walker's (34 opcodes)", rust == dict(hist) and len(rust) == 34, f"rust={len(rust)}, python={len(hist)}")
m = re.search(r"CTAB shaders=(\d+)", out)
ctab = int(m.group(1)) if m else 0
check("CTAB constant tables parsed in 63610 bytecodes", ctab == 63610, f"ctab={ctab}")
m = re.search(r"GOLDEN cases=(\d+) excluded_abs_domain=(\d+) mismatches=(\d+)", out)
check("interpreter equals sm3sim.py: 486 cases compared, 4 excluded (log/pow of a non-positive base), 0 mismatches", m and tuple(map(int, m.groups())) == (486, 4, 0), m.group(0) if m else "missing")
m = re.search(r"GPU shaders=(\d+) candidates=(\d+) components=(\d+) nonfinite_or_huge_skipped=(\d+) mismatches=(\d+)", out)
if m:
    g = tuple(map(int, m.groups()))
    check("translated WGSL on a real adapter equals the interpreter: all 1272 texture-free distinct shaders, 833732 components, 0 mismatches", g == (1272, 1272, 833732, 35452, 0), str(g))
else:
    print("SKIP GPU comparison: no adapter in this environment")

doc = open(f"{ROOT}/docs/24-shader-pipeline.md").read()
for fig in ("75,262", "3,992", "63,610", "1,272", "833,732", "486"):
    check(f"docs/24 quotes {fig}", fig in doc, "")
done()
