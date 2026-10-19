"""SPEC c22-tone-exposure-1: the constants and the order of the exposure, bloom and tone chain (docs/40 section 26), task C22.

Claims (exe, from the bytes of `SplitSecond.exe`; data from the level archive; port from the sources):
  1. The loader `0x550900` reads the `SSToneMapper` / `SSBloom` names into a record at the offsets of EXPECT_LOADER; the builder `0x48d8f0` copies that record into the
     effect settings at the offsets of EXPECT_COPY, forces the byte `+0x14` to 1 (the filmic variant is selected by `0x491a20` from that byte; `Filmic Enabled` is never read).
  2. `0x491b10` writes the shader constants: bright pass (Key*m, Bloom Exposure Scale, Threshold, 1), Reinhard (Key*m, Scale, White^2, 1), filmic (Key, Scale, Toe, Shoulder) and
     K = (1 + Shoulder / White^Toe) * m, bloom curve max(Curve, 1); `m = 2 * Brightness` (`0x491a80`, default 0.5 in the save).
  3. The luminance object: `ExpLuminance_Consts` = (Speed, Exposure Scale), `ExpLuminance_MulAdd` = (1, 0), Min and Max clamp the log luminance, the first frame of a view
     adapts with rate 1, the 16 x 16 target gets `Average Luminance Blur Passes` pairs of a 13-tap box (Gaussian of sigma 0), the sample offsets are +-1/32 of the 1/8 target
     and the source rectangle is the frame inset by 1/16.
  3b. Callers: `0x48d8f0` runs for every view of every rendered frame (no gate on a state weight); the post effects' sampler blocks are clamp, linear (`+0xc`) and clamp, point (`+0x10`), the latter on the luminance chain.
  4. The bloom: sigma is `Blur Amount` itself (13 taps, `0xae0250`), the bright pass reads `EightScreenHDR` and writes `EightScreenHDR_1`, the final pass reads the bloom from
     `EightScreenHDR_1`.
  5. Data: the midday rig of airport_test_03 holds the values the port reads (Key 0.22, Speed 0.0992, Scale 1, Min 0.04, Max 5, 8 passes, Toe 1.363, Shoulder 1); no airport
     file sets `Filmic Enabled`; the sample save has Brightness 0.5.
  6. Port: the sources use the constants above (no `Max^-rate` stand-in, no sigma halving, no 90-step priming), tests and wasm32 pass.
  7. Port render (needs the game folder, `ss/target/release/ss-native` and `scratchpad/A1/orig_idle.png`): the midday frame against the original idle frame has an EMD
     below 0.035 (0.050 before this task) and a median within 6 levels (123 against 111 before).
"""
import os
import re
import struct
import subprocess

import capstone

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
ss = os.path.join(ROOT, "ss")
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
EXPECT_LOADER = {  # name -> offset in the record read by 0x550900
    "/SSToneMapper/a; Enabled": 0x00, "/SSToneMapper/b; White Luminance": 0x04, "/SSToneMapper/j; Filmic Toe": 0x0C, "/SSToneMapper/k; Filmic Shoulder": 0x10,
    "/SSToneMapper/c; Exposure Key": 0x14, "/SSToneMapper/f; Min Average Luminance": 0x18, "/SSToneMapper/g; Max Average Luminance": 0x1C,
    "/SSToneMapper/d; Exposure Speed": 0x20, "/SSToneMapper/e; Exposure Scale": 0x24, "/SSToneMapper/h; Average Luminance Blur Passes": 0x28,
    "/SSBloom/a; Enabled": 0x2C, "/SSBloom/g; Exposure Scale": 0x30, "/SSBloom/b; Threshold": 0x34, "/SSBloom/c; Tone": 0x38, "/SSBloom/d; Blur Passes": 0x48,
    "/SSBloom/e; Blur Amount": 0x4C, "/SSBloom/f; Curve": 0x50,
}
EXPECT_COPY = {0x04: 0x10, 0x0C: 0x18, 0x10: 0x1C, 0x14: 0x20, 0x18: 0x24, 0x1C: 0x28, 0x20: 0x2C, 0x24: 0x30, 0x30: 0x3C, 0x34: 0x40, 0x38: 0x44, 0x3C: 0x48, 0x40: 0x4C}

