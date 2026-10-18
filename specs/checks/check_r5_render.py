#!/usr/bin/env python3
"""R5 (docs/40 sections 16 to 19, docs/48): what the exe does for the sun axis, the light scattering feed, the livery compositor, the reflection map render and
the post-process state machine, read from SplitSecond.exe and the data, and the Rust code that follows it.

  - 0x88ac50 stores the sun vector (sin r cos e, -sin e, cos r cos e) with r in turns of 2 pi and e in units of pi/2; 0x8944a0 turns Lighting/ATV_LS into the five
    lightscattering_* handles (set by 0x893f50 .. 0x894390 at +0x25c.. of the object whose layout 0x89c0d0 builds); c27..c30 of the scattering combinations
  - the vehicle compositor: <car>_bodypaint.textures of 47 cars (DXT1 1024 x 2048, named after the car), the 69 named stickers, the 1024 x 2048 A8R8G8B8 target,
    the alpha blend, the number plate, the slots of GameCompositingInfo
  - the reflection render: 768 x 384 target, the three reflection shader families and their constants, the state sequence, the defaults of the tweaks
  - the PostProcessDatabase state machine: the slot order, the fade fields, the weights written by 0x4a8550, the fade timings of the data
"""
import os
import struct
import subprocess
import sys

import capstone

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done, hash_path  # noqa: E402

sys.path.insert(0, os.path.join(ROOT, "tools"))
sys.path.insert(0, os.path.join(ROOT, "tools", "formats"))
sys.path.insert(0, os.path.join(ROOT, "tools", "shaders"))
import levelark as la  # noqa: E402

if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

import render_states as R  # noqa: E402

exe = R.Exe()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def dis(va, n):
    return [f"{i.mnemonic} {i.op_str}" for i in md.disasm(exe.data[R._fo(va):R._fo(va) + n], va)]


def has(va, n, *texts):
    lines = dis(va, n)
    return all(t in lines for t in texts)


def in_order(va, n, *texts):
    lines, at = dis(va, n), 0
    for t in texts:
        try:
            at = lines.index(t, at) + 1
        except ValueError:
            return False
    return True


def f32(va):
    return struct.unpack("<f", exe.data[R._fo(va):R._fo(va) + 4])[0]


def cstr(va):
    d = exe.data[R._fo(va):R._fo(va) + 64]
    return d.split(b"\0")[0].decode("latin1")


def crc(s):
    c = 0xFFFFFFFF
    for b in s.encode():
        c ^= b
        for _ in range(8):
            c = (c >> 1) ^ 0xEDB88320 if c & 1 else c >> 1
    return c


# ------------------------------------------------------------------ 16. sun axis and light scattering
check("constants: pi/2 at 0xbaba60, 2 pi at 0xba0c10, 0.001 at 0xba1648, 1.0 at 0xba0b20",
      abs(f32(0xBABA60) - 1.5707963) < 1e-6 and abs(f32(0xBA0C10) - 6.2831855) < 1e-6 and abs(f32(0xBA1648) - 0.001) < 1e-9 and f32(0xBA0B20) == 1.0)
check("0x88ac50 builds the sun vector: elevation [+0xf4] x pi/2 and rotation [+0xf8] x 2 pi, stores sin r cos e, -sin e, cos r cos e at stage +0xa8, +0xac, +0xb0",
      in_order(0x88AC78, 0x90, "mov esi, dword ptr [ebx]", "movss xmm0, dword ptr [esi + 0xf4]", "movss xmm1, dword ptr [esi + 0xf8]", "movss xmm2, dword ptr [0xbaba60]",
               "movss xmm3, dword ptr [0xba0c10]", "fcos ", "fsin ", "fmul st(2)", "fsin ", "fchs ", "fcos ", "fmulp st(2)", "fstp dword ptr [edi + 0xa8]",
               "fstp dword ptr [edi + 0xac]", "fstp dword ptr [edi + 0xb0]"))
