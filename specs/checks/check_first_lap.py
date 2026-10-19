"""SPEC first-lap-1: the first-lap vertical slice (docs/39): `ss-sandbox` and the `--level` mode of `ss-native`, on the game folder.

Claims, each measured here without the Rust code where the data allows, then compared with the `FIG` lines of `cargo test -p ss-sandbox`:

  1. The car body model is in `resident.ark` under `vehicles/bodies/<car>/<car>_high.model` (and `_low`), an `r0108` file: the path
     rule behind the stand-in note of docs/39 section 7 (the hash `h*31 + c` of each path is an entry and starts with the r0108 magic).
  2. The follow camera is the game's own `cChaseCamera` (`ss_camera::chase`, docs/27 section 8) driven by the `ChaseCamFile` of the car
     (`vehicles/cameras/chasecameras/<name>.params`, specs/checks/check_chase_camera.py): `chase.rs` holds no camera constant of its own.
  3. The scripted drive (`cargo test -p ss-sandbox --test replay`): the per-tick state file is byte-identical across two runs and across
     the display rates 30 / 60 / 144 / 240 Hz / uncapped, the car travels, keeps four wheels down, and a negative steer value turns
     right on screen (positive left), symmetric within the threshold.
  4. The offscreen renderer (`--test render`): every pipeline of the level builds, at least 80 % of the textures reach the GPU, the
     frames are mostly lit and consecutive frames differ.
  5. The native binary: `ss-native --level downtown --replay` writes the same bytes as the test, `--png` writes valid PNG files that
     are mostly lit, the options need the game folder and fail clearly without it.
  6. `out/` is git-ignored, `ss-sandbox` builds for wasm32-unknown-unknown (the exact command of specs/run.sh), forbids unsafe and
     does no I/O; the crate has its row in docs/18, the check its row in the annex of docs/review/17.
"""
import json
import os
import re
import struct
import subprocess
import sys
import tempfile

from common import ROOT, check, done, hash_path
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
rd = lambda p: open(os.path.join(ROOT, p)).read()

# ---------------------------------------------------------------- 1. car model
res = la.Ark(la.DATA + "/resident.ark")
for suffix in ("high", "low"):
    p = f"vehicles/bodies/musclecar_12/musclecar_12_{suffix}.model"
    d = res.get(p)
    check(f"resident.ark holds {p} and it is an r0108 file", d is not None and d[:4] == bytes([1, 0, 8, 0]), None if d is None else d[:4].hex())
check("the sibling files of the body exist: musclecar_12.textures (SXET) and the .rdata of the handling configs",
      (res.get("vehicles/bodies/musclecar_12/musclecar_12.textures") or b"")[:4] == b"SXET" and res.has("vehicles/handling/configs/musclecar_12.rdata"))

# ---------------------------------------------------------------- 2. camera data
chase = rd("ss/ss-sandbox/src/chase.rs")
check("chase.rs builds the game's ChaseCamera from the car's ChaseCamFile and keeps no stand-in offsets",
      "ChaseCamera::new" in chase and "vehicles/cameras/chasecameras/" in chase and "ChaseCamFile" in chase
      and not re.search(r"BEHIND|ABOVE|LOOK_AHEAD|SpringToLocation", chase))
check("the Musclecar_12 chase file exists in resident.ark (MuscleChaseLowEnd, BasicPosition Distance -7.625, Height 0.9921875)",
      res.has("vehicles/cameras/chasecameras/musclechaselowend.params")
      and b"'000;Distance' = -7.625" in res.get("vehicles/cameras/chasecameras/musclechaselowend.params")
      and b"'001;Height' = 0.9921875" in res.get("vehicles/cameras/chasecameras/musclechaselowend.params"))

# ---------------------------------------------------------------- 3, 4. Rust tests
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-sandbox passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
fig = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            fig[k] = v
tsv_path = ROOT + "/out/first-lap/replay.tsv"
tsv = open(tsv_path, "rb").read()
rows = tsv.decode().splitlines()
check("replay file: header and 720 ticks, 15 columns", len(rows) == 721 and all(len(x.split("\t")) == 15 for x in rows), len(rows))
check("the car travels more than 150 m in 12 s and peaks above 40 mph", float(fig["replay.travelled_m"]) > 150 and float(fig["replay.peak_forward_mph"]) > 40, (fig["replay.travelled_m"], fig["replay.peak_forward_mph"]))
check("four wheels stay in contact after the first 2 s", fig["replay.min_wheels_after_2s"] in ("4", "4.0"), fig["replay.min_wheels_after_2s"])
rt, lf, st = (float(fig[f"replay.turn_toward_right_{k}"]) for k in ("steer_pos", "steer_neg", "straight"))
check("steer +0.3 turns right, -0.3 left, symmetric within 20 %, straight does not turn (toward-right components)", rt > 0.05 and lf < -0.05 and abs(rt + lf) < 0.2 * max(rt, -lf) and abs(st) < 0.02, (rt, lf, st))
check("picture is mirrored against the data frame (original screenshot: red arch left, gantry right): data +x lands on view -x, stick right gives steer +1",
      fig["view.plus_x_in_view_x"] == "-1" and fig["input.stick_right_steer"] == "1", (fig.get("view.plus_x_in_view_x"), fig.get("input.stick_right_steer")))
