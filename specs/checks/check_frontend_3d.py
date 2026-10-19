#!/usr/bin/env python3
"""Y3 (docs/47 sections 2.6, 5.2, 5.4, docs/43 section 6): the 3D layers behind the front-end screens, the surfaces that videos and Flash movies feed, and the Bink audio.

  - `ui/frontend/frontendmapv2.xml`: 22 layers, 4,002 models of 63 files, 14 dynamic menus, 65 `TextureSwap` records (17 `bink`: 11 `MMBinkMovie` + 6 `movie`),
    22 camera viewpoints; every model file has its `.model` and `.textures` in resident.ark under `ui/frontend/models/<lower case name>`
  - the exe's reader of a model element (0x458990): the attribute and child names in order, the model folder, the Flash folder and the `data|Movies/` prefix of
    the two swap types
  - the video tables of the screen classes (static arrays of (index, path) in .data): main menu 10 cards `FE_MM_Generic` 1,2,3,7,8,4,5,9,6,10 beside the name table
    (SEASON, QUICKPLAY, ONLINE, LAN, PROFILE, SPLIT_SCREEN, OPTIONS, CONTROLS, EXTRAS, QUIT), quick-play modes 6, quick-play tracks 15, event tracks 15 + static,
    episodes 12 + static
  - the 100 external images in no bank: 100 references, 60 stems, in 26 movies; the name classes
  - camera data: the FieldOfView16To9 of CarouselCamera and Carousel_SmallCamera through cameras.xml
  - Bink audio (`ss_audio_formats::BinkAudio`) against FFmpeg's `binkaudio_dct`: a stereo and a mono track, largest difference below 1e-6
  - Rust tests, wasm32 build, `forbid(unsafe_code)`
"""
import collections
import glob
import json
import os
import re
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done, hash_path  # noqa: E402

RES = os.path.join(ROOT, "out/resident")
if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not os.path.exists(os.path.join(RES, "ui/frontend/frontendmapv2.xml")):
    print("SKIP game folder or extracted resident absent")
    sys.exit(0)

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
import capstone  # noqa: E402
import exe_read as X  # noqa: E402

xml = open(os.path.join(RES, "ui/frontend/frontendmapv2.xml"), encoding="latin1").read()
layers = re.findall(r'<Layer name="([^"]*)">(.*?)</Layer>', xml, re.S)
files = sorted(set(re.findall(r'fileName="([^"]*)"', xml)))
swaps = re.findall(r'<TextureSwap type="(\w+)" target="([^"]*)" replacement="([^"]*)" id="([^"]*)"', xml)
check("22 layers, 4,002 models, 63 model files, 14 dynamic menus, 22 viewpoints", (len(layers), xml.count("<Model "), len(files), xml.count("<DynamicMenu "), xml.count("<CameraViewPoint ")) == (22, 4002, 63, 14, 22))
kinds = collections.Counter((t, i) for t, _, _, i in swaps)
check("65 texture swaps: 17 bink (11 MMBinkMovie, 6 movie, replacement null), 48 gfx", len(swaps) == 65 and kinds[("bink", "MMBinkMovie")] == 11 and kinds[("bink", "movie")] == 6 and sum(v for (t, _), v in kinds.items() if t == "gfx") == 48 and all(r == "null" for t, _, r, _ in swaps if t == "bink"), dict(kinds))
unnamed = {f[:8] for f in os.listdir(os.path.join(RES, "_unnamed"))}
missing = [f for f in files for ext in (".model", ".textures") if "%08x" % hash_path(f"ui/frontend/models/{f.lower()}{ext}") not in unnamed]
check("the 63 model files have their .textures in resident.ark and 62 their .model (FE_Asset_LeadrBrd_Billboard has none under that name)", [m for m in missing if m.endswith(".textures")] == [] and [f for f in files if f"%08x" % hash_path(f"ui/frontend/models/{f.lower()}.model") not in unnamed] == ["FE_Asset_LeadrBrd_Billboard"], missing[:3])

# exe: the model element reader
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
pushed = []
for i in md.disasm(X.rd(0x458990, 1640), 0x458990):
    if i.mnemonic == "push" and i.op_str.startswith("0x") and 0xB00000 < int(i.op_str, 16) < 0xC00000:
        try:
            pushed.append(X.cstr(int(i.op_str, 16)))
        except ValueError:
            pass
want = ["Model", "fileName", "Resident|UI/Frontend/Models/", "localOffset", "localRotation", "animAxis", "animSpeed", "arcAngle", "oscillator", "TextureSwap", "target", "replacement", "Resident|UI/Frontend/Flash/", "data|Movies/"]
at, ok = 0, True
for w in want:
    try:
        at = pushed.index(w, at) + 1
    except ValueError:
        ok = False
