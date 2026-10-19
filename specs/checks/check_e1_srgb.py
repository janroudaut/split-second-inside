"""SPEC e1-srgb-1: where the exe reads and writes sRGB (docs/40 section 25), task E1.

Claims:
  1. Exe: the sampler block constructor `0x506780` clears `SRGBTEXTURE` (+0x58); the loader of data samplers (`0x514fe4`) is the only variable-type caller of the setter `0x506800`
     (data keys never include 10), so material textures are read as UNORM; the vehicle material constructor `0xac13d0` sets type 11 to 1 on four blocks (`0xac26a0`,
     `0xac2704`, `0xac2769`, `0xac27ce`) and nowhere else in `0xac2000..0xac2900`; `0x516ce0` writes sampler state 11 only when `0xd722a4` is set.
  2. Exe: the reflection render target is flagged sRGB by `0x7a27f0` (`SetSRGB(1)` under `0xd722a4`) and cleared by `0x7a3660`; the UI render texture `0x776a90` is flagged 1;
     the texture setter `0x510f30` writes the byte `+0x80`.
  3. Exe: `SRGBWRITEENABLE` (state 0xc2) is enabled by `0x50a4b0` with a single caller, `0x492f50` (`cSSBloomEffect`, vtable `0xbb3678`), at `0x493046..0x493050`.
  4. Source: livery as `Rgba8UnormSrgb`, the reflection map viewed as sRGB, the final pass encodes with the piecewise sRGB curve; tests and wasm32 pass.
  5. Port (needs the game folder and `ss/target/release/ss-native`), camera of docs/40 section 22.6 with the rig `midday`: the final pass with the sRGB curve has a lower 5th
     luma percentile and a higher saturation than the 1/2.2 power did (18 and 0.381 measured before; the original 5 and 0.428).
  6. Docs and annex row.
"""
import os
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
ss = os.path.join(ROOT, "ss")
exe_path = GAME + "/SplitSecond.exe"
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n]
    check("0x506780 clears +0x58 of the sampler block (xor eax, eax ... mov [ecx+0x58], eax)", at(0x506780, 2) == bytes.fromhex("33c0") and at(0x5067e2, 3) == bytes.fromhex("894158"))
    check("0x506800 case 11 stores the value at +0x58", at(0x5068d1, 7) == bytes.fromhex("8b4424088941" + "58"))
    calls = [va for va in range(0x401000, 0x401000 + 0x799f91 - 8) if exe[va - 0x400000] == 0xe8 and va + 5 + struct.unpack("<i", at(va + 1, 4))[0] == 0x506800]
    check("the data sampler loader calls 0x506800 with a type taken from the key mapping (push eax, push edx at 0x514fdb..0x514fe4)", 0x514fe4 in calls and at(0x514fdb, 1) == b"\x50" and at(0x514fdf, 1) == b"\x52")
    typ11 = {}
    for va in calls:
        w = at(va - 12, 12)
        k = w.find(bytes.fromhex("6a0b"))
        if k > 1 and w[k - 2] == 0x6a:
            typ11[va] = w[k - 1]
    check("every constant call with type 11 passes 1 at the four sites of 0xac13d0 and 0 at 0x844067 and 0xad53ca", typ11 == {0xac26a0: 1, 0xac2704: 1, 0xac2769: 1, 0xac27ce: 1, 0x844067: 0, 0xad53ca: 0}, {hex(k): v for k, v in typ11.items()})
    on = [va for va in calls if 0xac2000 <= va < 0xac2900 and at(va - 6, 4) == bytes.fromhex("6a016a0b")]
    check("0xac13d0 sets type 11 to 1 at four sites", on == [0xac26a0, 0xac2704, 0xac2769, 0xac27ce], [hex(v) for v in on])
    check("0x516ce0 tests 0xd722a4, then SetSamplerState(stage, 0xb, block+0x58)", at(0x516ce0, 7) == bytes.fromhex("803da422d70000") and at(0x516d04, 2) == bytes.fromhex("6a0b") and at(0x516cef, 3) == bytes.fromhex("8b7f58"))
    check("0x7a27f0: if 0xd722a4 then SetSRGB(1) on the reflection target (vtable +0x34)", at(0x7a27f0, 7) == bytes.fromhex("803da422d70000") and at(0x7a2807, 7) == bytes.fromhex("8b42346a01ffd0"))
    check("0x7a3660: if 0xd722a4 then SetSRGB(0) on the same target", at(0x7a3663, 7) == bytes.fromhex("803da422d70000") and at(0x7a367b, 7) == bytes.fromhex("8b42346a00ffd0"))
    check("0x776a90 (cRenderTexture constructor): if 0xd722a4 then SetSRGB(1)", at(0x776ba6, 6) == bytes.fromhex("381da422d700") and at(0x776bb6, 7) == bytes.fromhex("8b42346a01ffd0"))
    check("0x510f30 stores its argument at +0x80 of the texture", at(0x510f30, 10) == bytes.fromhex("8a4424048881800000 00".replace(" ", "")) )
    check("0x50a4b0 sets state 0xc2 to 1 only when its argument and 0xd722a4 are set", at(0x50a4b0, 5) == bytes.fromhex("807c240400") and at(0x50a4b7, 7) == bytes.fromhex("803da422d70000") and at(0x50a4c6, 5) == bytes.fromhex("68c2000000"))
    sites = [va for va in range(0x401000, 0x401000 + 0x799f91 - 8) if exe[va - 0x400000] == 0xe8 and va + 5 + struct.unpack("<i", at(va + 1, 4))[0] == 0x50a4b0]
    check("0x50a4b0 has one caller, 0x493050 in cSSBloomEffect 0x492f50, under 0xd722a4 with argument 1", sites == [0x493050] and at(0x49303f, 7) == bytes.fromhex("803da422d70000") and at(0x49304e, 2) == bytes.fromhex("6a01"))
    check("0x492f50 pops the state afterwards (0x50a670 under 0xd722a4)", at(0x4930c2, 7) == bytes.fromhex("803da422d70000") and at(0x4930d4, 5) == b"\xe8" + struct.pack("<i", 0x50a670 - 0x4930d9))
    v = struct.unpack_from("<I", exe, 0xbb3678 - 0xb9b000 + 0x79b000)[0]
    check("0xbb3678 (cSSBloomEffect vtable) slot 0 is 0x492f50", v == 0x492f50, hex(v))