if os.path.exists(GAME + "/SplitSecond.exe"):
    exe = open(GAME + "/SplitSecond.exe", "rb").read()
    at = lambda va, n: exe[va - 0x400000:va - 0x400000 + n]
    cstr = lambda va: at(va, 80).split(b"\0")[0].decode("latin1")
    f32 = lambda va: struct.unpack("<f", at(va, 4))[0]
    ins = lambda va, n: [(i.address, i.mnemonic, i.op_str) for i in md.disasm(at(va, n), va)]

    def has(va, n, *seq):
        """The instructions of [va, va + n) contain `seq` as an ordered subsequence (text `mnemonic op_str`)."""
        it = iter(f"{m} {o}".strip() for _, m, o in ins(va, n))
        return all(any(q.strip() == x for x in it) for q in seq)

    disp = lambda o: int(re.search(r"\+ (0x[0-9a-f]+|\d+)\]", o).group(1), 0)
    off, seen = 0, {}
    for a, m, o in ins(0x550900, 0x420):
        if m == "push" and o == "esi":
            off = 0
        elif m == "lea" and re.search(r"\[esi \+ (0x[0-9a-f]+|\d+)\]", o):
            off = disp(o)
        elif m == "push" and o.startswith("0xbc") and cstr(int(o, 16)).startswith(("/SSToneMapper/", "/SSBloom/")):
            seen[cstr(int(o, 16))] = off
    check("0x550900 reads the SSToneMapper and SSBloom names at the record offsets of the table", seen == EXPECT_LOADER, {k: hex(v) for k, v in seen.items() if EXPECT_LOADER.get(k) != v})
    cp, pend = {}, None
    for a, m, o in ins(0x48d91e, 0x6a):
        if m == "fld" and "[esi + " in o:
            pend = disp(o)
        elif m == "fstp" and "[edi + " in o and pend is not None:
            cp[pend] = disp(o)
            pend = None
    check("0x48d8f0 copies the record fields into the effect settings at the offsets of the table (Key +0x20, Min +0x24, Max +0x28, Speed +0x2c, Scale +0x30)", cp == EXPECT_COPY, {hex(k): hex(v) for k, v in cp.items() if EXPECT_COPY.get(k) != v})
    check("0x48d8f0 stores 1 in the byte +0x14 of the settings (the filmic flag) and has no other byte store at +0x14 up to 0x48d985", at(0x48d92d, 4) == bytes.fromhex("c6471401") and sum(1 for _, m, o in ins(0x48d8f0, 0x95) if m == "mov" and re.search(r"byte ptr \[e.. \+ 0x14\]", o)) == 1)
    check("0x491a20 picks the filmic shader from the byte +0x14 (arguments: bloom +0x38, enabled +0xc, filmic +0x14 at 0x491f3e..0x491f4f)", has(0x491f3b, 0x14, "mov eax, dword ptr [esi + 0x14]", "movzx ecx, byte ptr [eax + 0x14]", "movzx edx, byte ptr [eax + 0xc]", "movzx eax, byte ptr [eax + 0x38]"))
    check("the five shader variants of cSSBloomEffect sit at +0x16c..+0x17c: filmic ones at +0x178 and +0x17c (0xbb3874, 0xbb384c, 0xbb3828, 0xbb37f8)",
          has(0x492adf, 0xd0, "push 0xbb3874", "mov dword ptr [esi + 0x170], eax", "push 0xbb384c", "mov dword ptr [esi + 0x174], eax", "push 0xbb3828", "mov dword ptr [esi + 0x178], eax", "push 0xbb37f8", "mov dword ptr [esi + 0x17c], eax")
          and [cstr(v) for v in (0xbb3874, 0xbb384c, 0xbb3828, 0xbb37f8)] == ["PosUVUVPassThru SSToneMapper", "PosUVUVPassThru SSToneMapper SSBloomAdd", "PosUVUVPassThru SSFilmicToneMapper", "PosUVUVPassThru SSFilmicToneMapper SSBloomAdd"])
    dflt = [f32(v) for v in (0xc3276c, 0xba0f50, 0xba0ec4, 0xba1a80, 0xbc17a8, 0xba108c)]
    check("the settings constructor 0x493170 defaults: filmic byte 0, enabled 1, toe 1.5, shoulder 0.3, key 0.5, min 0.2, max 5, speed 0.05",
          has(0x493170, 0xb0, "mov byte ptr [esi + 0xc], 1", "mov byte ptr [esi + 0x14], bl") and all(abs(x - y) < 1e-6 for x, y in zip(dflt, [1.5, 0.3, 0.5, 0.2, 5.0, 0.05])), dflt)
    check("no string 'Filmic Enabled' in the exe: the flag is not read from data", b"Filmic Enabled" not in exe)

    # 2. constants of 0x491b10
    check("bright pass registers (Key*m, Bloom Exposure Scale, Threshold, 1): m = [+0x74], Key = [+0x20] at 0x491b83..0x491b92", has(0x491b83, 0x14, "movss xmm0, dword ptr [eax + 0x74]", "mulss xmm0, dword ptr [eax + 0x20]", "movss xmm1, dword ptr [eax + 0x3c]", "movss xmm2, dword ptr [eax + 0x40]"))
    check("Reinhard registers (Key*m, Scale, White^2, 1): White = [+0x10] squared at 0x491c13..0x491c22", has(0x491c0e, 0x18, "movss xmm0, dword ptr [eax + 0x74]", "movss xmm1, dword ptr [eax + 0x10]", "mulss xmm0, dword ptr [eax + 0x20]", "movss xmm2, dword ptr [eax + 0x30]", "mulss xmm1, xmm1"))
    check("filmic registers (Key, Scale, Toe, Shoulder) without m at 0x491cae..0x491cbd", has(0x491cae, 0x14, "movss xmm0, dword ptr [eax + 0x20]", "movss xmm1, dword ptr [eax + 0x30]", "movss xmm2, dword ptr [eax + 0x18]", "movss xmm3, dword ptr [eax + 0x1c]"))
    check("K = (1 + Shoulder / White^Toe) * m: pow(White, Toe) = 0x757bb0, fdivr Shoulder, fadd 1, fmul [+0x74] at 0x491d30..0x491d54", has(0x491d33, 0x24, "fld dword ptr [eax + 0x10]", "fld dword ptr [eax + 0x18]", "call 0x757bb0", "fdivr dword ptr [edi + 0x1c]", "fadd dword ptr [0xba0b20]", "fmul dword ptr [edi + 0x74]") and f32(0xba0b20) == 1.0)
    check("bloom curve register x = max(Curve, 1) (+0x58 against 1.0 at 0x491dd0..0x491ded), y z = 0, w = 1", has(0x491dd0, 0x1e, "movss xmm1, dword ptr [0xba0b20]", "comiss xmm1, dword ptr [eax]", "jbe 0x491ded"))
    check("the loader maps Curve to record +0x50 and 0x48d8f0 copies it to +0x58 (the byte pattern fld [esi+0x50]; fstp [edi+0x58] at 0x48d9e0)", at(0x48d9e0, 6) == bytes.fromhex("d94650") + bytes.fromhex("d95f58"))
    check("0x491a80 stores 2 * its argument at +0x74 (mulss [0xbb3664] = 2)", has(0x491a80, 0x1c, "movss xmm0, dword ptr [esp + 4]", "mulss xmm0, dword ptr [0xbb3664]", "movss dword ptr [eax + 0x74], xmm0") and f32(0xbb3664) == 2.0)

    # 3. luminance object
    check("0xae0d80 stores Exposure Speed at +0xe4, 0xae0da0 Scale at +0xe8, 0xa0b360 Min at +0x60, 0xae0dc0 Max at +0x64", has(0xae0d80, 0x10, "movss dword ptr [ecx + 0xe4], xmm0") and has(0xae0da0, 0x10, "movss dword ptr [ecx + 0xe8], xmm0") and has(0xa0b360, 0x10, "movss dword ptr [ecx + 0x60], xmm0") and has(0xae0dc0, 0xc, "movss dword ptr [ecx + 0x64], xmm0"))
    check("ExpLuminance_Consts = (+0xe4, +0xe8, +0xec, +0xf0) and LogLuminance_Consts = (+0x60, +0x64, +0x68, +0x6c) (0xae0f80)", has(0xae1090, 0x20, "fld dword ptr [ecx + 0xe4]", "movss xmm0, dword ptr [ecx + 0xe8]") and has(0xae100d, 0x10, "fld dword ptr [ecx + 0x60]", "movss xmm0, dword ptr [ecx + 0x64]"))
    check("ExpLuminance_MulAdd is (1, 0, 0, 0): +0xbc = 1.0, +0xc0..+0xc8 = 0 at 0xae1121..0xae1144, never written elsewhere in 0xae0250..0xae2400",
          has(0xae1121, 0x30, "movss xmm0, dword ptr [0xba0b20]", "movss dword ptr [ecx + 0xbc], xmm0", "xorps xmm0, xmm0", "movss dword ptr [ecx + 0xc0], xmm0", "movss dword ptr [ecx + 0xc4], xmm0", "movss dword ptr [ecx + 0xc8], xmm0")
          and sum(1 for _, m, o in ins(0xae0250, 0x2200) if m == "movss" and o.startswith("dword ptr [e") and ("+ 0xbc]" in o or "+ 0xc0]" in o)) == 2)
    check("first frame of a view: rate 1.0 is written to +0xe4 for the ExpLuminance draw, then the speed is restored (0xae1211..0xae1245)", has(0xae1211, 0x36, "mov byte ptr [edi + esi + 0x32c], 0", "movss xmm0, dword ptr [ebx]", "movss xmm0, dword ptr [0xba0b20]", "movss dword ptr [ebx], xmm0", "call 0x453450", "movss dword ptr [ebx], xmm0") and at(0xae1be2, 9) == bytes.fromhex("66c7862c030000" + "0101"))
    check("the constructor sets the average-luminance blur passes to 4 (+0x2f8), Exposure Scale 1, Min 0.2, Max 32 (overridden every frame by 0x491b10)", at(0xae1b82, 10) == bytes.fromhex("c786f802000004000000") and f32(0xbb4180) == 32.0)
    check("the 16 x 16 blur weights are built by 0xae0250 with sigma 0.0 (fldz, fst [esp + 8]) and a 1/16 tap step; sigma 0 takes the branch with weight 1.0 (0xae02a5)", has(0xae1b11, 0x82, "fldz", "fst dword ptr [esp + 8]", "fstp dword ptr [esp + 4]", "fld dword ptr [0xbb3668]", "fstp dword ptr [esp]", "call 0xae0250") and f32(0xbb3668) == 0.0625 and has(0xae02a5, 8, "movss xmm3, dword ptr [0xba0b20]"))
    check("0xae1354 blurs the 16 x 16 target [esi+0x2f8] times through 0xae0700 with the 13-tap tables +0x158 and +0x228", has(0xae1354, 0x24, "mov ecx, dword ptr [esi + 0x2f8]", "push 0xd", "lea edx, [esi + 0x228]", "lea eax, [esi + 0x158]", "call 0xae0700"))
    check("LogLuminance sample offsets: 0xaf2fd0(w, h) writes (+-0.5 w, +-0.5 h); the constructor calls it with 1/16 twice", f32(0xba183c) == -0.5 and f32(0xba0ec4) == 0.5 and has(0xaf2fda, 0x20, "movss xmm4, dword ptr [0xba183c]", "mulss xmm0, xmm4") and has(0xae1aba, 0x20, "fld dword ptr [0xbb3668]", "fst dword ptr [esp + 4]", "fstp dword ptr [esp]", "call 0xaf2fd0"))
    check("luminance source rectangle: x + 1/16, y + 1/16, w - 1/8, h - 1/8 at 0x491e83..0x491ecb; the source is EightScreenHDR (0xae0be4)", f32(0xbb3668) == 0.0625 and f32(0xba0ec8) == 0.125 and has(0x491e83, 0x50, "movss xmm4, dword ptr [0xbb3668]", "addss xmm0, xmm4", "addss xmm1, xmm4", "subss xmm2, xmm0", "subss xmm3, xmm0") and cstr(0xbb369c) == "EightScreenHDR" and has(0xae0be4, 0x10, "push 0xbb369c"))
    cl = lambda t: [va for va in range(0x401000, 0x401000 + 0x799f91 - 8) if exe[va - 0x400000] == 0xe8 and va + 5 + struct.unpack("<i", at(va + 1, 4))[0] == t]
    check("0x48d8f0 has one caller (0x48e62e) inside the per-view loop of 0x48e570 (view count by 0x794200, no state weight in the loop), called from the frame render at 0x4b85b5 and from 0x456239",
          cl(0x48d8f0) == [0x48e62e] and cl(0x48e570) == [0x456239, 0x4b85b5] and has(0x48e5b0, 0xc0, "call 0x794200", "cmp edi, eax", "jae 0x48e66d", "call 0x48d8f0", "jmp 0x48e5b0")
          and has(0x4b8575, 0x48, "push 0xbab178", "call 0x5136d0", "call 0x48e570") and cstr(0xbab178) == "lowresparts_composite" and cstr(0xbab0c4) == "forward_alpha")
    check("post effects get two sampler blocks from the base constructor 0xae00d0: +0xc clamp, clamp, linear, linear, point mip; +0x10 clamp, clamp, point, point, point (0x506800 type/value pairs 1,2,6,5,7)",
          has(0xae0120, 0x4c, "push 3", "push 1", "call 0x506800", "push 3", "push 2", "call 0x506800", "push 2", "push 6", "call 0x506800", "push 2", "push 5", "call 0x506800", "push 1", "push 7", "call 0x506800")
          and has(0xae019c, 0x4c, "push 3", "push 1", "call 0x506800", "push 3", "push 2", "call 0x506800", "push 1", "push 6", "call 0x506800", "push 1", "push 5", "call 0x506800", "push 1", "push 7", "call 0x506800"))
    check("the luminance textures (LogLuminance_texture, ToneMapper_AveLum, ExpLuminance_CurLum, _LastLum) are given the +0x10 block ([[esi] + 0x10] copied by 0x4038c0 at 0xae1890..0xae18bf); the blur of 0xae0700 does the same",
          has(0xae188e, 0x3a, "mov ecx, dword ptr [esi]", "mov edx, dword ptr [ecx + 0x10]", "call 0x4038c0", "mov eax, dword ptr [esi]", "mov ecx, dword ptr [eax + 0x10]", "call 0x4038c0", "mov edx, dword ptr [esi]", "mov eax, dword ptr [edx + 0x10]", "call 0x4038c0", "mov ecx, dword ptr [esi]", "mov edx, dword ptr [ecx + 0x10]", "call 0x4038c0")
          and has(0xae0700, 0x1c, "mov eax, dword ptr [esi]", "mov ecx, dword ptr [eax + 0x10]", "call 0x4038c0"))
    check("0x794200 returns 1 for a single view, so 0x48d8f0 takes the data branch (cmp eax, 1; jbe) at 0x48d990", at(0x794200, 4) == bytes.fromhex("b801000000"[:8]) and has(0x48d985, 0x10, "call 0x794200", "cmp eax, 1", "jbe 0x48d9c5"))

    # 4. bloom
    check("bloom sigma is Blur Amount itself: 0x48d9d0 loads record +0x4c, pushes 3 (the shift: 1/8) and calls 0x492240, which calls 0xae0250 for H and V per pass", has(0x48d9d0, 0x10, "fld dword ptr [esi + 0x4c]", "push 3", "call 0x492240") and has(0x492240, 0xd0, "call 0xae0250", "call 0xae0250"))
    check("0xae0250 weights are exp(-x^2 / (2 sigma^2)) / (sqrt(2 pi) sigma) summed and renormalised (fchs, fldl2e, f2xm1, fscale, fsqrt, fdivp); constant 2.0 at 0xbc4e78", f32(0xbc4e78) == 2.0 and has(0xae0314, 0x30, "fmul st(0), st(0)", "fchs ", "fldl2e ", "f2xm1 ", "fscale ", "fsqrt ", "fdivp st(1)") and abs(struct.unpack("<d", at(0xbfcee0, 8))[0] - 2 * 3.141592653589793) < 1e-6)
    check("the effect chain 0x4928f0: [+0x14c] = EightScreenHDR, [+0x150] = EightScreenHDR, [+0x154] = EightScreenHDR_1", cstr(0xbb369c) == "EightScreenHDR" and cstr(0xbb3688) == "EightScreenHDR_1" and has(0x492962, 0x3e, "push 0xbb369c", "call 0x5136d0", "push 0xbb369c", "mov dword ptr [esi + 0x14c], eax", "call 0x5136d0", "push 0xbb3688", "mov dword ptr [esi + 0x150], eax", "call 0x5136d0", "mov dword ptr [esi + 0x154], eax"))
    check("bright pass 0x4926b0: input texture from [+0x14c] (0x4926f5), render target [+0x154] (0x492707)", has(0x4926f5, 0x2a, "mov eax, dword ptr [edi + 0x14c]", "mov ecx, dword ptr [eax + 0x78]", "mov edx, dword ptr [edi + 0x154]", "call 0x50e0b0"))
    check("final pass 0x491f10 reads the bloom from the texture [+0x154] (mov edx, [esi + 0x154]) at 0x49209b", has(0x492095, 0x10, "mov edx, dword ptr [esi + 0x154]", "mov edi, dword ptr [edx + 0x78]"))
    check("0x492f50 enables SRGBWRITEENABLE only around the one draw 0x491f10 (0x493048..0x4930c2)", has(0x49303f, 0x9a, "cmp byte ptr [0xd722a4], 0", "call 0x50a4b0", "call 0x491f10", "call 0x50a670"))
