"""SPEC h36-collision-feel-1: a rail contact of the free-drive slice goes through the chassis collision callback (docs/19 section 7), task H36.

Claims:
  1. The response `0x8c6e10` gives a chassis-against-scenery point in the normal state no friction and no restitution (constructor words 0), the layer table gives
     type 2 for layers 9 and 3, and the golden rows of the response include such points.
  2. `ss-sandbox/tests/h36_collision.rs` (needs the game folder): the D4 keys scrape at a speed ratio above 0.7 in the contact tick and 15 ticks later (before the change 0.49
     then 0.22), a 51.7 mph rail hit does not wreck and a 57.1 mph one does.
  3. The hook is in `Sim::build` for the sliced car only; docs/19 section 7 and the annex row exist.
"""
import os
import re
import subprocess

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()

resp = rd("ss/ss-vehicle/src/chassis_response.rs")
check("ResponseCfg::default leaves the five scenery words (rest, lean, flat for types 2 and 5) at 0.0", "f: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.0, 0.025, 0.2]" in resp)
rows = [l for l in rd("specs/data/vehicle-golden-callbackresp.tsv").splitlines() if l.startswith("in ")]
scenery = [l for l in rows if re.search(r"itype=0000000[25] ", l) and "istate=0000001d" in l]
check("the golden file of the response has rows of type 2 or 5 in the normal state (scenery points)", len(rows) > 100 and len(scenery) > 0, f"{len(scenery)} of {len(rows)}")

sim = rd("ss/ss-sandbox/src/sim.rs")
check("Sim::build attaches the chassis callback to the car of a slice without a race", re.search(r"if race\.is_none\(\) \{\s*car\.enable_contacts\(&mut level\.world, &level\.materials\);", sim) is not None)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "h36_collision", "--", "--nocapture"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
out = r.stdout + r.stderr
fig = {m.group(1): m.group(2) for m in re.finditer(r"FIG h36\.(\w+) (.*)", out)}
check("cargo test -p ss-sandbox --test h36_collision passes", r.returncode == 0, out[-200:].replace("\n", " "))
if "d4" in fig:
    v = {k: float(x) for k, x in re.findall(r"(before|tick|after15)=([\d.]+)", fig["d4"])}
    check("D4 keys: speed 36.9 mph before, ratio in the contact tick and 15 ticks later above 0.7 (0.49 and 0.22 before the change)",
          v["tick"] / v["before"] > 0.7 and v["after15"] / v["before"] > 0.7, fig["d4"])
    w = fig["wreck"]
    check("wreck bracket: 51.7 mph scrapes, 57.1 mph wrecks", "wrecked=false hard" in w and w.rstrip().endswith("wrecked=true"), w)
else:
    print("SKIP game folder absent")

d19 = rd("docs/19-vehicle-collisions.md")
sec = d19.split("## 7. A rail contact is judged")[1].split("\n## ")[0] if "## 7. A rail contact is judged" in d19 else ""
check("docs/19 section 7 exists, no first person there", bool(sec) and not re.search(r"\b(I|we|my|our)\b", sec))
check("the annex lists this check", "check_h36_collision_feel.py" in rd("docs/review/17-annexes.md"))
done()
