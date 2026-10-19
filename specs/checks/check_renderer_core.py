"""SPEC render-2: renderer core (`ss-render`, task P5a) against the executable and the shaders.

  - render-target table 0xae7bd0: names, size divisors, format codes, luminance chain 16x16 R32F (the Rust table equals it)
  - SSBloomBrightPassExp, GaussianFilter (13 taps), DownSample2x2 (pass-through) equal their closed forms (interpreted)
  - the WGSL of `post.wgsl` carries the measured constants; the pass list of `graph.rs` is consistent
  - cargo test -p ss-render passes and the crate builds for wasm32
"""
import math
import os
import random
import re
import struct
import subprocess
import sys

import capstone
from common import GAME, ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
import d3d9dis as D  # noqa: E402
import sm3sim as S  # noqa: E402

exe = open(GAME + "/SplitSecond.exe", "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
off = lambda va: va - 0x400000
cstr = lambda va: exe[off(va):].split(b"\0")[0].decode()
SRC = ROOT + "/ss/ss-render/src/"
rd = lambda n: open(SRC + n).read()

# --- render-target table (0xae7bd0) -------------------------------------------------------------------------------------
ins = [(i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[off(0xAE7BD0):off(0xAE7BD0) + 0x700], 0xAE7BD0)]
regs, stack, name, table, pend, lea = {}, {}, None, {}, None, 0x14


def val(s):
    s = s.strip()
    if s.startswith("dword ptr [esp + "):
        return stack.get(int(s[17:-1], 16))
    if s in regs:
        return regs[s]
    try:
        return int(s, 0)
    except ValueError:
        return None


for a, m, o in ins:
    if m == "push" and o.startswith("0x") and 0xB00000 < int(o, 16) < 0xD00000:
        pend = int(o, 16)
    elif m == "call" and o == "0x4136c0":
        name = cstr(pend)
    elif m == "call" and o == "0xae7b40":
        table[name] = (stack.get(lea + 0x48), stack.get(lea + 0x4C), stack.get(lea + 0x50), stack.get(lea + 0x58))
    elif m == "lea" and o.startswith("ecx, [esp + 0x") or m == "lea" and o.startswith(("eax, [esp + 0x", "edx, [esp + 0x")):
        lea = int(o.split("0x")[1].rstrip("]"), 16)
    elif m == "mov":
        d, s = [x.strip() for x in o.split(",", 1)]
        if d.startswith("dword ptr [esp + "):
            stack[int(d[17:-1], 16)] = val(s)
        elif d.startswith("byte ptr [esp + "):
            stack[int(d[16:-1], 16)] = 0 if s == "bl" else val(s)
        elif d in ("esi", "edi", "eax", "ebp", "ebx"):
            regs[d] = val(s)
    elif m == "shr" and o.split(", ")[0] in regs and isinstance(regs[o.split(", ")[0]], tuple):
        r, n = o.split(", ")
        regs[r] = (regs[r][0], regs[r][1] + int(n))
    elif m == "xor" and o in ("ebx, ebx", "esi, esi"):
        regs[o.split(",")[0]] = 0
    if m == "mov" and o in ("esi, dword ptr [esp + 0x4f0]", "eax, dword ptr [esp + 0x4f0]"):
        regs[o.split(",")[0]] = ("W", 0)
    if m == "mov" and o in ("edi, dword ptr [esp + 0x4f4]", "eax, dword ptr [esp + 0x4f4]"):
        regs[o.split(",")[0]] = ("H", 0)
rt = {k: v for k, v in table.items() if k}
want = {"FullScreenPingPong": (("W", 0), ("H", 0), 9), "HalfScreenHDR": (("W", 1), ("H", 1), 0x13), "QuartScreenHDR": (("W", 2), ("H", 2), 0x13),
        "EightScreenHDR": (("W", 3), ("H", 3), 0x13), "HalfScreenLDR_0": (("W", 1), ("H", 1), 9), "QuartScreenLDR_0": (("W", 2), ("H", 2), 9)}
check("0xae7bd0 sizes and format codes re-measured: FullScreenPingPong full 8-bit, HalfScreenHDR/2, QuartScreenHDR/4, EightScreenHDR/8 (code 0x13), LDR (code 9)",
      all(rt.get(k, (0,) * 3)[:3] == v for k, v in want.items()), str({k: rt.get(k) for k in want if rt.get(k, (0,) * 3)[:3] != want[k]}))
extra = [k for k, v in rt.items() if v[:3] == (0x400, 0x20, 9)]
check(f"the last table entry ({cstr(0xBB4024)}) is 1024x32 with format code 9 (A8R8G8B8), read from its own descriptor", len(extra) == 1, str(extra))
al = {k: v for k, v in rt.items() if k.startswith("AL_") or k.startswith("LastAvg")}
check("luminance chain targets AL_Zero_, AL_One_, AL_Two_, LastAvgLuminance_ are 16x16 with format code 8 (R32F); flag +0x6c is 0, 0, 1, 1",
      len(al) == 4 and all(v[:3] == (16, 16, 8) for v in al.values()) and [al[k][3] for k in ("AL_Zero_", "AL_One_", "AL_Two_", "LastAvgLuminance_")] == [0, 0, 1, 1], str(al))
loop = [(m, o) for _, m, o in ins]
check("the AL block sits in a loop run twice (cmp eax, 2 / jb back to the block start): two sets of the four targets", ("cmp", "eax, 2") in loop and ("jb", "0xae8041") in loop, "")
mark = [x for x in ins if x[1] == "cmp" and "0xb60" in x[2]]
check("EightScreenHDR_1 remains the only HDR target with a fallback (test of device field +0xb60 once in the table builder)", len(mark) == 1, "")

# Rust table equals the executable
tbl = rd("targets.rs")
rows = re.findall(r'\("(\w+)", Size::(\w+)(?:\((\d)\))?, Kind::(\w+)\)', tbl)
kmap = {"Ldr8": 9, "Hdr16": 0x13, "Lum32": 8}
ok = True
for n, sz, sh, k in rows:
    base = n.rstrip("_")
    e = rt.get(n) or rt.get(base) or rt.get(base + "_")
    if e is None:
        ok = False
        continue
    shift = 0 if sz == "Full" else int(sh) if sz == "Shr" else None
    if sz == "Fixed":
        ok &= e[:2] == (16, 16) and e[2] == kmap[k]
    elif sz == "Px":
        ok &= e[:3] == (0x400, 0x20, kmap[k])
    else:
        ok &= e[0] == ("W", shift) and e[2] == (kmap[k] if n != "EightScreenHDR_1" else 0x13)
check(f"targets.rs table ({len(rows)} rows): sizes and kinds equal the executable table", ok and len(rows) >= 13, f"rows={len(rows)}")

# --- shaders ----------------------------------------------------------------------------------------------------------
d = open(f"{ROOT}/out/resident/global_shader_combos/global_shader_combos.fxc", "rb").read()
ps = {}
for _, c in D.scan(d):
    if c[:4] != b"\x00\x03\xff\xff":
        continue
    ct = D.decode(c)[1]
    if ct:
        ps.setdefault(frozenset(n for n, *_ in D.ctab_consts(ct[0])), []).append(c)
random.seed(11)
LW = (0.2125, 0.7154, 0.0721)
rnd = lambda: [random.uniform(0.05, 2.0) for _ in range(4)]

c = ps[frozenset(("SSBloomBrightPassExp_AveLum", "SSBloomBrightPassExp_Consts", "SSBloomBrightPassExp_Tone", "SSBloomBrightPassExp_texture"))]
ok = True
for code in c:
    ct = {n: r for n, st, r, _ in D.ctab_consts(D.decode(code)[1][0])}
    for _ in range(40):
        v, L = rnd(), random.uniform(0.3, 3)
        k100, k101 = [random.uniform(0.3, 2) for _ in range(4)], [random.uniform(0.3, 2) for _ in range(4)]
        k100[2] = random.uniform(0.1, 1.5)
        out = S.run(code, {ct["SSBloomBrightPassExp_Consts"]: k100, ct["SSBloomBrightPassExp_Tone"]: k101},
                    {10: lambda x: v, 11: lambda x: [L, 0, 0, 0]}, {0: [0.3] * 4})
        s = k100[1] * (k100[0] * L - 1) + 1
        cc = [x * s for x in v[:3]]
        Y = max(sum(a * b for a, b in zip(cc, LW)), 1e-4)
        t = Y - k100[2]
        want_ = [x * t / Y * k for x, k in zip(cc, k101[:3])] if t >= 0 else [0, 0, 0]
        ok &= max(abs(a - b) for a, b in zip(out[:3], want_)) < 1e-4 * max(1, max(want_)) and out[3] == 1
check(f"SSBloomBrightPassExp ({len(c)} shaders): rgb = e*(max(Y,1e-4)-thr)/max(Y,1e-4)*Tone when positive else 0, e = exposure s as the tone mapper, alpha 1", ok, "")

g = ps[frozenset(("GaussianFilter_SampleOffsets", "GaussianFilter_texture"))]
ok = True
for code in g:
    offs = [[random.uniform(-0.01, 0.01), random.uniform(-0.01, 0.01), random.uniform(0, 0.3), 0] for _ in range(13)]
    f = lambda x: [math.sin(x[0] * 40) + 1.5, math.cos(x[1] * 33) + 1.5, x[0] + x[1] + 1, 1]
    box = [0.37, 0.57, 0.43, 0.63]
    clamp = any(i["op"] == 10 for i in D.decode(code)[0])
    cl = (lambda p: [min(box[2], max(box[0], p[0])), min(box[3], max(box[1], p[1]))]) if clamp else (lambda p: p)
    out = S.run(code, {100 + i: o for i, o in enumerate(offs)}, {10: f}, {0: [0.4, 0.6, 0, 0], 1: box})
    w = [sum(o[2] * f(cl([0.4 + o[0], 0.6 + o[1]]))[ch] for o in offs) for ch in range(4)]
    ok &= max(abs(a - b) for a, b in zip(out[:3], w[:3])) < 1e-6
check(f"GaussianFilter ({len(g)} shaders): 13 taps, out = sum(tex(uv + off_i.xy) * off_i.z) over c100..c112; two variants clamp the tap to the rectangle v1.xy..v1.zw", ok, "")
dsm = ps[frozenset(("DownSample2x2_texture",))]
plain = unpack = 0
for code in dsm:
    ops = [i["op"] for i in D.decode(code)[0]]
    if ops == [31, 31, 66]:
        plain += 1
        continue
    v = [random.uniform(0.0, 0.9) for _ in range(4)]
    out = S.run(code, {}, {10: lambda x: v}, {0: [0.3] * 4})
    unpack += max(abs(out[i] - 0.5 * v[i] / (1.0001 - v[i])) for i in range(3)) < 1e-6 and abs(out[3] - v[3]) < 1e-9
check("DownSample2x2: 2 shaders are one texld (the 2x2 reduction is the bilinear filter), 2 decode 8-bit storage: rgb = 0.5*x/(1.0001 - x), alpha kept",
      (plain, unpack) == (2, 2), f"plain={plain} unpack={unpack}")
ll = ps[frozenset(("LogLuminance_Consts", "LogLuminance_SampleOffsets", "LogLuminance_texture"))]
ct = {n: (st, r, sz) for n, st, r, sz in D.ctab_consts(D.decode(ll[0])[1][0])}
check("LogLuminance constants: offsets c100-c101 (2 registers = 4 taps), consts c102 (lo, hi)", ct["LogLuminance_SampleOffsets"][1:] == (100, 2) and ct["LogLuminance_Consts"][1] == 102, str(ct))

# --- Rust sources -------------------------------------------------------------------------------------------------------------
w = rd("post.wgsl")
for const in ("9.21034", "0.2125", "0.7154", "0.0721", "0.0001"):
    check(f"post.wgsl carries the measured constant {const}", const in w, "")
check("post.wgsl has one entry point per documented pass", all(f"fn {e}(" in w for e in ("fs_copy", "fs_gauss", "fs_log_lum", "fs_lum_box", "fs_exp_lum", "fs_bright", "fs_tonemap")), "")
check("post.wgsl final pass uses the piecewise sRGB curve [inf] (E1, mistake 688b; supersedes decision C3 pow(1/2.2))", all(k in w for k in ("12.92", "1.055", "0.0031308")), "")
gr = rd("graph.rs")
check("graph.rs keeps explicit TODO slots for the passes whose order is unknown (scene, optional effects, overlays)", gr.count("Slot::Todo(") >= 3, "")
check("every crate source keeps forbid(unsafe_code) and no I/O (no std::fs, no std::net)", "forbid(unsafe_code)" in rd("lib.rs") and not any(
    x in rd(f) for f in os.listdir(SRC) if f.endswith(".rs") for x in ("std::fs", "std::net")), "")

# --- build and tests ----------------------------------------------------------------------------------------------------------
env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", ROOT + "/ss/target"), CARGO_BUILD_JOBS="2")
r = subprocess.run(["nice", "cargo", "test", "-p", "ss-render"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True, timeout=1500)
passed = sum(int(n) for n in re.findall(r"(\d+) passed", r.stdout))
check("cargo test -p ss-render passes", r.returncode == 0 and passed >= 15, (r.stdout + r.stderr)[-400:].replace("\n", " | ") if r.returncode else f"{passed} tests")
r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-render"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True, timeout=1500)
check("cargo check --target wasm32-unknown-unknown -p ss-render", r.returncode == 0, (r.stdout + r.stderr)[-300:] if r.returncode else "")
done()
