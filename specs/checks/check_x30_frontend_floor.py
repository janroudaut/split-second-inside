#!/usr/bin/env python3
"""X30 (docs/47 section 2.6): the front-end floor, the car's environment and the plate under the car, read from the exe and the data.

  - the engine's planar reflection (`PlanarReflection::cReflection`, `0x7a09d0`) feeds the podium shader's four `PodReflection_*` constants and a blurred
    quarter-size `planar_reflection` target; the plane is the layer's `reflection` placeholder (up row, `0x465930`) and the mirror matrix is `0x79ff50`
  - its tweaks (`UI/Serialised/Render/Reflection`) have the values of `uitweaks.params`, and `View Mode Pause` is 18 there against the exe's 15
  - the front-end `ReflectionMap` loader `0x7a2dd0` builds the skydome path as the literal `REMOVE_ME`
  - every layer of `FrontendMapV2.xml` has a `reflection` placeholder; the vehicle layer's plate `FE_Asset_VehicleName` is a flat 18-triangle quad of the
    `alpha` pass whose texture is the render target of `VehicleSelectName.gfx`
  - the port's offscreen renders (zones of docs/47 section 2.6): floor, hood and door luma against `scratchpad/R27/orig`, no cyan glow under the car
Skipped when the game folder, the extracted resident or the release `ss-native` are absent.
"""
import os
import re
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../tools/ref"))
from common import GAME, ROOT, check, done, hash_path  # noqa: E402

RES = os.path.join(ROOT, "out/resident")
BIN = os.path.join(ROOT, "ss/target/release/ss-native")
ORIG = os.path.join(ROOT, "scratchpad/R27/orig")
if not (os.path.exists(os.path.join(GAME, "SplitSecond.exe")) and os.path.isdir(os.path.join(RES, "ui/frontend/params"))):
    print("SKIP game folder or extracted resident absent")
    sys.exit(0)
import exe_read as X  # noqa: E402


def f32(a):
    return struct.unpack("<f", X.rd(a, 4))[0]


for a, s in [(0xC152EC, "PodReflection_reflectionPlaneNormal"), (0xC15310, "PodReflection_reflectedCameraPos"), (0xC15334, "PodReflection_reflectionConstants"), (0xC15358, "PodReflection_reflectionBlurTexture"), (0xC152C8, "planar_reflection"), (0xC15808, "REMOVE_ME")]:
    check(f"{s} is at 0x{a:x}", X.cstr(a) == s)
code = X.rd(0x7A09D0, 0x300)
check("0x7a09d0 pushes the four PodReflection names and `planar_reflection`", all(struct.pack("<I", a) in code for a in (0xC152EC, 0xC15310, 0xC15334, 0xC15358, 0xC152C8)))
check("0x79ff50 mirror constants: 1.0, -0.0 (plane offset base), 2.0, -2.0", (f32(0xBA0B20), f32(0xBC4E78), f32(0xBB8300)) == (1.0, 2.0, -2.0) and struct.pack("<f", f32(0xBA1C8C)) == struct.pack("<f", -0.0))
import capstone  # noqa: E402

md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
pr = [f"{i.mnemonic} {i.op_str}" for i in md.disasm(X.rd(0xB209D0, 0x90), 0xB209D0)]
check("0xb209d0 divides the target size by 4 (two `sar ..., 2`) and uses format 0x13", sum(1 for x in pr if x.startswith("sar") and x.endswith(", 2")) >= 2 and any("0x13" in x for x in pr))
reg = {0xC153BC: 0xD3757C, 0xC153E8: 0xD37584, 0xC15418: 0xD3758C, 0xC15448: 0xD37594}
blob = X.rd(0xB7F540, 0xC0)
check("the four float tweaks are registered with variables 0xd3757c, 0xd37584, 0xd3758c, 0xd37594", all(struct.pack("<I", n) in blob and struct.pack("<I", v) in blob for n, v in reg.items()))

up = open(os.path.join(RES, "ui/frontend/params/uitweaks.params"), errors="replace").read()
g = up.split("/UI/Serialised/Render/Reflection:")[1].split("\n\n")[0]
val = {m.group(1): float(m.group(2)) for m in re.finditer(r"'([^']+)' = (-?[0-9.]+) \(", g)}
check("uitweaks.params: Blur Amount 0.5390625, Fresnel Power -0.1234375, Fresnel Fade 0.7085937, Object Distance 0.3", (val.get("Blur Amount"), val.get("Fresnel Power"), val.get("Fresnel Fade"), val.get("Object Distance")) == (0.5390625, -0.1234375, 0.7085937, 0.3), str(val))
check("`View Mode Pause` is 18.0 in uitweaks.params and 15.0 at the exe's variable 0xd0eab0 (the idle test 0x4745e7 reads the variable)", "'View Mode Pause' = 18.0 (1.0, 20.0)" in up and f32(0xD0EAB0) == 15.0 and struct.pack("<I", 0xD0EAB0) in X.rd(0x4745E7, 8))

