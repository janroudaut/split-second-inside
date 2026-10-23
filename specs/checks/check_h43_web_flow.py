"""SPEC h43-1: the browser build runs the whole season loop without a reload (docs/45 section 16).

Claims:
  1. The worker keeps the menu layer through the race, records the result with the same `finish_race` as `ss-native`, waits the same number of ticks, then hands the
     renderer back to a menu loop (`menu::resume`) that shows the strip, the results and Continue's destination; the next race starts from that menu.
  2. A race gets its own GPU device: a browser frees dropped wgpu resources only when its garbage collector runs, so without `Renderer::recycled` the second level
     loaded over the first one's memory and the canvas stayed black (the probe never landed). The menu layer is rebound to the new device (`MenuLayer::rebind`).
  3. Recorded headless-Chrome runs (`specs/data/web-h43-flow.tsv`, `tools/web-test/h43-flow.mjs`): three races from one page, a picture on the canvas in each, the profile
     written, pause stops the frames, no console error, in English and in French.
  4. Builds for wasm32; the doc section and the annex row exist.
"""
import os
import re
import subprocess

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
env = dict(os.environ, CARGO_BUILD_JOBS="3", CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target")))
cargo = lambda *a: subprocess.run(["nice", "cargo", *a], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)

lap, menu, native = rd("ss/ss-web/src/lap.rs"), rd("ss/ss-web/src/menu.rs"), rd("ss/ss-native/src/main.rs")
render, sbox = rd("ss/ss-render/src/lib.rs"), rd("ss/ss-sandbox/src/menu.rs")
page, worker = rd("tools/web-test/lap.html"), rd("tools/web-test/lap-worker.js")

# ---------------------------------------------------------------- 1. the sequence
check("the result hook of the web loop calls MenuLayer::finish_race once (done_at) and keeps the layer", lap.count("finish_race(") == 1 and "done_at" in lap and "self.career.take()" not in lap)
n_web = re.search(r"RESULTS_DELAY_TICKS: u64 = (\d+)", lap)
n_nat = re.search(r"RESULTS_DELAY_TICKS: u64 = (\d+)", native)
check("the web delay between the finish and the strip equals the native one", bool(n_web and n_nat) and n_web.group(1) == n_nat.group(1), (n_web and n_web.group(1), n_nat and n_nat.group(1)))
check("after the delay the frame loop takes LAP, stops asking for frames and resumes the menu with the renderer", "RESULTS_DELAY_TICKS" in lap and "menu::resume(renderer, caps, p)" in lap and "return;" in lap.split("if back {")[1][:400])
check("resume builds a MenuHost over the same layer, resident, files, rate, tune and audio link, starts the loop and posts the `menu` message", all(k in menu.split("pub(crate) async fn resume")[1] for k in ("p.layer", "p.resident", "p.files", "p.rate", "p.tune", "p.link", "spin()", '"menu"')))
check("start_race hands the layer, files, rate, tune and link to Pending, so every race can come back", all(k in menu for k in ("files: h.files.clone()", "rate: h.rate", "tune: h.tune.clone()", "link: h.link.take()")))
check("the page flips to menu mode on every `menu` message and keys follow the phase", 'm.type === "menu"' in page and 'lap.state === "menu"' in page and "lap_menu_key" in worker)
check("the native loop and the web loop share MenuLayer::finish_race and MenuLayer::pre_race", "finish_race(" in native and "pre_race(" in native and "pre_race(" in menu)

# ---------------------------------------------------------------- 2. device per phase
check("Renderer::recycled destroys the old device and rebuilds the renderer on the same surface", "pub async fn recycled(self" in render and "self.device.destroy()" in render and "self.surface" in render.split("pub async fn recycled")[1][:600])
check("MenuLayer::rebind rebuilds the overlay and drops the backdrop (the menu state is kept)", "pub fn rebind(" in sbox and "Overlay::new(device, format)" in sbox.split("pub fn rebind")[1][:300])
check("the worker recycles the device before a race starts from the menu and again when the menu comes back, and re-attaches the backdrop", menu.count("recycle(") >= 2 and "p.layer.rebind(" in menu and "attach_backdrop" in menu.split("pub(crate) async fn resume")[1][:700])
check("a backdrop load that outlives its host is not put back into the next menu", "Rc::ptr_eq(&l.host.loading, &flag)" in menu)
check("a lost device is reported (not the one this code destroys)", "set_device_lost_callback" in lap and "DeviceLostReason::Destroyed" in lap)
check("ss-render keeps no browser type", not re.search(r"web_sys|wasm_bindgen|js_sys", rd("ss/ss-render/Cargo.toml")))

# ---------------------------------------------------------------- 3. recorded browser runs
rows = [l.split("\t") for l in rd("specs/data/web-h43-flow.tsv").splitlines()]
head, data = rows[0], [dict(zip(rows[0], r)) for r in rows[1:]]
for lang in ("en", "fr"):
    races = [r for r in data if r["label"] == lang and r["kind"] == "race"]
    check(f"[{lang}] three races ran from one page load (two finished through the strip and the results, the third a RETRY EVENT)", [r["n"] for r in races] == ["1", "2", "3"], [r["n"] for r in races])
    check(f"[{lang}] the canvas holds a picture in every race (probe permille above 100)", all(int(r["picture"]) > 100 for r in races), [r["picture"] for r in races])
    s = [r for r in data if r["label"] == lang and r["kind"] == "summary"]
    check(f"[{lang}] Continue went back to the event list, the pause stopped the frames and the resume restarted them", len(s) == 1 and s[0]["stage_after_continue"] == "Event" and s[0]["paused_frames_delta"] == "0" and int(s[0]["resumed_frames_delta"]) > 20, [s[0][k] for k in ("stage_after_continue", "paused_frames_delta", "resumed_frames_delta")] if s else s)
    check(f"[{lang}] the profile text holds the played event once (the best of its two runs) and no console error was raised (the missing favicon excepted)", len(s) == 1 and s[0]["profile_events"] == "1" and s[0]["console_errors"] == "0", [s[0][k] for k in ("profile_events", "console_errors")] if s else s)
    check(f"[{lang}] the first race of the page finished first, as in the native career test (order starts with the player)", races[0]["first"] == "0", races[0]["first"])

# ---------------------------------------------------------------- 4. build, docs
r = cargo("check", "-q", "-p", "ss-web", "-p", "ss-render", "-p", "ss-sandbox", "--target", "wasm32-unknown-unknown")
check("ss-web, ss-render and ss-sandbox build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:].replace("\n", " "))
d45 = rd("docs/45-web-build.md")
sec = d45.split("## 16.")[1].split("\n## ")[0] if "## 16." in d45 else ""
check("docs/45 section 16 documents the sequence, the device per phase, the runs and what is not done", all(k in sec for k in ("recycled", "TransInFinished", "RETRY EVENT", "fps", "[?]")))
check("docs/49 no longer says the web loop has no return to the menu", "the web loop has no return to the menu" not in rd("docs/49-career-and-saves.md"))
check("the annex lists this check", "check_h43_web_flow.py" in rd("docs/review/17-annexes.md"))
done()
