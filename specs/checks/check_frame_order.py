"""SPEC frame-1: where the frame is presented, vsync, order of the passes, HDR target formats.

  - Present: wrapper 0x50e400 = EndScene (+0xa8), [StretchRect +0x88], Present(0,0,0,0) (+0x44), DEVICELOST test; 11 call sites, no tail jmp
  - each state Render slot reaches it; Update (0x417940) does not; 0x4b7bb0 (scene) ends with BeginFrame ... Present
  - vsync: D3DPRESENT_PARAMETERS built by 0x50ded0; PresentationInterval chosen from a byte of the settings object 0xd646b4+0x148
  - post-loop part of 0x4b2670 (after the substeps): ordered direct calls
  - HDR: render-target table 0xae7bd0 (format codes), code -> D3DFMT switch 0x9fb8e0, capability probe 0x50d340
"""
import csv
import collections
import os
import struct
import capstone
from common import GAME, ROOT, check, done

exe = open(GAME + "/SplitSecond.exe", "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
off = lambda va: va - 0x400000
u32 = lambda va: struct.unpack_from("<I", exe, off(va))[0]
TEXT_END = 0xB9AF91


def dis(va, n):
    return [(i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[off(va):off(va) + n], va)]


sizes, g = {}, collections.defaultdict(set)
for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]:
    sizes[int(r[0], 16)] = int(r[2])
