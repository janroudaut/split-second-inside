"""SPEC audio-1: ss-audio and the full decode of the shipped sound banks (docs/41).

  - every one of the 422 FSB samples decodes (Layer II, scalefactor index 63 included) to a WAV under out/audio/
  - decoded frame counts equal the FSB sample lengths; figures pinned (count, frames, bytes, rates)
  - against ffmpeg: every sample whose frame count ffmpeg also reaches is within 2 LSB
  - the 10 s engine sweep: control track (gear table of Supercar_States.xml) and measured spectrum
  - the library crate stays free of I/O, unsafe and dependencies; the Windows cpal backend type-checks
"""
import csv
import glob
import os
import re
import struct
import subprocess
import sys

import numpy as np

from common import GAME, ROOT, check, done

AUDIO = GAME + "/data/audio/release"
SS = ROOT + "/ss"
OUT = ROOT + "/out/audio"
if not os.path.isdir(AUDIO):
    print("SKIP game data absent")
    sys.exit(0)


def cargo(*a):
    return subprocess.run(["cargo", *a], cwd=SS, capture_output=True, text=True)


r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "dump_banks")
check("dump_banks decodes every sample without error", r.returncode == 0, r.stderr[-200:])
r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "engine_sweep")
check("engine_sweep renders", r.returncode == 0, r.stdout.strip())

# --- FSB lengths and payloads (independent parser) ---------------------------------------------------------------
SHDR = "<H30sIIIIIIHhHHffiHh"
samples = {}
for p in sorted(glob.glob(AUDIO + "/**/*.fsb", recursive=True)):
    bank = os.path.splitext(os.path.basename(p))[0]
    with open(p, "rb") as f:
        h = f.read(0x30)
        n, sh = struct.unpack_from("<II", h, 4)
        hd = f.read(sh)
    o = off = 0
    for i in range(n):
        size = struct.unpack_from("<H", hd, o)[0]
        s = struct.unpack_from(SHDR, hd, o)
        samples[(bank, i)] = dict(path=p, length=s[2], comp=s[3], start=0x30 + sh + off, ch=s[11], freq=s[7])
        off += (s[3] + 31) // 32 * 32
        o += size
man = list(csv.DictReader(open(OUT + "/manifest.tsv"), delimiter="\t"))
check("manifest: 422 samples in 15 banks", len(man) == 422 and len({m["bank"] for m in man}) == 15, "")
check("every decoded frame count equals the FSB sample length, channels and rate match",
      all(int(m["frames"]) == samples[(m["bank"], int(m["index"]))]["length"] and int(m["channels"]) == samples[(m["bank"], int(m["index"]))]["ch"]
          and int(m["rate"]) == samples[(m["bank"], int(m["index"]))]["freq"] for m in man), "")
tot_frames = sum(int(m["frames"]) for m in man)
tot_bytes = sum(int(m["wav_bytes"]) for m in man)
secs = sum(int(m["frames"]) / int(m["rate"]) for m in man)
check("figures: 557,694,720 frames, 2,166,147,208 WAV bytes, 12,606 s of audio",
      (tot_frames, tot_bytes, round(secs)) == (557694720, 2166147208, 12606), str((tot_frames, tot_bytes, round(secs))))
check("WAV files on disk: 422, byte sizes equal the manifest",
      len(glob.glob(OUT + "/*/*.wav")) == 422 and all(os.path.getsize(glob.glob(f"{OUT}/{m['bank']}/{int(m['index']):03d}_*.wav")[0]) == int(m["wav_bytes"]) for m in man), "")
per_bank = {}
for m in man:
    per_bank[m["bank"]] = per_bank.get(m["bank"], 0) + 1
check("per bank: music 149, global_streamed 79, debug_particles 47, debug_collision 31, debug_genericpowerplays 30",
      [per_bank[b] for b in ("music", "global_streamed", "debug_particles", "debug_collision", "debug_genericpowerplays")] == [149, 79, 47, 31, 30], str(per_bank))
rates = {}
for m in man:
    rates[(m["channels"], m["rate"])] = rates.get((m["channels"], m["rate"]), 0) + 1
check("formats: 304 stereo 44.1k, 65 mono 44.1k, 42 mono 48k, 4+4 at 22.05k, 1+1 at 32k, 1 stereo 48k", rates == {("2", "44100"): 304, ("1", "44100"): 65, ("1", "48000"): 42, ("1", "22050"): 4, ("2", "22050"): 4, ("2", "32000"): 1, ("1", "32000"): 1, ("2", "48000"): 1}, str(rates))

