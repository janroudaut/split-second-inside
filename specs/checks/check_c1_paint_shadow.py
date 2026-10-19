"""SPEC c1-paint-shadow-1: the lavender body, the shadow offset and the reflection packing (docs/40 section 24), task C1.

Claims:
  1. Exe: the colours the car shaders read are linearised with `pow(c, 2.2)`: `0xac2c40` raises its three components to the double at `0xc15670` (2.2) when the byte
     `0xd722a4` is set; that byte is the tweak `game_setup/enable_srgb` (registered by `0xb6fe90`), loaded from `[0xcf71ac]` (1 in the file) by `0x402a10`;
     `0x484b50` passes the palette's paint, lacquer and flake colours through it, `0xac5070` linearises dirt, undercoat and base metal (nine `pow` sites).
  2. Data: `vehicles/generic/surfacedamagecommon.params` holds the dirt, undercoat and base metal colours that the port did not feed; the `ps3` group of
     `Lighting/sun shadow/single player` has slope 2.5 (all three cascades) in 41 of the 43 rig files and bias0 > bias1 > bias2 (all negative) in 41 of them (two graveyard rigs have the order reversed).
  3. Port (needs the game folder and `ss/target/release/ss-native`), same camera as docs/40 section 22.6 with the rig `midday` (the original's sky and road match it,
     section 24.1): the deck of the Tornado is navy (blue at least 2.2 times red) where the raw palette gave a pale grey-violet (red over blue above 0.8) and about
     twice the luma; with the default rig the Laplacian of luma on the body with the shadow on stays within 1.3 (deck) and 1.5 (bumper) times its value with the
     shadow off, with the exe's slope offset and a receiver bias halved from 6 to 3 texels.
  4. Source: `SHADOW_SLOPE_BIAS` 2.5 on the shadow passes, `RECEIVER_BIAS_TEXELS` 3, the receiver row carries `bias0/1/2`, the packing constant is the rig's `Sigmoid offset`
     in the lighting pass and the material shaders; the unit tests pass; wasm32 builds.
  5. Docs and annex row.
"""
import os
import re
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
ss = os.path.join(ROOT, "ss")
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n]
    off = lambda va: va - 0x400000
    check("the double at 0xc15670 is 2.2 (as a float widened)", struct.unpack_from("<d", exe, off(0xc15670))[0] == struct.unpack("<f", struct.pack("<f", 2.2))[0])
    f = at(0xac2c40, 0x70)
    check("0xac2c40 tests 0xd722a4 and raises three components to 0xc15670", f.startswith(bytes.fromhex("803da422d70000")) and f.count(bytes.fromhex("dd057056c100")) == 3)
    check("0xd722a4 is registered as game_setup/enable_srgb and loaded from [0xcf71ac], which is 1 in the file",
          at(0xb6fe90, 10) == bytes.fromhex("68a422d70068") + bytes.fromhex("5cffbb00")[:4] and exe[off(0xbbff5c):off(0xbbff5c) + 22] == b"game_setup/enable_srgb"
          and at(0x402a2b, 1) == b"\xa0" and at(0x402a48, 5) == bytes.fromhex("a2a422d700") and exe[off(0xcf71ac)] == 1)
    calls = 0
    for va in range(0x484b50, 0x4851a0):
        if at(va, 1) == b"\xe8" and va + 5 + struct.unpack("<i", at(va + 1, 4))[0] == 0xac2c40:
            calls += 1
    check("0x484b50 calls 0xac2c40 three times (paint, lacquer, flake)", calls == 3, calls)
    check("0xac5070 holds nine pow sites on 0xc15670 (dirt, undercoat, base metal)", at(0xac5070, 0x900).count(bytes.fromhex("dd057056c100")) == 9)
else:
    print("SKIP game folder absent (claim 1)")

import levelark as la

if la.present():
    res = la.Ark(la.DATA + "/resident.ark")
    t = res.get("vehicles/generic/surfacedamagecommon.params").decode("latin1")
    g = t.split("/Vehicles/SurfaceDamage/Common:")[1].split("\n\n")[0]
    val = lambda n: float(re.search(r"'%s' = ([\d.]+)" % n, g).group(1))
    check("SurfaceDamage/Common: dirt 0.133/0.074/0.045, undercoat 0.671, base metal 0.5",
          [round(val(f"Dirt color_{c}"), 3) for c in "rgb"] == [0.133, 0.074, 0.045] and all(round(val(f"Undercoat color_{c}"), 3) == 0.671 for c in "rgb") and all(val(f"Base metal color_{c}") == 0.5 for c in "rgb"))
    n = ok = bias_ok = 0
    for L in la.LEVELS:
        lv = la.Ark(f"{la.DATA}/environments/levels/{L}.ark")
        for h in lv.entries:
            d = lv.read(h)
            if d[:1] == b"!" and b"/Lighting/sun shadow/single player/ps3:" in d:
                blk = d.decode("latin1").replace("\r", "").split("/Lighting/sun shadow/single player/ps3:")[1].split("\n\n")[0]
                v = {k: float(x) for k, x in re.findall(r"(bias\d|slope\d) = (-?[\d.]+)", blk)}
                n += 1
                ok += all(v[f"slope{k}"] == 2.5 for k in range(3))
                bias_ok += v["bias0"] > v["bias1"] > v["bias2"]
    check("ps3 shadow group: 43 rig files, slope 2.5 in 41, bias0 > bias1 > bias2 in 41", (n, ok, bias_ok) == (43, 41, 41), (n, ok, bias_ok))
    raw = {}
    pal = res.get("vehicles/vehiclecolors.params").decode("latin1").split("/Vehicles/ColorPalettes/Truck_03/00:")[1].split("\n\n")[0]
    paint = [float(re.search(r"'Paint Color_%s' = ([\d.]+)" % c, pal).group(1)) for c in "rgb"]
    lacq = [float(re.search(r"'Lacquer Color_%s' = ([\d.]+)" % c, pal).group(1)) for c in "rgb"]
    flake = [float(re.search(r"'Flake Color_%s' = ([\d.]+)" % c, pal).group(1)) for c in "rgb"]
    check("Truck_03 palette 00 paint is 0.084/0.127/0.290 (a display colour, not a linear one)", [round(x, 3) for x in paint] == [0.084, 0.127, 0.290])
