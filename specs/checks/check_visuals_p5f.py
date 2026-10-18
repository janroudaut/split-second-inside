"""SPEC visuals-p5f: wheels, post settings, cascaded shadow map and the lit flag of the first-lap picture (docs/40 sections 2.3, 6b, 7, 8, 9).

  1. Wheels: the vehicle model-set loader `0xac92b0` builds `Vehicles/Bodies/%s/%s_%s` and `%s_%s.model` from the key names "fw" and "bw" (`0xbbbb6c`,
     `0xbbbb68`) and the LOD names High Mid Low XLow Off (`0xd54354`); every car with an `.rdata` has `<car>_fw_high.model` and `<car>_bw_high.model` in
     resident.ark (r0108) and a `<car>_whls.textures`; Musclecar_12 is `c3d65b94` (front) and `09ca4190` (rear).
  2. Lighting flag: in the light combinations a zero flag byte takes the `unlit` branch (`cmp -abs(flags)`), so `gbuffer_MotionID` must be non-zero for lit materials.
  3. Shadow combination: its pixel shader reads SplitDists c40, FilterScale c39, Poisson c31..c38, matProjections c41..c51, the rotation noise s5 and the
     atlas s6 with eight `texldl`, selects the cascade by view distance and offsets the atlas row by 1/3 and 2/3.
  4. Post: every rig names a `Post Process` file that exists as `params/<name>` in its level archive, with `SSToneMapper` (Exposure Key, Speed, Scale, Min and Max
     Average Luminance, Average Luminance Blur Passes) and `SSBloom`; the colour cube shader is the 32-slice strip lookup.
  5. `cargo test` of the wheel poses, the cascade fit and the post chain; wasm32; no unsafe.
"""
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done, hash_path
import levelark as la

sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
import d3d9dis as D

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
    b = rd(va, 80)
    return b[: b.index(0)].decode()


# ---------------------------------------------------------------- 1. wheels
check("0xac92b0 formats the model path and the wheel texture file", cstr(0xC6137C) == "Resident(noassert)|Vehicles/Bodies/%s/%s_%s" and cstr(0xC61358) == "Resident|Vehicles/Bodies/%s/%s_whls" and cstr(0xC612DC) == "%s_%s.model" and cstr(0xC16148) == ".textures")
check("the wheel keys are 'bw' and 'fw'", cstr(0xBBBB68) == "bw" and cstr(0xBBBB6C) == "fw")
lods = [cstr(struct.unpack_from("<I", rd(0xD54354 + 8 * i + 4, 4))[0]) for i in range(5)]
check("LOD names of 0xd54354", lods == ["High", "Mid", "Low", "XLow", "Off"], str(lods))
res = la.Ark(la.DATA + "/resident.ark")
cars = sorted(set(re.findall(rb'ModelFile="([^"]*)"', res.get("vehicles/vehicledatabase.xml"))))
with_rdata = [c.decode().lower() for c in cars if res.has(f"vehicles/handling/configs/{c.decode().lower()}.rdata")]
ok = [c for c in with_rdata if all(res.has(f"vehicles/bodies/{c}/{c}_{a}_high.model") for a in ("fw", "bw")) and res.has(f"vehicles/bodies/{c}/{c}_whls.textures")]
check(f"every car with an .rdata ({len(with_rdata)}) has its _fw_high and _bw_high models and its _whls.textures", len(with_rdata) >= 30 and len(ok) == len(with_rdata), f"{len(ok)}/{len(with_rdata)}")
magic = all(struct.unpack_from("<I", res.get(f"vehicles/bodies/{c}/{c}_fw_high.model"), 0)[0] == 0x00080001 for c in ok)
check("the wheel models are r0108", magic)
check("Musclecar_12: front c3d65b94, rear 09ca4190", hash_path("vehicles/bodies/musclecar_12/musclecar_12_fw_high.model") == 0xC3D65B94 and hash_path("vehicles/bodies/musclecar_12/musclecar_12_bw_high.model") == 0x09CA4190)

