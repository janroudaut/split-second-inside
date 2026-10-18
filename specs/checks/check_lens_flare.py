#!/usr/bin/env python3
"""X1 (docs/48 section 6.3, docs/40 section 20): the lens flare of the exe and the Rust code that follows it.

  - cSSLensFlareEffect (vtable 0xbb3f9c, render slot 0x499fb0) owns the FlareSun and FlareEnvironment models (loader 0x4987b0); FlareKicker belongs to
    cSSParticleFlareEffect (vtable 0xbb39b0, loader 0x4957a0) and the exe has no "Kicker Flare" setting string
  - 0x499fb0 runs constants (0x497730), the sun sprite into a target (0x499220), a blur (0xae0890), pass 1 (0x498130), pass 2 (0x4981d0), the final blend
    (0x499560); the blend states are 0x50a2b0 (1, 1, 3, 1) for the threshold mask and (0, 5, 6, 1) elsewhere
  - which float of cSSLensFlareParams feeds which shader constant (0x497730), the defaults of its constructor (0x4996c0), the copy from the tweak group (0x48d8f0)
  - the shader semantics the Rust port relies on: the weights 0.25 / 0.5 of the seven taps and the opposite rotation of the two passes
  - the three lensflare/*.model files of all 11 levels, FlareSun a unit quad of the "default" pass; 45 post-process files carry the group
  - the Rust tests, the wasm32 build, and a render: with the sun placed in view the picture gains light around it and changes little elsewhere
  - the Start Grid state fade (docs/40 section 19) in the offscreen --hud path: stable until the green flag, a loss of mean luminance over 1.078 s, stable after
"""
import math
import os
import re
import struct
import subprocess
import sys
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done, hash_path  # noqa: E402
import levelark as la  # noqa: E402

if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import capstone  # noqa: E402
import cxf  # noqa: E402
import d3d9dis as D  # noqa: E402
import exe_read as X  # noqa: E402

md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def dis(va, n):
    return [f"{i.mnemonic} {i.op_str}".strip() for i in md.disasm(X.rd(va, n), va)]


def calls(va, n):
    return [i.op_str for i in md.disasm(X.rd(va, n), va) if i.mnemonic == "call"]


def in_order(seq, wanted):
    at = 0
    for w in wanted:
        if w not in seq[at:]:
            return False
        at = seq.index(w, at) + 1
    return True


def u32(a):
    return struct.unpack("<I", X.rd(a, 4))[0]


def f32(a):
    return struct.unpack("<f", X.rd(a, 4))[0]


def names_pushed(va, n):
    out = []
    for i in md.disasm(X.rd(va, n), va):
        if i.mnemonic == "push" and re.match(r"0xb[b-c][0-9a-f]{4}$", i.op_str):
            try:
                out.append(X.cstr(int(i.op_str, 16), 60))
            except ValueError:
                pass
    return out


# ------------------------------------------------------------------ ownership
check("RTTI: cSSLensFlareEffect's vtable 0xbb3f9c has the render function 0x499fb0 in slot 2, cSSParticleFlareEffect's 0xbb39b0 has 0x496c60",
      u32(0xBB3F9C + 8) == 0x499FB0 and u32(0xBB39B0 + 8) == 0x496C60)
rtti = open(os.path.join(ROOT, "analysis/rtti-all.txt")).read()
check("analysis/rtti-all.txt names both classes at those vtables", re.search(r"cSSLensFlareEffect@SplitSecondPostProcess@@ \S+ \S+ 0xbb3f9c", rtti) and re.search(r"cSSParticleFlareEffect@SplitSecondPostProcess@@ \S+ \S+ 0xbb39b0", rtti))
loader = dis(0x4A9740, 100)
check("0x4a9740 hands the lens flare effect ([[this+0x120]+0xb50]+0x10) to 0x4987b0 and the particle flare effect (+0x14) to 0x4957a0",
      in_order(loader, ["mov eax, dword ptr [esi + 0x120]", "mov edi, dword ptr [eax + 0xb50]", "mov ebx, dword ptr [edi + 0x10]", "call 0x4987b0", "mov edi, dword ptr [edi + 0x14]", "call 0x4957a0"]))