else:
    print("SKIP game folder absent (claims 1 to 3)")

vis, env, wg, post = (rd(p) for p in ("ss/ss-sandbox/src/visual.rs", "ss/ss-sandbox/src/envmap.rs", "ss/ss-render/src/post.wgsl", "ss/ss-render/src/post.rs"))
check("livery texture is Rgba8UnormSrgb in both car loaders", "const LIVERY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;" in vis and vis.count("format: LIVERY_FORMAT,") == 2)
check("the reflection map is viewed as sRGB", "view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb]" in env and "format: Some(wgpu::TextureFormat::Rgba8UnormSrgb)" in env)
check("the final pass encodes piecewise sRGB (shader and CPU reference)", "12.92" in wg and "0.454545" not in wg and "pub fn srgb_encode" in post)

native = ss + "/target/release/ss-native"
la = None
try:
    import levelark as la
except ImportError:
    pass
if la and la.present() and os.path.exists(native):
    import numpy as np
    from PIL import Image
    out = os.path.join(os.environ.get("TMPDIR", "/tmp"), "e1_srgb")
    os.makedirs(out, exist_ok=True)
    e = dict(os.environ, SS_GAME_DIR=GAME, SS_SPAWN_AHEAD="5", SS_RIG="midday")
    subprocess.run([native, "--level", "airport_test_03", "--car", "truck_03", "--slot", "1", "--size", "1280x800", "--png", "180", "--every", "180", "--out", out], env=e, capture_output=True, text=True, timeout=600)
    im = np.asarray(Image.open(out + "/frame_0180.png").convert("RGB")).astype(float)
    p5 = np.percentile(im @ np.array([0.299, 0.587, 0.114]), 5)
    mx, mn = im.max(2), im.min(2)
    sat = (np.where(mx > 0, (mx - mn) / np.maximum(mx, 1e-9), 0)).mean()
    check("sRGB final pass: 5th luma percentile below the 18 of the power curve", p5 < 16, round(p5, 1))
    check("sRGB final pass: saturation above the 0.381 of the power curve", sat > 0.385, round(sat, 3))
else:
    print("SKIP game folder or release ss-native absent (claim 5)")

env0 = dict(os.environ, CARGO_TARGET_DIR=ss + "/target", CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)
r = subprocess.run(["cargo", "test", "--release", "-j", "3", "-p", "ss-render", "-p", "ss-sandbox", "--lib", "--test", "gpu", "--test", "lighting"], cwd=ss, env=env0, capture_output=True, text=True)
check("cargo test -p ss-render -p ss-sandbox (lib, gpu, lighting) passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-j", "3", "-p", "ss-render", "-p", "ss-scene", "-p", "ss-sandbox"], cwd=ss, env=env0, capture_output=True, text=True)
check("wasm32 build of ss-render, ss-scene and ss-sandbox", r.returncode == 0, r.stderr[-200:].replace("\n", " | "))

check("docs/40 has section 25 (E1)", "## 25. E1" in rd("docs/40-lighting.md"))
check("the annex lists this check", "check_e1_srgb.py" in rd("docs/review/17-annexes.md"))
done()
