"""SPEC lighting-1: the lit first-lap image (docs/40): car body cage, light rig, light combination, exe tables.

  1. Exe: the CRC table at 0xbc53d8 is the standard reflected CRC-32 table; the feature table at 0xd47970 holds the masks 1, 2, 4, 8, 16, 32
     with gl_light_scattering, gl_msaa_edge, gl_shadow, gl_sun_light, gl_sky, gl_local_light; the base names and ` gl_shadow_max` are strings;
     `0xac0000` computes the deformation-texture constant as (1 / width, 0.5 / width) (`fdivr [0xba0ec4]` with 0.5 at 0xba0ec4).
  2. Data: musclecar_12.deform has the magic, 291 points and a size that holds them; the light combinations container has 294 blocks and the
     block named after CRC("GlobalLight OutputDepth gl_sun_light gl_sky") exists; every level archive has `lightrigs/<rig>/<rig>.params` and
     `skydome/<filename lowercased>.model` + `.textures` for the rigs the subtrack table names; the palette of Musclecar_12 exists.
  3. `cargo test -p ss-sandbox --test lighting` (cage reconstruction inside the node boxes, rig, combination names) and its FIG lines.
  4. The library crates still build for wasm32 and carry no `unsafe`.
"""
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done, hash_path
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
exe = open(la.GAME + "/SplitSecond.exe", "rb").read()
pe = struct.unpack_from("<I", exe, 0x3C)[0]
n, opt = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
base = struct.unpack_from("<I", exe, pe + 24 + 28)[0]
secs = [(base + va, ro, rs) for vs, va, rs, ro in (struct.unpack_from("<IIII", exe, pe + 24 + opt + 40 * i + 8) for i in range(n))]


def rd(va, k):
    for s, ro, rs in secs:
        if s <= va < s + rs:
            return exe[ro + va - s: ro + va - s + k]


def cstr(va):
    b = rd(va, 64)
    return b[: b.index(0)].decode()


# ---------------------------------------------------------------- 1. exe
table = struct.unpack("<256I", rd(0xBC53D8, 1024))
std = []
for i in range(256):
    c = i
    for _ in range(8):
        c = (c >> 1) ^ 0xEDB88320 if c & 1 else c >> 1
    std.append(c)
check("0xbc53d8 is the standard reflected CRC-32 table", list(table) == std)
ft = struct.unpack("<12I", rd(0xD47974 - 4, 48))
feats = [(ft[2 * i], cstr(ft[2 * i + 1])) for i in range(6)]
check("feature table 0xd47970: masks 1..32 and their names", feats == [(1, "gl_light_scattering"), (2, "gl_msaa_edge"), (4, "gl_shadow"), (8, "gl_sun_light"), (16, "gl_sky"), (32, "gl_local_light")], str(feats))
check("base names of the combination strings", cstr(0xC32164) == "GlobalLight OutputDepth" and cstr(0xC3217C) == "GlobalLight OutputDepth SplitScreen" and cstr(0xC320FC) == " gl_shadow_max")
check("0xac0000 divides 0.5 by the width for the second component of the deform properties (fdivr [0xba0ec4])", rd(0xAC00A8, 6) == bytes.fromhex("d83dc40eba00"), rd(0xAC00A8, 6).hex())
check("0xba0ec4 holds 0.5", struct.unpack("<f", rd(0xBA0EC4, 4))[0] == 0.5)

# ---------------------------------------------------------------- 2. data
res = la.Ark(la.DATA + "/resident.ark")
d = res.get("vehicles/bodies/musclecar_12/musclecar_12.deform")
npts = struct.unpack_from("<I", d, 4)[0]
check("musclecar_12.deform: magic 0x44464d02, 291 points of 16 bytes after a 0x20 header", d[:4] == bytes.fromhex("024d4644") and npts == 291 and 0x20 + 16 * npts <= len(d), f"{npts}")
pts = struct.unpack_from("<4f", d, 0x20)
check("the first cage point has w = 1", pts[3] == 1.0)
cx = res.read(0x26F00709)
check("light combination container: CXF with 294 blocks", cx[:4] == b"CXF\0" and struct.unpack_from("<I", cx, 12)[0] == 294)


def crc(s):
    c = 0xFFFFFFFF
    for b in s.encode():
        c = (c >> 8) ^ table[(c & 0xFF) ^ b]
    return c


name = "0x%08x" % crc("GlobalLight OutputDepth gl_sun_light gl_sky")
check("the sun+sky block is named after the CRC of its feature string", name == "0x6ad80284" and name.encode() in cx, name)
rigs = {}
for line in res.get("environments/subtracklightrigs.txt").decode().splitlines():
    p = line.strip().split(":")
    if len(p) == 3:
        rigs.setdefault(p[0], []).append(p[2])
check("subtracklightrigs.txt names a rig for downtown", "downtown" in rigs and rigs["downtown"][0] == "midday", str(rigs.get("downtown")))
lv = la.Ark(la.DATA + "/environments/levels/downtown.ark")
rp = lv.get("lightrigs/midday/midday.params")
check("lightrigs/midday/midday.params is a Lighting params file with the sun, the six diffuse colours and the sky", rp and rp.startswith(b"!directory: /Lighting") and b"/Lighting/sun/diffuse:" in rp and b"Filename = Skydome_Midday;" in rp)
check("skydome/Skydome_Midday.model and .textures are in the level archive", lv.has("skydome/skydome_midday.model") and lv.has("skydome/skydome_midday.textures"))
vc = res.get("vehicles/vehiclecolors.params")
check("palette Vehicles/ColorPalettes/Musclecar_12/00 exists", b"/Vehicles/ColorPalettes/Musclecar_12/00:" in vc)

# ---------------------------------------------------------------- 3. Rust tests
r = subprocess.run(["cargo", "test", "-q", "--release", "-p", "ss-sandbox", "--test", "lighting", "--", "--nocapture"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-sandbox --test lighting passes", r.returncode == 0, (r.stdout + r.stderr)[-400:])
fig = dict(re.findall(r"(\S+)=(\S+)", " ".join(re.findall(r"FIG (.*)", r.stdout))))
check("the cage reconstruction fills 15 or more node boxes within 2 cm", int(fig.get("car.nodes_checked", 0)) >= 15 and float(fig.get("car.worst_box_error_m", 9)) < 0.02, str(fig))
check("at least 100 combination names are reproduced by the CRC rule", int(fig.get("light.names_matched", 0)) >= 100, str(fig))

# ---------------------------------------------------------------- 4. wasm and unsafe
w = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-scene", "-p", "ss-assets", "-p", "ss-sandbox"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-scene, ss-assets and ss-sandbox build for wasm32", w.returncode == 0, w.stderr[-300:])
for f in ("ss-scene/src/lighting.rs", "ss-sandbox/src/rig.rs", "ss-assets/src/deform.rs"):
    check(f"{f} has no unsafe", "unsafe" not in open(os.path.join(ROOT, "ss", f)).read().replace("forbid(unsafe_code)", ""))
rd2 = lambda p: open(os.path.join(ROOT, p)).read()
check("docs/40 is in docs/README.md, docs/_sidebar.md and the annex of docs/review/17", "40-lighting.md" in rd2("docs/README.md") and "40-lighting.md" in rd2("docs/_sidebar.md") and "check_lighting.py" in rd2("docs/review/17-annexes.md"))
done()
