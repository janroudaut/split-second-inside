"""SPEC d41-1: the barrels and the drones of Survival (docs/51 sections 6.21 and 6.22).

Claims:
  1. Exe, `Sequential` mechanic `0x500bf0`: last pool -1 at construction (`0x500ba4`), switch wait spent first (`0x500c0c`), exhausted test `0x503230` and ready test `0x502bc0` per pool, a pool that
     differs from the last one only sets the wait (`0x500d92`, `0x500dc5`); the release `0x502ed0` advances the thrown counter `+0x4b0`; the barrel clock `0x502cc0` cuts the fuse to the
     stay-alive time once (`0x502d83`); the launch `0x503290` reads the spread `+0x30` and the two release speeds `+0x24`, `+0x28`.
  2. Exe, trigger `0x4f1aa0` (timer `+0x64`, state `+0x6c`, `Min Time Before Triggerable` at `+0x248`) and the target test `0x4ee0a0` (modes 2, 3 and 4 of the selection, `0x4ee0fc`, `0x4ee15d`, `0x4ee16e`).
  3. Data: the five pools of `trucktemplate.params` (counts, rates, speeds, fuses, flags), `Sequential` waits, drop position, `Backward Progress`, ranges 175 / 300 m, no-target zone 70 m, check timer 2 s,
     min time 5 s; the explosion timelines of `downtownpowerplays.ark` (blue: 8 m, crash 0, impulse 1; red: 11.1375 m, crash 0.5, impulse 0.2); the two barrel models in `nem_downtown.ark`.
  4. Exe, drone rule `0x4f2a70`: gaps 50, 80, 90, -50 m and factors 1.1, 1.15, 0.85 (`0xd15fb4`, `0xd15fb0`, `0xbc4a50`, `0xd15fac`, `0xd15fa0`, `0xd15fa4`, `0xd15fa8`), the mode stores, the respot
     window `0x4f3a80` (`0xd36e80` behind, `0xd36e78` ahead) and the overlay values 100 / 500 / 2 s; `Musclecar_Drone` runs `AIMuscleDrone`.
  5. Port: goldens against the original bytes (`tools/modes/golden_d41.py`), the barrel and drone tests, the unchanged Survival trial, wasm32.
"""
import mmap
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path, lzss

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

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

    f32 = lambda v: round(struct.unpack_from("<f", exe, off(v))[0], 6)
    check("constants of the drone rule: gaps 50 / 80 / 90 / -50 m (0xd15fb4, 0xd15fb0, 0xbc4a50, 0xd15fac), factors 1.1 / 1.15 / 0.85 (0xd15fa0, 0xd15fa4, 0xd15fa8)",
          [f32(a) for a in (0xD15FB4, 0xD15FB0, 0xBC4A50, 0xD15FAC, 0xD15FA0, 0xD15FA4, 0xD15FA8)] == [50.0, 80.0, 90.0, -50.0, 1.1, 1.15, 0.85])
    check("constants of the launch and the trigger: yaw centre 0.5 (0xba0ec4), wrap 0.75 / 0.25 (0xba1058, 0xc6fe50), spin bound 5 (0xbc17a8), no-target scale 0.1 (0xba0d5c)",
          [f32(a) for a in (0xBA0EC4, 0xBA1058, 0xC6FE50, 0xBC17A8, 0xBA0D5C)] == [0.5, 0.75, 0.25, 5.0, 0.1])
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x500bf0 Sequential: last pool -1 at construction (0x500ba4), switch wait read first (0x500c0c), exhausted test 0x503230 (0x500d07), ready test 0x502bc0 (0x500d85), the pool is compared with the last (0x500d92), the wait is wait - level x decrease (0x500dc5)",
          at(0x500BA4, "mov", "dword ptr [esi + 0x18], 0xffffffff") and at(0x500C0C, "movss", "xmm0, dword ptr [esi + 0x20]") and at(0x500D07, "call", "0x503230") and at(0x500D85, "call", "0x502bc0")
          and at(0x500D92, "cmp", "edi, dword ptr [esi + 0x18]") and at(0x500DC5, "subss", "xmm0, xmm1"))
    check("0x502ed0 release advances the thrown counter +0x4b0 (0x502edc); 0x502cc0 cuts the fuse to the stay-alive time [cfg + 0x3c] (0x502d83); 0x503290 reads speeds +0x24, +0x28 and the spread +0x30 (0x5039d1, 0x5039c8, 0x50396f)",
          at(0x502EDC, "add", "dword ptr [esi + 0x4b0], 1") and at(0x502D83, "fld", "dword ptr [eax + 0x3c]") and at(0x5039D1, "mulss", "xmm1, dword ptr [eax + 0x24]") and at(0x5039C8, "movss", "xmm2, dword ptr [eax + 0x28]")
          and at(0x50396F, "movss", "xmm3, dword ptr [edx + 0x30]"))
    check("0x4f1aa0 trigger: state +0x6c (0x4f1b0c), timer +0x64 (0x4f1b12), the wait [state + 0x248] (0x4f1afe); 0x4ee0a0 target: mode 4 always valid (0x4ee0fc), mode 2 (0x4ee15d) and 3 (0x4ee16e) of the progress branch",
          at(0x4F1B0C, "cmp", "byte ptr [esi + 0x6c], 0") and at(0x4F1B12, "movss", "xmm0, dword ptr [esi + 0x64]") and at(0x4F1AFE, "fld", "dword ptr [edi + 0x248]") and at(0x4EE0FC, "cmp", "eax, 4")
          and at(0x4EE15D, "cmp", "dword ptr [esi + 0x14], 2") and at(0x4EE16E, "cmp", "dword ptr [esi + 0x14], 3"))
    check("0x4f2a70 drone rule: mode 1 default (0x4f2c4b), 0 under the near gap (0x4f2c68), 2 over the far gap (0x4f2c87, 0x4f2c8c), the human gap (0x4f2c92), the next-truck gap (0x4f2cc4), speeds by mode (0x4f2d0c, 0x4f2d27, 0x4f2d4a)",
          at(0x4F2C4B, "mov", "dword ptr [ebp + 0x56c], 1") and at(0x4F2C68, "comiss", "xmm0, xmm4") and at(0x4F2C87, "comiss", "xmm4, xmm2") and at(0x4F2C8C, "mov", "dword ptr [ebp + 0x56c], esi")
          and at(0x4F2C92, "movss", "xmm0, dword ptr [0xbc4a50]") and at(0x4F2CC4, "movss", "xmm0, dword ptr [0xd15fac]") and at(0x4F2D0C, "movss", "xmm0, dword ptr [0xd15fa8]")
          and at(0x4F2D27, "movss", "xmm0, dword ptr [0xd15fa4]") and at(0x4F2D4A, "mulss", "xmm0, dword ptr [0xd15fa0]"))
    check("0x4f3a80 respot window: the two distances are the tweaks 0xd36e80 (0x791b30) and 0xd36e78 (0x791b20)", at(0x791B30, "fld", "dword ptr [0xd36e80]") and at(0x791B20, "fld", "dword ptr [0xd36e78]"))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