xml = open(os.path.join(RES, "ui/frontend/frontendmapv2.xml"), errors="replace").read()
layers = re.findall(r'<Layer name="([^"]+)">(.*?)(?=<Layer name=|\Z)', xml, re.S)
missing = [n for n, b in layers if '<Placeholder name="reflection">' not in b]
check("every layer of FrontendMapV2.xml but FE_title_screen has a `reflection` placeholder", len(layers) == 22 and missing == ["FE_title_screen"], str(missing))
vs = dict(layers)["FE_vehicle_select"]
m = re.search(r'<Placeholder name="reflection">\s*<transform>\s*<Row0[^>]*/>\s*<Row1 X="([-0-9.]+)" Y="([-0-9.]+)" Z="([-0-9.]+)"/>', vs)
n = [float(v) for v in m.groups()]
check("the vehicle layer's plane normal (up row of the placeholder) is within 1 degree of the world up", n[1] / sum(c * c for c in n) ** 0.5 > 0.9998, str(n))

un = {f.split(".")[0]: f for f in os.listdir(os.path.join(RES, "_unnamed"))}
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import r0108  # noqa: E402

d = open(os.path.join(RES, "_unnamed", un["%08x" % hash_path("ui/frontend/models/fe_asset_vehiclename.model")]), "rb").read()
r = r0108.parse(d)
ms = r0108.meshes(d, r, d[r0108.stream_start(d, r):])
check("FE_Asset_VehicleName is one 18-triangle flat quad of the `alpha` pass (key 790611605 = 0x2f1fc695)", len(ms) == 1 and len(ms[0]["tris"]) == 18 and ms[0]["passkey"] == 0x2F1FC695 and abs(ms[0]["pos"][:, 1].max() - ms[0]["pos"][:, 1].min()) < 1e-4)
gfx = open(os.path.join(RES, "ui/frontend/flash/vehicleselectname.gfx"), "rb").read()
bank = open(os.path.join(RES, "_unnamed", "8ffc02ac.sxet"), "rb").read().lower()
check("VehicleSelectName.gfx names FE_CarNameGrid and the car select rings, which the flash bank 8ffc02ac holds", all(k in gfx for k in (b"FE_CarNameGrid", b"FE_CarSelectRing01", b"FE_CarSelectRing02")) and b"fe_carnamegrid" in bank and b"fe_carselectring01" in bank)

if os.path.exists(BIN) and os.path.exists(os.path.join(ORIG, "vs2.png")):
    import numpy as np
    from PIL import Image

    OUT = os.path.join(os.environ.get("TMPDIR", "/tmp"), "x30_floor")
    LUMA = np.array([0.299, 0.587, 0.114])

    def render(car):
        o = os.path.join(OUT, car)
        os.makedirs(o, exist_ok=True)
        subprocess.run([BIN, "--fe-layer", "FE_vehicle_select", "--car", car, "--size", "1280x800", "--out", o], env=dict(os.environ, SS_GAME_DIR=GAME), capture_output=True, text=True, check=True)
        return os.path.join(o, "fe_fe_vehicle_select.png")

    def crop(path, box):
        im = Image.open(path).convert("RGB")
        k = im.size[0] / 2560
        return np.asarray(im.crop(tuple(int(v * 1.28 * k) for v in box)), float)

    luma = lambda a: a @ LUMA  # noqa: E731
    img = render("truck_03")
    o = os.path.join(ORIG, "vs2.png")
    for name, box, tol in [("hood", (720, 540, 1180, 630), 0.10), ("door", (1340, 650, 1440, 740), 0.10)]:
        po, pp = luma(crop(o, box)).mean(), luma(crop(img, box)).mean()
        check(f"Tornado {name} luma within {int(tol * 100)} percent of the original's (V29: hood 145, door 83)", abs(pp - po) <= tol * po, f"port {pp:.0f}, original {po:.0f}")
    for name, box in [("floorL", (10, 830, 640, 960)), ("floorR", (1800, 700, 1990, 950))]:
        po, pp = np.percentile(luma(crop(o, box)), 50), np.percentile(luma(crop(img, box)), 50)
        check(f"floor {name} median luma under 15 (original {po:.0f}; before X30 the floor read 170)", pp < 15, f"port {pp:.0f}")
    a = crop(img, (880, 900, 1330, 1010))
    check("no cyan glow under the car (pixels with blue above red by 40 and luma above 120: 3.7 percent before X30, 0.02 percent in the original)", ((a[..., 2] - a[..., 0] > 40) & (luma(a) > 120)).mean() < 0.002)
    img = render("supercar_04")
    p = np.percentile(luma(crop(img, (900, 640, 1100, 760))), [10, 50, 90])
    po = np.percentile(luma(crop(os.path.join(ORIG, "car2_a.png"), (900, 640, 1100, 760))), [10, 50, 90])
    check("Cobretti crop percentiles 10/50/90: median above 140 and 90th within 10 of the original's (V29: 64/91/207; original 18/184/244)", p[1] >= 140 and abs(p[2] - po[2]) <= 10, f"port {p.round(0)}, original {po.round(0)}")
done()
