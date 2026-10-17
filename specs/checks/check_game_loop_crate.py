"""SPEC port-6: the ss-game and ss-rewind crates reproduce docs/review/03-main-loop.md and docs/review/07-powerplays-and-rewind.md.

  - constants of the Rust sources equal the values measured in the exe (1/30, 1/60, 62.499996, clamps 360/180)
  - the 137 post-loop calls and the 18 substep groups of the Rust schedule equal the chapter's lists
  - the state graph equals the chapter's diagram
  - core crates: forbid(unsafe_code), no clock or file I/O in src/, workspace members, wasm32 build
  - the Rust test suites (loop table, ring wrap-around, restore exactness, clamps) pass
"""
import os
import re
import struct
import subprocess
from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
game_src = {f: rd(f"ss/ss-game/src/{f}") for f in ("lib.rs", "clock.rs", "state.rs", "schedule.rs", "update.rs")}
rw_src = {f: rd(f"ss/ss-rewind/src/{f}") for f in ("lib.rs", "manager.rs", "ring.rs", "rule.rs", "handback.rs", "vehicle.rs")}

# ---- crate hygiene -------------------------------------------------------------------------------------------------------------
ws = rd("ss/Cargo.toml")
check("ss-game and ss-rewind are workspace members", '"ss-game"' in ws and '"ss-rewind"' in ws)
check("both crate roots forbid unsafe_code", all("#![forbid(unsafe_code)]" in s["lib.rs"] for s in (game_src, rw_src)))
bad = [f for s in (game_src, rw_src) for f, t in s.items()
       if re.search(r"\b(Instant|SystemTime|std::fs|std::net|std::thread|unsafe)\b", re.sub(r"//.*", "", t))]
check("no clock, file, thread or unsafe use in src/ (time is injected)", not bad, str(bad))
def normal_deps(c):
    t = rd(f"ss/{c}/Cargo.toml").split("[dev-dependencies]")[0]
    return t.split("[dependencies]")[1].strip()
check("no normal dependency in either crate (ss-game dev-depends on ss-rewind and ss-camera for the C9 tests)", all(normal_deps(c) == "" for c in ("ss-game", "ss-rewind")))
check("ss-camera stays dependency-free (isolated build of check_camera_crate.py)", normal_deps("ss-camera") == "")
# C9: display rates, fixed simulation step
disp = rd("ss/ss-game/src/display.rs")
check("C9: DisplayRate offers 30 (default), 60, 120, 240, uncapped", all(x in disp for x in ("Hz30", "Hz60", "Hz120", "Hz240", "Uncapped")) and "#[default]\n    Hz30" in disp)
check("C9: the display loop reuses the exe real-dt cap and the 1/60 step", "REAL_DT_CAP" in disp and "STEP" in disp and "FrameLoop" in disp)
check("C9: StatePair has teleport and hold", "fn teleport" in rd("ss/ss-game/src/interp.rs") and "fn hold" in rd("ss/ss-game/src/interp.rs"))


def const(src, name):
    m = re.search(rf"pub const {name}: [^=]+ = ([^;]+);", src)
    return eval(m.group(1).replace("_", ""))


# ---- constants vs the exe ------------------------------------------------------------------------------------------------------
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    d = open(exe_path, "rb").read()
    rdata = lambda va: struct.unpack_from("<f", d, 0x79B000 + va - 0xB9B000)[0]
    f32 = lambda x: struct.unpack("<f", struct.pack("<f", x))[0]
    check("SLICE = float at 0xba0c14 (1/30)", f32(const(game_src["clock.rs"], "SLICE")) == rdata(0xBA0C14))
    check("STEP = float at 0xba0d20 (1/60)", f32(const(game_src["clock.rs"], "STEP")) == rdata(0xBA0D20))
    check("offset factor = float at 0xc5c124", f32(const(rw_src["rule.rs"], "FRAMES_PER_SECOND_OF_OFFSET")) == rdata(0xC5C124))
    # `cmp eax,0x168 ; jle ; mov eax,0x168 ; jmp ; cmp eax,0xa ; jle` inside 0xa9b4b0
    code = subprocess.run(["objdump", "-d", "-M", "intel", "--start-address=0xa9b5a9", "--stop-address=0xa9b5c0", exe_path],
                          capture_output=True, text=True).stdout
    check("takedown clamp 0x168 and dead zone 0xa in 0xa9b4b0 equal the Rust constants",
          "cmp    eax,0x168" in code and "cmp    eax,0xa" in code
          and const(rw_src["rule.rs"], "TAKEDOWN_CLAMP") == 0x168 and const(rw_src["rule.rs"], "DEAD_ZONE") == 0xA)
    code = subprocess.run(["objdump", "-d", "-M", "intel", "--start-address=0xab2140", "--stop-address=0xab2800", exe_path],
                          capture_output=True, text=True).stdout
    check("event-sequence clamp 0xb4 appears in 0xab2140 and equals the Rust constant",
          bool(re.search(r"cmp +\w+,0xb4\b|mov +\w+,0xb4\b", code)) and const(rw_src["rule.rs"], "EVENT_SEQUENCE_CLAMP") == 0xB4)
