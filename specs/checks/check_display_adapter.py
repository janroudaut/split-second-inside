"""SPEC port-7: the ss-display crate (decisions C9 and C10), its glue and its documentation.

  - crate hygiene: workspace member, forbid(unsafe_code), no dependency, no clock/I-O/GPU/window symbol in src/, wasm32 build
  - constants: SIM_HZ = 1 / STEP of ss-game = 1 / float at 0xba0d20; the 30 Hz default = 1 / float at 0xba0c14
  - glue: ss-native applies the flags and SS_ADAPTER; ss-render exposes from_adapter; ss-web exports the rAF measurement
  - docs: the flags and the environment variable are documented in docs/18 and docs/32; the check is listed in the annex
  - the Rust test suite (monitor table, adapter table) passes
"""
import os
import re
import struct
import subprocess
from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
src = {f: rd(f"ss/ss-display/src/{f}") for f in ("lib.rs", "rate.rs", "adapter.rs")}
code = lambda t: re.sub(r"//.*", "", t)

ws = rd("ss/Cargo.toml")
check("ss-display is a workspace member", '"ss-display"' in ws)
check("crate root forbids unsafe_code", "#![forbid(unsafe_code)]" in src["lib.rs"])
toml = rd("ss/ss-display/Cargo.toml")
check("no dependency", toml.strip().endswith("[dependencies]"))
bad = [f for f, t in src.items() if re.search(r"\b(Instant|SystemTime|std::fs|std::net|std::thread|wgpu|winit|web_sys|unsafe)\b", code(t))]
check("no clock, file, thread, GPU or window symbol in src/", not bad, str(bad))

env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target"))
env.setdefault("CARGO_BUILD_JOBS", "3")
sw = os.path.join(ROOT, "ss")
r = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-display", "-p", "ss-web"], cwd=sw, env=env, capture_output=True, text=True)
check("wasm32-unknown-unknown builds ss-display and ss-web", r.returncode == 0, r.stderr[-300:])

# ---- constants -------------------------------------------------------------------------------------------------------------------
const = lambda text, n: eval(re.search(rf"const {n}: [^=]+ = ([^;]+);", text).group(1).replace("_", ""))
step = const(rd("ss/ss-game/src/clock.rs"), "STEP")
slice_ = const(rd("ss/ss-game/src/clock.rs"), "SLICE")
check("SIM_HZ = 1 / STEP of ss-game", abs(const(src["rate.rs"], "SIM_HZ") - 1 / step) < 1e-3)
exe = GAME + "/SplitSecond.exe"
if os.path.exists(exe):
    d = open(exe, "rb").read()
    rdata = lambda va: struct.unpack_from("<f", d, 0x79B000 + va - 0xB9B000)[0]
    check("the 30 Hz default = 1 / float at 0xba0c14; SIM_HZ = 1 / float at 0xba0d20",
          abs(1 / rdata(0xBA0C14) - 30) < 1e-3 and abs(1 / rdata(0xBA0D20) - const(src["rate.rs"], "SIM_HZ")) < 1e-3 and abs(1 / slice_ - 30) < 1e-3)
check("standard menu rates are 30, 60, 120, 144, 165, 240", re.search(r"BASE_RATES: \[f64; 6\] = \[30\.0, 60\.0, 120\.0, 144\.0, 165\.0, 240\.0\]", src["rate.rs"]) is not None)

# ---- glue --------------------------------------------------------------------------------------------------------------------------
nat = rd("ss/ss-native/src/main.rs")
check("ss-native reads --display-rate, --adapter and SS_ADAPTER", all(s in nat for s in ('"--display-rate"', '"--adapter"', '"SS_ADAPTER"')))
check("ss-native enumerates adapters, queries the monitor and creates the renderer on the selection",
      all(s in nat for s in ("enumerate_adapters", "refresh_rate_millihertz", "ss_display::select", "Renderer::from_adapter", "ss_display::plan")))
check("ss-render exposes from_adapter with a present mode and still has new", "pub async fn from_adapter" in rd("ss/ss-render/src/lib.rs") and "pub async fn new" in rd("ss/ss-render/src/lib.rs"))
web = rd("ss/ss-web/src/lib.rs")
check("ss-web passes the HighPerformance hint and exports measure_refresh_mhz and display_plan",
      "PowerPreference::HighPerformance" in web and "pub async fn measure_refresh_mhz" in web and "pub fn display_plan" in web)

# ---- docs ----------------------------------------------------------------------------------------------------------------------------
d18, d32, ann = rd("docs/18-rust-skeleton.md"), rd("docs/32-display-and-adapter.md"), rd("docs/review/17-annexes.md")
check("docs/18 lists --display-rate, --adapter and SS_ADAPTER", all(s in d18 for s in ("`--display-rate`", "`--adapter`", "`SS_ADAPTER`")))
check("docs/32 documents the override and the unverified hardware", "SS_ADAPTER" in d32 and "Not verified" in d32 and "hybrid laptop" in d32)
check("docs/32 uses no first person", not re.search(r"\b(I|we|my|our)\b", re.sub(r"`[^`]*`", "", d32)))
check("the annex table lists this check", "check_display_adapter.py" in ann)

# ---- tests ---------------------------------------------------------------------------------------------------------------------------
r = subprocess.run(["cargo", "test", "-q", "-p", "ss-display"], cwd=sw, env=env, capture_output=True, text=True)
passed = sum(int(x) for x in re.findall(r"(\d+) passed", r.stdout))
check("cargo test -p ss-display passes (monitor table, clamp, hybrid adapter tables, overrides, pacer)", r.returncode == 0 and passed >= 21, f"passed={passed} {r.stderr[-200:] if r.returncode else ''}")
done()