else:
    print("SKIP game folder absent (exe claims)")

# 5. data
try:
    import levelark as la
except ImportError:
    la = None
if la and la.present():
    main = la.level_arks("airport_test_03")["main"]
    txt = main.get("params/postprocess_airport_midday.params").decode("latin1")
    val = lambda grp, name: float(re.search(rf"/PostProcess/{grp}:.*?'{re.escape(name)}' = ([-0-9.e]+)", txt, re.S).group(1))
    got = [val("SSToneMapper", n) for n in ("c; Exposure Key", "d; Exposure Speed", "e; Exposure Scale", "f; Min Average Luminance", "g; Max Average Luminance", "h; Average Luminance Blur Passes", "j; Filmic Toe", "k; Filmic Shoulder", "b; White Luminance")]
    check("midday rig: Key, Speed, Scale, Min, Max, passes, Toe, Shoulder, White", [round(x, 3) for x in got] == [0.22, 0.099, 1.0, 0.04, 5.0, 8.0, 1.363, 1.0, 1.0], got)
    bl = [val("SSBloom", n) for n in ("b; Threshold", "d; Blur Passes", "e; Blur Amount", "f; Curve", "g; Exposure Scale")]
    check("midday rig bloom: threshold, passes, blur amount, curve, exposure scale", [round(x, 3) for x in bl] == [0.871, 2.0, 3.58, 1.487, 0.802], bl)
    stems = ("sunrise", "midday", "morning")
    check("no airport rig file sets 'Filmic Enabled'", all(b"Filmic Enabled" not in (main.get(f"params/postprocess_airport_{s}.params") or b"") for s in stems))
    res = la.Ark(GAME + "/data/resident.ark") if os.path.exists(GAME + "/data/resident.ark") else None
    db = res.get("postprocessdatabase/postprocessdatabase.params") if res else None
    if db:
        check("every 'Filmic Enabled' of the database is false (dead data: the exe never reads it)", db.count(b"Filmic Enabled' = false") == db.count(b"Filmic Enabled") > 0, db.count(b"Filmic Enabled"))
    else:
        print("SKIP resident postprocessdatabase")
