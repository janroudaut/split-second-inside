"""SPEC u29: the opt-in output limiter (docs/42 section 12, task U29).

Claims:
  1. The limiter is off unless asked: Mixer::limiter starts None, it is built only by GameAudio::enable_limiter, which the native backend calls for SS_AUDIO_LIMITER / --audio-limiter /
     [audio] limiter = true and the web page for audio_limiter(true) / ?audio-limiter=1; the settings file text of the default settings is unchanged.
  2. The unit tests pass: identity under threshold (bit for bit, delayed by the latency), no sample above the ceiling, continuous gain, documented attack and release,
     block-size independence, DC removal, the mixer default; ss-audio builds for wasm32; no unsafe; no allocation in `process`.
  3. Measured on the six L25 scenarios (analysis/u29-audio-limiter.tsv, written by tools/audio/u29_collect.py from window runs with and without the limiter): with it no sample reaches
     full scale and the capture peak is the ceiling, without it the races clip; the DC offset falls under 0.001; no deadline miss or stream error; mean reduction stays small.
  4. Distortion on steady sines (analysis/u29-limiter-thd.tsv, ss-audio example limiter_probe): below the ceiling nothing changes, above it the THD is far under the hard clamp's.
  5. Section 12 of docs/42 and the annex row exist.
"""
import csv
import os
import re
import subprocess

from common import ROOT, check, done

SS = os.path.join(ROOT, "ss")
ENV = dict(os.environ, CARGO_BUILD_JOBS="3")


def read(p):
    return open(os.path.join(ROOT, p), errors="replace").read()


def sh(cmd):
    r = subprocess.run(cmd, shell=True, cwd=SS, env=ENV, capture_output=True, text=True)
    return r.returncode == 0, (r.stdout + r.stderr)[-300:]


lim, mixer, game = read("ss/ss-audio/src/limiter.rs"), read("ss/ss-audio/src/mixer.rs"), read("ss/ss-audio/src/game.rs")
nat, main, sbx, web = read("ss/ss-native/src/audio.rs"), read("ss/ss-native/src/main.rs"), read("ss/ss-native/src/sandbox.rs"), read("ss/ss-web/src/audio.rs")
model = read("ss/ss-settings/src/model.rs")

# 1
check("the mixer's limiter starts None and only enable_limiter builds one", "limiter: None" in mixer and game.count("Limiter::new") == 1 and "Limiter::new" not in nat + web + main)
check("native: SS_AUDIO_LIMITER, --audio-limiter and the settings file reach the backend", all(k in nat for k in ('"SS_AUDIO_LIMITER"', "enable_limiter")) and '"--audio-limiter"' in sbx and "audio::LIMITER.store(sandbox.audio_limiter || stored.audio_limiter" in main)
check("web: audio_limiter(on) and the ?audio-limiter=1 page parameter", "pub fn audio_limiter" in web and "enable_limiter(true)" in web and "audio-limiter" in read("tools/web-test/audio.js"))
check("settings: [audio] limiter parsed, written only when on", 'ini.section("audio")' in model and "if self.audio_limiter" in model and "SS_AUDIO_LIMITER" in read("tools/win-run.sh"))
check("the default render path is the old one (master, count, clamp) around an optional stage", "let v = *s * self.master;" in mixer and "*s = s.clamp(-1.0, 1.0);" in mixer and "if let Some(l) = &mut self.limiter" in mixer)

# 2
body = lim[lim.index("pub fn process"):lim.index("pub fn take_stats")]
check("forbid(unsafe_code) in ss-audio; no allocation in process", "#![forbid(unsafe_code)]" in read("ss/ss-audio/src/lib.rs") and not re.search(r"vec!|Vec::|\.push\(|Box::|to_vec|collect", body))
ok, out = sh("cargo test -q -j 3 -p ss-audio --lib limiter")
check("limiter unit tests (identity, ceiling, continuity, attack/release, blocks, DC, stats)", ok and "7 passed" in out, out)
ok, out = sh("cargo test -q -j 3 -p ss-audio --lib mixer")
check("mixer tests incl. limiter off by default", ok, out)
ok, out = sh("cargo test -q -j 3 -p ss-settings")
check("settings round trip of [audio] limiter", ok, out)
ok, out = sh("cargo check -q -j 3 -p ss-audio -p ss-web --target wasm32-unknown-unknown")
check("ss-audio and ss-web build for wasm32", ok, out)
ok, out = sh("cargo check -q -j 3 -p ss-native --features audio --target x86_64-pc-windows-gnu")
check("ss-native builds for Windows with the audio feature", ok, out)