else:
    print("SKIP game folder absent (claim 2)")

native = ss + "/target/release/ss-native"
if la.present() and os.path.exists(native):
    import numpy as np
    from PIL import Image
    out = os.path.join(os.environ.get("TMPDIR", "/tmp"), "c1_paint")
    env0 = dict(os.environ, SS_GAME_DIR=GAME, SS_SPAWN_AHEAD="5")

    def shot(tag, **extra):
        d = os.path.join(out, tag)
        os.makedirs(d, exist_ok=True)
        e = dict(env0, **extra)
        subprocess.run([native, "--level", "airport_test_03", "--car", "truck_03", "--slot", "1", "--size", "1280x800", "--png", "180", "--every", "180", "--out", d], env=e, capture_output=True, text=True, timeout=600)
        return np.asarray(Image.open(d + "/frame_0180.png").convert("RGB")).astype(float)

    box = lambda im, x0, x1, y0, y1: im[y0:y1, x0:x1].reshape(-1, 3).mean(0)

    def lap(im, x0, x1, y0, y1):
        c = (im @ np.array([0.299, 0.587, 0.114]))[y0:y1, x0:x1]
        return np.abs(4 * c[1:-1, 1:-1] - c[:-2, 1:-1] - c[2:, 1:-1] - c[1:-1, :-2] - c[1:-1, 2:]).mean()

    new = shot("new", SS_RIG="midday")
    old = shot("old", SS_RIG="midday", SS_PAINT=",".join(f"{x:.6f}" for x in paint + lacq + flake))
    d_new, d_old = box(new, 540, 740, 448, 470), box(old, 540, 740, 448, 470)
    check("midday rig: the deck is navy (blue >= 2.2 x red)", d_new[2] >= 2.2 * d_new[0] and d_new[2] > d_new[1] > d_new[0], d_new.round(0).tolist())
    check("raw palette (the earlier feed): the deck is pale and violet-grey (red / blue > 0.8, about twice the luma)",
          d_old[0] / d_old[2] > 0.8 and d_old @ [0.299, 0.587, 0.114] > 1.8 * (d_new @ [0.299, 0.587, 0.114]), d_old.round(0).tolist())
    on, off = shot("sun_on"), shot("sun_off", SS_NO_SHADOW="1")
    ld, lb = lap(on, 560, 740, 420, 450) / lap(off, 560, 740, 420, 450), lap(on, 560, 740, 455, 475) / lap(off, 560, 740, 455, 475)
    check("default rig: the body's Laplacian with the shadow on stays within 1.3 (deck) and 1.5 (bumper) of the shadow-off value", ld <= 1.3 and lb <= 1.5, (round(ld, 2), round(lb, 2)))
else:
    print("SKIP game folder or release ss-native absent (claim 3)")

sh, st, lt, vis, rig = (rd(p) for p in ("ss/ss-scene/src/shadow.rs", "ss/ss-scene/src/state.rs", "ss/ss-scene/src/lighting.rs", "ss/ss-sandbox/src/visual.rs", "ss/ss-sandbox/src/rig.rs"))
check("state.rs: shadow passes carry slope 2.5", "pub const SHADOW_SLOPE_BIAS: f32 = 2.5;" in st and "depth_bias: Some((0.0, SHADOW_SLOPE_BIAS))" in st)
check("shadow.rs: receiver bias 3 texels plus the rig's bias0/1/2", "const RECEIVER_BIAS_TEXELS: f32 = 3.0;" in sh and "+ rig.bias[k]" in sh)
check("the packing constant is the rig's Sigmoid offset in the light pass and the material constants", "ps[26] = [rig.packing" in lt and "r.light.packing" in vis and '"Lighting/Unlit", "Sigmoid offset"' in rig and "l.set_packing(" in vis and "pub fn set_packing" in rd("ss/ss-sandbox/src/powerplay.rs"))
env = dict(os.environ, CARGO_TARGET_DIR=ss + "/target", CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)
r = subprocess.run(["cargo", "test", "--release", "-j", "3", "-p", "ss-scene", "-p", "ss-sandbox", "--lib", "--test", "lighting"], cwd=ss, env=env, capture_output=True, text=True)
check("cargo test -p ss-scene -p ss-sandbox (lib, lighting) passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-j", "3", "-p", "ss-scene", "-p", "ss-sandbox"], cwd=ss, env=env, capture_output=True, text=True)
check("wasm32 build of ss-scene and ss-sandbox", r.returncode == 0, r.stderr[-200:].replace("\n", " | "))

d40 = rd("docs/40-lighting.md")
check("docs/40 has section 24 (C1)", "## 24. C1" in d40)
check("the annex lists this check", "check_c1_paint_shadow.py" in rd("docs/review/17-annexes.md"))
done()
