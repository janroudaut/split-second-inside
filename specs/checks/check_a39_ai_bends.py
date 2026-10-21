"""SPEC a39-1: why AI cars wreck at the edges of their lane in the port, and what the exe does around it (docs/44 section 5f, docs/51 section 6.20).

Claims:
  1. Exe, the chassis filter `0x8c67f0` asks `0x8c6550` for the material of the contacted triangle (`call` at `0x8c6c0f`); `0x8c6550` answers 0x19 for a body that is not a mesh. The port passed that default for
     every contact; the listener now reads `Level::materials`.
  2. Exe, the Drift action: its priority `0x51f2c0` tests the byte `0xd72640` first (`0x51f2c3`); that byte is the field `+0xe8` of the parameter object `0xd72558` (`'Drift Enabled'` registered at `0x51df64` /
     `0x51df6d`), lives in the BSS (initial 0) and has one writer, `0x786c1d`, which copies the byte `+0x49` of an entry of the sequence stepped by `0x786bd0`.
  3. Exe, the manager creates the vehicle with `veh+8 = !bl` and `veh+0x1758 = bl`, `bl` being `0x78f760` of the player record (`test byte [rec + 0x6c], 0xc`): `0x8c4afe`, `0x8c3a24`.
  4. Data, `percarinfo.params`: the turn speeds at 20, 40 and 60 m of radius of `Musclecar_12` are 50, 100 and 150 mph; the turn speed of the follower at 30, 40 and 60 m is 75, 100 and 100 mph (clamped to the 100 mph
     limit), and the port's car at full lock holds 2.3 to 2.6 g (specs/data/a39/corner_demand_capacity.txt).
  5. Port, the tables of `specs/data/a39/`: the guard, the A38 rows without callback, the 154 crash starts and where they are, the lane/wall rays, the callback split (vehicle events, rejects, friction and
     restitution switched off one at a time) and the tick-by-tick trace of one wall brush (wheel angle, skid, yaw target).
  6. Port, the guard: `Options::ai_wrecks` is off by default and not set by `mode::options`; every AI car gets the callback in `Wrecks::attach`, the crash machine only with the option.
"""
import os
import re
import sqlite3
import statistics
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = os.path.join(GAME, "SplitSecond.exe")
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    at = lambda a, m, o="": (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", "")) == (m, o)
    check("0x8c67f0 calls 0x8c6550 (the material of the contacted triangle) at 0x8c6c0f, inside the filter; 0x8c6550 starts with the default 0x19 and keeps it for a body that is not a mesh (shape types 0xb and 0x12 only)",
          at(0x8C6C0F, "call", "0x8c6550") and at(0x8C6566, "mov", "esi, 0x19") and at(0x8C6562, "cmp", "ecx, 0xb") and at(0x8C656D, "cmp", "ecx, 0x12"))
    check("0x51f2c0 (Drift priority) starts with `cmp byte [0xd72640], 0` (0x51f2c3); the object 0xd72558 is built at 0x51f4a9 and its registrar 0x51dde0 registers 'Drift Enabled' (0xbc16bc, 0x51df64) at esi + 0xe8 (0x51df6d): 0xd72558 + 0xe8 = 0xd72640",
          at(0x51F2C3, "cmp", "byte ptr [0xd72640], 0") and at(0x51F4A9, "mov", "ecx, 0xd72558") and at(0x51F4AE, "call", "0x51dde0") and at(0x51DF64, "push", "0xbc16bc") and at(0x51DF6D, "lea", "edi, [esi + 0xe8]")
          and 0xD72558 + 0xE8 == 0xD72640)
    check("the byte 0xd72640 is read at 0x51f2c3 and written at 0x786c1d only (copy of the byte +0x49 of the entry, 0x786c1a)",
          sorted(r[0] for r in c.execute("select src from xrefs where dst=?", (0xD72640,))) == [0x51F2C3, 0x786C1D] and at(0x786C1A, "mov", "dl, byte ptr [esi + 0x49]") and at(0x786C1D, "mov", "byte ptr [0xd72640], dl"))
    check("0x8c4960 passes 0x78f760 of the player record to 0x8c39a0 (0x8c4afe, 0x8c4b16); 0x78f760 tests bits 2 and 3 of +0x6c; 0x8c39a0 stores veh+0x1758 = (bl != 0) (0x8c3a07, 0x8c3a24) and passes !bl to the vehicle constructor (0x8c39de, 0x8c39e0)",
          at(0x8C4AFE, "call", "0x78f760") and at(0x8C4B16, "call", "0x8c39a0") and at(0x78F760, "test", "byte ptr [ecx + 0x6c], 0xc") and at(0x8C3A07, "setne", "al") and at(0x8C3A24, "mov", "byte ptr [esi + 0x1758], al")
          and at(0x8C39DE, "test", "bl, bl") and at(0x8C39E0, "sete", "cl"))
else:
    print("SKIP analysis.sqlite absent")

if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    pe = struct.unpack_from("<I", exe, 0x3C)[0]
    nsec, opt = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
    sec = {}
    for i in range(nsec):
        o = pe + 24 + opt + i * 40
        vs, va, rs, rp = struct.unpack_from("<IIII", exe, o + 8)
        sec[exe[o:o + 8].rstrip(b"\0").decode()] = (0x400000 + va, vs, rs)
    d, vs, rs = sec[".data"]
    check("0xd72640 lies in the .data section beyond its raw size, i.e. in the BSS: the Drift switch is 0 until 0x786c1d writes it", d + rs <= 0xD72640 < d + vs)
else:
    print("SKIP exe absent")

pc = os.path.join(ROOT, "out/resident/ssai/percarinfo.params")
if os.path.exists(pc):
    t = rd("out/resident/ssai/percarinfo.params")
    m = re.search(r"/SSAI/PerCarInfo/Musclecar_12/Driving:\n((?:\t.*\n)+)", t)
    v = [float(x) for x in re.findall(r"Turn Radius of \d+ meters' = ([\d.]+)", m.group(1))] if m else []
    check("percarinfo.params: Musclecar_12 turns at 50, 100 and 150 mph at 20, 40 and 60 m", v == [50.0, 100.0, 150.0], str(v))

def turn(r, s=(50.0, 100.0, 150.0)):
    x, a, b = (r - 40.0, s[1], s[2]) if r >= 40.0 else (r - 20.0, s[0], s[1])
    v = min(max(x * 0.05 * (b - a) + a, 30.0), 180.0)
    return min(max(v, 60.0), 100.0)

dc = rd("specs/data/a39/corner_demand_capacity.txt")
dem = {int(m[0]): int(m[1]) for m in re.findall(r"^demand (\d+) (\d+)$", dc, re.M)}
check("corner_demand_capacity.txt: the follower's turn speed at 30, 40 and 60 m is 75, 100 and 100 mph, as speed_for_radius clamped to [60, 100]", dem.get(30) == 75 and dem.get(40) == 100 and dem.get(60) == 100 and all(round(turn(r)) == dem[r] for r in dem), str(dem))
cap = [(m[0], float(m[1]), float(m[2])) for m in re.findall(r"^(musclecar_12) target=\d+ steady_mph=([\d.]+) .* radius_m=([\d.]+)", dc, re.M)]
gs = [float(g) for g in re.findall(r"^musclecar_12 .* a_lat_g=([\d.]+)", dc, re.M)]
check("corner_demand_capacity.txt: the port's musclecar_12 at full lock holds 74 mph at 43.5 m and 92 mph at 70.9 m, 1.9 to 2.6 g; the turn speed asked at 43.5 m is the 100 mph limit", len(cap) == 5 and cap[3][1:] == (74.4, 43.5) and cap[4][1:] == (91.7, 70.9) and 1.8 < min(gs) and max(gs) < 2.7 and turn(43.5) == 100.0,
      f"{cap} {gs}")

tab = rd("specs/data/a39/z37_tables.txt")
fin = lambda tag, lv: int(re.search(rf"^{lv} \[{re.escape(tag)}\] finished=(\d)/7", tab, re.M).group(1))
lvs = ("airport_test_03", "downtown", "docks", "graveyard", "powerplant")
check("z37_tables.txt: guard at 15d6f18 finishes 0, 0, 3, 2, 3 of 7; with the callback only on the human (the A38 [no wrecks] rows) 6, 7, 7, 7, 7",
      [fin("guard 15d6f18", lv) for lv in lvs] == [0, 0, 3, 2, 3] and [fin("AI cars without the callback", lv) for lv in lvs] == [6, 7, 7, 7, 7])
a38 = rd("specs/data/a38/respot_tables.txt")
same = all(re.search(rf"^{lv} \[AI cars without the callback\] .* respawns=(\d+)", tab, re.M).group(1) == re.search(rf"^{lv} \[no wrecks\] .* respawns=(\d+)", a38, re.M).group(1) for lv in lvs)
check("the stuck-monitor respawns of the no-callback rows equal the A38 [no wrecks] rows (41, 6, 4, 3, 76): the same races", same)
check("z37_tables.txt: guard and ai_wrecks rows at HEAD 4901328: guard 0, 3, 3, 3, 5 finishers and 0 respots; ai_wrecks 0, 4, 5, 2, 7 finishers and 41, 26, 29, 41, 16 respots",
      [fin("guard HEAD", lv) for lv in lvs] == [0, 3, 3, 3, 5] and [fin("ai_wrecks HEAD", lv) for lv in lvs] == [0, 4, 5, 2, 7]
      and [int(re.search(rf"^{lv} \[ai_wrecks HEAD\] finished=\d/7 respots=(\d+)", tab, re.M).group(1)) for lv in lvs] == [41, 26, 29, 41, 16]
      and all(re.search(rf"^{lv} \[guard HEAD\] finished=\d/7 respots=0 ", tab, re.M) for lv in lvs))

ev = []
for line in rd("specs/data/a39/ai_crashes.txt").splitlines():
    m = re.match(r"(\w+) T car(\d) t=([\d.]+) rider=1 crash=true \(state (\d+)\) respots=\d+ speed=([\d.]+)m/s pos=\((-?\d+),(-?\d+),(-?\d+)\).* lat=([-\d.]+) target_mph=(\d+) steer=([-\d.]+) brake=([\d.]+)", line)
    if m:
        ev.append((m.group(1), float(m.group(5)) * 2.2369, float(m.group(9)), int(m.group(10)), float(m.group(12))))
edge = sum(1 for e in ev if e[2] < 0.2 or e[2] > 0.8)
outside = sum(1 for e in ev if e[2] < 0 or e[2] > 1)
check("ai_crashes.txt: 154 crash starts of the AI cars (41, 26, 30, 41, 16), median speed 34 to 48 mph per track, 139 within 0.2 of a lane edge, 64 outside the lane, the brake on in 2, the follower's speed 150 in 108",
      len(ev) == 154 and edge == 139 and outside == 64 and sum(1 for e in ev if e[4] > 0) == 2 and sum(1 for e in ev if e[3] == 150) == 108
      and [sum(1 for e in ev if e[0] == lv) for lv in lvs] == [41, 26, 30, 41, 16]
      and all(34 <= round(statistics.median(e[1] for e in ev if e[0] == lv)) <= 48 for lv in lvs), f"{len(ev)} {edge} {outside}")
w = rd("specs/data/a39/lane_walls.txt")
sm = {m[0]: tuple(int(x) for x in m[1:]) for m in re.findall(r"^(\w+) W summary nodes=(\d+) wall_within_1m_of_an_edge=(\d+) wall_within_1m_of_the_racing_point=(\d+) racing_point_inside_a_wall=(\d+)", w, re.M)}
check("lane_walls.txt: a wall within 1 m of a lane edge at 135, 71, 97, 108, 71 nodes of 457, 310, 313, 334, 302; within 1 m of the racing point at 2, 0, 1, 0, 0; inside it at none",
      [sm[lv][:2] for lv in lvs] == [(457, 135), (310, 71), (313, 97), (334, 108), (302, 71)] and [sm[lv][2] for lv in lvs] == [2, 0, 1, 0, 0] and all(sm[lv][3] == 0 for lv in lvs))

sp = rd("specs/data/a39/z37_callback_split.txt")
fs = lambda tag: [int(re.search(rf"^{lv} \[{re.escape(tag)}\] finished=(\d)/7", sp, re.M).group(1)) for lv in lvs]
check("z37_callback_split.txt: with the vehicle ignoring the events the guard finishes 4, 7, 7, 7, 7 of 7; without rejects 0, 7, 7, 7, 7; without friction and restitution 0, 5, 3, 2, 6; the complete callback 0, 3, 3, 3, 5",
      fs("no vehicle events") == [4, 7, 7, 7, 7] and fs("no reject") == [0, 7, 7, 7, 7] and fs("no friction / restitution") == [0, 5, 3, 2, 6] and fs("callback complete") == [0, 3, 3, 3, 5]
      and fs("no callback on the AI cars") == [6, 7, 7, 7, 7])
tr = rd("specs/data/a39/downtown_car0_wall_end.txt")
first_lock = next((l for l in tr.splitlines() if l.startswith("S car0") and "wheel_angle=-0.524" in l), "")
check("downtown_car0_wall_end.txt: the wheel angle goes from 0 to -0.524 rad with a steering input of 0.00 in one tick (the speed 38.6 to 36.7); the steering update reports align -30 degrees with a skid of 40.4 degrees and 23.8 m/s of lateral speed; crash_response then targets 5.66 rad/s",
      "speed=36.7" in first_lock and "ctl=(0.89,0.00,0.00)" in first_lock and "STEER angle_deg=-30.0 follow=0.0 align=-30.0 skid=40.4 align_ratio=1.00 input=0.00 lat_mps=23.8" in tr and "strength=1.00 steer_neg=0.524" in tr and "target=5.66" in tr)
sim = rd("ss/ss-sandbox/src/sim.rs")
modes = rd("ss/ss-sandbox/src/mode.rs")
wr = rd("ss/ss-sandbox/src/wrecks.rs")
fe = rd("ss/ss-driving/src/chassis_feed.rs")
check("Options::ai_wrecks defaults to false and mode::options does not set it; Wrecks::attach gives every AI car the contact callback and the crash machine only when the option is on",
      "wrecks: false, ai_wrecks: false }" in sim and "ai_wrecks" not in modes and re.search(r"filter\(\|c\| c\.car\.contacts\.is_none\(\)\) \{\s*if ai_wrecks \{\s*c\.car\.enable_crash", wr) is not None)
check("the listener reads the material of the contacted triangle from Level::materials; the continuous-collision impacts pass the default", "let material = s.snap.materials.get(&other)" in fe and "judge(&mut s, self.car, e, material)" in fe
      and "DEFAULT_MATERIAL);" in rd("ss/ss-driving/src/car.rs"))

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args, cwd=ROOT + "/ss": subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-driving", "--test", "crash_scenario", "--test", "levels_real"])
check("cargo test -p ss-driving --test crash_scenario: the callbacks, the filter and the response still replay", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "wreck", "--test", "g35_wrecks", "--test", "modes_flow"])
check("cargo test -p ss-sandbox --test wreck --test g35_wrecks --test modes_flow: the human's wreck and respot, the AI respot with ai_wrecks on, the Survival flow", r.returncode == 0 and "FAILED" not in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-driving", "-p", "ss-ai", "-p", "ss-modes", "-p", "ss-sandbox", "-p", "ss-web"])
check("cargo check --target wasm32-unknown-unknown for ss-driving, ss-ai, ss-modes, ss-sandbox and ss-web", r.returncode == 0, (r.stdout[-200:] + r.stderr[-300:]).replace("\n", " "))
done()