tpl = os.path.join(res, "gamelogic/nemesis/trucktemplate.params")
if os.path.exists(tpl):
    t = open(tpl).read()
    g = "/GameLogic/Nemesis/TruckTemplate/cNemesisThrowDebrisComponent"

    def block(name):
        m = re.search(re.escape(f"{g}/{name}:") + r"\n((?:\t.*\n)+)", t)
        return m.group(1) if m else ""

    pools = []
    for n in ("1. AoE Pool", "2. Death Pool", "3. Sudden Death - AoE Pool", "4. Sudden Death - Death Pool"):
        num, fire, vel, spread, own = (block(f"{n}/Number To Throw"), block(f"{n}/Fire Rate"), block(f"{n}/Release Velocity"), block(f"{n}/Spread"), block(n))
        v = lambda b, k: float(re.search(r"'?" + re.escape(k) + r"'? = ([-\d.]+)", b).group(1))
        pools.append((v(num, "Initial Amount"), v(num, "Increase Rate (per overtake)"), v(num, "Maximum"), v(fire, "Minimum"), v(vel, "Debris initial velocity when close"), v(vel, "Debris initial velocity when far away"), v(spread, "Spread Multiplier"),
                      v(own, "Detonation Time"), v(own, "Detonation Time Variance"), "Instant Kill on Contact' = true" in own, "Sudden Death Pool' = true" in own))
    check("trucktemplate.params: the four barrel pools (counts, rates, minimum interval, speeds, spread, fuse, flags)", pools == [
        (3.0, 1.0, 6.0, 0.2, -20.0, -50.0, 35.0, 2.0, 3.0, False, False), (1.0, 0.6, 8.0, 0.3, -20.0, -30.0, 35.0, 6.0, 1.0, True, False),
        (0.0, 2.0, 0.0, 0.3, 30.0, 30.0, 30.0, 5.0, 0.0, False, True), (8.0, 2.0, 16.0, 0.3, -40.0, -60.0, 40.0, 5.0, 0.0, True, True)], pools)
    seq = block("Release Mechanics/ReleaseMechanicSequential")
    check("Sequential: switch wait 0.5 s, minimum 0, per-level decrease 0, no distance between releases; the mechanic is Sequential; drop position (0, 3.125, -3.828125)",
          "'Wait Time for Pool Switching' = 0.5" in seq and "'Wait Time for Pool Switching - Minimum' = 0.0" in seq and "'Minimum Distance Between Releases' = 0.0" in seq and "'Active Release Mechanic' = Sequential" in t
          and "'Y Offset' = 3.125" in block("Barrel Release/Dropping Position") and "'Z Offset' = -3.828125" in block("Barrel Release/Dropping Position"))
    check("the target: Backward Progress, closest player, 175 m / 300 m in sudden death, no-target zone 0 to 70 m; trigger: check 2 s, minimum time 5 s, wreck wait 4 s",
          "'Target players only in front, behind on anywhere' = 'Backward Progress'" in t and "'Target maximum range' = 175.0" in t and "'Target maximum range SUDDEN DEATH' = 300.0" in t and "'Maximum Distance' = 70.0" in t
          and "'Check timer' = 2.0" in t and "'Min Time Before Triggerable' = 5.0" in t and "'Wait Time After Respots' = 4.0" in t)
