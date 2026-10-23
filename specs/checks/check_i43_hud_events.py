"""SPEC i43-1: wrong way, the Elimination messages and the game-event powerplays (docs/43 section 10, docs/46 section 5.6, docs/51 section 6.23).

Claims:
  1. Exe, wrong way is `cTrackLogic` (`0x437ae0`, slot 3 `0xd03490`): `0x437920` accumulates the seconds against the link in output `+0xc` (reset when the test fails, unchanged without
     a link), the test being (facing against the link: unit(start - end) . forward > `0xba7ae0`) XOR (velocity . forward < `0xba7adc`), or more than 200 m behind the best progress
     (follower `+0x40`, `0xba62c0`). `0x436580` and `0x43a6a0` only register tweaks.
  2. Exe, `cRespot` `0x43c2e0` raises output `+0xd` above `Wrong Way Time Before Warning` (`0xd06704`); `0x439d80` forces the respot above `Wrong Way Time Before Respot` (`0xd06700`) and
     stores the flag at output `+0xe`; the shipped `racesetupstatic.params` holds 6 s and 2 s (the image 2 s and 0.5 s).
  3. Exe, `0x4c56b0` posts HUD message `0x17` (show) and `0x18` (hide), gated by the vehicle state word `0x1d`; `0x559220` hands them to `0x4c2850` on `cWrongWayElement`.
  4. Exe, `0x4c81a0` posts the Elimination messages `0x5a` / `0x57` (alternating in the zone), `0x5c` (entering the margin), `0x56` / `0x55`; `0x4c43f0` posts `0x21`, `0x79`, `0x78`;
     `0x4c6400` posts `0x40`.
  5. Exe and data, `cGameEventPowerPlay` (vtable `0xba8f88`, update `0x441f70` -> `0x441b10`): four lists in the order intro / start / lap complete / race end, one-shot except the lap list
     (`0x4423e0` into `0x4419f0`), the lap and race lead times (`0xd0b2ec`, `0xd0b2e8`) from `RaceSetupStatic/Logic/GameEventPowerPlay` (2.5 s); the `PGE_*` timelines of the five levels hold
     particles, lights, sub-timelines, animations and sounds only (no zone, no body), and the lap ones are empty.
  6. Port: `ss_modes::wrongway`, `ss_modes::gameevents`, the Elimination poster of `ss-hud`, the sim and HUD wiring, their tests, wasm32, the docs and the annex row.
"""
import glob
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x437920 tests facing (0xba7ae0) and reversing (0xba7adc) and the progress behind the best (follower +0x40)",
          at(0x437A13, "comiss", "xmm0, dword ptr [0xba7ae0]") and at(0x437A50, "comiss", "xmm1, xmm0") and at(0x437A48, "movss", "xmm1, dword ptr [0xba7adc]")
          and at(0x437A9C, "comiss", "xmm1, dword ptr [edx + 0x40]"))
    check("0x437920 adds the frame time to +0xc on a hit and clears it otherwise", at(0x437AAB, "addss", "xmm0, dword ptr [esp + 0x34]") and at(0x437AB4, "movss", "dword ptr [ebp + 0xc], xmm0")
          and at(0x437ACB, "movss", "dword ptr [ebp + 0xc], xmm0"))
    check("0x437760 gives the follower the 200 m (0xba62c0) at +0x40", at(0x437830, "movss", "xmm0, dword ptr [0xba62c0]") and at(0x4376DD, "mov", "dword ptr [0xd03490], 3"))
    check("0x43c2e0 raises the warning byte +0xd above 0xd06704", at(0x43C37D, "comiss", "xmm0, dword ptr [0xd06704]") and at(0x43C38A, "mov", "byte ptr [ebp + 0xd], 1"))
    check("0x439d80 forces above 0xd06700 and stores the flag at +0xe", at(0x439E69, "comiss", "xmm0, dword ptr [0xd06700]") and at(0x439E88, "mov", "byte ptr [edx + 0xe], al"))
    check("0x4c56b0 posts 0x17 / 0x18 behind the vehicle state 0x1d", at(0x4C5728, "push", "0x17") and at(0x4C574F, "push", "0x18") and at(0x4C56F3, "cmp", "dword ptr [ecx + 0x67c], 0x1d")
          and at(0x4C56FC, "cmp", "byte ptr [eax + 0xd], 0"))
    check("0x559220 hands 0x17 and 0x18 to 0x4c2850 (show 1, hide 0) on the element at +0x14 of the component at +0x134",
          at(0x5592B5, "push", "1") and at(0x5592B7, "call", "0x4c2850") and at(0x5592CB, "push", "0") and at(0x5592CD, "call", "0x4c2850"))
    check("0x4c81a0 posts 0x5a and 0x57 in the zone (danger 2), 0x5c next to it (danger 1), 0x56 / 0x55 for the eliminated",
          at(0x4C8228, "cmp", "dword ptr [edi + 0x18], 2") and at(0x4C826B, "push", "0x5a") and at(0x4C827A, "push", "0x57") and at(0x4C82DA, "push", "0x5a") and at(0x4C82F1, "cmp", "dword ptr [edi + 0x18], 1")
          and at(0x4C833C, "push", "0x5c") and at(0x4C8398, "push", "0x56") and at(0x4C83A1, "push", "0x55") and at(0x4C823C, "push", "0x16") and at(0x4C823E, "call", "0x561960"))
    check("0x4c43f0 posts 0x21 (WRECKED), 0x79 (pips) and 0x78 (streak); 0x4c6400 posts 0x40 and 0x3e",
          at(0x4C4556, "push", "0x21") and at(0x4C4596, "push", "0x79") and at(0x4C459A, "call", "0x55b0a0") and at(0x4C474D, "push", "0x78") and at(0x4C65CC, "push", "0x40") and at(0x4C658E, "push", "0x3e"))
    check("0x441b10 reads the race state (5 intro, 6 racing, 7 finished) for the four lists and the rolling-start byte",
          at(0x441B4B, "cmp", "dword ptr [edx + 0x10], ebp") and at(0x441B98, "cmp", "dword ptr [ecx + 0x10], ebx") and at(0x441BFF, "cmp", "dword ptr [edx + 0x10], ebx") and at(0x441DE0, "cmp", "dword ptr [eax + 0x10], 7")
          and at(0x441BA1, "cmp", "byte ptr [edx + 6], 0"))
    check("0x4423e0 fills the lists 0..3 with one-shot 1, 1, 0, 1 (the lap list repeats)",
          [at(0x4423EC, "push", "1"), at(0x4423F8, "push", "0"), at(0x442407, "push", "1"), at(0x44240F, "push", "1"), at(0x44241E, "push", "0"), at(0x442426, "push", "2"), at(0x442435, "push", "1"), at(0x44243D, "push", "3")] == [True] * 8)
    exe_path = os.path.join(GAME, "SplitSecond.exe")
    if os.path.exists(exe_path):
        exe = open(exe_path, "rb").read()
        f32 = lambda v: struct.unpack_from("<f", exe, v - 0x400000)[0]
        check("0.0937 and -0.1 (facing, reversing), 200 m behind, and the default of the two lead times (2 s) and the warning / respot of the image are not the shipped ones",
              (round(f32(0xBA7AE0), 4), round(f32(0xBA7ADC), 4), f32(0xBA62C0), f32(0xBC4E78)) == (0.0937, -0.1, 200.0, 2.0))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