check("the specular offset (+0xfc, +0x100) and the kicker (+0x164, +0x168) use the same formula: the second vector goes to +0xb8..+0xc0",
      has(0x88ACF9, 0x70, "movss xmm0, dword ptr [esi + 0xfc]", "addss xmm0, dword ptr [esi + 0xf4]", "movss xmm1, dword ptr [esi + 0x100]", "addss xmm1, dword ptr [esi + 0xf8]",
          "fstp dword ptr [edi + 0xb8]", "fstp dword ptr [edi + 0xc0]")
      and has(0x88AE7F, 0x30, "movss xmm1, dword ptr [esi + 0x164]", "mulss xmm1, dword ptr [0xbaba60]", "movss xmm0, dword ptr [esi + 0x168]", "mulss xmm0, dword ptr [0xba0c10]"))
check("the stage setters 0x889870 / 0x889a70 (+0x13c, +0x154 of the light-pass object) are fed from stage +0xa8 and +0xb8, 0x889760 (+0x124) from rig +0xe4 (sun/specular)",
      has(0x88AE01, 0x30, "fld dword ptr [edi + 0xa8]", "fld dword ptr [edi + 0xac]", "fld dword ptr [edi + 0xb0]", "call 0x889870")
      and has(0x88AE2B, 0x30, "fld dword ptr [edi + 0xb8]", "call 0x889a70")
      and has(0x88ADD7, 0x30, "fld dword ptr [esi + 0xe4]", "fld dword ptr [esi + 0xe8]", "call 0x889760")
      and has(0x889870, 0x8, "cmp dword ptr [ecx + 0x13c], 0") and has(0x889760, 0x8, "cmp dword ptr [ecx + 0x124], 0"))
check("0x88a3e0 calls 0x8944a0 with (rig + 0x5f8, stage + 0xa8)",
      in_order(0x88A646, 0x20, "lea edx, [edi + 0xa8]", "push edx", "mov edx, dword ptr [eax]", "add edx, 0x5f8", "push edx", "call 0x8944a0"))
check("0x8944a0: extinction = 1 - (1 - tone) x rate x 0.001 per channel, ls_constants = (rate2 x 0.001, intensity, focus, start distance) from +0x14, +0x18, +0x1c, +0x40; five setters in order",
      has(0x8944A0, 0xD0, "movss xmm2, dword ptr [0xba1648]", "movss xmm1, dword ptr [esi]", "subss xmm4, dword ptr [esi + 4]", "subss xmm5, dword ptr [esi + 8]", "subss xmm5, dword ptr [esi + 0xc]",
          "movss xmm5, dword ptr [esi + 0x14]", "movss xmm2, dword ptr [esi + 0x18]", "movss xmm2, dword ptr [esi + 0x1c]", "movss xmm2, dword ptr [esi + 0x40]")
      and in_order(0x8944A0, 0x1D0, "call 0x893f50", "call 0x894060", "call 0x894170", "call 0x894280", "call 0x894390"))
check("the handles of 0x89b970 are created in the order extinction, ls_constants, inscattering_color_to, _from, ls_light_dir; 0x89c0d0 places them at +0x25c, so 0x893f50 / 0x894060 / 0x894170 test +0x25c, +0x274, +0x28c",
      [cstr(a) for a in (0xC31DF4, 0xC31DD4, 0xC31DAC, 0xC31D84, 0xC31D64)] == ["lightscattering_extinction_per_metre", "lightscattering_ls_constants", "lightscattering_inscattering_color_to",
                                                                                "lightscattering_inscattering_color_from", "lightscattering_ls_light_dir"]
      and in_order(0x89B970, 0x180, "push 0xc31df4", "push 0xc31dd4", "push 0xc31dac", "push 0xc31d84", "push 0xc31d64")
      and has(0x89C170, 0x20, "lea ecx, [edi + 0x25c]", "call 0x89b970")
      and has(0x893F50, 0x8, "cmp dword ptr [ecx + 0x25c], 0") and has(0x894060, 0x8, "cmp dword ptr [ecx + 0x274], 0") and has(0x894170, 0x8, "cmp dword ptr [ecx + 0x28c], 0"))