else:
    print("SKIP out/resident trucktemplate absent")
demo = os.path.join(res, "_unnamed/be11d43a.txt")
if os.path.exists(demo):
    d = open(demo).read()
    check("nemesis.params: respot drones when more than 100 m behind the player or 500 m ahead, 2 s between respots, 100 m from the peer; drones 8..14 start 300..600 m ahead; self destruct on, not on humans",
          all(s in d for s in ("'Max distance ahead before respot' = 500.0", "'Min time between respots' = 2.0", "'Respot the vehicle when he is behind the player further than this distance' = 100.0", "'Respot distance from peer' = 100.0",
                               "'8 Initial distance from racing line' = 300.0", "'14 Initial distance from racing line' = 600.0", "'Enabled self destruct' = true", "'Self destruct on humans?' = false")))


def table(path):
    fh = open(path, "rb")
    d = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ)
    n = struct.unpack_from("<I", d, 8)[0]
    tab = {}
    for i in range(n):
        f, o, st, sz, h = struct.unpack_from("<5I", d, 0x18 + 20 * i)
        tab[h] = (f, o, st, sz)
    return d, tab


pp = os.path.join(GAME, "data/downtownpowerplays.ark")
if os.path.exists(pp):
    d, tab = table(pp)

    def aoe(name):
        f, o, st, sz = tab[hash_path(f"powerplays/timelines/{name}")]
        raw = d[o:o + st]
        x = (lzss(raw[4:], struct.unpack_from("<I", raw, 0)[0]) if f == 1 else raw).decode("latin1")
        m = re.search(r'Effect_Name="AreaOfEffect"[^>]*handling_impulse_scale="([\d.]+)"[^>]*crash_radius_proportion="([\d.]+)".*?<Row0 X="([\d.]+)"', x, re.S)
        return tuple(round(float(x), 3) for x in (m.group(3), m.group(2), m.group(1))) if m else None

    check("the red barrel explosion: AreaOfEffect scale 11.1375, crash proportion 0.5, impulse 0.2; the blue one 8, 0, 1",
          aoe("nemesis_redbarrel_explosion_t.xml") == (11.137, 0.5, 0.2) and aoe("nemesis_bluebarrel_explosion_t.xml") == (8.0, 0.0, 1.0), (aoe("nemesis_redbarrel_explosion_t.xml"), aoe("nemesis_bluebarrel_explosion_t.xml")))