static = os.path.join(ROOT, "out/resident/gamelogic/racesetupstatic.params")
if os.path.exists(static):
    t = open(static).read()
    check("racesetupstatic.params: Wrong Way Time Before Respot 6, Warning 2, Disable false; the two game-event lead times 2.5 s",
          "'Wrong Way Time Before Respot' = 6.0" in t and "'Wrong Way Time Before Warning' = 2.0" in t and "'Disable Wrong Way Respot' = false" in t and "'Time Before End Of Lap To Trigger Event' = 2.5" in t
          and "'Time Before End Of Race To Trigger Event' = 2.5" in t)
else:
    print("SKIP out/resident absent")

lines = [open(f, errors="ignore").read() for f in glob.glob(os.path.join(ROOT, "out/resident/_unnamed/*.txt"))]
ge = [b for b in lines if "Powerplay to play on lap complete' = 'PGE_Lap_L_P, PGE_Lap_R_P'" in b]
if ge:
    check("the race modes name PGE_Start_R_P / L_P, PGE_Lap_L_P / R_P, PGE_End_R_P / L_P", all("'Powerplay to play on race start' = 'PGE_Start_R_P, PGE_Start_L_P'" in b and "'Powerplay to play on race end' = 'PGE_End_R_P, PGE_End_L_P'" in b for b in ge), len(ge))
tl = sorted(glob.glob(os.path.join(ROOT, "out/*powerplays/powerplays/timelines/pge_*_t.xml")))
if tl:
    types = {}
    for f in tl:
        for ty in re.findall(r'Effect_Type="(\d+)"', open(f, errors="ignore").read()):
            types[ty] = types.get(ty, 0) + 1
    empty = [f for f in tl if "_lap_" in f and 'TimeLine_Number_Effects="0"' in open(f, errors="ignore").read()]
    check("the PGE timelines of the five levels hold effect types 0, 1, 4, 5 and 8 only; the lap timelines are empty", set(types) <= {"0", "1", "4", "5", "8"} and len(empty) == 10 and len(tl) == 40, (types, len(tl), len(empty)))
else:
    print("SKIP out/*powerplays absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target")), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "-p", "ss-hud", "--", "--nocapture"])
check("cargo test -p ss-modes -p ss-hud (the game-event scheduler, the Elimination poster, the real game-event keys)", r.returncode == 0, r.stderr[-300:])
print(*[l for l in r.stdout.splitlines() if "FIG gameevents" in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "i43_wrong_way", "--test", "i43_elimination_messages", "--", "--nocapture", "--test-threads", "1"])
check("a forward drive never accumulates; a car facing back is warned at 2 s and respotted after 6 s; reversing counts; the movies have the functions; the Elimination run posts 0x5a / 0x57 / 0x56",
      r.returncode == 0 and ("7 passed" in r.stdout or "skipped" in r.stderr or r.stdout.count("test result: ok") == 2), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG i43" in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "hud_loops", "--test", "y37_messages", "--test", "g35_wrecks"])
check("hud_loops, y37_messages and g35_wrecks unchanged", r.returncode == 0, r.stderr[-200:])
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-hud", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-modes, ss-hud, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
wr, hud, sim = rd("ss/ss-modes/src/wrongway.rs"), rd("ss/ss-sandbox/src/hud.rs"), rd("ss/ss-sandbox/src/sim.rs")
check("the port pins: the constants, the XOR, the poster, the wiring",
      "from_bits(0x3dbf_e1b0)" in wr and "from_bits(0xbdcc_cccd)" in wr and "facing_back != reversing" in wr and "wr.track_wrong_way(" in sim and "self.post_elimination(sim)" in hud and "poster.step(warning, normal, true)" in hud)
check("docs/43 section 10, docs/46 section 5.6, docs/51 section 6.23 and the annex row",
      "check_i43_hud_events.py" in rd("docs/43-hud.md") and "check_i43_hud_events.py" in rd("docs/46-powerplays.md") and "check_i43_hud_events.py" in rd("docs/review/17-annexes.md"))
done()
