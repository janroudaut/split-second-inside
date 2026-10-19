"""SPEC f23-ai-speed-factor-1: the engine speed factor of the AI cars (`veh+0x548`, docs/44 section 6b), task F23.

Claims:
  1. Exe: `0x4bee50` reads the skill from the player block (+0x24) into `veh+0x1618`, clamps it to [0, 1] (1.0 when `veh+0x169e` is set), calls the curve evaluator
     `0x579220` on the curve at `block + 0x50 + 0x104` only when the human flag byte is 0, and stores either the curve value or `+0x18` of the slot component
     (flag `+4`) at `veh+0x548`; `0x579220` is the 129 bytes of the golden file.
  2. Golden: `vehicle-golden-ai-curve.tsv` (400 rows) and `vehicle-golden-ai-speed-factor.tsv` (600 rows) are what `tools/vehicle/emu.py` produces from the exe bytes now,
     and cover human cars, the +0x169e flag, the component replacement and out-of-range skills.
  3. Source: `engine_speed_factor` in `ss-ai` replays both files bit for bit; the sandbox writes it into `sim.f.v548` of its AI cars only; `ss-vehicle` still defaults
     to 1.0; the crates forbid unsafe code; `ss-ai` and `ss-sandbox` build for wasm32.
  4. Docs and annex.
"""
import os
import re
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n].hex()
    check("0x4bee50 skill: veh+0x1618 = player+0x24, clamp 0 / 1.0 (comiss pairs), 1.0 constant when byte veh+0x169e is set",
          at(0x4BEF66, 9) == "80b89e160000007416"
          and at(0x4BEF85, 54) == "8b5424348b442414d942240f57c9d99818160000f30f1080181600000f2fc8770df30f100d200bba000f2fc17608f30f118818160000"
          and at(0xBA0B20, 4) == "0000803f")
    check("0x4bee50 calls 0x579220 on block + 0x50 + 0x104 with veh+0x1618 only when the human flag byte [esp+0x13] is 0",
          at(0x4BEFBB, 7) == "807c2413007524" and at(0x4BEFD4, 7) == "8d8804010000d9" and at(0x4BEFDD, 5) == "e83ea20b00")
    check("0x4bee50 stores at veh+0x548 either +0x18 of the slot component (byte +4 set) or the curve value",
          at(0x4BF002, 6) == "80780400740f" and at(0x4BF008, 13) == "d940188b542414d99a48050000" and at(0x4BF017, 16) == "8b442414f30f10442428f30f11804805")
    check("0x579220 is 129 bytes, ret 4, x <= 0 and x >= [+0x10] clamp, interpolation in x87",
          at(0x579220, 129).startswith("0f57c0f30f104c240483ec080f2fc1720e") and at(0x579220, 129).endswith("d84c2404dec1d8491c83c408c20400") and at(0x5792A1, 2) == "cccc")
    g = subprocess.run(["python3", "golden.py", "check", "ai-curve", "ai-speed-factor"], cwd=ROOT + "/tools/vehicle", capture_output=True, text=True)
    check("golden files equal what the interpreter produces from the exe now", g.returncode == 0, g.stdout[-200:].replace("\n", " "))
else:
    print("SKIP game folder absent (claims 1 and the regeneration of 2)")

curve = rd("specs/data/vehicle-golden-ai-curve.tsv").splitlines()
fac = rd("specs/data/vehicle-golden-ai-speed-factor.tsv").splitlines()
field = lambda l, k: int(re.search(r"\b%s=([0-9a-f]{8})" % k, l).group(1), 16)
check("golden row counts: 400 curve rows, 600 factor rows", (len(curve), len(fac)) == (400, 600), (len(curve), len(fac)))
check("factor rows cover human and AI cars, the +0x169e flag, the component replacement and skills below 0 and above 1",
      {field(l, "ihuman") for l in fac} == {0, 1} and {field(l, "iskillone") for l in fac} == {0, 1} and {field(l, "icomp") for l in fac} == {0, 1}
      and any(field(l, "fskill") >> 31 and field(l, "fskill") & 0x7FFFFFFF > 0 for l in fac) and any(0x3F800000 < field(l, "fskill") < 0x7F800000 for l in fac))
check("factor rows: a human without component stores exactly 1.0; the stored skill is within [0, 1] or -0.0",
      all(field(l, "ofactor") == 0x3F800000 for l in fac if field(l, "ihuman") == 1 and field(l, "icomp") == 0)
      and all(field(l, "oskill") in (0x80000000,) or 0 <= field(l, "oskill") <= 0x3F800000 for l in fac))

ai, sb, sim = rd("ss/ss-ai/src/difficulty.rs"), rd("ss/ss-sandbox/src/ai.rs"), rd("ss/ss-vehicle/src/sim.rs")
check("ss-ai has engine_speed_factor; the sandbox writes it into sim.f.v548 in one place, for the AI cars, with human = false",
      "pub fn engine_speed_factor" in ai and sb.count("sim.f.v548") == 1 and "c.car.sim.f.v548 = self.shared.setting.engine_speed_factor(c.pilot.skill, false, false, None)" in sb)
check("ss-vehicle keeps the constant 1.0 default of a human's car (v548: 1.0)", "v548: 1.0" in sim and sim.count("v548") == 3)
check("the golden test file compares both files bit for bit", "vehicle-golden-ai-curve.tsv" in rd("ss/ss-ai/tests/speed_factor.rs") and "vehicle-golden-ai-speed-factor.tsv" in rd("ss/ss-ai/tests/speed_factor.rs"))
check("ss-ai and ss-sandbox forbid unsafe code", all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-ai", "ss-sandbox")))

env = dict(os.environ, CARGO_BUILD_JOBS="3")
cargo = lambda *a: subprocess.run(["nice", "cargo", *a], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = cargo("test", "-q", "--release", "-p", "ss-ai", "--test", "speed_factor")
check("cargo test -p ss-ai --test speed_factor passes (2 tests)", r.returncode == 0 and "2 passed" in r.stdout, (r.stdout + r.stderr)[-200:].replace("\n", " "))
for crate in ("ss-ai", "ss-sandbox"):
    r = cargo("check", "-q", "--target", "wasm32-unknown-unknown", "-p", crate)
    check(f"{crate} builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))

d44, d30, d38 = rd("docs/44-ai-drivers.md"), rd("docs/30-ai-crate.md"), rd("docs/38-reference-captures.md")
sec = d44.split("## 6b. F23")[1].split("\n## ")[0] if "## 6b. F23" in d44 else ""
check("docs/44 section 6b: measured table of four levels, golden counts, no first person", sec.count("| graveyard |") == 1 and "400 rows" in sec and "600 rows" in sec and not re.search(r"\b(I|we|my|our)\b", sec))
check("docs/30 section 4 and docs/38 A22 point to the port", "F23 ports the store of `0x4bee50`" in d30 and "Ported for the sandbox's AI cars in F23" in d38)
check("the annex lists this check", "check_f23_ai_speed_factor.py" in rd("docs/review/17-annexes.md"))
done()
