"""SPEC k25-multi-event-look-1: the original captured on several events, against the port's candidate light rigs (docs/38 section 9, docs/40 section 27), task K25.

Claims (the game is not run here; frames are the git-ignored ones of scratchpad/ref/k25, the statements on them are skipped when absent):
  1. The capture tooling gained --event, --pages and --quick (go.py) and --stop-at-main / --stop-at-event (to_race.py) and still has no debugger, injection or write to the install folder.
  2. Rule G1 on seven captured conditions (season episode 1 events 1 to 4, quick play of three levels): the rig the rule gives (season request, or the first line of the subtrack for
     quick play) is the one named in docs/40 section 27, and each subtrack has exactly two lines so the alternative is the other one.
  3. Sky box chromaticity: for all seven conditions the predicted rig's sky is nearer the original's than the alternative's.
  4. Quick play Centre Ville and season event 2 (both downtown A midday) are the same picture (EMD below 0.01); event 4 (sunset_02, same subtrack) is not (EMD above 0.1).
  5. Limits pinned: the whole-frame EMD prefers the alternative rig for events 2 and 4 (so it is not a rig test), and the luma gaps of the predicted render are the ones quoted
     (regression guards on the measurement, not a validation of the tone constants).
  6. measurements.tsv holds the K25 rows, docs/38 and docs/40 quote them, the annex lists this check.
"""
import csv
import os
import re
import subprocess
import sys

from common import ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
rd = lambda p: open(os.path.join(ROOT, p), encoding="utf-8").read()

go, tr = rd("tools/ref/go.py"), rd("tools/ref/to_race.py")
check("go.py has --event, --pages and --quick", all(f'"{a}"' in go for a in ("--event", "--pages", "--quick")))
check("to_race.py has --stop-at-main and --stop-at-event", "--stop-at-main" in tr and "--stop-at-event" in tr)
ps = rd("tools/ref/ref.ps1")
check("tooling still observes only (no memory access, no write under the install folder)",
      not re.search(r"OpenProcess|WriteProcessMemory|ReadProcessMemory|CreateRemoteThread|DebugActiveProcess", ps + go + tr + rd("tools/ref/multi_event_look.py"), re.I)
      and not re.search(r"(Remove-Item|Set-Content|Out-File|New-Item)[^\n]*\$Game", ps))

import multi_event_look as M  # noqa: E402

lines_file = os.path.join(ROOT, "out/resident/environments/subtracklightrigs.txt")
if os.path.exists(lines_file):
    lines = [l.strip().split(":") for l in open(lines_file) if l.count(":") == 2]
    season = {}
    for r in csv.DictReader(open(os.path.join(ROOT, "specs/data/g1-rig-choice.tsv"), encoding="utf-8"), delimiter="\t"):
        if r["episode"] == "1":
            season[int(r["event"])] = r
    for tag, ep_event in (("e1", 1), ("e2", 2), ("e4", 4), ("e3", 3)):
        c = next(c for c in M.CASES if c[0] == tag)
        r = season[ep_event]
        check(f"season event {ep_event}: {r['level']} {r['subtrack']} requests {r['rig_chosen']} = predicted {c[6]}", (r["level"], r["subtrack"].lower(), r["rig_chosen"]) == (c[4], c[5], c[6]))
    for tag in ("q0", "q1", "q2"):
        c = next(c for c in M.CASES if c[0] == tag)
        first = next(l[2] for l in lines if l[0] == c[4] and l[1].lower() == c[5])
        check(f"quick play {c[1]}: first line of {c[4]} {c[5].upper()} is {first} = predicted {c[6]}", first == c[6])
    for c in M.CASES:
        rigs = [l[2] for l in lines if l[0] == c[4] and l[1].lower() == c[5]]
        check(f"{c[0]}: subtrack {c[4]} {c[5].upper()} has exactly the two lines {c[6]}, {c[7]}", sorted(rigs) == sorted([c[6], c[7]]), rigs)
else:
    print("SKIP out/resident/environments/subtracklightrigs.txt absent (claim 2)")

if M.available():
    S = {c[0]: M.sky(c) for c in M.CASES}
    for c in M.CASES:
        (_, ((r1, _, d1), (r2, _, d2))) = S[c[0]]
        check(f"{c[0]} ({c[1]}): sky of {r1} nearer than {r2}", d1 < d2, (round(d1, 3), round(d2, 3)))
    W = {c[0]: M.whole(c) for c in M.CASES}
    c = {c[0]: c for c in M.CASES}
    e = lambda t, i: W[t][c[t][6 + i]][0]
    check("quick play Centre Ville = season event 2 (EMD between the two originals below 0.01)",
          abs(e("e2", 0) - e("q0", 0)) < 0.005 and abs(M.C.emd(M.C.stats(M.load(c["e2"][2]))["hist"], M.C.stats(M.load(c["q0"][2]))["hist"])) < 0.01)
    check("season event 4 differs from event 2 (same subtrack): EMD above 0.1",
          M.C.emd(M.C.stats(M.load(c["e2"][2]))["hist"], M.C.stats(M.load(c["e4"][2]))["hist"]) > 0.1)
    check("limit: whole-frame EMD prefers the alternative rig for e2, q0 and e4 (not a rig test)", all(e(t, 1) < e(t, 0) for t in ("e2", "q0", "e4")), {t: (round(e(t, 0), 3), round(e(t, 1), 3)) for t in ("e2", "q0", "e4")})
    gaps = {t: round(W[t][c[t][6]][2] - W[t][c[t][6]][1], 1) for t in W}
    want = {"e1": 3.7, "e2": 37.5, "q0": 37.6, "e4": -12.2, "e3": 19.2, "q2": 31.4, "q1": 13.4}
    check("luma gap port - original of the predicted render is the quoted one (+-0.3)", all(abs(gaps[t] - want[t]) <= 0.3 for t in want), gaps)
else:
    print("SKIP frames of scratchpad/ref/k25 or scratchpad/ref/d6.png absent (claims 3 to 5)")

m = {r["key"]: r for r in csv.DictReader(open(os.path.join(ROOT, "tools/ref/measurements.tsv"), encoding="utf-8"), delimiter="\t")}
keys = ("k25_events_captured", "k25_save_after", "k25_briefing_pages", "k25_same_rig_pair", "k25_sky_e1", "k25_sky_e2", "k25_sky_e3", "k25_sky_e4", "k25_sky_q1", "k25_sky_q2",
        "k25_whole_frame_emd", "k25_luma_gap", "k25_sky_luma_gap", "k25_grade_ablation")
check("measurements.tsv has the 14 K25 rows", all(k in m for k in keys))
d38, d40 = rd("docs/38-reference-captures.md"), rd("docs/40-lighting.md")
check("docs/38 has section 9 (K25)", "## 9. Other events and quick play (K25)" in d38 and "k25_same_rig_pair" in d38)
check("docs/40 has section 27 (K25)", "## 27. K25" in d40 and "check_k25_multi_event_look.py" in d40)
check("the annex lists this check", "check_k25_multi_event_look.py" in rd("docs/review/17-annexes.md"))
done()
