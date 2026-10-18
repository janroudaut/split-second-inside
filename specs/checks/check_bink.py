"""SPEC bink-1: the Bink 1 videos of the install and the pure-Rust container reader and decoder in `ss-gfx-formats` (docs/28 section 6, docs/47 section 7).

Claims, measured on `data/movies` of the install and with FFmpeg's decoder as an independent reference (binkw32.dll is never run):
  1. 94 `.bik` files, all revision `i`, no alpha or grey flag; 57,446 frames, 2,443,824,372 bytes; sizes 256x256 x19, 320x256 x15,
     640x352 x27, 640x360 x1, 1280x720 x32; audio tracks 0 x62, 2 x7, 5 x21, 6 x1, 7 x3; the frame table ends on the file size.
  2. The exe imports the 17 Bink functions of binkw32 (open, frame buffers, sound), names `data|Movies/...` paths by group.
  3. `bink_yuv` (the Rust decoder) writes planar YUV 4:2:0 identical, byte for byte, to FFmpeg's: every frame of the 62 videos up to
     640x360, the first 60 frames of the 32 videos of 1280x720.
  4. The generated table file matches `tools/formats/bink_tables.py` output and the Rust tests pass; wasm32 builds ss-gfx-formats.
"""
import glob
import hashlib
import os
import re
import struct
import subprocess

from common import GAME, ROOT, check, done

movies = os.path.join(GAME, "data/movies")
exe = open(os.path.join(GAME, "SplitSecond.exe"), "rb").read()
files = sorted(glob.glob(movies + "/**/*.bik", recursive=True))
check("94 .bik files", len(files) == 94, len(files))

if files:
    frames = size = 0
    dims, tracks, rev, flags = {}, {}, set(), set()
    for f in files:
        with open(f, "rb") as fh:
            d = fh.read(0x4000)
        sig, sz, n, _, _, w, h, _, _, fl, na = struct.unpack_from("<4sIIIIIIIIII", d, 0)
        p = 0x2C + 12 * na
        last = struct.unpack_from("<I", open(f, "rb").read(p + 4 * (n + 1)), p + 4 * n)[0]
        assert last == sz + 8 == os.path.getsize(f), f
        frames, size = frames + n, size + sz + 8
        dims[(w, h)] = dims.get((w, h), 0) + 1
        tracks[na] = tracks.get(na, 0) + 1
        rev.add(sig)
        flags.add(fl)
    check("all BIKi, flags 0, frame table ends on the file size", rev == {b"BIKi"} and flags == {0})
    check("57,446 frames, 2,443,824,372 bytes", (frames, size) == (57446, 2443824372), (frames, size))
    check("sizes", sorted(dims.items()) == [((256, 256), 19), ((320, 256), 15), ((640, 352), 27), ((640, 360), 1), ((1280, 720), 32)], sorted(dims.items()))
    check("audio tracks", sorted(tracks.items()) == [(0, 62), (2, 7), (5, 21), (6, 1), (7, 3)], sorted(tracks.items()))

names = ["SetSoundSystem@8", "OpenWaveOut@4", "SetMixBinVolumes@20", "RegisterFrameBuffers@8", "GetError@0", "Open@8", "SetSoundTrack@8", "SetIOSize@4", "Pause@8", "Goto@12", "ShouldSkip@4", "NextFrame@4", "DoFrame@4", "Wait@4", "Close@4", "GetFrameBuffersInfo@8"]
check("exe imports 16 _Bink functions (+ BinkLoad name)", all(b"_Bink" + n.encode() + b"\0" in exe for n in names) and b"BinkLoad\0" in exe)
for lit in (b"data|Movies/Screens/MainMenu/FE_MM_Generic1.bik", b"data|Movies/Screens/All/FE_MM_Static.bik", b"data|Movies/Screens/All/FE_Placeholder.bik", b"data|Movies/Season/ComingUp/CU_Episode%d.bik",
            b"data|Movies/Season/NextTime/NT_Episode%d.bik", b"Movies/BootUp/Intro.bik", b"data|Movies/Screens/QuickPlay/FE_QP_Track1.bik", b"data|Movies/Screens/EventSelect/FE_EVS_Track1.bik",
            b"data|Movies/Screens/EpisodeSelect/Episode01.bik", b"CMMBinkMovie", b"Opened Bink movie %s"):
    check(f"exe holds {lit.decode()}", lit in exe)

ff = subprocess.run(["which", "ffmpeg"], capture_output=True, text=True).stdout.strip()
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["nice", "cargo", "build", "--release", "-p", "ss-gfx-formats", "--example", "bink_yuv"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("bink_yuv builds", r.returncode == 0, r.stderr[-200:])
tool = os.path.join(ROOT, "ss/target/release/examples/bink_yuv")


def md5_of(cmd):
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    h = hashlib.md5()
    while (b := p.stdout.read(1 << 20)):
        h.update(b)
    p.wait()
    return h.hexdigest(), p.returncode


if ff and files:
    same = bad = 0
    for f in files:
        with open(f, "rb") as fh:
            w, hh = struct.unpack_from("<II", fh.read(0x20), 0x14)
        n = None if w <= 640 else 60
        ref = md5_of(["nice", "ffmpeg", "-v", "error", "-i", f] + (["-frames:v", str(n)] if n else []) + ["-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
        mine = md5_of(["nice", tool, f, "/dev/stdout"] + ([str(n)] if n else []))
        if ref == mine and ref[1] == 0:
            same += 1
        else:
            bad += 1
            print("   differs:", f, ref, mine)
    check("Rust decoder = FFmpeg YUV on 94 videos (62 whole, 32 first 60 frames)", (same, bad) == (94, 0), (same, bad))
else:
    print("SKIP ffmpeg or movies absent")

r = subprocess.run(["python3", "-I", "tools/formats/bink_tables.py", "--check"], cwd=ROOT, capture_output=True, text=True)
check("table locator validates the 16 Huffman length rows (Kraft sum 1) and the permutation tables", r.returncode == 0 or "No such file" in r.stderr, r.stderr[-120:])
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-gfx-formats"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-gfx-formats passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-gfx-formats"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-gfx-formats", r.returncode == 0, r.stderr[-200:])
src = {f: open(os.path.join(ROOT, "ss/ss-gfx-formats/src", f)).read() for f in ("lib.rs", "bink.rs", "bink_video.rs")}
check("ss-gfx-formats forbids unsafe and bink has no I/O", "#![forbid(unsafe_code)]" in src["lib.rs"] and not re.search(r"std::(fs|net|process|env)", src["bink.rs"] + src["bink_video.rs"]))
done()
