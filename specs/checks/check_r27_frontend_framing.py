#!/usr/bin/env python3
"""R27 (docs/47 section 2.6, `Vehicle camera`): how the original frames the car of the vehicle-select screen, and the port's camera against two captures.

  - the screen constructor `0x4723a0` looks up the placeholders `car`, `camPosPlaceholderLow`, `camPosPlaceholder`, `camPosPlaceholderHigh` and the three `Truck`
    variants (stored at `+0x1ec .. +0x200`) and the camera `VehicleSelectCamera`
  - the per-frame update `0x472040` copies the chosen camera placeholder to `+0x1cc` and the car placeholder to `+0x1dc`, passes both to `0x467aa0` (position and
    look-at subjects); the placeholder index starts at 1 (`0x473afe`, the plain `camPosPlaceholder`); the turn about the car is off by default
    (`UI/Vehicle Select/Rotate around the car?`, byte `0xd6f900` = 0) and the stick adds 0.05 rad per unit (`0xba108c`) to `+0x208`
  - the car-class test `0x4730c9` searches the vehicle name for `truck`, `unique_03`, `unique_04` and then uses the `Truck` placeholders
  - `OffsetPositionRelativeToCameraOrientationBehavior` (`0xa5f670`) adds XOffset x right row + YOffset x up row to the camera position; the data of
    `VehicleSelectCamera` in cameras.xml: XOffset 1.12872, YOffset 0.66397, FieldOfView16To9 54
  - the idle view mode: `ViewModeCamera%02i` / `ViewModeCameraTruck%02i` (4 each in cameras.xml) and the tweak `UI/Serialised/Vehicle Select/View Mode Pause` = 15
  - against the original (two captures of 2560 x 1600: Tornado = truck_03, Cobretti 455 GT = supercar_04): the car's edge map matches the port's within 2 percent in
    scale and 8 px in position, at 2560 x 1600 and 1280 x 800 (captures in scratchpad/R27/orig, skipped when absent)
"""
import os
import re
import struct
import subprocess
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402

RES = os.path.join(ROOT, "out/resident")
if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not os.path.exists(os.path.join(RES, "ui/frontend/frontendmapv2.xml")):
    print("SKIP game folder or extracted resident absent")
    sys.exit(0)

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
import capstone  # noqa: E402
import exe_read as X  # noqa: E402

md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def ins(a, n):
    return list(md.disasm(X.rd(a, n), a))


def pushes(a, n):
    return [X.cstr(int(i.op_str, 16)) for i in ins(a, n) if i.mnemonic == "push" and re.fullmatch(r"0xb[a-f0-9]{5}", i.op_str)]


# constructor 0x4723a0
names = pushes(0x4723A0, 0x190)
want = ["car", "camPosPlaceholderLow", "camPosPlaceholder", "camPosPlaceholderHigh", "camPosPlaceholderLowTruck", "camPosPlaceholderTruck", "camPosPlaceholderHighTruck"]
check("0x4723a0 looks up car and the six camPos placeholders in the order Low, plain, High, LowTruck, Truck, HighTruck", [n for n in names if n in want] == want, names[:9])
check("0x4723a0 looks up the camera 'VehicleSelectCamera'", "VehicleSelectCamera" in names)
text = "\n".join(f"{i.mnemonic} {i.op_str}" for i in ins(0x4723A0, 0x190))
slots = re.findall(r"mov dword ptr \[esi \+ (0x1[ef][0-9a-f]|0x200)\], eax", text)
check("the six camera placeholders land in +0x1ec, +0x1f0, +0x1f4, +0x1f8, +0x1fc, +0x200", slots == ["0x1ec", "0x1f0", "0x1f4", "0x1f8", "0x1fc", "0x200"], slots)