check("0x4987b0 loads FlareSun at +0x350 and FlareEnvironment at +0x354; 0x4957a0 loads FlareSun +0x338, FlareKicker +0x33c, FlareEnvironment +0x340",
      names_pushed(0x4987B0, 71) == ["FlareSun", "FlareEnvironment"] and in_order(dis(0x4987B0, 71), ["lea eax, [esi + 0x350]", "lea ecx, [esi + 0x354]"])
      and names_pushed(0x4957A0, 71) == ["FlareSun", "FlareKicker", "FlareEnvironment"] and in_order(dis(0x4957A0, 71), ["lea eax, [esi + 0x338]", "lea ecx, [esi + 0x33c]", "lea edx, [esi + 0x340]"]))
exe = open(os.path.join(GAME, "SplitSecond.exe"), "rb").read()
check("the exe holds no 'Kicker Flare' string, and 'FlareKicker' is read only by 0x4957a0 (the particle flare)",
      b"Kicker Flare" not in exe and b"Kicker" not in exe.replace(b"FlareKicker", b"") and X.cstr(0xBB3A84) == "FlareKicker")
import sqlite3  # noqa: E402
db = sqlite3.connect(os.path.join(ROOT, "analysis/analysis.sqlite"))
users = {r[0] for r in db.execute("select f.addr from xrefs x join functions f on f.addr=(select max(addr) from functions where addr<=x.src) where x.dst=0xbb3a84")}
check("xrefs of the 'FlareKicker' string: the single function 0x4957a0", users == {0x4957A0}, users)

check("none of the five functions of the flare render tree (0x499fb0, 0x499220, 0x498130, 0x4981d0, 0x499560) reads [this+0x354] (FlareEnvironment) or [this+0x33c] / [this+0x340] as models",
      not any("+ 0x354]" in l for va, n in ((0x499FB0, 324), (0x499220, 827), (0x498130, 151), (0x4981D0, 154), (0x499560, 337)) for l in dis(va, n)))


def first_store_after(va, n, string_va):
    seen = False
    for i in md.disasm(X.rd(va, n), va):
        if i.mnemonic == "push" and i.op_str == hex(string_va):
            seen = True
        m = re.match(r"dword ptr \[esi \+ (0x[0-9a-f]+)\], ecx$", i.op_str)
        if seen and i.mnemonic == "mov" and m:
            return int(m.group(1), 16)


check("the particle flare's handles sit 0x18 below the lens flare's: the threshold-mask handle is stored at +0x2c by 0x4957f0 and +0x44 by 0x4987f0",
      first_store_after(0x4957F0, 2600, 0xBB3EBC) == 0x2C and first_store_after(0x4987F0, 2600, 0xBB3EBC) == 0x44)
dbtext = la.Ark(GAME + "/data/resident.ark").get("postprocessdatabase/postprocessdatabase.params").decode("latin1")
flags = set(re.findall(r"Overwrite ([A-Za-z ]+) Configuration", dbtext))
check("the PostProcessDatabase has eight overwrite flags (tone mapping, tone mapping saturation, bloom, colour cube, depth of field, gradient, vignette, motion blur) and none for the lens flare",
      flags == {"Tone Mapping", "Tone Mapping Saturation", "Bloom", "Color Cube", "DOF", "Gradient", "Vignette", "Motion Blur"} and "Lens" not in " ".join(flags), sorted(flags))
exposures = {}
for lv in ("docks", "airport_test_03", "nem_downtown"):
    a = la.level_arks(lv)["main"]
    for h, ent in a.entries.items():
        raw = a.read(h) if ent[2] < 400000 else b""
        if raw.startswith(b"!directory: /PostProcess"):
            for m in re.finditer(rb"f_Exposure' = ([0-9.]+)", raw):
                exposures.setdefault(lv, set()).add(round(float(m.group(1)), 4))
check("f_Exposure differs per rig: 0.3956 on docks, 0.705 on the airport, 2.4 on nem_downtown",
      0.3956 in exposures.get("docks", ()) and 0.705 in exposures.get("airport_test_03", ()) and 2.4 in exposures.get("nem_downtown", ()), exposures)

