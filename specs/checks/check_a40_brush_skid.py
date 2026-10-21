"""SPEC a40-1: what turns a wall brush into a 40 degree skid with the chassis callback on, and why the AI cars with the callback lost their races (docs/44 section 5g, docs/19 section 7b, docs/25 section 10).

Claims:
  1. Exe, the order of the callback slots: the added dispatcher `0x53c800` calls the filter (slot 5, `[vtbl + 0x14]`), the response (slot 1, `[vtbl + 4]`) only when the reject byte is 0, and writes 1 at `[event + 0x20]` on a
     rejection; the confirmed callback `0x53ce90` calls the event dispatcher `0x53c940` (slot 2, `[vtbl + 8]`) once per point (a byte at `+9`); the removed callback `0x53c9d0` calls the reaction (slot 4, `[vtbl + 0x10]`).
  2. Exe, the world cinfo has `enableToiWeldRejection` = 1 (replayed by check_physics_rest.py); the port's default is on.
  3. Exe, the Drift switch `0xd72640` has one writer, `0x786c1d`, in the stepper `0x786bd0` of a test-run harness that `0x786ea0` runs only with the setting `SSAI/Evolution/Enabled` (the byte `0xd7e3a8`), which no
     params file of the resident archive names: a plain race leaves the switch at 0.
  4. Data, `specs/data/a40/brush_trace.txt`: the jump of the brush is the continuous collision (the whole 25.9 m/s, 40 degrees); its normal is 78 degrees off its triangle's face and 24 degrees off the wall's, the
     triangle shares a vertex with the wall triangles, and the rule of `ccd::weld_rejected` (re-implemented here) drops that candidate and keeps the wall's.
  5. Data, `ghost_toi.txt`: ghost impacts are accepted in every level before the rule (and more with the callback than without), none after; the finishers go from 3, 3, 3, 5, 1 to 7 on the five tracks; `counters.txt`: the
     contact counter of the AI cars reaches 100 and more before the change and stays 0 after; `reject_kinds.txt`: 428 of 429 rejected contacts are floor contacts of non-road materials; `splits.txt`: the vehicle ignoring
     the events, or the listener not rejecting, finish 7 of 7 everywhere.
  6. Data, `ai_physics.txt`: the AI physics files differ from the human's in 103 to 125 keys.
  7. Port: the rule and its switch are in the crate, the listener queues the event of a kept point only, the tests and the wasm32 builds pass.
"""
import math
import os
import re
import sqlite3
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    at = lambda a, m, o="": (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", "")) == (m, o)
    check("0x53cbd0 (added) calls 0x53c800 (0x53ce41); 0x53c800 calls [vtbl + 0x14] (filter, 0x53c8bc, 0x53c8c2), tests the reject byte (0x53c8c4, 0x53c8c7) and only then calls [vtbl + 4] (response, 0x53c8d2, 0x53c8d7); a rejection stores 1 at [event + 0x20] (0x53c8ec, 0x53c92c)",
          at(0x53CE41, "call", "0x53c800") and at(0x53C8BC, "mov", "edx, dword ptr [edx + 0x14]") and at(0x53C8C2, "call", "edx") and at(0x53C8C4, "cmp", "byte ptr [esi], 0") and at(0x53C8C7, "jne", "0x53c8db")
          and at(0x53C8D2, "mov", "edx, dword ptr [eax + 4]") and at(0x53C8D7, "call", "edx") and at(0x53C8EC, "mov", "dword ptr [ebx + 0x20], 1") and at(0x53C92C, "mov", "dword ptr [ebx + 0x20], 1"))
    check("0x53ce90 (confirmed) tests and sets the byte [point + 9] (0x53cf13, 0x53cf17, 0x53cf2c) before it calls 0x53c940 (0x53cf30), which calls [vtbl + 8] (the event, 0x53c9a0, 0x53c9a5 and 0x53c9b4, 0x53c9b9)",
          at(0x53CF13, "cmp", "byte ptr [esi + 9], 0") and at(0x53CF17, "jne", "0x53cf35") and at(0x53CF2C, "mov", "byte ptr [esi + 9], 1") and at(0x53CF30, "call", "0x53c940")
          and at(0x53C9A0, "mov", "edx, dword ptr [edx + 8]") and at(0x53C9A5, "call", "edx") and at(0x53C9B4, "mov", "eax, dword ptr [eax + 8]") and at(0x53C9B9, "call", "eax"))
    check("0x53c9d0 (removed) calls [vtbl + 0x10] (the reaction, 0x53cadb, 0x53cae2 and 0x53caf1, 0x53caf6) and then 0x53d820 (0x53cb06)",
          at(0x53CADB, "mov", "eax, dword ptr [edx + 0x10]") and at(0x53CAE2, "call", "eax") and at(0x53CAF1, "mov", "eax, dword ptr [edx + 0x10]") and at(0x53CAF6, "call", "eax") and at(0x53CB06, "call", "0x53d820"))
    fn = lambda a: c.execute("select max(addr) from functions where addr<=?", (a,)).fetchone()[0]
    check("0x786bd0 is called at 0x786f7f and 0x786ef4 only (the two stepping calls of 0x786ea0 via 0x786d30 and 0x786d70); 0x786ea0 reads 0xd7e3a8 at 0x786ebb, 0x786efb, 0x786f5a and 0x78709f; the only writer of 0xd7e3a8 is 0x786304 inside 0x786300",
          at(0x786F7F, "call", "0x786d30") and at(0x786EF4, "call", "0x786d70") and at(0x786EBB, "cmp", "byte ptr [0xd7e3a8], 0") and at(0x786EFB, "cmp", "byte ptr [0xd7e3a8], 0") and at(0x786F5A, "cmp", "byte ptr [0xd7e3a8], 0")
          and at(0x786304, "mov", "byte ptr [0xd7e3a8], al") and at(0x786300, "mov", "al, byte ptr [esp + 4]")
          and sorted(r[0] for r in c.execute("select src from xrefs where dst=?", (0xD7E3A8,))) == [0x7862B3, 0x7862F0, 0x786304, 0x786EBB, 0x786EFB, 0x786F5A, 0x78709F, 0xB7A960]
          and fn(0x786304) == 0x786300 and fn(0x786EBB) == 0x786EA0)
    key = c.execute("select value from strings where addr=?", (0xC0D898,)).fetchone()
    harness = [r[0] for r in c.execute("select value from strings where addr in (?,?)", (0xC0D754, 0xC0D768))]
    check("0xb7a960 registers 0xd7e3a8 under 'SSAI/Evolution/Enabled' (0xc0d898); these functions are methods of a class named 'cTestResults' (0x786490 returns its name 0xc0d754, 0x7864a2 compares with it) and 0x786bd0 pushes the car list 'Musclecar_01 ... Musclecar_07' (0x786ba7, 0xc0d768): a test-run harness",
          at(0xB7A960, "push", "0xd7e3a8") and at(0xB7A965, "push", "0xc0d898") and at(0xB7A96A, "call", "0x487b40") and key is not None and key[0].startswith("SSAI/Evolution/Enabled")
          and at(0x786490, "mov", "eax, 0xc0d754") and at(0x7864A2, "cmp", "dword ptr [esp + 4], 0xc0d754") and at(0x786BA7, "push", "0xc0d768") and harness[:1] == ["cTestResults"] and any(h.startswith("Musclecar_01 Musclecar_02") for h in harness))
else:
    print("SKIP analysis.sqlite absent")

params = [p for p in os.popen(f"grep -rl 'Evolution/Enabled' '{ROOT}/out/resident' --include=*.params 2>/dev/null").read().split()] if os.path.isdir(os.path.join(ROOT, "out/resident")) else None
if params is not None:
    check("no params file of the resident archive names 'Evolution/Enabled' (the harness switch stays at its BSS 0 in a plain race, so does 0xd72640)", params == [], str(params))
else:
    print("SKIP out/resident absent")

phys = rd("specs/checks/check_physics_rest.py")
check("check_physics_rest.py replays the world cinfo of the exe with enableToiWeldRejection = 1; docs/review/05 lists it as on", 'W["enableToiWeldRejection"] == 1' in phys and "| `enableToiWeldRejection` | **on** | off |" in rd("docs/review/05-physics.md"))


# the rule of ccd::weld_rejected, for the candidate of the trace
def sub(a, b): return [a[i] - b[i] for i in range(3)]
def cross(a, b): return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
def dot(a, b): return sum(x * y for x, y in zip(a, b))
def unit(a): l = math.sqrt(dot(a, a)); return [x / l for x in a]
def neg(a): return [-x for x in a]
def angle(a, b): return math.degrees(math.acos(min(1.0, abs(dot(unit(a), unit(b))))))


def weld_rejected(tri, normal, shared_tris, eye, witness):
    on, same, slack = 1e-3, 0.999, 0.05
    feature = [v for v in tri if math.dist(v, witness) < on]
    if not feature:
        return False
    facing = lambda t: (lambda f: neg(f) if dot(f, sub(eye, witness)) < 0 else f)(unit(cross(sub(t[1], t[0]), sub(t[2], t[0]))))
    faces = [facing(tri)]
    shared = False
    for u in shared_tris:
        if u == tri or not all(v in u for v in feature):
            continue
        shared = True
        f = facing(u)
        if not any(dot(g, f) > same for g in faces):
            faces.append(f)
    m = neg(normal)
    if not shared:
        return False
    if len(faces) == 1:
        return dot(m, faces[0]) < same
    if len(faces) == 2:
        f, g = faces
        ff, fg, gg, mf, mg = dot(f, f), dot(f, g), dot(g, g), dot(m, f), dot(m, g)
        det = ff * gg - fg * fg
        if abs(det) < 1e-6:
            return mf < same
        a, b = (mf * gg - mg * fg) / det, (mg * ff - mf * fg) / det
        r = [m[i] - (f[i] * a + g[i] * b) for i in range(3)]
        return not (math.sqrt(dot(r, r)) < slack and a > -slack and b > -slack)
    return False


tr = rd("specs/data/a40/brush_trace.txt")
nums = lambda s: [float(x) for x in s.split()]
before = nums(re.search(r"^velocity_before (.*)$", tr, re.M).group(1))
after = nums(re.search(r"^velocity_after (.*)$", tr, re.M).group(1))
fwd = nums(re.search(r"^heading_forward (.*)$", tr, re.M).group(1))
dv = [after[i] - before[i] for i in range(3)]
yaw = lambda v: math.degrees(math.atan2(v[2], v[0]))
hspeed = lambda v: math.hypot(v[0], v[2])
check("brush_trace.txt: the velocity of the car turns by 40.2 degrees in one tick (horizontal speed 38.6 to 36.7 m/s) and changes by 25.9 m/s; the contact solver changed no body by more than 8 m/s in that step",
      abs(abs(yaw(after) - yaw(before)) - 40.2) < 0.2 and abs(math.sqrt(dot(dv, dv)) - 25.94) < 0.05 and abs(hspeed(before) - 38.63) < 0.05 and abs(hspeed(after) - 36.68) < 0.05
      and re.search(r"^solver_dv_over_8_mps none$", tr, re.M) is not None)
cands = re.findall(r"^toi_candidate t=([\d.]+) normal (\S+) (\S+) (\S+) tri (.*)$", tr, re.M)
ap = re.search(r"^toi_applied t=([\d.]+) normal (\S+) (\S+) (\S+) vrel ([\d.]+) restitution ([\d.]+)$", tr, re.M)
tris = [[nums(" ".join(t.split()[3 * k:3 * k + 3])) for k in range(3)] for t in (c[4] for c in cands)]
ghost = next(i for i, cnd in enumerate(cands) if cnd[0] == ap.group(1))
gn = [float(cands[ghost][k]) for k in (1, 2, 3)]
wall = nums(re.search(r"^wall_tri (.*)$", tr, re.M).group(1))
wall = [wall[0:3], wall[3:6], wall[6:9]]
pt = nums(re.search(r"^point \S+ \S+ \S+ normal (\S+ \S+ \S+)", tr, re.M).group(1))
face = lambda t: unit(cross(sub(t[1], t[0]), sub(t[2], t[0])))
shared_vertex = [v for v in tris[ghost] if v in wall]
check("brush_trace.txt: the applied impact (t 0.712, closing 15.84 m/s, restitution 0.63, so an impulse of 25.8 m/s) is the later candidate; its normal is 78 degrees off its triangle's face and 24 degrees off the wall's face, which is the normal of the contact points of the step (within 0.5 degrees); the two triangles share the vertex -1143.14 9.17 154.61",
      float(ap.group(5)) == 15.84 and float(ap.group(6)) == 0.63 and abs((1 + 0.63) * 15.84 - 25.8) < 0.1 and abs(angle(gn, face(tris[ghost])) - 77.9) < 0.2 and abs(angle(gn, face(wall)) - 23.9) < 0.2 and angle(pt, face(wall)) < 0.5
      and shared_vertex == [[-1143.14, 9.17, 154.61]])
box_centre = [-1146.03, 9.57, 155.18]
witness = shared_vertex[0]
ghost_dropped = weld_rejected(tris[ghost], gn, [wall, tris[ghost]], box_centre, witness)
noev = nums(re.search(r"^noev_candidate t=\S+ normal (.*)$", tr, re.M).group(1))
check("the rule of ccd::weld_rejected (re-implemented) drops the ghost candidate at the shared vertex (the faces around it: the wall, normal 0.479 0 0.878, and the cap); the candidate of the run that ignores the events is the wall's face normal (within 1 degree), which the rule never drops",
      ghost_dropped and angle(noev, face(wall)) < 1.0)

tab = rd("specs/data/a40/ghost_toi.txt")
rows = {}
for m in re.finditer(r"^(\w+) \| (\w+) \| (\d+) \| (\d+) \| (\d+) \| (\d+) \| (\d) \| (\d+) \| (\S+)$", tab, re.M):
    rows[(m[1], m[2])] = dict(toi=int(m[3]), ga=int(m[4]), gr=int(m[5]), skid=int(m[6]), fin=int(m[7]), resp=int(m[8]), ctr=m[9])
lv = ["downtown", "docks", "graveyard", "powerplant", "airport_test_03"]
col = lambda cfg, k: [rows[(cfg, l)][k] for l in lv]
check("ghost_toi.txt: before the change 26, 15, 18, 22, 31 ghost impacts are accepted per run with the callback and 5, 5, 2, 16, 21 without; with the rule none, and 62, 245, 94, 232, 296 candidates are dropped; 3, 3, 3, 5, 1 finishers before",
      col("head", "ga") == [26, 15, 18, 22, 31] and col("nocb_head", "ga") == [5, 5, 2, 16, 21] and col("weld", "ga") == [0] * 5 and col("both", "ga") == [0] * 5 and col("weld", "gr") == [62, 245, 94, 232, 296]
      and col("head", "fin") == [3, 3, 3, 5, 1] and len(rows) == 30)
check("ghost_toi.txt: the weld rule alone gives 7, 5, 3, 2, 1 finishers, the event change alone 7, 7, 7, 7, 6, both 7, 7, 7, 7, 7 (the AI cars with the callback as many as without); skid onsets 105, 50, 65, 66, 75 before and 35, 2, 3, 21, 64 after; the contact counter at most 4 after",
      col("weld", "fin") == [7, 5, 3, 2, 1] and col("events", "fin") == [7, 7, 7, 7, 6] and col("both", "fin") == [7] * 5 and col("nocb_head", "fin") == [7] * 5
      and col("head", "skid") == [105, 50, 65, 66, 75] and col("both", "skid") == [35, 2, 3, 21, 64] and max(int(x) for x in col("both", "ctr")) <= 4)
ct = rd("specs/data/a40/counters.txt")
series = lambda tag: {int(m[1]): [int(x) for x in m[2].split()] for m in re.finditer(rf"^{tag} body (\d+) (.*)$", ct, re.M)}
hd, a4 = series("head"), series("a40")
check("counters.txt: on graveyard the contact counter of six of the seven AI cars is 100 or more at the end of the run before the change (24 to 549 over the run), the human's and all the cars' counters are 0 after",
      sum(1 for b, s in hd.items() if b != 35 and s[-1] >= 100) == 6 and max(max(s) for s in hd.values()) == 552 and hd[35] == [0] * len(hd[35]) and all(max(s) == 0 for s in a4.values()) and len(a4) == 8, str({b: max(s) for b, s in hd.items()}))
rk = rd("specs/data/a40/reject_kinds.txt")
rej = [(m[1], m[2], int(m[3])) for m in re.finditer(r"^(\d+) \| (\w+) \| true \| (\d+)$", rk, re.M)]
check("reject_kinds.txt: 429 contacts rejected in 120 s of graveyard, 428 of them floor contacts of the materials 1, 3 and 10 (none of 14 to 23)",
      sum(n for _, _, n in rej) == 429 and sum(n for _, k, n in rej if k == "floor") == 428 and {m for m, _, _ in rej} == {"1", "3", "10"})
sp = rd("specs/data/a40/splits.txt")
sv = lambda name: [int(re.match(r"\d", x.strip())[0]) for x in re.search(rf"^{re.escape(name)} \| (.*)$", sp, re.M).group(1).split("|") if re.match(r"\d", x.strip())]
check("splits.txt: with the weld rule on and the events queued, the vehicle ignoring the events and the listener not rejecting both finish 7 of 7 on five tracks; the complete callback 7, 5, 3, 2, 1; no friction and restitution 4, 4, 1, 3, 2",
      sv("the vehicle ignores the events (NOEV)") == [7] * 5 and sv("the listener does not reject (NOREJ)") == [7] * 5 and sv("callback complete") == [7, 5, 3, 2, 1] and sv("the listener sets no friction nor restitution (NOFR)") == [4, 4, 1, 3, 2])
ai = rd("specs/data/a40/ai_physics.txt")
diffs = [int(m[1]) for m in re.finditer(r"^(?:ai\w+|supercar_01) \| (\d+) \| 35\d$", ai, re.M)]
check("ai_physics.txt: the nine AI physics files and supercar_01 differ from musclecar_01 in 103 to 125 of 352 or 353 keys", len(diffs) == 10 and min(diffs) == 103 and max(diffs) == 125)

cc = rd("ss/ss-physics/src/ccd.rs")
cfg = rd("ss/ss-physics/src/config.rs")
fe = rd("ss/ss-driving/src/chassis_feed.rs")
check("ss-physics: WorldConfig::toi_weld_rejection defaults to true and the sweep calls weld_rejected on mesh triangles; the crate does no I/O and reads no environment",
      "toi_weld_rejection: true," in cfg and "weld_rejected(tri, w, n, ca.tf.pos, &theirs)" in cc and "fn weld_rejected(" in cc and "std::env" not in cc and "eprintln" not in cc)
check("ss-driving: ChassisListener::contact_added queues the event of a point only when the filter did not reject it, and the unit test says why",
      re.search(r"let gate = judge\(&mut s, self\.car, e, material\);\s*if !e\.reject \{\s*s\.added\.push\(\(e\.clone\(\), gate\)\);", fe) is not None and "fn a_rejected_point_queues_no_event()" in fe)
docs44, docs19, docs25 = rd("docs/44-ai-drivers.md"), rd("docs/19-vehicle-collisions.md"), rd("docs/25-physics-crate.md")
check("docs: docs/44 section 5g, docs/19 section 7b and docs/25 section 10 carry the account; the A39 open question points to it",
      "### 5g. A40: the wall brush that turns into a skid" in docs44 and "## 7b. A rejected point has no event" in docs19 and "WorldConfig::toi_weld_rejection" in docs25 and "found at A40, section 5g" in docs44)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args, cwd=ROOT + "/ss": subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-physics", "--test", "toi_weld", "--test", "scenarios"])
check("cargo test -p ss-physics --test toi_weld --test scenarios: the shared edge of a flush wall gives no impact, a free edge keeps its impact, a fast box still stops at a mesh wall", r.returncode == 0 and "test result: ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-driving", "--lib", "--test", "crash_scenario"])
check("cargo test -p ss-driving --lib --test crash_scenario: a rejected point queues no event; the callbacks still replay", r.returncode == 0 and "FAILED" not in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "g35_wrecks", "--test", "h36_collision", "--test", "pp_ai", "--test", "wreck", "--test", "survival"])
check("cargo test -p ss-sandbox --test g35_wrecks --test h36_collision --test pp_ai --test wreck --test survival: the human's behaviour and the pinned AI-only figures", r.returncode == 0 and "FAILED" not in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-physics", "-p", "ss-vehicle", "-p", "ss-driving"])
check("cargo check --target wasm32-unknown-unknown for ss-physics, ss-vehicle and ss-driving", r.returncode == 0, (r.stdout[-200:] + r.stderr[-300:]).replace("\n", " "))
done()
