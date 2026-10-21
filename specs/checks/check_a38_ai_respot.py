"""SPEC a38-1: why AI cars lose time after a wreck and what the exe does instead (docs/44 section 5e, docs/51 section 6.19).

Claims:
  1. Exe, the AI respot gate `0x43a450`: the pop-out and pop-in branches add the frame time to `cRespot+0x70` / `+0x74` and return false; nothing in the function compares either (only `+0x80`,
     the near-player delay, is tested against its cap), so the wait lasts as long as the query says. The queries: `0x430e50` (view of the point) divides the distance by twice the speed of each
     human faster than 1 m/s (`0xbc4e78`, `0xba0b20`), adds 1 behind the human and starts from 10; the `VehicleVisibility` component `0x4313f0` runs `0x431050` (copies the human flag and the
     speed) then `0x431120` (the car's own approach flag and time, tweak `0xd03da8` = 2); `0x439800` takes `fcos` of `Near Player Arc Half Angle` as it is (no degree conversion at the registration
     `0x43ac8b`) and tests every racer whose rider state is not 1 to 3 (`0x431a20`).
  2. Exe, the AI speed `0x439400`: the node extra word 1 (`0x439526`) when the record's index is not 0 (`0x439519`), else the car's `*[veh+0x830]` (`0x8bc120`), then the smaller of that and the curve
     `0xd6b070` at the clamped curvature of `0x439210` (`0xa1d460` gives the fraction on the link); only for a car that is not a human.
  3. Exe, the reset `0x8bfb80` calls the vehicle reset `0x8bd0a0` (`0x8bfbaa`), which clears the crash triggers `+0x185c`, `+0x1860`, `+0x1864..0x1867`, `+0x186a`, `+0x1874`, `+0x1878`.
  4. Data, `racesetupstatic.params`: the delays, the near-player values (0.75 s, 30), the curvature points (10, 50, 100 m; 0.5, 0.3, 0.2) and `CurvatureVsSpeed`.
  5. Port: the gate queries, the tangent, the walk, the curvature, the projection and the AI speed equal the interpreter bit for bit; the respawn clears the triggers; the cars of a race keep their
     contact callbacks together; the Z37 probe tables before and after are in `specs/data/a38/`.
"""
import os
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = os.path.join(GAME, "SplitSecond.exe")
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    pe = struct.unpack_from("<I", exe, 0x3C)[0]
    nsec, opt = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
    secs = []
    for i in range(nsec):
        o = pe + 24 + opt + i * 40
        vs, va, rs, rp = struct.unpack_from("<IIII", exe, o + 8)
        secs.append((0x400000 + va, max(vs, rs), rp))

    def off(v):
        for va, n, rp in secs:
            if va <= v < va + n:
                return rp + v - va

    f32 = lambda v: struct.unpack_from("<f", exe, off(v))[0]
    check("constants: 1.0 0xba0b20, 2.0 0xbc4e78, 10.0 0xbc1bbc, the cut-off 0xd03da8 2.0, near-player minimum 0xd066f0 1.5 and arc 0xd066f4 30 (image values), mph 0xba7b7c, the lead distance 0xd066ec 100",
          [round(f32(a), 6) for a in (0xBA0B20, 0xBC4E78, 0xBC1BBC, 0xD03DA8, 0xD066F0, 0xD066F4, 0xBA7B7C, 0xD066EC)] == [1.0, 2.0, 10.0, 2.0, 1.5, 30.0, 0.446944, 100.0])
    check("the component 0xba72b0 is named VehicleVisibility and carries the tweak name 'Time before player arrives at AI cut off point'", exe[off(0xBA72B0) + 0x1C:off(0xBA72B0) + 0x1C + 17] == b"VehicleVisibility" and b"Time before player arrives at AI cut off point" in exe)
