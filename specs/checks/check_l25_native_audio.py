"""SPEC l25: the native audio paths run for real on the default device (docs/42 section 11, task L25).

Claims (the measurements are read from analysis/l25-native-audio.tsv, written by tools/audio/l25_collect.py from window runs; no window is opened here):
  1. Six scenarios (scripted feed, menu keys, race, race with SS_AI_ENGINES, scripted collisions, engine alone): no deadline miss, no late callback, no stream error,
     frames delivered equal the clock within 1 %, mix per callback under 1 ms on average and under 10 ms at worst, driver latency 20..40 ms.
  2. The menu never reaches full scale; its 9 sounds each raise the level by more than 5 dB (events counted in the table); the races do clip (the mix of music, engine
     and effects is not attenuated), and the cut samples stay under 1 % of the output; the engine line sits within 10 % of the section 6.9 prediction.
  3. The sources hold the fixes: Mixer::take_clip_stats and no allocation in render, GrainEngine::render_driven silent before the first drive, Sim::last_drive fed to the
     director by ss-native and ss-web, the capture and bisect switches, SS_AI_ENGINES, the WSLENV list of tools/win-run.sh.
  4. The tests of those fixes pass (mixer, the startup burst and the pilot's throttle on the real archive when the game folder is present), the audio feature builds for
     Windows, ss-audio and ss-web build for wasm32, `forbid(unsafe_code)` stays.
  5. Section 11 of docs/42 and the annex row exist.
"""
import csv
import os
import re
import subprocess

from common import GAME, ROOT, check, done

SS = os.path.join(ROOT, "ss")
ENV = dict(os.environ, CARGO_BUILD_JOBS="3")


def read(p):
    return open(os.path.join(ROOT, p), errors="replace").read()


def sh(cmd, cwd=SS):
    r = subprocess.run(cmd, shell=True, cwd=cwd, env=ENV, capture_output=True, text=True)
    return r.returncode == 0, (r.stdout + r.stderr)[-300:]


# 1 and 2: the measurements
rows = {r["scenario"]: r for r in csv.DictReader(open(os.path.join(ROOT, "analysis/l25-native-audio.tsv")), delimiter="\t")}
f = lambda n, k: float(rows[n][k])
check("six scenarios", sorted(rows) == sorted(["atest", "menu", "race", "ai", "coll", "eng"]), sorted(rows))
check("no deadline miss, late callback or stream error in any scenario", all(int(r["deadline_misses"]) == 0 and int(r["late_callbacks"]) == 0 and int(r["stream_errors"]) == 0 for r in rows.values()))
check("frames delivered equal the clock within 1 %", all(0.99 <= float(r["frames_over_clock"]) <= 1.01 for r in rows.values()), [r["frames_over_clock"] for r in rows.values()])
check("mix per callback: mean under 1 ms, max under 10 ms (the block)", all(float(r["mix_us_mean"]) < 1000 and float(r["mix_us_max"]) < 10000 for r in rows.values()), max(float(r["mix_us_max"]) for r in rows.values()))
check("the longest gap between callbacks is under 20 ms", all(float(r["gap_ms_max"]) < 20 for r in rows.values()), max(float(r["gap_ms_max"]) for r in rows.values()))
check("driver latency 20..40 ms", all(20 <= float(r["latency_ms_mean"]) <= 40 for r in rows.values()), [r["latency_ms_mean"] for r in rows.values()])
check("the menu stays under full scale and has 9 sound events", float(rows["menu"]["peak_pre_clamp"]) < 1.0 and int(rows["menu"]["samples_cut"]) == 0 and int(rows["menu"]["events"]) == 9)
check("the capture of the callback agrees with its counters (samples at full scale = samples cut)", all(r["capture_full_scale_samples"] == r["samples_cut"] for r in rows.values()))
frames = {n: f(n, "seconds") * 48000 * 2 for n in rows}
check("races clip but under 1 % of the samples (the mix is not attenuated like the original's DynamicMixer)", all(0 < int(rows[n]["samples_cut"]) < 0.01 * frames[n] for n in ("race", "ai", "coll", "eng")), {n: rows[n]["samples_cut"] for n in ("race", "ai", "coll", "eng")})
check("the AI engines add clipping over the plain race", int(rows["ai"]["samples_cut"]) > int(rows["race"]["samples_cut"]))
check("the 13 scripted impacts are in the coll log", int(rows["coll"]["events"]) == 13)
check("the engine line stands 3x above the median level, within 10 % of the section 6.9 prediction (race, ai, coll, eng)", all(float(rows[n]["near_line_ratio_median"]) >= 3 and float(rows[n]["near_line_error_pct"]) < 10 for n in ("race", "ai", "coll", "eng")))
check("DC offset of the races stays under 0.05", all(abs(float(rows[n]["dc_offset"])) < 0.05 for n in rows))

