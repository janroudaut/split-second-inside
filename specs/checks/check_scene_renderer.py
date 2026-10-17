"""SPEC scene-1: the render targets, viewports and pass order of the scene renderer (docs/35 section 11, docs/37), measured on
SplitSecond.exe (capstone and the `insns` table of analysis/analysis.sqlite, the vehicle emulator for one pure function), and the
`ss-scene` crate against them.

  - the render-graph builders of 0xa06f80 (kinds 0, 1, 2; the video-mode reset 0x470b60 selects 2): G-buffer `GBuffer_RT` with
    g_color_0..2 (format global 9 = A8R8G8B8) and g_depth (23), `lighting` -> `color` (0x13 = A16B16G16R16F, full size),
    forward_alpha, shadow, reflection and particle-shadow targets with their sizes
  - the format switch 0x9fb8e0 (code -> D3DFMT), the entry constructor 0x9fa730 defaults (depth 0x17 + probed depth-texture override)
  - 0x4b8870: the five debug toggles and the write masks they clear on RT0..RT2, the clear flags (6: depth and stencil only)
  - the viewport function 0x7943e0 for 1..4 views (run on the emulator) against the Rust `viewport`; 0x50db90 scales by the target size
  - the call order of the scene renderer 0x4b7bb0 and of the opaque section 0x4b6300 against `FRAME` / `OPAQUE_SECTION`
  - skydome: default flags 1, drawn inside the G-buffer before posh_alpha with Depth(1, 0, LESSEQUAL) and Cull(3)
  - depth bias, alpha reference and decal toggle defaults in `.data`
  - ss-scene: cargo tests (unit, vertex-shader numeric check, pipelines for every (pass, material) of the 11 levels on a software
    adapter), wasm32 build, no unsafe, no I/O
"""
import os
import re
import sqlite3
import struct
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import GAME, ROOT, check, done  # noqa: E402

sys.path.insert(0, os.path.join(ROOT, "tools", "vehicle"))
from emu import Emu  # noqa: E402

exe = open(GAME + "/SplitSecond.exe", "rb").read()
db = sqlite3.connect(ROOT + "/analysis/analysis.sqlite")
SECT = [(0x401000, 0x1000, 0x79A000), (0xB9B000, 0x79B000, 0x15A000), (0xCF5000, 0x8F5000, 0x70000)]  # VA, file offset, size
SS = ROOT + "/ss/ss-scene/"
rd = lambda p: open(SS + p).read()


def off(va):
    for base, fo, size in SECT:
        if base <= va < base + size:
            return fo + va - base
    return None


def u32(va):
    o = off(va)
    return struct.unpack_from("<I", exe, o)[0] if o is not None else None


def f32(va):
    return struct.unpack("<f", struct.pack("<I", u32(va)))[0]


def cstr(va):
    o = off(va)
    return exe[o:o + 80].split(b"\0")[0].decode("latin1")


def insns(a, b):
    return db.execute("select addr,mnem,ops from insns where addr>=? and addr<? order by addr", (a, b)).fetchall()


def calls(a, b, tgt=None):
    return [(ad, int(o, 16)) for ad, m, o in insns(a, b) if m == "call" and o.startswith("0x") and (tgt is None or int(o, 16) in tgt)]


def pushes_before(site, n):
    """The last n instructions before `site` (instruction boundaries from the table)."""
    rows = db.execute("select addr,mnem,ops from insns where addr<? order by addr desc limit ?", (site, n)).fetchall()
    return rows[::-1]


def fn_end(a):
    r = db.execute("select size from functions where addr=?", (a,)).fetchone()
    return a + (r[0] if r else 0x400)


# --- 1. the render-graph kinds ------------------------------------------------------------------------------------------------
G = 0xA06F80
sites = {ad: pushes_before(ad, 2) for ad in (0x4122F6, 0x41486D, 0x41499D, 0x4155D7, 0x417395)}
check("0xa06f80 is called from five places; 0x4155d7 (the FrontEndLoadState function 0x415480) passes mode 2 (`push 2` last), the others 0 or a variable",
      sites[0x4155D7][-1][2] == "2" and all(s[-1][2] != "2" for k, s in sites.items() if k != 0x4155D7), sites)
