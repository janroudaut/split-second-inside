"""SPEC b3-launch-shadow-1: the Tornado's launch against the original, the catch-up flag, and the shadow acne of the car body (docs/38 "B3", docs/40 section 23), task B3.

Claims:
  1. Data: the Tornado's `Engine` is the speed curve [0.4727 0.7454 1.0 ...] over 185 mph, scale 0.1, rear drive only, no traction cut, mass 2200 (`Truck_03` config);
     its engine speed range (185) is above the registered 140 and the float setter does not clamp (docs/19 A.5), so the port keeps 185.
  2. Exe: the multiplayer catch-up is gated by the tweak `IsEnabled` (byte `0xd0de78`, 1 in the file) and the game mode word `0xd36ee8` (getter `0x791be0`), and only
     drag (`aero.rs`) and the car-car contact friction (`collision.rs`) read its result: it cannot change a launch.
  3. Port (needs the game folder): the Tornado from rest at full throttle on `airport_test_03` reaches about 4.7, 12.4 and 21.2 mph after 1, 2 and 3 s (the numbers
     of docs/38 B3).
  4. Shadow: the receiver bias was 6 texels before task C1 (3 now, with the exe slope offset, check_c1_paint_shadow.py); the unit tests of ss-scene pass; wasm32 builds.
  5. Docs and annex row.
"""
import os
import re
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
cfg = os.path.join(ROOT, "out/resident/_unnamed/52ffaa71.txt")
if os.path.exists(cfg):
    t = open(cfg, encoding="latin1").read()
    eng = t.split("/Vehicles/Config/Truck_03/Engine:")[1].split("\n\n")[0]
    check("Truck_03 Engine: curve, scale 0.1, max 185, rear power 1, front 0",
          "[ 0.4727273 0.7454546 1.0 1.0 1.0 1.0 1.0 1.0 1.0 0.0 ]" in eng and "Acceleration(mph per sec)Scale' = 0.1 " in eng and "Speed(mph)Max' = 185.0" in eng
          and "RearWheelPower' = 1.0" in eng and "FrontWheelPower' = 0.0" in eng)
    check("Truck_03 traction control standard curve is all 1.0 and the mass is 2200", "StandardDrivingWheelSpinTractionControlCurve' = [ 1.0 1.0 1.0 1.0 1.0 1.0 1.0 1.0 1.0 1.0 ]" in t and "'000;Mass' = 2200.0" in t)
else:
    print("SKIP out/resident extraction absent (claim 1)")

exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n].hex()
    check("0x44c4e0 tests the IsEnabled byte 0xd0de78 then the mode getter", at(0x44c4e0, 13) == "803d78ded0000074258b0df85f", at(0x44c4e0, 13))
    check("0x791be0 returns the mode word 0xd36ee8", at(0x791be0, 6) == "a1e86ed300c3")
    check("the IsEnabled default in .data is 1", exe[0xd0de78 - 0x400000] == 1)
else:
    print("SKIP game folder absent (claim 2 exe bytes)")
uses = [f for f in os.listdir(os.path.join(ROOT, "ss/ss-vehicle/src")) if f.endswith(".rs") and ("catchup." in rd("ss/ss-vehicle/src/" + f) or "catchup_friction" in rd("ss/ss-vehicle/src/" + f))]
check("only aero, collision, sim and the catch-up module itself touch the catch-up result", set(uses) <= {"aero.rs", "collision.rs", "sim.rs", "catchup.rs"}, sorted(uses))

ss = os.path.join(ROOT, "ss")
env = dict(os.environ, CARGO_TARGET_DIR=ss + "/target", CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)
native = ss + "/target/release/ss-native"
if os.path.exists(exe_path) and os.path.exists(native):
    out = os.path.join(os.environ.get("TMPDIR", "/tmp"), "b3_launch.tsv")
    r = subprocess.run([native, "--level", "airport_test_03", "--car", "truck_03", "--slot", "1", "--script", "0:0,1,0", "--ticks", "200", "--replay", out], env=env, capture_output=True, text=True)
    rows = [l.split("\t") for l in open(out).read().splitlines()[1:]]
    mph = lambda tick: float(rows[tick][8])
    got = (mph(60), mph(120), mph(180))
    check("Tornado from rest: about 4.7, 12.4, 21.2 mph at 1, 2, 3 s", all(abs(g - w) < 0.06 * w for g, w in zip(got, (4.7, 12.4, 21.2))), got)
else:
    print("SKIP game folder or release ss-native absent (claim 3)")

sh = rd("ss/ss-scene/src/shadow.rs")
check("shadow.rs: receiver bias 3 texels (6 before C1)", re.search(r"const RECEIVER_BIAS_TEXELS: f32 = 3\.0;", sh) is not None and "RECEIVER_BIAS_TEXELS * (2.0 * c.radius" in sh)
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-scene", "shadow"], cwd=ss, env=env, capture_output=True, text=True)
check("cargo test -p ss-scene shadow passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-scene"], cwd=ss, env=env, capture_output=True, text=True)
check("wasm32 build of ss-scene", r.returncode == 0, r.stderr[-200:].replace("\n", " | "))
check("ss-scene forbids unsafe", "forbid(unsafe_code)" in rd("ss/ss-scene/src/lib.rs"))

d38, d40 = rd("docs/38-reference-captures.md"), rd("docs/40-lighting.md")
check("docs/38 has the B3 section and docs/40 section 23", "(B3)" in d38 and "## 23. B3" in d40)
check("the annex lists this check", "check_b3_launch_shadow.py" in rd("docs/review/17-annexes.md"))
done()