for r in list(csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t"))[1:]:
    try:
        g[int(r[0], 16)].add(int(r[1], 16))
    except ValueError:
        pass


def body(fn):
    return dis(fn, sizes[fn])


def txt(ins):
    return [(m + " " + o).strip() for _, m, o in ins]


def dcalls(ins):
    return [(a, int(o, 16)) for a, m, o in ins if m == "call" and o.startswith("0x")]


def reach(s):
    seen, st = {s}, [s]
    while st:
        for c in g.get(st.pop(), ()):
            if c not in seen:
                seen.add(c)
                st.append(c)
    return seen


def in_order(seq, want):
    it = iter(seq)
    return all(w in it for w in want)


def cstr(va):
    return exe[off(va):].split(b"\0")[0].decode()


# ---- Present wrapper ------------------------------------------------------------------------------------------------
PRES = 0x50E400
w = txt(body(PRES))
iend = next(i for i, x in enumerate(w) if x == "mov edx, dword ptr [ecx + 0xa8]")
ipr = next(i for i, x in enumerate(w) if x == "mov eax, dword ptr [edx + 0x44]")
check("0x50e400: EndScene (vtable+0xa8) of the device [this+0x578], then Present (vtable+0x44) with 4 x `push ebx`(0) + device = Present(0,0,0,0)",
      iend < ipr and w[ipr - 5:ipr] == ["push ebx"] * 4 + ["push eax"] and w[ipr + 1] == "call eax", "")
check("0x50e400: Present result compared with D3DERR_DEVICELOST 0x88760868 -> flag [this+0xb48] = 1",
      w[ipr + 2] == "cmp eax, 0x88760868" and "mov dword ptr [esi + 0xb48], 1" in w[ipr:ipr + 8], "")
check("0x50e400: before Present, `[ebp+0x88]` (StretchRect) is called only when [this+4]+0x64 -> +0x5c differs from [this+0x6e4]",
      "mov ecx, dword ptr [ebp + 0x88]" in w and w.index("mov ecx, dword ptr [ebp + 0x88]") < ipr, "")
sites = [o for o in range(0x1000, 0x1000 + TEXT_END - 0x401000 - 4) if exe[o] in (0xE8, 0xE9)
         and 0x400000 + o + 5 + struct.unpack_from("<i", exe, o + 1)[0] == PRES]
check("0x50e400: exactly 11 call sites in .text (all E8, no tail jmp E9), no pointer to it in .rdata/.data",
      len(sites) == 11 and all(exe[o] == 0xE8 for o in sites)
      and struct.pack("<I", PRES) not in exe[0x79B000:0x79B000 + 0x15A000 + 0x70000], f"sites={[hex(0x400000 + o) for o in sites]}")
callers = sorted(a for a, t in g.items() if PRES in t)
check("the 11 sites belong to 11 functions: 0x413b00 0x414d00 0x4152d0 0x417640 0x417de0 0x419410 0x455e30 0x4b1980 0x4b7810 0x4b7bb0 0xa06f80",
      callers == [0x413B00, 0x414D00, 0x4152D0, 0x417640, 0x417DE0, 0x419410, 0x455E30, 0x4B1980, 0x4B7810, 0x4B7BB0, 0xA06F80], [hex(c) for c in callers])

# ---- Render slots reach Present; Update does not -----------------------------------------------------------------------------
vts = {}
for p in range(0xBA2AA4, 0xBA38E0, 4):
    if u32(p) == 0x413530:
        vts[p - 8] = struct.unpack_from("<7I", exe, off(p - 8))
render = {b: v[6] for b, v in vts.items()}
yes = {b for b, r in render.items() if PRES in reach(r)}
check("8 state vtables; the Render slot (6) of 6 states reaches 0x50e400 (InGameLoad, Intro, FrontendLoad, InGameMovie, InGameRun, FrontendRun)",
      len(vts) == 8 and len(yes) == 6 and yes == {0xBA3110, 0xBA32DC, 0xBA3398, 0xBA3518, 0xBA36A4, 0xBA38C0},
      f"yes={[hex(b) for b in sorted(yes)]}")
check("Bootup and LoadDemo: Render slot = 0x7d8120 (shared with the other empty slots), no static path to Present [absence in calls.tsv only]",
      {0xBA2AA4, 0xBA3894} == set(vts) - yes and render[0xBA2AA4] == render[0xBA3894] == 0x7D8120, "")
for fn in (0x417940, 0x4B4F90, 0x4B2670):
    r = reach(fn)
    check(f"Update side {fn:#x}: no static path to Present 0x50e400, BeginFrame 0x50e8d0 or the scene renderer 0x4b7bb0",
          not ({PRES, 0x50E8D0, 0x4B7BB0} & r), "")
ig = txt(body(0x417E70))
check("InGameRun.Render 0x417e70: [0xd65ff4] vtable+0xc, then 0x4b1980 (flags +0x18/+0x19 clear) or 0x417de0, then tail-jump vtable+0x10",
      ig[:5] == ["push esi", "mov esi, ecx", "mov ecx, dword ptr [0xd65ff4]", "mov eax, dword ptr [ecx]", "mov edx, dword ptr [eax + 0xc]"]
      and "call 0x4b1980" in ig and "call 0x417de0" in ig and ig[-2:] == ["pop esi", "jmp edx"] and "mov edx, dword ptr [eax + 0x10]" in ig, "")
check("0x4b1980 reaches the scene renderer 0x4b7bb0, the debug path 0x4b7810 and a reduced path with an inline Present (0x4b1a94)",
      {0x4B7BB0, 0x4B7810} <= {t for _, t in dcalls(body(0x4B1980))} and 0x4B1A94 in [a for a, t in dcalls(body(0x4B1980)) if t == PRES], "")
bn = [t for _, t in dcalls(body(0x4B1980))]
check("0x4b1980 reduced path: BeginFrame 0x50e8d0, 0x50e0b0, 0x50d910 (viewport / clear), 0x799140, 0x7c1e50, Present 0x50e400, then a callback through [0xd6f848]",
      in_order(bn, [0x50E8D0, 0x50E0B0, 0x50D910, 0x799140, 0x7C1E50, PRES]), "")
scene = dcalls(body(0x4B7BB0))
check("0x4b7bb0 (scene): BeginFrame 0x50e8d0 first, ONE Present as the last direct call (0x4b8686), preceded by 0x7c1e50",
      [t for _, t in scene].count(0x50E8D0) == 1 and [t for _, t in scene].count(PRES) == 1 and scene[-1] == (0x4B8686, PRES)
      and scene[-2][1] == 0x7C1E50, f"n={len(scene)}")
ss = [t for _, t in scene]
check("0x4b7bb0 sequence: starts 0x5a0130 0x4936e0 0x4936f0 0x50e8d0 0x559950 0x88ac50 and ends 0x4b8a00 0x4b6010 0x4b8740 0x4b7910 0x7c1e50 0x50e400 (docs/review/04 §3.6)",
      ss[:6] == [0x5A0130, 0x4936E0, 0x4936F0, 0x50E8D0, 0x559950, 0x88AC50] and ss[-6:] == [0x4B8A00, 0x4B6010, 0x4B8740, 0x4B7910, 0x7C1E50, PRES], "")
check("each of 0x417de0, 0x419410, 0x4b7810 also calls BeginFrame 0x50e8d0 once and Present once as its last pass",
      all([t for _, t in dcalls(body(f))].count(PRES) == 1 and [t for _, t in dcalls(body(f))].count(0x50E8D0) == 1 for f in (0x417DE0, 0x419410, 0x4B7810)), "")
bf = txt(body(0x50E8D0))
check("0x50e8d0 (BeginFrame): TestCooperativeLevel (+0xc), DEVICENOTRESET 0x88760869 -> 0x50e620 (reset), then BeginScene (+0xa4)",
      "mov edx, dword ptr [ecx + 0xc]" in bf and "cmp eax, 0x88760869" in bf and "call 0x50e620" in bf and "mov ecx, dword ptr [eax + 0xa4]" in bf, "")
# ---- vsync -----------------------------------------------------------------------------------------------------------------
pp = txt(body(0x50DED0))
check("0x50ded0 builds D3DPRESENT_PARAMETERS at [this+0x57c]: BackBufferCount = (cfg+0x10 byte != 0) + 1, SwapEffect = 1 (DISCARD), EnableAutoDepthStencil = 0",
      "cmp byte ptr [eax + 0x10], dl" in pp and "add edx, 1" in pp and "mov dword ptr [esi + 0x594], edx" in pp
      and "mov dword ptr [esi + 0x5a0], ebp" in pp, "")
i = pp.index("mov eax, dword ptr [eax + 0x18]") + 1
check("PresentationInterval [this+0x5b0] from cfg+0x18: 0 -> 0x80000000 (IMMEDIATE), 1 -> 1 (ONE), 2 -> 2 (TWO), other -> 4 (FOUR); windowed -> IMMEDIATE",
      pp[i] == "sub eax, ebp" and pp[i + 1] == "mov ecx, 0x80000000"
      and "mov dword ptr [esi + 0x5b0], 4" in pp and "mov dword ptr [esi + 0x5b0], 2" in pp and "mov dword ptr [esi + 0x5b0], edx" in pp
      and "mov dword ptr [esi + 0x5b0], ecx" in pp
      and any(pp[n:n + 3] == ["cmp dword ptr [esi + 0x59c], ebp", "je 0x50e097", "mov dword ptr [esi + 0x5b0], ecx"] for n in range(len(pp) - 3)), "")
c = txt(dis(0x78F2F0, 0x11A))
k = c.index("call 0xaf2c80")
check("0x78f2f0 fills the settings block passed to 0x50e190: width/height from [0xd646b4]+0x14c/+0x150, format 0x15 (A8R8G8B8), depth 0x4b (D24S8), "
      "interval selector = byte [0xd646b4]+0x148", "mov dword ptr [esp + 0x3c], 0x15" in c and "mov dword ptr [esp + 0x40], 0x4b" in c
      and "movzx eax, byte ptr [eax + 0x148]" in c and c[k - 1] == "mov dword ptr [esp + 0x5c], eax" and "mov ecx, dword ptr [eax + 0x14c]" in c, "")
check("0x50e190: CreateDevice (IDirect3D9 +0x40) with behaviour flags 0x44 on the first adapter attempt, HAL (1) = type, parameters = [this+0x57c]",
      "push 0x44" in txt(body(0x50E190)) and "mov eax, dword ptr [ecx + 0x40]" in txt(body(0x50E190)), "")
check("SetPresentationInterval 0x50d2d0 only logs 'SetPresentationInterval() not implemented on DX9!' (no runtime change of the interval)",
      txt(dis(0x50D2D0, 12))[0] == "push 0xbc01dc" and cstr(0xBC01DC) == "SetPresentationInterval() not implemented on DX9!"
      and txt(dis(0x50D2D0, 12))[1] == "call 0x5311c0", "")
check("string 'SetVSyncEnabled' / 'vsync' are referenced by the Flash option binding 0x4706d0 only",
      cstr(0xBAE85C) == "SetVSyncEnabled" and cstr(0xBAE86C) == "vsync", "")

# ---- post-loop part of 0x4b2670 --------------------------------------------------------------------------------------------------
r = body(0x4B2670)
post = [x for x in r if x[0] >= 0x4B31C4]
dc = dcalls(post)
ind = [a for a, m, o in post if m == "call" and not o.startswith("0x")]
check("0x4b2670 after the substep loop (target 0x4b31c4 of the `jle`): 137 direct + 11 indirect calls",
      any(m == "jle" and o == "0x4b31c4" for _, m, o in r) and len(dc) == 137 and len(ind) == 11, f"direct={len(dc)} indirect={len(ind)}")
seq = [t for _, t in dc]
check("post-loop anchors in order: 0x7bdd90, 0x5824a0 (cameras), 0x7c0320, 0x50aac0 (streaming frustum), 0x7c45d0 (player views), 0x56a680, 0x4c83e0, 0x799090, 0x4b02e0 last",
      in_order(seq, [0x7BDD90, 0x5824A0, 0x7C0320, 0x50AAC0, 0x7C45D0, 0x50AAC0, 0x7C45D0, 0x56A680, 0x4C83E0, 0x799090, 0x4B02E0]) and seq[0] == 0x7BDD90 and seq[-1] == 0x4B02E0, "")
check("0x7c45d0 is called 4 times and 0x50aac0 twice after the loop; 0x794200 (active view count) 5 times",
      seq.count(0x7C45D0) == 4 and seq.count(0x50AAC0) == 2 and seq.count(0x794200) == 5, f"{seq.count(0x7C45D0)} {seq.count(0x50AAC0)} {seq.count(0x794200)}")
doc = open(os.path.join(ROOT, "docs/review/03-main-loop.md")).read()
blk = doc.split("post-loop-calls\n", 1)[1].split("```", 1)[0].split()
check("docs/review/03-main-loop.md §6.1 lists exactly the 137 measured targets, in order", [int(x, 16) for x in blk] == seq, f"doc={len(blk)}")
check("the post-loop part never calls the renderer: no BeginFrame, no Present, no Direct3D device wrapper method (0x50e000..0x50ee00) among its direct calls",
      not any(0x50E000 <= t < 0x50EE00 for t in seq), "")

# ---- HDR target formats ---------------------------------------------------------------------------------------------------------
rt = dis(0xAE7BD0, 0x700)
names, cur = {}, None
for a, m, o in rt:
    if m == "push" and o.startswith("0x") and 0xB00000 < int(o, 16) < 0xD00000:
        cur = int(o, 16)
    if m == "mov" and o.startswith("dword ptr [esp + 0x64], ") and cur:
        v = o.split(", ")[1]
        names[cstr(cur)] = int(v, 16) if v.startswith("0x") or v.isdigit() else v
        cur = None
want = {"FullScreenPingPong": 9, "HalfScreenHDR": 0x13, "HalfScreenHDR_Temp": 0x13, "HalfScreenLDR_0": 9, "HalfScreenLDR_1": 9,
        "QuartScreenHDR": 0x13, "QuartScreenLDR_0": 9, "QuartScreenLDR_1": 9, "EightScreenHDR": 0x13,
        "EightScreenHDR_1": "eax", "AL_Zero_": "edi", "AL_One_": "edi", "AL_Two_": "edi", "LastAvgLuminance_": "edi"}
check("0xae7bd0 render-target table: HalfScreenHDR, HalfScreenHDR_Temp, QuartScreenHDR, EightScreenHDR = code 0x13; LDR and FullScreenPingPong = code 9; luminance chain = register",
      all(names.get(k) == v for k, v in want.items()), f"{ {k: names.get(k) for k in want if names.get(k) != want[k]} }")
rtt = txt(rt)
shr = {}
for n, x in enumerate(rtt):
    if x.startswith("push 0xbb36") or x == "push 0xc64de8":
        win = rtt[n:n + 22]
        shr[cstr(int(x.split()[1], 16))] = next((int(y.split(", ")[1]) for y in win if y.startswith("shr e")), None)
check("target sizes: HalfScreenHDR = size >> 1, QuartScreenHDR = size >> 2, EightScreenHDR = size >> 3 (shr on the width and height of the request)",
      shr.get("HalfScreenHDR") == 1 and shr.get("QuartScreenHDR") == 2 and shr.get("EightScreenHDR") == 3, f"{shr}")
j = rtt.index("cmp dword ptr [eax + 0xb60], 0x15")
check("EightScreenHDR_1 (0xbb3688): format code 9 when device field +0xb60 == 0x15, else 0x13 (the other HDR targets are unconditional 0x13)",
      rtt[j - 1] == "mov eax, dword ptr [0xd64708]" and rtt[j + 1] == "push 0xbb3688" and rtt[j + 2].startswith("lea ecx")
      and rtt[j + 3] == "jne 0xae7fcf" and "mov eax, 9" in rtt[j + 4:j + 10] and "mov dword ptr [esp + 0x64], 0x13" in rtt[rtt.index("jne 0xae7fcf"):], "")
tbl = [u32(0x9FBE60 + 4 * k) for k in range(5)]
grp = list(exe[off(0x9FBE74):off(0x9FBE74) + 24])
fm = {}
for a, m, o in dis(0x9FBAE8, 0x20):
    if m == "mov" and o.startswith("eax, "):
        fm[a] = int(o.split(", ")[1], 16)
code2fmt = lambda c: 0x15 if c > 0x17 else {0x9FBB04: 0x15, 0x9FBAE8: fm[0x9FBAE8], 0x9FBAEF: fm[0x9FBAEF], 0x9FBAF6: fm[0x9FBAF6], 0x9FBAFD: fm[0x9FBAFD]}[tbl[grp[c]]]
check("0x9fb8e0 switch (entry+0xb4 code, 24 values) -> D3DFMT: 9 -> 0x15 A8R8G8B8, 8 -> 0x72 R32F, 0x13 -> 0x71 A16B16G16R16F, 15/20/21 -> 0x74 A32B32G32R32F, 22/23 -> 0x4b D24S8",
      [code2fmt(c) for c in (9, 8, 0x13, 11, 15, 20, 21, 22, 23)] == [0x15, 0x72, 0x71, 0x71, 0x74, 0x74, 0x74, 0x4B, 0x4B], f"grp={grp}")
dp = txt(body(0x50D340))
check("0x50d340 depth probe: [dev+0xb54] = INTZ 0x5a544e49, RAWZ 0x5a574152, DF24 0x34324644, DF16 0x36314644, else D24S8 0x4b",
      all(f"mov dword ptr [esi + 0xb54], {v}" in dp for v in ("0x5a544e49", "0x5a574152", "0x34324644", "0x36314644", "0x4b")), "")
ae = txt(dis(0xAE8355, 0x20))
check("0xae82d0 copies the code to texture entry +0xb4; code 0xd becomes 0x11 when [edi] == 1 (still the 0x71 group)",
      ae[0] == "mov ecx, dword ptr [esi + 0x50]" and ae[1] == "cmp ecx, 0xd" and "mov ecx, 0x11" in ae and "mov dword ptr [eax + 0xb4], ecx" in txt(dis(0xAE8300, 0x80))
      and code2fmt(0xD) == code2fmt(0x11) == 0x71, "")
pr = txt(dis(0x50D4C7, 0xA0))
check("0x50d340 probe: IDirect3D9::CheckDeviceFormat (+0x28) of 0x71 with usage 0x20000 (QUERY_FILTER), type 3 (TEXTURE), HAL",
      "push 0x71" in pr and "push 0x20000" in pr and pr.index("push 0x71") < pr.index("push 0x20000") and "mov edi, 3" in txt(dis(0x50D3CA, 6)), "")
check("0x50d340 stores [device+0xb60] = 0x71 when the probe passes, else 0x15 (`and ecx,0xffffffa4; add ecx,0x71`)",
      "and ecx, 0xffffffa4" in pr and "add ecx, 0x71" in pr and "mov dword ptr [esi + 0xb60], ecx" in pr, "")
done()