else:
    print("SKIP downtownpowerplays.ark absent")
nd = os.path.join(GAME, "data/environments/levels/nem_downtown.ark")
if os.path.exists(nd):
    d, tab = table(nd)
    check("nem_downtown.ark holds both barrel models (truckbarrel_physics 0f812d7b, truckbarrel2_physics e0dc87bd)", all(tab.get(hash_path(f"physicsdebris/{n}.model"), (0, 0, 0))[2] > 0 for n in ("truckbarrel_physics", "truckbarrel2_physics")))
rk = os.path.join(GAME, "data/resident.ark")
if os.path.exists(rk):
    d, tab = table(rk)
    base = "vehicles/bodies/musclecar_drone/musclecar_drone"
    check("resident.ark holds the drone body, its wheel models and its texture containers", all(tab.get(hash_path(x), (0, 0, 0))[2] > 0 for x in (f"{base}_high.model", f"{base}_fw_high.model", f"{base}_bw_high.model", f"{base}.textures", f"{base}_whls.textures", f"{base}.deform")))
veh = os.path.join(res, "vehicles/vehicledatabase.xml")
if os.path.exists(veh):
    check("Musclecar_Drone runs the AI physics file AIMuscleDrone", re.search(r'ID="Musclecar_Drone"[^>]*AIPhysicsFile="AIMuscleDrone"', open(veh).read()) is not None)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
g = subprocess.run(["python3", "tools/modes/golden_d41.py", "check"], cwd=ROOT, capture_output=True, text=True)
check("golden_d41.py check: the four golden files equal what the original bytes give", g.returncode == 0, g.stdout.replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--", "--nocapture"])
check("cargo test -p ss-modes: barrel counts, readiness, end and the progress target test match the original; the pools, waves, trigger and launch on the real template", r.returncode == 0 and all(f"{x} ... ok" in r.stdout for x in (
    "barrel_counts_match_the_original", "barrel_pool_readiness_and_end_match_the_original", "the_progress_target_test_matches_the_original", "a_wave_is_the_aoe_pool_then_the_death_pool_with_the_switch_waits_and_restarts",
    "the_counts_per_level_follow_the_five_pools", "the_target_zone_the_wreck_and_sudden_death_gate_the_throws", "the_launch_goes_back_along_the_road_and_a_touch_ends_the_fuse")), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "barrels", "--test", "drones", "--test", "wreck", "--", "--nocapture", "--test-threads=1"])
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
check("cargo test -p ss-sandbox: the convoy throws barrels, two runs agree, whole events end on a wreck of the sudden death, the drones keep near the human, the wreck chain still holds",
      r.returncode == 0 and ("test result: ok. 2 passed" in r.stdout or "skipped" in r.stderr) and "test result: ok. 3 passed" in r.stdout, (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "survival", "--test", "modes_flow", "--", "--nocapture", "--test-threads=1"])
check("the rules-only Survival trial, the HUD and convoy frames and the menu-to-results flow still pass", r.returncode == 0 and ("test result: ok. 4 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "d41_frames", "--", "--nocapture"])
check("the offscreen frames of the barrels and the drones are written", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-modes, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-modes/src/barrels.rs") + rd("ss/ss-sandbox/src/survival.rs") + rd("ss/ss-sandbox/src/trucks.rs")
check("the new sources do no I/O and the crates forbid unsafe code", "std::fs" not in src and "std::net" not in src and all("#![forbid(unsafe_code)]" in rd(f"ss/{k}/src/lib.rs") for k in ("ss-modes", "ss-sandbox")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has sections 6.21 and 6.22 with the mechanic, the trigger, the launch, the explosion, the drone rule and the measured tables",
      all(s in doc for s in ("### 6.21 The barrels (D41)", "### 6.22 The drones (D41)", "0x500bf0", "0x4f1aa0", "0x503290", "0x4f2a70", "0x4f3a80", "check_d41_survival_barrels.py", "BARRELS_PER_KIND")))
check("annex row", "check_d41_survival_barrels.py" in rd("docs/review/17-annexes.md"))
done()
