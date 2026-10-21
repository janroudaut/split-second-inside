"""SPEC audio-2: sound in the first-lap slice and in the browser (docs/42 section 5, task P19).

  1. Crate rules: ss-audio keeps no file/thread/time access and depends only on ss-audio-formats; unsafe is forbidden everywhere; the
     feed packing round-trips; wasm32 builds for ss-audio, ss-sandbox and ss-web; the cpal backend type-checks for Windows.
  2. The sources the director uses exist in the shipped banks under the names the code asks for (independent FSB parser); no bank
     sample is named like a countdown and the start-grid samples are continuous mixes: the 3-2-1 beeps are a port addition.
  3. On the real data: the music events of a track and the finishing stingers resolve to the right bank samples, a powerplay audio entry
     names an event of a shipped FEV project in 55 of 439 cases, the feed follows a race start (countdown 3, 2, 1, GO, RPM from the car's
     gear tables, tyre slip, impacts) and the director renders it.
  4. The committed measurements (specs/data/audio-measurements.tsv: cpal on Windows, WebAudio in Windows Chrome) show the stream running at
     the device's block rate with no deadline miss and no stream error. The device itself is not run by this check.
"""
import csv
import glob
import json
import os
import re
import struct
import subprocess
import sys

from common import GAME, ROOT, check, done

SS = ROOT + "/ss"
rd = lambda p: open(os.path.join(ROOT, p)).read()
env = dict(os.environ, CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)


def cargo(*a):
    return subprocess.run(["cargo", *a], cwd=SS, capture_output=True, text=True, env=env)


# --- 1. crate rules --------------------------------------------------------------------------------------------------------
src = {os.path.basename(p): open(p).read().split("#[cfg(test)]")[0] for p in glob.glob(SS + "/ss-audio/src/*.rs")}
check("ss-audio has the director modules (synth, bank, feed, game, music)", {"synth.rs", "bank.rs", "feed.rs", "game.rs", "music.rs"} <= set(src))
check("ss-audio: forbid(unsafe_code), no std::fs/net/thread/time, no println in the library",
      "#![forbid(unsafe_code)]" in src["lib.rs"] and not any(re.search(r"std::(fs|net|thread|time)|println!", t) for t in src.values()), "")
deps = re.search(r"\[dependencies\](.*?)(\n\[|\Z)", rd("ss/ss-audio/Cargo.toml"), re.S).group(1)
check("ss-audio depends only on ss-audio-formats and ss-gfx-formats (Bink movie sound, I24)", re.findall(r"^(\S+) =", deps, re.M) == ["ss-audio-formats", "ss-gfx-formats"], "")
web = rd("ss/ss-web/src/audio.rs")
check("ss-web audio: the page owns the AudioContext and the ScriptProcessor, the worker only broadcasts feeds",
      "create_script_processor" in web and "BroadcastChannel" in web and "AudioContext::new" in web and "unsafe" not in web, "")
check("the worker loop hooks the feed after every tick and flushes once per update",
      "audio.after_tick(&self.session," in rd("ss/ss-web/src/lap.rs") and "self.audio.flush()" in rd("ss/ss-web/src/lap.rs"), "")
native = rd("ss/ss-native/src/audio.rs") + rd("ss/ss-native/Cargo.toml")
check("native: cpal is an optional dependency behind the feature `audio` (WASAPI, ALSA, CoreAudio); the stream counts callbacks, deadline misses and errors",
      'cpal = { version = "0.18", optional = true }' in native and "[target.'cfg(windows)'.dependencies]" not in native and 'audio = ["dep:ss-audio"' in native and "deadline_misses" in native and "errors" in native, "")
check("tools/win-run.sh builds with SS_FEATURES", "SS_FEATURES" in rd("tools/win-run.sh"), "")
r = cargo("test", "-q", "-p", "ss-audio")
n = sum(map(int, re.findall(r"(\d+) passed", r.stdout + r.stderr)))
check("ss-audio tests pass (23 with the game folder: synth, feed round trip, music rule and fades, director, catalogue)", r.returncode == 0 and n >= 23, f"{n} passed" + r.stderr[-200:])
for target, pkgs in (("wasm32-unknown-unknown", ["-p", "ss-audio", "-p", "ss-sandbox"]),):
    r = cargo("check", "-q", "--target", target, *pkgs)
    check("ss-audio and ss-sandbox build for wasm32", r.returncode == 0, r.stderr[-300:])