import cxf  # noqa: E402

res = la.Ark(la.DATA + "/resident.ark")
blocks = {b["name"]: b for b in cxf.parse(res.read(0x26F00709))["blocks"]}
b = blocks.get("0x%08x" % crc("GlobalLight OutputDepth gl_light_scattering gl_shadow gl_sun_light gl_sky"))
regs = {c["name"]: c["register"] for c in b["ps"]["consts"]} if b else {}
check("the scattering + shadow + sun + sky combination reads lightscattering_* at c27..c30 (the sun direction of the pass is sslighting_light_dir c22)",
      regs.get("lightscattering_extinction_per_metre") == 27 and regs.get("lightscattering_ls_constants") == 28 and regs.get("lightscattering_inscattering_color_to") == 29
      and regs.get("lightscattering_inscattering_color_from") == 30 and regs.get("sslighting_light_dir") == 22)
rig = la.Ark(la.DATA + "/environments/levels/downtown.ark").get("lightrigs/midday/midday.params").decode("latin1")
check("downtown midday: sun rotation -0.3613 turns and elevation 0.4023, ATV_LS start 70 m, extinction rate 0.096, inscattering rate 3.5, intensity 2.33, focus 0.08",
      "rotation = -0.3612999" in rig and "elevation = 0.4022999" in rig and "'Start Distance' = 70.0" in rig and "'Extinction Rate' = 0.096" in rig and "'Inscattering Rate' = 3.5" in rig
      and "'Inscattering Intensity' = 2.3299999" in rig and "'Inscattering Focus' = 0.0799999" in rig)

# ------------------------------------------------------------------ 17. the vehicle compositor
import sxet as SX  # noqa: E402

cars = sorted({l.split("\t")[1].split("/")[2] for l in open(os.path.join(ROOT, "analysis/ark-names.tsv")) if l.split("\t")[1:2] and l.split("\t")[1].startswith("vehicles/bodies/") and l.count("/") >= 3})
found = []
for c in cars:
    h = hash_path(f"vehicles/bodies/{c}/{c}_bodypaint.textures")
    if h in res.entries:
        d = res.read(h)
        n, = struct.unpack_from("<I", d, 0x10)
        z, hh, ff, fmt, one, mips, w, hgt = struct.unpack_from("<8I", d, 0x28)
        nm = d[d.find(b"MN2C") + 12:].decode("latin1").lower()
        found.append((n, fmt, w, hgt, nm == c.lower()))
check("47 of the vehicle folders have <car>_bodypaint.textures (a name missing from ark-names.tsv): one DXT1 1024 x 2048 image, named after the car",
      len(found) == 47 and all(f == (1, 33, 1024, 2048, True) for f in found), (len(found), sorted(set(found))[:3]))
st = res.read(hash_path("vehicles/compositing/stickers.textures"))
names = [x.decode() for x in st[st.find(b"MN2C"):].split(b"\0") if False] or []
tail = st[st.find(b"MN2C") + 4:]
stick, p = [], 0
while p + 8 <= len(tail):
    ln = struct.unpack_from("<I", tail, p + 4)[0]
    stick.append(tail[p + 8:p + 8 + ln].decode("latin1"))
    p += 8 + ln
fmts = {}
for k in range(struct.unpack_from("<I", st, 0x10)[0]):
    e = struct.unpack_from("<8I", st, 0x28 + 0x40 * k)
    fmts.setdefault((e[3], e[6]), []).append(stick[k])
