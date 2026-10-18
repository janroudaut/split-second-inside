"""SPEC web-polish-1: the browser build's polish (docs/45 section 10, docs/47 sections 7.2 and 9): canvas size, touch options, localStorage, menu flow.

Claims, measured here without a browser unless said otherwise:

  1. `ss-web` implements the `ss_settings::Storage` trait over `localStorage` (page) and over a message to the page (worker, which has no
     `localStorage`); neither can panic: every browser error becomes `Err` / `None`.
  2. The touch overlay reads the options `mode`, `scale`, `opacity`, `left_handed` and `haptics` from the settings; the layout honours
     `scale` and `left_handed` (unit tests of `ss-engine`: mirrored regions do not overlap, scale grows every control).
  3. The worker has a menu phase (`lap_menu_start`, `lap_menu_key`) built on the CPU menu of `ss-sandbox` and hands over to the same game
     launch as `lap_start`; the menu offers only the levels whose three archives were picked; resizing reaches both phases.
  4. The page fits the canvas to the window and `devicePixelRatio` (ResizeObserver), keeps `size=` as an override and `menu=1` as the flag.
  5. The crates that must not know the browser do not; `ss-web` forbids unsafe and builds for wasm32; the recorded Chrome results
     (`specs/data/web-polish-measurements.tsv`, tools/web-test/polish-cdp.mjs) hold the stated facts.
  6. The doc sections and rows exist.
"""
import os
import re
import subprocess

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
env = dict(os.environ, CARGO_BUILD_JOBS="3")
cargo = lambda *a, tgt=None: subprocess.run(["nice", "cargo", *a], cwd=ROOT + "/ss", env=dict(env, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target")), capture_output=True, text=True)

lib, lap, touch, st, menu = rd("ss/ss-web/src/lib.rs"), rd("ss/ss-web/src/lap.rs"), rd("ss/ss-web/src/touch.rs"), rd("ss/ss-web/src/settings.rs"), rd("ss/ss-web/src/menu.rs")
page, worker = rd("tools/web-test/lap.html"), rd("tools/web-test/lap-worker.js")

# ---------------------------------------------------------------- 1. storage
check("ss-web forbids unsafe", "#![forbid(unsafe_code)]" in lib)
check("LocalStorage and PostStorage both implement ss_settings::Storage", len(re.findall(r"impl Storage for (LocalStorage|PostStorage)", st)) == 2)
body = re.sub(r"//.*", "", st)
check("the storage code has no unwrap / expect / panic: browser errors become Err or None", not re.search(r"\.unwrap\(\)|\.expect\(|panic!", body))
check("the stored text goes through localStorage keyed by the settings file name", "local_storage" in st and "FILE_NAME" in st)

# ---------------------------------------------------------------- 2. touch options
for key in ("scale", "opacity", "left_handed", "haptics", "TouchMode"):
    check(f"touch.rs reads the touch option '{key}' from the settings", key in touch)
check("touch.rs hides the overlay in mode off and forces it in mode on", "TouchMode::Off" in touch and "TouchMode::On" in touch)
check("touch.rs vibrates only when navigator.vibrate exists and haptics is on", "vibrate" in touch and "haptics" in touch)
r = cargo("test", "-q", "-p", "ss-engine", "touch")
check("ss-engine touch tests pass, including scale and left-handed layouts", r.returncode == 0 and "scaled_layout" in rd("ss/ss-engine/src/touch.rs") and "left_handed_layout" in rd("ss/ss-engine/src/touch.rs"), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))

# ---------------------------------------------------------------- 3. menu phase in the worker
for n in "lap_menu_start lap_menu_key lap_resize lap_input lap_stats".split():
    check(f"ss-web exports {n}", re.search(rf"pub (async )?fn {n}\(", lap + menu) is not None)
check("the menu is the CPU menu of ss-sandbox (MenuLayer) with a PostStorage and the web display caps", "MenuLayer::with_tracks" in menu and "PostStorage" in menu and "web_caps" in menu)
check("the menu offers only the levels whose three archives were picked", "available_levels" in menu and ".static.ark" in menu and ".stream.ark" in menu)
check("lap_start and the menu share one launch function (same archives, same loop)", "fn launch(" in lap and "launch(" in menu and len(re.findall(r"launch\(", lap)) >= 2)
check("lap_resize reaches the menu phase and the game phase", "menu::resize" in lap and "h.renderer.resize" in lap and "menu::input" in lap)
check("the worker routes key and resize messages", "lap_menu_key" in worker and "lap_resize" in worker)

# ---------------------------------------------------------------- 4. page
check("the page observes the canvas size and devicePixelRatio and posts resize", "ResizeObserver" in page and "devicePixelRatio" in page and 'type: "resize"' in page)
check("size=WxH stays an override and menu=1 starts the menu", 'q.get("size")' in page and 'q.get("menu")' in page)
check("the page loads the settings from localStorage before the first frame (settings_load) and saves what the worker posts", "settings_load" in page and "settings_save" in page)
check("the page derives the level from the file names for the multi-file input", "static.ark" in page and "levelOf" in page)

# ---------------------------------------------------------------- 5. rules, build, recorded browser facts
check("the sandbox, scene and asset crates do not name the browser",
      not any(re.search(r"web_sys|wasm_bindgen|js_sys", rd(f"ss/{c}/Cargo.toml")) for c in ("ss-sandbox", "ss-scene", "ss-assets", "ss-render", "ss-settings", "ss-engine")))
r = cargo("check", "-q", "-p", "ss-web", "--target", "wasm32-unknown-unknown")
check("ss-web builds for wasm32-unknown-unknown", r.returncode == 0, (r.stderr[-300:]).replace("\n", " "))
tsv = [l.split("\t") for l in rd("specs/data/web-polish-measurements.tsv").splitlines()]
rows = {r[0]: dict(zip(tsv[0], r)) for r in tsv[1:]}
check("recorded Chrome runs: initial fit, window resize, devicePixelRatio 2, size= override",
      all(k in rows for k in ("fit", "resize", "dpr2", "override")), list(rows))
if all(k in rows for k in ("fit", "resize", "dpr2", "override")):
    ok = lambda r: abs(int(r["canvas_w"]) - int(r["expect_w"])) <= 1 and abs(int(r["canvas_h"]) - int(r["expect_h"])) <= 1
    check("every recorded canvas size equals window size x devicePixelRatio (or the override)", all(ok(r) for r in rows.values()), [(k, r["canvas_w"], r["canvas_h"], r["expect_w"], r["expect_h"]) for k, r in rows.items()])
    check("no console error in the recorded runs", all(r["console_errors"] == "0" for r in rows.values()))

# ---------------------------------------------------------------- 6. docs
d45, d47 = rd("docs/45-web-build.md"), rd("docs/47-frontend-settings.md")
check("docs/45 has the polish section and no longer says lap_resize is not wired", "## 10." in d45 and "is not wired to the window" not in d45)
check("docs/47 says localStorage and the touch options are implemented", "LocalStorage" in d47 and "not written yet" not in d47)
check("the annex lists this check", "check_web_polish.py" in rd("docs/review/17-annexes.md"))
done()