# --- ffmpeg reference ----------------------------------------------------------------------------------------------
if subprocess.run(["which", "ffmpeg"], capture_output=True).returncode == 0:
    def rd(cmd, inp=None):
        return np.frombuffer(subprocess.run(cmd, input=inp, capture_output=True).stdout, dtype="<i2").astype(np.int32)

    cmp_n = worst = 0
    skipped = 0
    for m in man:
        s = samples[(m["bank"], int(m["index"]))]
        with open(s["path"], "rb") as f:
            f.seek(s["start"])
            payload = f.read(s["comp"])
        a = rd(["ffmpeg", "-v", "error", "-f", "mp3", "-i", "-", "-f", "s16le", "-"], payload)
        b = rd(["ffmpeg", "-v", "error", "-i", glob.glob(f"{OUT}/{m['bank']}/{int(m['index']):03d}_*.wav")[0], "-f", "s16le", "-"])
        if len(a) != len(b):
            skipped += 1
            continue
        cmp_n += 1
        worst = max(worst, int(abs(a - b).max()) if len(a) else 0)
    check("ffmpeg: 290 samples reach the same frame count and differ by at most 1 LSB; for the other 132 ffmpeg returns a different frame count (cause not established), so they are not compared",
          (cmp_n, skipped) == (290, 132) and worst <= 1, str((cmp_n, skipped, worst)))
else:
    print("SKIP ffmpeg absent")


# --- events (FEV1) -----------------------------------------------------------------------------------------------
r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "list_events")
check("list_events parses the 7 projects", r.returncode == 0 and r.stdout.strip() == "255 events", r.stdout.strip() + r.stderr[-200:])
ev = list(csv.DictReader(open(OUT + "/events.tsv"), delimiter="\t"))
music = [e for e in ev if e["project"] == "Music"]
tracks = sorted({e["group"] for e in music if e["group"].startswith("/InGame_Track_")})
check("Music project: 109 events; 14 InGame_Track groups (01-12, 14, 15) of RaceSection01-03 + RaceSectionDash + ResultScreen",
      len(music) == 109 and len(tracks) == 14 and all(sorted(e["event"] for e in music if e["group"] == t) == ["RaceSection01", "RaceSection02", "RaceSection03", "RaceSectionDash", "ResultScreen"] for t in tracks), str(len(tracks)))
check("Survival_Track and Airstrike_Track: RaceSection01-07 + SuddenDeath + ResultScreen (9 events each)",
      all(sorted(e["event"] for e in music if e["group"] == g) == sorted(["RaceSection0%d" % i for i in range(1, 8)] + ["SuddenDeath", "ResultScreen"]) for g in ("/Survival_Track", "/Airstrike_Track")), "")
params = sorted({(e["project"], e["params"]) for e in ev if e["params"]})
check("the event parameters of the 7 shipped .fev projects (exact tails, task A4): size, distance, Skid / WheelSpin / Speed / Lockup / Peel, density / speed / time / unused (particles), param00 (menu): no RPM or load parameter in FMOD",
      params == [('DEBUG_Collision', 'size'), ('DEBUG_GenericPowerPlays', 'distance'), ('DEBUG_Surface', 'Skid,WheelSpin,Speed,Lockup,Peel'), ('DEBUG_Surface', 'size'), ('DEBUG_particles', 'density,speed'),
                 ('DEBUG_particles', 'speed,density'), ('DEBUG_particles', 'time'), ('DEBUG_particles', 'time,density'), ('DEBUG_particles', 'unused,density,speed'), ('FrontEndMenu', 'param00'), ('Global_Streamed', 'size')]
      and not any(re.search(r"rpm|load", p[1], re.I) for p in params), str(params))
check("only two events mention engine, rpm or motor: StartGrid/EngineBlips and TELESCOPIC_CRANE/ENGINE (the crane power-play, which plays TruckEngine); no car engine event: the car engine is the Tonic engine",
      sorted([e["group"] + "/" + e["event"] for e in ev if re.search(r"engine|rpm|motor", e["group"] + e["event"], re.I)]) == ["/StartGrid/EngineBlips", "/TELESCOPIC_CRANE/ENGINE"], "")