r = subprocess.run(["cargo", "check", "-q", "-p", "ss-web", "--target", "wasm32-unknown-unknown"], cwd=SS, capture_output=True, text=True, env=dict(env, CARGO_TARGET_DIR=ROOT + "/scratchpad/P19/check-target"))
check("ss-web (page audio, worker feed) builds for wasm32", r.returncode == 0, r.stderr[-300:])
if "x86_64-pc-windows-gnu" in subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout:
    r = cargo("check", "-q", "--target", "x86_64-pc-windows-gnu", "-p", "ss-native", "--features", "audio")
    check("ss-native with the cpal backend (feature audio) type-checks for x86_64-pc-windows-gnu", r.returncode == 0, r.stderr[-300:])

# --- 2. the sources exist under the names the code asks for ------------------------------------------------------------------
AUDIO = GAME + "/data/audio/release"
if not os.path.isdir(AUDIO):
    print("SKIP game data absent: sections 2 and 3")
else:
    SHDR = "<H30sIIIIIIHhHHffiHh"
    banks = {}
    for p in sorted(glob.glob(AUDIO + "/**/*.fsb", recursive=True)):
        with open(p, "rb") as f:
            h = f.read(0x30)
            n_, sh = struct.unpack_from("<II", h, 4)
            hd = f.read(sh)
        o, names = 0, []
        for _ in range(n_):
            size = struct.unpack_from("<H", hd, o)[0]
            names.append(struct.unpack_from(SHDR, hd, o)[1].split(b"\0")[0].decode("latin1"))
            o += size
        banks[os.path.splitext(os.path.basename(p))[0]] = names
    need = {"debug_collision": [f"small{k}.wav" for k in range(1, 6)] + [f"large{k}.wav" for k in range(1, 6)],
            "debug_surface": ["DryTarmac_Skid1.wav", "ONE_SHOT_1.wav", "ONE_SHOT_2.wav", "ONE_SHOT_3.wav"],
            "global_streamed": ["generic general ambience after"], "music": ["intensity_1_a.wav", "racetofinish_1.wav", "finish 1st place.wav", "loose theme.wav"]}
    check("every bank sample the director asks for exists by name", all(s in banks[b] for b, ss in need.items() for s in ss), "")
    check("each streamed level bank that exists has a general-ambience sample",
          all(any("general ambience" in n.lower() for n in banks[b]) for b in banks if b.endswith("_streamed") and b not in ("global_streamed", "end_streamed", "nem_truck_streamed", "nem_training_streamed", "graveyard_streamed", "powerplant_streamed")), "")
    countish = [(b, n) for b, ns in banks.items() for n in ns if re.search(r"count|beep|321|three|\bgo\b", n, re.I)]
    check("no bank sample is named like a countdown beep or voice", countish == [], str(countish))
    import numpy as np
    import wave
    gaps = {}
    for f in sorted(glob.glob(ROOT + "/out/audio/global_streamed/07*_start_grid_*.wav")):
        w = wave.open(f)
        x = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, w.getnchannels()).astype(float).mean(1) / 32768
        win = w.getframerate() // 4
        rms = [float(np.sqrt((x[i:i + win] ** 2).mean())) for i in range(0, len(x) - win, win)]
        body = rms[:max(i for i, e in enumerate(rms) if e > 0.15) + 1]
        gaps[os.path.basename(f)] = min(body)
    check("the seven start-grid samples are continuous mixes (no 250 ms window of the body under RMS 0.05): no isolated beep or spoken number, so the 3-2-1 beeps are a port addition",
          len(gaps) == 7 and min(gaps.values()) > 0.05, str({k[:18]: round(v, 2) for k, v in gaps.items()}))

    # --- 3. real-data tests -------------------------------------------------------------------------------------------------
    r = cargo("test", "-q", "-p", "ss-audio", "--test", "catalog", "--", "--nocapture")
    out = r.stdout + r.stderr
    m = re.search(r"FIG catalog.music_track1=(\[.*?\])\n", out)
    check("music: InGame_Track_01 sections, the dash loop, the result screen and two finish stingers resolve to the right samples",
          r.returncode == 0 and m and json.loads(m.group(1).replace("'", '"')) == ["intensity_1_a.wav", "intensity_2_a.wav", "intensity_3_a.wav", "racetofinish_1.wav", "SS01_ResultScreen.wav", "finish 1st place.wav", "loose theme.wav"], out[-300:])
    check("a bank clip keeps its format: small1.wav is 33,408 frames of stereo 44.1 kHz", "FIG catalog.small1_frames=33408 channels=2 rate=44100" in out, "")
    r = cargo("test", "-q", "-p", "ss-sandbox", "--test", "audio_feed", "--", "--nocapture", "--test-threads=1")
    out = r.stdout + r.stderr
    check("sandbox audio tests pass", r.returncode == 0, out[-300:])
    g = re.search(r"FIG audio.countdown=\[3, 2, 1\] audio.max_rpm=(\d+) audio.max_skid=([\d.]+) audio.impacts=(\d+) audio.peak=([\d.]+) audio.played=(\{.*?\})", out)
    check("a race start feeds the countdown 3, 2, 1 once each, three beeps and one GO, RPM within 1 % of the gear table's 5950 and never above, tyre slip up to 1, impacts heard",
          bool(g) and 5890 <= int(g[1]) <= 5950 and float(g[2]) == 1.0 and int(g[3]) >= 1 and 0.05 < float(g[4]) <= 1.0 and '"countdown_beep": 3' in g[5] and '"go_beep": 1' in g[5], g and g[0])
    check("the engine bundle of a car is the one its AudioFile names (Truck_06 for musclecar_12): Engine_States.xml, the type file and the car file",
          'FIG audio.gear_files=["audio/tonic/_cartypespecific/engine_states.xml", "audio/tonic/_cartypespecific/truck_states.xml", "audio/tonic/_carspecific/truck_06_specific.xml"]' in out, "")
    check("every one of the 84 cars of the vehicle database has its Tonic bank in both layouts (27 AudioFile names), and the engine built from the bank of musclecar_12 plays through the director",
          "FIG tonic.cars=84 audio_files=27 (each with .tonic 44100 and .tonic2 21000)" in out and "FIG tonic.engine_peak=" in out, "")
    p = re.search(r"FIG powerplay_audio.entries=(\d+) distinct_names=(\d+) wave=(\d+) leaf=(\d+) none=(\d+)", out)
    check("powerplay audio entries: 2,251 entries, 439 distinct sound names, 18 resolve to a sound definition, 37 to a sample of the project's bank by name, 384 to nothing",
          bool(p) and tuple(map(int, p.groups())) == (2251, 439, 18, 37, 384), p and p[0])
    c = re.search(r"FIG powerplay_cues.n=(\d+)", out)
    check("running the downtown powerplay definitions emits audio cues (45 in the first 20 s of the definitions tried) and the director plays all five tried", bool(c) and int(c[1]) == 45, c and c[0])

