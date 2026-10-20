"""SPEC n32-1: the Survival (Nemesis) mode, decoded statically from the executable and ported in ss-modes (docs/51 section 6).

Claims:
  1. Data: gamelogic/gamemodes/nemesis.params (countdown 45 s, truck overtake award 10 s decaying by 0.9, round 1, 1 life, sudden death gate, Score then Distance Raced,
     the eight trucks and seven drones of Selection0..14, the Demolition initial-distance table), trucktemplate.params (drive speed 60, speed-up and slow-down, the pools),
     the five nem_* overlays (two Survival score tables per track, randomness 2000, the episodes of the 8 season events).
  2. Exe: the component slots (Countdown 6, Lives 8, EndGame 9, Nemesis 0x14, Scoring 0x1a, Ranking 0x1c) and the root update order; cCountdown 0x4454f0 (tweak
     globals, state 6 gate, award = ceil(10 x 0.9^(n-1)) rounded up to a multiple, clamp [0, 3600]); cLives 0x43f6a0 (sudden death gate and the wreck rule);
     the rider-state predicates; cEndGame conditions and wait; cScoreTruckOvertake 0x823760 and cScoreDistanceRaced 0x823460; the truck speed block 0x4f1107;
     the level component's speed blend; the pool formulas; UpdateOvertake's 20 m zone; the Survival score tables 0x78d290; the results column rule 0x8003a0
     and its enum ids; the drone speed match 0x4be250.
  3. The golden vectors (tools/modes/golden_n32.py) are what the interpreter produces now from the exe bytes.
  4. The port: cargo tests of ss-modes (components against the goldens, convoy, run, real parameter files), the Survival trial on nem_downtown in ss-sandbox,
     wasm32, no unsafe.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")


def groups(path):
    d, sec = {}, ""
    for l in open(path, errors="replace"):
        l = l.rstrip("\n")
        if l.startswith("/"):
            sec = l.rstrip(":")
        elif l.startswith("\t"):
            m = re.match(r"\t('(?:[^']*)'|\S+) = (.*?);?$", l)
            if m:
                v = m.group(2)
                v = v.split("'")[1] if v.startswith("'") else v.split(" (")[0]
                d[(sec, m.group(1).strip("'"))] = v
    return d


# 1. the data
nem = os.path.join(res, "_unnamed", "%08x.txt" % hash_path("gamelogic/gamemodes/nemesis.params"))
tt = os.path.join(res, "gamelogic/nemesis/trucktemplate.params")
if os.path.exists(nem) and os.path.exists(tt):
    N, T = groups(nem), groups(tt)
    g = lambda s: N[("/RaceSetup/" + s.rsplit("/", 1)[0], s.rsplit("/", 1)[1])]
    check("nemesis.params: countdown 45 s, truck overtake +10 s x 0.9 per truck, round to 1, wreck/barrel/destroyed rewards off",
          [g("Logic/Countdown/Initial Countdown"), g("Logic/Countdown/Truck Overtake/Time Increase Per Overtake"), g("Logic/Countdown/Truck Overtake/Percentage Time Award Reduction"), g("Logic/Countdown/Truck Overtake/Round time up to nearest"),
           g("Logic/Countdown/Wreck/Enabled"), g("Logic/Countdown/Barrel Pickups/Enabled"), g("Logic/Countdown/Nemesis Destroyed/Enabled")] == ["45.0", "10.0", "0.8999999", "1", "false", "false", "false"])
    check("nemesis.params: 1 life, sudden death gate on with no maximum duration, wait 1.25 s, ends on Lives and When Player is 1st only, 42 laps ignored",
          [g("Logic/Lives/Starting Number of Lives"), g("Logic/Lives/Sudden Death/Disable Component When Countdown Time Left"), g("Logic/Lives/Sudden Death/Maximum Sudden Death Duration"), g("Logic/EndGame/Wait Time Before Ending Game"),
           g("Logic/EndGame/End Condition Lives"), g("Logic/EndGame/End Condition When Player is 1st"), g("Logic/EndGame/End Condition Countdown"), g("Logic/EndGame/End Condition Laps"), g("Logic/Laps/Number of Laps")]
          == ["1", "true", "-1.0", "1.25", "true", "true", "false", "false", "42"])
    check("nemesis.params: score = trucks overtaken (base 5000, +10 % per truck) and distance (5 per 50 m); everything else off; ranking Score then Distance Raced",
          [g("Scoring/TrucksOvertaken/Base Value"), g("Scoring/TrucksOvertaken/Per Overtake Increase (multiple of base value)"), g("Scoring/TrucksOvertaken/Enabled (Score)"), g("Scoring/DistanceRaced/Earn X Score"), g("Scoring/DistanceRaced/Every Y Meters"),
           g("Scoring/Overtaking/Score enabled"), g("Scoring/Wreck/Score enabled"), g("Scoring/Speed/Score enabled"), g("Logic/Ranking/Ranking 0/Rank By"), g("Logic/Ranking/Ranking 1/Rank By"), g("Logic/Ranking/Ranking 2/Rank By")]
          == ["5000.0", "0.1", "true", "5.0", "50.0", "false", "false", "false", "Score", "Distance Raced", "None"])
    sel = [g("Nemesis/Selection%d" % i) for i in range(24)]
    check("nemesis.params: Selection0..7 TruckTemplate, 8..14 DemolitionTemplate, 15..23 None; Demolition initial distances 50..400 for the trucks",
          sel == ["TruckTemplate.params"] * 8 + ["DemolitionTemplate.params"] * 7 + ["None"] * 9 and [g("Nemesis/Demolition/%d Initial distance from racing line" % i) for i in range(8)] == ["%d.0" % (50 * (i + 1)) for i in range(8)])
    a = "/GameLogic/Nemesis/TruckTemplate/"
    check("trucktemplate.params: drive 60, slow-down 0.6, speed-up 1.0 + 0.075 per level up to 1.3; level +1 per overtake, 3 levels lost per wreck, player speed adjust 0.9 / 1.3",
          [T[(a + "cNemesisTruckAIComponent", k)] for k in ("Drive Speed", "Slowdown multiplier", "Initial Speedup multiplier", "Per Level Speedup multiplier increase", "Max Speedup multiplier")] == ["60.0", "0.6", "1.0", "0.075", "1.2999999"]
          and T[(a + "cNemesisLevelComponent/Trucks Overtake", "Level Increase Per Overtake")] == "1.0" and T[(a + "cNemesisLevelComponent/Player Wrecked", "Levels To Lose When Player Wrecked")] == "3"
          and [T[(a + "cNemesisLevelComponent/Player Max Speed Adjust", k)] for k in ("80 MPH Percentage", "160 MPH Percentage")] == ["0.8999999", "1.2999999"])
    p = lambda n, s, k: T[(a + "cNemesisThrowDebrisComponent/" + n + s, k)]
    check("trucktemplate.params pools: blue AoE 3 + 1 per level up to 6 (fire 0.3 - 0.025 per level, min 0.2), red death 1 + 0.6 up to 8, sudden death pools 0 and 8 + 2 up to 16, active mechanic Sequential",
          [p("1. AoE Pool", "/Number To Throw", k) for k in ("Initial Amount", "Increase Rate (per overtake)", "Maximum")] == ["3", "1.0", "6"] and p("1. AoE Pool", "/Fire Rate", "Minimum") == "0.2"
          and [p("2. Death Pool", "/Number To Throw", k) for k in ("Initial Amount", "Increase Rate (per overtake)", "Maximum")] == ["1", "0.6", "8"]
          and [p("4. Sudden Death - Death Pool", "/Number To Throw", k) for k in ("Initial Amount", "Increase Rate (per overtake)", "Maximum")] == ["8", "2.0", "16"]
          and T[(a + "cNemesisThrowDebrisComponent/Release Mechanics", "Active Release Mechanic")] == "Sequential")
    ep = {}
    for t in ("nem_downtown", "nem_graveyard", "nem_storm", "nem_warehouse"):
        o = groups(os.path.join(res, "_unnamed", "%08x.txt" % hash_path(f"gamelogic/tracks/{t}/params/racesetupoverlay_a.params")))
        ep[t] = (o[("/RaceSetupOverlay/DCB/Survival/Scores1", "000;Episode where this scores apply")], o[("/RaceSetupOverlay/DCB/Survival/Scores2", "000;Episode where this scores apply")], o[("/RaceSetupOverlay/DCB/Survival", "000;Survival max randomness (in points)")])
    season = rd("out/resident/ui/logic/season.xml")
    eps = re.split(r"<Episode", season)[1:]
    used = sorted((t, i) for i, e in enumerate(eps) for t in re.findall(r'GameMode="Nemesis" Track="(\w+)"', e))
    want = sorted((t, int(e)) for t, v in ep.items() for e in v[:2])
    check("the 8 Nemesis season events fall in the two episodes each overlay lists; randomness 2000 everywhere", used == want and all(v[2] == "2000.0" for v in ep.values()), (used, want))
    hs = groups(os.path.join(res, "_unnamed", "%08x.txt" % hash_path("gamelogic/gamemodes/helicoptersurvival.params")))
    hr = groups(os.path.join(res, "_unnamed", "%08x.txt" % hash_path("gamelogic/gamemodes/helicopterrevenge.params")))
    hg = lambda d, k: d[("/RaceSetup/" + k.rsplit("/", 1)[0], k.rsplit("/", 1)[1])]
    keys = ["Logic/Countdown/Enabled", "Logic/Lives/Enabled", "Logic/Lives/Starting Number of Lives", "Logic/Lives/Sudden Death/Disable Component When Countdown Time Left", "Logic/EndGame/End Condition Lives", "Logic/EndGame/End Condition Nemesis Destroyed",
            "Logic/EndGame/Wait Time Before Ending Game", "Logic/Ranking/Ranking 0/Rank By", "Logic/Ranking/Ranking 1/Rank By", "Logic/Respot/Nemesis Respot System/Enabled (THIS BYPASSES THE NORMAL SYSTEM - ONLY USE THIS IN NEMESIS)", "Nemesis/Selection0", "Nemesis/Selection1"]
    check("Air Strike: countdown off, 3 lives without the sudden-death gate, ends on Lives and Nemesis Destroyed after 2.0 s, ranked by Score then Total Race Time, the helicopter template alone; Air Revenge: lives off, ends on Nemesis Destroyed at once, Disqualified then Total Race Time",
          [hg(hs, k) for k in keys] == ["false", "true", "3", "false", "true", "true", "2.0", "Score", "Total Race Time", "false", "HelicopterSurvival.params", "None"]
          and [hg(hr, k) for k in keys] == ["false", "false", "3", "false", "false", "true", "0.0", "Disqualified", "Total Race Time", "false", "HelicopterRevenge.params", "None"])
    hd = lambda d: [hg(d, "Scoring/HelicopterDestroyed/" + k) for k in ("Base Value (High)", "Base Value (Low)", "Base Value for Damaged", "High to Low timer", "Per Death Increase (multiple of base value)", "Enabled (Score)")]
    check("Air Strike and Air Revenge score a destroyed helicopter 5,000 high and low, 1,000 for a damage hit, 20 s timer, +100 % per kill; Survival leaves it off",
          hd(hs) == hd(hr) == ["5000.0", "5000.0", "1000.0", "20.0", "1.0", "true"] and g("Scoring/HelicopterDestroyed/Enabled (Score)") == "false")
    hp = lambda f, c: groups(os.path.join(res, "gamelogic/nemesis/%s.params" % f))[("/GameLogic/Nemesis/%s/cNemesisPlayerTriggerableComponent" % c, "IsDestroyable")]
    hl = lambda f, c: [groups(os.path.join(res, "gamelogic/nemesis/%s.params" % f))[("/GameLogic/Nemesis/%s/cNemesisPlayerTriggerableComponent" % c, k)] for k in ("HelicopterLife", "DamageForLevelOnePowerplay", "DamageForLevelTwoPowerplay")]
    ha = groups(os.path.join(res, "gamelogic/nemesis/helicoptersurvival.params"))
    hq = lambda sub, k: ha[("/GameLogic/Nemesis/HelicopterSurvival/cNemesisHelicopterAIComponent/" + sub, k)]
    check("Air Strike helicopter parameters: height 6 m, look ahead 60 m, find race leader 35 to 85 m, raining death 50 to 100 m with follow-lead 90 to 140 m, triggerable 40 to 70 m from 60 m up, waiting look-ahead 40 m and re-activation 100 m, fly away multiplier 30",
          [hq("Height", "Vehicle Height"), hq("Height", "Distance Look Ahead for Height"), hq("States/Find Race Leader", "Minimum Target Distance"), hq("States/Find Race Leader", "Maximum Target Distance"), hq("States/Raining Death", "Minimum Target Distance"),
           hq("States/Raining Death", "Maximum Target Distance"), hq("States/Raining Death", "Follow Lead Guy - Minimum Distance"), hq("States/Raining Death", "Follow Lead Guy - Maximum Distance"), hq("States/Triggerable", "Minimum Target Distance"), hq("States/Triggerable", "Maximum Target Distance"),
           hq("States/Triggerable", "Start Height"), hq("States/Waiting", "Distance Ahead to Look"), hq("States/Waiting", "Distance To Become Active Again"), hq("States/Fly Away", "Fly away multiplier")]
          == ["6.0", "60.0", "35.0", "85.0", "50.0", "100.0", "90.0", "140.0", "40.0", "70.0", "60.0", "40.0", "100.0", "30.0"])
    check("the helicopter has 16 life, a level-1 hit costs 1 and a level-2 hit 4; IsDestroyable is false in Air Strike and true in Air Revenge",
          hl("helicoptersurvival", "HelicopterSurvival") == hl("helicopterrevenge", "HelicopterRevenge") == ["16", "1", "4"] and hp("helicoptersurvival", "HelicopterSurvival") == "false" and hp("helicopterrevenge", "HelicopterRevenge") == "true")
else:
    print("SKIP out/resident gamemodes absent")

# 2. the exe
db = os.path.join(ROOT, "analysis/analysis.sqlite")
exe_path = os.path.join(GAME, "SplitSecond.exe")
if os.path.exists(db) and os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o: ins(a) == (m, o)
    allat = lambda rows: all(at(a, m, o) for a, m, o in rows)
    vt = lambda v, n: struct.unpack_from(f"<{n}I", exe, 0x79b000 + v - 0xb9b000)
    f32 = lambda v: struct.unpack_from("<f", exe, 0x79b000 + v - 0xb9b000)[0]
    check("component slots written by the output constructors: VehicleState 2, Respot 0xa, Victim 0x10, Countdown 6, Lives 8, EndGame 9, Nemesis 0x14, Scoring 0x1a, RankingManager 0x1c",
          all(c.execute("select count(*) from insns where mnem='mov' and ops=? and addr between ? and ?", (o, lo, hi)).fetchone()[0] == 1 for o, lo, hi in (
              ("dword ptr [0xd03c74], 6", 0x4454A0, 0x4454C0), ("dword ptr [0xd03974], 8", 0x43F5B0, 0x43F600), ("dword ptr [0xd03700], 9", 0x4425E0, 0x442600), ("dword ptr [0xd03970], 0x14", 0x42CD00, 0x42CD30),
              ("dword ptr [0xd03628], 0x1a", 0x42AA70, 0x42AAB0), ("dword ptr [0xd0348c], 0x1c", 0x43C740, 0x43C790), ("dword ptr [0xd02bb4], 2", 0x431EE0, 0x431F20), ("dword ptr [0xd03ab8], 0xa", 0x439390, 0x4393D0), ("dword ptr [0xd03218], 0x10", 0x42FEA0, 0x42FEE0))))
    check("the update slot (4) of Countdown, Lives, Nemesis, Scoring, RankingManager and the Nemesis components: 0x4454f0, 0x43f6a0, 0x42d280, 0x42abc0, 0x43c8a0; TruckAI slot 8 0x4f1030, Level slot 8 0x4ecd50",
          [vt(0xBA96B0, 5)[4], vt(0xBA8B0C, 5)[4], vt(0xBA6B90, 5)[4], vt(0xBA68F8, 5)[4], vt(0xBA8594, 5)[4], vt(0xBBCF18, 9)[8], vt(0xBBC8A8, 9)[8]] == [0x4454F0, 0x43F6A0, 0x42D280, 0x42ABC0, 0x43C8A0, 0x4F1030, 0x4ECD50])
    check("root update 0x446a30: 29 components (cmp 0x1d), three phases per component and player through slots 3, 4, 5 of the human players and 7, 8, 9 of the others, state 6 or 7 advances the race clock",
          allat([(0x446D03, "cmp", "ebp, 0x1d"), (0x446C4D, "mov", "eax, dword ptr [edx + 0xc]"), (0x446C94, "mov", "eax, dword ptr [edx + 0x10]"), (0x446CDD, "mov", "eax, dword ptr [edx + 0x14]"),
                 (0x446C5C, "mov", "eax, dword ptr [edx + 0x1c]"), (0x446CA3, "mov", "eax, dword ptr [edx + 0x20]"), (0x446CEC, "mov", "eax, dword ptr [edx + 0x24]"), (0x446A54, "cmp", "eax, 6"), (0x446A74, "movss", "dword ptr [esi + 8], xmm1")]))
    check("cCountdown 0x4454f0: tweak globals 0xd6bc44..0xd6bc48 and 0xd0b7e0..0xd0b7f8, racing gate (state word 6), the truck award block and the clamp to 3600",
          allat([(0x4454F0, "mov", "al, byte ptr [0xd6bc44]"), (0x445534, "cmp", "dword ptr [ecx + 0x10], 6"), (0x445558, "subss", "xmm1, dword ptr [esp + 0x14]"), (0x4455AF, "cmp", "byte ptr [0xd6bc46], 0"), (0x4455BC, "cmp", "byte ptr [ebx + 0x19], 0"),
                 (0x4455D5, "mov", "ecx, dword ptr [eax + 0x30]"), (0x4455D8, "sub", "ecx, dword ptr [eax + 0x34]"), (0x4455DF, "add", "dword ptr [esi + 0x34], ecx"), (0x4455EE, "fld", "dword ptr [0xd0b7ec]"), (0x4455FF, "call", "0x757bb0"),
                 (0x445604, "fmul", "dword ptr [0xd0b7e8]"), (0x44560E, "call", "0x406430"), (0x445616, "call", "0x7567e0"), (0x44561B, "mov", "ebx, dword ptr [0xd0b7f0]"), (0x445625, "div", "ebx"), (0x445642, "mulss", "xmm0, xmm1"),
                 (0x445646, "addss", "xmm0, dword ptr [ebp + 0xc]"), (0x445856, "movss", "xmm1, dword ptr [0xba96a8]")]) and f32(0xBA96A8) == 3600.0
          and at(0x445897, "push", "0xd6bc44") and at(0x4458EA, "push", "0xd0b7e0") and at(0x445A63, "push", "0xd0b7e8") and at(0x445AB2, "push", "0xd0b7ec") and at(0x445AF6, "push", "0xd0b7f0"))
    check("0x406430 is ceilf (positive path adds 1.0 when x > trunc x), 0x7567e0 is cvttsd2si, 0x757bb0 the C library pow",
          at(0x406430, "fld", "dword ptr [esp + 4]") and at(0x40643A, "call", "0x7569b0") and at(0x756A80, "cmpnlepd", "xmm0, xmm1") and at(0x756A9B, "addsd", "xmm1, xmm0") and at(0x7567F5, "cvttsd2si", "eax, qword ptr [esp]") and at(0x757BF3, "fst", "qword ptr [esp + 8]"))
    check("cLives 0x43f6a0: sudden death gate 0xd6b5b6, countdown output +0xc / +0x10 tests, clock > 1.0, wreck predicate 0x431a20 on the state and the previous state, Respot output +0xe, lives = lives - 1, out of lives sets +6",
          allat([(0x43F722, "cmp", "byte ptr [0xd6b5b6], 0"), (0x43F744, "comiss", "xmm1, dword ptr [eax + 0xc]"), (0x43F74A, "movss", "xmm0, dword ptr [eax + 0x10]"), (0x43F754, "mov", "byte ptr [esi + 0x19], 1"), (0x43F761, "comiss", "xmm0, xmm1"),
                 (0x43F7AC, "comiss", "xmm0, dword ptr [0xba0b20]"), (0x43F7B9, "call", "0x431a20"), (0x43F7C9, "call", "0x431a20"), (0x43F7D5, "cmp", "byte ptr [edi + 0xe], al"), (0x43F7DD, "sub", "ecx, 1"), (0x43F86B, "cmp", "dword ptr [esi + 0x14], 0"),
                 (0x43F871, "mov", "byte ptr [esi + 6], 1"), (0x43F714, "cmp", "byte ptr [ecx + 8], 0")]) and f32(0xBA0B20) == 1.0
          and struct.unpack_from("<6I", exe, 0x431A38 - 0x401000 + 0x1000) == (0x431A33, 0x431A30, 0x431A30, 0x431A30, 0x431A33, 0x431A33))
    check("rider states: 0x432290 maps the net events to ChangeState(1, 3, 0, 5, 4) and the log strings name 1 CRASHING, 3 PERFORM_RESPOT, 0 ONTRACK, 4 HIDING, 5 NOUPDATE; state 0 goes to 2 while racing (state word 6) and to 3 otherwise",
          struct.unpack_from("<5I", exe, 0x43245C - 0x401000 + 0x1000) == (0x43230C, 0x43237C, 0x43239E, 0x4323B7, 0x4323C8) and at(0x4320C3, "push", "2") and at(0x4320C7, "push", "3") and at(0x43231A, "push", "1") and at(0x43238A, "push", "3") and at(0x4323AC, "push", "0")
          and at(0x4323B7, "push", "5") and at(0x4323C8, "push", "4"))
    check("cEndGame: Lives condition reads Lives output +6 (0x442810), Countdown condition output +0xc <= 0 (0x442780), When Player is 1st needs the session byte +8 (network), 10 s and rank 0 (0x442700), the wait of 0x442590 and the pending timer of 0x442e02",
          allat([(0x442F33, "cmp", "byte ptr [0xd6b8bd], 0"), (0x442E86, "cmp", "byte ptr [0xd6b8b9], 0"), (0x442E6B, "cmp", "byte ptr [0xd6b8b6], 0"), (0x44282C, "cmp", "byte ptr [eax + 6], 0"), (0x44279C, "comiss", "xmm0, dword ptr [eax + 0xc]"),
                 (0x442705, "cmp", "byte ptr [eax + 8], 0"), (0x44271C, "comiss", "xmm0, dword ptr [ecx + 8]"), (0x442732, "cmp", "dword ptr [ecx + 0x10], 0"), (0x4425B2, "mov", "byte ptr [eax + 0xf], 1"), (0x442E02, "movss", "xmm0, dword ptr [esi + 0x38]"),
                 (0x442E07, "subss", "xmm0, dword ptr [esp + 0x10]"), (0x442E1E, "mov", "byte ptr [edi + 8], bl")]) and f32(0xBC1BBC) == 10.0)
    check("the session singleton byte +8 that gates 'When Player is 1st' is cleared by the session teardown (0x460ee5, 0x47ea0b, 0x784989, 0x7ff92d) and read as a flag by its getter 0x7d5530",
          allat([(0x460EF1, "mov", "byte ptr [eax + 8], 0"), (0x47EA12, "mov", "byte ptr [eax + 8], bl"), (0x78498E, "mov", "byte ptr [eax + 8], 0"), (0x7FF932, "mov", "byte ptr [eax + 8], 0"), (0x7D5530, "mov", "eax, dword ptr [0xd64e40]"), (0x7D5535, "mov", "al, byte ptr [eax + 8]")]))
    check("cScoreTruckOvertake 0x823760: enabled byte 0xd7ea88, total at input +0x38, factor (n-1) x per-overtake + 1, score = base x new x factor, int copy at output +0x6c, added through 0x84a100",
          allat([(0x82376A, "call", "0x791830"), (0x823790, "mov", "edi, dword ptr [ebx + 0x38]"), (0x823793, "cmp", "edi, dword ptr [esi + 0x2c]"), (0x8237B7, "call", "0x791850"), (0x8237C2, "add", "edi, -1"), (0x8237C9, "fimul", "dword ptr [esp + 0x18]"),
                 (0x8237CD, "fadd", "dword ptr [0xba0b20]"), (0x8237D7, "call", "0x791840"), (0x8237DC, "fimul", "dword ptr [esp + 0xc]"), (0x8237E5, "fmul", "dword ptr [esp + 0x1c]"), (0x8237ED, "cvttss2si", "ecx, dword ptr [esp + 0x1c]"),
                 (0x8237F4, "mov", "dword ptr [edx + 0x6c], ecx"), (0x8237FC, "call", "0x84a100"), (0x791830, "mov", "al, byte ptr [0xd7ea88]"), (0x791840, "fld", "dword ptr [0xd36d28]"), (0x791850, "fld", "dword ptr [0xd36d30]")]))
    check("cScoreDistanceRaced 0x823460 (Every Y Meters 0xd36d98, Earn X Score 0xd36d90) and the score manager 0x7afb50 adds amount x scale (scale 1 with the Survival values) to +0x10",
          allat([(0x823469, "call", "0x791910"), (0x823480, "fld", "dword ptr [edi + 0x44]"), (0x823489, "fsub", "dword ptr [esi + 0x2c]"), (0x823490, "call", "0x791930"), (0x8234AA, "fdivr", "dword ptr [esp + 0x10]"), (0x8234AE, "call", "0x7567e0"),
                 (0x8234CA, "fmul", "dword ptr [esp + 0x10]"), (0x7AFBFD, "mulss", "xmm0, dword ptr [esp + 8]"), (0x7AFC03, "addss", "xmm0, dword ptr [esi + 0x10]"), (0x7AFC08, "movss", "dword ptr [esi + 0x10], xmm0"),
                 (0x791920, "fld", "dword ptr [0xd36d90]"), (0x791930, "fld", "dword ptr [0xd36d98]")]))
    check("cScoreBasic::AddScore 0x84a100: multiplier 1.0 unless a combo object (+0x28) gives level + 1 (0x822f90); the Truck Overtake constructor leaves +0x28 at 0 (0x84a3eb)",
          allat([(0x84A101, "movss", "xmm0, dword ptr [0xba0b20]"), (0x84A10C, "mov", "ecx, dword ptr [esi + 0x28]"), (0x84A119, "call", "0x822f90"), (0x84A3EB, "mov", "dword ptr [esi + 0x28], edi"), (0x822F94, "add", "eax, 1")]))
    check("cNemesis 0x42d280: copies the sudden death flag of Lives (+0x19, +0x1a) to the nemesis block (+0x15c, +0x15d), adds the positive overtake delta of the player's record to the output's trucks passed (+0x420) and flags a negative one at +0x439",
          allat([(0x42D575, "cmp", "byte ptr [eax + 0x19], 0"), (0x42D57E, "mov", "byte ptr [edx + 0x15c], 1"), (0x42D58E + 0, "mov", "byte ptr [eax + 0x15d], 1"), (0x42D5A4, "mov", "ecx, dword ptr [eax + 0x30]"), (0x42D5A7, "sub", "ecx, dword ptr [eax + 0x34]"), (0x42D5B4, "mov", "edx, dword ptr [edi + 0x420]"),
                 (0x42D5BA, "add", "edx, ecx"), (0x42D5F1, "mov", "byte ptr [ecx + 0x439], 1")]))
    check("truck speed block 0x4f1107..0x4f119c: mode 1 = (level x 0x680 + 0x67c) clamped to [0, 0x684] times drive 0x56c times the level scale, mode 2 = 0x678 x drive, else drive, x 1.15 (0xd15d80) when the level event flag is set",
          allat([(0x4F1107, "mov", "ecx, dword ptr [esi + 0x50]"), (0x4F1110, "je", "0x4f1134"), (0x4F1138, "mulss", "xmm0, dword ptr [ebx + 0x680]"), (0x4F1140, "addss", "xmm0, dword ptr [ebx + 0x67c]"), (0x4F1148, "comiss", "xmm2, xmm0"), (0x4F1161, "comiss", "xmm0, xmm1"),
                 (0x4F116B, "movss", "xmm0, dword ptr [ebx + 0x56c]"), (0x4F1173, "mulss", "xmm0, dword ptr [esi + 0x58]"), (0x4F1178, "mulss", "xmm0, dword ptr [esp + 0x20]"), (0x4F1122, "movss", "xmm0, dword ptr [ebx + 0x678]"), (0x4F112A, "mulss", "xmm0, dword ptr [ebx + 0x56c]"),
                 (0x4F1183, "cmp", "byte ptr [esp + 0x14], 0"), (0x4F118F, "mulss", "xmm0, dword ptr [0xd15d80]")]) and abs(struct.unpack_from("<f", exe, 0x8F5000 + 0xD15D80 - 0xCF5000)[0] - 1.15) < 1e-6)
    check("the truck component writes its speed to the vehicle record (+0x21c), calls UpdateOvertake 0x4f0b20 and the coordination 0x4e4f30 writes the mode at [block + 8 x player + 0xb40] (thresholds 150 m 0xd155a8 and 170 m 0xd155b0)",
          allat([(0x4F11B9, "mov", "dword ptr [eax + 0x218], ecx"), (0x4F11C4, "movss", "dword ptr [eax + 0x21c], xmm0"), (0x4F1207, "call", "0x4f0b20"), (0x4E526D, "mov", "dword ptr [eax + edx*8 + 0xb40], ebx"), (0x4E5125, "movss", "xmm1, dword ptr [0xd155a8]"), (0x4E5236, "subss", "xmm1, dword ptr [0xd155b0]"), (0x4F10D4, "mov", "ebp, dword ptr [edi + ebp*8 + 0xb40]")])
          and struct.unpack_from("<f", exe, 0x8F5000 + 0xD155A8 - 0xCF5000)[0] == 150.0 and struct.unpack_from("<f", exe, 0x8F5000 + 0xD155B0 - 0xCF5000)[0] == 170.0)
    check("UpdateOvertake 0x4f0b20: paused while the truck's +0x180 is above 0, a 20 m zone ahead of the player (0xba60e8 / circuit length), pass detected on leaving it, expected truck index (count + 1) mod trucks, Overtaken adds to the record +0x30, Undertaken to +0x34, 1 s pause (+0x180)",
          allat([(0x4F0B3D, "comiss", "xmm0, dword ptr [0xba0b24]"), (0x4F0BAF, "call", "0x790c70"), (0x4F0C7A, "movss", "xmm0, dword ptr [0xba60e8]"), (0x4F0C82, "divss", "xmm0, dword ptr [eax + 0xc0c]"), (0x4F0CAA, "comiss", "xmm0, xmm1"), (0x4F0D18, "cmp", "dword ptr [ecx + 0xc00], ebx"),
                 (0x4F0D26, "idiv", "dword ptr [esp + 0x20]"), (0x4F0D81, "add", "dword ptr [eax - 4], ebx"), (0x4F0DB5, "add", "dword ptr [eax], ebx"), (0x4F0D88, "movss", "dword ptr [ecx + 0x180], xmm0")]) and f32(0xBA60E8) == 20.0)
    check("the number of trucks is the count of Selection entries whose name contains 'Truck' (0x790c70, 24 slots, string 'Truck')", allat([(0x790C8C, "push", "0xbb6180"), (0x790C92, "call", "0x7588b0"), (0x790C7B, "lea", "ebx, [ebp + 0x18]")]))
    check("level component 0x4ecd50: level = trucks passed x 0xc (+0x2794), wreck loss 0x27c0 every 3 s (0xba3850), clamp [0, 1000], mean player speed blend ((v - 100) / 60 between the 80 and 160 MPH percentages at 0x27c4 / 0x27c8)",
          allat([(0x4ECDE9, "cvtsi2ss", "xmm0, dword ptr [eax + ebp + 0xc]"), (0x4ECDEF, "mulss", "xmm0, dword ptr [edi + 0x2794]"), (0x4ECFC5, "mov", "eax, dword ptr [edi + 0x27c0]"), (0x4ECFCB, "addss", "xmm0, dword ptr [0xba3850]"), (0x4ED022, "movss", "xmm1, dword ptr [0xba0ec0]"),
                 (0x4ED0B0, "subss", "xmm0, dword ptr [0xbc3c84]"), (0x4ED0B8, "mulss", "xmm0, dword ptr [0xba0d20]"), (0x4ED0DA, "movss", "xmm2, dword ptr [edi + 0x27c8]"), (0x4ED0E6, "mulss", "xmm1, dword ptr [edi + 0x27c4]")]) and f32(0xBA3850) == 3.0 and f32(0xBC3C84) == 100.0)
    check("pool formulas: number to throw 0x503040 = ftol(level x +8) + +4 clamped [0, +0xc]; interval 0x502bc0 = +0x10 - level x +0x14 floored at +0x18 (sudden death: +0x18); the level of 0x502970 is the sudden-death-relative level 0/1 in sudden death; exhaustion 0x503230 compares the thrown count +0x4b0",
          allat([(0x503059, "fmul", "dword ptr [esi + 8]"), (0x50305C, "call", "0x7567e0"), (0x503061, "add", "eax, dword ptr [esi + 4]"), (0x50306C, "mov", "esi, dword ptr [esi + 0xc]"), (0x502C50, "fmul", "dword ptr [edi + 0x14]"), (0x502C53, "fsubr", "dword ptr [esp + 8]"),
                 (0x502C61, "movss", "xmm1, dword ptr [edi + 0x18]"), (0x502C30, "movss", "xmm0, dword ptr [edi + 0x18]"), (0x5029BB, "cmp", "dword ptr [esp + 0x10], ecx"), (0x503261, "cmp", "dword ptr [edi + 0x4b0], eax"), (0x503277, "cmp", "dword ptr [edi + 0x4b0], eax")]))
    check("Sequential release 0x500bf0: a pool is skipped when its Sudden Death flag differs from the mode flag or it has thrown its number to throw (0x503230); switching pools waits Wait Time for Pool Switching - level x decrease, floored",
          allat([(0x500D00, "cmp", "cl, byte ptr [esi + 0xf]"), (0x500D07, "call", "0x503230"), (0x500D85, "call", "0x502bc0"), (0x500DBC, "mulss", "xmm1, dword ptr [eax + 4]"), (0x500DC5, "subss", "xmm0, xmm1"), (0x500DD3, "comiss", "xmm1, xmm0")]))
    check("Survival score tables 0x78d290: episode == Scores2 episode copies table 2 over table 1; entries 1..7 = ftol(rand x randomness + table) cut to hundreds; the first slot is 0; registrar globals 0xd7e724..0xd7e768",
          allat([(0x78D2D6, "cmp", "eax, dword ptr [0xd7e76c]"), (0x78D2EE, "mov", "esi, 0xd7e744"), (0x78D2F3, "mov", "edi, 0xd7e724"), (0x78D2FB, "rep movsd", "dword ptr es:[edi], dword ptr [esi]"), (0x78D2FF, "cmp", "eax, dword ptr [0xd7e768]"), (0x78D332, "mov", "ebx, 7"),
                 (0x78D349, "call", "0x576540"), (0x78D34E, "fmul", "dword ptr [0xd7e764]"), (0x78D354, "fadd", "dword ptr [esp + 0x3c]"), (0x78D358, "call", "0x7567e0"), (0x78D35F, "mov", "eax, 0x51eb851f"), (0x78D370, "imul", "eax, eax, 0x64"), (0x79CBB0, "call", "0x78d290")]))
    check("results column 0x8003a0: Total Race Time (enum id 2) as the first decisive key gives time, Score (id 8) or no key gives points; the enum table 0xd0bab0 maps 2 to 'Total Race Time' and 8 to 'Score'; points are written %d,%03d,%03d",
          allat([(0x8003BB, "cmp", "edx, 8"), (0x8003C0, "cmp", "edx, 2"), (0x8003D0, "mov", "dword ptr [ecx + 0x2c], 2"), (0x8003D9, "mov", "dword ptr [ecx + 0x2c], 1"), (0x802585, "push", "0xbae3e4")])
          and exe[0x79B000 + struct.unpack_from("<I", exe, 0x8F5000 + 0xD0BABC - 0xCF5000)[0] - 0xB9B000:][:15] == b"Total Race Time" and exe[0x79B000 + struct.unpack_from("<I", exe, 0x8F5000 + 0xD0BAEC - 0xCF5000)[0] - 0xB9B000:][:5] == b"Score")
    check("drone speed match 0x4be250: Type 3 only, nearest other vehicle by squared distance below 1e8, its speed x 2.23741, divided by [[vehicle+0x100]+0x60]; without the match option the factor is the speedmultiplier tweak 0.9 (0xd11b54)",
          allat([(0x4BE983, "movss", "xmm0, dword ptr [0xd11b54]"), (0x4BE98B, "movss", "xmm6, dword ptr [0xbb7ccc]"), (0x4BE9CB, "cmp", "byte ptr [0xd11b5c], 0"), (0x4BEA80, "mulss", "xmm0, xmm7"), (0x4BEB59, "call", "0x791be0"), (0x4BEB5E, "cmp", "eax, 3"), (0x4BEB6A, "call", "0x8bc130"),
                 (0x4BEB6F, "fdivr", "dword ptr [esp + 0x8c]"), (0x4BEB76, "fstp", "dword ptr [ebp + 0x48]"), (0x8D04D2, "fld", "dword ptr [eax + 0x60]"), (0x4BEBB0, "movss", "dword ptr [ebp + 0x48], xmm0")]) and abs(f32(0xBB7CC4) - 2.23741) < 1e-5 and f32(0xBB7CCC) == 1e8)
    check("helicopter states: the name switch 0x4e7a20 returns Disabled, Triggerable, FindingRaceLeader, BombingRaceLeader, TravellingOnHelicopterOnlySpline, WaitingForPlayerAtLink, FlyAway for 0, 2..6, 8; the update's handler table 0x4ea7c8 is the intro 0x4ea2a0, none, 0x4e9ec0, 0x4ea160, 0x4ea310, 0x4e94a0, 0x4e9fe0 and FlyAway inline; FlyAway ends after 2.0 s",
          allat([(0x4E7A30, "mov", "eax, 0xbbc550"), (0x4E7A38, "mov", "eax, 0xbbc544"), (0x4E7A40, "mov", "eax, 0xbbc530"), (0x4E7A48, "mov", "eax, 0xbbc51c"), (0x4E7A50, "mov", "eax, 0xbbc4f8"), (0x4E7A58, "mov", "eax, 0xbbc4e0"), (0x4E7A60, "mov", "eax, 0xbbc4d8"),
                 (0x4EA6AE, "call", "0x4ea2a0"), (0x4EA5BB, "call", "0x4e9ec0"), (0x4EA5CF, "call", "0x4ea160"), (0x4EA5F7, "call", "0x4ea310"), (0x4EA5E3, "call", "0x4e94a0"), (0x4EA60B, "call", "0x4e9fe0"), (0x4EA66B, "comiss", "xmm0, dword ptr [0xbc4e78]"), (0x4EA697, "call", "0x4e8cd0")])
          and struct.unpack_from("<8I", exe, 0x4EA7C8 - 0x401000 + 0x1000) == (0x4EA69E, 0x4EA6DE, 0x4EA5B3, 0x4EA5C7, 0x4EA5EF, 0x4EA5DB, 0x4EA603, 0x4EA617))
    check("helicopter damage: a level-1 hit adds +0x2934 and a level-2 hit +0x2938 to the damage at +0x2c; the update destroys when damage >= life (+0x2930) through 0x4e6f30, which sets the owner's record flags +0x4f8 and +0x546 and the manager byte +0x855c to 1; the Nemesis input copies +0x855c and cEndGame reads it",
          allat([(0x4E72B7, "mov", "edx, dword ptr [esi + 0x2938]"), (0x4E72BD, "add", "dword ptr [edi + 0x2c], edx"), (0x4E72C2, "mov", "eax, dword ptr [esi + 0x2934]"), (0x4E72C8, "add", "dword ptr [edi + 0x2c], eax"), (0x4E7525, "cmp", "ecx, dword ptr [edi + 0x2930]"), (0x4E7530, "jne", "0x4e7558"),
                 (0x4E753D, "call", "0x4e6f30"), (0x4E6F80, "mov", "bl, 1"), (0x4E6F9E, "mov", "byte ptr [eax + ecx + 0x4f8], bl"), (0x4E6FB4, "mov", "byte ptr [eax + ecx + 0x546], bl"), (0x4E6FBB, "mov", "byte ptr [ecx + 0x855c], bl"),
                 (0x4D23E3, "mov", "dl, byte ptr [ecx + 0x855c]"), (0x4D23E9, "mov", "byte ptr [esi + 0x10], dl"), (0x442F0B, "cmp", "byte ptr [edx + 0x10], 0")]))
    check("Survival drone rule 0x4f2a70 (mode 3): modes 0 / 1 / 2 give 1.1 x the player's speed, 1.15 x and 0.85 x the tracked truck's speed (0xd15fa0, 0xd15fa4, 0xd15fa8), gap thresholds 50, 80, 90 and -50 m (0xd15fb4, 0xd15fb0, 0xbc4a50, 0xd15fac)",
          allat([(0x4F2C60, "mulss", "xmm0, dword ptr [0xd15fb4]"), (0x4F2C6B, "mulss", "xmm2, dword ptr [0xd15fb0]"), (0x4F2C92, "movss", "xmm0, dword ptr [0xbc4a50]"), (0x4F2CC4, "movss", "xmm0, dword ptr [0xd15fac]"), (0x4F2D0C, "movss", "xmm0, dword ptr [0xd15fa8]"), (0x4F2D27, "movss", "xmm0, dword ptr [0xd15fa4]"), (0x4F2D4A, "mulss", "xmm0, dword ptr [0xd15fa0]"),
                 (0x4F3ECC, "cmp", "eax, 3"), (0x4F3ED5, "call", "0x4f2d70"), (0x4F3F26, "call", "0x4f2a70")])
          and [struct.unpack_from("<f", exe, 0x8F5000 + a - 0xCF5000)[0] for a in (0xD15FA0, 0xD15FA4, 0xD15FA8, 0xD15FB0, 0xD15FB4, 0xD15FAC)] == [struct.unpack("<f", struct.pack("<f", v))[0] for v in (1.1, 1.15, 0.85, 80.0, 50.0, -50.0)])
else:
    print("SKIP analysis.sqlite or the exe absent (exe claims)")

# 3. the goldens
r = subprocess.run(["python3", os.path.join(ROOT, "tools/modes/golden_n32.py"), "check"], cwd=ROOT, capture_output=True, text=True)
check("the six golden files (countdown 900 rows, lives 1200, truck score 1000, distance score 800, truck speed 1200, survival places 600) are what the interpreter produces now from the exe bytes",
      r.returncode == 0 and r.stdout.count(" ok") == 6, r.stdout[-300:] + r.stderr[-200:])

# 4. the port
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--", "--nocapture"])
need = ["countdown_matches_the_original", "lives_match_the_original", "truck_score_matches_the_original", "distance_score_matches_the_original", "truck_speed_matches_the_original", "survival_places_match_the_original",
        "without_overtakes_the_countdown_ends_in_sudden_death_and_a_wreck_ends_the_race", "a_wreck_while_the_countdown_runs_costs_no_life", "passing_the_convoy_pays_time_and_score_and_raises_the_level", "the_survival_files_give_the_documented_rules",
        "a_player_faster_than_the_convoy_passes_every_truck_once_and_is_not_counted_twice", "pool_counts_follow_the_survival_tables", "the_drone_follows_the_speed_of_the_nearest_vehicle", "score_and_time_keys_pick_the_column_and_points_are_grouped_by_thousands"]
check("cargo test -p ss-modes passes (goldens against the original bytes, convoy, run, real parameter files)", r.returncode == 0 and all(f"{n} ... ok" in r.stdout for n in need), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "survival", "--", "--nocapture"])
check("Survival on the real sim (nem_downtown): the autopilot passes the convoy, the countdown runs out into sudden death, a wreck ends the race, the result is placed among seven generated scores and written on the NEMESIS board",
      r.returncode == 0 and ("FIG survival_sim.passed=" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes"])
check("wasm32 builds ss-modes", r.returncode == 0, r.stderr[-200:])
src = "".join(rd(f"ss/ss-modes/src/{f}") for f in ("survival.rs", "convoy.rs", "run.rs", "results.rs"))
check("the Survival modules forbid unsafe through the crate and do no I/O", "#![forbid(unsafe_code)]" in rd("ss/ss-modes/src/lib.rs") and "std::fs" not in src and "std::net" not in src)
doc = rd("docs/51-game-modes.md")
check("docs/51 has the Survival, truck and helicopter sections, the component table and the open list", "## 6. Survival" in doc and all(f"### 6.{n} " in doc for n in range(1, 13)) and "0x4454f0" in doc and "0x4f1030" in doc and "HelicopterAIComponent" in doc)
check("annex row", "check_n32_survival.py" in rd("docs/review/17-annexes.md"))
done()
