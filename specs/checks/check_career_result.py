"""SPEC career-2: the result hook of the career (docs/49 section 5b): what the exe does with a finished season race, and the port's hook.

Claims:
  1. Championship table (exe): a cell is a finishing position indexing the points array (`FUN_00775fc0` stores, `FUN_00775fa0` loads, cell
     (player * 12 + episode) at +0x20, dirty byte at +0x220); the array defaults to 8..1; `FUN_00775fe0` sums array[cell] over the episodes.
  2. The championship event end `FUN_00801440` calls the cell setter and getter and the episode accessor; an event's credit reads the per-event
     table by position and gives nothing for a championship position above the podium (`FUN_00779500`); a reset event holds position -1.
  3. The Rust hook: `Career::finish_event`, `Sim::outcome`, `Menu::record_outcome`, the native and web call sites; the web profile lives in
     `localStorage` through guarded accesses and the page forwards the worker's `profile` messages.
  4. Tests and builds: ss-career tests, ss-sandbox and ss-native check, wasm32 check of ss-web.
"""
import os
import re
import sqlite3
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = os.path.join(GAME, "SplitSecond.exe")
exe = open(exe_path, "rb").read() if os.path.exists(exe_path) else None
va = lambda a, n: exe[a - 0x400000:a - 0x400000 + n]

if exe:
    check("0x775fc0 stores the cell at [this + (player * 12 + episode) * 4 + 0x20] and raises the dirty byte +0x220",
          va(0x775fc0, 30).hex() == "8b4424048b5424088d04408d04828b54240c89548120c6812002000001c2")
    check("0x775fa0 loads the cell with the same index arithmetic",
          va(0x775fa0, 19).hex() == "8b4424048b5424088d04408d04828b448120c2")
    code = va(0x775a60, 2 + 6 + 7 * 6 + 6)
    pts = [int.from_bytes(code[4:8], "little")] + [int.from_bytes(code[8 + 7 * k + 3:8 + 7 * k + 7], "little") for k in range(6)] + ([1] if code[-6:] == bytes.fromhex("53bb01000000") else [])
    check("0x775a60 defaults the points array to 8, 7, 6, 5, 4, 3, 2, 1", code[:4].hex() == "8bd1c702" and pts == [8, 7, 6, 5, 4, 3, 2, 1], pts)
    check("0x779500 (event credit): championship events (+0xe4 == 3) with position above 2 give 0, else table [+0x108] + 0x40 + position * 4",
          bytes.fromhex("83b9e4000000038b81f0000000750583f8027f0b8b89080100008b448140c3") in va(0x779500, 62))
    check("0x779550 resets an event: position and score -1, time a float constant, the two state bytes",
          va(0x779558, 0x17).hex().startswith("83c8ff8981f00000008981f4000000f30f1181f8000000"))
    db = os.path.join(ROOT, "analysis/analysis.sqlite")
    if os.path.exists(db):
        c = sqlite3.connect(db)
        size = c.execute("select size from functions where addr=0x801440").fetchone()
        dst = {r[0] for r in c.execute("select dst from calls where src between 0x801440 and 0x801440 + ?", (size[0] if size else 0,))}
        check("0x801440 (championship event end) calls the episode accessor 0x775240, the cell getter 0x775fa0 and the cell setter 0x775fc0",
              {0x775240, 0x775fa0, 0x775fc0} <= dst, sorted(hex(d) for d in dst))
        sizes = {a: c.execute("select size from functions where addr=?", (a,)).fetchone() for a in (0x775fe0, 0x776160)}
        check("0x775fe0 (points of a player) and 0x776160 (leaderboard rebuild) are in the function table", all(sizes.values()), sizes)
        callers = {r[0] for r in c.execute("select src from calls where dst=0x775fe0")}
        check("0x775fe0 is called by the leaderboard rebuild 0x776160", any(0x776160 <= a < 0x7761c0 for a in callers), sorted(hex(a) for a in callers))
    else:
        print("SKIP analysis.sqlite absent (call checks)")
else:
    print("SKIP the original exe is absent (exe claims)")

career = rd("ss/ss-career/src/career.rs")
check("Career::finish_event records the human's position and writes the standings of a championship event",
      "pub fn finish_event" in career and "record_championship(ep, &o.order)" in career)
check("the table cell is the finishing position and points come from ChampionshipPointRewards (driver_points)",
      "fn driver_points" in career and "champ_table[driver][ep] = pos as i16" in career)
check("the podium and better-than-stored gate of record_championship", "p < 3" in career and "human as i16 >= old" in career)
check("Sim::outcome builds the order from the AI standings; Menu and MenuLayer forward it",
      "pub fn outcome" in rd("ss/ss-sandbox/src/sim.rs") and "pub fn record_outcome" in rd("ss/ss-frontend/src/menu.rs") and "pub fn record_outcome" in rd("ss/ss-sandbox/src/menu.rs"))
native = rd("ss/ss-native/src/main.rs")
check("ss-native keeps the menu layer during a race and calls the end-of-race hook once (W30: Career::finish_race, which runs finish_event)", "RaceCtx { layer, event: sel.event" in native and "finish_race(r, &played, &o)" in native and "self.finish_event(e, v, o)" in rd("ss/ss-career/src/finish.rs"))
web, wlap, wmenu = rd("ss/ss-web/src/settings.rs"), rd("ss/ss-web/src/lap.rs"), rd("ss/ss-web/src/menu.rs")
check("web: profile_load / profile_save over localStorage, every access guarded (Result, no unwrap or expect)",
      "pub fn profile_load" in web and "pub fn profile_save" in web and not re.search(r"\.(unwrap|expect)\(", web))
check("web: the worker attaches the career with a PostStorage 'profile', the race hands the menu layer to LapHost, which calls the hook",
      'PostStorage(RefCell::new((!profile.is_empty()).then_some(profile)), "profile")' in wmenu and "take_pending()" in wlap and "finish_race(&*p.resident" in wlap)
page, worker = rd("tools/web-test/lap.html"), rd("tools/web-test/lap-worker.js")
check("web-test page loads the profile at start and saves each posted 'profile' message; the worker passes it on",
      "profile: profile_load()" in page and 'm.type === "profile"' in page and "profile_save(m.text)" in page and "m.settings, m.profile" in worker)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-career"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-career passes (finish_event and championship tests)", r.returncode == 0 and "finish_event" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "-p", "ss-sandbox", "-p", "ss-native"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-sandbox and ss-native build", r.returncode == 0, r.stderr[-200:])
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-web"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-web", r.returncode == 0, r.stderr[-200:])
check("docs/49 documents the result hook", "## 5b." in rd("docs/49-career-and-saves.md"))
check("annex row", "check_career_result.py" in rd("docs/review/17-annexes.md"))
done()