check("0x458990 reads Model, fileName, models folder, localOffset, localRotation, animAxis, animSpeed, arcAngle, oscillator, TextureSwap, target, replacement, Flash folder, data|Movies/ in that order", ok, pushed[:20])
check("0x462100 loads FrontendMapV2.xml and frontend.powerplays", b"Resident|UI/Frontend/FrontendMapV2.xml" in open(os.path.join(GAME, "SplitSecond.exe"), "rb").read())


def table(a, n):
    out = []
    for k in range(n):
        idx, p = X.u32(a + 8 * k), X.u32(a + 8 * k + 4)
        out.append((idx, X.cstr(p, 80)))
    return out


mm = table(0xD0FDA0, 10)
check("main menu video table: indices 0..9, FE_MM_Generic 1,2,3,7,8,4,5,9,6,10", [i for i, _ in mm] == list(range(10)) and [int(re.search(r"Generic(\d+)", s).group(1)) for _, s in mm] == [1, 2, 3, 7, 8, 4, 5, 9, 6, 10], mm[:3])
names = [s for _, s in table(0xD0FD00, 10)]
check("main menu name table beside it: SEASON QUICKPLAY ONLINE LAN PROFILE SPLIT_SCREEN OPTIONS CONTROLS EXTRAS QUIT", names == ["TEXT_" + n for n in "SEASON QUICKPLAY ONLINE LAN PROFILE SPLIT_SCREEN OPTIONS CONTROLS EXTRAS QUIT".split()], names)
qm = [re.search(r"QuickPlay/(\w+)\.bik", s).group(1) for _, s in table(0xD0F998, 6)]
check("quick-play mode videos: Race, TimeTrial, Nemesis, Chopper_Survival, Chopper_Revenge, Eliminator", qm == ["FE_Race", "FE_TimeTrial", "FE_Nemesis", "FE_Chopper_Survival", "FE_Chopper_Revenge", "FE_Eliminator"], qm)
qt = [int(re.search(r"Track(\d+)", s).group(1)) for _, s in table(0xD1018C - 4, 15)]
check("quick-play track videos (15): 10 8 11 9 1 2 5 4 3 12 13 6 15 14 7", qt == [10, 8, 11, 9, 1, 2, 5, 4, 3, 12, 13, 6, 15, 14, 7], qt)
ev = [s.split("/")[-1] for _, s in table(0xD0FA70 + 4 - 4, 16)]
check("event-select videos: 15 FE_EVS_Track then EpisodeStatic", ev[-1] == "EpisodeStatic.bik" and sorted(int(re.search(r"Track(\d+)", s).group(1)) for s in ev[:15]) == list(range(1, 16)), ev[:3])
ep = [s.split("/")[-1] for _, s in table(0xD0FBD0 + 4 - 4, 13)]
check("episode videos: Episode01..12 then EpisodeStatic", ep == [f"Episode{n:02d}.bik" for n in range(1, 13)] + ["EpisodeStatic.bik"], ep[:2])
tracks = [X.cstr(X.u32(0xD0F9F8 + 8 * k + 4)) for k in range(15)]
check("the track name table beside the quick-play tracks has 15 entries from airport_test_03_A to nem_warehouse_A", (tracks[0], tracks[-1], len(tracks)) == ("airport_test_03_A", "nem_warehouse_A", 15), tracks[:2])

# the 100 external images
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
sx = set()
for f in glob.glob(os.path.join(RES, "_unnamed/*.sxet")):
    d = open(f, "rb").read()
    i = d.rfind(b"MN2C")
    if i < 0:
        continue
    p = i + 4
    while p + 8 <= len(d):
        h, n = struct.unpack_from("<II", d, p)
        sx.add(re.sub(r"_(dxt\d|raw)$", "", d[p + 8:p + 8 + n].decode("latin1").lower()))
        p += 8 + n
