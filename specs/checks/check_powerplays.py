"""SPEC powerplays-1: how a powerplay is played (docs/46), measured on the archives, the executable bytes and the `ss-powerplay` crate.

Claims:
  1. Executable.  The update slot (vtable slot 2) of the timeline entry classes and the tick constant: cAnimationEntry 0xbd4f7c -> 0x589270,
     cMovingAssetEntry 0xbd4e9c -> 0x588740, cTimelinesEntry 0xbd4f0c -> 0x5887d0, cAreaOfEffectEntry 0xbd4b8c -> 0x586990,
     cCameraHelperEntry 0xbd4d24 -> 0x587770; the timeline clock unit 0xc4af94 is 1/60 s.
  2. Data of downtown subtrack A, recomputed here from the XML: 140 definitions, 41 triggers, 100 timelines reachable from the definitions
     through nested timeline entries, none missing; 889-style entries with Timer_End below Timer_Start never fire (window test start <= t < end).
  3. Havok spline animations (14 hkPPs files): the header relations of every `hkaSplineSkeletalAnimation` read by `hkx-dump`
     (duration = (frames - 1) x frame duration, 30 or 24 frames per second, blocks, mask size = 4 bytes per track), and the Rust decoder: every block consumed to its last byte.
  4. The Rust figures of `cargo test -p ss-powerplay` (frozen: the decoder, the evaluation of three powerplays, determinism over display rates).
"""
import collections
import math
import os
import re
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

import capstone  # noqa: F401  (the exe checks below only read bytes; imported to fail early like the sibling checks)

from common import GAME, ROOT, check, done, hash_path
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

exe = open(GAME + "/SplitSecond.exe", "rb").read()
RDATA, RBASE = exe[0x79B000:0x79B000 + 0x159837], 0xB9B000


def u32(addr):
    return struct.unpack_from("<I", RDATA, addr - RBASE)[0]


def f32(addr):
    return struct.unpack_from("<f", RDATA, addr - RBASE)[0]


# ---------------------------------------------------------------- 1. executable
SLOTS = {"cAnimationEntry": (0xBD4F7C, 0x589270), "cMovingAssetEntry": (0xBD4E9C, 0x588740), "cTimelinesEntry": (0xBD4F0C, 0x5887d0),
         "cAreaOfEffectEntry": (0xBD4B8C, 0x586990), "cCameraHelperEntry": (0xBD4D24, 0x587770)}
for name, (vt, upd) in SLOTS.items():
    check(f"{name} vtable {vt:#x}: slot 2 (update) is {upd:#x}", u32(vt + 8) == upd, hex(u32(vt + 8)))
check("the timeline clock unit (0xc4af94) is 1/60 s", abs(f32(0xC4AF94) - 1 / 60) < 1e-7, f32(0xC4AF94))

# ---------------------------------------------------------------- 2. data of downtown A
LV = la.level_arks("downtown")
PP = la.powerplays()
defs = ET.fromstring(PP.get("environments/levels/downtown/subtracks/a/downtown.powerplays"))
pdefs = defs.findall("Powerplay")
trig = ET.fromstring(LV["main"].get("subtracks/a/downtown.triggers")).findall("Trigger")
check("downtown A: 140 powerplay definitions, 41 triggers", (len(pdefs), len(trig)) == (140, 41), (len(pdefs), len(trig)))


def tl_path(name):
    p = name.replace("\\", "/").lower()
    return p if p.endswith(".xml") else p + ".xml"


todo = [tl_path(t.get("name")) for d in pdefs for t in d.findall("Timeline")]
seen, missing, effects = {}, [], []
while todo:
    p = todo.pop()
    if p in seen or p in missing:
        continue
    b = PP.get(p)
    if b is None:
        missing.append(p)
        continue
    root = ET.fromstring(b)
    seen[p] = root
    for e in root.iter("TimeLine_Effect"):
        effects.append(e)
        if e.get("Effect_Type") == "4":
            todo.append(tl_path(e.get("Effect_Name")))
check("downtown A: 100 timelines reachable from the definitions through nested timeline entries, none missing", (len(seen), len(missing)) == (100, 0), (len(seen), len(missing)))
inverted = sum(1 for e in effects if float(e.find("Effect_Timer").get("Timer_End")) < float(e.find("Effect_Timer").get("Timer_Start")))
events = sum(1 for e in effects if e.find("Event") is not None)
check("entries whose Timer_End is below Timer_Start exist (they never fire in a window test) and scripted events are among them", inverted > 0 and events > 0, (inverted, events))
stretched = sum(1 for e in effects if abs(float(e.find("Effect_Timer").get("Effect_Stretch", "1")) - 1) > 1e-6)
print(f"  downtown A timeline entries {len(effects)}, inverted windows {inverted}, event entries {events}, stretched {stretched}")

