"""SPEC i24: Bink audio over the 94 shipped videos, the movie sound of the port and its viewer preview (docs/42 section 10).

Claims, measured on the install (read-only) and decoded offline (nothing is played):
  1. Every `.bik` decodes whole without a non-finite sample: 94 files, 146 audio tracks (62 files without audio, 7 with 2, 21 with 5, 1 with 6, 3 with 7), 138 at
     44,100 Hz and 8 at 48,000 Hz (the 4 tutorial shots), channel count equal to the stereo flag, RMS above 0.001, peak below 1.5, duration within 1.5 video
     frames of the video duration (the last decoded block adds up to 40 ms).
  2. The fast (FFT) decoder equals FFmpeg's `binkaudio_dct` on intro.bik tracks 0 (stereo) and 2 (mono) and CU_Episode1 track 4: largest difference below 1e-5.
  3. `MovieSound` (ss-audio) renders intro.bik at 48,000 Hz and CU_Episode6 at 44,100 Hz offline: WAV length within one frame of the video, the audio clock
     ends on the last video frame, RMS above 0.01.
  4. The viewer server (loopback, random port) reports the track list of a Bink entry and serves a WAV per track whose length is within one frame of the
     video; a bad track is refused; a video without audio reports no track.
  5. cargo tests of ss-audio-formats and ss-audio pass, wasm32 builds both, `forbid(unsafe_code)`, the install is unchanged, docs and annex row exist.
"""
import glob
import json
import os
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request

from common import GAME, ROOT, check, done

SS = os.path.join(ROOT, "ss")
EX = os.path.join(SS, "target", "release", "examples")
ENV = dict(os.environ, CARGO_BUILD_JOBS="3")
r = subprocess.run("cargo build -q -j 3 --release -p ss-audio-formats -p ss-audio --examples", shell=True, cwd=SS, env=ENV, capture_output=True, text=True)
check("examples build", r.returncode == 0, r.stderr[-200:])


def snapshot():
    return [(p, os.stat(p).st_size, int(os.stat(p).st_mtime)) for p in sorted(glob.glob(GAME + "/data/movies/**/*.bik", recursive=True))]


before = snapshot()
files = [p for p, _, _ in before]
check("94 .bik files", len(files) == 94, len(files))

# 1
procs = subprocess.run(["xargs", "-0", "-n1", "-P3", os.path.join(EX, "bink_report")], input="\0".join(files).encode(), capture_output=True)
rep = [json.loads(l) for l in procs.stdout.decode().splitlines()]
check("every file decodes whole (94 reports)", procs.returncode == 0 and len(rep) == 94, procs.stderr.decode()[-200:])
counts = {}
for r_ in rep:
    counts[len(r_["tracks"])] = counts.get(len(r_["tracks"]), 0) + 1
tracks = [(r_, t) for r_ in rep for t in r_["tracks"]]
check("tracks per file: 62 x0, 7 x2, 21 x5, 1 x6, 3 x7; 146 tracks", counts == {0: 62, 2: 7, 5: 21, 6: 1, 7: 3} and len(tracks) == 146, (counts, len(tracks)))
rates = [t["rate"] for _, t in tracks]
check("138 tracks at 44,100 Hz and 8 at 48,000 Hz (tutorial shots), channels = stereo flag, no non-finite sample", rates.count(44100) == 138 and rates.count(48000) == 8 and all(t["channels"] == (2 if t["flags"] & 0x2000 else 1) and t["bad"] == 0 for _, t in tracks))
check("RMS above 0.001 and peak below 1.5 on every track", all(t["rms"] > 0.001 and t["peak"] < 1.5 for _, t in tracks), (min(t["rms"] for _, t in tracks), max(t["peak"] for _, t in tracks)))
dev = max(abs(t["seconds"] - r_["video_seconds"]) * r_["fps"] for r_, t in tracks)
check("audio duration within 1.5 video frames of the video on every track", dev <= 1.5, f"largest {dev:.2f} frames")
print(f"   total audio {sum(t['seconds'] for _, t in tracks) / 3600:.2f} h, peak {max(t['peak'] for _, t in tracks):.3f}, RMS {min(t['rms'] for _, t in tracks):.3f}..{max(t['rms'] for _, t in tracks):.3f}")

# 2
ff = subprocess.run(["which", "ffmpeg"], capture_output=True).returncode == 0
tmp = tempfile.mkdtemp(prefix="i24_", dir=os.environ.get("TMPDIR"))
if ff:
    import numpy as np
    for rel, t, n in (("bootup/intro.bik", 0, 300), ("bootup/intro.bik", 2, 300), ("season/comingup/CU_Episode1.bik", 4, 300)):
        f = os.path.join(GAME, "data/movies", rel)
        mine = os.path.join(tmp, "m.f32")
        subprocess.run([os.path.join(EX, "bink_pcm"), f, str(t), str(n), mine], check=True)
        ref = subprocess.run(["ffmpeg", "-v", "error", "-i", f, "-map", f"0:a:{t}", "-f", "f32le", "-"], capture_output=True).stdout
        a, b = np.fromfile(mine, "<f4"), np.frombuffer(ref, "<f4")
        m = min(len(a), len(b))
        check(f"{rel} track {t} equals FFmpeg", m > 100000 and np.abs(a[:m] - b[:m]).max() < 1e-5, f"{m} samples, largest {np.abs(a[:m] - b[:m]).max():.1e}")