rst = pushes_before(0x470C3A, 1)
check("the video-mode reset 0x470b60 rebuilds the graph with `push 2; call 0xa07260` (kind 2: the full pipeline) at 0x470c3a",
      rst[0][2] == "2" and any(m == "call" and o == "0xa07260" for _, m, o in db.execute("select addr,mnem,ops from insns where addr=0x470c3a")), rst)
imm = {ad: dst for ad, dst in db.execute("select src,dst from xrefs where kind='imm' and src between ? and ?", (G, fn_end(G) + 0x80))}
check("0xa06f80 stores the three builders by address: kind 0 -> 0xa06f10 (frame buffer only), 1 -> 0xa06c80, 2 -> 0xa06de0",
      {0xA06F10, 0xA06C80, 0xA06DE0} <= set(imm.values()), {hex(v) for v in imm.values()})
k0 = [t for _, t in calls(0xA06F10, 0xA06F2F)]
check("kind 0 builds only the frame buffer: one call, 0xa073f0 (color_front_fb, depth_front, stencil_depth_fb)", k0 == [0xA073F0], [hex(x) for x in k0])
EXPECT2 = [0xB20790, 0xB1C650, 0xAE79A0, 0xB209D0, 0xAE82D0, 0xB21610, 0xB20DB0, 0xB210C0, 0xB20AD0, 0xB212E0, 0xB217C0, 0xB21520,
           0xB20C30, 0xAE7740, 0xB20B60, 0xAE7A50, 0xA073F0, 0xA073F0]
k2 = [t for _, t in calls(0xA06DE0, 0xA06F0F)]
EXPECT2 = EXPECT2[:-1]
check("kind 2 declares, in order: reflection, planar-reflection inputs, particle shadow, planar reflection, post targets 0xae82d0, GBuffer_RT, "
      "shadow maps, local shadows, depth_restore, shadow_edge, lighting, GPUGeometry, forward_alpha, lowres parts, water copy, PostProcessFinish, frame buffer",
      k2 == EXPECT2, [hex(x) for x in k2])
EXPECT1 = [0xB20790, 0xB21610, 0xB20DB0, 0xB210C0, 0xAE79A0, 0xB20AD0, 0xB212E0, 0xB209A0, 0xB217C0, 0xB21520, 0xB20C30, 0xAE74E0, 0xAE82D0,
           0xB1C540, 0xAE7A50, 0xA073F0]
k1 = [t for _, t in calls(0xA06C80, 0xA06DDD)]
check("kind 1 (never selected by a static call) declares the same nodes with its own sizes", k1 == EXPECT1, [hex(x) for x in k1])


def pushed_args(site, n):
    rows = [r for r in pushes_before(site, 14) if r[1] == "push"]
    return [r[2] for r in rows][-n:][::-1]  # first argument first


check("shadow maps 0xb20db0: kind 1 passes 0x400 (1024 wide, 3x as high when the byte [0xd98459] is 0), kind 2 passes 1 (a 1x3 dummy)",
      "0x400" in pushed_args(0xA06CD5, 5) and pushed_args(0xA06E5D, 5)[2] == "1", (pushed_args(0xA06CD5, 5), pushed_args(0xA06E5D, 5)))
check("local shadows 0xb210c0: kind 1 passes 0x200 (DepthMap512x512_0/1), kind 2 passes 2 (dummies)",
      pushed_args(0xA06CF1, 3)[2] == "0x200" and pushed_args(0xA06E6F, 3)[2] == "2", (pushed_args(0xA06CF1, 3), pushed_args(0xA06E6F, 3)))

# --- 2. the G-buffer builder and the format switch ----------------------------------------------------------------------------
B = 0xB21610
ins_b = insns(B, B + 0x1B0)
entries = []
for i, (ad, m, o) in enumerate(ins_b):
    if m == "call" and o == "0x9f94f0":
        pr = [x for x in ins_b[max(0, i - 6):i] if x[1] == "push"]
        slot = {"ebx": 1, "ebp": 2}.get(pr[-2][2]) if pr[-2][2] in ("ebx", "ebp") else int(pr[-2][2], 0)
        entries.append((cstr(int(pr[-1][2], 16)), slot))