# ---------------------------------------------------------------- shaders
fx = {}
for name in ("global_shader_combos", "global_light_shader_combos"):
    p = f"{ROOT}/out/resident/global_shader_combos/{name}.fxc"
    fx[name] = open(p, "rb").read() if os.path.exists(p) else b""
if not all(fx.values()):
    print("SKIP out/resident/global_shader_combos missing")
    sys.exit(0)


def shaders(name):
    for off, c in D.scan(fx[name]):
        if c[:4] == b"\x00\x03\xff\xff":
            insts, ct = D.decode(c)
            yield c, {a: (r, k) for a, _, r, k in (D.ctab_consts(ct[0]) if ct else [])}


light = [(c, ns) for c, ns in shaders("global_light_shader_combos") if "ShadowMap_Poisson" in ns]
check("the shadow combinations are present (every block twice)", len(light) >= 2 and len(light) % 2 == 0, str(len(light)))
BASE = {"ShadowMap_FilterScale", "ShadowMap_Poisson", "ShadowMap_SplitDists", "ShadowMap_matProjections", "ShadowMap_texProjection0", "ShadowMap_texRotate", "WorldCameraPos", "deferred_lighting_DepthTex360", "deferred_lighting_NDotLTex", "deferred_lighting_Target0Tex360", "deferred_lighting_Target1Tex360", "deferred_lighting_Target2Tex360", "sslighting_constants1", "sslighting_constants2", "sslighting_light_dir", "sslighting_light_dir_spec", "sslighting_reflectionConstants", "sslighting_specular"}
full = [(c, ns) for c, ns in light if set(ns) == BASE and ns["ShadowMap_matProjections"][1] == 11 and "oDepth0" in "\n".join(D.disasm(c)[0])]
check("the plain shadow + sun + sky combination with three cascades and a depth output is present", len(full) >= 2, f"{len(full)} of {len(light)}")
c, ns = full[0]
want = {"ShadowMap_Poisson": (31, 8), "ShadowMap_FilterScale": (39, 1), "ShadowMap_SplitDists": (40, 1), "ShadowMap_matProjections": (41, 11), "WorldCameraPos": (15, 1), "sslighting_constants2": (25, 1), "ShadowMap_texRotate": (5, 1), "ShadowMap_texProjection0": (6, 1)}
check("register map of the shadow combination", all(ns.get(k) == v for k, v in want.items()), str({k: ns.get(k) for k in want}))
texts = ["\n".join(D.disasm(c)[0]) for c, _ in full]
every = lambda *pats: sum(all(re.search(p, t) for p in pats) for t in texts) >= 2
check("eight texldl of the shadow atlas s6 and one of the rotation noise s5", sum(len(re.findall(r"texldl \w+, \w+, s6", t)) == 8 and len(re.findall(r"texldl \w+, \w+, s5", t)) == 1 for t in texts) >= 2)
check("cascade choice by view distance against SplitDists.x and .y, range test against .z", every(r"ifc_lt r\d+\.zzzz, c40\.xxxx", r"ifc_lt r\d+\.zzzz, c40\.yyyy", r"ifc_lt r\d+\.zzzz, c40\.zzzz"))
check("cascade rows c41 c45 c49, atlas row offsets 1/3 and 2/3 (def c4), filter scales c39.x y z", every(r"mov r\d+, c41", r"mov_pp r\d+, c45", r"mov_pp r\d+, c49", r"mov r\d+\.w, c4\.xxxx", r"mov r\d+\.w, c4\.yyyy", r"mov_pp r\d+\.w, c39\.xxxx", r"mov_pp r\d+\.w, c39\.zzzz", r"def c4, 0\.333333, 0\.666667"))
check("the fade is saturate(z * c25.z + c25.w) and the shadow is a lerp towards 1", every(r"mad_sat_pp r\d+\.z, r\d+\.zzzz, c25\.zzzz, c25\.wwww", r"lrp_pp r\d+\.x, r\d+\.zzzz, -c2\.wwww, r\d+\.wwww"))
check("the tap tests are step functions of (stored depth - fragment depth), eight taps summed with weight 1/8 (no hardware compare)", every(r"cmp r\d+, r\d+, c5\.xxxx, c5\.yyyy", r"dp4 r\d+\.w, r\d+, c5\.zzzz", r"def c5, 1, 0, 0\.125"))
check("rotation angle from the noise alpha: frac(w) * 2pi - pi", every(r"def c3, 0\.5, 0\.5, 6\.28319, -3\.14159", r"sincos r\d+\.xy, r\d+\.wwww"))
check("a zero flag byte takes the unlit branch: cmp -abs(flags)", every(r"cmp_pp oC0\.xyz, -abs\(r\d+\.wwww\), r\d+, r\d+"))

