#!/usr/bin/env python3
"""A3 (docs/46 section 5.5): the target estimator 0x448fe0 of the powerplay decision, read in the executable and transcribed in `ss-powerplay::estimate`.

  - 0x448fe0 walks the zones of a candidate (stride 0x60 from +0x74, count word +0xc74), calls the lateral coordinate 0xa1bd40 once, the route advance
    0x49be40 twice per zone, builds a box with 0x432920 (extents normalised by 0x430d70 when the margin is not 0) and tests it with 0x448a10, or tests a
    sphere with 0x4485f0 (which calls 0x577440); its callers are 0x435280 (the human player's victims) and 0x4360f0 (the AI driver)
  - the four tweaks of docs/46: 0.3 and 0.1 are registered at 0xd0dd3c / 0xd0dd44 and no code reads them, 70 and 120 are read (0xd0dd4c, 0xd0dd54) and
    passed twice as the four limits of the curve speed cap of 0x49be40, whose angle test therefore never holds for an angle in radians
  - the constants (acceleration 10 at 0xd10c3c, 1e6 m^2 zone distance, 0.5 s start margin, 0.5 m raise, 1e-6, 9e30)
  - the Rust port equals the interpreter bit for bit on the AI tracks of five levels (specs/data/powerplay-golden-estimate.tsv, tools/ai/golden_estimate.py)
  - the decision uses it for the victims once it holds the AI track (downtown A: a car on the route in the path of a zone makes the trigger offered)
  - the starters read in section 5.11 (not transcribed): the self-firing registrar and its tweaks, the setup, the frame, the check 0x432a40 and its call set,
    the AI driver's candidate evaluation 0x4360f0 and the AI action vtable
"""
import os
import re
import sqlite3
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402
import levelark as la  # noqa: E402

if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not la.present():
    print("SKIP game folder absent")
    sys.exit(0)
if not os.path.exists(os.path.join(ROOT, "analysis/analysis.sqlite")):
    print("SKIP analysis/analysis.sqlite absent")
    sys.exit(0)

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
import exe_read as X  # noqa: E402

db = sqlite3.connect(os.path.join(ROOT, "analysis/analysis.sqlite"))


def body(va):
    size = db.execute("select size from functions where addr=?", (va,)).fetchone()[0]
    return [(a, f"{m} {o}".strip()) for a, m, o in db.execute("select addr,mnem,ops from insns where addr>=? and addr<? order by addr", (va, va + size))]


def calls(va):
    return [int(t.split()[1], 16) for _, t in body(va) if t.startswith("call 0x")]


c = calls(0x448FE0)
check("0x448fe0 calls 0xa1bd40 once, 0x49be40 twice, 0x430d70, 0x432920, 0x448a10 and 0x4485f0 once each (nothing else)",
      sorted(c) == sorted([0xA1BD40, 0x49BE40, 0x49BE40, 0x430D70, 0x432920, 0x448A10, 0x4485F0]), [hex(x) for x in c])
ops = [t for _, t in body(0x448FE0)]
check("0x448fe0 reads the zone count word at +0xc74 (u16) and strides 0x60 (ebp*3 << 5) from +0x74",
      any("movzx eax, word ptr [edx + 0xc74]" in t for t in ops) and any("shl ecx, 5" in t for t in ops) and any("[ecx + edx + 0x74]" in t for t in ops))
check("the zone distance test is 1e6 m^2 (0xba9bc4), the start margin 0.5 (0xba0ec4, taken when the count is above 1) and the best weight starts at -1 (0xba0d54)",
      X.f32(0xBA9BC4) == 1000000.0 and X.f32(0xBA0EC4) == 0.5 and X.f32(0xBA0D54) == -1.0 and "movss xmm0, dword ptr [0xba0d54]" in ops and "cmp ax, 1" in ops)