# update 0x472040: camera placeholder -> +0x1cc, car -> +0x1dc, both to 0x467aa0
u = "\n".join(f"{i.address:x} {i.mnemonic} {i.op_str}" for i in ins(0x472040, 0x240))
check("0x472040 copies the selected placeholder to +0x1cc..+0x1d4 and calls 0x467aa0 with +0x1cc and +0x1dc", all(s in u for s in ["fstp dword ptr [esi + 0x1cc]", "fstp dword ptr [esi + 0x1d4]", "lea edi, [esi + 0x1dc]", "lea ebp, [esi + 0x1cc]", "call 0x467aa0"]))
check("0x472040 turns the offset about the car by +0x208 (+ index / count x 2 pi only when the tweak byte 0xd6f900 is set)", all(s in u for s in ["cmp byte ptr [0xd6f900], 0", "addss xmm0, xmm1"]) and "dword ptr [esi + 0x208]" in u and abs(X.f32(0xBA0C10) - 6.2831855) < 1e-6)
check("the tweak 'UI/Vehicle Select/Rotate around the car?' is registered on 0xd6f900 and its static value is 0", "push 0xd6f900" in "\n".join(f"{i.mnemonic} {i.op_str}" for i in ins(0xB6AD70, 0x20)) and X.cstr(0xBABFB0) == "UI/Vehicle Select/Rotate around the car?" and X.rd(0xD6F900, 1) == b"\0")
f = ins(0x473A20, 0x120)
check("entering the screen sets the placeholder index +0x218 to 1 (0x473afe) and the state +0x188 to 1", any(i.mnemonic == "mov" and i.op_str == "dword ptr [esi + 0x218], 1" for i in f) and any(i.mnemonic == "mov" and i.op_str == "dword ptr [esi + 0x188], 1" for i in f))
check("stick x adds 0.05 rad per unit to +0x208 (0xba108c), the y step moves the index at +-0.5 (0xba0ec4, 0xba183c)", abs(X.f32(0xBA108C) - 0.05) < 1e-6 and X.f32(0xBA0EC4) == 0.5 and X.f32(0xBA183C) == -0.5 and "dword ptr [esi + 0x208]" in "\n".join(f"{i.mnemonic} {i.op_str}" for i in ins(0x474220, 0x100)))

# car class test 0x4730c9
t = pushes(0x4730C9, 0x280)
check("0x4730c9 searches the vehicle name for 'truck', 'unique_03', 'unique_04'", [s for s in t if s in ("truck", "unique_03", "unique_04")] == ["truck", "unique_03", "unique_04"], t)

# the offset behavior 0xa5f670
b = "\n".join(f"{i.mnemonic} {i.op_str}" for i in ins(0xA5F670, 0xD4))
check("0xa5f670: camera position += right row (+0x14) x XOffset (data +0x50) + up row (+0x24) x YOffset (data +0x54)", all(s in b for s in ["dword ptr [eax + 0x50]", "dword ptr [ecx + 0x54]"]) and b.count("[eax + 0x14]") == 1 and b.count("[eax + 0x24]") == 1 and "dword ptr [eax + 4], xmm2" in b)
check("the data of the behavior reads SubjectID, XOffset, YOffset (camera-classes.tsv)", "SubjectID XOffset YOffset" in open(os.path.join(ROOT, "analysis/camera-classes.tsv")).read())

# data
unnamed = os.path.join(RES, "_unnamed")
grp = None
for fn in os.listdir(unnamed):
    p = os.path.join(unnamed, fn)
    if os.path.getsize(p) < 400000 and fn.endswith(".txt"):
        s = open(p, "rb").read().decode("latin1")
        if "Cameras/Data/1268667604.-1695583104.params:" in s:
            grp = s
            break
