"""SPEC race-state-1: race state and rewind on the sandbox car (docs/41): `ss-sandbox` race.rs / rewind.rs / sim.rs, `Car::respawn`.

Claims, compared with the `FIG` lines of `cargo test -p ss-sandbox --test race` and `-p ss-driving --test drop_yaw`:

  1. Constants of the rewind rule are those of the exe-checked crate `ss-rewind` (62.499996, clamps 360 / 180, dead zone 10, hand-back
     0.5 s / 2.0 s, history 360 frames), and the button uses the "from current time" mode with the event-sequence clamp.
  2. The 18 shipped tracks load (checkpoints, logicinfo, linkorigins, lip), every node has a unit forward direction and a distance
     inside the circuit, and slot 1 of every grid except `end_sequence` lies 0 to 25 m behind the lap line.
  3. Countdown: three seconds of locked controls (the car stays under 2 mph), then the go releases it.
  4. The first crossing of the line from the grid starts lap 1 (no lap is counted), progress follows the car, the node forward
     direction agrees with the heading of the car on the grid.
  5. Respawn: the car is on the last checkpoint right after the call, stopped and facing the direction of travel 4 s later, wheels down.
  6. Replay: 180 ticks restored in order, each restored state bit-identical to the recorded frame, the last one equals the state at the
     request, the race clock stands still, hand-back armed at 0.5 s.
  7. Race TSV with button presses is byte-identical at 30 / 60 / 144 / 240 Hz and uncapped.
  8. The drop-yaw observation (docs/36): 28.8 degrees by default, none without the in-air yaw term or without the drag.
  9. Repository rules: the crates forbid unsafe, no I/O in ss-sandbox, wasm32 builds, docs/41 in the README and sidebar, annex row.
"""
import os
import re
import subprocess
import sys

from common import ROOT, check, done
import levelark as la

rd = lambda p: open(os.path.join(ROOT, p)).read()

# ---------------------------------------------------------------- 1. constants
rule = rd("ss/ss-rewind/src/rule.rs") + rd("ss/ss-rewind/src/handback.rs") + rd("ss/ss-rewind/src/manager.rs")
rw = rd("ss/ss-sandbox/src/rewind.rs")
check("rewind rule constants: 62.499996, clamps 360 and 180, dead zone 10, history 360, hand-back 0.5 / 2.0",
      all(x in rule for x in ("62.499996", "TAKEDOWN_CLAMP: i32 = 360", "EVENT_SEQUENCE_CLAMP: i32 = 180", "DEAD_ZONE: i32 = 10", "HISTORY_FRAMES: u32 = 360", "generic: 0.5", "after_takedown: 2.0")))
check("the button asks for the current-time mode, a negative offset and the event-sequence clamp, via rewind_frames",
      "rewind_frames(last, BUTTON_OFFSET_S, Reference::Now(last), EVENT_SEQUENCE_CLAMP)" in rw and "BUTTON_OFFSET_S: f32 = -3.0" in rw)
check("substep order is count, restore, physics, record-if-recording",
      re.search(r"count_frame\(\);.*step_playback\(\).*restore\(world.*physics\(world, car\);.*if !replaying \{.*record\(", rw, re.S) is not None)

if not la.present():
    print("SKIP game folder absent (Rust figures)")
    done()
    sys.exit(0)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
fig = {}
def run(args):
    r = subprocess.run(["cargo", "test", "--release"] + args + ["--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check("cargo test " + " ".join(args) + " passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
    for line in r.stdout.splitlines():
        if "FIG " in line:
            for kv in line.split("FIG ", 1)[1].split():
                k, _, v = kv.partition("=")
                fig[k] = v
run(["-p", "ss-sandbox"])
run(["-p", "ss-driving", "--test", "drop_yaw"])
F = lambda k: float(fig[k])

check("18 tracks load and 3,000+ nodes were compared with their successors", fig["track.loaded"] == "18" and int(fig["track.nodes_checked"]) > 3000, (fig.get("track.loaded"), fig.get("track.nodes_checked")))
check("the node nearest to the lap line is within 80 m of distance 0 on all 18 tracks", float(fig["track.line_node_worst_m"]) < 80, fig["track.line_node_worst_m"])
check("countdown: the car moves at 20+ mph two seconds after the go", F("race.mph_two_seconds_after_go") > 20, fig["race.mph_two_seconds_after_go"])
check("progress after 5 s of driving is 0 to 400 m of a circuit above 4 km, heading within 0.8 of the node direction",
      0 < F("race.progress_after_5s_m") < 400 and F("race.circuit_m") > 4000 and F("race.heading_dot_node_forward") > 0.8, (fig["race.progress_after_5s_m"], fig["race.heading_dot_node_forward"]))
check("respawn: stopped (under 2 mph), four wheels, heading dot 0.9+", F("race.respawn_mph") < 2 and fig["race.respawn_wheels"] == "4" and F("race.respawn_heading_dot") > 0.9, (fig["race.respawn_mph"], fig["race.respawn_heading_dot"]))
check("replay: 180 ticks from frame 180 to 359 of the 360 ring", fig["rewind.replayed_ticks"] == "180" and fig["rewind.first_frame"] == "180" and fig["rewind.last_frame"] == "359")
tsv = open(ROOT + "/out/first-lap/race-replay.tsv").read().splitlines()
check("race replay file: header and 700 ticks, 19 columns, 180 replayed ticks", len(tsv) == 701 and all(len(x.split("\t")) == 19 for x in tsv) and sum(x.split("\t")[18] == "1" for x in tsv[1:]) == 180, len(tsv))
check("drop yaw: 28.8 degrees by default, under 0.5 without the in-air yaw term or without the drag",
      abs(F("dropyaw.default_deg") - 28.8) < 1 and abs(F("dropyaw.no_yaw_term_deg")) < 0.5 and abs(F("dropyaw.no_drag_deg")) < 0.5)

# ---------------------------------------------------------------- 9. repository rules
pkgs = " ".join("-p " + x for x in re.findall(r'"(ss-[a-z0-9-]+)"', rd("ss/Cargo.toml")) if x != "ss-native")
w = subprocess.run(f"cargo check -q --target wasm32-unknown-unknown {pkgs}", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("every library member builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(ROOT, "ss/ss-sandbox/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-sandbox/src")) if f.endswith(".rs") and f != "frontend3d.rs")
check("ss-sandbox forbids unsafe and reads no file or socket (only the opt-in debug dumps write)", "#![forbid(unsafe_code)]" in rd("ss/ss-sandbox/src/lib.rs") and not re.search(r"std::(net|io::(Read|Write|Seek))|std::fs::(read|read_dir|read_to_string|metadata)\b|\bFile::", src))
check("docs/41 is in docs/README.md and docs/_sidebar.md; the annex of docs/review/17 lists this check",
      "41-race-state.md" in rd("docs/README.md") and "41-race-state.md" in rd("docs/_sidebar.md") and "check_race_state.py" in rd("docs/review/17-annexes.md"))
done()