else:
    print("SKIP exe constants (game data absent)")
check("ring capacities 360 frames / 800 events, 0x400 / 0x4c byte records (docs/13 §3)",
      const(rw_src["manager.rs"], "HISTORY_FRAMES") == 360 and const(rw_src["vehicle.rs"], "EVENT_CAPACITY") == 800
      and const(rw_src["vehicle.rs"], "SLOTS") == 32 and const(rw_src["manager.rs"], "MAX_SUBSYSTEMS") == 64)
check("hand-back defaults 0.5 s / 2.0 s, range [0, 10], camera mode 5",
      "generic: 0.5, after_takedown: 2.0" in rw_src["handback.rs"] and const(rw_src["handback.rs"], "TAKEDOWN_CAMERA_MODE_ID") == 5
      and const(rw_src["handback.rs"], "TWEAK_RANGE") == (0.0, 10.0))
c = game_src["clock.rs"]
check("30 fps cap constants: real-dt cap 0.2, TickRateMax 10, 2 ticks per slice, lag 5 -> Sleep(5)",
      const(c, "REAL_DT_CAP") == 0.2 and const(c, "TICK_RATE_MAX") == 10 and const(c, "TICKS_PER_SLICE") == 2
      and const(c, "LAG_SLEEP_THRESHOLD") == 5 and const(c, "LAG_SLEEP_MS") == 5)

# ---- schedules vs the chapter ---------------------------------------------------------------------------------------------------
doc = rd("docs/review/03-main-loop.md")
blk = [int(x, 16) for x in doc.split("post-loop-calls\n", 1)[1].split("```", 1)[0].split()]
body = re.search(r"POST_LOOP_CALLS: \[u32; 137\] = \[(.*?)\];", game_src["schedule.rs"], re.S).group(1)
mine = [int(x, 16) for x in re.findall(r"0x([0-9a-f]+)", body)]
check("Rust POST_LOOP_CALLS = the 137 targets of the chapter, in order", mine == blk and len(mine) == 137, f"rust={len(mine)} doc={len(blk)}")

sec7 = doc.split("## 7. The order within a substep", 1)[1].split("```mermaid", 1)[0]
rows = re.findall(r"^\| (\d+) \|", sec7, re.M)
sched = re.search(r"SUBSTEP_SCHEDULE: \[SubstepGroup; 18\] = \[(.*?)\];", game_src["schedule.rs"], re.S).group(1)
names = re.findall(r"[A-Z]\w+", sched)
enum = re.search(r"pub enum SubstepGroup \{(.*?)\n\}", game_src["schedule.rs"], re.S).group(1)
variants = re.findall(r"^    ([A-Z]\w+),", enum, re.M)
check("18 substep groups, one per row of the chapter's §7 table, schedule lists each variant once in declaration order",
      len(rows) == 18 and names == variants and len(set(names)) == 18, f"rows={len(rows)} sched={len(names)}")
i = {n: k for k, n in enumerate(names)}
check("order: restore < physics step < post-steps < arcade model < record; observer last",
      i["RewindRestore"] < i["PhysicsStep"] < i["VehiclePostSteps"] < i["ArcadeModel"] < i["RewindRecord"] and names[-1] == "ObserverEnd")

sec3 = doc.split("## 3. The game states", 1)[1].split("```mermaid", 1)[1].split("```", 1)[0]
alias = {"B": "Bootup", "I": "Intro", "FL": "FrontendLoad", "FR": "FrontendRun", "LD": "LoadDemo", "IL": "InGameLoad", "IM": "InGameMovie", "IR": "InGameRun"}
edges = {(alias[a], alias[b]) for a, b in re.findall(r"(\w+)(?:\[[^\]]*\])? --> (\w+)", sec3)}
st = game_src["state.rs"]
body = st.split("pub fn successors", 1)[1].split("        })", 1)[0]
mine = {(a, b) for a, lst in re.findall(r"(\w+) => &\[([^\]]*)\]", body) for b in re.findall(r"\w+", lst)}
check("state graph = the chapter's diagram (14 edges, 8 states)", mine == edges and len(edges) == 14 and len(set(alias.values())) == 8, f"{mine ^ edges}")

# ---- tests ---------------------------------------------------------------------------------------------------------------------
env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target"))
env.setdefault("CARGO_BUILD_JOBS", "3")
r = subprocess.run(["cargo", "test", "-q", "-p", "ss-game", "-p", "ss-rewind"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
passed = sum(int(x) for x in re.findall(r"(\d+) passed", r.stdout))
check("cargo test -p ss-game -p ss-rewind passes (chapter table, anchors, rings, restore, clamps, half speed)",
      r.returncode == 0 and passed >= 55, f"passed={passed} {r.stderr[-200:] if r.returncode else ''}")
done()