else:
    print("SKIP game archives (data claims)")
prof = rd("ss/ss-career/src/profile.rs")
check("the profile default Brightness is 0.5 (m = 2 * 0.5 = 1)", "brightness: 0.5" in prof)

# 6. sources
sb, gr, rp, wg = (rd(p) for p in ("ss/ss-sandbox/src/post.rs", "ss/ss-render/src/graph.rs", "ss/ss-render/src/post.rs", "ss/ss-render/src/post.wgsl"))
check("params_of: exposure a = Key, ExpLuminance (Speed, Scale, mul 1, add 0), no Max^-rate stand-in", "Exposure { a: key, b: scale }" in sb and "mix: scale, mul: 1.0, add: 0.0" in sb and "powf(-speed)" not in sb)
check("params_of: sigma = Blur Amount, bloom curve max 1, taps +-1/32, rect inset 1/16", 'b("e; Blur Amount")?,' in sb and ".max(1.0)" in sb and "1.0 / 32.0" in sb and "[1.0 / 16.0, 1.0 / 16.0, 0.875, 0.875]" in sb)
check("params_of: the average-luminance blur passes come from the data; filmic is always on; one first step with rate 1", "Average Luminance Blur Passes" in sb and "Curve::Filmic { g, w, k }" in sb and "rate: 1.0" in sb and "PRIME_FRAMES" not in sb)
check("graph.rs: bright pass reads EightHdr and writes EightHdr1, the blur starts and ends in EightHdr1, the tone map reads EightHdr1, no LumMean", "reads: &[T::EightHdr, T::AlOne], writes: T::EightHdr1" in gr and "T::EightHdr1, T::EightHdr), ([0.0, 1.0], T::EightHdr, T::EightHdr1)" in gr and "LumMean" not in gr)
check("post.wgsl: box pass (clamped), rect-mapped point-sampled log luminance; gaussian sigma 0 is a box", "fn fs_lum_box" in wg and "u.c[3].xy + in.uv * u.c[3].zw" in wg and "point(tex_a, uv + u.c[0].xy)" in wg and "clamp(px + d * i" in wg and "if sigma == 0.0" in rp)

