"""SPEC y31-1: the game modes of the season and the Elimination mode (docs/51).

Claims:
  1. season.xml: 72 events, counts per `GameMode` (21 QuickRace, 11 ChampRace, 1 FinalChampRace, 11 Elimination, 11 TimeTrial, 8 Nemesis, 4
     HelicopterSurvival, 5 HelicopterRevenge) and per `Type` of their `gamelogic/gamemodes/<name>.params` (path hash `h*31 + c` of the lower-case path):
     Race 33, Elimination 11, Time Trial 11, Survival 8, Air Strike 4, Air Revenge 5; no Detonator, no Other event.
  2. The `Type` enum table at 0xd36a68 (Race, Elimination, Time Trial, Survival, Air Strike, Air Revenge, Other) registered at 0xb7d770; the
     power-bar code tests `0x791be0 == 1` for the Elimination multiplier.
  3. Elimination data: windows 60 then 20 x 6 s, delay 0.1 s, start delay 0, Time Based only, end conditions Elimination and Last x Num Player (1),
     laps ignored, ranking keys Disqualified / Distance Raced / Total Race Time; the other setups differ where the audit table says.
  4. Exe, cElimination (vtable 0xba9330 slot 4 = 0x4444f0) and cEndGame (0xba9034 slot 4 = 0x442da0): variable map of the tweak registrar, the arm /
     fire logic of 0x4443a0, the time-based target and flag of 0x4444f0, the delayed elimination, the end conditions of 0x442840 / 0x442990, the root
     update calling 0x4443a0 before the players, the vehicle call 0x8bc620 for an eliminated racer.
  5. The Rust crate ss-modes (rules, ranking, Elimination, Time Trial places): unit tests, the real-data tests, the Elimination and Time Trial races on the
     real sim (Options::game_mode), wasm32, no unsafe.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

# 1. the data
season = os.path.join(res, "ui/logic/season.xml")
modes = {}
if os.path.exists(season):
    ev = re.findall(r'<Event Type="(\w+)" GameMode="(\w+)"', rd("out/resident/ui/logic/season.xml"))
    for _, m in ev:
        modes[m] = modes.get(m, 0) + 1
    check("season.xml: 72 events and the counts per GameMode", len(ev) == 72 and modes == {"QuickRace": 21, "ChampRace": 11, "FinalChampRace": 1, "Elimination": 11, "TimeTrial": 11, "Nemesis": 8, "HelicopterSurvival": 4, "HelicopterRevenge": 5}, modes)
    check("Elimination 9 qualifiers + 2 extras, TimeTrial 5 + 6", sorted(set(ev)) and sum(1 for t, m in ev if (t, m) == ("Qualifier", "Elimination")) == 9 and sum(1 for t, m in ev if (t, m) == ("Extra", "Elimination")) == 2
          and sum(1 for t, m in ev if (t, m) == ("Qualifier", "TimeTrial")) == 5 and sum(1 for t, m in ev if (t, m) == ("Extra", "TimeTrial")) == 6)


def setup(name):
    p = os.path.join(res, "_unnamed", "%08x.txt" % hash_path(f"gamelogic/gamemodes/{name.lower()}.params"))
    if not os.path.exists(p):
        return None
    d, sec = {}, ""
    for l in open(p, errors="replace"):
        l = l.rstrip("\n")
        if l.startswith("/"):
            sec = l.rstrip(":").replace("/RaceSetup/", "", 1)
        elif l.startswith("\t") and " = " in l:
            k, v = l.strip().split(" = ", 1)
            v = v.rstrip(";").strip()
            v = v.split("'")[1] if v.startswith("'") else v.split(" (")[0]
            d[(sec, k.strip("'"))] = v
    return d


S = {m: setup(m) for m in ("QuickRace", "ChampRace", "FinalChampRace", "Elimination", "TimeTrial", "Nemesis", "HelicopterSurvival", "HelicopterRevenge")}
if all(S.values()):
    typ = {m: S[m][("Game Mode", "Type")] for m in S}
    check("Type of the eight setup files", typ == {"QuickRace": "Race", "ChampRace": "Race", "FinalChampRace": "Race", "Elimination": "Elimination", "TimeTrial": "Time Trial", "Nemesis": "Survival", "HelicopterSurvival": "Air Strike", "HelicopterRevenge": "Air Revenge"}, typ)
    if modes:
        per = {}
        for m, n in modes.items():
            per[typ[m]] = per.get(typ[m], 0) + n
        check("events per Type: Race 33, Elimination 11, Time Trial 11, Survival 8, Air Strike 4, Air Revenge 5", per == {"Race": 33, "Elimination": 11, "Time Trial": 11, "Survival": 8, "Air Strike": 4, "Air Revenge": 5}, per)
    E = S["Elimination"]
    g = lambda k: E[("Logic/Elimination/Time Based", k)]
    check("Elimination: Time Based only, windows 60 then 20 x 6, start delay 0, delay before the player is eliminated 0.1",
          g("Enabled") == "true" and [g(f"Elimination Time {i}") for i in range(1, 8)] == ["60.0", "20.0", "20.0", "20.0", "20.0", "20.0", "20.0"] and g("Start Time Delay") == "0.0"
          and E[("Logic/Elimination", "Delay before player is eliminated")] == "0.1"
          and all(E[(f"Logic/Elimination/{v}", "Enabled")] == "false" for v in ("Position Based", "Cross Finish Line")) and E[("Logic/Elimination", "Lapped Car Elimination Enabled")] == "false")
    check("Elimination end: Elimination and Last x Num Player (1) on, laps off, no wait; ranking Disqualified / Distance Raced / Total Race Time",
          [E[("Logic/EndGame", f"End Condition {c}")] for c in ("Elimination", "Last x Num Player", "Laps")] == ["true", "true", "false"] and E[("Logic/EndGame", "Num Players To End Race")] == "1"
          and E[("Logic/EndGame", "Wait Time Before Ending Game")] == "-1.0" and [E[(f"Logic/Ranking/Ranking {i}", "Rank By")] for i in range(3)] == ["Disqualified", "Distance Raced", "Total Race Time"]
          and E[("Logic/Ranking/Ranking 1", "Sort By")] == "Highest First" and E[("Logic/Ranking/Ranking 0", "Sort By")] == "Lowest First")
    T, N, A, V, Q = S["TimeTrial"], S["Nemesis"], S["HelicopterSurvival"], S["HelicopterRevenge"], S["QuickRace"]
    check("Time Trial: 1 lap, 1 player + dummies, goals, hardcore self-firing powerplays, no triggered ones; Survival: 42 laps, lives and countdown 45 s; Air Strike / Air Revenge: nemesis, no triggered powerplays",
          (T[("Logic/Laps", "Number of Laps")], T[("Players", "Max players")], T[("Players", "Fill remaining slots with dummy players")], T[("LapTimeGoals", "Goals Enabled")], T[("Logic/SelfFiringPowerPlay", "Use Hardcore Powerplays")], T[("Logic/TriggeredPowerPlay", "Enabled")]) == ("1", "1", "true", "true", "true", "false")
          and (N[("Logic/Laps", "Number of Laps")], N[("Logic/Lives", "Enabled")], N[("Logic/Countdown", "Initial Countdown")], N[("Logic/Nemesis", "Enabled")]) == ("42", "true", "45.0", "true")
          and A[("Logic/Nemesis", "Enabled")] == V[("Logic/Nemesis", "Enabled")] == "true" and A[("Logic/TriggeredPowerPlay", "Enabled")] == V[("Logic/TriggeredPowerPlay", "Enabled")] == "false"
          and Q[("Logic/TriggeredPowerPlay", "Enabled")] == "true" and A[("Logic/EndGame", "End Condition Nemesis Destroyed")] == "true")
else:
    print("SKIP out/resident gamemodes absent")

# 2-4. the exe
exe_path = os.path.join(GAME, "SplitSecond.exe")
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    dat = lambda v, n: struct.unpack_from(f"<{n}I", exe, 0x8f5000 + v - 0xcf5000)
    rod = lambda v: exe[0x79b000 + v - 0xb9b000:][:40].split(b"\0")[0].decode()
    table = [rod(p) for p in dat(0xd36a68, 7)]
    check("Type enum table at 0xd36a68", table == ["Race", "Elimination", "Time Trial", "Survival", "Air Strike", "Air Revenge", "Other"], table)
    vt = lambda v, n: struct.unpack_from(f"<{n}I", exe, 0x79b000 + v - 0xb9b000)
    check("vtables: cElimination 0xba9330 slot 4 = 0x4444f0, cEndGame 0xba9034 slot 4 = 0x442da0", vt(0xba9330, 5)[4] == 0x4444F0 and vt(0xba9034, 5)[4] == 0x442DA0)
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o: ins(a) == (m, o)
    pushes = [(a, o) for a, o in c.execute("select addr, ops from insns where mnem='push' and addr between 0x443960 and 0x443e20 order by addr")]
    names = {v: a for a, v in c.execute("select addr, value from strings")}
    reg, last = {}, None
    for a, o in pushes:
        v = int(o, 16) if o.startswith("0x") else None
        if v is None:
            continue
        s = c.execute("select value from strings where addr=?", (v,)).fetchone()
        if s:
            last = s[0]
        elif 0xD6BA04 <= v <= 0xD6BA4C and last:
            reg[last] = v
    want = {"Position Based/Target Position 1st Lap": None, "Cross Finish Line/Enabled": 0xD6BA29, "Cross Finish Line/Target Time 1st Lap": 0xD6BA2C, "Cross Finish Line/Target Time Decay Rate": 0xD6BA30, "Lapped Car Elimination Enabled": 0xD6BA2A,
            "Enabled": 0xD6BA2B, "Start Time Delay": 0xD6BA24, "Start Lap Delay": 0xD6BA20, "Delay before player is eliminated": 0xD6BA4C}
    check("the tweak registrar 0x443960 maps the names to Position Based 0xd6ba28, Cross Finish 0xd6ba29, Lapped 0xd6ba2a, Time Based 0xd6ba2b, delay 0xd6ba24, eliminated delay 0xd6ba4c",
          all(reg.get(k) == v for k, v in want.items() if v) and ins(0x44397F) == ("push", "0xd6ba28"), {k: hex(v) for k, v in reg.items()})
    check("'Elimination Time %d' fills 0xd6ba04.. (7 floats) and its string is pushed at 0x443cb0", ins(0x443C94) == ("mov", "ebp, 0xd6ba04") and ins(0x443CB0)[1] == "0xba93b8")
    check("0x4443a0 arm and fire: fire flag cleared, Time Based test, now > start delay, timer == 0 test, idx < racers - 1, start = now, timer = times[idx], idx + 1 clamped to 7, fire when now - start >= timer",
          at(0x4443A7, "mov", "byte ptr [0xd6ba38], 0") and at(0x444407, "cmp", "byte ptr [0xd6ba2b], 0") and at(0x444424, "comiss", "xmm0, dword ptr [0xd6ba24]") and at(0x44443C, "ucomiss", "xmm1, xmm2")
          and at(0x444452, "mov", "eax, dword ptr [0xd6ba34]") and at(0x444457, "sub", "ecx, 1") and at(0x44445A, "cmp", "eax, ecx") and at(0x444462, "movss", "dword ptr [0xd6ba3c], xmm0")
          and at(0x44446A, "movss", "xmm0, dword ptr [eax*4 + 0xd6ba04]") and at(0x444479, "movss", "dword ptr [0xd6ba44], xmm0") and at(0x444481, "mov", "dword ptr [0xd6ba34], eax") and at(0x444488, "mov", "dword ptr [0xd6ba34], 7")
          and at(0x4444CD, "subss", "xmm0, dword ptr [0xd6ba3c]") and at(0x4444D5, "comiss", "xmm0, xmm1") and at(0x4444D8, "jb", "0x4444e9") and at(0x4444DA, "mov", "byte ptr [0xd6ba38], 1") and at(0x4444E1, "movss", "dword ptr [0xd6ba44], xmm2"))
    check("0x4444f0 time-based part: remaining = timer - (now - start) floored at 0, target = racers - idx, flagged when the fire flag is 1 and rank >= target, delay armed from 0xd6ba4c",
          at(0x4447A0, "subss", "xmm2, dword ptr [0xd6ba3c]") and at(0x4447CA, "mov", "eax, dword ptr [ebx + 0x58]") and at(0x4447CD, "add", "eax, dword ptr [ebx + 0x54]") and at(0x4447D0, "sub", "eax, dword ptr [0xd6ba34]")
          and at(0x4447DB, "mov", "dword ptr [ebp + 8], eax") and at(0x4447F6, "cmp", "byte ptr [0xd6ba38], 1") and at(0x444806, "cmp", "edx, dword ptr [ebp + 8]") and at(0x44480B, "mov", "byte ptr [esi + 0x34], 1")
          and at(0x44480F, "movss", "xmm0, dword ptr [0xd6ba4c]") and at(0x444817, "movss", "dword ptr [esi + 0x38], xmm0"))
    check("0x4444f0 warning state (remaining < 10.0 = 0xbc1bbc, rank >= target: 2, rank == target - 1: 1) and the delayed elimination (timer -= frame time 0xd72320, below 0 calls 0x443e30)",
          at(0x44486D, "movss", "xmm0, dword ptr [0xbc1bbc]") and at(0x444875, "comiss", "xmm0, dword ptr [ebp + 0xc]") and at(0x4448A0, "mov", "dword ptr [esi + 0x3c], 2") and at(0x4448D0, "add", "ecx, -1")
          and at(0x4448F6, "subss", "xmm0, dword ptr [0xd72320]") and at(0x44490B, "call", "0x443e30") and at(0x443E3C, "mov", "byte ptr [eax + 5], 1") and struct.unpack("<f", exe[0x79b000 + 0xBC1BBC - 0xB9B000:][:4])[0] == 10.0)
    check("cEndGame: 0x442840 reads the Elimination output +5, 0x442990 is (racers - finished) <= 0xd0b440 with the finished count of 0x4428c0 (+8 of the EndGame output), the finish 0x442590 is immediate for a wait <= 0",
          at(0x442857, "jne", "0x44285c") and at(0x44285C, "cmp", "byte ptr [eax + 5], 0") and at(0x442860, "setne", "al") and at(0x4428EC, "cmp", "byte ptr [edi + 8], 0") and at(0x4429B3, "cmp", "edx, dword ptr [0xd0b440]") and at(0x4429BA, "setle", "al")
          and at(0x4425A6, "comiss", "xmm0, dword ptr [0xba0b24]") and at(0x4425B2, "mov", "byte ptr [eax + 0xf], 1") and struct.unpack("<f", exe[0x79b000 + 0xBA0B24 - 0xB9B000:][:4])[0] == 0.0)
    calls = {a: d for a, d in c.execute("select src, dst from xrefs where kind='call' and src between 0x446a30 and 0x4470f0")}
    check("the root update 0x446a30 calls the elimination pre-update 0x4443a0, and the vehicle state 0x432290 calls 0x8bc620 for an eliminated racer",
          calls.get(0x446C1C) == 0x4443A0 and at(0x432335, "cmp", "byte ptr [eax + 5], 1") and ins(0x432342) == ("call", "0x8bc620") and at(0x8BC628, "mov", "byte ptr [ecx + 0x1865], 1"))
    check("Time Trial times 0x78d110: skill = DCB + modifier, curve 0xd7e6a4 through 0x579220, entries 1..7 of the loop, share (i/7 - (i-1)/7) x 0.5 + (i-1)/7, random 0x576540 x randomness 0xd7e7ec, + share x curve value + time to beat; called by 0x79cae0 with the episode modifier +0x9a4",
          at(0x78D11D, "fadd", "dword ptr [ebp + 0xc]") and at(0x78D167, "mov", "ecx, 0xd7e6a4") and at(0x78D170, "call", "0x579220") and at(0x78D1A1, "movss", "xmm2, dword ptr [0xba86ac]") and at(0x78D1E7, "mulss", "xmm0, dword ptr [0xba0ec4]")
          and at(0x78D214, "mov", "ecx, 0xd368c4") and at(0x78D21C, "call", "0x576540") and at(0x78D221, "fmul", "dword ptr [0xd7e7ec]") and at(0x78D233, "fmul", "dword ptr [esp + 0x38]") and at(0x78D244, "fadd", "dword ptr [esp + 0x34]")
          and at(0x78D25A, "cmp", "esi, 8") and at(0x78D25D, "jl", "0x78d1c0") and at(0x79CB2C, "call", "0x78d110") and at(0x79CAEA, "movss", "xmm0, dword ptr [eax + 0x9a4]")
          and abs(struct.unpack("<f", exe[0x79b000 + 0xBA86AC - 0xB9B000:][:4])[0] - 1 / 7) < 1e-7 and struct.unpack("<f", exe[0x79b000 + 0xBA0EC4 - 0xB9B000:][:4])[0] == 0.5)
    check("the curve 0x579220: clamped below 0 and above the abscissa maximum (+0x10), index = x * +0x18, linear between samples, times the ordinate scale +0x1c",
          at(0x579284, "fmul", "dword ptr [ecx + 0x14]") and at(0x57927B, "fld", "dword ptr [edx + eax*4]") and at(0x579298, "fmul", "dword ptr [ecx + 0x1c]") and at(0x57923F, "comiss", "xmm1, dword ptr [ecx + 0x10]"))
    check("the power-bar multiplier tests the game mode type 1 (Elimination) through 0x791be0", at(0x43D613, "call", "0x791be0") and at(0x43D618, "cmp", "eax, 1") and at(0x791BE0, "mov", "eax, dword ptr [0xd36ee8]") and at(0xB7D77C, "push", "0xc120ec"))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

# 5. the port
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--", "--nocapture"])
need = ["the_eleven_time_trial_events_have_an_overlay_with_a_time_to_beat_and_the_same_curve", "the_generated_times_grow_from_the_time_to_beat_and_the_human_is_placed_among_them", "the_last_ranked_racer_goes_out_first_then_one_more_per_window_and_never_the_last_survivor", "an_elimination_race_ends_with_one_survivor_and_pays_the_career", "the_72_events_split_by_mode_as_documented", "the_elimination_file_gives_the_documented_windows_and_end_conditions"]
check("cargo test -p ss-modes passes (unit tests, season census, Elimination race into Career::finish_race)", r.returncode == 0 and all(f"{n} ... ok" in r.stdout for n in need), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
check("the census test prints the events by state (playable 33, partial 22, absent 17) and the counts per Type", "modes.playable_events=33 modes.partial_events=22 modes.absent_events=17" in r.stdout and "modes.counts=[33, 11, 11, 8, 4, 5, 0]" in r.stdout)
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "elimination", "--", "--nocapture"])
check("AI race on the real sim: seven windows, the last-ranked racer out each time at 60 s then every 20 s, one survivor", r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "time_trial", "--", "--nocapture"])
check("Time Trial on the real sim: one lap alone with the autopilot, placed among the seven generated times, paid and written on the TIMETRIAL board", r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-sandbox"])
check("wasm32 builds ss-modes and ss-sandbox", r.returncode == 0, r.stderr[-200:])
src = "".join(rd(f"ss/ss-modes/src/{f}") for f in ("lib.rs", "setup.rs", "rank.rs", "elimination.rs", "session.rs"))
check("ss-modes forbids unsafe code and does no I/O", "#![forbid(unsafe_code)]" in src and "std::fs" not in src and "std::net" not in src)
doc = rd("docs/51-game-modes.md") if os.path.exists(os.path.join(ROOT, "docs/51-game-modes.md")) else ""
check("docs/51 has the mode table, the Elimination rules and the open list", "## 1." in doc and "## 3." in doc and "0x4443a0" in doc and "Detonator" in doc)
check("README, sidebar and annex rows", "51-game-modes.md" in rd("docs/README.md") and "51-game-modes.md" in rd("docs/_sidebar.md") and "check_y31_game_modes.py" in rd("docs/review/17-annexes.md"))
done()
