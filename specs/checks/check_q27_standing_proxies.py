#!/usr/bin/env python3
"""SPEC q27-standing-proxies-1: the powerplay pieces that stand on the other levels and the ones that are road (docs/46 section 6.2, task Q27).

Claims:
  1. Exe: the pose instance of every type-5 entry is created when the timeline is loaded (0x57d350 -> 0x7a8e50 -> 0x7a8a00) and appended to the singleton's list
     (0x813bb0 initialises it); the executable does not say where the keyframed bodies enter the world (not claimed).
  2. Rust, on the real data (tests/standing_proxies.rs): the census of the type-5 entries of the 12 subtracks that have powerplays, the gap samples of the open racing
     line, the 12 bodies that carry them (3 airport, 3 docks A, 3 powerplant A, 2 graveyard A, 1 end_sequence), a car steered along the line over the closed
     gaps (stays on the road, falls without), a level without carriers identical to the bare level, six nem_* subtracks without any powerplay.
  3. AI races (docs/44 section 5b): level alone against the carriers on airport, docks, graveyard and powerplant.
  4. The default is unchanged: the airport's terminal on the airport only, replay.tsv / race-replay.tsv / native_replay.tsv byte-identical.
  5. wasm32, forbid(unsafe_code), no leftover debug hook or probe file, docs/46 section 6.2, docs/44 section 5b, annex row.
"""
import hashlib
import os
import re
import sqlite3
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402

rd = lambda p: open(os.path.join(ROOT, p)).read()
have_game = os.path.exists(os.path.join(GAME, "SplitSecond.exe"))
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)

if have_game and os.path.exists(os.path.join(ROOT, "analysis/analysis.sqlite")):
    db = sqlite3.connect(os.path.join(ROOT, "analysis/analysis.sqlite"))

    def ops(va):
        size = db.execute("select size from functions where addr=?", (va,)).fetchone()[0]
        return [f"{m} {o}".strip() for m, o in db.execute("select mnem,ops from insns where addr>=? and addr<? order by addr", (va, va + size))]

    f = ops(0x57D350)
    check("0x57d350 (type-5 entry factory) loads the singleton 0xd7530c and calls the instance creator 0x7a8e50 before the entry constructor 0x589190",
          "mov ecx, dword ptr [0xd7530c]" in f and f.index("call 0x7a8e50") < f.index("call 0x589190"))
    c = ops(0x7A8E50)
    check("0x7a8e50 calls 0x7a8a00 and returns the handle at +0x130 of the instance", "call 0x7a8a00" in c and "mov eax, dword ptr [esi + 0x130]" in c)
    b = ops(0x7A8A00)
    check("0x7a8a00 builds the 0x260-byte instance (0x8124c0), initialises it (0x813bb0) and on success appends it to the singleton's list (slot +0x20 + 4 n, count +0x1c)",
          "push 0x260" in b and "call 0x8124c0" in b and b.index("call 0x8124c0") < b.index("call 0x813bb0")
          and "mov dword ptr [edi + eax*4 + 0x20], esi" in b and "add dword ptr [edi + 0x1c], 1" in b)
else:
    print("SKIP exe claims: game folder or analysis/analysis.sqlite absent")


def figures(text):
    return {k: v for k, v in re.findall(r"(q27\.[\w.]+)=(\[[^\]]*\]|\S+)", text)}