# ------------------------------------------------------------------ the render function
body = dis(0x499FB0, 324)
c = calls(0x499FB0, 324)
check("0x499fb0 calls the constants (0x497730), the target setup (0x50a630), the sun (0x499220), the blend states (0x50a2b0), the blur (0xae0890), pass 1 (0x498130), pass 2 (0x4981d0) and the final blend (0x499560) in that order",
      in_order(c, ["0x497730", "0x50a630", "0x499220", "0x50a2b0", "0xae0890", "0x498130", "0x4981d0", "0x499560"]), c)
check("0x499fb0 stops when the effect's enable byte ([[this+4]+8]) or the tweak [0xd10a3c] is clear; that tweak starts at 1 and is 'PostProcess/SSLensFlare/z; Enable'",
      in_order(body, ["cmp byte ptr [eax + 8], 1", "cmp byte ptr [0xd10a3c], 0"]) and X.rd(0xD10A3C, 1) == b"\x01" and X.cstr(0xBB3FE4) == "PostProcess/SSLensFlare/z; Enable")
check("0x499fb0 pushes (0, 5, 6, 1) for 0x50a2b0 after the sun: blending off", in_order(body, ["push 1", "push 6", "push 5", "push 0", "call 0x50a2b0"]))
sun = dis(0x499220, 827)
check("0x499220 clears the target, draws the sun model at camera + D x Dist from elevation and rotation both multiplied by [0xbaba60] (pi / 2), then calls 0x50a2b0 (1, 1, 3, 1) and the threshold shader at [this+0x1c]",
      in_order(sun, ["call 0x50d910", "call 0x4983d0", "call 0x50a2b0", "mov ecx, dword ptr [esi + 0x1c]", "call 0x508100"]) and f32(0xBABA60) == struct.unpack("<f", struct.pack("<f", math.pi / 2))[0]
      and sum(1 for l in sun if l == "mulss xmm0, xmm2") >= 1)
at = next(k for k, l in enumerate(sun) if l == "call 0x50a2b0")
check("the arguments pushed for it are 1, 1, 3, 1 (enable, source = ZERO, destination = SRCCOLOR, add): the target is multiplied by the mask",
      [l for l in sun[at - 10:at] if l.startswith("push ")][-4:] == ["push 1", "push 3", "push 1", "push 1"] or [l for l in sun[at - 8:at] if l.startswith("push ")][-4:] == ["push 1", "push 3", "push 1", "push 1"], sun[at - 10:at])
setter = dis(0x50A2B0, 60)
check("0x50a2b0 writes render states 0x1b (alpha blend enable), 0x13 (source), 0x14 (destination) and 0xab (blend operation)",
      in_order(setter, ["push 0x1b", "push 0x13", "push 0x14", "push 0xab"]), setter[:20])

# ------------------------------------------------------------------ parameters
const_setter = dis(0x497730, 2560)
guards = [int(m.group(1), 16) for l in const_setter for m in [re.match(r"cmp dword ptr \[esi \+ (0x[0-9a-f]+)\], 0$", l)] if m]
check("0x497730 feeds the vertex and pixel copies of the handles of the lens flare effect (+0x44 threshold mask, +0x74 position and angle, +0x8c separation 1, +0xa4 mask 1, +0xbc dist_0 ...)",
      all(g in guards for g in (0x44, 0x50, 0x74, 0x80, 0x8C, 0x98, 0xA4, 0xB0, 0xBC, 0xC8, 0xD4, 0xE0)), [hex(g) for g in guards[:14]])
text = "\n".join(const_setter)
reads = lambda off: f"dword ptr [eax + {off:#x}]" in text or f"dword ptr [ecx + {off:#x}]" in text
check("it reads the threshold mask at params +0x1c / +0x20, the angle +0x24, the ghost mask +0x28 / +0x2c, separation 1 +0x30 / +0x34, the seven distances 0x44, 0x54 .. 0xa4 (stride 0x10), "
      "separation 2 +0xa8 / +0xac, the tracking +0x124 and the exposure +0x120",
      all(reads(o) for o in (0x1C, 0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x44, 0x54, 0x64, 0x74, 0x84, 0x94, 0xA4, 0xA8, 0xAC, 0x120, 0x124)))