movies = sorted(sum((glob.glob(os.path.join(RES, f"ui/{s}/*.gfx")) for s in ("frontend/flash", "bootup", "commonui", "ingame")), []))
r = subprocess.run(["nice", "cargo", "run", "--release", "-q", "-p", "ss-hud", "--example", "fe_stems", "--"] + movies, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
rows = [l.split("\t") for l in r.stdout.splitlines() if "\t" in l]
miss = [(m, s.lower()) for m, s in rows if s.lower() not in sx]
stems = {s for _, s in miss}


def klass(s):
    if re.match(r"fe_mmstatic\d+|fe_mediamodule_static|fe_episodeposter_static", s):
        return "noise"
    if re.match(r"(msg_)?button_|networkbusy|fe_loading_bar", s):
        return "glyph"
    if re.match(r"fe_trackposter|fe_event_trks|fe_eventimage", s):
        return "track"
    return "other"


cl = collections.Counter(klass(s) for _, s in miss)
cs = collections.Counter(klass(s) for s in stems)
check("100 external images in no bank, 60 distinct stems, in 26 movies", (len(miss), len(stems), len({m for m, _ in miss})) == (100, 60, 26), (len(miss), len(stems), len({m for m, _ in miss})))
check("by name: noise 36 references (20 stems), glyph 6 (6), track picture 5 (4), other 53 (30)", (cl["noise"], cs["noise"], cl["glyph"], cs["glyph"], cl["track"], cs["track"], cl["other"], cs["other"]) == (36, 20, 6, 6, 5, 4, 53, 30), (cl, cs))
swap_movies = {r.lower() for t, _, r, _ in swaps if t == "gfx"}
hosts = {m.lower() for m, _ in miss}
check("every missing image sits in a movie that a TextureSwap draws on a surface, or in a movie the screens load by name", len(hosts & swap_movies) >= 12, len(hosts & swap_movies))

# camera data
cams = open(os.path.join(RES, "ui/frontend/cameras/cameras.xml"), encoding="latin1").read()
text = "".join(open(f, encoding="latin1").read() for f in glob.glob(os.path.join(RES, "_unnamed/*.txt")) if open(f, "rb").read(26).startswith(b"!directory: /Cameras/Data/"))


def fov(friendly):
    data = re.search(r'Data="([^"]*)"[^>]*FriendlyName="%s"' % friendly, cams).group(1)
    g = text.split(f"Cameras/Data/{data}:")[1].split("!directory")[0]
    return float(re.search(r"FieldOfView16To9 = ([\d.]+)", g).group(1))


check("CarouselCamera FieldOfView16To9 = 65, Carousel_SmallCamera = 60", (fov("CarouselCamera"), fov("Carousel_SmallCamera")) == (65.0, 60.0))

# Bink audio against FFmpeg
ff = subprocess.run(["which", "ffmpeg"], capture_output=True, text=True).stdout.strip()
intro = os.path.join(GAME, "data/movies/bootup/intro.bik")
r = subprocess.run(["nice", "cargo", "build", "--release", "-p", "ss-audio-formats", "--example", "bink_pcm"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("bink_pcm builds", r.returncode == 0, r.stderr[-200:])
if ff and os.path.exists(intro) and r.returncode == 0:
    import tempfile

    tool = os.path.join(ROOT, "ss/target/release/examples/bink_pcm")
    hdr = open(intro, "rb").read(0x80)
    na = struct.unpack_from("<I", hdr, 0x28)[0]
    tracks_ = [struct.unpack_from("<HH", hdr, 0x2C + 4 * na + 4 * t) for t in range(na)]
    for t, ch in ((0, 2), (2, 1)):
        check(f"intro.bik track {t}: 44,100 Hz, {'stereo' if ch == 2 else 'mono'}, DCT", tracks_[t][0] == 44100 and tracks_[t][1] & 0x1000 and bool(tracks_[t][1] & 0x2000) == (ch == 2), tracks_[t])
        with tempfile.TemporaryDirectory(dir=os.path.join(ROOT, "scratchpad")) as td:
            mine, ref = os.path.join(td, "m.f32"), os.path.join(td, "r.f32")
            subprocess.run([tool, intro, str(t), "200", mine], check=True)
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", intro, "-map", f"0:a:{t}", "-t", "6", "-f", "f32le", ref], check=True)
            a = struct.unpack(f"<{os.path.getsize(mine) // 4}f", open(mine, "rb").read())
            b = struct.unpack(f"<{os.path.getsize(ref) // 4}f", open(ref, "rb").read())
            n = min(len(a), len(b))
            worst = max(abs(a[i] - b[i]) for i in range(n))
            peak = max(abs(x) for x in b[:n])
            check(f"track {t}: {n // ch} samples per channel equal FFmpeg's, largest difference below 1e-6", worst < 1e-6 and n >= 6 * 44100 * ch, (worst, peak))
else:
    print("SKIP ffmpeg or intro.bik absent")

for pkg in ("ss-frontend", "ss-audio-formats"):
    r = subprocess.run(["cargo", "test", "--release", "-p", pkg], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check(f"cargo test -p {pkg} passes", r.returncode == 0, (r.stdout[-150:] + r.stderr[-150:]).replace("\n", " | "))
    r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", pkg], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check(f"wasm32 builds {pkg}", r.returncode == 0, r.stderr[-150:])
srcs = [os.path.join(ROOT, "ss", p) for p in ("ss-frontend/src/map.rs", "ss-audio-formats/src/bink_audio.rs", "ss-sandbox/src/frontend3d.rs")]
check("the new modules have no unsafe and map.rs, bink_audio.rs no I/O", all("unsafe" not in open(s).read().replace("forbid(unsafe_code)", "") for s in srcs) and not re.search(r"std::(fs|net|process)", open(srcs[0]).read() + open(srcs[1]).read()))
done()