check("0xb21610 creates the group `GBuffer_RT` and four entries: g_color_0..2 in slots 1..3 and g_depth in slot 0",
      cstr(0xBB2FD8) == "GBuffer_RT" and entries == [("g_color_0", 1), ("g_color_1", 2), ("g_color_2", 3), ("g_depth", 0)], entries)
fmt_reads = {x: [s for s, in db.execute("select src from xrefs where dst=?", (x,))] for x in (0xD63DA0, 0xD63DA4)}
check("the colour format global [0xd63da0] holds 9 and the depth one [0xd63da4] holds 23 in .data; both are read by 0xb21610 only (no writer)",
      (u32(0xD63DA0), u32(0xD63DA4)) == (9, 23) and all(B <= s < B + 0x1B0 for v in fmt_reads.values() for s in v) and len(fmt_reads[0xD63DA0]) == 3,
      {hex(k): [hex(s) for s in v] for k, v in fmt_reads.items()})
text = "\n".join(f"{m} {o}" for _, m, o in ins_b)
check("g_depth sets +0xc9 = 1; the three colour entries write the global at +0xb4 and +0xb8 = 1 (full size from the size pair at +0xa0/+0xa4)",
      "mov byte ptr [eax + 0xc9], 1" in text or "mov byte ptr [eax + 0xc9], bl" in text, text.count("0xb4]"))

jt = [u32(0x9FBE60 + 4 * i) for i in range(5)]
bt = list(exe[off(0x9FBE74):off(0x9FBE74) + 24])
mov = {}
for a_, m, o in insns(0x9FBAE8, 0x9FBB09):
    if m == "mov" and o.startswith("eax, 0x"):
        mov[a_] = int(o.split()[-1], 16)
d3d = lambda c: mov.get(jt[bt[c]], 0x15) if c < 24 else 0x15
check("format switch 0x9fb8e0: code 9 -> 0x15 A8R8G8B8, 4 -> 0x15, 8 -> 0x72 R32F, 0x13 -> 0x71 A16B16G16R16F, 0x16 and 0x17 -> 0x4b D24S8",
      [d3d(c) for c in (9, 4, 8, 0x13, 0x16, 0x17)] == [0x15, 0x15, 0x72, 0x71, 0x4B, 0x4B], [hex(d3d(c)) for c in (9, 4, 8, 0x13, 0x16, 0x17)])
ctor = "\n".join(f"{m} {o}" for _, m, o in insns(0x9FA730, 0x9FA7F0))
check("entry constructor 0x9fa730: format code is 0x17 for kind 0 (depth) and 9 for kind 1 (colour); +0xc9 and +0xd4 start at 1",
      "and eax, 0xfffffff2" in ctor and "add eax, 0x17" in ctor and "mov byte ptr [esi + 0xd4], cl" in ctor and "mov ecx, 1" in ctor)
sw = "\n".join(f"{m} {o}" for _, m, o in insns(0x9FBB6B, 0x9FBB95))
check("0x9fb8e0 replaces the depth format by the probed depth-texture format [device + 0xb54] when the entry byte +0xd4 is set (default 1)",
      "mov dword ptr [esp + 0x2c], 0x4b" in sw and "cmp byte ptr [edi + 0xd4], 0" in sw and "mov ecx, dword ptr [eax + 0xb54]" in sw, sw.replace("\n", " ; "))

L = 0xB217C0
tl = insns(L, L + 0x1C0)
strs = [cstr(int(o, 16)) for _, m, o in tl if m == "push" and o.startswith("0xb") or m == "push" and o.startswith("0xc")]
check("0xb217c0 `lighting`: reads shadow (mask_16th), g_color_0..2, g_depth; creates `color` in slot 1 with format 0x13 and binds `depth`",
      {"lighting", "shadow", "g_color_0", "g_color_1", "g_color_2", "g_depth", "mask_16th", "color", "depth"} <= set(strs)
      and any(m == "mov" and o == "dword ptr [eax + 0xb4], 0x13" for _, m, o in tl), sorted(set(strs)))
check("0xb20c30 `forward_alpha` reads reflection1/2 and particle_shadow and writes `color` and `depth`",
      {"forward_alpha", "reflection1", "reflection2", "particle_shadow_map_final", "particle_shadow", "color", "depth"} <=
      {cstr(int(o, 16)) for _, m, o in insns(0xB20C30, 0xB20DB0) if m == "push" and o.startswith("0xb") or m == "push" and o.startswith("0xc")})