check("0x4485f0 calls 0x577440 and 0x448a10 calls nothing", calls(0x4485F0) == [0x577440] and calls(0x448A10) == [])
cs = db.execute("select addr from insns where mnem='call' and ops='0x448fe0' order by addr").fetchall()
fns = sorted(set(db.execute("select max(addr) from functions where addr<=?", (a,)).fetchone()[0] for (a,) in cs))
check("the call sites of 0x448fe0 are in 0x435280 (3) and 0x4360f0 (1)",
      fns == [0x435280, 0x4360F0] and sum(1 for (a,) in cs if 0x435280 <= a < 0x435280 + 3700) == 3 and len(cs) == 4, [hex(f) for f in fns])

check("0x49be40 is called from 0x448fe0, 0x432a40, 0x4fc140 and 0xab9240", sorted(set(db.execute("select max(addr) from functions where addr<=?", (a,)).fetchone()[0] for (a,) in db.execute("select addr from insns where mnem='call' and ops='0x49be40'").fetchall())) == [0x432A40, 0x448FE0, 0x4FC140, 0xAB9240])
check("the acceleration of the route advance is the variable 0xd10c3c, 10.0 in the image", X.f32(0xD10C3C) == 10.0)

x = lambda a: sorted(int(s) for (s,) in db.execute("select src from xrefs where dst=?", (a,)).fetchall())
check("the tweaks 0.3 and 0.1 are registered at 0xd0dd3c and 0xd0dd44 (one immediate push each, in the registrar) and read by no instruction; 70 and 120 are read at 0xd0dd4c and 0xd0dd54",
      x(0xD0DD3C) == [0xB69B72] and x(0xD0DD44) == [0xB69BA2] and X.f32(0xD0DD3C) == 0.30000001192092896 and X.f32(0xD0DD44) == 0.10000000149011612
      and X.f32(0xD0DD4C) == 70.0 and X.f32(0xD0DD54) == 120.0
      and [a for a in x(0xD0DD4C) if 0x448FE0 <= a < 0x449500] == [0x44912D, 0x4491A3] and [a for a in x(0xD0DD54) if 0x448FE0 <= a < 0x449500] == [0x449105, 0x449195], (x(0xD0DD3C), x(0xD0DD44)))
adv = [t for _, t in body(0x49BE40)]
check("0x49be40 compares the curve angle (0x757e40 on a clamped dot product of the two link directions) with its 7th argument, the first of the pair 0x448fe0 passes (70)",
      any("call 0x757e40" == t for t in adv) and any("fld dword ptr [esp + 0xc8]" in t for t in adv) and any("movss xmm6, dword ptr [0xd10c3c]" in t for t in adv))
check("0x49be40 picks the first next link whose section weight (extra word 0, virtual slot 1) is above 0.001 (0xba1648), the last one otherwise",
      X.f32(0xBA1648) == 0.0010000000474974513 and any("movss xmm0, dword ptr [0xba1648]" in t for t in adv))

# the starters read in section 5.11
names = ("Enabled", "Min % Of Power To Self Trigger", "Max % Of Power To Self Trigger", "Always Self Trigger Routechangers", "Use Hardcore Powerplays", "Countdown Mechanic", "Enable when no time left", "Target Danger Zone Time", "Render debug boxes")
pushed = [X.cstr(int(t.split()[1], 16), 60) for _, t in body(0x432CD0) if t.startswith("push 0x") and 0xB9B000 <= int(t.split()[1], 16) < 0xCF5000]
check("the self-firing registrar 0x432cd0 makes the nine tweaks of section 5.11; defaults after it: Enabled 0, Min 0, Max 100 (0xbc3c84), Target Danger Zone Time 0.35",
      [n for n in pushed if n in names] == list(names) and X.f32(0xBC3C84) == 100.0 and X.f32(0xD04030) == 0.3499999940395355
      and ("mov byte ptr [0xd6ab34], 0" in [t for _, t in body(0x432CD0)]) and ("movss dword ptr [0xd0402c], xmm0" in [t for _, t in body(0x432CD0)]), pushed)
check("0x433910 calls 0x432fa0 per flagged record of the table 0xd6ab70 / 0xd6ab74; slot 4 of the starter (vtable 0xba77cc) is 0x433ea0 and calls 0x433950",
      calls(0x433910) == [0x432FA0] and X.u32(0xBA77CC + 16) == 0x433EA0 and calls(0x433EA0) == [0x433950]
      and any("[0xd6ab70]" in t for _, t in body(0x433910)) and any("[0xd6ab74]" in t for _, t in body(0x433910)))