check("stickers.textures names its 69 images: Badge_1..7, Decal_01..51, Number_0..9, Placeholder; the ten digits are the 128 x 128 ones (A8R8G8B8), the other 59 are 256 x 256",
      len(stick) == 69 and stick[:7] == [f"Badge_{i}" for i in range(1, 8)] and all(f"Decal_{i:02d}" in stick for i in range(1, 52)) and "Placeholder" in stick
      and sorted(fmts.get((2, 128), [])) == sorted(f"Number_{i}" for i in range(10)) and len(fmts.get((2, 256), [])) == 59)
check("the exe renders the livery into a 0x400 x 0x800 A8R8G8B8 target (0x4225e0 builds format 0x15; 0x41ed40 asks for 0x400 x 0x800 and 0x80 x 0x80) with the alpha blend SRCALPHA / INVSRCALPHA",
      has(0x4225E0, 0x60, "mov dword ptr [esp + 0x14], 0x15") and has(0x41ED40, 0x70, "push 0x800", "push 0x400", "mov dword ptr [esp + 0x18], 0x400", "mov dword ptr [esp + 0x1c], 0x800", "mov dword ptr [esp + 0x20], 0x15")
      and in_order(0xA1F146, 0x120, "call 0x50a2b0") and has(0xA1F180, 0x60, "push 6", "push 5"))
check("the number plate (0x41f990): one digit at x 0 with half width, two digits at x = -0.5 and 0.5 (0xd01c9c = -0.5, 0xd01c84 = 0.5, widths 0.5, heights 1.0)",
      f32(0xD01C74) == 0.5 and f32(0xD01C7C) == 1.0 and f32(0xD01C9C) == -0.5 and f32(0xD01CA4) == 0.5 and f32(0xD01CAC) == 1.0 and f32(0xD01C84) == 0.5 and f32(0xD01C8C) == 0.5 and f32(0xD01C94) == 1.0)
gci = res.read(hash_path("vehicles/compositing/gamecompositinginfo.params")).decode("latin1")
i = gci.find("/Musclecar_12/StickerSlots/Slot_00:")
check("GameCompositingInfo: 49 cars x 32 slots; Musclecar_12 slot 0 is the number at (-0.2015625, 0.390625), 180 degrees, size 0.1",
      gci.count("/StickerSlots/Slot_") == 49 * 32 and i > 0 and "Achievement = Number;" in gci[i:i + 400] and "'Position X' = -0.2015625" in gci[i:i + 400] and "'Rotation (in degrees)' = 180.0" in gci[i:i + 500])

# ------------------------------------------------------------------ 18. the reflection map
check("reflection tweaks: draw distance near 100 / far 400 m, camera offset 2.5 m, near clip 0.45, sun sprite at 1500 m, far clip 10000",
      f32(0xD3772C) == 100.0 and f32(0xD37734) == 400.0 and f32(0xD376E4) == 2.5 and abs(f32(0xD376DC) - 0.45) < 1e-6 and f32(0xC15828) == 1500.0 and f32(0xBA2914) == 10000.0)
check("0x7a2ed0 draws the environment (0x810fb0), the sky (0x810a60) and the sun (0x810bf0); the sprites blend SRCALPHA / INVSRCALPHA with separate alpha ONE / ONE / ADD (0x50a2b0, 0x50a320)",
      has(0x7A3321, 0x40, "push 1", "push 6", "push 5", "call 0x50a2b0", "push 2", "call 0x50a320") and has(0x7A32C5, 0x20, "call 0x810fb0") and has(0x7A3315, 0x10, "call 0x810a60"))
check("0x7a2550 stores the basis rows (c103..c105) as the transposed 3 x 3 of the car matrix: row 0 = (m00, m10, m20)",
      has(0x7A2574, 0x28, "fld dword ptr [eax]", "movss xmm3, dword ptr [eax + 0x10]"))
check("the sun sprite: elevation [+0x24] x pi/2 and rotation [+0x28] x 2 pi of the ReflectionMap/Sun group, scale at +0x2c",
      has(0x7A33CD, 0x20, "movss xmm0, dword ptr [eax + 0x24]", "movss xmm1, dword ptr [eax + 0x28]", "mulss xmm0, dword ptr [0xbaba60]", "mulss xmm1, dword ptr [0xba0c10]"))