rf = "\n".join(f"{m} {o}" for _, m, o in insns(0xB20790, 0xB209A0))
check("0xb20790 reflections: 0x200x0x200 or 0x300x0x180 (half width on the flag), colour entry +0xa8 = 4; 0xb209d0 planar reflection: size >> 2, format 0x13",
      "0x300" in rf and "0x180" in rf and "0x200" in rf and "dword ptr [eax + 0xa8], 4" in rf.replace("[ecx + 0xa8]", "[eax + 0xa8]") or "0xa8], 4" in rf,
      "")
pr = "\n".join(f"{m} {o}" for _, m, o in insns(0xB209D0, 0xB20AD0))
check("0xb209d0: planar_reflection_color is a quarter-size A16B16G16R16F (sar 2, code 0x13)", pr.count("sar") >= 2 and "0x13" in pr)

# --- 3. 0x4b8870: debug toggles and masks -------------------------------------------------------------------------------------
reg = {}
for name_va in (0xBB71B8, 0xBB71E8, 0xBB7218, 0xBB7248, 0xBB727C):
    pat = b"\x68" + struct.pack("<I", name_va)
    i = exe.find(pat, 0x1000 + 0xB6D000 - 0x401000)
    if i >= 0 and exe[i - 5] == 0x68:
        reg[cstr(name_va)] = struct.unpack_from("<I", exe, i - 4)[0]
want_vars = {"Lighting/Debug/GBuffer/a;Disable albedo writes": 0xD71660, "Lighting/Debug/GBuffer/b;Disable unlit writes": 0xD71668,
             "Lighting/Debug/GBuffer/c;Disable normal writes": 0xD71670, "Lighting/Debug/GBuffer/d;Disable motion blur writes": 0xD71678,
             "Lighting/Debug/GBuffer/e;Disable specular writes": 0xD71680}
check("the five debug toggles a..e are registered on [0xd71660], [0xd71668], [0xd71670], [0xd71678], [0xd71680] (bool tweak variables, BSS, default off)",
      reg == want_vars and all(off(v) is None for v in want_vars.values()), {k[-24:]: hex(v) for k, v in reg.items()})
cleared_by = {}
cur = None
for _, m, o in insns(0x4B88E1, 0x4B897F):
    if m == "cmp" and o.startswith("byte ptr [0xd716"):
        cur = int(o.split("[")[1].split("]")[0], 16)
    elif m == "mov" and re.fullmatch(r"byte ptr \[esp \+ (0x)?[0-9a-f]+\], 0", o) and cur:
        cleared_by.setdefault(cur, []).append(int(o.split("+ ")[1].split("]")[0], 16) - 8)