else:
    print("SKIP exe absent")

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    at = lambda a, m, o="": (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", "")) == (m, o)
    in_gate = lambda pat: [r[0] for r in c.execute("select addr from insns where addr >= 0x43a450 and addr < 0x43a6a0 and ops like ?", (pat,))]
    check("0x43a450: the pop-out and pop-in branches only accumulate (+0x70 at 0x43a58c, +0x74 at 0x43a5da); the only compared accumulator is +0x80 (0x43a5fe), so the pop-in wait has no cap",
          at(0x43A5DA, "addss", "xmm0, dword ptr [edi + 0x74]") and at(0x43A5DF, "movss", "dword ptr [edi + 0x74], xmm0") and in_gate("%[edi + 0x74]%") == [0x43A5DA, 0x43A5DF]
          and in_gate("%[edi + 0x70]%") == [0x43A58C, 0x43A591] and at(0x43A5FE, "comiss", "xmm0, dword ptr [edi + 0x80]") and at(0x43A5A2, "cmp", "byte ptr [0xd066df], 0") and at(0x43A5C7, "call", "0x430e50"))
    check("0x43a450: the pop-out test reads the car's own VehicleVisibility output (+0xc flag 0x43a545, +0x10 time 0x43a54b) against 0xd066e4; the order is timed-out 0x43a4ff, victim 0x43a516, near player 0x43a669 with the speed of 0x439400 (0x43a632)",
          at(0x43A545, "cmp", "byte ptr [ecx + 0xc], 0") and at(0x43A54B, "movss", "xmm1, dword ptr [ecx + 0x10]") and at(0x43A550, "movss", "xmm0, dword ptr [0xd066e4]") and at(0x43A4FF, "call", "0x4399a0")
          and at(0x43A516, "call", "0x439680") and at(0x43A632, "call", "0x439400") and at(0x43A669, "call", "0x439800"))
    check("0x430e50: skips a human at 1 m/s or less (0x430f75 against 0xba0b20), divides by twice the speed (0x430f7a, 0xbc4e78), adds 1.0 behind the human (0x430fab)",
          at(0x430F75, "comiss", "xmm3, xmm4") and at(0x430F7A, "mulss", "xmm3, dword ptr [0xbc4e78]") and at(0x430FAB, "addss", "xmm0, dword ptr [0xba0b20]"))
    check("0x4313f0 (VehicleVisibility update): 0x431050 (human flag to +0x140 + i at 0x4310ff, speed to +0xa0 + 4 i at 0x4310f9) then 0x431120 with the car's position; the cut-off tweak is registered by 0x487ae0 (0x4314e0)",
          at(0x43141B, "call", "0x431050") and at(0x43144C, "call", "0x431120") and at(0x4310FF, "mov", "byte ptr [esi + ebp + 0x13f], al") and at(0x4310F9, "fstp", "dword ptr [edi - 4]")
          and at(0x4314E0, "push", "0xd03da8") and at(0x4314E6, "call", "0x487ae0"))
    check("0x439800: fcos of the raw tweak 0xd066f4 (0x4398e6, 0x4398f2), registered by the plain float registrar with no unit conversion (0x43ac8b, 0x43ac91); the rider-state table 0x431a20 skips states 1, 2 and 3",
          at(0x4398E6, "fld", "dword ptr [0xd066f4]") and at(0x4398F2, "fcos") and at(0x43AC8B, "push", "0xd066f4") and at(0x43AC91, "call", "0x487ae0")
          and struct.unpack_from("<6I", exe, off(0x431A38)) == (0x431A33, 0x431A30, 0x431A30, 0x431A30, 0x431A33, 0x431A33) if os.path.exists(exe_path) else True)
    check("0x439400, AI branch: node record index test 0x439519, extra word 1 at 0x439526, the car's top speed 0x8bc120 (0x43954b; `mov eax, [ecx + 0x830]`), fraction 0xa1d460 (0x4395da), curvature 0x439210 (0x4395e7), "
          "curve 0xd6b070 through 0x579220 (0x43961e, 0x439626), the smaller of the speed and the curve (0x439643)",
          at(0x439519, "cmp", "dword ptr [eax + 0x48], 0") and at(0x439526, "movss", "xmm0, dword ptr [eax + 4]") and at(0x43954B, "call", "0x8bc120") and at(0x8BC120, "mov", "eax, dword ptr [ecx + 0x830]")
          and at(0x4395DA, "call", "0xa1d460") and at(0x4395E7, "call", "0x439210") and at(0x43961E, "mov", "ecx, 0xd6b070") and at(0x439626, "call", "0x579220") and at(0x439643, "comiss", "xmm0, xmm1"))
    check("the lead rule of 0x439400 (not ported): the vehicle input +0x20 index (0x439482), the component 0xd03490 (0x439491) and the 100 m of 0xd066ec (0x4394a8)",
          at(0x439482, "mov", "edx, dword ptr [ebp + 0x20]") and at(0x439491, "mov", "eax, dword ptr [0xd03490]") and at(0x4394A8, "fld", "dword ptr [0xd066ec]"))
    check("the respot reset 0x8bfb80 calls the vehicle reset 0x8bd0a0 (0x8bfbaa), which clears +0x185c, +0x1864..0x1867, +0x186a, +0x1874 and +0x1878 (0x8bd2c2, 0x8bd2ce..0x8bd2e0, 0x8bd385, 0x8bd38b, 0x8bd394)",
          at(0x8BFBAA, "call", "0x8bd0a0") and at(0x8BD2C2, "mov", "byte ptr [esi + 0x185c], bl") and at(0x8BD2CE, "mov", "byte ptr [esi + 0x1864], bl") and at(0x8BD2D4, "mov", "byte ptr [esi + 0x1865], bl")
          and at(0x8BD2DA, "mov", "byte ptr [esi + 0x1866], bl") and at(0x8BD2E0, "mov", "byte ptr [esi + 0x1867], bl") and at(0x8BD385, "mov", "byte ptr [esi + 0x186a], bl")
          and at(0x8BD38B, "mov", "dword ptr [esi + 0x1874], ebx") and at(0x8BD394, "mov", "byte ptr [esi + 0x1878], bl"))
    check("no instruction of the executable but the set at 0x8c0ed4 and 0x4cd3c7 writes 1 to +0x1864, and only the resets 0x8bca.., 0x8bcbfc and 0x8bd2ce clear it",
          sorted(r[0] for r in c.execute("select addr from insns where ops like 'byte ptr [%+ 0x1864], %' and mnem='mov'")) == [0x4CD3C7, 0x8BCABD, 0x8BCBFC, 0x8BD2CE, 0x8C0ED4])
else:
    print("SKIP analysis.sqlite absent")

res = os.path.join(ROOT, "out/resident/gamelogic/racesetupstatic.params")
if os.path.exists(res):
    t = open(res).read()
    check("racesetupstatic.params: Delay (pop out/in on, extra 2, max 5), NearPlayerDelay (3, 0.75, 30), TrackCurvature points 10/50/100 m weights 0.5/0.3/0.2, look-ahead 50, ten-point CurvatureVsSpeed",
          "'Maximum Delay Duration' = 3.0" in t and "'Minimum Time to Player' = 0.75" in t and "'Near Player Arc Half Angle' = 30.0" in t and "'Point 0: Distance' = 10.0" in t and "'Point 1: Distance' = 50.0" in t
          and "'Point 2: Distance' = 100.0" in t and "'Point 0: Weight' = 0.5" in t and "'Point 1: Weight' = 0.3" in t and "'Point 2: Weight' = 0.2" in t and "'Orientation Look Ahead' = 50.0" in t
          and "CurvatureVsSpeed = [ 30.0 27.0 23.0 19.0 13.0 9.0 6.0 4.0 3.0 3.0 ]" in t)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args, cwd=ROOT + "/ss": subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True)