val = lambda hdr, k: float(re.search(re.escape(hdr) + r":\r?\n(?:.*\n)*?\t" + k + r" = (-?[\d.]+)", grp).group(1))
check("cameras.xml data: OffsetPositionRelative... XOffset 1.12872, YOffset 0.6639699; VehicleSelectCamera FieldOfView16To9 54", grp is not None and (val("Cameras/Data/1268667604.-1695583104.params", "XOffset"), val("Cameras/Data/1268667604.-1695583104.params", "YOffset"), val("Cameras/Data/1248191429.-979390645.params", "FieldOfView16To9")) == (1.12872, 0.6639699, 54.0))
cams = open(os.path.join(RES, "ui/frontend/cameras/cameras.xml"), encoding="latin1").read()
vs = cams.split('FriendlyName="VehicleSelectCamera"')[1].split("</Camera>")[0]
check("cameras.xml: VehicleSelectCamera has SpringToLocation and OffsetPositionRelativeToCameraOrientation behaviors", "SpringToLocationBehavior" in vs and "OffsetPositionRelativeToCameraOrientationBehavior" in vs)
check("cameras.xml: 4 ViewModeCamera and 4 ViewModeCameraTruck cameras; tweak 'View Mode Pause' default 15.0", len(re.findall(r'FriendlyName="ViewModeCamera0\d"', cams)) == 4 and len(re.findall(r'FriendlyName="ViewModeCameraTruck0\d"', cams)) == 4 and struct.unpack("<f", X.rd(0xD0EAB0, 4))[0] == 15.0 and X.cstr(0xBABF80).endswith("View Mode Pause"))
xml = open(os.path.join(RES, "ui/frontend/frontendmapv2.xml"), encoding="latin1").read()
layer = xml.split('<Layer name="FE_vehicle_select"')[1].split("</Layer>")[0]
ph = {m.group(1): re.findall(r'Row3 X="([-\d.]+)" Y="([-\d.]+)" Z="([-\d.]+)"', m.group(2))[0] for m in re.finditer(r'<Placeholder name="(\w+)">\s*<transform>(.*?)</transform>', layer, re.S)}
d = lambda a, b: float(np.linalg.norm(np.array(ph[a], float) - np.array(ph[b], float)))
check("the layer's camera placeholders are 3.5 to 5.8 m from the car (the old viewpoint was 9.1 m)", all(3.4 < d("car", k) < 5.9 for k in ph if k.startswith("camPos")) and 4.1 < d("car", "camPosPlaceholder") < 4.3 and 8.9 < float(np.linalg.norm(np.array([-263.17282, 3.9585748, 510.28247]) - np.array(ph["car"], float))) < 9.3, {k: round(d("car", k), 2) for k in ph if k.startswith("camPos")})

# images
ORIG = os.path.join(ROOT, "scratchpad/R27/orig")
BIN = os.path.join(ROOT, "ss/target/release/ss-native")
OUTD = os.path.join(ROOT, "scratchpad/R27/check")
if not (os.path.exists(os.path.join(ORIG, "vs2.png")) and os.path.exists(os.path.join(ORIG, "car2_a.png")) and os.path.exists(BIN)):
    print("SKIP the image comparison: captures or ss-native absent")
    done()
    sys.exit(0)
from PIL import Image  # noqa: E402
from scipy.signal import fftconvolve  # noqa: E402


def edge(img):
    y = np.asarray(img.convert("L").resize((640, 400), Image.BOX), float)
    gx = np.zeros_like(y)
    gy = np.zeros_like(y)
    gx[:, 1:-1] = y[:, 2:] - y[:, :-2]
    gy[1:-1] = y[2:] - y[:-2]
    return np.hypot(gx, gy)


def align(orig, ren):
    o = edge(Image.open(orig))[120:310, 190:590]
    o = o - o.mean()
    r = edge(Image.open(ren))
    best = None
    for s in np.arange(0.9, 1.11, 0.01):
        rr = np.asarray(Image.fromarray(r).resize((int(640 * s), int(400 * s)), Image.BILINEAR))
        c = fftconvolve(rr - rr.mean(), o[::-1, ::-1], mode="valid")
        ones = np.ones_like(o)
        e = fftconvolve(rr**2, ones, mode="valid") - fftconvolve(rr, ones, mode="valid") ** 2 / o.size
        n = c / np.sqrt(np.maximum(e, 1e-9) * (o**2).sum())
        i = np.unravel_index(np.argmax(n), n.shape)
        if best is None or n[i] > best[0]:
            best = (n[i], s, (i[1] / s - 190) * 4, (i[0] / s - 120) * 4)
    return best


def render(car, size):
    d = os.path.join(OUTD, f"{car}_{size}")
    os.makedirs(d, exist_ok=True)
    env = dict(os.environ, SS_GAME_DIR=GAME)
    subprocess.run([BIN, "--fe-layer", "FE_vehicle_select", "--car", car, "--size", size, "--out", d], env=env, capture_output=True, check=True)
    return os.path.join(d, "fe_fe_vehicle_select.png")


for car, orig in (("truck_03", "vs2.png"), ("supercar_04", "car2_a.png")):
    for size in ("2560x1600", "1280x800"):
        n, s, dx, dy = align(os.path.join(ORIG, orig), render(car, size))
        check(f"{car} at {size}: the port's car matches the original's within 2 percent in scale and 8 px in place", abs(s - 1) <= 0.02 and abs(dx) <= 8 and abs(dy) <= 8, f"scale {s:.2f}, shift {dx:.0f},{dy:.0f}, ncc {n:.2f}")
done()