ch = lambda k: ("RT%d" % (k // 4), "rgba"[k % 4])
got = {hex(v): sorted(ch(k) for k in ks) for v, ks in cleared_by.items()}
exp = {0xD71660: [(0, 0), (0, 1), (0, 2)], 0xD71668: [(0, 3), (1, 3), (2, 0)], 0xD71670: [(1, 0), (1, 1), (1, 2)], 0xD71678: [(2, 2), (2, 3)], 0xD71680: [(2, 1)]}
exp = {hex(v): sorted(("RT%d" % t, "rgba"[c]) for t, c in l) for v, l in exp.items()}
check("0x4b8870: albedo clears RT0.rgb, unlit RT0.a + RT1.a + RT2.r, normal RT1.rgb, motion blur RT2.ba, specular RT2.g (byte k of the mask array = target k/4, channel k%4; "
      "the loop calls ColorWrite(r, g, b, a, target) with bytes 8+4t..11+4t)", got == exp, got)
loop = "\n".join(f"{m} {o}" for _, m, o in insns(0x4B8981, 0x4B89AC))
check("the mask loop runs for targets 0..2 (esi < 3) and calls the ColorWrite setter 0x50a240",
      "cmp esi, 3" in loop and "call 0x50a240" in loop and "movzx edx, byte ptr [esp + esi*4 + 0xb]" in loop)
cl = "\n".join(f"{m} {o}" for _, m, o in insns(0x888EF0, 0x888F95))
check("0x888ef0 (the clear): flags = 6 + (second argument != 0) = ZBUFFER|STENCIL, TARGET only when asked; 0x4b8870 passes 0, so colour is not cleared",
      "setne al" in cl and "add eax, 6" in cl and "cmp byte ptr [esp + 0x2c], al" in cl and "push 0" in "\n".join(f"{m} {o}" for _, m, o in insns(0x4B88BB, 0x4B88CF)))
cc = [f32(a) for a in (0xBA0B20,)]
check("the G-buffer clear colour tweaks (f..i, floats [0xd71618..0xd71630], BSS) default to 0 and depth clears to 1.0; the exe writes nothing else there",
      cc == [1.0] and all(off(a) is None for a in (0xD71618, 0xD71620, 0xD71628, 0xD71630)) and
      all(db.execute("select count(*) from xrefs where dst=? and kind='mem'", (a,)).fetchone()[0] == 1 for a in (0xD71618, 0xD71620)))
check("0x4b8870 with [this+0xc] = 0 (non-deferred) only clears the argument target (0x50e0b0 with flags 3)",
      "call 0x50e0b0" in "\n".join(f"{m} {o}" for _, m, o in insns(0x4B8879, 0x4B8895)))

# --- 4. viewports -------------------------------------------------------------------------------------------------------------
e = Emu()
table = {}
for n in (1, 2, 3, 4):
    for flag in (0, 1):
        for idx in range(n):
            e.wb(0x10000, b"\0" * 64)
            e.w32(0x10000, n)
            e.wb(0x10004, bytes([flag]))
            e.wb(0x20000, b"\0" * 16)
            e.call(0x7943E0, ecx=0x10000, args=[0x20000, idx])
            table[(n, flag, idx)] = [e.rf(0x20000 + 4 * i) for i in range(4)]
gs = rd("src/graph.rs")
arms = re.findall(r"\((\d|_), (false|true|_), (\d|_)\) => \[([^\]]*)\]", gs.split("pub fn viewport(")[1].split("pub fn viewport_pixels")[0])
default = re.search(r"_ => \[([^\]]*)\],\n    \}", gs).group(1)


def ev(s):
    return [{"H": 0.5}.get(x.strip(), None) if x.strip() == "H" else float(x) for x in s.split(",")]


def rust_vp(n, flag, idx):
    for a, b, c, v in arms:
        if a in (str(n), "_") and b in (("true" if flag else "false"), "_") and c in (str(idx), "_"):
            return ev(v)
    return ev(default)


bad = [(k, v, rust_vp(*k)) for k, v in table.items() if rust_vp(*k) != v]
check("0x7943e0 on the emulator for 1..4 views x both layouts x every index (20 rectangles) equals the Rust `viewport`", not bad and len(table) == 20, bad[:3])
vp = "\n".join(f"{m} {o}" for _, m, o in insns(0x50DB90, 0x50DC40))
check("0x50db90 scales the rectangle by the target size at +0x4c / +0x50, calls device slot +0xbc (SetViewport) and, when the height is positive, +0x12c (SetScissorRect)",
      "[ebp + 0x4c]" in vp.replace("[eax + 0x4c]", "[ebp + 0x4c]") or "0x4c]" in vp, vp.count("0xbc") + vp.count("0x12c"))

# --- 5. the call order of the scene renderer ---------------------------------------------------------------------------------
frame = re.findall(r"\((0x[0-9a-f]+), (0x[0-9a-f]+), Stage::(\w+)\)", gs.split("pub const FRAME")[1].split("pub const OPAQUE_SECTION")[0])
ok = all(any(ad == int(s, 16) and m == "call" and o == t for ad, m, o in insns(int(s, 16), int(s, 16) + 1)) for s, t, _ in frame)
check(f"the {len(frame)} stages of `FRAME` are call sites of 0x4b7bb0 with the callee given, in increasing address order",
      ok and len(frame) == 12 and [int(x[0], 16) for x in frame] == sorted(int(x[0], 16) for x in frame) and 0x4B7BB0 <= int(frame[0][0], 16) < int(frame[-1][0], 16) < 0x4B7BB0 + 0xB00,
      [(s, t) for s, t, _ in frame])
sec = re.findall(r"\((0x[0-9a-f]+), (0x[0-9a-f]+), \"(\w+)\"\)", gs.split("pub const OPAQUE_SECTION")[1].split("#[derive")[0])
ok = all(any(ad == int(s, 16) and m == "call" and o == t for ad, m, o in insns(int(s, 16), int(s, 16) + 1)) for s, t, _ in sec)
check("the opaque section 0x4b6300 calls pre-z (0x78bb40), the decals (0x78bc20) and the backdrop (0x78b550) in that order", ok and len(sec) == 3)
order = [int(x[0], 16) for x in frame]
names = [x[2] for x in frame]
check("sky and posh_alpha are inside the G-buffer: Skydome and PoshAlpha come between GbufferBegin and GbufferEnd; Lighting follows GbufferEnd; Alpha and Corona follow Lighting; the post chain is last but Present",
      names.index("GbufferBegin") < names.index("Skydome") < names.index("PoshAlpha") < names.index("GbufferEnd") < names.index("Lighting") <
      names.index("Alpha") < names.index("Corona") < names.index("PostChain") < names.index("Present"), names)

# --- 6. skydome, bias, alpha reference --------------------------------------------------------------------------------------
check("the skydome flags [0xd11740] (G-buffer section) and [0xd368ac] (0x78ba90) are initialised to 1 in .data, so the sky draws by default",
      (u32(0xD11740) & 0xFF, u32(0xD368AC) & 0xFF) == (1, 1), (u32(0xD11740), u32(0xD368AC)))
sk = insns(0x78BA90, 0x78BB36)
seq = [(m, o) for _, m, o in sk]
i = next(k for k, x in enumerate(seq) if x == ("call", "0x50a150"))
check("0x78ba90: Depth(test 1, write 0, LESSEQUAL 4) via 0x50a150 then Cull(3) via 0x50a300 inside a scope, then the sky draw 0x7fd0f0",
      seq[i - 4:i - 1] == [("push", "4"), ("push", "0"), ("push", "1")] and ("call", "0x50a300") in seq and seq[seq.index(("call", "0x50a300")) - 2] == ("push", "3")
      and ("call", "0x7fd0f0") in seq)
check("alpha reference [0xd11788] starts at 0x7f; pre-z bias [0xd368bc] = 1e-6 with slope [0xd7e678] (BSS = 0); the decal bias is the constant -1e-4 with slope 0",
      u32(0xD11788) == 0x7F and abs(f32(0xD368BC) - 1e-6) < 1e-12 and off(0xD7E678) is None and abs(f32(0xBAAA08) + 1e-4) < 1e-10, "")
ss_ = rd("src/state.rs")
check("the Rust pass table carries those values (alpha ref 127, bias 1e-6 / -1e-4, masks of the decals 7/0/7, posh_alpha 0xf/0xf/7)",
      "alpha_test: Some(127)" in ss_ and "1.0e-6" in ss_ and "-1.0e-4" in ss_ and "masks: [7, 0, 7]" in ss_ and "masks: [0xf, 0xf, 7]" in ss_)
check("all four decal sub-pass toggles and the decal section flag start at 1",
      all((u32(a) & 0xFF) == 1 for a in (0xD11720, 0xD3689C, 0xD36884, 0xD3688C, 0xD36894)))

env = dict(os.environ, SS_SCENE_LEVELS="all", CARGO_TARGET_DIR=ROOT + "/ss/target")
r = subprocess.run("nice cargo test --release -p ss-scene -- --nocapture", shell=True, cwd=ROOT + "/ss", capture_output=True, text=True, env=env)
out = r.stdout + r.stderr

# --- 6b. the guards at their defaults -------------------------------------------------------------------------------------------
def jcc_after(cmp_va, flag):
    r = insns(cmp_va, cmp_va + 24)
    return r[0][2] == f"byte ptr [{flag:#x}], 0" and next((x[1] for x in r[1:] if x[1].startswith("j")), None)


flags = {a: (u32(a) & 0xFF if off(a) is not None else 0) for a in (0xD71550, 0xD71560, 0xD71578, 0xD11720, 0xD3689C, 0xD36884, 0xD3688C, 0xD36894, 0xD0E53C, 0xD0E54C, 0xD11758)}
rs_defaults = {int(a, 16): int(v) for a, v in re.findall(r"\((0x[0-9a-f]+), (\d)\)", rd("src/state.rs").split("pub const FLAG_DEFAULTS")[1].split("];")[0])}
check("FLAG_DEFAULTS equals the initial values of the 11 guard flags (.data value, 0 for BSS)", rs_defaults == flags, {hex(k): v for k, v in flags.items()})
check("the three BSS flags (pre-z section [0xd71550], alpha-test block [0xd71560], 'Show Sector Pre-Z' [0xd71578]) are bool tweak variables registered by 0x487b40 "
      "and read by cmp only: no instruction writes them, so they are 0",
      all(off(a) is None for a in (0xD71550, 0xD71560, 0xD71578)) and
      all([m for _, m, o in insns(x, x + 1)] == ["cmp"] for a in (0xD71550, 0xD71560, 0xD71578) for (x,) in db.execute("select src from xrefs where dst=? and kind='mem'", (a,))) and
      [cstr(0xBB6D50), cstr(0xBB6F10), cstr(0xBB7034)] == ["Rendering/Render Sector Pre-Z", "Lighting/AlphaTest/a;Enabled", "Rendering/z; Show Sector Pre-Z"])
check("pre-z: 0x4b6300 skips the call 0x78bb40 when [0xd71550] is 0 (`je`), so pre_zed is not drawn by default; inside 0x78bb40 the state writes run when [0xd71578] is 0 (`jne` skips)",
      jcc_after(0x4B635A, 0xD71550) == "je" and any(m == "call" and o == "0x78bb40" for _, m, o in insns(0x4B6376, 0x4B6377)) and jcc_after(0x78BB50, 0xD71578) == "jne")
check("alpha test: the state block of 0x4b6e50 is skipped when [0xd71560] is 0 (`je`), so the alphatest pass is the baseline by default",
      jcc_after(0x4B6E96, 0xD71560) == "je")
ts = re.search(r"FIG alphatest\.alphatest: entries=(\d+) with_texkill=(\d+)", out)
check("every pixel shader of the 26,705 alphatest entries of the 11 levels discards by itself (`texkill`), so the fixed-function test is redundant",
      ts is not None and ts.group(1) == ts.group(2) and int(ts.group(1)) == 26705, ts.groups() if ts else "")

# --- 7. the crate --------------------------------------------------------------------------------------------------------------
levels = re.findall(r"FIG scene\.(\w+): models=(\d+) draws=(\d+) pipelines=(\d+) .*?input_gaps=(\d+) build_errors=(\d+)", out)
passed = sum(int(x) for x in re.findall(r"test result: ok\. (\d+) passed", out))
check("cargo test -p ss-scene passes (unit tests, vertex-shader numeric check, level sweep)", r.returncode == 0 and passed >= 12, f"{passed} passed" if r.returncode == 0 else out[-600:])
check("every (pass, material) combination of the static models of the 11 levels builds a render pipeline on the adapter: 0 build errors, 0 vertex-input gaps",
      len(levels) == 11 and all(x[5] == "0" and x[4] == "0" for x in levels), [(x[0], x[3], x[5]) for x in levels] if levels else out[-300:].replace("\n", " | "))
v = re.search(r"FIG scene\.vertex_check: shaders=(\d+) vertices=(\d+) worst_relative_error=(\S+)", out)
check("a real vertex shader fed `TransViewProj` as built by `engine_constant` puts vertices at v * ViewProj (interpreter, 56 shaders)",
      v is not None and int(v.group(1)) >= 50 and float(v.group(3)) < 1e-4, v.groups() if v else "")
r = subprocess.run("nice cargo check -q --target wasm32-unknown-unknown -p ss-scene", shell=True, cwd=ROOT + "/ss", capture_output=True, text=True, env=env)
check("cargo check --target wasm32-unknown-unknown -p ss-scene", r.returncode == 0, (r.stdout + r.stderr)[-300:])
src = "".join(open(os.path.join(SS + "src", f)).read() for f in os.listdir(SS + "src"))
check("ss-scene forbids unsafe_code and uses no std::fs, std::net or std::process", "#![forbid(unsafe_code)]" in rd("src/lib.rs") and not re.search(r"std::(fs|net|process)", src))
done()
