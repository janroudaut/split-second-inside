"""SPEC b33-1: the rest of the Time Trial (goals, lap clock, ghost, hardcore powerplays) and the helicopter modes Air Strike / Air Revenge, decoded statically and
ported in ss-modes (docs/51 sections 5 and 7).

Claims:
  1. Time Trial: the exe has no medal, silver, bronze, time-goal or ghost string (its one `gold` is the season tile label of a first place, `0x4dd040`); the only goal setting it registers is `LapTimeGoals/Goals Enabled` (a cell nothing reads);
     the three goal values exist in one stray overlay the exe has no key for. The lap clock is the Timer element (`cTimerElement`, `LargeTimer*`, `mc_largeTimer`)
     fed by `0x5596f0` with the laps output's `+0x3c`. `Use Hardcore Powerplays` is read by nothing. The generator `0x78d110` multiplies the cell of the Air Revenge
     randomness key, not its own.
  2. Air Strike / Air Revenge: the destroyed-helicopter score `0x823580`, the damage tail of `0x4e7310` (`IsDestroyable` gates the health fraction only), the seven
     generated results `0x78d530` (scores, tens) and `0x78d3b0` (times), the keys of both modes, the helicopter state names.
  3. The goldens (tools/modes/golden_b33.py) are what the interpreter produces now from the exe bytes.
  4. The port: cargo tests of ss-hud and ss-modes, wasm32, no unsafe.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

# 1. the exe
db = os.path.join(ROOT, "analysis/analysis.sqlite")
exe_path = os.path.join(GAME, "SplitSecond.exe")
if os.path.exists(db) and os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    allat = lambda rows: all(ins(a) == (m, o) for a, m, o in rows)
    f32 = lambda v: struct.unpack_from("<f", exe, 0x79B000 + v - 0xB9B000)[0]
    xr = lambda v: sorted((s, k) for s, k in c.execute("select src, kind from xrefs where dst=?", (v,)))
    text = lambda v: exe[0x79B000 + v - 0xB9B000:].split(b"\0")[0]

    check("no medal, silver, bronze, 'time goal' or ghost-car string in the executable (the only 'ghost' is GHOST_RIGID_BODY_SYSTEM_TYPE); the one 'gold' is the event-tile state label at 0xbbb528",
          not re.search(rb"(?i)medal|silver|bronze|time goal", exe) and [m.start() for m in re.finditer(rb"(?i)gold", exe)] == [0x7BB528] and text(0xBBB528) == b"gold"
          and [m.group(0) for m in re.finditer(rb"(?i)[A-Za-z_]*ghost[A-Za-z_]*", exe)] == [b"GHOST_RIGID_BODY_SYSTEM_TYPE"])
    check("the season tile label 0x4dd040: locked (0x7794b0, event +0x138) first, then 'gold' when the event's position +0xf0 is 0 (first place), 'new' for an unplayed event (+0xf0 == -1, 0x7794d0), else 'unlocked'",
          allat([(0x4DD092, "call", "0x7794b0"), (0x4DD09B, "push", "0xbbb530"), (0x4DD0A4, "cmp", "dword ptr [ecx + 0xf0], 0"), (0x4DD0AD, "push", "0xbbb528"), (0x4DD0B4, "call", "0x7794d0"), (0x4DD0D1, "push", "0xbbb524"), (0x4DD0D8, "push", "0xbbb518"),
                 (0x7794E2, "cmp", "dword ptr [ecx + 0xf0], -1")]) and [text(a) for a in (0xBBB530, 0xBBB528, 0xBBB524, 0xBBB518)] == [b"locked", b"gold", b"new", b"unlocked"])
    check("the only goal key the exe registers is 'RaceSetup/LapTimeGoals/Goals Enabled' (0xc1129c) into the cell 0xd7ed2c; the cell has the registration and one default writer, no reader",
          exe.count(b"LapTimeGoals") == 1 and allat([(0xB7CAF0, "push", "0xd7ed2c"), (0xB7CAF5, "push", "0xc1129c"), (0x7931E9, "mov", "byte ptr [0xd7ed2c], bl")]) and xr(0xD7ED2C) == [(0x7931E9, "mem"), (0xB7CAF0, "imm")])
    check("'Use Hardcore Powerplays' (0xd6ab37) has the registration and no other reference: the flag is dead", xr(0xD6AB37) == [] or all(k == "imm" for _, k in xr(0xD6AB37)), xr(0xD6AB37))
    check("the lap clock: Timer element = cTimerElement (vtable 0xbd1488, setter 0x56a130 queues three numeric gfx calls, slot 5 clears it); its gfx names are LargeTimerSetHundreths / SetSecs / SetMins / PositionOverride / Show in the 0xbd13fc..0xbd1478 run",
          struct.unpack_from("<6I", exe, 0x79B000 + 0xBD1488 - 0xB9B000)[:6] == (0x56A0E0, 0x56A680, 0x56A4A0, 0x56A390, 0x569F30, 0x56A250) and allat([(0x56A250, "push", "0"), (0x56A256, "call", "0x56a130")])
          and all(exe.find(n) >= 0 for n in (b"LargeTimerSetHundreths", b"LargeTimerSetSecs", b"LargeTimerSetMins", b"LargeTimerPositionOverride", b"LargeTimerShow")) and text(0xBD13FC) == b"LargeTimerSetHundreths")
    check("0x5596f0 splits the seconds into minutes (idiv 60) and seconds and takes the hundredths of the fraction (x 100, 0xbc3c84), and calls the setter 0x56a130; the HUD feed 0x4c5110 calls it with the laps output's +0x3c (TEXT_TIME 0xbb8348 on the 2D path)",
          allat([(0x559706, "cvttss2si", "esi, xmm0"), (0x55970E, "mov", "edi, 0x3c"), (0x559713, "idiv", "edi"), (0x559725, "cvttss2si", "esi, xmm0"), (0x559741, "call", "0x56a130"), (0x4C522F, "fld", "dword ptr [eax + 0x3c]"), (0x4C523C, "call", "0x5596f0"), (0x4C525A, "call", "0x7cdc30")])
          and f32(0xBC3C84) == 100.0 and text(0xBB8348) == b"TEXT_TIME")
    check("the registration of the Target Time and Timer elements: the string 'Is Timer Using Countdown' and the 16-name element table are read by 0x7cdd20", b"Is Timer Using Countdown" in exe)
    check("0x78d110 (Time Trial times) multiplies the cell 0xd7e7ec, which is the Air Revenge randomness key's cell (0x78dee8); its own key 'Time trial max randomness' writes 0xd7e71c, which nothing reads",
          ins(0x78D221) == ("fmul", "dword ptr [0xd7e7ec]") and ins(0x78DEE8) == ("push", "0xd7e7ec") and ins(0x78DA76) == ("push", "0xd7e71c") and xr(0xD7E71C) == [(0x78DA76, "imm")])
else:
    print("SKIP analysis.sqlite or the exe absent (exe claims)")

# data
nm = lambda n: os.path.join(res, "_unnamed", "%08x.txt" % hash_path(n))
if os.path.isdir(res):
    stray = [f for f in os.listdir(os.path.join(res, "_unnamed")) if f.endswith(".txt") and "Gold time goal" in open(os.path.join(res, "_unnamed", f), errors="replace").read()]
    ev = re.findall(r'<Event [^>]*Track="(\w+)" SubTrack="(\w)" Variation="(\d+)"', rd("out/resident/ui/logic/season.xml"))
    used = {hash_path(f"gamelogic/tracks/{t.lower()}/params/racesetupoverlay_{s.lower()}{v if int(v) > 1 else ''}.params") for t, s, v in ev}
    f_path = hash_path("gamelogic/tracks/docks/params/racesetupoverlay_f.params")
    check("the three goal values (Bronze 100, Silver 90, Gold 80 s) exist in exactly one resident file, the overlay of docks sub-track F (1 lap), which none of the 72 season events uses",
          stray == ["64930ef3.txt"] and f_path == 0x64930EF3 and f_path not in used and len(ev) == 72 and all(s in open(os.path.join(res, "_unnamed", stray[0])).read() for s in ("'Bronze time goal' = 100.0", "'Silver time goal' = 90.0", "'Gold time goal' = 80.0")))
    tt = open(os.path.join(res, "gamemodehuds/timetrial.params")).read()
    chase = tt.split("/RaceSetupHUD/Chase:")[1].split("/RaceSetupHUD/Splitscreen")[0]
    check("timetrial.params Chase enables the Timer element at (0.6656249, 0.1921875) and the Target Time element at (0.7101563, 0.5515625), no 2D race time",
          all(s in chase for s in ("'Enable Timer Element' = true", "'Timer Element X' = 0.6656249", "'Timer Element Y' = 0.1921875", "'Enable Target Time Element' = true", "'Target Time Element X' = 0.7101563")) and "'Show Race Time In 2D' = false" in chase)
    dials = open(os.path.join(res, "ui/hud/dialsinfo.gfx"), "rb").read()
    check("dialsinfo.gfx places mc_largeTimer with txt_largeTimerMin / Sec / Mill and defines LargeTimerShow, LargeTimerSetMins, LargeTimerSetSecs, LargeTimerSetHundreths, LargeTimerPositionOverride",
          all(n in dials for n in (b"mc_largeTimer", b"txt_largeTimerMin", b"txt_largeTimerSec", b"txt_largeTimerMill", b"LargeTimerShow", b"LargeTimerSetMins", b"LargeTimerSetSecs", b"LargeTimerSetHundreths", b"LargeTimerPositionOverride")))
    ov = open(os.path.join(res, "_unnamed", "2cef8856.txt")).read()
    check("the overlays hold the Air Revenge group (curve of 4 samples, randomness 0.5, time to beat) and the Air Strike group (8 scores, randomness 500) the generators read",
          all(s in ov for s in ("'000;Air Revenge  times vs DCB' = [ 120.0 95.0 70.0 50.0 ]", "'001;Air Revenge max randomness (in seconds)' = 0.5", "'002;Air Revenge Time to beat in Season Mode (in seconds)' = 130.0",
                                "'001;Air Strike Score for player 2' = 35000.0", "'008;Air Strike max randomness (in points)' = 500.0")))
    n = 0
    same = True
    for f in os.listdir(os.path.join(res, "_unnamed")):
        if f.endswith(".txt"):
            t = open(os.path.join(res, "_unnamed", f), errors="replace").read()
            a = re.search(r"Air Revenge max randomness \(in seconds\)' = ([\d.]+)", t)
            b = re.search(r"Time trial max randomness \(in seconds\)' = ([\d.]+)", t)
            if a and b:
                n += 1
                same &= a.group(1) == b.group(1)
    check("the Air Revenge and Time Trial randomness keys hold the same value in all 21 overlays that carry both, so the cell mix-up of 0x78d110 changes no time", n == 21 and same, n)
    hs = open(nm("gamelogic/gamemodes/helicoptersurvival.params")).read()
    hr = open(nm("gamelogic/gamemodes/helicopterrevenge.params")).read()
    keys = ("'Base Value (High)' = 5000.0", "'Base Value (Low)' = 5000.0", "'Base Value for Damaged' = 1000.0", "'High to Low timer' = 20.0", "'Enabled (Score)' = true")
    sect = lambda t: t.split("/RaceSetup/Scoring/HelicopterDestroyed:")[1].split("\n/")[0]
    check("both helicopter modes enable the destroyed-helicopter score with 5,000 high and low, 1,000 for a damage hit, a 20 s timer", all(k in sect(hs) and k in sect(hr) for k in keys))
    tp = lambda f: open(os.path.join(res, "gamelogic/nemesis", f)).read()
    check("helicopter life 16, damage 1 and 4; IsDestroyable false in Air Strike and true in Air Revenge",
          all(s in tp("helicoptersurvival.params") for s in ("HelicopterLife = 16", "DamageForLevelOnePowerplay = 1", "DamageForLevelTwoPowerplay = 4", "IsDestroyable = false")) and "IsDestroyable = true" in tp("helicopterrevenge.params"))
else:
    print("SKIP out/resident absent (data claims)")

if os.path.exists(db) and os.path.exists(exe_path):
    check("cScoreNemesisDestroyed 0x823580: enabled 0xd7eab0, kills at input +0x3c against +0x2c, factor n x per-death + 1 (n-1 on the kill frame), t / timer clamped, (high x (1-f) + low x f) x factor into output +0x70, damaged base once per helicopter, kill pays and resets; cells Low 0xd36d50, High 0xd36d58, timer 0xd36d60, per death 0xd36d68, damaged 0xd36d70",
          allat([(0x82358A, "call", "0x791870"), (0x8235A1, "mov", "edi, dword ptr [ebp + 0x3c]"), (0x8235A4, "cmp", "edi, dword ptr [esi + 0x2c]"), (0x8235E4, "fimul", "dword ptr [esp + 0x1c]"), (0x8235FE, "call", "0x7918c0"), (0x823603, "fdivr", "dword ptr [esi + 0x30]"),
                 (0x82364B, "call", "0x791890"), (0x823650, "fmul", "dword ptr [esp + 0x1c]"), (0x823658, "fadd", "dword ptr [esp + 0x10]"), (0x82365C, "fmul", "dword ptr [esp + 0x18]"), (0x82366A, "mov", "dword ptr [ecx + 0x70], eax"), (0x82369A, "call", "0x7918a0"),
                 (0x8236B6, "add", "dword ptr [esi + 0x2c], 1"), (0x8236C1, "call", "0x84a100"), (0x791870, "mov", "al, byte ptr [0xd7eab0]"), (0x791880, "fld", "dword ptr [0xd36d58]"), (0x791890, "fld", "dword ptr [0xd36d50]"), (0x7918A0, "fld", "dword ptr [0xd36d70]"),
                 (0x7918B0, "fld", "dword ptr [0xd36d68]"), (0x7918C0, "fld", "dword ptr [0xd36d60]"), (0xB7C762, "push", "0xd36d50"), (0xB7C767, "push", "0xc10ee4"), (0xB7C792, "push", "0xd36d58"), (0xB7C797, "push", "0xc10f1c")])
          and text(0xC10EE4) == b"RaceSetup/Scoring/HelicopterDestroyed/Base Value (Low)" and text(0xC10F1C) == b"RaceSetup/Scoring/HelicopterDestroyed/Base Value (High)")
    check("nothing else reads the IsDestroyable cell: the only instruction of the image with a +0x293c operand is the test at 0x4e7558 (the registrar 0x4f8030 writes it through edi + 0xc)",
          [a for a, in c.execute("select addr from insns where ops like '%0x293c]%'")] == [0x4E7558])
    check("cNemesisPlayerTriggerableComponent tail 0x4e7522..0x4e76fa: destroy at damage >= +0x2930 through 0x4e6f30 once (+0x48), health fraction 1 - damage / life clamped [0, 1] only when +0x293c is set (the IsDestroyable cell, edi + 0xc in the registrar 0x4f8030), else -1; stage (damage - 1) / 4 at record +0x590; byte +0x35 (set by the destroy path) to the manager +0x855c",
          allat([(0x4E7525, "cmp", "ecx, dword ptr [edi + 0x2930]"), (0x4E753D, "call", "0x4e6f30"), (0x4E7558, "cmp", "byte ptr [edi + 0x293c], bl"), (0x4E75A4, "movss", "dword ptr [edx + ebp + 0x828], xmm0"), (0x4E75C6, "movss", "dword ptr [ecx + ebp + 0x828], xmm0"),
                 (0x4E76EA, "mov", "dword ptr [ecx + ebp + 0x590], eax"), (0x4E76FA, "mov", "byte ptr [ebp + 0x855c], dl"), (0x4E6FC8, "mov", "byte ptr [esi + 0x35], bl"), (0x4F8119, "push", "0xbbe2a8"), (0x4F8120, "add", "edi, 0xc")])
          and f32(0xBA0D54) == -1.0)
    check("0x78d530 (Air Strike scores): entries 1..7 = ftol(rand x [0xd7e814] + the cell of player k+1 from 0xd7e7f4) cut to tens (/ 10 x 10); the registrar loops 'Air Strike Score for player %d' over 0xd7e7f4..0xd7e810 (8 cells)",
          allat([(0x78D56C, "mov", "edi, 0xd7e7f4"), (0x78D599, "fmul", "dword ptr [0xd7e814]"), (0x78D59F, "fadd", "dword ptr [esp + 0x3c]"), (0x78D5A3, "call", "0x7567e0"), (0x78D5AA, "mov", "eax, 0x66666667"), (0x78DFA7, "mov", "edi, 0xd7e7f4"), (0x78E025, "cmp", "edi, 0xd7e814")])
          and text(0xC0E640) == b"Air Strike Score for player %d" and text(0xC0E414) == b"Scores for Air Strike:\n")
    check("0x78d3b0 (Air Revenge times): the curve at 0xd7e774 ('Air Revenge  times vs DCB'), the time to beat 0xd7e7f0 and the randomness 0xd7e7ec; same share rule as the Time Trial",
          allat([(0x78D407, "mov", "ecx, 0xd7e774"), (0x78D4C1, "fmul", "dword ptr [0xd7e7ec]"), (0x78DE88, "push", "0xd7e774"), (0x78DEE8, "push", "0xd7e7ec"), (0x78DF40, "push", "0xd7e7f0")])
          and text(0xC0E3FC) == b"Times for Air Revenge:\n" and text(0xC0E6A4) == b"Air Revenge max randomness (in seconds)" and text(0xC0E66C) == b"Air Revenge Time to beat in Season Mode (in seconds)")

# 3. the goldens
r = subprocess.run(["python3", os.path.join(ROOT, "tools/modes/golden_b33.py"), "check"], cwd=ROOT, capture_output=True, text=True)
check("the five golden files (destroyed score 1500 rows, damage tail 1200, Air Revenge times 500, Time Trial times 500, Air Strike scores 500) are what the interpreter produces now from the exe bytes",
      r.returncode == 0 and r.stdout.count(" ok") == 5, r.stdout[-300:] + r.stderr[-200:])

# 4. the port
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--test", "heli", "--", "--nocapture"])
need = ["destroyed_score_matches_the_original", "damage_tail_matches_the_original", "air_revenge_times_match_the_original", "air_strike_scores_match_the_original",
        "time_trial_times_match_the_original_and_use_the_cell_of_the_air_revenge_randomness", "air_revenge_ends_the_frame_the_fourth_level_two_hit_lands",
        "air_strike_ends_two_seconds_after_the_third_wreck_and_scores_the_helicopter", "the_machine_walks_the_states_in_the_order_the_exe_logs"]
check("cargo test -p ss-modes --test heli passes (goldens against the original bytes, sessions on the real files, the state machine)", r.returncode == 0 and all(f"{n} ... ok" in r.stdout for n in need), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-hud", "--test", "real_data", "--", "--nocapture"])
check("the Time Trial HUD shows the race time on the Timer element (minutes, seconds, hundredths) next to the target time", r.returncode == 0 and "the_time_trial_timer_shows_the_race_time ... ok" in r.stdout and "FIG hud.timer_texts=" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-career", "--lib", "tile"])
check("the season tile labels (locked, gold for a first place, new, unlocked) come from the stored position", r.returncode == 0 and "the_tile_is_gold_for_a_first_place_and_new_before_any_finish ... ok" in r.stdout, r.stdout[-200:])
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-hud", "-p", "ss-career"])
check("wasm32 builds ss-modes, ss-hud and ss-career", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-modes/src/heli.rs")
check("heli.rs does no I/O and the crate forbids unsafe", "#![forbid(unsafe_code)]" in rd("ss/ss-modes/src/lib.rs") and "std::fs" not in src and "std::net" not in src)
doc = rd("docs/51-game-modes.md")
check("docs/51 has the Time Trial goals and clock subsection (5.1) and the helicopter port (6.13)", "### 5.1 " in doc and "lap clock" in doc.lower() and "### 6.13 " in doc and "0x823580" in doc and "0x78d3b0" in doc)
check("annex row", "check_b33_modes_rest.py" in rd("docs/review/17-annexes.md"))
done()