# 3
rows = list(csv.DictReader(open(os.path.join(ROOT, "analysis/u29-audio-limiter.tsv")), delimiter="\t"))
by = {(r["scenario"], r["limiter"]): r for r in rows}
names = ["atest", "menu", "race", "ai", "coll", "eng"]
check("six scenarios, each with and without the limiter", all((n, m) in by for n in names for m in ("on", "off")))
on = [by[(n, "on")] for n in names]
check("limiter on: not one sample at full scale, capture peak at the 0.9 ceiling or under", all(int(r["capture_full_scale_samples"]) == 0 and float(r["capture_peak"]) <= 0.9001 for r in on))
check("limiter off: the four clipping scenarios clip (the default is unchanged)", all(int(by[(n, "off")]["capture_full_scale_samples"]) > 0 for n in ("race", "ai", "coll", "eng")) and int(by[("menu", "off")]["capture_full_scale_samples"]) == 0)
check("the limiter saw the clipping mixes (pre-limiter peak over 1.3 in race, ai, coll, eng)", all(float(by[(n, "on")]["peak_pre_limiter"]) > 1.3 for n in ("race", "ai", "coll", "eng")))
check("max gain reduction under 7 dB and mean under 0.5 dB in every scenario", all(float(r["lim_max_db"]) < 7 and float(r["lim_mean_db"]) < 0.5 for r in on), [(r["scenario"], r["lim_max_db"], r["lim_mean_db"]) for r in on])
check("DC offset under 0.001 with the limiter (races were -0.016 to -0.035 without)", all(abs(float(r["dc_offset"])) < 0.001 for r in on) and all(abs(float(by[(n, "off")]["dc_offset"])) > 0.01 for n in ("race", "ai", "coll", "eng")))
check("no deadline miss, late callback or stream error; mix under 1 ms on average", all(int(r["deadline_misses"]) == 0 and int(r["stream_errors"]) == 0 and float(r["mix_us_mean"]) < 1000 for r in on))
check("the menu is barely touched: reduction under 1 dB, rms within 1 dB", float(by[("menu", "on")]["lim_max_db"]) < 1 and abs(float(by[("menu", "on")]["rms_db_active_mean"]) - float(by[("menu", "off")]["rms_db_active_mean"])) < 1.0)

# 4
thd = list(csv.DictReader(open(os.path.join(ROOT, "analysis/u29-limiter-thd.tsv")), delimiter="\t"))
check("sines under the ceiling pass unchanged (amp 0.5, 0.85)", all(float(r["peak_out"]) == float(r["amp"]) and float(r["thd_limiter_pct"]) < 0.01 for r in thd if float(r["amp"]) <= 0.85))
check("sines over the ceiling at 220 Hz and up: THD under 0.1 %, output peak at 0.9, hard clamp over 7 %", all(float(r["thd_limiter_pct"]) < 0.1 and abs(float(r["peak_out"]) - 0.9) < 1e-3 and float(r["thd_hard_clamp_pct"]) > 7 for r in thd if float(r["amp"]) > 1 and int(r["hz"]) >= 220))
check("at 60 Hz (half period longer than the look-ahead) THD stays under 2 % against the clamp's 7 to 22 %", all(float(r["thd_limiter_pct"]) < 2 for r in thd if int(r["hz"]) == 60))

# 5
doc = read("docs/42-audio.md")
check("docs/42 section 12 (limiter)", re.search(r"^## 12\. .*[Ll]imiter", doc, re.M) is not None)
check("annex row", "check_u29_audio_limiter.py" in read("docs/review/17-annexes.md"))
done()