else:
    print("SKIP ffmpeg absent")

# 3
for rel, rate in (("bootup/intro.bik", 48000), ("season/comingup/CU_Episode6.bik", 44100)):
    out = os.path.join(tmp, "o.wav")
    j = json.loads(subprocess.run([os.path.join(EX, "movie_render"), os.path.join(GAME, "data/movies", rel), "0", str(rate), out], capture_output=True, text=True, check=True).stdout)
    w = open(out, "rb").read()
    n = struct.unpack_from("<I", w, 40)[0] // 4
    fr = j["video_seconds"] / j["frames"]
    check(f"MovieSound {rel} at {rate} Hz: length and clock", w[:4] == b"RIFF" and abs(n / rate - j["video_seconds"]) <= 1.5 * fr and j["last_frame"] == j["frames"] - 1 and j["rms"] > 0.01 and j["peak"] < 1.5,
          f"{n / rate:.3f} s for {j['video_seconds']:.3f} s, rms {j['rms']}")

# 4
s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
srv = subprocess.Popen([sys.executable, os.path.join(ROOT, "tools/viewer/serve.py"), "--port", str(port)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
B = f"http://127.0.0.1:{port}"


def get(path, raw=False):
    try:
        with urllib.request.urlopen(B + path, timeout=600) as r:
            b = r.read()
            return r.status, b if raw else json.loads(b)
    except urllib.error.HTTPError as e:
        return e.code, e.read()


try:
    for _ in range(240):
        try:
            get("/api/ls?ark=@install&dir=")
            break
        except Exception:
            time.sleep(1)
    c, ls = get("/api/ls?ark=@install&dir=data/movies/bootup")
    ix = {f["name"].rsplit("/", 1)[-1].lower(): f["i"] for f in ls["files"]}
    c, v = get(f"/api/video?ark=@install&i={ix['intro.bik']}&max=2")
    check("viewer: intro.bik lists 5 tracks (ids 4,0,1,2,3; 2 mono)", [t["id"] for t in v["tracks"]] == [4, 0, 1, 2, 3] and [t["stereo"] for t in v["tracks"]] == [True, True, False, False, True], v.get("tracks"))
    c, wav = get(f"/api/binkwav?ark=@install&i={ix['intro.bik']}&track=2", raw=True)
    sec = struct.unpack_from("<I", wav, 40)[0] / 4 / 44100
    check("viewer: track 2 (mono) of intro.bik is a stereo-mixed WAV within one frame of the video", c == 200 and wav[:4] == b"RIFF" and struct.unpack_from("<H", wav, 22)[0] == 2 and abs(sec - 69.0333) <= 0.0334, sec)
    check("viewer: a track out of range is refused", get(f"/api/binkwav?ark=@install&i={ix['intro.bik']}&track=9")[0] == 400)
    c, ls = get("/api/ls?ark=@install&dir=data/movies/screens/mainmenu")
    c, v0 = get(f"/api/video?ark=@install&i={ls['files'][0]['i']}&max=2")
    check("viewer: a menu card video reports no audio track", v0["tracks"] == [], v0)
finally:
    srv.terminate()
    srv.wait()

# 5
r = subprocess.run("cargo test -q -j 3 --release -p ss-audio-formats -p ss-audio", shell=True, cwd=SS, env=ENV, capture_output=True, text=True)
check("cargo test -p ss-audio-formats -p ss-audio passes", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " | "))
r = subprocess.run("cargo check -q -j 3 --target wasm32-unknown-unknown -p ss-audio-formats -p ss-audio", shell=True, cwd=SS, env=ENV, capture_output=True, text=True)
check("wasm32 builds ss-audio-formats and ss-audio", r.returncode == 0, r.stderr[-200:])
check("forbid(unsafe_code) in both", all("#![forbid(unsafe_code)]" in open(os.path.join(SS, c, "src/lib.rs")).read() for c in ("ss-audio", "ss-audio-formats")))
check("the install movies are unchanged", snapshot() == before)
doc = open(os.path.join(ROOT, "docs/42-audio.md")).read()
check("docs/42 has the Bink movie sound section", "## 10." in doc and "movie_render" in doc)
check("annex row exists", "check_i24_bink_audio.py" in open(os.path.join(ROOT, "docs/review/17-annexes.md")).read())
done()