if have_game:
    r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "standing_proxies", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check("cargo test -p ss-sandbox --test standing_proxies passes (4 tests: census and carriers, drive, nem levels, zero-carrier identity)", r.returncode == 0 and "4 passed" in r.stdout, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
    fig = figures(r.stdout)
    sub = lambda k: {s: fig[f"q27.{s}.{k}"] for s in ("airport_test_03a", "docksa", "docksb", "docksc", "downtowna", "downtownb", "downtownc", "end_sequencea", "graveyarda", "graveyardb", "powerplanta", "powerplantb")}
    check("census: 269 type-5 entries on the airport, 133 standing in 69 pieces; 210 on docks A, 90 standing in 44 pieces; end_sequence has no pre, post or revealed model (152 standing)",
          (fig["q27.airport_test_03a.type5"], fig["q27.airport_test_03a.standing_entries"], fig["q27.airport_test_03a.pieces"]) == ("269", "133", "69")
          and (fig["q27.docksa.type5"], fig["q27.docksa.standing_entries"], fig["q27.docksa.pieces"]) == ("210", "90", "44")
          and (fig["q27.end_sequencea.pre"], fig["q27.end_sequencea.post"], fig["q27.end_sequencea.shown"], fig["q27.end_sequencea.standing_entries"]) == ("0", "0", "0", "152"))
    check("a third to a half of the type-5 entries of a level with powerplays stands (powerplant A 139 of 272, graveyard A 92 of 204, downtown B 173 of 343)",
          (fig["q27.powerplanta.standing_entries"], fig["q27.powerplanta.type5"], fig["q27.graveyarda.standing_entries"], fig["q27.graveyarda.type5"], fig["q27.downtownb.standing_entries"], fig["q27.downtownb.type5"])
          == ("139", "272", "92", "204", "173", "343"))
    check("gap samples of the open racing line in the level alone: airport 183, docks A 58, powerplant A 66, graveyard A 70; with the carriers 128, 2, 12, 5",
          [sub("gap_samples")[s] for s in ("airport_test_03a", "docksa", "powerplanta", "graveyarda")] == ["183", "58", "66", "70"]
          and [sub("gap_samples_kept")[s] for s in ("airport_test_03a", "docksa", "powerplanta", "graveyarda")] == ["128", "2", "12", "5"])
    kept = sub("kept")
    check("bodies kept: 3 airport, 3 docks A, 3 powerplant A, 2 graveyard A, 1 end_sequence, none on the 7 other subtracks",
          [kept[s] for s in kept] == ["3", "3", "0", "0", "0", "0", "0", "1", "2", "0", "3", "0"], kept)
    check("the carriers are 6 road-swap models (docks A, powerplant A), 2 dam grill proxies, 3 airport stage collisions; none of them is flagged AvoidedByAI except the van of end_sequence",
          (fig["q27.carriers_rdswp"], fig["q27.carriers_grill"], fig["q27.carriers_stage"]) == ("6", "2", "3")
          and {s: v for s, v in sub("avoided_by_ai_carriers").items() if v != "0"} == {"end_sequencea": "1"})
    check("the other subtracks keep every gap sample they had (docks B 96, docks C 95, downtown A 117, B 22, C 25, graveyard B 20, powerplant B 16)",
          [sub("gap_samples_kept")[s] for s in ("docksb", "docksc", "downtowna", "downtownb", "downtownc", "graveyardb", "powerplantb")] == ["96", "95", "117", "22", "25", "20", "16"])
    for lv in ("docks", "graveyard", "powerplant", "airport_test_03"):
        w, bare = float(fig[f"q27.drive.{lv}.low_with"]), float(fig[f"q27.drive.{lv}.low_bare"])
        check(f"{lv}: a car steered along the racing line over the closed gaps stays on the road with the carriers ({w}) and falls without ({bare})", w > -2.5 and bare < -3.5 and int(fig[f"q27.drive.{lv}.along_with"]) >= 79)
    check("a level without carriers (downtown A, docks B) runs bit for bit as the bare level over 600 ticks of a race with the default AI; the 6 nem_* subtracks have no powerplay",
          fig["q27.zero_carrier_identical"] == "2" and fig["q27.nem_subtracks_without_powerplay"] == "6")

    def race(level, rest):
        e = dict(env, AI_LEVEL=level, AI_SUB="a")
        e.pop("AI_REST", None)
        if rest:
            e["AI_REST"] = rest
        r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "ai", "probe", "--", "--ignored", "--nocapture"], cwd=ROOT + "/ss", env=e, capture_output=True, text=True)
        m = {k: v for k, v in re.findall(rf"ai\.probe\.{level}\.a\.(\w+)=(\S+)", r.stdout)}
        return (m.get("first_s"), m.get("last_s"), m.get("respawns")), r.returncode

    expect = {("airport_test_03", ""): ("125.5", "134.7", "11"), ("airport_test_03", "rca00"): ("125.9", "138.4", "10"), ("airport_test_03", "1"): ("126.2", "138.3", "8"),
              ("docks", ""): ("116.7", "128.9", "1"), ("docks", "1"): ("116.7", "128.9", "1"),
              ("graveyard", ""): ("110.1", "121.9", "3"), ("graveyard", "1"): ("109.9", "122.0", "3"),
              ("powerplant", ""): ("120.1", "137.5", "26"), ("powerplant", "1"): ("103.9", "125.8", "1")}
    for (lv, rest), want in expect.items():
        got, rc = race(lv, rest)
        check(f"AI race, {lv} A, AI_REST={rest or 'unset'}: first / last finisher {want[0]} / {want[1]} s, {want[2]} respawns", rc == 0 and got == want, got)

    md5 = lambda p: hashlib.md5(open(os.path.join(ROOT, p), "rb").read()).hexdigest()
    r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "replay", "--test", "race"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check("the replay tests pass and the player-only replays are byte-identical to the ones recorded before Q27 (replay.tsv, race-replay.tsv, native_replay.tsv)",
          r.returncode == 0 and md5("out/first-lap/replay.tsv") == "1d7d9de4c004a4c70628d19ae05ab66d" and md5("out/first-lap/race-replay.tsv") == "5b49f4041a264d033f01890e534c895c"
          and md5("out/first-lap/native_replay.tsv") == "ac8b8645c80ead01c02ebfc9e7a9c8e9", r.stderr[-200:])

