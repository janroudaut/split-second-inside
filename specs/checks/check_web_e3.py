"""SPEC web-e3-1: the browser build at parity with the native one (docs/45 section 11, docs/42 section 5.5b, docs/49 section 5b).

Claims, measured here without a browser unless said otherwise:

  1. The worker sends the page the FMOD event projects of `resident.ark`, the car's Tonic bank, its tuning and its engine settings; the page
     installs the grain engine, the Tonic state engine and the event bank, plays the menu key sounds and can record its output.
  2. The page options `flying`, `intro`, `laps`, `ai`, `drive`, `car` reach the sandbox `Options` for the direct and the menu launch.
  3. The 3D front-end backdrop is driven from the worker menu without blocking the frame (`take_backdrop`, `prepare_with`), and no
     `Instant::now` runs on wasm32.
  4. `ss-web` forbids unsafe and builds for wasm32-unknown-unknown; the native crates touched still build.
  5. The recorded headless Chrome runs (`specs/data/web-e3-measurements.tsv`, `web-e3-lap-measurements.tsv`; tools/web-test/e3-*.mjs) hold
     the stated facts: a season race raced to the finish by the AI driver stores its result in localStorage and the page reload keeps it,
     a blocked localStorage leaves menu and race running, the engine is the Tonic bank with the state engine and the event bank, the
     collision / landing / scrape / tyre / menu events started, no deadline miss, the engine note at the native frequencies, the 3D layers.
  6. The doc sections and rows exist.
"""
import os
import re
import subprocess

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
env = dict(os.environ, CARGO_BUILD_JOBS="3")
cargo = lambda *a: subprocess.run(["nice", "cargo", *a], cwd=ROOT + "/ss", env=dict(env, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target")), capture_output=True, text=True)

audio, lap, menu = rd("ss/ss-web/src/audio.rs"), rd("ss/ss-web/src/lap.rs"), rd("ss/ss-web/src/menu.rs")
page, worker, ajs = rd("tools/web-test/lap.html"), rd("tools/web-test/lap-worker.js"), rd("tools/web-test/audio.js")

# ---------------------------------------------------------------- 1. audio
for kind in ("engine", "events", "play"):
    check(f"the page handles the '{kind}' message of the worker", f'Some("{kind}")' in audio)
check("the worker sends the event projects of resident.ark (EVENT_PROJECTS) and the engine settings", "EVENT_PROJECTS" in audio and "engine_settings" in audio)
check("the page installs grain engine, state engine and event bank", all(s in audio for s in ("use_grain_engine", "use_state_engine", "use_event_bank")))
check("the page asks for the setup when its context starts (hello) and the worker answers every request", "hello" in ajs and "fn wanted" in audio and "fn resend" in audio)
check("menu key sounds go from the worker menu to the page", "take_sounds" in menu and "l.play(" in menu and 'Some("play")' in audio)
check("the page records the output and the engine marks, and can post them to the local server", "audio_capture" in audio and "upload" in ajs and "audio_probe" in audio)
check("the loops start with the first race feed, not in the menu", "start_loops" in audio and "stop_loops" in audio)
check("ss-audio exposes player_rpm and start_loops", "pub fn player_rpm" in rd("ss/ss-audio/src/game.rs") and "pub fn start_loops" in rd("ss/ss-audio/src/game.rs"))

# ---------------------------------------------------------------- 2. options
for k in ("flying", "intro", "laps", "ai", "drive", "car"):
    check(f"the option '{k}' is parsed by tune() and listed by the page", (f'("{k}"' if k != "drive" else '"drive=1"') in lap and f'"{k}"' in page)
check("both launches apply the options", "tune(&mut options" in lap and "super::lap::tune(&mut options" in menu)
check("the page forwards the options to both worker messages", page.count("tune") >= 3 and "m.tune" in worker)

# ---------------------------------------------------------------- 3. 3D backdrop
f3 = rd("ss/ss-sandbox/src/frontend3d.rs")
check("frontend3d times its loads through a Clock that reads zero on wasm32", "struct Clock" in f3 and 'target_arch = "wasm32"' in f3 and "std::time::Instant::now()" not in f3.replace("then(std::time::Instant::now)", ""))
check("the backdrop splits prepare into prepare_with (plain values) and needs_load", "pub async fn prepare_with" in f3 and "pub fn needs_load" in f3)
check("the web menu loads a new layer off the frame and polls a loaded one once", "take_backdrop" in menu and "spawn_local" in menu and "Waker::noop" in menu and "fe3d=0" in menu)

# ---------------------------------------------------------------- 4. rules and build
check("ss-web forbids unsafe", "#![forbid(unsafe_code)]" in rd("ss/ss-web/src/lib.rs"))
r = cargo("check", "-q", "-p", "ss-web", "--target", "wasm32-unknown-unknown")
check("ss-web builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:].replace("\n", " "))
r = cargo("check", "-q", "-p", "ss-sandbox", "-p", "ss-audio", "-p", "ss-native")
check("the native crates touched still build", r.returncode == 0, r.stderr[-300:].replace("\n", " "))

# ---------------------------------------------------------------- 5. recorded browser facts
m = {}
for l in rd("specs/data/web-e3-measurements.tsv").splitlines()[1:]:
    i, k, v = l.split("\t")
    m[(i, k)] = v
g = lambda i, k: m.get((i, k))
check("a season race was raced to the finish by the AI driver and its result stored", g("profile", "race_finished_by_ai_driver") == "True" and g("profile", "stored_after_race_has_result") == "True")
check("the stored profile is identical after a page reload", g("profile", "same_after_reload") == "True")
check("a blocked localStorage leaves the menu and the race running with no console error", g("nostorage", "localstorage_throws_at_menu") == "True" and g("nostorage", "race_state") == "running" and g("nostorage", "console_errors") == "0")
check("no console error in the profile and audio runs", g("profile", "console_errors") == "0" and g("audio", "console_errors") == "0")
check("the engine is the Tonic bank, with the state engine and the event bank, no missing recording", g("audio", "engine") == "tonic" and g("audio", "state_engine_note") == "True" and g("audio", "event_bank") == "True" and g("audio", "event_miss") == "0")
paths = {k for (i, k) in m if i == "audio_event"}
check("collision, landing, scrape and tyre events started in the race", {"Collision/Generic/Generic", "Surface/Landing/LandImpact", "Scrapes/Looping/Sparks#tick", "Surface/Tarmac/Tyre_Left#tick"} <= paths, sorted(paths))
check("the menu key sounds started from the event bank", "Menu/Menu/PromptConfirm" in (g("menu_audio", "paths") or ""))
check("no deadline miss of the audio callback", g("audio", "deadline_misses") == "0" and g("menu_audio", "deadline_misses") == "0")
native = {"0": 48.7, "0.2": 86.8, "0.4": 30.8, "1": 58.4}
check("the engine note of the wasm render equals the native table (docs/42 section 6.9) within 4 % on the shared lines",
      all(abs(float(g("probe_f0_hz", k)) / v - 1) < 0.04 for k, v in native.items()), [(k, g("probe_f0_hz", k)) for k in native])
check("three 3D front-end layers were loaded in the browser with no console error", all(g("fe3d", f"{n}_draws") for n in ("FE_title_screen", "FE_main_menu", "FE_episode_select")) and g("fe3d", "console_errors") == "0")
lapm = [l.split("\t") for l in rd("specs/data/web-e3-lap-measurements.tsv").splitlines()]
rows = {r[0]: dict(zip(lapm[0], r)) for r in lapm[1:]}
check("the plain and the flying-start + 7 AI laps loaded and ran with no console error", {"e3_plain", "e3_ai7_flying"} <= set(rows) and all(r["console_errors"] == "0" for r in rows.values()))

# ---------------------------------------------------------------- 6. docs
d45, d42, d49 = rd("docs/45-web-build.md"), rd("docs/42-audio.md"), rd("docs/49-career-and-saves.md")
check("docs/45 has the parity section", "## 11." in d45 and "flying=1" in d45)
check("docs/42 has the browser parity section and no longer says the state engine runs only in the Windows window", "### 5.5b" in d42 and "The state engine runs only in the Windows window" not in d42)
check("docs/49 records the browser run of the profile", "Browser run (E3)" in d49)
check("the annex lists this check", "check_web_e3.py" in rd("docs/review/17-annexes.md"))
done()
