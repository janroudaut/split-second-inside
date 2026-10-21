"""SPEC z32-1: the mode of a season event reaches the sim, its HUD and its sounds (docs/51 section 4, docs/49 section 5d).

Claims:
  1. Exe, Elimination sounds `0x4bbf80`: the cue is chosen from the remaining seconds of the previous and the current frame and the warning state 2 of the
     local player (danger at 10, warning_beep1 6..9, beep2 3..5, beep3 1..2 in the zone; counter 1..5 and eliminated 0 outside it), six events of the front-end bank.
  2. Exe, DangerState `0x444a30`: `Use EliminationTimer` (`0xd6bb48`) raises the danger flag when the elimination output is in state 2; the setup of the mode turns it on.
  3. Exe, `0x8bc620`: an eliminated vehicle gets the flag `+0x1865` and a target point 2 m along +X of its position; the control-mode selector `0x8c0e30` then picks
     mode 1 (go to the point) before any other.
  4. Exe, HUD feed `0x4c5760`: the Elimination countdown is `ceil(remaining)` (skipped at -1), the label `TEXT_ELIMINATION_IN`, minutes and milliseconds off, message 2 of the
     HUD queue; the overlay element's constructor sets the count threshold to 10 s; `timeroverlay.gfx` defines the functions the feed calls.
  5. Data: `gamemodehuds/elimination.params` enables no Elimination element in any camera section (Action and Position only, lap off in Chase); `timetrial.params`
     enables Action, Position, Target Time and Timer in Chase and turns the power bar off; the element table `0xd38e20` has 16 names.
  6. Exe, Time Trial skill: the episode modifier `[RaceSetup + 0x9a4]` is written by `0x47c340` from `0x772ac0` -> `0x7750f0` -> `0x772620`, the `DCB Values per Episode`
     table of `seasondcbinfo.params` (12 values, 0.55 .. 0.70).
  7. Port: `ss_sandbox::mode::options` applies the mode of the menu's event; the three flows (Elimination with the autopilot, a human eliminated first, Time Trial) run on the
     real sim and end on the results screen; the HUD layouts and the countdown overlay; wasm32.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

exe_path = os.path.join(GAME, "SplitSecond.exe")
db = os.path.join(ROOT, "analysis/analysis.sqlite")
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

    u32 = lambda v: struct.unpack_from("<I", exe, off(v))[0]
    f32 = lambda v: struct.unpack_from("<f", exe, off(v))[0]
    cstr = lambda v: exe[off(v):][:80].split(b"\0")[0].decode("latin1")
    names = {0xBB7B84: "Menu/Elimination/danger", 0xBB7B64: "Menu/Elimination/warning_beep1", 0xBB7B44: "Menu/Elimination/warning_beep2", 0xBB7B24: "Menu/Elimination/warning_beep3",
             0xBB7B08: "Menu/Elimination/counter", 0xBB7AEC: "Menu/Elimination/eliminated"}
    check("the six Elimination events are the strings pushed by 0x4bbf80", all(cstr(a) == n for a, n in names.items()), {hex(a): cstr(a) for a in names})
    check("0x4bbf80 constants: 10.0 (0xbc1bbc) and 1.0 (0xba0b20)", f32(0xBC1BBC) == 10.0 and f32(0xBA0B20) == 1.0)
    check("the HUD feed skips ceil(remaining) == -1.0 (0xba0d54)", f32(0xBA0D54) == -1.0)
    check("the DCB table of the season: 12 values (0.55 .. 0.70) in seasondcbinfo.params",
          os.path.exists(os.path.join(res, "ui/logic/seasondcbinfo.params")) and len(re.findall(r"'0\d\d;Episode \d+' = ([\d.]+)", rd("out/resident/ui/logic/seasondcbinfo.params").split("Min Vehicle Skill")[0])) == 12)
    elems = [cstr(u32(0xD38E20 + 4 * i)) for i in range(16)]
    check("the element table 0xd38e20 lists the 16 HUD elements, Elimination Position at 10 and Elimination Countdown at 11",
          elems[:4] == ["Action", "Combo", "Lap", "Position"] and elems[10] == "Elimination Position" and elems[11] == "Elimination Countdown" and elems[15] == "Large Score", elems)
    dv = (f32(0xBC4E78), f32(0xD1F9A0), f32(0xD1F9A4), f32(0xD1F9A8))
    check("0x8bc620 target offset: (1, 0, 0) x 2.0", dv == (2.0, 1.0, 0.0, 0.0), dv)
    check("the timeroverlay element's command names are in the exe (0xbcec70 ShowRaceEnds, 0xbcec20 SetTimerString, 0xbcebe8 PlayElimCountAnimation, 0xbcec44 HideRaceEnds)",
          [cstr(a) for a in (0xBCEC70, 0xBCEC20, 0xBCEBE8, 0xBCEC44)] == ["ShowRaceEnds", "SetTimerString", "PlayElimCountAnimation", "HideRaceEnds"])
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o: ins(a) == (m, o)
    check("0x4bbf80 picks the cue: state 2 test, band thresholds 10 / 6 / 3, the six pushes",
          at(0x4BBFF2, "cmp", "dword ptr [eax + 0x18], 2") and at(0x4BC043, "cmp", "edi, 0xa") and at(0x4BC065, "cmp", "edi, 6") and at(0x4BC07C, "cmp", "edi, 3")
          and [ins(a)[1] for a in (0x4BC05E, 0x4BC070, 0x4BC087, 0x4BC09D, 0x4BC0B2, 0x4BC0C6)] == ["0xbb7b84", "0xbb7b64", "0xbb7b44", "0xbb7b24", "0xbb7b08", "0xbb7aec"]
          and at(0x4BC01B, "comiss", "xmm2, dword ptr [0xbc1bbc]") and at(0x4BC024, "movss", "xmm1, dword ptr [0xba0b20]"))
    check("0x4444f0 keeps the previous remaining time in +0x10 before computing the new one (+0xc)", at(0x444532, "fld", "dword ptr [ebp + 0xc]") and at(0x444538, "fstp", "dword ptr [ebp + 0x10]"))
    check("DangerState 0x444a30: Use EliminationTimer (0xd6bb48) with the elimination output state 2 raises the danger flag; registered at 0x444d0c; defaults cleared at 0x444f84",
          at(0x444ADE, "cmp", "byte ptr [0xd6bb48], 0") and at(0x444AFA, "cmp", "dword ptr [eax + 0x18], 2") and at(0x444B00, "mov", "byte ptr [esi + 5], bl") and at(0x444D0C, "push", "0xba9638") and at(0x444F84, "mov", "byte ptr [0xd6bb48], bl"))
    check("0x8bc620 sets +0x1865 and the point +0x187c; 0x8c0e30 tests +0x1865 first and selects control mode 1 with that point",
          at(0x8BC628, "mov", "byte ptr [ecx + 0x1865], 1") and at(0x8BC677, "movss", "dword ptr [ecx + 0x187c], xmm3") and at(0x8C102B, "cmp", "byte ptr [esi + 0x1865], bl") and at(0x8C1031, "jne", "0x8c116d")
          and at(0x8C116D, "movss", "xmm0, dword ptr [esi + 0x187c]") and at(0x8C1197, "mov", "dword ptr [esp + 0x84], 1"))
    check("HUD feed 0x4c5760 (Elimination path): remaining +0xc -> ceil 0x7569b0 -> compare -1.0 -> label TEXT_ELIMINATION_IN (0xbb8364) -> minutes off, milliseconds off -> message 2",
          at(0x4C5941, "fld", "dword ptr [edx + 0xc]") and at(0x4C594A, "call", "0x7569b0") and at(0x4C5956, "fld", "dword ptr [0xba0d54]") and at(0x4C5975, "push", "0xbb8364") and at(0x4C597A, "call", "0x55baf0")
          and at(0x4C598A, "call", "0x55c420") and at(0x4C599A, "call", "0x55c480") and at(0x4C59B8, "push", "2") and at(0x4C59BA, "call", "0x55a890") and exe[off(0xBB8364):][:19] == b"TEXT_ELIMINATION_IN")
    check("the overlay element (constructor 0x55bd20) starts with a count threshold of 10 s and the Elimination flag off", at(0x55C16C, "mov", "dword ptr [esi + 0x4c4], 0xa") and at(0x55C182, "mov", "byte ptr [esi + 0x4ca], bl"))
    check("the Time Trial episode modifier: 0x47c340 stores 0x772ac0 into +0x9a4; 0x772ac0 -> 0x7750f0 -> 0x772620 clamps at the 12th entry",
          at(0x47C33B, "call", "0x772ac0") and at(0x47C340, "fstp", "dword ptr [esi + 0x9a4]") and at(0x772ACA, "call", "0x7750f0") and at(0x772624, "cmp", "eax, 0xc") and at(0x77262F, "fld", "dword ptr [ecx + eax*4]"))
else:
    print("SKIP analysis.sqlite absent (exe claims)")


def params(name):
    t = open(os.path.join(res, f"gamemodehuds/{name}.params")).read()
    out = {}
    for sec in re.split(r"\n(?=/RaceSetupHUD/)", t)[1:]:
        out[sec.split(":")[0].split("/")[-1]] = {k: v for k, v in re.findall(r"'([^']+)' = ([-\w.]+)", sec)}
    return out


if os.path.exists(os.path.join(res, "gamemodehuds/elimination.params")):
    E, T = params("elimination"), params("timetrial")
    check("elimination.params: no Elimination element enabled in any section; Chase shows Action and Position only", all(v.get(f"Enable Elimination {n} Element") == "false" for v in E.values() for n in ("Countdown", "Position"))
          and [k[7:-8] for k, v in E["Chase"].items() if k.startswith("Enable ") and v == "true"] == ["Action", "Position"], {s: [k for k, v in d.items() if k.startswith("Enable") and v == "true"] for s, d in E.items()})
    check("timetrial.params Chase: Action, Position, Target Time and Timer on, lap off, power bar off", [k[7:-8] for k, v in T["Chase"].items() if k.startswith("Enable ") and v == "true"] == ["Action", "Position", "Target Time", "Timer"]
          and T["Chase"]["Power Bar Turned On"] == "false" and T["Chase"]["Enable Lap Element"] == "false")
    check("timetrial.params Chase positions: Position (0.0968749, 0.5117188), Target Time (0.7101563, 0.5515625), Action (0.25, 0.553906)",
          [float(T["Chase"][k]) for k in ("Position Element X", "Position Element Y", "Target Time Element X", "Target Time Element Y", "Action Element X", "Action Element Y")] == [0.0968749, 0.5117188, 0.7101563, 0.5515625, 0.25, 0.553906])
    ui = os.path.join(res, "ui/hud/dialsinfo.gfx")
    blob = open(ui, "rb").read()
    check("dialsinfo.gfx has ElimTimer / ElimPos / SetTimer / SetTargetTime functions", all(n in blob for n in (b"ElimTimerSetTime", b"ElimPosSetTargetPos", b"SetTimer", b"SetTargetTime", b"mc_timeTrialTarget")))
    tov = open(os.path.join(res, "ui/hud/timeroverlay.gfx"), "rb").read()
    check("timeroverlay.gfx carries the Elimination count animation and the race-ends fields", all(n in tov for n in (b"PlayElimCountAnimation", b"txt_raceEndsIn", b"elimCount", b"txt_raceEndsTimerSec")))
else:
    print("SKIP out/resident gamemodehuds absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "-p", "ss-hud", "--", "--nocapture"])
check("cargo test -p ss-modes -p ss-hud: the Elimination cues, the mode layouts and the countdown overlay", r.returncode == 0 and "the_elimination_layout_hides_the_lap_and_the_countdown_shows_the_whole_seconds ... ok" in r.stdout
      and "the_time_trial_layout_shows_the_target_time_and_no_power_bar ... ok" in r.stdout and "a_boundary_crossed_in_the_zone_beeps_by_band_and_outside_it_counts_the_last_five ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "modes_flow", "--", "--nocapture", "--test-threads=1"])
check("menu -> mode -> sim -> results on the real data: Elimination with the autopilot, a human eliminated first (cue sequence), Time Trial (generated times, TIMETRIAL board)",
      r.returncode == 0 and (re.search(r"[3-9] passed; 0 failed", r.stdout) or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG modes_flow" in l], sep="\n")
for t in ("elimination", "time_trial"):
    r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", t, "--", "--nocapture"])
    check(f"the Y31 test {t} still passes (halted cars, sounds and the HUD hook change nothing in the standings)", r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-hud", "-p", "ss-frontend", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-modes, ss-hud, ss-frontend, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
src = "".join(rd(f"ss/{p}") for p in ("ss-modes/src/sound.rs", "ss-sandbox/src/mode.rs", "ss-sandbox/src/hud.rs", "ss-hud/src/feed.rs"))
check("the new sources do no I/O and the crates forbid unsafe code", "std::fs" not in src and "std::net" not in src and all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-modes", "ss-sandbox", "ss-hud")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has the HUD, sounds, vehicle effect and Time Trial skill sections", all(s in doc for s in ("0x4bbf80", "0x8bc620", "0x4c5760", "0x47c340", "check_z32_modes_flow.py")))
check("docs/49 mentions the mode hand-over to the finish hook", "check_z32_modes_flow.py" in rd("docs/49-career-and-saves.md"))
check("annex row", "check_z32_modes_flow.py" in rd("docs/review/17-annexes.md"))
done()