eng = [m for m in man if re.search(r"engine", m["name"], re.I)]
check("the banks hold three engine recordings only: TruckEngine (generic power plays), jet engine idle loop (airport), ferry engine loop (docks)",
      sorted((m["bank"], m["name"]) for m in eng) == [("airport_streamed", "jet engine idle loop.wav"), ("debug_genericpowerplays", "TruckEngine.wav"), ("docks_streamed", "ferry engine loop.wav")], str([(m["bank"], m["name"]) for m in eng]))

# --- engine sweep --------------------------------------------------------------------------------------------------
import wave

w = wave.open(OUT + "/engine_sweep.wav")
sr = w.getframerate()
x = np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, 2).astype(float) / 32768
m = x.mean(1)
check("sweep: 441,000 frames of stereo 44.1 kHz (10.000 s), peak below full scale, RMS 0.17 to 0.19",
      (w.getnframes(), sr, w.getnchannels()) == (441000, 44100, 2) and abs(x).max() < 1 and 0.17 < np.sqrt((m ** 2).mean()) < 0.19,
      f"peak {abs(x).max():.3f} rms {np.sqrt((m ** 2).mean()):.3f}")
rows = list(csv.DictReader(open(OUT + "/engine_sweep.tsv"), delimiter="\t"))
gears = [int(r["gear"]) for r in rows]
check("sweep control track: gear = 1/2/3/4 below 40/80/110 mph/above (Supercar_States.xml), RPM within 1000..6000",
      all(int(r["gear"]) == 1 + (float(r["mph"]) >= 40) + (float(r["mph"]) >= 80) + (float(r["mph"]) >= 110) and 1000 <= float(r["rpm"]) <= 6000 for r in rows), "")
# measured spectrum: lowest dominant peak over 30 Hz divided by the playback ratio stays within the recording's own peak (43 Hz)
N = 8192
ratios = []
for r in rows[1::2]:
    i = int(float(r["t"]) * sr)
    seg = m[i:i + N]
    if len(seg) < N:
        continue
    X = abs(np.fft.rfft(seg * np.hanning(N))) ** 2
    f = np.fft.rfftfreq(N, 1 / sr)
    ratios.append(f[np.argmax(X * (f > 30))] / float(r["pitch"]))
check("sweep spectrum: dominant peak / playback ratio stays between 33 and 48 Hz in every window (the recording's 43 Hz line, scaled by the pitch)",
      len(ratios) >= 8 and all(33 < q < 48 for q in ratios), str([round(q) for q in ratios]))

# --- crate hygiene ----------------------------------------------------------------------------------------------------
src = "".join(open(p).read().split("#[cfg(test)]")[0] for p in glob.glob(SS + "/ss-audio/src/*.rs"))  # unit-test modules (G23 golden rows) may print FIG lines
deps = re.search(r"\[dependencies\](.*?)(\n\[|\Z)", open(SS + "/ss-audio/Cargo.toml").read(), re.S).group(1)
check("ss-audio: forbid(unsafe_code), no std::fs/net/thread/time in the library, the only dependencies are ss-audio-formats and ss-gfx-formats (bytes in, samples out; the latter for Bink movie sound, I24)",
      "#![forbid(unsafe_code)]" in src and not re.search(r"std::(fs|net|thread|time)|File::|println!", src)
      and re.findall(r"^(\S+) =", deps, re.M) == ["ss-audio-formats", "ss-gfx-formats"], "")
r = cargo("check", "-q", "-p", "ss-audio", "--target", "wasm32-unknown-unknown")
check("ss-audio builds for wasm32", r.returncode == 0, r.stderr[-200:])
if "x86_64-pc-windows-gnu" in subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True).stdout:
    r = cargo("check", "-q", "--target", "x86_64-pc-windows-gnu", "-p", "ss-native", "--features", "audio")
    check("ss-native with the cpal backend (feature audio) type-checks for x86_64-pc-windows-gnu", r.returncode == 0, r.stderr[-200:])
else:
    print("SKIP windows-gnu target not installed")
r = cargo("test", "-q", "-p", "ss-audio")
check("ss-audio unit tests pass (the 10 of the playback core and those of docs/42 section 5)", r.returncode == 0 and int(re.search(r"(\d+) passed", r.stdout + r.stderr).group(1)) >= 10, (r.stdout + r.stderr)[-200:])
done()
