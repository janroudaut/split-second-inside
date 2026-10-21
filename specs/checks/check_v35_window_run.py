"""SPEC v35-1: the first look at the port in a real window, native and browser (docs/45 section 13).

Claims:
  1. Data, specs/data/v35-window-run.tsv: the measured frame rates of the native window (RTX 3070 Ti Laptop, 1280 x 720) and of the browser page; the loop is far below its 30 fps target in a race, the
     HUD pass accounts for about 25 ms of the 64 ms render time, and the Vulkan backend and the uncapped presentation do not change the rate (so the limit is not the presentation).
  2. Code, the fixes made in the window run: the front-end keeps one 3D layer (the GPU ran out of memory when the vehicle screen loaded after four layers), a plain season race carries the seven
     opponents of `Players/Max players` (the HUD read 1ST/1), the session log carries the update and render cost.
  3. Evidence, when the untracked captures exist in out/v35 (native and web screenshots of the plain race, Elimination, Time Trial, Survival, Air Strike, Air Revenge and the results screen).
"""
import os

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
rows = [l.rstrip("\n").split("\t") for l in rd("specs/data/v35-window-run.tsv").splitlines() if l and not l.startswith("#")][1:]
t = {r[0]: r for r in rows}
f = lambda k, i: float(t[k][i])
check("the data file has eight scenarios, six native and two web", len(rows) == 8 and sum(r[0].startswith("native") for r in rows) == 6 and sum(r[0].startswith("web") for r in rows) == 2, str(len(rows)))
check("native race with AI: 14.0 fps against the 30 fps target, render 63.6 ms, update 7.6 ms", f("native_downtown_ai3", 2) < 20 and f("native_downtown_ai3", 4) > 3 * f("native_downtown_ai3", 3))
check("the HUD pass costs about 25 ms per frame (render 63.6 ms with it, 39.2 ms without)", 20 < f("native_downtown_ai3", 4) - f("native_downtown_ai3_nohud", 4) < 30, f"{f('native_downtown_ai3', 4) - f('native_downtown_ai3_nohud', 4):.1f} ms")
check("Vulkan and uncapped Mailbox give the same 14 fps as the Dx12 timer pacing (the limit is not the presentation)", abs(f("native_downtown_ai3_vulkan", 2) - 14.0) < 1 and abs(f("native_downtown_ai3_uncapped", 2) - 14.0) < 1.5)
check("the browser runs the same races at 20 to 22 fps on the integrated GPU", all(19 < f(k, 2) < 23 for k in ("web_season_race", "web_season_elimination")))
fe = rd("ss/ss-sandbox/src/frontend3d.rs")
check("the front-end keeps one 3D layer: the cache is cleared before a load and the light is built once", "self.layers.clear();" in fe and "Some(l) if l.light.is_none() => l.with_light" in fe)
mode = rd("ss/ss-sandbox/src/mode.rs")
check("a plain season race sets the opponents from Max players (Kind::Race arm in mode::options)", "Kind::Race => {" in mode and "rules.max_players.saturating_sub(1)" in mode.split("Kind::Race => {")[1].split("Kind::Elimination")[0])
check("a test locks the seven opponents of the plain race", "fn a_plain_season_race_has_seven_opponents" in rd("ss/ss-sandbox/tests/modes_flow.rs"))
tel = rd("ss/ss-native/src/telemetry.rs") + rd("ss/ss-native/src/main.rs")
check("the 30 s log line carries the update and render cost", "update {:.1} ms, render {:.1} ms per frame" in tel and tel.count("telemetry::Cost::new(") == 2)
shots = ["native/r0.png", "native/el3.png", "native/tt2.png", "native/sw1.png", "native/hl3.png", "native/ar3.png", "native/cr1.png", "web/plain_a.png", "web/elim_d3.png"]
have = [s for s in shots if os.path.exists(os.path.join(ROOT, "out/v35", s))]
check("the captures listed in docs/45 section 13 exist (out/v35 is untracked: skipped when absent)", len(have) == len(shots) or not have, f"{len(have)}/{len(shots)}")
doc = rd("docs/45-web-build.md")
check("docs/45 has section 13 with the per-mode observations, the figures and the findings", all(s in doc for s in ("## 13.", "Out of Memory", "1ST/1", "63.6 ms", "TEXT_VERSION")))
check("annex row", "check_v35_window_run.py" in rd("docs/review/17-annexes.md"))
done()