# 3: sources
mixer, grain, sim = read("ss/ss-audio/src/mixer.rs"), read("ss/ss-audio/src/grain.rs"), read("ss/ss-sandbox/src/sim.rs")
audio, main, win = read("ss/ss-native/src/audio.rs"), read("ss/ss-native/src/main.rs"), read("tools/win-run.sh")
check("Mixer counts the clamp's cuts and keeps its mono buffer", "pub fn take_clip_stats" in mixer and "vec![0.0; frames]" not in mixer and "self.mono.resize(frames" in mixer)
check("render_driven is silent before the first drive", re.search(r"if let Some\(\(rpm, load\)\) = self\.driven \{\s*self\.render\(rpm, load, out\);", grain) is not None and "unwrap_or((0.0, 0.0))" not in grain)
check("Sim::last_drive is set from the controls actually applied", "pub last_drive: Controls" in sim and "self.last_drive = drive;" in sim)
check("ss-native and ss-web feed the applied throttle", "g.session.sim.last_drive.throttle" in main and "self.session.sim.last_drive.throttle" in read("ss/ss-web/src/lap.rs"))
check("capture, clip, latency and bisect switches in the native backend", all(k in audio for k in ("SS_AUDIO_CAPTURE", "SS_AUDIO_OFF", "late_callbacks", "latency_ns_sum", "float_wav", "OutputCallbackInfo")))
check("SS_AI_ENGINES is read by the window and the scripts pass the new variables", "SS_AI_ENGINES" in main and all(v in win for v in ("SS_AI_ENGINES", "SS_AUDIO_CAPTURE/p", "SS_AUDIO_OFF", "SS_CONFIG/p")))
check("--menu-keys and --script drive the window", "menu_keys" in main and "MENU_KEY_TICKS" in main and "sc.at(g.ticks)" in main)
check("forbid(unsafe_code) in the crates touched", all("#![forbid(unsafe_code)]" in read(p) for p in ("ss/ss-audio/src/lib.rs", "ss/ss-sandbox/src/lib.rs", "ss/ss-native/src/main.rs")))

# 4: tests and builds
ok, out = sh("cargo test -q -j 3 -p ss-audio --lib")
check("ss-audio unit tests (mixer clip counter, grain)", ok, out)
if os.path.isdir(GAME):
    ok2, out2 = sh("cargo test -q --release -j 3 -p ss-sandbox --test audio_engine_start")
    ok3, out3 = sh("cargo test -q --release -j 3 -p ss-sandbox --test ai the_applied_controls")
    check("no burst at the start of the Tonic engine (real archive)", ok2, out2)
    check("the applied controls are the pilot's in an AI race (real archive)", ok3, out3)
ok, out = sh("cargo check -q -j 3 -p ss-native --features audio --target x86_64-pc-windows-gnu")
check("ss-native builds for Windows with the audio feature", ok, out)
ok, out = sh("cargo check -q -j 3 -p ss-audio -p ss-sandbox -p ss-web --target wasm32-unknown-unknown")
check("ss-audio, ss-sandbox and ss-web build for wasm32", ok, out)

# 5: docs
doc = read("docs/42-audio.md")
check("docs/42 section 11 (native run) with its faults and limits", "## 11. The native run" in doc and "**Faults found and fixed.**" in doc and "**Limits.**" in doc)
check("annex row", "check_l25_native_audio.py" in read("docs/review/17-annexes.md"))
done()
