"""SPEC flying-start-1: the rolling start and the keyboard steering path (docs/38, docs/41 section 10), task Z1.

Claims:
  1. Exe, input path: the manager's analog getter (vtable 0xba2904 slot 0 = 0x40f0f0) answers 1.0 or 0.0 for a keyboard row; the local
     input stream (vtable 0xc5feb4, update 0xabae10) builds the steering as right minus left, applies the response word at 0xd5c1ac
     (value 1 in the image, a single reader: signed square) and clamps to [-1, 1]. No ramp exists at this layer.
  2. The ramp the exe does have is data: Musclecar_01 `MaxSteeringRate` 45 deg/s and `TimeSteeringToSensitivity` reaching 1.0 at the third
     sample (TimeMax 1.0, 10 samples), both already used by `ss-vehicle` (steering.rs `max_delta = rate * sens * dt`).
  3. Port: `Race::flying` is live after 300 ticks with no countdown or GO flash, the launch window is the last 150 ticks; on the real
     downtown grid a driver holding steer and brake is ignored until the go, the car is under 2 mph before the launch and above 20 mph at
     the go, and coasts to a stop.
  4. `Options::default()` keeps the countdown (`flying_start: false`): the free-drive and race replays are not touched; the flag is a
     command line option `--flying-start`.
  5. `stream_steer` vectors; wasm32 build of ss-sandbox; docs and annex row.
"""
import os
import re
import subprocess
import sys

from common import ROOT, GAME, check, done
import levelark as la

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = os.path.join(GAME, "SplitSecond.exe")
exe = open(exe_path, "rb").read() if os.path.exists(exe_path) else None
va = lambda a, n: exe[a - 0x400000:a - 0x400000 + n]
u32 = lambda a: int.from_bytes(va(a, 4), "little")

if exe:
    check("manager vtable 0xba2904 slot 0 is the analog getter 0x40f0f0", u32(0xBA2904) == 0x40F0F0)
    getter = va(0x40F0F0, 0x1A0)
    check("getter: device type 1 (keyboard) answers the constant 1.0 (0xba0b20) when the key bit is set, else 0",
          bytes.fromhex("83be6405000001") in getter, "cmp [esi+0x564],1")
    check("the constant at 0xba0b20 is 1.0", va(0xBA0B20, 4) == bytes.fromhex("0000803f"))
    check("local input stream vtable 0xc5feb4: slot 2 is the update 0xabae10", u32(0xC5FEB4 + 8) == 0xABAE10)
    upd = va(0xABAE10, 0x300)
    check("update reads the response word 0xd5c1ac exactly once", upd.count(bytes.fromhex("ac c1 d5 00")) == 1)
    check("response word is 1 in the image (signed square)", u32(0xD5C1AC) == 1)
    check("mode 1 = x times |x| (and with 0x7fffffff, then mulss), mode 2 = x*x*x; the dispatch loads 0xd5c1ac with mov eax,[abs]",
          bytes.fromhex("81642418ffffff7ff30f59442418") in upd and bytes.fromhex("f30f104424180f28c8f30f59c8f30f59c8") in upd and bytes.fromhex("a1acc1d500") in upd)
    check("steering = analog(+0x20) minus analog(+0x18) (fsub [esp+0x18] right after the call), stored at stream +0x18 before the response",
          bytes.fromhex("d8642418") in upd[:0x100] and bytes.fromhex("d9542418d95e18") in upd[:0x120])
else:
    print("SKIP exe absent (claims 1)")

cfg = os.path.join(ROOT, "out/resident/_unnamed/c2322417.txt")
if os.path.exists(cfg):
    t = open(cfg).read()
    check("Musclecar_01: MaxSteeringRate 45 deg/s", "'003;MaxSteeringRate(deg per second)' = 45.0" in t)
    m = re.search(r"'005;TimeSteeringToSensitivity' = \[ ([^\]]+) \]", t)
    v = [float(x) for x in m.group(1).split()] if m else []
    check("TimeSteeringToSensitivity: 10 samples, 0 at the start, 1.0 from the third (0.22 s with TimeMax 1.0)", len(v) == 10 and v[0] == 0.0 and v[2] == 1.0, v)
st = rd("ss/ss-vehicle/src/steering.rs")
check("ss-vehicle steering uses rate * sensitivity(hold time) * dt", "let max_delta = rate * sens * dt;" in st)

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
run(["-p", "ss-sandbox", "--lib", "flying"])
run(["-p", "ss-sandbox", "--lib", "input"])
run(["-p", "ss-sandbox", "--test", "race", "rolling"])
F = lambda k: float(fig[k])
check("flying start: live after 300 ticks, launch in the last 150", fig["flying.live_after_ticks"] == "300" and fig["flying.launch_before_go_ticks"] == "150")
check("grid, idle car: under 2 mph before the launch, above 20 mph at the go (held steer and brake ignored), a stop 3 to 12 s after the go",
      F("flying.mph_before_launch") < 2 and F("flying.mph_at_go") > 20 and 3 < F("flying.stop_s_after_go") < 12, (fig["flying.mph_before_launch"], fig["flying.mph_at_go"], fig["flying.stop_s_after_go"]))
check("rolled distance from slot 1 and slot 8 is 40 to 80 m", all(40 < F(k) < 80 for k in ("flying.travel_slot1_m", "flying.travel_slot8_m")), (fig["flying.travel_slot1_m"], fig["flying.travel_slot8_m"]))
check("stream_steer: half stick 0.5 gives 0.25 in mode 1", F("input.stream_steer_half_stick_mode1") == 0.25)
sim = rd("ss/ss-sandbox/src/sim.rs")
check("the default options keep the countdown", re.search(r"intro: false, flying_start: false", sim) is not None)
check("the command line has --flying-start", '"--flying-start" => self.flying_start = true' in rd("ss/ss-native/src/sandbox.rs"))
w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-sandbox", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-sandbox builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
check("ss-sandbox forbids unsafe", "#![forbid(unsafe_code)]" in rd("ss/ss-sandbox/src/lib.rs"))
d41, d38 = rd("docs/41-race-state.md"), rd("docs/38-reference-captures.md")
check("docs/41 section 10 and docs/38 carry the rolling start", "## 10. The rolling start" in d41 and "--flying-start" in d41 and "rolling start" in d38)
check("the annex of docs/review/17 lists this check", "check_flying_start.py" in rd("docs/review/17-annexes.md"))
done()