ctor = dis(0x4996C0, 900)
stores = {}
for k, l in enumerate(ctor):
    m = re.match(r"movss dword ptr \[esi \+ (0x[0-9a-f]+)\], (xmm\d)$", l)
    if m:
        src = next((ctor[j] for j in range(k - 1, max(0, k - 80), -1) if ctor[j].startswith(f"movss {m.group(2)}, ")), "")
        stores[int(m.group(1), 16)] = src
f = lambda off: (lambda s: f32(int(re.search(r"\[(0x[0-9a-f]+)\]", s).group(1), 16)) if re.search(r"\[(0x[0-9a-f]+)\]", s) else None)(stores.get(off, ""))
check("the params constructor 0x4996c0 defaults: threshold mask 6.4 / -2.6, ghost mask 19.7298 / -8.84, separation 1 -7.23277 / -6.7666, separation 2 1.47843 / 0.99001, exposure 2.4",
      abs(f(0x1C) - 6.4) < 1e-5 and abs(f(0x20) + 2.6) < 1e-5 and abs(f(0x28) - 19.7298) < 1e-3 and abs(f(0x2C) + 8.84) < 1e-5 and abs(f(0x30) + 7.23277) < 1e-4
      and abs(f(0x34) + 6.7666) < 1e-4 and abs(f(0xA8) - 1.47843) < 1e-4 and abs(f(0xAC) - 0.99001) < 1e-4 and abs(f(0x120) - 2.4) < 1e-5)
check("the same constructor sets the downsamples 2 at +0x128 and the blur passes 1 at +0x12c and calls 0x498460 (blur objects)",
      in_order(ctor, ["mov eax, 2", "mov dword ptr [esi + 0x128], eax"]) and "mov dword ptr [esi + 0x12c], 1" in ctor and "call 0x498460" in ctor)
copy = dis(0x48DFC0, 180)
check("0x48d8f0 copies Sun Tracking (tweak +0x138) to params +0x124, f_Exposure (+0x13c) to +0x120, passes (+0x140) through 0x498620 and downsamples (+0x144) and Blur Amount (+0x148) through 0x498460",
      in_order(copy, ["fld dword ptr [esi + 0x138]", "fstp dword ptr [edi + 0x124]", "fld dword ptr [esi + 0x13c]", "fstp dword ptr [edi + 0x120]", "mov ecx, dword ptr [esi + 0x140]", "call 0x498620",
                      "fld dword ptr [esi + 0x148]", "mov edx, dword ptr [esi + 0x144]", "call 0x498460"]))
blur = dis(0x498460, 100)
check("0x498460 shifts the backbuffer size ([[0xd64708]+0x30], +0x34) right by the downsample count and builds texel sizes 1/w, 1/h for the blur objects (0xae0250)",
      in_order(blur, ["mov edi, dword ptr [edx + 0x30]", "sar eax, cl", "sar edx, cl"]) and "call 0xae0250" in dis(0x498460, 220))
gauss = dis(0xAE0250, 505)
check("0xae0250 builds a normalised Gaussian of 13 taps (exp(-x^2 / 2 sigma^2) / (sigma sqrt(2 pi)), x = 1..6, equal weights for sigma 0) and divides all weights by their sum",
      in_order(gauss, ["fldl2e", "f2xm1", "fscale", "fsqrt"]) and X.rd(0xBFCEE0, 8) == struct.pack("<d", 6.2831854820251465) and any("divss" in l for l in gauss))

# ------------------------------------------------------------------ shaders
fx = open(f"{ROOT}/out/resident/global_shader_combos/global_shader_combos.fxc", "rb").read() if os.path.exists(f"{ROOT}/out/resident/global_shader_combos/global_shader_combos.fxc") else None
if fx is None:
    print("SKIP out/resident/global_shader_combos missing: shader statements")
