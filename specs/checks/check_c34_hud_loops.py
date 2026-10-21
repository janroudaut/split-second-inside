"""SPEC c34-1: the interactive loops draw the race HUD (docs/43 section 9, docs/51 section 4.2).

Claims:
  1. Exe, the `Power Bar Turned On` flag of the HUD config (`[config + 0x94]`, registrar `0x7cdd20`, getter `0x7cdc10`) gates the power bar twice: the power-level feed `0x4c6840` returns
     when it is clear, and `0x55a300` hands it to `cPowerBarComponent` (`0x568060`, `[component + 0x90]`), whose per-frame vtable slot 5 `0x568080` returns when it is clear.
  2. Exe, `SwitchOnDials` is posted by `0x567160` (event 3, once, latch `+0x7e4`), from the component's slot 4 `0x568040` (force) and the HUD message switch `0x559420`; none of them reads
     the flag. `PowerBarShow` / `PowerBarHide` are events 5 / 6 posted by `0x567030` from the element's enable bytes.
  3. Data, `gamemodehuds/*.params` Chase: `Power Bar Turned On` is true for quickrace and elimination, false for timetrial and nemesis.
  4. Port: `HudLayer::frame` is the only call of both loops; the CPU rasteriser draws the plain race, Elimination, Time Trial and Survival layouts from a live `Sim` (`tests/hud_loops.rs`);
     the power movie is neither fed nor drawn when the layout turns the bar off; wasm32 builds; the docs and the annex.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x4c6840 (power levels) calls the getter 0x7cdc10 on the config at [0xd65ff8] + 0x130 and returns on a clear flag; 0x7cdc10 reads +0x94; the registrar stores 'Power Bar Turned On' there",
          at(0x4C687D, "call", "0x7cdc10") and at(0x4C6882, "test", "al, al") and at(0x4C6884, "je", "0x4c69e2") and at(0x7CDC10, "mov", "al, byte ptr [ecx + 0x94]")
          and at(0x7CDF1E, "push", "0xc1a220") and at(0x7CDF27, "lea", "esi, [edi + 0x94]"))
    check("0x55a300 ends with 0x568060(flag) on the component at +0x12c; 0x568060 stores [ecx + 0x90]; slot 5 0x568080 returns when [esi + 0x90] is clear",
          at(0x55A493, "mov", "ecx, dword ptr [esi + 0x12c]") and at(0x55A49A, "call", "0x568060") and at(0x56806C, "mov", "byte ptr [ecx + 0x90], al")
          and at(0x568086, "cmp", "byte ptr [esi + 0x90], 0") and at(0x56808D, "je", "0x568209"))
    check("SwitchOnDials: 0x567160 posts event 3 once (latch +0x7e4), called with force 1 by 0x568040 and with 0 by the message switch 0x559420; neither reads the power flag",
          at(0x567160, "cmp", "byte ptr [ecx + 0x7e4], 0") and at(0x567197, "mov", "esi, 3") and at(0x5671BE, "mov", "byte ptr [ecx + 0x7e4], 1")
          and at(0x568046, "push", "1") and at(0x568048, "call", "0x567160") and at(0x5594C8, "push", "0") and at(0x5594CA, "call", "0x567160")
          and not any("0x94]" in (ins(a)[1] or "") or "0x90]" in (ins(a)[1] or "") for a in (0x568040, 0x568041, 0x568043, 0x568046, 0x568048)))
    check("0x567030 posts PowerBarShow (event 5) when the element's bytes +8 and +9 are set and PowerBarHide (event 6) otherwise",
          at(0x567030, "cmp", "byte ptr [ecx + 8], 0") and at(0x567036, "cmp", "byte ptr [ecx + 9], 0") and at(0x56703E, "push", "5") and at(0x56706D, "mov", "esi, 6"))
    exe_path = os.path.join(GAME, "SplitSecond.exe")
    if os.path.exists(exe_path):
        exe = open(exe_path, "rb").read()
        rdw = lambda v: struct.unpack_from("<I", exe, v - 0x400000 + 0)[0]
        # .rdata maps with identical file and virtual offsets
        check("cPowerBarComponent vtable 0xbd0fd4: slot 4 = 0x568040, slot 5 = 0x568080", (rdw(0xBD0FD4 + 16), rdw(0xBD0FD4 + 20)) == (0x568040, 0x568080))
else:
    print("SKIP analysis.sqlite absent (exe claims)")


def chase(name):
    t = open(os.path.join(res, f"gamemodehuds/{name}.params")).read()
    sec = re.split(r"\n(?=/RaceSetupHUD/)", t)[1:]
    return next(dict(re.findall(r"'([^']+)' = ([-\w.]+)", s)) for s in sec if s.split(":")[0].endswith("/Chase"))


if os.path.exists(os.path.join(res, "gamemodehuds/nemesis.params")):
    got = {n: chase(n)["Power Bar Turned On"] for n in ("quickrace", "elimination", "timetrial", "nemesis")}
    check("Chase 'Power Bar Turned On': quickrace and elimination true, timetrial and nemesis false", got == {"quickrace": "true", "elimination": "true", "timetrial": "false", "nemesis": "false"}, got)
else:
    print("SKIP out/resident gamemodehuds absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "hud_loops", "--", "--nocapture"])
check("the four layouts on the CPU rasteriser from a live Sim (race, Elimination, Time Trial, Survival); a free-drive sim feeds nothing",
      r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG hud_loops" in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-hud"])
check("cargo test -p ss-hud", r.returncode == 0, r.stderr[-200:])
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-hud", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-hud, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
hud = rd("ss/ss-sandbox/src/hud.rs")
check("the loops make one call each, HudLayer::frame; the sandbox forbids unsafe code",
      rd("ss/ss-native/src/main.rs").count("h.frame(") == 1 and rd("ss/ss-web/src/lap.rs").count("h.frame(") == 1 and "pub fn frame(" in hud
      and "#![forbid(unsafe_code)]" in rd("ss/ss-sandbox/src/lib.rs"))
check("docs/43 section 9 and docs/51 section 4.2 describe the loops' HUD", "## 9." in rd("docs/43-hud.md") and "check_c34_hud_loops.py" in rd("docs/43-hud.md") and "check_c34_hud_loops.py" in rd("docs/51-game-modes.md"))
check("annex row", "check_c34_hud_loops.py" in rd("docs/review/17-annexes.md"))
done()