check("0x433950 calls the check 0x432a40, the victims list 0x4329c0, the table search 0x53c5e0 and the request 0x79c290; 0x432a40 calls 0xa1be20, 0xa1d2d0, 0xa1bd40, 0x49be40 twice, 0x447a10 and 0x578450",
      {0x432A40, 0x4329C0, 0x53C5E0, 0x79C290} <= set(calls(0x433950)) and sorted(calls(0x432A40)) == sorted([0xA1BE20, 0xA1D2D0, 0xA1BD40, 0x49BE40, 0x49BE40, 0x447A10, 0x578450]))
check("0x432a40 reads the blend 0xd04030 (0.35), returns 2 for a hit of 0x578450 below 9e30 (0xba762c) and 1 otherwise, and takes -FLT_MAX (0xba3a90) for a lost route",
      any("[0xd04030]" in t for _, t in body(0x432A40)) and X.f32(0xBA762C) == 8.999999984311469e+30 and X.f32(0xBA3A90) == -3.4028234663852886e+38
      and [t for _, t in body(0x432A40)][-12:].count("mov eax, 2") == 1 and [t for _, t in body(0x432A40)][-12:].count("mov eax, 1") == 1)
check("0x4360f0 (called when the driver is not human) calls the estimator 0x448fe0, the request 0x435060 and the acceptance test 0x434f10; the AI action (vtable 0xbc48c4) updates with 0x52cc10",
      {0x448FE0, 0x435060, 0x434F10} <= set(calls(0x4360F0)) and X.u32(0xBC48C4 + 24) == 0x52CC10)

# the interpreter reproduces the golden file; the Rust port equals it
g = subprocess.run([sys.executable, os.path.join(ROOT, "tools/ai/golden_estimate.py"), "check"], capture_output=True, text=True)
check("tools/ai/golden_estimate.py check: the interpreter run on the executable bytes reproduces specs/data/powerplay-golden-estimate.tsv", g.returncode == 0, (g.stdout + g.stderr)[-200:])
env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", ROOT + "/ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "-j", "3", "-p", "ss-sandbox", "--test", "estimate", "--test", "powerplay_victims", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-sandbox --test estimate --test powerplay_victims passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
gold = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            gold[k] = int(v)
check("golden rows, 0 mismatches: 60 normalisations, 120 closest points, 300 sphere sweeps (78 hits), 700 box sweeps (133 hits), 400 route advances (172 crossing a link), 450 estimates (108 with a victim)",
      [gold.get(k) for k in ("estimate.norm", "estimate.closest", "estimate.sphere", "estimate.sphere_hits", "estimate.box", "estimate.box_hits", "estimate.advance", "estimate.advance_links_crossed", "estimate.estimator", "estimate.estimator_hits")]
      == [60, 120, 300, 78, 700, 133, 400, 172, 450, 108], gold)
check("downtown A: a car on the route in the path of a danger zone makes the trigger offered, no car or a car off the track does not (3 triggers proven)", gold.get("powerplay_victims.proven") == 3, gold)

w = subprocess.run(["cargo", "check", "-j", "3", "--target", "wasm32-unknown-unknown", "-p", "ss-powerplay"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-powerplay (with the estimator and ss-ai) builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = open(ROOT + "/ss/ss-powerplay/src/estimate.rs").read()
check("estimate.rs has no I/O and the crate forbids unsafe", not re.search(r"std::(fs|net|io::)|\bFile::", src) and "#![forbid(unsafe_code)]" in open(ROOT + "/ss/ss-powerplay/src/lib.rs").read())
d46 = open(ROOT + "/docs/46-powerplays.md").read()
check("docs/46 describes the estimator and its wiring", "### 5.10" in d46 and "0x49be40" in d46 and "estimate.rs" in d46)
check("the annex of docs/review/17 lists this check", "check_powerplay_estimate.py" in open(ROOT + "/docs/review/17-annexes.md").read())
done()