env0 = dict(os.environ, CARGO_TARGET_DIR=ss + "/target", CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)
r = subprocess.run(["cargo", "test", "--release", "-j", "3", "-p", "ss-render", "-p", "ss-sandbox", "--lib", "--test", "gpu"], cwd=ss, env=env0, capture_output=True, text=True)
check("cargo test -p ss-render -p ss-sandbox (lib, gpu) passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-j", "3", "-p", "ss-render", "-p", "ss-scene", "-p", "ss-sandbox"], cwd=ss, env=env0, capture_output=True, text=True)
check("wasm32 build of ss-render, ss-scene and ss-sandbox", r.returncode == 0, r.stderr[-200:].replace("\n", " | "))

# 7. render
native, orig = ss + "/target/release/ss-native", os.path.join(ROOT, "scratchpad/A1/orig_idle.png")
if os.path.exists(GAME + "/SplitSecond.exe") and os.path.exists(native) and os.path.exists(orig):
    import numpy as np
    from PIL import Image
    out = os.path.join(os.environ.get("TMPDIR", "/tmp"), "c22_tone")
    for old in ("frame_0180.png",):
        if os.path.exists(os.path.join(out, old)):
            os.remove(os.path.join(out, old))
    os.makedirs(out, exist_ok=True)
    e = dict(os.environ, SS_GAME_DIR=GAME, SS_SPAWN_AHEAD="5", SS_RIG="midday")
    subprocess.run([native, "--level", "airport_test_03", "--car", "truck_03", "--slot", "1", "--size", "1280x800", "--png", "180", "--every", "180", "--out", out], env=e, capture_output=True, text=True, timeout=900)
    a, b = (np.asarray(Image.open(p).convert("RGB")).astype(float) for p in (orig, out + "/frame_0180.png"))
    ya, yb = a @ [0.299, 0.587, 0.114], b @ [0.299, 0.587, 0.114]
    ha, hb = (np.histogram(y, bins=8, range=(0, 256))[0] / y.size for y in (ya, yb))
    emd = np.abs(np.cumsum(ha) - np.cumsum(hb)).sum() / 7
    check("midday frame against the original idle frame: histogram EMD below 0.035 (0.050 before C22)", emd < 0.035, round(emd, 3))
    check("midday frame: median luma within 6 levels of the original (123 against 111 before C22)", abs(np.median(yb) - np.median(ya)) < 6, (np.median(ya), np.median(yb)))
else:
    print("SKIP game folder, release ss-native or the original capture absent (claim 7)")

check("docs/40 has section 26 (C22)", "## 26. C22" in rd("docs/40-lighting.md"))
check("the annex lists this check", "check_c22_tone_exposure.py" in rd("docs/review/17-annexes.md"))
done()