rest = rd("ss/ss-powerplay/src/rest.rs")
sim = rd("ss/ss-sandbox/src/sim.rs")
sb = rd("ss/ss-native/src/sandbox.rs")
check("rest.rs keep_carrying: removes the standing bodies that no gap sample's downward ray hits within the depth; sim.rs keeps the shipped default through Some(name) and applies the rule only for None",
      "pub fn keep_carrying" in rest and "if only.is_none()" in sim and "rest.keep_carrying(world, &g, GAP_DEPTH_M)" in sim and "pub const GAP_DEPTH_M: f32 = 1.5;" in sim)
check("ss-native: SS_REST 0 none, 1 carriers, all every powerplay as authored, else a name part; default the airport's terminal (rca00) on airport_test_03 and the carriers on powerplant",
      '"airport_test_03" => Some(Some("rca00".to_owned()))' in sb and '"powerplant" => Some(None)' in sb and 'v != "0"' in sb and '"all"' in sb and 'v != "1"' in sb)
tracked_or_not = [f for f in os.listdir(os.path.join(ROOT, "ss/ss-sandbox/tests")) + os.listdir(os.path.join(ROOT, "ss/ss-driving/tests"))]
check("no leftover debug hook or probe file (Q_DEBUG, q27_probe, q27_dump)", not any("q27_probe" in f or "q27_dump" in f for f in tracked_or_not) and "Q_DEBUG" not in rd("ss/ss-sandbox/tests/standing_proxies.rs"))

w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-powerplay -p ss-sandbox", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-powerplay and ss-sandbox build for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
check("both crates forbid unsafe", all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-powerplay", "ss-sandbox")))

d46, d44 = rd("docs/46-powerplays.md"), rd("docs/44-ai-drivers.md")
check("docs/46 section 6.2 and docs/44 section 5b carry the findings",
      re.search(r"^### 6\.2 .*\(task Q27\)$", d46, re.M) and "**Carriers only (task Q27).**" in d44 and "`AI_REST=all` every definition" in d44 and "check_q27_standing_proxies.py` (Q27)" in d46)
sec = d46.split("### 6.2 ")[1].split("## 7. Rewind")[0]
check("docs/46 section 6.2 uses no first person and tags what it states", not re.search(r"\b(I|we|my|our)\b", sec) and "[obs]" in sec and "[inf]" in sec and "[?]" in sec)
annex = rd("docs/review/17-annexes.md")
n_files = len([f for f in os.listdir(os.path.join(ROOT, "specs/checks")) if f.startswith("check_") and f.endswith(".py")])
m = re.search(r"lists the (\d+) files that existed", annex)
check("the annex lists this check and announces the number of check files", "| `check_q27_standing_proxies.py` |" in annex and m and int(m.group(1)) == n_files, (m and m.group(1), n_files))
done()