cube = [c for c, ns in shaders("global_shader_combos") if set(ns) == {"PosUVPassThru_texture", "color_cube_blending", "color_cube_color_cube_texture", "color_cube_half_texel_size", "color_cube_scaling", "color_cube_slice_width", "color_cube_slice_width_tex_coord"}]
check("the colour cube shader exists (slice strip lookup)", len(cube) >= 1)
ct = "\n".join(D.disasm(cube[0])[0])
check("colour cube: blue picks the slice (frc of b*S/c103), two lookups one slice apart, lerp, blend with the source by c101",
      all(s in ct for s in ("rcp_pp r0.x, c103.xxxx", "frc_pp r0.y, abs(r0.xxxx)", "add_pp r3.x, r2.xxxx, c103.xxxx", "lrp_pp r3.xyz, r0.xxxx, r2, r4", "mad_pp oC0.xyz, c101.xxxx, r0, r1")))

# ---------------------------------------------------------------- 4. post data
rigs = {}
for line in res.get("environments/subtracklightrigs.txt").decode().splitlines():
    p = line.strip().split(":")
    if len(p) == 3:
        rigs.setdefault(p[0], []).append(p[2])
found, total, groups = 0, 0, 0
for lv, names in rigs.items():
    path = f"{la.DATA}/environments/levels/{lv}.ark"
    if not os.path.exists(path):
        continue
    a = la.Ark(path)
    for rig in set(names):
        rp = a.get(f"lightrigs/{rig}/{rig}.params")
        if not rp:
            continue
        m = re.search(rb"'Post Process' = (\S+?);", rp)
        total += 1
        if m and a.has("params/" + m.group(1).decode().lower()):
            found += 1
            pp = a.get("params/" + m.group(1).decode().lower())
            groups += all(k in pp for k in (b"/PostProcess/SSToneMapper:", b"'c; Exposure Key'", b"'d; Exposure Speed'", b"'e; Exposure Scale'", b"'f; Min Average Luminance'", b"'g; Max Average Luminance'", b"'h; Average Luminance Blur Passes'", b"/PostProcess/SSBloom:", b"'b; Threshold'", b"'f; Curve'"))
check("every rig's Post Process file is params/<name> of the level archive and carries the tone mapper and bloom settings", total >= 20 and found == total and groups == total, f"{found}/{total} files, {groups} complete")

# ---------------------------------------------------------------- 5. Rust, wasm, unsafe
r = subprocess.run(["cargo", "test", "-q", "--release", "-p", "ss-sandbox", "--test", "wheels", "-p", "ss-scene", "--lib", "-p", "ss-render"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test: wheel poses, cascade fit, post chain", r.returncode == 0, (r.stdout + r.stderr)[-400:])
w = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-scene", "-p", "ss-render", "-p", "ss-sandbox"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-scene, ss-render and ss-sandbox build for wasm32", w.returncode == 0, w.stderr[-300:])
for f in ("ss-scene/src/shadow.rs", "ss-sandbox/src/post.rs", "ss-sandbox/src/visual.rs", "ss-render/src/graph.rs"):
    check(f"{f} has no unsafe", "unsafe" not in open(os.path.join(ROOT, "ss", f)).read().replace("forbid(unsafe_code)", ""))
done()