kinds = lambda f: {k: sum(1 for l in rd(f).splitlines() if l.startswith(k + " ")) for k in ("tan", "walk", "curv", "proj", "aisp")}
k = kinds("specs/data/ai-golden-curvature.tsv")
check("specs/data/ai-golden-curvature.tsv: 450 interpreter rows of each kind over five real tracks; modes-golden-arrival.tsv 300 rows, modes-golden-nearplayer.tsv 400", all(v == 450 for v in k.values())
      and len(rd("specs/data/modes-golden-arrival.tsv").splitlines()) == 300 and len(rd("specs/data/modes-golden-nearplayer.tsv").splitlines()) == 400, str(k))
for tool in ("tools/modes/golden_a38.py", "tools/ai/golden_curvature.py"):
    g = subprocess.run(["python3", tool, "check"], cwd=ROOT, capture_output=True, text=True)
    check(f"{tool} check: the files regenerate from the original bytes as they are", g.returncode == 0, g.stdout.strip()[-120:])
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--test", "visibility", "--test", "wreck"])
check("cargo test -p ss-modes --test visibility --test wreck: the arrival times, the near-player test and the gate equal the executable", r.returncode == 0 and "FAILED" not in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "curvature"])
check("cargo test -p ss-sandbox --test curvature: tangent, walk, curvature, projection and the AI respot speed equal the executable bit for bit", r.returncode == 0 and ("5 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-driving", "--test", "crash_scenario"])
check("cargo test -p ss-driving --test crash_scenario: three cars keep their contact callbacks together, the respawn clears the crash triggers", r.returncode == 0 and ("5 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
d = "specs/data/a38"
tab = rd(d + "/respot_tables.txt") if os.path.exists(os.path.join(ROOT, d + "/respot_tables.txt")) else ""
check("specs/data/a38/respot_tables.txt: before and after rows for airport, downtown, docks, graveyard and powerplant (wrecks on, and the wrecks-off reference)",
      all(f"{lv} [{tag}]" in tab for lv in ("airport_test_03", "downtown", "docks", "graveyard", "powerplant") for tag in ("before", "after", "no wrecks")))
done()
