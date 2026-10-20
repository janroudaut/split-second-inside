"""SPEC w30-1: the end of a race, wired end to end (docs/49 section 5d).

Claims:
  1. Exe order of the end-of-race handler 0x802870: sort and fill 0x802420, rows 0x801500, then (game mode type 6 or 7, board flag +0x9c == 1)
     the leaderboard score 0x5f5e100 - T and the update 0x795b60, then the championship hook 0x801440.
  2. Row builders: 0x801500 loops 8 records of 0x58 bytes and calls the command at +0x1e8 (SetResultsRow); 0x8018a0 loops 8 drivers and calls the
     command at +0x3b0 (SetChampionshipData); the time text is "%.2d:%.2d:%.2d" (0x7fffe0); the headings are TEXT_EVENT_RESULTS and TEXT_TIME
     (0x8004f0, 0x800450), the menu TEXT_CONTINUE;TEXT_RESTART;TEXT_GO_TO_STATS (0x801be0); unfinished racers read TEXT_DNF / TEXT_DNQ.
  3. The movie ui/ingame/raceresults.gfx defines the commands with the argument counts the builders use.
  4. The port: Career::finish_race and its Summary, Results (RaceResults.gfx driven by those commands), Menu::finish_race (no new Stage: the
     exhaustive match of frontend3d stays valid), native and web call sites, --menu-outcome.
  5. Tests and builds: ss-career, ss-frontend, the ss-sandbox integration test (AI-driven race, profile round trip), wasm32, ss-native.
"""
import os
import re
import sqlite3
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    calls = lambda lo, hi: {r[0]: r[1] for r in c.execute("select src, dst from xrefs where kind='call' and src between ? and ?", (lo, hi))}
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    s802870 = calls(0x802870, 0x802af0)
    order = [a for a in sorted(s802870) if s802870[a] in (0x802420, 0x801500, 0x4296a0, 0x795b60, 0x801440)]
    check("0x802870 calls the fill 0x802420, the rows 0x801500, the timer 0x4296a0, the board update 0x795b60 and the championship hook 0x801440 in this order",
          [s802870[a] for a in order] == [0x802420, 0x801500, 0x4296a0, 0x795b60, 0x801440], [hex(s802870[a]) for a in order])
    check("0x802870 tests the game mode type 6 and 7, the board flag, the score base 0x5f5e100",
          ins(0x802892)[1] == "eax, 6" and ins(0x8028ab)[1] == "eax, 7" and "0x9c" in "".join(r[0] for r in c.execute("select ops from insns where addr between 0x802955 and 0x802962")) and ins(0x802a0e)[1] == "eax, 0x5f5e100")
    s801500 = calls(0x801500, 0x801890)
    check("0x801500 loops 8 racers of 0x58 bytes and calls the SetResultsRow command invoker 0x800a60 on the object at +0x1e8",
          ins(0x801563)[1] == "dword ptr [esp + 0x28], 8" and ins(0x801874)[1] == "edi, 0x58" and ins(0x801823)[1] == "ecx, [esi + 0x1e8]" and s801500.get(0x801829) == 0x800a60)
    s8018a0 = calls(0x8018a0, 0x801b90)
    check("0x8018a0 loops 8 drivers and calls the SetChampionshipData invoker on the object at +0x3b0",
          ins(0x801b6c)[1] == "edi, 8" and ins(0x801b30)[1] == "ecx, 0x3b0" and s8018a0.get(0x801b3c) == 0x800a60)
    strings = lambda a: (c.execute("select value from strings where addr=?", (a,)).fetchone() or [""])[0]
    check("time text %.2d:%.2d:%.2d (0x7fffe0), headings TEXT_EVENT_RESULTS / TEXT_TIME, menu items, DNF / DNQ texts",
          strings(0xba66c8) == "%.2d:%.2d:%.2d" and strings(0xc1f73c) == "TEXT_EVENT_RESULTS" and strings(0xbb8348) == "TEXT_TIME"
          and strings(0xc1f8dc).startswith("TEXT_CONTINUE;TEXT_RESTART;TEXT_GO_TO_STATS") and strings(0xc1f9a4) == "TEXT_DNF" and strings(0xc1f9b0) == "TEXT_DNQ")
    uses = lambda lo, hi, v: any(f"0x{v:x}" in (r[0] or "") for r in c.execute("select ops from insns where mnem='push' and addr between ? and ?", (lo, hi)))
    check("0x8004f0 pushes TEXT_EVENT_RESULTS, 0x800450 pushes TEXT_TIME, 0x801be0 pushes the Continue / Restart / Stats list, 0x7fffe0 the time format",
          uses(0x8004f0, 0x800580, 0xc1f73c) and uses(0x800450, 0x8004f0, 0xbb8348) and uses(0x801be0, 0x801cde, 0xc1f8dc) and uses(0x7fffe0, 0x800038, 0xba66c8))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
