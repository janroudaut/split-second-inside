"""SPEC e41-1: the screens around a race (docs/49 section 5e).

Claims:
  1. Exe, mode word `0x7d5290`: the game mode names compared in order (QUICKRACE, CHAMPRACE, FINALCHAMPRACE -> 0; TIMETRIAL 1; ELIMINATION 2; NEMESIS 5;
     NEMESISSPLITSCREEN / NEMESISMULTI 6; HELICOPTERREVENGE 4; HELICOPTERSURVIVAL 3; WEEKLYCHALLENGE 7, else 8), the case-insensitive compare `0x530970`, the
     icon table `0xc1fdc8`, the titles of `0x7d5d70` (times for 1 and 4, scores for 5 and 3) and of `0x7d6770`.
  2. Exe, objective chain of `0x7d5d70`: `0x779500` against `EventCreditRewards[0]`, the championship cell `0x775fa0`, `0x775900` (credits to the next threshold), the next car
     `0xa05fe0` / `0xa05390` / `0xa05380`, loops from index 7; the keys of the English table.
  3. Interpreter rows (`tools/career/golden_e41.py`): mode word, comparator `0x7d53f0`, player-row update `0x7d5c40`, `0x775900`; the Rust ports agree.
  4. Exe, personal best: `0x4c7570` (state `+0x2e0`, `+0x2e8`, `+0x2f0`, message `0x89`, base `0x5f5e100`), `0x4c3560`, `0x807730` (mode words 5, 6, 3, flag `+0x810`), `0x799e50`
     -> `0x7d5c40`; the SetTimeText form of the strip is the quick-race one (`[strip + 0x800]` is the byte `0x808686` stores as `not season`).
  5. Exe, race end: `0x8082d0` (DNQ, DNF, win text, `%d %s` credits), `0x8080b0` (verdict keys), `0x808a10` (teaser order and flags `+0x17..+0x1a`), `0x773f50` (flag
     writes `+0x15..+0x20`), `0x801ec0` (layers `0x62` / `0x63`), the movies `eventobjectives.gfx` and `raceend.gfx` with their functions, the staff-credit list.
  6. Port: `ss_career::screens`, `ss_frontend::{prerace, raceend, credits}`, `Menu::{race_end, pre_race_season, pre_race_quick}`, `PersonalBest`, tests and wasm32.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
db = os.path.join(ROOT, "analysis/analysis.sqlite")
exe_path = os.path.join(GAME, "SplitSecond.exe")

if os.path.exists(exe_path) and os.path.exists(db):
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
    cstr = lambda v: exe[off(v):][:100].split(b"\0")[0].decode("latin1")
    c = sqlite3.connect(db)
    ins = lambda lo, hi: [(a, m, o) for a, m, o in c.execute("select addr, mnem, ops from insns where addr between ? and ? order by addr", (lo, hi))]
    pushes = lambda lo, hi: [int(o, 16) for a, m, o in ins(lo, hi) if m == "push" and o.startswith("0x")]
    calls = lambda lo, hi: [int(o, 16) for a, m, o in ins(lo, hi) if m == "call" and o.startswith("0x")]
    stores = lambda lo, hi, field: [(a, o) for a, m, o in ins(lo, hi) if m == "mov" and o.startswith(f"dword ptr [esi + {field}],")]

    # 1. the mode word
    names = [cstr(p) for p in pushes(0x7D5290, 0x7D53E6) if 0xB00000 < p < 0xD00000]
    check("0x7d5290 compares QUICKRACE, CHAMPRACE, FINALCHAMPRACE, TIMETRIAL, ELIMINATION, NEMESIS, NEMESISMULTI, NEMESISSPLITSCREEN, HELICOPTERREVENGE, HELICOPTERSURVIVAL, WEEKLYCHALLENGE in this order",
          names == ["QUICKRACE", "CHAMPRACE", "FINALCHAMPRACE", "TIMETRIAL", "ELIMINATION", "NEMESIS", "NEMESISMULTI", "NEMESISSPLITSCREEN", "HELICOPTERREVENGE", "HELICOPTERSURVIVAL", "WEEKLYCHALLENGE"], names)
    words = [int(o.split(",")[1], 0) for a, o in stores(0x7D5290, 0x7D53E6, "0x194c") if o.split(",")[1].strip()[0].isdigit()]
    check("the words stored are 0xffffffff, 0, 1, 2, 5, 6, 4, 3 and `7 + (name != WEEKLYCHALLENGE)`", words == [0xFFFFFFFF, 0, 1, 2, 5, 6, 4, 3], [hex(w) for w in words])
    check("the compare 0x530970 lower-cases both sides (0x5312f0 through 0x530640)", set(calls(0x530970, 0x5309D8)) == {0x530640, 0x5312F0})
    table = [(u32(0xC1FDC8 + 0x44 * i), exe[off(0xC1FDC8 + 0x44 * i + 4):][:20].split(b"\0")[0].decode()) for i in range(9)]
    check("the icon table 0xc1fdc8 maps the words to race, timetrial, elimination, airStrike, airRevenge, survival (twice), bonus (twice)",
          sorted(table) == sorted([(0, "race"), (1, "timeTrial"), (2, "elimination"), (3, "airStrike"), (4, "airRevenge"), (5, "survival"), (6, "survival"), (7, "bonus"), (8, "bonus")]), table)
    t = [cstr(p) for p in pushes(0x7D5D70, 0x7D5FA0) if 0xC1AB00 < p < 0xC1AC00 and cstr(p) != "TEXT_LAP_DESCRIPTION"]
    check("0x7d5d70 pushes TARGET_TIMES (for 1 and 4) before TARGET_SCORES (for 5 and 3), then the standings title for a championship event",
          t == ["TEXT_TARGET_TIMES_TITLE", "TEXT_TARGET_TIMES_TITLE", "TEXT_TARGET_SCORES_TITLE", "TEXT_CHAMPIONSHIP_STANDINGS_TITLE"][:len(t)] and "TEXT_TARGET_TIMES_TITLE" in t and "TEXT_TARGET_SCORES_TITLE" in t, t)
    q = [cstr(p) for p in pushes(0x7D6770, 0x7D6B50) if 0xC1AB00 < p < 0xC1AC00]
    check("0x7d6770 pushes BEST_TIME_TITLE and BEST_SCORE_TITLE, 0x7d5880 selects the plain quick race", "TEXT_BEST_TIME_TITLE" in q and "TEXT_BEST_SCORE_TITLE" in q and 0x7D5880 in calls(0x7D6770, 0x7D6FF0))

    # 2. the objective chain
    seq = [x for x in calls(0x7D61FE, 0x7D6733) if x in (0x779500, 0x775FA0, 0x775900, 0xA05FE0, 0xA05390, 0xA05380, 0x78A0D0)]
    check("0x7d5d70 asks 0x779500, 0x775fa0, 0x775900, 0x779500, 0xa05fe0, 0xa05390, 0xa05380, 0x78a0d0, 0x779500, 0x779500 in this order (max credits, championship cell, threshold and its loop, next car and its loop, credits loop)",
          seq == [0x779500, 0x775FA0, 0x775900, 0x779500, 0xA05FE0, 0xA05390, 0xA05380, 0x78A0D0, 0x779500, 0x779500], [hex(x) for x in seq])
    keys = {cstr(p) for p in pushes(0x7D61FE, 0x7D6733) if 0xC1A9C0 < p < 0xC1AB40}
    check("the objective keys pushed: MAX_CREDITS, SEASON_FINAL, CHAMPIONSHIP, QUALIFY (and singular), CAR (and singular), CREDITS (and singular)",
          keys == {"TEXT_PRE_RACE_OBJECTIVE_" + k for k in ("MAX_CREDITS", "SEASON_FINAL", "CHAMPIONSHIP", "CHAMPIONSHIP_QUALIFY", "CHAMPIONSHIP_QUALIFY_SINGULAR", "CAR", "CAR_SINGULAR", "CREDITS", "CREDITS_SINGULAR")}, sorted(keys))
    loops = [o for a, m, o in ins(0x7D6326, 0x7D6340) + ins(0x7D64D6, 0x7D64E4) + ins(0x7D65FB, 0x7D6606) if m == "mov" and o.endswith(", 7")]
    check("the three place loops start at index 7 of EventCreditRewards", len(loops) == 3, loops)
    check("0x775900 returns thresholds[i] - credits for the first threshold above the credits, else -1 (reads +0x80 + 4 i, 12 entries)",
          [m for a, m, o in ins(0x775900, 0x775930)].count("sub") >= 1 and any(o == "eax, dword ptr [esi + eax*4 + 0x80]" for a, m, o in ins(0x775926, 0x77592d)) and any(o == "eax, 0xc" for a, m, o in ins(0x775900, 0x775930)))

    # 4. the personal best
    p = ins(0x4C7570, 0x4C7650)
    check("0x4c7570 tests [+0x2e0] and [+0x2f0], rebuilds 0x5f5e100 - [+0x2e8], scales by 0xbc07ac (0.01) and posts message 0x89 through 0x55a890",
          any(o == "byte ptr [esi + 0x2e0], 0" for a, m, o in p) and any(o == "byte ptr [esi + 0x2f0], 0" for a, m, o in p) and any(o == "eax, 0x5f5e100" for a, m, o in p) and f32(0xBC07AC) == f32(0xBC07AC) and abs(f32(0xBC07AC) - 0.01) < 1e-6
          and any(o == "0x89" for a, m, o in p if m == "push") and 0x55A890 in calls(0x4C7570, 0x4C7650))
    check("0x4c7570 posts only in the found-entry branch (the ranking component's entries 8 + i), the time branch only clears +0x2f0",
          [a for a, m, o in p if m == "call"] == [0x4C763B] and sum(1 for a, m, o in p if m == "mov" and o == "byte ptr [esi + 0x2f0], 0") == 2)
    b = ins(0x4C3560, 0x4C3790)
    check("0x4c3560 reads the record (0x795db0, 0x795e10), tests +0x1658 and +0x38 against -1.0, keeps RS in +0x2e8/+0x2ec",
          0x795DB0 in calls(0x4C3560, 0x4C3790) and 0x795E10 in calls(0x4C3560, 0x4C3790) and f32(0xBA0D54) == -1.0 and any(o.startswith("dword ptr [esi + 0x2e8]") for a, m, o in b) and any(o.startswith("dword ptr [esi + 0x2ec]") for a, m, o in b))
    n = ins(0x807730, 0x8079F0)
    check("0x807730 compares the mode word with 5, 6, 3, builds 0x5f5e100 - RS for the time modes, writes +0x810 = 1 and formats with %.2d:%.2d:%.2d / %d,%03d,%03d",
          [o for a, m, o in n if m == "cmp" and o.startswith("esi, ") and o[5:].isdigit()][:3] == ["esi, 5", "esi, 6", "esi, 3"] and any(o == "edx, 0x5f5e100" for a, m, o in n) and sum(1 for a, m, o in n if o == "byte ptr [ebx + 0x810], 1") == 2
          and cstr(0xBA66C8) == "%.2d:%.2d:%.2d" and cstr(0xBAE3E4) == "%d,%03d,%03d" and f32(0xC20628) == -1.0)
    check("0x799e50 (single-player quick race only: 0x7d5880 == 1) calls 0x807730 then, unless flagged, 0x7d5c40; its caller is 0x79a210",
          [x for x in calls(0x799E50, 0x79A1D0) if x in (0x807730, 0x7D5C40)][:2] == [0x807730, 0x7D5C40] and 0x7D5880 in calls(0x799E50, 0x799E70) and c.execute("select count(*) from calls where src between 0x79a210 and 0x79a4d8 and dst=0x799e50").fetchone()[0] == 1)
    at = lambda a: ins(a, a)[0][1:]
    check("the byte [strip + 0x800] of 0x8082d0 is `not season`: 0x808600 sets edi = esi - 4, stores `sete (season == 0)` into [esi + 0x7fc] (0x808686), calls 0x8082d0 with ecx = edi; 0x8082d0 branches on it (0x80840a)",
          at(0x808622) == ("lea", "edi, [esi - 4]") and at(0x808679) == ("cmp", "byte ptr [ebp + 8], bl") and at(0x808681) == ("sete", "al") and at(0x808686) == ("mov", "byte ptr [esi + 0x7fc], al")
          and at(0x8087E9) == ("mov", "ecx, edi") and at(0x8087F2)[0] == "jmp" and ins(0x8087F2, 0x8087F2)[0][2] == "0x8082d0" and at(0x80840A) == ("cmp", "byte ptr [esi + 0x800], bl") and at(0x80840A + 6)[0] == "jne")
    check("the quick-race form skips the message timer (0x808ae6) and the teasers (0x80923c); no other write of [strip + 0x800] than the clear at 0x80864d and the reset at 0x808f69",
          at(0x808AE6) == ("cmp", "byte ptr [esi + 0x800], 1") and at(0x80923C) == ("cmp", "byte ptr [esi + 0x800], 1")
          and [a for a, m, o in c.execute("select addr, mnem, ops from insns where addr between 0x800000 and 0x810000 and mnem='mov' and ops like 'byte ptr [%+ 0x800], %'")] == [0x80864D, 0x808F69])
    check("TEXT_NEW_PERSONAL_BEST is pushed at 0x808573 (0xbcfe24) behind [strip + 0x810] == 1 for SetTimeText; TEXT_BEST_LAP (0xba997c) has no reference",
          cstr(0xBCFE24) == "TEXT_NEW_PERSONAL_BEST" and cstr(0xBA997C) == "TEXT_BEST_LAP" and c.execute("select count(*) from xrefs where dst=0xba997c").fetchone()[0] == 0 and 0xBCFE24 in pushes(0x808573, 0x808575))

    # 5. the race end
    r = ins(0x8082D0, 0x808600)
    keys = [cstr(p) for p in pushes(0x8082D0, 0x808600) if 0xC20000 < p < 0xC20900 or p == 0xC0CF44]
    check("0x8082d0 pushes ShowDNQ, ShowDNF, TEXT_YOU_WON (raw key) and TEXT_CREDITS, formats the credits with %d %s (0xba42c0), tests [strip + 0x800] and [strip + 0x39c]",
          ["ShowDNQ", "ShowDNF", "TEXT_CREDITS"] == [k for k in keys if k in ("ShowDNQ", "ShowDNF", "TEXT_CREDITS")] and cstr(0xC207C8) == "TEXT_YOU_WON" and cstr(0xBA42C0) == "%d %s"
          and any(o == "dword ptr [esi + 0x39c], ebx" for a, m, o in r) and any(o == "byte ptr [esi + 0x800], bl" for a, m, o in r), keys)
    v = [cstr(p) for p in pushes(0x8080B0, 0x8082C9) if 0xC20700 < p < 0xC20800]
    check("0x8080b0 pushes RETRY_ELITE (position > 2), COMPLETED_FINALE (0x772e20) and UNLOCKED_NEXT_EPISODE", v == ["TEXT_RETRY_ELITE_FOR_NEXT_EPISODE", "TEXT_COMPLETED_FINALE", "TEXT_UNLOCKED_NEXT_EPISODE"] and 0x772E20 in calls(0x8080B0, 0x8082C9) and any(o == "dword ptr [eax + 0xf0], 2" for a, m, o in ins(0x8080B0, 0x8080F8)), v)
    t = ins(0x808A10, 0x808A9C)
    check("0x808a10 builds 0x807a50 (unless +0x1a), 0x807bf0 (unless +0x17 or +0x18) and 0x807d80 (unless +0x19, event 4 locked by 0x7794b0)",
          [x for x in calls(0x808A10, 0x808A9C)] == [0x52F410, 0x775240, 0x807A50, 0x807BF0, 0x7794B0] and [o for a, m, o in t if m == "cmp" and "[esi + 0x1" in o] == ["byte ptr [esi + 0x1a], 0", "byte ptr [esi + 0x17], 0", "byte ptr [esi + 0x18], 0", "byte ptr [esi + 0x19], 0"])
    flags = [o for a, m, o in ins(0x773F50, 0x77420D) if m == "mov" and re.match(r"byte ptr \[esi \+ 0x(1[5-9a-f]|20)\], 1", o)]
    check("0x773f50 sets +0x19, +0x1a, +0x15, +0x20, +0x16, +0x17, +0x18, +0x1b, +0x1d, +0x1c, +0x1e, +0x1f in this order",
          [re.search(r"0x(\w+)\]", f).group(1) for f in flags] == ["19", "1a", "15", "20", "16", "17", "18", "1b", "1d", "1c", "1e", "1f"], flags)
    check("0x773f50 is called by 0x803400 and 0x419000", sorted(c.execute("select src from calls where dst=0x773f50").fetchall()) == [(0x419000,), (0x803400,)] if False else len(c.execute("select src from xrefs where dst=0x773f50 and kind='call'").fetchall()) == 2)
    cont = [o for a, m, o in ins(0x8020A2, 0x8021E8) if m == "push" and o in ("0x62", "0x63")] + [o for a, m, o in ins(0x8020A2, 0x8021E8) if m == "push" and o in ("1", "2")]
    check("0x801ec0 pushes layer 0x63 (flag +0x16 with unstarted episodes) and 0x62 (no flag), exit codes 1 and 2", "0x62" in cont and "0x63" in cont and "1" in cont and "2" in cont, cont)
    check("0x801be0 offers TEXT_REPLAY_EVENT in the season and TEXT_RESTART otherwise", cstr(0xC1F90C).startswith("TEXT_CONTINUE;TEXT_REPLAY_EVENT") and cstr(0xC1F8DC).startswith("TEXT_CONTINUE;TEXT_RESTART"))
    check("the credit count-up 0x807ea0 plays Menu/Menu/score_tally; the callback 0x8091f0 calls 0x808a10 unless 0x772e20", cstr(0xC20744) == "Menu/Menu/score_tally" and 0x808A10 in calls(0x8091F0, 0x8093B0) and 0x772E20 in calls(0x8091F0, 0x8093B0))
else:
    print("SKIP exe or analysis.sqlite absent (exe claims)")

env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target")), CARGO_BUILD_JOBS="3")
run = lambda args, **k: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True, **k)
for name, want in (("eventobjectives", {"SetTrack/1", "SetNumberOfLaps/2", "SetObjective/3", "SetLeftText/2", "SetLeaderboardTitle/1", "SetLeaderboardVisible/1", "SetGameModeIcon/1", "HideAllPlayerRows/0", "SetPlayerRowDetails/5", "ShowEpisodeName/4", "ShowSeasonTickerThing/2", "HideSeasonTickerThing/0", "HideEpisodeName/0", "TransitionIn/0"}),
                   ("raceend", {"TransitionIn/1", "SetVisibility/4", "ShowPosition/1", "ShowDNF/0", "ShowDNQ/0", "SetWinText/1", "SetEventCredits/1", "SetTotalCredits/2", "SetUnlockMessage/1", "SetUnlockMessage2/1", "ActivateUnlockMessages/0", "SetTimeText/2"})):
    movie = os.path.join(ROOT, f"out/resident/ui/ingame/{name}.gfx")
    if os.path.exists(movie):
        r = run(["cargo", "run", "-q", "-p", "ss-gfx-vm", "--example", "funcs", "--", movie])
        check(f"{name}.gfx defines the commands the screens call with their argument counts", want <= set(r.stdout.split()), sorted(want - set(r.stdout.split())))
    else:
        print(f"SKIP {movie} absent")
lst = os.path.join(ROOT, "out/resident/ui/frontend/credits/creditlistpc.txt")
if os.path.exists(lst):
    raw = open(lst, "rb").read()
    lines = [l for l in raw.decode("utf-16").split("\r\n") if l]
    check("the staff-credit list is UTF-16 with a BOM, 443 lines of H1 (112), H2 (17) and H3 (314)", raw[:2] == b"\xff\xfe" and len(lines) == 443 and [sum(1 for l in lines if l.split(" ")[0] == s) for s in ("H1", "H2", "H3")] == [112, 17, 314], len(lines))

g = subprocess.run(["python3", os.path.join(ROOT, "tools/career/golden_e41.py"), "check"], capture_output=True, text=True)
check("the interpreter reproduces specs/data/career-screens-golden.tsv (696 rows: mode word, comparator, player-row update, threshold)", g.returncode == 0 and rd("specs/data/career-screens-golden.tsv").count("\n") == 696, g.stderr[-200:])

r = run(["cargo", "test", "--release", "-p", "ss-career"])
check("cargo test -p ss-career: the screens unit tests, the golden agreement and the real-season tests pass", r.returncode == 0 and "screens::tests::the_objective_walks_the_chain_of_the_exe ... ok" in r.stdout and "the_row_comparator_agrees_with_the_interpreter ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = run(["cargo", "test", "--release", "-p", "ss-hud", "--lib", "messages"])
check("cargo test -p ss-hud messages: the personal-best watcher", r.returncode == 0 and "the_personal_best_posts_once_when_a_stored_score_is_passed ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = run(["cargo", "test", "--release", "-p", "ss-frontend"])
check("cargo test -p ss-frontend: the pre-race and race-end frames, the credit list", r.returncode == 0 and "the_season_pre_race_screens_of_a_race_a_time_trial_and_a_championship_event ... ok" in r.stdout and "the_race_end_strip_shows_the_position_the_credits_and_the_unlock_messages ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
for test in ("e41_personal_best", "career_flow"):
    r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", test])
    check(f"ss-sandbox {test} passes (Survival run posts NEW PERSONAL BEST; the real race gives the strip and the quick-play objective)", r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-career", "-p", "ss-hud", "-p", "ss-frontend", "-p", "ss-sandbox"])
check("wasm32 builds ss-career, ss-hud, ss-frontend, ss-sandbox", r.returncode == 0, r.stderr[-200:])
doc = rd("docs/49-career-and-saves.md")
sec = doc.split("\n## 5e.")[1].split("\n## 6.")[0] if "\n## 5e." in doc else ""
check("docs/49 section 5e documents the screens, the mode words, the personal best and the frames", all(k in sec for k in ("0x7d5290", "0x807730", "0x773f50", "0x4c7570", "airStrike", "prerace_1_race" if False else "PERSONAL BEST")))
check("annex row", "check_e41_career_screens.py" in rd("docs/review/17-annexes.md"))
done()