down = la.Ark(la.DATA + "/environments/levels/downtown.ark")
import r0108  # noqa: E402

env = down.get("reflectionmap/environments/environment_a.model")
sky = down.get("reflectionmap/skydomes/skydome_midday.model")
sun = down.get("reflectionmap/sunlights/sunlight.model")
re_, rs_, ru_ = r0108.parse(env), r0108.parse(sky), r0108.parse(sun)
check("the downtown archive holds the reflection models (names new to ark-names.tsv): environment_A 578 nodes / 10 buffers, skydome_midday 2 nodes, sunlight 1 node",
      (len(re_["nodes"]), len(re_["buffers"])) == (578, 10) and len(rs_["nodes"]) == 2 and len(ru_["nodes"]) == 1)


def ps_consts(path):
    out = {}
    for blk in cxf.parse(down.get(path))["blocks"]:
        for st_ in ("vs", "ps"):
            for c in blk[st_]["consts"]:
                out[(st_, c["name"])] = c["register"]
    return out


envc, skyc, sunc = ps_consts("reflectionmap/environments/environment_a.fxc"), ps_consts("reflectionmap/skydomes/skydome_midday.fxc"), ps_consts("reflectionmap/sunlights/sunlight.fxc")
check("reflection shaders: the environment vertex shader reads ReflectionMap_FarClipAndXMultiplier at c68 and its pixel shader ReflectionMap_NearClip at c101; the sky ReflectionMap_XMultiplier c68 and the skydome contribution c100",
      envc.get(("vs", "ReflectionMap_FarClipAndXMultiplier")) == 68 and envc.get(("ps", "ReflectionMap_NearClip")) == 101 and skyc.get(("vs", "ReflectionMap_XMultiplier")) == 68
      and skyc.get(("ps", "ReflectionMap_ReflectionMapEmissiveContrib")) == 100)
check("the sun sprite pixel shader writes the sun colour (ReflectionMapLight_LightDiffuse c100) with alpha = texture alpha x emissive x ReflectionMapEmissiveContrib c101",
      sunc.get(("ps", "ReflectionMapLight_LightDiffuse")) == 100 and sunc.get(("ps", "ReflectionMap_ReflectionMapEmissiveContrib")) == 101 and sunc.get(("ps", "Emissive_Alpha_0_emissive")) == 104)
check("the contribution vector is (sun rig +0x64c, lights +0x644, skydome +0x648, environment +0x640) and sslighting_reflectionConstants is (sigmoid offset +0x468, emissive scale +0x63c, render vehicle paint +0x46c)",
      has(0x7A3699, 0x2c, "add eax, 0x63c", "movss xmm0, dword ptr [eax + 0x10]", "movss xmm1, dword ptr [eax + 8]", "movss xmm2, dword ptr [eax + 0xc]", "movss xmm3, dword ptr [eax + 4]")
      and has(0x88AFE1, 0x16, "fld dword ptr [esi + 0x468]", "movss xmm0, dword ptr [esi + 0x46c]", "movss xmm1, dword ptr [esi + 0x63c]"))
car = os.path.join(ROOT, "scratchpad/P5e/car_f7748979_e505a7b4.ps")
if os.path.exists(car):
    import d3d9dis as D

    t = "\n".join(D.disasm(open(car, "rb").read())[0])
    check("the car pixel shader multiplies the map by 1 + alpha x c63.y: mad r0.w, r0.w, c63.y, r3.x then mul r0.xyz, r0, r0.w",
          "mad r0.w, r0.wwww, c63.yyyy, r3.xxxx" in t and "mul_pp r0.xyz, r0, r0.wwww" in t)

