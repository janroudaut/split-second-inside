"""SPEC render-1: projection construction and post-process chain (tone mapper) as measured in the exe and the shaders.

  - view extents: fov (radians) -> W = 2*tan(fov/2)*16/9 (aspect cancels), H = W/aspect   (code 0x4513e0 -> 0x50b180 layout)
  - projection matrix 0x50aaf0: diag(2/W, 2/H, zf/(zf-zn)), m[2][3] = 1, m[3][2] = -zn*zf/(zf-zn), m[3][3] = 0 (D3D left-handed)
  - the two .fxc containers hold exactly 2 * (header count) SM3 bytecodes
  - every SSToneMapper / SSFilmicToneMapper / SSBloomAdd / Log/ExpLuminance shader equals its closed form (interpreted)
"""
import math
import os
import random
import struct
import sys
import json
import capstone
from common import GAME, ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
import d3d9dis as D  # noqa: E402
import sm3sim as S  # noqa: E402

exe = open(GAME + "/SplitSecond.exe", "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def dis(va, n):
    return [(i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[va - 0x400000:va - 0x400000 + n], va)]


def f32(va):
    return struct.unpack_from("<f", exe, va - 0xB9B000 + 0x79B000)[0]


# --- projection -------------------------------------------------------------------------------------------------
check("constants: 0.5, 16/9, 0.0 and 1.0", (f32(0xBA0EC4), round(f32(0xBAA9DC), 6), f32(0xBA1C8C), f32(0xBA0B20)) == (0.5, 1.777778, 0.0, 1.0))
ins = [(m, o) for _, m, o in dis(0x4513E0, 1507)]
k = ins.index(("fmul", "dword ptr [0xba0ec4]"))
want = ["fptan", "fstp st(0)", "fadd st(0), st(0)", "fld dword ptr [esp + 0x14]", "fdiv st(1), st(0)", "fxch st(1)",
        "fmul dword ptr [0xbaa9dc]", "fld st(0)", "fmulp st(2)", "fxch st(1)", "fstp dword ptr [esi]", "fstp dword ptr [esi + 4]"]
got = [(m + " " + o).strip() for m, o in ins[k + 1:k + 1 + len(want)]]
check("0x4513e0: fov*0.5 -> tan -> *2 -> /aspect -> *16/9 -> view[0]=W=H*aspect, view[4]=H", got == want, f"mismatch={[g for g, w in zip(got, want) if g != w]}")
before = [(m + " " + o).strip() for m, o in ins[k - 6:k]]
check("0x4513e0: the angle read is camera+0x44 (radians), aspect is width/height of the device", "movss xmm0, dword ptr [ebp + 0x44]" in before
      and ("cvtsi2ss xmm1, dword ptr [eax + 0x34]" in [(m + " " + o) for m, o in ins]), "")
p = [(m + " " + o).strip() for _, m, o in dis(0x50AAF0, 0xB5)]
need = ["divss xmm3, dword ptr [ecx]", "movss dword ptr [eax], xmm3", "divss xmm2, dword ptr [ecx + 4]",
        "movss dword ptr [eax + 0x14], xmm2", "movss xmm2, dword ptr [ecx + 0x54]", "subss xmm3, dword ptr [ecx + 0x50]", "divss xmm2, xmm3",
        "movss dword ptr [eax + 0x28], xmm2", "movss dword ptr [eax + 0x2c], xmm1", "mulss xmm1, dword ptr [ecx + 0x50]",
        "movss dword ptr [eax + 0x38], xmm2", "movss dword ptr [eax + 0x3c], xmm0"]
check("0x50aaf0 stores m00=2/W m11=2/H m22=zf/(zf-zn) m23=1 m32=-zn*q m33=0 (view +0x50 = zn, +0x54 = zf)", all(n in p for n in need), f"missing={[n for n in need if n not in p]}")
p2 = [(m + " " + o).strip() for _, m, o in dis(0x50B180, 0x2A)]
check("0x50b180(fov, aspect): [1] = 2*tan(fov/2), [0] = [1]*aspect", "fptan" in p2 and "fadd st(0), st(0)" in p2 and any("fmul" in x for x in p2), "")
v794 = [(m + " " + o).strip() for _, m, o in dis(0x794950, 0x260)]
k794 = [i for i, x in enumerate(v794) if x == "call 0x50b180"]
check("0x794950 (view set constructor) calls 0x50b180(fov = pi/3 from [0xc121bc], aspect = 16/9 from [0xbaa9dc])",
      bool(k794) and v794[k794[0] - 6] == "fld dword ptr [0xbaa9dc]" and v794[k794[0] - 2] == "fld dword ptr [0xc121bc]"
      and abs(f32(0xC121BC) - math.pi / 3) < 1e-6, "")
m2670 = [(m + " " + o).strip() for _, m, o in dis(0x4B2670, 10516)]
sites = [i for i, x in enumerate(m2670) if x == "call 0x50aac0"]
check("0x4b2670 (frame loop) builds 2 streaming frusta: 0x50aac0(fov) then width = height * 16/9 (fixed, not the screen aspect)",
      len(sites) == 2 and all("mulss xmm0, dword ptr [0xbaa9dc]" in m2670[i + 1:i + 4] for i in sites), f"sites={len(sites)}")


def extents(fov_deg, aspect):
    w = 2 * math.tan(math.radians(fov_deg) / 2) * 16 / 9
    return w, w / aspect


cams = [x["stats"] for x in json.load(open(f"{ROOT}/analysis/camera-knowledge.json"))["signatures"] if x["label"] == "fixed-camera"]
pair = (cams[0]["FieldOfView16To9"]["median"], cams[0]["FieldOfView4To3"]["median"])
v43 = math.degrees(2 * math.atan(extents(pair[1], 4 / 3)[1] / 2))
check("authored pair (medians of 483 fixed cameras: 16:9 -> 50.0, 4:3 -> 37.5) gives nearly the same vertical angle at its own aspect: "
      f"{pair[0]:.1f} vs {v43:.1f} degrees (formula applied to dataset medians)", pair == (50.0, 37.5) and abs(v43 - 50.0) < 2, f"v43={v43:.2f}")
for fov in (37.5, 50.0, 60.0):
    w169, h169 = extents(fov, 16 / 9)
    w43, h43 = extents(fov, 4 / 3)
    w219, h219 = extents(fov, 21 / 9)
    vfov = lambda h: math.degrees(2 * math.atan(h / 2))
    check(f"illustration (formula above applied, not a new measurement) fov {fov}: vertical angle = fov at 16:9, same horizontal extent at 4:3 / 16:9 / 21:9",
          abs(vfov(h169) - fov) < 1e-6 and w169 == w43 == w219 and vfov(h43) > fov > vfov(h219), f"vfov 4:3={vfov(h43):.2f} 16:9={vfov(h169):.2f} 21:9={vfov(h219):.2f}")

fx = [(m + " " + o).strip() for _, m, o in dis(0xA62E10, 0x1A0)]
check("0xa62e10 (fixed-to-world camera update): data fov (degrees, data+0x6c) x pi/180 stored at camera+0x44 (radians)",
      abs(f32(0xBA4C8C) - math.pi / 180) < 1e-7 and all(x in fx for x in ("movss xmm0, dword ptr [0xba4c8c]", "movss xmm1, dword ptr [eax + 0x6c]",
                                                                          "mulss xmm1, xmm0", "movss dword ptr [eax + 0x44], xmm1")), "")

# --- containers -------------------------------------------------------------------------------------------------
sh = {}
for name in ("global_shader_combos", "global_light_shader_combos"):
    d = open(f"{ROOT}/out/resident/global_shader_combos/{name}.fxc", "rb").read()
    ver, _, n = struct.unpack_from("<3I", d, 4)
    found = list(D.scan(d))
    check(f"{name}.fxc: version 2, {n} combos = {2 * n} SM3 bytecodes (n vs_3_0 + n ps_3_0)", ver == 2 and len(found) == 2 * n
          and sum(c[:4] == b"\x00\x03\xfe\xff" for _, c in found) == n, f"found={len(found)}")
    sh[name] = found


def names(c):
    return {a for a, _, _, _ in D.ctab_consts(D.disasm(c)[1][0])} if D.disasm(c)[1] else set()


# --- tone mapper ------------------------------------------------------------------------------------------------
random.seed(7)
LW = (0.2125, 0.7154, 0.0721)
lum = lambda c: sum(a * b for a, b in zip(c, LW))
sat = lambda x: min(1.0, max(0.0, x))


def closed_form(filmic, bloom_on, gamma_on, v, L, bl, k):
    """k: constants by CTAB name. exposure = B(A*L-1)+1 ; Reinhard Y(1+Y/W)/(1+Y) or Y^g*K/(Y^g+w) ; bloom ; 1/2.2 power."""
    pre = "SSFilmicToneMapper_" if filmic else "SSToneMapper_"
    A, B = k[pre + "Consts"][:2]
    c = [x * (B * (A * L - 1) + 1) for x in v[:3]]
    Y = lum(c)
    if filmic:
        g, w = k[pre + "Consts"][2:4]
        c = [x * k[pre + "Consts2"][0] * Y ** g / (Y ** g + w) / Y for x in c]
    else:
        c = [x * (1 + Y / k[pre + "Consts"][2]) / (1 + Y) for x in c]
    if bloom_on:
        q = [x ** k["SSBloomAdd_Curve"][0] for x in bl[:3]]
        c = [ci * (1 - sat(qi)) + qi for ci, qi in zip(c, q)]
    return [x ** 0.454545 for x in c] if gamma_on else c


res = {}
for off, c in sh["global_shader_combos"]:
    insts, ct = D.decode(c)
    cons = D.ctab_consts(ct[0]) if ct else []
    ns = {n: (st, r) for n, st, r, _ in cons}
    if "SSFilmicToneMapper_Consts" not in ns and "SSToneMapper_Consts" not in ns:
        continue
    filmic, bloom_on = "SSFilmicToneMapper_Consts" in ns, "SSBloomAdd_tex" in ns
    gamma_on = sum(i["op"] == 15 for i in insts) == (6 if bloom_on else 3)
    v, bl = [random.uniform(0.05, 2.0) for _ in range(4)], [random.uniform(0.05, 1.0) for _ in range(4)]
    L = random.uniform(0.3, 3.0)
    k = {n: [random.uniform(0.3, 2.5) for _ in range(4)] for n, (st, r) in ns.items() if st == "f"}
    consts = {ns[n][1]: val for n, val in k.items()}
    avelum = "SSFilmicToneMapper_AveLum" if filmic else "SSToneMapper_AveLum"
    tex = {ns["PosUVUVPassThru_texture"][1]: lambda x: v, ns[avelum][1]: lambda x: [L, 0, 0, 0]}
    if bloom_on:
        tex[ns["SSBloomAdd_tex"][1]] = lambda x: bl
    out = S.run(c, consts, tex, {0: [0.3] * 4})
    want = closed_form(filmic, bloom_on, gamma_on, v, L, bl, k)
    ok = max(abs(a - b) for a, b in zip(out[:3], want)) < 1e-4 * max(1, max(want)) and abs(out[3] - v[3]) < 1e-9
    res.setdefault((filmic, bloom_on, gamma_on), []).append(ok)
for (filmic, bloom_on, gamma_on), rs in sorted(res.items()):
    check(f"{'filmic' if filmic else 'Reinhard'} tone mapper, bloom={bloom_on}, gamma 1/2.2={gamma_on}: {len(rs)} shaders equal the closed form", all(rs), f"n={len(rs)}")
check("16 tone mapper shaders: 2 curves x bloom x gamma x 2 copies", sum(map(len, res.values())) == 16 and len(res) == 8, f"n={sum(map(len, res.values()))}, variants={len(res)}")
check("the only output curve in these shaders is the 1/2.2 power: constant c0.w is 0 or 0.454545",
      all(abs(i["imm"][3] - 0.454545) < 1e-6 or i["imm"][3] == 0 for off, c in sh["global_shader_combos"] if b"SSToneMapper" in c or b"SSFilmic" in c
          for i in D.decode(c)[0] if i["op"] == 81 and i["dst"]["n"] == 0), "")

# --- luminance adaptation -------------------------------------------------------------------------------------------
for off, c in sh["global_shader_combos"]:
    ct = D.decode(c)[1]
    if not ct:
        continue
    ns = {n: (st, r) for n, st, r, _ in D.ctab_consts(ct[0])}
    if "LogLuminance_Consts" in ns:
        a = [[random.uniform(-0.01, 0.01) for _ in range(4)] for _ in range(3)]
        lo, hi = 0.001, 3.0
        T = lambda u, v: [u + 0.5, v + 0.5, (u + 0.2) * (v + 0.3), 1]
        out = S.run(c, {100: a[0], 101: a[1], 102: [lo, hi, 0, 0]}, {10: lambda x: T(x[0], x[1])}, {0: [0.3, 0.6, 0, 0]})
        taps = [T(0.3 + a[0][0], 0.6 + a[0][1]), T(0.3 + a[0][2], 0.6 + a[0][3]), T(0.3 + a[1][0], 0.6 + a[1][1]), T(0.3 + a[1][2], 0.6 + a[1][3])]
        Y = lum([sum(t[i] for t in taps) / 4 for i in range(3)])
        want = math.log(min(hi, max(Y, lo)) + 1e-4) + 9.21034
        check("LogLuminance = ln(clamp(Y, lo, hi) + 1e-4) + 9.21034 (4 taps, Rec.601-like weights)", abs(out[0] - want) < 1e-4, f"{out[0]:.5f} vs {want:.5f}")
        break
for off, c in sh["global_shader_combos"]:
    ct = D.decode(c)[1]
    if ct and "ExpLuminance_Consts" in {n for n, *_ in D.ctab_consts(ct[0])}:
        ok = True
        for _ in range(50):
            x, last = random.uniform(0, 12), random.uniform(0.01, 5)
            rate, mix, m, a0 = random.uniform(0.01, 0.2), random.uniform(0.2, 1), random.uniform(0.5, 2), random.uniform(0, 0.3)
            out = S.run(c, {100: [rate, mix, 0, 0], 101: [m, a0, 0, 0]}, {10: lambda q: [x, 0, 0, 0], 11: lambda q: [last, 0, 0, 0]}, {0: [0.5, 0.5, 0, 0]})
            e = math.exp(x - 9.21034)
            target = math.log(0.5 + mix * (e - 0.5))
            cur = -math.log(last) if last > 1e-4 else 9.21034
            adapted = math.exp(cur + rate * (target - cur))
            s_ = sat(adapted * m + a0)
            want = 10000.0 if s_ <= 1e-4 else 1 / s_
            ok &= abs(out[0] - want) < 1e-3 * max(1, want)
        check("ExpLuminance: log-domain adaptation ln(L') = ln(L) + rate*(ln(target) - ln(L)) with L = 1/previous texel, output 1/clamp (10000 if <= 1e-4)", ok, "")
        break

# --- colour constants and families ------------------------------------------------------------------------------------
import glob  # noqa: E402

CONST = {"1/2.2": 0.454545, "2.2": 2.2, "12.92": 12.92, "1.055": 1.055, "0.0031308": 0.0031308, "0.055": 0.055}
hits = {k: 0 for k in CONST}
total = 0
for f in glob.glob(f"{ROOT}/out/**/*.cxf", recursive=True) + glob.glob(f"{ROOT}/out/resident/global_shader_combos/*.fxc"):
    for _, c in D.scan(open(f, "rb").read()):
        total += 1
        for i in D.decode(c)[0]:
            if i["op"] == 81:
                for v in i["imm"]:
                    for k, t in CONST.items():
                        hits[k] += abs(v - t) < 1e-5 * max(1, t)
check("75262 SM3 bytecodes scanned in total (all .cxf of out/ plus the two .fxc containers: 788 + 588)", total == 75262, f"total={total}")
check("no sRGB piecewise constants (12.92, 1.055, 0.055, 0.0031308) in any shader literal", not any(hits[k] for k in ("12.92", "1.055", "0.0031308", "0.055")), str(hits))
check("1/2.2 appears in 12 literals (tone mapper and pass-through outputs), 2.2 in 10 (deferred debug view shaders)",
      hits["1/2.2"] == 12 and hits["2.2"] == 10, f"1/2.2={hits['1/2.2']}, 2.2={hits['2.2']}")
lights = [c for _, c in sh["global_light_shader_combos"] if c[:4] == b"\x00\x03\xff\xff"]
check("global_light_shader_combos: 294 pixel shaders, 288 of them named sslighting (the deferred lighting variants)",
      len(lights) == 294 and sum(b"sslighting" in c for c in lights) == 288, f"ps={len(lights)}, sslighting={sum(b'sslighting' in c for c in lights)}")

# --- engine classes and strings (RTTI / string table) -------------------------------------------------------------------
import re  # noqa: E402

rtti = open(f"{ROOT}/analysis/rtti-all.txt").read()
strs = open(f"{ROOT}/analysis/strings.tsv").read()
fam = sorted({m[1:] if m.startswith("c") else m for m in re.findall(r"U(\w+)ParticleTraits@", rtti)})
check("7 particle families (traits): Environment, Flare, Geometry, Light, Screen, Standard timeline, Vehicle", fam == ["Environment", "FlareTimeline", "GeometryTimeline", "LightTimeline", "ScreenTimeline", "StandardTimeline", "Vehicle"], str(fam))
for cls in ("cSectorModel@EnvironmentSS", "cSubSector@EnvironmentSS", "cSeclusionZoneGrid@EnvironmentSS", "cSeclusionZoneContainer@EnvironmentSS",
            "cOcclusionQueryClient@EnvironmentSS", "cSeclusionZonesAlongTrack@InGame", "cPostProcessManager@SplitSecondPostProcess",
            "cSSBloomEffect@SplitSecondPostProcess", "cSSColourCube@SplitSecondPostProcess", "cSSMotionBlur@SplitSecondPostProcess",
            "cSSLensFlareEffect@SplitSecondPostProcess", "cDepthOfFieldEffect@PostProcess", "cShadowMapCascade@Lighting", "cRenderTargetManager@Crayon2",
            "cMaterialComboManager@Crayon2", "cLocalRenderEnv@Crayon2"):
    check(f"RTTI class {cls}", f".?AV{cls}@@" in rtti, "")
check("render target names EightScreenHDR / QuartScreenHDR / HalfScreenHDR in the string table", all(n in strs for n in ("EightScreenHDR", "QuartScreenHDR", "HalfScreenHDR")), "")
check("the string \"D3DXMatrix\" does not occur in the exe (no imported D3DX matrix helper: the projection is the engine's own code)",
      len(re.findall(r"D3DXMatrix", exe.decode("latin1"))) == 0, "")

creators = set()
for _, c in sh["global_shader_combos"] + sh["global_light_shader_combos"]:
    for blob in D.decode(c)[1]:
        creators.add(re.search(rb"Microsoft \(R\) HLSL Shader Compiler [0-9.]+", blob).group().decode() if re.search(rb"Microsoft \(R\) HLSL Shader Compiler [0-9.]+", blob) else "?")
check("all global shaders were compiled by one compiler: Microsoft (R) HLSL Shader Compiler 9.26.952.2844", creators == {"Microsoft (R) HLSL Shader Compiler 9.26.952.2844"}, str(creators))

done()