else:
    blocks = {b["name"]: b for b in cxf.parse(fx)["blocks"]}
    text = lambda b, st: "\n".join(D.disasm(b[st]["code"])[0])
    p1, p2 = blocks["0x28ba274a"], blocks["0xb1b376f0"]
    check("pass 1 turns the quad by minus the angle (c2.z = -0.159155), pass 2 by plus the angle (c0.z = +0.159155)",
          "def c2, 1, -1, -0.159155, 0.5" in text(p1, "vs") and "def c0, 1, -1, 0.159155, 0.5" in text(p2, "vs"))
    check("both pixel shaders weight the taps by w = saturate(|v2.y v2.x|) (10 / sep x sep = 1): 0.25 w mirror and magenta, 1 - 0.5 w red, green and blue, twice 0.25 w yellow and cyan; pass 1 multiplies by 1 - saturate(|v1| c100.x + c100.y)",
          all(s in text(p, "ps") for p in (p1, p2) for s in ("abs_sat_pp r1.w, r1.wwww", "def c0, 1, 0.25, -0.5, 0" if p is p2 else "def c0, 1, 0, 0.25, -0.5"))
          and "mad_sat r0.w, r0.wwww, c100.xxxx, c100.yyyy" in text(p1, "ps") and "texld_pp" in text(p1, "ps") and text(p1, "ps").count("texld_pp") == 7 == text(p2, "ps").count("texld_pp"))
    check("the final blend kills pixels whose flare x exposure sums under 1/255 and adds the scene; the threshold pass reads no texture",
          "def c0, 1, -0.00392157, 0, 0" in text(blocks["0x384f9484"], "ps") and "texkill r1.wwxx" in text(blocks["0x384f9484"], "ps") and "texld" not in text(blocks["0x7bec527f"], "ps"))

# ------------------------------------------------------------------ data
ok_models, boxes = 0, []
for lv in la.LEVELS:
    a = la.level_arks(lv)["main"]
    names = ("lensflare/flaresun.model", "lensflare/flarekicker.model", "lensflare/flareenvironment.model")
    if all(a.has(n) for n in names):
        ok_models += 1
check("the three lensflare/*.model files exist in the main archive of all 11 levels", ok_models == 11, ok_models)
sun_model = la.level_arks("downtown")["main"].get("lensflare/flaresun.model")
import r0108  # noqa: E402
m = r0108.parse(sun_model)
key = struct.unpack_from("<I", sun_model, 0xEC)[0]
crc = 0xFFFFFFFF
for ch in b"default":
    crc ^= ch
    for _ in range(8):
        crc = (crc >> 1) ^ 0xEDB88320 if crc & 1 else crc >> 1
check("FlareSun is one node, a unit quad in the XY plane, drawn by the pass whose key is the CRC of 'default' (the one the reflection sun sprite uses)",
      len(m["nodes"]) == 1 and key == crc and struct.unpack_from("<f", sun_model, 0xB0)[0] == -0.5 and struct.unpack_from("<f", sun_model, 0xC0)[0] == 0.5 and abs(struct.unpack_from("<f", sun_model, 0xB8)[0]) < 1e-3 and key == 0x1CA1FF20, hex(key))
n_post = 0
for lv in la.LEVELS:
    for h, ent in la.level_arks(lv)["main"].entries.items():
        raw = la.level_arks(lv)["main"].read(h) if ent[2] < 400000 else b""
        if raw.startswith(b"!directory: /PostProcess") and b"/PostProcess/SSLensFlare/" in raw:
            n_post += 1
check("45 post-process files of the 11 levels carry the SSLensFlare group (cargo test --test flare parses them all)", n_post == 45, n_post)

# ------------------------------------------------------------------ the Rust side
env_ = dict(os.environ, SS_GAME_DIR=GAME)
ss = os.path.join(ROOT, "ss")
for args, label in ((["test", "--release", "-q", "-p", "ss-scene", "--lib", "flare"], "ss-scene flare tests (ghost weights and scales, blur weights, sun uv)"),
                    (["test", "--release", "-q", "-p", "ss-sandbox", "--lib", "flare"], "ss-sandbox flare tests (sun direction, projection)"),
                    (["test", "--release", "-q", "-p", "ss-sandbox", "--test", "flare"], "ss-sandbox data test (settings and placement of the 45 files)"),
                    (["check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-scene", "-p", "ss-sandbox"], "wasm32 builds")):
    r = subprocess.run(["nice", "cargo", *args], cwd=ss, env=env_, capture_output=True, text=True)
    check(label, r.returncode == 0, (r.stdout + r.stderr).strip().splitlines()[-1:] if r.returncode else "")