check("level scene: every pipeline of downtown builds (0 errors) over more than 10,000 draws", fig["render.build_errors"] == "0" and int(fig["render.draws"]) > 10000, (fig["render.build_errors"], fig["render.draws"]))
check("textures: at least 80 % of the requested hashes become GPU textures", int(fig["render.textures_uploaded"]) * 10 >= int(fig["render.textures_requested"]) * 8, (fig["render.textures_uploaded"], fig["render.textures_requested"]))
lit = [float(v) for k, v in fig.items() if k.endswith(".lit")]
chg = [float(v) for k, v in fig.items() if k.endswith(".change")][1:]
check("offscreen frames are mostly lit and the picture changes between shots", lit and min(lit) > 0.3 and all(c > 1.0 for c in chg), (lit, chg))

# ---------------------------------------------------------------- 5. native binary
b = subprocess.run(["cargo", "build", "--release", "-p", "ss-native"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-native builds", b.returncode == 0, b.stderr[-300:])
exe = ROOT + "/ss/target/release/ss-native"
tmp = tempfile.mkdtemp(prefix="firstlap_")
a = subprocess.run([exe, "--level", "downtown", "--replay", tmp + "/r.tsv"], env=env, capture_output=True, text=True)
check("ss-native --replay writes the bytes of the test's replay file", a.returncode == 0 and open(tmp + "/r.tsv", "rb").read() == tsv, a.stderr[-200:])
p = subprocess.run([exe, "--level", "nem_training", "--png", "30", "--every", "30", "--size", "320x180", "--out", tmp], env=env, capture_output=True, text=True)
png = open(tmp + "/frame_0030.png", "rb").read() if os.path.exists(tmp + "/frame_0030.png") else b""
m = re.search(r"([\d.]+) % lit", p.stdout)
check("ss-native --png writes a PNG of the requested size, mostly lit", png[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack(">II", png[16:24]) == (320, 180) and m and float(m.group(1)) > 30, (p.stderr[-200:], m and m.group(1)))
n = subprocess.run([exe, "--level", "downtown", "--replay", tmp + "/x.tsv"], env={k: v for k, v in env.items() if k != "SS_GAME_DIR"}, capture_output=True, text=True)
check("without --game-dir and SS_GAME_DIR the sandbox says so and exits with an error", n.returncode != 0 and "game folder" in n.stderr, n.stderr[-200:])

# ---------------------------------------------------------------- 6. repository rules
ig = subprocess.run(["git", "check-ignore", "out/first-lap/frame_0001.png"], cwd=ROOT, capture_output=True, text=True)
check("out/first-lap/*.png is git-ignored", ig.returncode == 0, ig.stdout)
pkgs = " ".join("-p " + x for x in re.findall(r'"(ss-[a-z0-9-]+)"', rd("ss/Cargo.toml")) if x != "ss-native")
w = subprocess.run(f"cargo check -q --target wasm32-unknown-unknown {pkgs}", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("every library member of the workspace (ss-sandbox included) builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(ROOT, "ss/ss-sandbox/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-sandbox/src")) if f.endswith(".rs") and f != "frontend3d.rs")
check("ss-sandbox forbids unsafe and reads no file or socket (archives come from the platform layer; only the opt-in SS_ENV_DUMP / SS_LIVERY_DUMP debug dumps write)", "#![forbid(unsafe_code)]" in rd("ss/ss-sandbox/src/lib.rs") and not re.search(r"std::(net|io::(Read|Write|Seek))|std::fs::(read|read_dir|read_to_string|metadata)\b|\bFile::", src))
check("ss-native stays free of unsafe", "#![forbid(unsafe_code)]" in rd("ss/ss-native/src/main.rs"))
check("docs/18 section 2 has the row of ss-sandbox; the annex of docs/review/17 lists this check", "| `ss-sandbox` |" in rd("docs/18-rust-skeleton.md") and "check_first_lap.py" in rd("docs/review/17-annexes.md"))
check("docs/39 is in docs/README.md and docs/_sidebar.md", "39-first-lap.md" in rd("docs/README.md") and "39-first-lap.md" in rd("docs/_sidebar.md"))
done()