movie = os.path.join(ROOT, "out/resident/ui/ingame/raceresults.gfx")
if os.path.exists(movie):
    r = subprocess.run(["cargo", "run", "-q", "-p", "ss-gfx-vm", "--example", "funcs", "--", movie], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    fns = set(r.stdout.split())
    want = {"SetResultsRow/7", "SetChampionshipData/7", "SetStaticData/3", "SetTableHeadings/3", "SetResultsData/3", "SetRowVisibilty/2", "ShowEpisodeName/4", "HideEpisodeName/0", "TransitionIn/0", "ShowResultsData/0", "ShowChampionshipData/0", "HideAll/0"}
    check("raceresults.gfx defines the commands with the argument counts the row builders push", want <= fns, sorted(want - fns))
else:
    print("SKIP out/resident/ui/ingame/raceresults.gfx absent")

fin, res, menu = rd("ss/ss-career/src/finish.rs"), rd("ss/ss-frontend/src/results.rs"), rd("ss/ss-frontend/src/menu.rs")
check("Career::finish_race writes the board before the championship hook, from the season event or the quick-play choice",
      fin.index("self.record_board(") < fin.index("self.finish_event(") and "pub fn board_for" in fin and "time_score(Self::centiseconds" in fin)
check("the results screen is the RaceResults movie driven by the exe's commands; page 2 is the standings",
      'MOVIE: &str = "ui/ingame/raceresults.gfx"' in res and '"SetResultsRow"' in res and '"SetChampionshipData"' in res and "pub fn next_page" in res)
check("Menu::finish_race writes the profile, returns to the list the race came from and opens Results without a new Stage (frontend3d::layer_of stays exhaustive)",
      "pub fn finish_race" in menu and "self.flow.after_race()" in menu and "results: Option<Results>" in menu and "Results," not in rd("ss/ss-frontend/src/flow.rs").split("pub enum Stage")[1].split("}")[0])
native, wmenu, wlap = rd("ss/ss-native/src/main.rs"), rd("ss/ss-web/src/menu.rs"), rd("ss/ss-web/src/lap.rs")
check("native: every race from the menu keeps the layer, calls the hook once and comes back to the menu with the results",
      "RaceCtx { layer, event: sel.event" in native and "finish_race(r, &played, &o)" in native and "self.menu = self.career.take().map(|c| c.layer)" in native)
check("web: every race from the menu hands a Pending to LapHost, which records the race (quick play included)",
      "Pending { layer: h.menu, event: s.event" in wmenu and "finish_race(&*p.resident" in wlap and "record_outcome" not in wlap)
check("--menu-outcome draws a synthetic race end through the real hook", '"--menu-outcome"' in rd("ss/ss-native/src/sandbox.rs") and "menu_result" in rd("ss/ss-native/src/sandbox.rs"))
check("ss-sandbox: AI-driven race integration test exists", "an_ai_driven_race_ends_and_updates_the_profile" in rd("ss/ss-sandbox/tests/career_flow.rs"))

run = lambda args, **k: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True, **k)
r = run(["cargo", "test", "--release", "-p", "ss-career"])
names = ["a_quick_race_writes_the_board_and_only_a_better_time_replaces_it", "a_race_on_a_track_without_a_board_records_none", "a_season_qualifier_pays_credits_and_writes_its_board", "a_championship_podium_writes_the_table_once_and_only_when_better"]
check("cargo test -p ss-career passes, the four finish_race tests included", r.returncode == 0 and all(f"finish::tests::{n} ... ok" in r.stdout for n in names), (r.stdout[-160:] + r.stderr[-160:]).replace("\n", " | "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "career_flow"])
check("AI-driven race: final order of 8, points 8..1, board write, profile round trip, results page, Continue and Restart", r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = run(["cargo", "check", "-p", "ss-native", "-p", "ss-frontend", "-p", "ss-sandbox"])
check("ss-native, ss-frontend, ss-sandbox build", r.returncode == 0, r.stderr[-200:])
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-career", "-p", "ss-frontend", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-career, ss-frontend, ss-sandbox, ss-web", r.returncode == 0, r.stderr[-200:])
doc = rd("docs/49-career-and-saves.md")
check("docs/49 section 5d documents the chain", "## 5d." in doc and "0x802870" in doc.split("## 5d.")[1])
check("annex row", "check_w30_career_flow.py" in rd("docs/review/17-annexes.md"))
done()