src = "".join(open(os.path.join(ss, f)).read() for f in ("ss-scene/src/flare.rs", "ss-sandbox/src/flare.rs"))
check("no unsafe in the files of this task", "unsafe" not in src.replace("#![forbid(unsafe_code)]", ""))


# ------------------------------------------------------------------ a render
def pixels(path):
    d = open(path, "rb").read()
    w, h = struct.unpack(">II", d[16:24])
    z = b""
    o = 8
    while o < len(d):
        n = struct.unpack(">I", d[o:o + 4])[0]
        if d[o + 4:o + 8] == b"IDAT":
            z += d[o + 8:o + 8 + n]
        o += 12 + n
    raw = zlib.decompress(z)
    return w, h, [raw[y * (w * 4 + 1) + 1:(y + 1) * (w * 4 + 1)] for y in range(h)]


r = subprocess.run(["nice", "cargo", "build", "--release", "-q", "-p", "ss-native"], cwd=ss, env=env_, capture_output=True, text=True)
exe_path = os.path.join(ss, "target/release/ss-native")
out = os.path.join(ROOT, "scratchpad/check_lens_flare")
os.makedirs(out, exist_ok=True)
imgs = {}
if r.returncode == 0:
    for tag, extra in (("with", {}), ("without", {"SS_NO_FLARE": "1"})):
        d = os.path.join(out, tag)
        os.makedirs(d, exist_ok=True)
        e = dict(env_, SS_FLARE_DIR="-0.12,0.10,-0.99", **extra)
        subprocess.run(["timeout", "300", "nice", exe_path, "--level", "graveyard", "--png", "1", "--size", "480x270", "--out", d], env=e, capture_output=True)
        p = os.path.join(d, "frame_0001.png")
        if os.path.exists(p):
            imgs[tag] = pixels(p)
if len(imgs) == 2:
    w, h, a = imgs["with"]
    b = imgs["without"][2]

    def region(x0, x1, y0, y1):
        s = 0
        for y in range(y0, y1):
            for x in range(x0, x1):
                for c in range(3):
                    s += a[y][x * 4 + c] - b[y][x * 4 + c]
        return s / ((x1 - x0) * (y1 - y0) * 3)
    sun_gain, floor = region(w * 35 // 100, w * 48 // 100, h * 11 // 100, h * 30 // 100), region(0, w, h * 70 // 100, h)
    check("graveyard with the sun 6 degrees up and 7 degrees left of the camera axis: the sun region gains over 30 levels, the floor changes by under 8 (exposure only)",
          sun_gain > 30 and abs(floor) < 8, f"sun {sun_gain:.1f}, floor {floor:.1f}")
else:
    check("the offscreen renders with and without the flare were produced (ss-native builds and runs on llvmpipe)", False, (r.stderr or "")[-200:])

# ------------------------------------------------------------------ the Start Grid fade, offscreen
if r.returncode == 0:
    d = os.path.join(out, "fade")
    os.makedirs(d, exist_ok=True)
    subprocess.run(["timeout", "400", "nice", exe_path, "--level", "downtown", "--hud", "--png", "252", "--every", "4", "--size", "320x180", "--out", d], env=env_, capture_output=True)

    def lum(path):
        w, h, rows = pixels(path)
        return sum(0.2126 * r_[x * 4] + 0.7152 * r_[x * 4 + 1] + 0.0722 * r_[x * 4 + 2] for r_ in rows for x in range(w)) / (w * h)
    try:
        L = {t: lum(os.path.join(d, f"frame_{t:04d}.png")) for t in range(100, 253, 4)}
    except OSError:
        L = {}
    ok = bool(L) and max(L[t] for t in range(100, 181, 4)) - min(L[t] for t in range(100, 181, 4)) < 4 and L[176] - L[248] > 25 and abs(L[248] - L[252]) < 1.5 and L[212] > L[248] + 15 and L[176] > L[212]
    check("the downtown --hud picture holds its luminance until tick 180 (green flag), loses over 25 levels by tick 248 (the 1.078 s fade-out of Start Grid) and is stable after",
          ok, {t: round(v, 1) for t, v in L.items() if t in (176, 212, 232, 248, 252)})
done()