# ------------------------------------------------------------------ 19. the PostProcessDatabase state machine
pairs = []
lines = dis(0xB6B9A6, 0x200)
for k, ln in enumerate(lines[:-1]):
    if ln.startswith("push 0x") and lines[k + 1].startswith("mov ecx, 0xd6f"):
        pairs.append((cstr(int(ln.split()[1], 16)), (int(lines[k + 1].split()[-1], 16) - 0xD6FCB8) // 0x4C))
check("the static initialisers name the slots of the state table at 0xd6fcb8 (0x4c bytes each): Crash 0, Hud Message 1, Area Of Effect 2, Powerplay Button Active 3, Respot 4, High_Speed 5, Jump 6, Start Grid 7, Race Finished 8, ...",
      pairs[:9] == [("Crash", 0), ("Hud Message", 1), ("Area Of Effect", 2), ("Powerplay Button Active", 3), ("Respot", 4), ("High_Speed", 5), ("Jump", 6), ("Start Grid", 7), ("Race Finished", 8)], pairs[:9])
check("the state record has Fade In / Fade Out / Wait In / Wait Out at +0x408 / +0x40c / +0x410 / +0x414, the timer at +0x424 and the phase at +0x428 per view (stride 0xc)",
      has(0x54DA10, 0x40, "mov edx, dword ptr [ecx + eax*4 + 0x428]", "comiss xmm0, dword ptr [ecx + 0x410]", "movss xmm1, dword ptr [ecx + 0x408]"))
check("0x4a8550 writes the target weights at [0x111 + slot] x 4: Start Grid (slot 7) at +0x460, Jump (6) at +0x45c, Race Finished (8) at +0x464, Results Screen (16) at +0x484",
      has(0x4A8550, 0x700, "movss dword ptr [esi + 0x460], xmm0", "movss dword ptr [esi + 0x464], xmm0", "movss dword ptr [esi + 0x45c], xmm0", "movss dword ptr [esi + 0x484], xmm1"))
ppdb = res.read(hash_path("postprocessdatabase/postprocessdatabase.params")).decode("latin1")
sg = ppdb[ppdb.find("/PostProcessDatabase/Start Grid:"):][:900]
check("Start Grid: fade in 0, fade out 1.078125 s, overwrites tone mapping, bloom, colour cube and motion blur only",
      "'b; Fade In Time' = 0.0" in sg and "'c; Fade Out Time' = 1.078125" in sg and "'d; Overwrite Tone Mapping Configuration' = true" in sg and "'e; Overwrite Bloom Configuration' = true" in sg
      and "'e; Overwrite Color Cube Configuration' = true" in sg and "'g; Overwrite Motion Blur Configuration' = true" in sg and "'f; Overwrite DOF Configuration' = false" in sg)

# ------------------------------------------------------------------ the Rust side
env_ = dict(os.environ, SS_GAME_DIR=GAME)
ss = os.path.join(ROOT, "ss")
for args, label in ((["test", "--release", "-q", "-p", "ss-sandbox", "--lib"], "ss-sandbox library tests (rig, livery, envmap, post)"),
                    (["test", "--release", "-q", "-p", "ss-sandbox", "--test", "lighting", "--test", "livery"], "ss-sandbox data tests (sun vector, scattering registers, livery)"),
                    (["test", "--release", "-q", "-p", "ss-scene", "--lib"], "ss-scene tests (passes, states)"),
                    (["check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-scene", "-p", "ss-sandbox"], "wasm32 builds")):
    r = subprocess.run(["nice", "cargo", *args], cwd=ss, env=env_, capture_output=True, text=True)
    check(label, r.returncode == 0, (r.stdout + r.stderr).strip().splitlines()[-1:] if r.returncode else "")
src = "".join(open(os.path.join(ss, f)).read() for f in ("ss-sandbox/src/livery.rs", "ss-sandbox/src/envmap.rs", "ss-sandbox/src/post.rs", "ss-scene/src/state.rs"))
check("no unsafe in the files of this task", "unsafe" not in src.replace("#![forbid(unsafe_code)]", ""))
done()
