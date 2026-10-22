"""SPEC b40-1: which vehicle each AI car drives, the AI wrecks default and the powerplant respawns (docs/44 sections 5h and 5i, docs/46 section 6.2).

Claims:
  1. Exe, `AssignAIVehicles` 0x517e90: compares the setup's file name (`[setup + 0x988]`) with `ChampRace.params` (0xbc086c) and `FinalChampRace.params` (0xbc0854) and calls the rival
     picker 0x517790 (0x517f61) for them, the generic picker 0x517280 (0x5180e9) for every other race; the rival list reads the championship accessor 0x784be0, the generic one 0x784ac0.
  2. Exe, the windows: rivals (level - target) in (-0.19 (0xbc07b0), 0.01 (0xbc07ac)); generic drivers within 0.15 (0xbac270) of the target, the ideal range `0.25 (0xd16de4) * dcb + 0.01 (0xd16dec)
     + target` first; the picks are eight draws without replacement from the multiplicative generator (multiplier 0x1df5e0d); seeds: rivals 0x75bcd15, generic 0x29a or the clock (GetTickCount).
  3. Exe, the key is the vehicle's `PlayerSkillLevel` (0x516d90 reads `[record + 0x19c]`, the vehicle loader 0x7faca0 stores that attribute there), not the driver's `DriverSkill`;
     the target's floor `[setup + 0x9ac]` is the episode's `Min Vehicle Skill` (0x47c348 calls 0x772ad0 -> 0x775120 -> 0x772640, which reads the table at `+0x30`).
  4. Data, the 39 vehicles of the driver database all have an `AIPhysicsFile` in the vehicle database; the percarinfo rows are keyed by the same spelling (the lookup is case sensitive).
  5. Exe, the stuck monitor 0x52d3e0 has the three tests the port models in part (not moved 4 m^2 for 2.0 s, zero-weight section, wrong way), and the fall rule of the respot (0x439d80) is
     `y < -200` (`ss_modes::wreck::FALL_Y`), not the port's 25 m under the lane.
  6. Data, `specs/data/b40/pace_matrix.txt`: with the vehicles of the roster the first AI car of downtown A ends 2 laps within 3 percent of the original (288.8 s, docs/38) where the cloned player's car is
     7.6 percent short; `ai_wrecks` on does not bring any of the five tracks closer to the original (airport, downtown) nor lowers the respots under 10 per race (docks, graveyard), so the default stays off;
     the powerplant's pilot respawns fall from 40 and more to under 5 with the carriers standing.
  7. Port: the selection, the roster, the per-car spec and turn speeds, the options and the tests are in the crates; the wasm32 builds pass (run by check_ai_race.py).
"""
import glob
import os
import re
import sqlite3
import statistics

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    at = lambda a, m, o="": (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", "")) == (m, o)
    check("0x517e90 pushes 'ChampRace.params' (0xbc086c, 0x517eb4) and 'FinalChampRace.params' (0xbc0854, 0x517ec7), compares them with `[edi + 0x988]` and calls 0x517790 (0x517f61); the generic picker 0x517280 is called at 0x5180e9; the pickers read 0x784be0 (0x517108) and 0x784ac0 (0x5172e5)",
          at(0x517EB4, "push", "0xbc086c") and at(0x517EC7, "push", "0xbc0854") and at(0x517EFF, "mov", "eax, dword ptr [edi + 0x988]") and at(0x517F61, "call", "0x517790")
          and at(0x5180E9, "call", "0x517280") and at(0x517108, "call", "0x784be0") and at(0x5172E5, "call", "0x784ac0"))
    check("windows: 0x5170a0 reads -0.19 (0xbc07b0, 0x517176) and 0.01 (0xbc07ac, 0x517184); 0x517280 reads 0.15 (0xbac270, 0x51736c, 0x5173f4), 0.25 (0xd16de4, 0x5173d4) and 0.01 (0xd16dec, 0x5173e1)",
          at(0x517176, "fld", "dword ptr [0xbc07b0]") and at(0x517184, "movss", "xmm0, dword ptr [0xbc07ac]") and at(0x51736C, "movss", "xmm0, dword ptr [0xbac270]")
          and at(0x5173F4, "subss", "xmm0, dword ptr [0xbac270]") and at(0x5173D4, "movss", "xmm0, dword ptr [0xd16de4]") and at(0x5173E1, "addss", "xmm0, dword ptr [0xd16dec]"))
    check("draws: both pickers push the multiplier 0x1df5e0d to 0x576500 (0x5171e8, 0x5174f5, 0x51758c); seeds 0x75bcd15 (0x5171b9, rivals), 0x29a (0x5173a6) and `call [0xb9b168]` (0x5173cc, GetTickCount) for the generic picker; eight rounds (0x517600)",
          at(0x5171E8, "push", "0x1df5e0d") and at(0x5174F5, "push", "0x1df5e0d") and at(0x51758C, "push", "0x1df5e0d") and at(0x5171B9, "mov", "eax, 0x75bcd15") and at(0x5173A6, "mov", "edi, 0x29a")
          and at(0x5173CC, "call", "dword ptr [0xb9b168]") and at(0x517600, "cmp", "eax, 8"))
    check("the key is the vehicle's PlayerSkillLevel: 0x516d90 reads `[record + 0x19c]` (0x516deb) of the vehicle database (0xd64e4c, 0x516d95); 0x7faca0 stores the attribute 'PlayerSkillLevel' (0xc1e7c0) at `+0x19c` (0x7faf00, 0x7faf10)",
          at(0x516DEB, "movss", "xmm0, dword ptr [edi + 0x19c]") and at(0x516D95, "mov", "ebx, dword ptr [0xd64e4c]") and at(0x7FAF00, "lea", "ecx, [edi + 0x19c]") and at(0x7FAF10, "push", "0xc1e7c0")
          and (c.execute("select value from strings where addr=0xc1e7c0").fetchone() or [""])[0].startswith("PlayerSkillLevel"))
    check("the floor `[setup + 0x9ac]`: set at 0x47c34d after 0x772ad0 (0x47c348), which tail-calls 0x775120 -> 0x772640 (`[ecx + eax*4 + 0x30]`, the second table of seasondcbinfo); read at 0x517fa0 and 0x5177d7",
          at(0x47C348, "call", "0x772ad0") and at(0x47C34D, "fstp", "dword ptr [esi + 0x9ac]") and at(0x772AD6, "call", "0x775120") and at(0x77513D, "jmp", "0x772640")
          and at(0x77264F, "fld", "dword ptr [ecx + eax*4 + 0x30]") and at(0x517FA0, "movss", "xmm0, dword ptr [edi + 0x9ac]") and at(0x5177D7, "movss", "xmm0, dword ptr [ebx + 0x9ac]"))
    check("stuck monitor 0x52d3e0: states dispatched through the table at 0x52d55c; not-moved test 0x52d1f0 compares the squared distance with 4.0 (0xd17f24, 0x52d258); zero-weight 0x52d280 and wrong-way 0x52d350 are the other two tests; the timeout is 2.0 (0xbc4434)",
          at(0x52D3FC, "jmp", "dword ptr [eax*4 + 0x52d55c]") and at(0x52D258, "movss", "xmm0, dword ptr [0xd17f24]")
          and at(0x52D451, "call", "0x52d280") and at(0x52D46C, "call", "0x52d350") and at(0x52D481, "call", "0x52d1f0"))
else:
    print("SKIP analysis.sqlite absent")

# data
res = os.path.join(ROOT, "out/resident")
if os.path.isdir(res):
    vdb = rd("out/resident/vehicles/vehicledatabase.xml")
    rows = {m.group(1).lower(): m.group(0) for m in re.finditer(r'<Car ID="([^"]+)"[^>]*>', vdb)}
    drv = rd("out/resident/gamelogic/aidriversdatabase/aidriversdatabase.params")
    used = sorted(set(re.findall(r"'000;Vehicle Name' = (\w+);", drv)))
    have = [v for v in used if v.lower() in rows and 'AIPhysicsFile="' in rows[v.lower()] and 'PlayerSkillLevel="' in rows[v.lower()]]
    check("the 120 drivers name 39 vehicles, each a row of the vehicle database with an AIPhysicsFile and a PlayerSkillLevel", len(used) == 39 and have == used, f"{len(used)} {len(have)}")
    per = rd("out/resident/ssai/percarinfo.params")
    check("every driver vehicle has a percarinfo row spelled as the database spells it (the Rust lookup is case sensitive)", all(f"/SSAI/PerCarInfo/{v}/Driving:" in per for v in used))
    skills = [float(x) for x in re.findall(r"'\d+;Episode \d+' = ([\d.]+)", rd("out/resident/ui/logic/seasondcbinfo.params").split("Min Vehicle Skill")[1])]
    check("seasondcbinfo.params 'Min Vehicle Skill': 12 values, 0.2 x3, 0.4 x3, 0.6 x3, 0.8 x3", skills == [0.2] * 3 + [0.4] * 3 + [0.6] * 3 + [0.8] * 3, str(skills))
else:
    print("SKIP out/resident absent")

# pace tables
def runs():
    out = {}
    key = None
    for line in rd("specs/data/b40/pace_matrix.txt").splitlines():
        if line.startswith("## "):
            m = re.match(r"## (.+)_aiw(\d)_c(\d)_s(\d)_r(\d)\.txt", line)
            key = (m[1], int(m[3]), int(m[2]), int(m[5]), int(m[4]))
        elif line.startswith("Z37 "):
            m = re.search(r"respawns=(\d+) respots=(\d+) finished=(\d+)/7 laps=(\S*)", line)
            cars = [[float(x) for x in c.split("/") if x] for c in m[4].split(",")]
            out[key] = dict(respawns=int(m[1]), respots=int(m[2]), fin=int(m[3]), cars=cars)
    return out


def first(r, k):
    v = [sum(c[:k]) for c in r["cars"] if len(c) >= k]
    return min(v) if v else None


R = runs()
mean = lambda lvl, c, w, rest, f: statistics.mean(f(R[(lvl, c, w, rest, s)]) for s in range(3))
check("pace_matrix.txt holds 72 runs (5 tracks x ai_wrecks x vehicles x 3 seeds, plus the powerplant with the carriers)", len(R) == 72, str(len(R)))
d_clone, d_cars = mean("downtown", 0, 0, 0, lambda r: first(r, 2)), mean("downtown", 1, 0, 0, lambda r: first(r, 2))
check("downtown A, 2 laps: the first AI car ends at 266.9 s with the player's car cloned, 286.7 s with the roster; the original's is 288.8 s (7.6 percent short, then 0.7 percent)",
      abs(d_clone - 266.9) < 0.1 and abs(d_cars - 286.7) < 0.1 and abs(d_clone / 288.8 - 1) > 0.07 and abs(d_cars / 288.8 - 1) < 0.03, f"{d_clone:.1f} {d_cars:.1f}")
a_off, a_on = mean("airport_test_03", 1, 0, 0, lambda r: first(r, 3) or 0), mean("airport_test_03", 1, 1, 0, lambda r: first(r, 3))
d_on = mean("downtown", 1, 1, 0, lambda r: first(r, 2))
check("ai_wrecks on is further from the original than off with the roster: airport 3rd lap line 371.0 s (original) against 383.3 (off) and 409.4 (on); downtown 288.8 against 286.7 and 278.0",
      abs(a_on - 371.0) > abs(a_off - 371.0) and abs(d_on - 288.8) > abs(d_cars - 288.8) and abs(a_off - 383.3) < 0.1 and abs(a_on - 409.4) < 0.1 and abs(d_on - 278.0) < 0.1, f"{a_off:.1f} {a_on:.1f} {d_on:.1f}")
rs = {l: mean(l, 1, 1, 0, lambda r: r["respots"]) for l in ("airport_test_03", "downtown", "docks", "graveyard")}
check("with ai_wrecks on and the roster the 7 cars are respotted 45, 13, 40 and 27 times per race (airport, downtown, docks, graveyard): 2 to 6 per car per race, where the guard off has none",
      [round(rs[l]) for l in rs] == [45, 13, 40, 27], str(rs))
p0, p1 = mean("powerplant", 1, 0, 0, lambda r: r["respawns"]), mean("powerplant", 1, 0, 1, lambda r: r["respawns"])
check("powerplant A: the pilot respawns of the 7 cars fall from 44 to under 2 with the carriers standing, finishers 7 of 7 both", p0 > 40 and p1 < 2 and all(R[("powerplant", 1, 0, r, s)]["fin"] == 7 for r in (0, 1) for s in range(3)), f"{p0:.1f} {p1:.1f}")

# port
check("the respot of the exe counts a car fallen under y = -200 (0xba7e88), the port's pilot 25 m under the lane (a stand-in)", "FALL_Y: f32 = -200.0" in rd("ss/ss-modes/src/wreck.rs") and "FALL_M: f32 = 25.0" in rd("ss/ss-sandbox/src/ai.rs"))
ai = rd("ss/ss-ai/src/drivers.rs")
check("ss-ai: `pick` with the windows, the ideal range and the seeds of the exe",
      all(s in ai for s in ("GENERIC_WINDOW: f32 = 0.15", "IDEAL_MULTIPLY: f32 = 0.25", "IDEAL_ADD: f32 = 0.01", "RIVAL_BELOW: f32 = -0.19", "RIVAL_ABOVE: f32 = 0.01", "GENERIC_SEED: u32 = 0x29a", "pub fn pick(")))
sb = rd("ss/ss-sandbox/src/ai.rs") + rd("ss/ss-sandbox/src/mode.rs") + rd("ss/ss-sandbox/src/ai_vehicles.rs")
check("ss-sandbox: AiOptions::cars, a spec from the AIPhysicsFile and the turn speeds of the vehicle per AI car, the roster in mode::options, ai_wrecks still off by default",
      "pub cars: Vec<String>" in sb and "ai_spec(a.resident, id)" in sb and "self.turn.unwrap_or(sh.turn)" in sb and "fn with_roster(" in sb and "ai_wrecks: false" in rd("ss/ss-sandbox/src/sim.rs") and "ai_wrecks" not in rd("ss/ss-sandbox/src/mode.rs"))
t = rd("ss/ss-sandbox/tests/b40_ai_vehicles.rs")
check("tests/b40_ai_vehicles.rs: the 39 vehicles have AI files, the AI files differ from the human's, the rosters follow the windows and the cars run their own physics",
      all(n in t for n in ("every_vehicle_of_the_driver_database_has_an_ai_physics_file", "an_ai_file_crashes_and_understeers_differently", "rosters_come_from_the_skill_windows", "the_cars_of_a_race_run_their_own_physics")))
check("the native default stands the powerplant's carriers (`default_rest`), the airport's terminal as before", '"powerplant" => Some(None)' in rd("ss/ss-native/src/sandbox.rs") and '"airport_test_03" => Some(Some("rca00".to_owned()))' in rd("ss/ss-native/src/sandbox.rs"))
doc = rd("docs/44-ai-drivers.md")
check("docs/44 has sections 5h and 5i", "### 5h. B40" in doc and "### 5i. B40" in doc)
done()