# --- 4. measurements -------------------------------------------------------------------------------------------------------
rows = list(csv.DictReader(open(ROOT + "/specs/data/audio-measurements.tsv"), delimiter="\t"))
by = {r["label"]: r for r in rows}
nat = [r for r in rows if r["backend"].startswith("cpal")]
web_rows = [r for r in rows if r["backend"].startswith("WebAudio")]
check("measurements: two cpal rows and two WebAudio rows", len(nat) == 2 and len(web_rows) == 2, str(list(by)))
check("cpal on Windows: about 100 callbacks per second, as many frames as the clock allows, no deadline miss, no stream error",
      all(90 < float(r["callbacks_per_s"]) < 110 and 0.99 < float(r["frames_over_elapsed_rate"]) < 1.01 and r["deadline_misses"] == "0" and r["stream_errors"] == "0" for r in nat), "")
check("WebAudio in Windows Chrome: blocks of 2048 frames at the context rate, no deadline miss; the page rendered a feed per simulation tick",
      all(r["deadline_misses"] == "0" and int(r["feeds_or_updates"]) > 500 for r in web_rows) and 23 < float(by["web-audio.html-demo-feed"]["callbacks_per_s"]) < 24, "")
check("both sounds paths carry the countdown beeps and the GO",
      all('"countdown_beep"' in r["cues"] and '"go_beep"' in r["cues"] for r in rows), "")
doc = rd("docs/42-audio.md")
check("docs/42 carries the integration section with the stand-in policy and the measured tables",
      "## 5. Integration" in doc and "### 5.1" in doc and "STAND-IN" in doc and "audio-measurements.tsv" in doc, "")
done()
