"""SPEC port-8: the platform loops of ss-native and ss-web (task P6b).

  - ss-native drives ss_game::DisplayLoop from the winit redraw, pumps ss_pad into an ss_engine::EventInput, draws with ss-render
  - ss-web drives the same loop from requestAnimationFrame, shares the touch EventInput with the gamepad pump, exports the settings hooks
  - DisplayRate::for_target maps every target to a tick-correct class (30 Hz keeps the original loop); the Rust tests pass
  - wasm32 builds ss-web; the docs and the annex row are in place
"""
import os
import re
import subprocess
from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
nat, web, touch = rd("ss/ss-native/src/main.rs"), rd("ss/ss-web/src/lib.rs"), rd("ss/ss-web/src/touch.rs")
check("ss-native: DisplayLoop::frame, DisplayRate::for_target, ss_pad::pump, EventInput, Renderer::render",
      all(s in nat for s in ("DisplayLoop", ".frame(", "DisplayRate::for_target", "EventInput", "renderer.render()"))
      and ("ss_pad::pump" in nat or ("router.pump" in nat and "ss_pad::pump" in rd("ss/ss-native/src/pads.rs"))))
check("ss-native: frame report (fps, ticks/s) and the SS_SPIN_MS calibration knob", all(s in nat for s in ("fn report", "SS_SPIN_MS")))
check("ss-web: requestAnimationFrame loop on DisplayLoop with ss_pad::pump into the shared touch input",
      all(s in web for s in ("request_animation_frame", "DisplayLoop", "ss_pad::pump", "touch::with_input")) and "pub(crate) fn with_input" in touch)
check("ss-web exports start_loop, set_display_rate, offered_rates, loop_stats", all(f"pub fn {n}" in web or f"pub async fn {n}" in web for n in ("start_loop", "set_display_rate", "offered_rates", "loop_stats")))
for crate in ("ss-native", "ss-web"):
    t = rd(f"ss/{crate}/Cargo.toml")
    check(f"{crate} depends on ss-game and ss-pad", "ss-game" in t and "ss-pad" in t)
check("both roots forbid unsafe_code", all("#![forbid(unsafe_code)]" in t for t in (nat, web)))

env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target"))
env.setdefault("CARGO_BUILD_JOBS", "3")
sw = os.path.join(ROOT, "ss")
r = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-web"], cwd=sw, env=env, capture_output=True, text=True)
check("wasm32-unknown-unknown builds ss-web", r.returncode == 0, r.stderr[-300:])
r = subprocess.run(["cargo", "check", "-q", "-p", "ss-native"], cwd=sw, env=env, capture_output=True, text=True)
check("ss-native builds", r.returncode == 0, r.stderr[-300:])
r = subprocess.run(["cargo", "test", "-q", "-p", "ss-game", "-p", "ss-display"], cwd=sw, env=env, capture_output=True, text=True)
check("cargo test -p ss-game -p ss-display passes, including target_classes", r.returncode == 0, r.stderr[-200:])
check("target_classes test exists", "fn target_classes" in rd("ss/ss-game/src/display.rs"))

d18, d32, ann = rd("docs/18-rust-skeleton.md"), rd("docs/32-display-and-adapter.md"), rd("docs/review/17-annexes.md")
check("docs/32 documents the loops, the pacing measurement and the settings hook", all(s in d32 for s in ("Platform loops", "SS_SPIN_MS", "start_loop", "offered_rates")))
check("docs/18 no longer lists the pump wiring as open", "Wiring of `ss_pad::pump` into the native and web loops, a test with a real pad" not in d18)
check("the annex table lists this check", "check_platform_loops.py" in ann)
done()
