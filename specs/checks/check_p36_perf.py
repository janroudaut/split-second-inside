"""SPEC p36-1: the native window's frame rate in a race (docs/45 section 14).

Claims:
  1. Data, specs/data/p36-perf.tsv: the same scripted race at 12.5 fps (HEAD before), 16.0 (the L25 executable: the stall is not a regression), 23.1 (waitable object off), 29.1 (plus the HUD dirty rows).
  2. Code: the native instance disables the Dx12 frame-latency waitable object; the HUD canvas tracks its dirty rows, `HudLayer::draw` reuses its canvas, `to_overlay` converts only those rows and a test
     compares it to the full conversion; the prompt bar clears the TEXT_VERSION field.
"""
import os

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
rows = [l.rstrip("\n").split("\t") for l in rd("specs/data/p36-perf.tsv").splitlines() if l and not l.startswith("#")][1:]
race = [float(r[2]) for r in rows if r[0] == "race_ai3"]
check("four builds of the same race: 12.5, 16.0, 23.1 and 29.1 fps", race == [12.5, 16.0, 23.1, 29.1], str(race))
check("the old L25 binary is as slow as HEAD (no code regression), the two fixes each add", race[1] < 20 and race[2] > 1.8 * race[0] and race[3] > race[2])
nat = rd("ss/ss-native/src/main.rs")
check("ss-native turns the frame-latency waitable object off", "latency_waitable_object = wgpu::Dx12UseFrameLatencyWaitableObject::None" in nat and "idesc.with_env()" in nat)
ras = rd("ss/ss-hud/src/raster.rs")
check("Canvas records the rows put wrote and clear() resets only those", "dirty: (usize, usize)" in ras and "pub fn clear(&mut self)" in ras and "self.dirty = (self.h, 0);" in ras)
check("to_overlay converts the dirty rows only, locked by a test against the full conversion", "overlay_of_dirty_rows_matches_the_full_conversion_and_clear_resets" in ras and "let rows = self.dirty.0 * self.w.." in ras)
hud = rd("ss/ss-sandbox/src/hud.rs")
check("HudLayer::draw reuses one canvas between frames", "scratch: Option<Canvas>" in hud and "self.scratch.take()" in hud and "canvas.clear();" in hud)
check("the prompt bar clears TEXT_VERSION", 'set_path("main.version_txt.text", &Arg::str(""))' in rd("ss/ss-frontend/src/screens.rs"))
doc = rd("docs/45-web-build.md")
check("docs/45 has section 14", all(s in doc for s in ("## 14.", "frame-latency waitable object", "29.1 fps", "0xcf5004")))
check("annex row", "check_p36_perf.py" in rd("docs/review/17-annexes.md"))
done()