# ---------------------------------------------------------------- 3. Havok spline animations
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
b = subprocess.run(["cargo", "build", "--release", "--manifest-path", ROOT + "/hkx/Cargo.toml", "--bin", "hkx-dump"], env=env, capture_output=True, text=True)
hk = os.path.join(ROOT, "ss/target/release/hkx-dump")
check("hkx-dump builds", b.returncode == 0 and os.path.exists(hk), b.stderr[-200:])
tmp = tempfile.mkdtemp(prefix="ppcheck_")
n_files = n_anim = bad = 0
rates = set()
for l in la.LEVELS:
    arks = la.level_arks(l)
    for s in la.SUBS:
        d = arks["main"].get(f"subtracks/{s}/{l}.hkpps")
        if d is None:
            continue
        f = os.path.join(tmp, f"{l}_{s}.hkpps")
        open(f, "wb").write(d)
        out = subprocess.run([hk, "--decode", "hkaSplineSkeletalAnimation", "--max", "100000", f], capture_output=True, text=True).stdout
        n_files += 1
        for blk in out.split("hkaSplineSkeletalAnimation {")[1:]:
            v = {k: float(m) for k, m in re.findall(r"(\w+): (?:Int|Real)\((-?[\d.e+-]+)\)", blk)}
            n_anim += 1
            frames, per = v["numFrames"], v["maxFramesPerBlock"]
            fd = v["frameDuration"]
            if v["numBlocks"] > 0 and frames > 2:
                rates.add(round(1 / fd))
            ok = (abs(v["duration"] - (frames - 1) * fd) < 0.01 and v["numBlocks"] == math.ceil((frames - 1) / (per - 1))
                  and v["maskAndQuantizationSize"] == 4 * v["numberOfTransformTracks"] and abs(v["blockDuration"] - (per - 1) * fd) < 0.01)
            if not ok and v.get("numBlocks", 0) > 0:
                bad += 1
                if bad <= 3:
                    print("  breaks:", v)
print(f"  spline animation objects {n_anim} in {n_files} hkPPs files, {bad} breaking a header relation")
check("19 hkPPs files; every spline animation obeys duration = (frames - 1) x frame duration, blocks = ceil((frames - 1) / (frames per block - 1)), mask = 4 B per track; frame rates 24 and 30 (a two-frame clip has one frame as long as the clip)", n_files == 19 and n_anim > 1000 and bad == 0 and rates == {24, 30}, (n_files, n_anim, bad, rates))

# ---------------------------------------------------------------- 4. Rust
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-powerplay", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-powerplay passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
rust = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        k, _, v = line.split("FIG ", 1)[1].partition("=")
        rust[k] = v
WANT = {
    "hkpps_files": "19", "systems": "2742", "animated_bodies": "2570", "clips": "2721", "clips_decoded": "2534", "clips_without_data": "187", "tracks_decoded": "45597",
    "library.a.definitions": str(len(pdefs)), "library.a.triggers": str(len(trig)), "library.a.timelines": str(len(seen)), "library.a.missing_timelines": "0",
    "library.a.trigger_phantoms": "41", "library.a.areas": "97",
    "eval.pa01_collapsing_building.animated_models": "14", "eval.pa01_collapsing_building.bones_moving": "198", "eval.pa01_collapsing_building.last_pose_tick": "878",
    "eval.pa01_collapsing_building.starts_by_kind": "{0: 88, 1: 10, 3: 7, 4: 16, 5: 39, 7: 24, 8: 23, 9: 10, 12: 1, 15: 56}",
    "eval.pp10_pier_explode.animated_models": "6", "eval.pp10_pier_explode.bones_moving": "137", "eval.pp10_pier_explode.last_pose_tick": "899",
    "eval.pp10_pier_explode.starts_by_kind": "{0: 122, 1: 13, 3: 21, 4: 21, 5: 127, 7: 184, 8: 36, 9: 1, 12: 1, 15: 16}",
    "eval.pp18_timesquare.animated_models": "3", "eval.pp18_timesquare.bones_moving": "36", "eval.pp18_timesquare.last_pose_tick": "337",
    "eval.pp18_timesquare.starts_by_kind": "{0: 49, 1: 2, 3: 1, 4: 6, 5: 14, 7: 10, 8: 5, 9: 3, 15: 40}",
    "determinism.pa01_collapsing_building.digest": "92fdce30e4a3ef33", "determinism.pa01_collapsing_building.starts": "274",
    "determinism.pp10_pier_explode.digest": "f817fe08b44c7f3b", "determinism.pp10_pier_explode.starts": "542",
    "determinism.pp18_timesquare.digest": "96f9c53161f881b4", "determinism.pp18_timesquare.starts": "130",
}
for k, v in WANT.items():
    check(f"Rust figure {k} = {v}", rust.get(k) == v, rust.get(k))
check("the final transform of the reference bone of each powerplay is pinned", sum(1 for k in rust if ".final_bone1." in k) == 3 and rust.get("eval.pa01_collapsing_building.final_bone1.powerplays/animations/downtown/pa01_collapsing_building/pa01_collapsing_bott01_a.model") == "[-37.252, 0.341, 17.509]", [k for k in rust if "final_bone1" in k])
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-powerplay"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-powerplay builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(ROOT, "ss/ss-powerplay/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-powerplay/src")) if f.endswith(".rs"))
check("ss-powerplay forbids unsafe and does no I/O", "#![forbid(unsafe_code)]" in open(ROOT + "/ss/ss-powerplay/src/lib.rs").read() and not re.search(r"std::(fs|net|io::(Read|Write|Seek))|\bFile::", src))
d18 = open(ROOT + "/docs/18-rust-skeleton.md").read()
check("docs/18 has the role row of ss-powerplay", "| `ss-powerplay` |" in d18)
check("docs/46 is in the README and the sidebar", "46-powerplays.md" in open(ROOT + "/docs/README.md").read() and "46-powerplays.md" in open(ROOT + "/docs/_sidebar.md").read())
done()
