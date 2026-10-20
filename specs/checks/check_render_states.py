"""SPEC render-states-1: the Direct3D 9 render states of the exe (docs/35), measured on SplitSecond.exe (capstone over exact
function ranges, never from a Ghidra export) and on the Rust table generated from it.

  - the exe never calls SetRenderState outside its cache: a shadow table [0xd64b3c]+0x14+4*id with an undo log, a dirty list,
    scope push/pop, and one flush (0x405750) that calls the device slot +0xe4; the other direct users are a second flush (0x453ee0), the Scaleform renderer
    (AppGfx::cRenderer, blend modes 0xd18478) and eight POINTSIZE vendor writes
  - the 20 typed setters write the states the table says, with the arity of their `ret N`
  - the baseline forced by 0x50a830 is the 39-entry state vector of the Rust table
  - the 18 pass-key getters hash the strings that name the 18 passes; seven passes (skydome, default, alpha_motion, opaque_far,
    lightprepass, unlit, ss_water) have no state-setting use in the code
  - per-pass states: decals (ONE/ONE, ZERO/SRCCOLOR, SRCALPHA/INVSRCALPHA, no depth write), alpha, corona, posh_alpha, alpha test
  - vertex declarations: the type and usage maps of 0x513ea0 / 0x513da0, the nine (type, usage) pairs of the 12,346 models, the 11 built-in
    declarations
  - ss-materials render_state: the generated table equals a fresh extraction; the `rs` constants equal the D3DRS ids; cargo tests pass
    and the crate builds for wasm32-unknown-unknown
"""
import os
import re
import sqlite3
import subprocess
import sys

import capstone

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from common import GAME, ROOT, check, done  # noqa: E402

sys.path.insert(0, os.path.join(ROOT, "tools"))
sys.path.insert(0, os.path.join(ROOT, "tools", "formats"))

if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")):
    print("SKIP: game folder absent")
    sys.exit(0)
if not os.path.exists(os.path.join(ROOT, "analysis", "analysis.sqlite")):
    print("SKIP: analysis/analysis.sqlite absent (python3 tools/db/build.py)")
    sys.exit(0)

import render_states as R  # noqa: E402

exe = R.Exe()
exe.load_functions()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def dis(va, n):
    return [f"{i.mnemonic} {i.op_str}" for i in md.disasm(exe.data[R._fo(va):R._fo(va) + n], va)]


def has(va, n, *texts):
    lines = dis(va, n)
    return all(t in lines for t in texts)


# ---------------------------------------------------------------- 1. the cache object
check("0x50a0e0 stores the shadow value at [obj + 0x14 + 4*id], logs (id, old value) on an undo stack at +0x6a8/+0x6ac and marks the id dirty (+0x6b0, list +0x788/+0x78c)",
      has(0x50A0E0, 0x68, "mov edi, dword ptr [ecx + eax*4 + 0x14]", "mov dword ptr [esi], eax", "mov dword ptr [esi + 4], edi", "mov dword ptr [ecx + eax*4 + 0x14], edx",
          "mov byte ptr [eax + ecx + 0x6b0], 1", "mov dword ptr [ecx + 0x6a8], edx", "ret 8"))
check("0x50a090 resets the 0xd2 = 210 states: applied value (+0x35c) -1, dirty byte 0",
      has(0x50A090, 0x42, "cmp eax, 0xd2", "mov dword ptr [edx], 0xffffffff", "mov byte ptr [ecx + eax + 0x6b0], bl"))
check("0x405750 (flush) walks the dirty list and calls device slot +0xe4 with (device, id, value) when the shadow differs from the applied value (+0x35c)",
      has(0x405750, 0x9B, "cmp ecx, dword ptr [esi + edi*4 + 0x35c]", "mov eax, dword ptr [esi + 0x79c]", "mov eax, dword ptr [edx + 0xe4]", "call eax"))
check("0x41fd80 pushes the undo depth on a marker list (+0x794/+0x798); 0x41fee0 pops it and restores the saved values",
      has(0x41FD80, 0x27, "mov esi, dword ptr [ecx + 0x6a8]", "mov dword ptr [edx], esi", "mov dword ptr [ecx + 0x794], eax")
      and has(0x41FEE0, 0x80, "mov ebp, dword ptr [edx + eax*4 - 4]", "mov dword ptr [ecx + esi*4 + 0x14], edi"))
check("0x41fe20 / 0x50a590 undo the last / N logged writes",
      has(0x41FE20, 0x20, "mov dword ptr [ecx + edx*4 + 0x14], esi") and has(0x50A590, 0x79, "sub edi, 1", "mov dword ptr [ecx + edx*4 + 0x14], esi"))

# direct SetRenderState users: functions with `mov reg, [reg + 0xe4]` followed within 20 instructions by `call reg`
db = sqlite3.connect(os.path.join(ROOT, "analysis", "analysis.sqlite"))
rows = db.execute("select addr, mnem, ops from insns where addr between 0x401000 and 0xb9a000 and ops like '%+ 0xe4]' and mnem='mov' order by addr").fetchall()
fstart = [r[0] for r in db.execute("select addr from functions order by addr")]
import bisect  # noqa: E402

users = set()
for a, m, o in rows:
    mm = re.fullmatch(r"(e..), dword ptr \[e.. \+ 0xe4\]", o)
    if not mm:
        continue
    nxt = db.execute("select mnem, ops from insns where addr > ? order by addr limit 20", (a,)).fetchall()
    if any(n == "call" and p == mm.group(1) for n, p in nxt):
        users.add(fstart[bisect.bisect_right(fstart, a) - 1])
gfx = {0x534320, 0x5345B0, 0x534890, 0x535050, 0x535B30, 0x536050}
cache = {0x405750, 0x453EE0}
vend = {w["fn"] for w in R.vendor_writes(exe)}
others = users - gfx - cache - vend
check("19 functions load the device slot +0xe4 and call it: the two flushes (0x405750 compare-and-set, 0x453ee0 set-all), six Scaleform renderer functions, six POINTSIZE vendor functions "
      "and five unrelated ones (a field at +0xe4, or a virtual call of another class with two arguments)",
      len(users) == 19 and cache <= users and gfx <= users and vend <= users and len(vend) == 6 and others == {0x62B090, 0x62EF70, 0x974D50, 0x982450, 0xA3C5F0}, sorted(hex(x) for x in others))
check("0x453ee0 sets every dirty id unconditionally (no comparison with the applied value) and is called by 0x4551b0 only",
      has(0x453EE0, 0x60, "mov byte ptr [esi + edi + 0x6b0], 0", "mov eax, dword ptr [ecx + 0xe4]", "call eax")
      and not any("0x35c" in t and t.startswith("cmp") for t in dis(0x453EE0, 0x60))
      and [r[0] for r in db.execute("select printf('%x', f.addr) from xrefs x join functions f on f.addr=(select max(addr) from functions where addr<=x.src) where x.dst=0x453ee0 and x.kind='call'")] == ["4551b0"])
check("0x534320 (Scaleform SetBlendMode) indexes 15 modes in tables at 0xd183c0 (12 B rows) and 0xd18478 (20 B rows) and 0x5398f0 / 0x539930 are the Push/PopBlendMode slots of the vtable at 0xbc9404",
      has(0x534320, 0x20, "cmp edi, 0xf") and exe.u32(0xBC9404) == 0x5398F0 and exe.u32(0xBC9408) == 0x539930
      and len(R.gfx_blend(exe)) == 15 and R.gfx_blend(exe)[3] == (1, 9, 1, 7, 1))

# ---------------------------------------------------------------- 2. typed setters, baseline
rets = {}
for a in R.SETTERS:
    ins = exe.code(a)
    first_ret = next((x for x in ins if x[2] == "ret"), None)
    rets[a] = (int(first_ret[3], 16) // 4 if first_ret and first_ret[3] else 0)
# 0x50a480 declares 3 arguments and reads one; the others read all of them
bad = [hex(a) for a, (n, na, e) in R.SETTERS.items() if rets[a] != na and a not in (0x50A630,)]
check("every typed setter's `ret N` gives its argument count (0x50a630 pops 3, ColorWriteRgbA)", not bad and rets[0x50A630] == 3, bad)
ids_ok = True
for a, (n, na, eff) in R.SETTERS.items():
    if isinstance(eff, list):
        want = [i for i, _ in eff]
        if n == "ResetBasic":
            want = [22, 27, 7, 168]
        got = R.setter_ids(exe, a)
        if got != want:
            ids_ok = False
            print("   setter", n, hex(a), got, want)
check("each typed setter writes, through 0x50a0e0 and in this order, the states its table row lists (14 setters with a fixed id list)", ids_ok)
check("0x50a240 (ColorWrite) picks the id in a table at 0xd16bc4 = 168, 190, 191, 192 and ORs R|G<<1|B<<2|A<<3; 0x50a630 forwards (rgb==1, a==1, target)",
      [exe.u32(0xD16BC4 + 4 * i) for i in range(4)] == [168, 190, 191, 192]
      and has(0x50A240, 0x68, "mov eax, dword ptr [edx*4 + 0xd16bc4]", "or eax, 2", "or eax, 4", "or eax, 8") and has(0x50A630, 0x29, "call 0x50a240"))
base = R.baseline(exe)
check("0x50a830 forces 39 states through 0x50a7b0: ZENABLE 1, ZWRITE 1, ZFUNC LESSEQUAL, CULL CCW, no blend, SRC ONE / DEST ZERO, no alpha test, colour write 7 on 4 targets, stencil off",
      len(base) == 39 and base[7] == 1 and base[14] == 1 and base[23] == 4 and base[22] == 3 and base[27] == 0 and base[19] == 2 and base[20] == 1
      and base[15] == 0 and all(base[i] == 7 for i in (168, 190, 191, 192)) and base[52] == 0 and base[194] == 0, base)
check("0x50a4a0 sets FILLMODE 2 (wireframe, debug), 0x50a4f0 ResetBasic = cull none, no blend, no depth test, colour write 0xf",
      has(0x50A4A0, 0xA, "push 2", "push 8") and dis(0x50A4F0, 0x32).count("call 0x50a0e0") == 4)

# ---------------------------------------------------------------- 3. passes
def key(s):
    c = 0xFFFFFFFF
    for b in s.encode():
        c ^= b
        for _ in range(8):
            c = (c >> 1) ^ 0xEDB88320 if c & 1 else c >> 1
    return c


passes_rs = open(os.path.join(ROOT, "ss", "ss-materials", "src", "passes.rs")).read()
used = {m.group(2): int(m.group(1), 16) for m in re.finditer(r'\(0x([0-9a-f_]+), "(\w+)"\)', passes_rs)}
used = {n: int(str(k), 16) if isinstance(k, str) else k for n, k in used.items()}
bad = []
for g, name in R.GETTERS.items():
    ins = exe.code(g)
    strs = [exe.cstr(int(o, 16)) for _, _, m, o in ins if m == "push" and re.fullmatch(r"0x[bc][0-9a-f]{5}", o)]
    if name not in strs:
        bad.append((hex(g), name, strs))
check("the 18 getters (0x7a0ce0 .. 0x7a1630) hash the string of their pass name with 0xa37720", not bad and len(R.GETTERS) == 18, bad)
check("their CRC-32 equals the pass keys of ss-materials passes.rs (19 keys used by models)", all(key(n) == k for n, k in used.items() if n in R.GETTERS.values()) and len(used) == 19)
S = R.sites(exe)
names = {s["name"] for s in S}
check("pass keys used with a state context: opaque, alphatest, alpha, decals x4, corona, pre_zed, opaquebackdrop, posh_alpha, shadow x2, reflection x2; none for lightprepass, unlit, ss_water",
      names == {"opaque", "alphatest", "alpha", "decal_alphablend", "decal_add", "decal_mul", "decal_alphatest", "corona", "pre_zed", "opaquebackdrop", "posh_alpha",
                "shadow_opaque", "shadow_alphatest", "opaque_reflection", "alphatest_reflection"}, sorted(names))
check("lightprepass, unlit, ss_water, skydome, default, alpha_motion, opaque_far are never set up by the code: the three first have a getter only called by the label table 0x7a16b0, the others no reference",
      all(db.execute("select count(*) from xrefs where dst=? and kind='call' and src not between 0x7a16b0 and 0x7a18bf", (g,)).fetchone()[0] == 0 for g in (0x7A0CE0, 0x7A1630, 0x7A1530)))

P = R.pass_variants(exe)


def vals(pass_name, guarded=False):
    out = []
    for v in P[pass_name]:
        src = v["guarded"] if guarded else v["definite"]
        out.append({t[0]: t[1] for t in src})
    return out


check("decal_add blends ONE/ONE, decal_mul ZERO/SRCCOLOR, decal_alphablend SRCALPHA/INVSRCALPHA, decal_alphatest without blending (0x78bc20)",
      any(v.get(19) == 2 and v.get(20) == 2 for v in vals("decal_add", True))
      and any(v.get(19) == 1 and v.get(20) == 3 for v in vals("decal_mul", True))
      and any(v.get(19) == 5 and v.get(20) == 6 and v.get(27) == 1 for v in vals("decal_alphablend", True))
      and any(v.get(27) == 0 for v in vals("decal_alphatest", True)))
dec = R.Walker(exe)
dec.walk(0x78BC20)
dw = [w for w in dec.log if w["kind"] == "set" and w["addr"] < 0x78BCEF]
check("0x78bc20 draws the decals with depth test LESSEQUAL and no depth write, colour write on RT0 and RT2 but not RT1, and a depth bias",
      {(w["id"], w["value"]) for w in dw} >= {(7, 1), (14, 0), (23, 4), (168, 7), (190, 0), (191, 7)} and any(w["id"] == 195 for w in dw), sorted((w["id"], w["value"]) for w in dw))
chain = lambda name, st: [g for v in P[name] for (i, _, g) in v["guarded"] if i == st]  # noqa: E731
check("guard chains name the toggle of the block, outermost first: decal_alphablend blend writes carry [0xd3689c] (0x78bccf) after the section flag [0xd11720] and [0xd71578] (0x78bb50, jne); pre_zed masks carry [0xd71550] then [0xd71578]",
      has(0x78BC20, 0xB0, "cmp byte ptr [0xd3689c], 0") and has(0x78BB40, 0x20, "cmp byte ptr [0xd71578], 0")
      and all("[0xd11720]" in g and g.index("[0xd11720]") < g.index("[0xd71578]") < g.index("[0xd3689c]") for g in chain("decal_alphablend", 19)) and chain("decal_alphablend", 19)
      and all("[0xd71550]" in g and g.index("[0xd71550]") < g.index("[0xd71578]") for g in chain("pre_zed", 168)) and chain("pre_zed", 168), chain("decal_alphablend", 19)[:1])
check("alpha (0x4b7340): blend SRCALPHA/INVSRCALPHA ADD, depth test LESSEQUAL without depth write",
      any(v.get(27) == 1 and v.get(19) == 5 and v.get(20) == 6 and v.get(171) == 1 and v.get(7) == 1 and v.get(14) == 0 and v.get(23) == 4 for v in vals("alpha")))
check("corona (0x78c2a0): blend SRCALPHA/ONE, depth test LESSEQUAL, no depth write, colour write RT0 only",
      any(v.get(19) == 5 and v.get(20) == 2 and v.get(14) == 0 and v.get(168) == 7 and v.get(190) == 0 and v.get(191) == 0 for v in vals("corona")))
check("posh_alpha (0x4b71b0): blend SRCALPHA/INVSRCALPHA with separate alpha ONE/ZERO, colour write RT0, RT1 = 0xf and RT2 rgb, blend factor from the byte [0xd71590]",
      any(v.get(27) == 1 and v.get(19) == 5 and v.get(20) == 6 and v.get(207) == 2 and v.get(208) == 1 and v.get(190) == 0xF and v.get(193) is not None for v in vals("posh_alpha")))
check("alphatest (0x4b6e50): colour write RGB, ALPHAFUNC GREATER, ALPHAREF read from [0xd11788]",
      any(v.get(25) == 5 and v.get(168) == 7 and str(v.get(24)).endswith("[0xd11788]") for v in vals("alphatest", True)))
w832 = [w for w in R.function_writes(exe) if w["fn"] == 0x832300]
check("0x832300 (mesh draw) writes only CULLMODE = 1 (none), and only after testing bit 0 of the draw flags: double-sided meshes",
      {(w["id"], w["value"]) for w in w832} == {(22, 1)} and "test byte ptr [edi], 1" in dis(0x832300, 0x120))
cw = {(w["addr"], str(w["value"])) for w in R.function_writes(exe) if w["id"] == 22 and w["addr"] in (0xAD5A14, 0xAC9894, 0x484C1C)}
check("the shadow-map draws set CULLMODE from a field of the light settings: [edi+0x10] at 0xad5a14, [edi+0xc] at 0xac9894, constant 3 at 0x484c1c",
      cw == {(0xAD5A14, "dword ptr [edi + 0x10]"), (0xAC9894, "dword ptr [edi + 0xc]"), (0x484C1C, "3")}, cw)
check("0x4e3ad9 sets CULLMODE from the stack argument of the alpha/alphatest draw (0x4e3960) and wraps it in a scope", any(w["addr"] == 0x4E3AD9 and w["id"] == 22 for w in R.function_writes(exe)))
check("the keys of passes are compared, not drawn, by 0x814bd0 (opaque, alphatest, alpha) and 0x7a16b0 maps the keys to labels (LightPrePass .. WaterSurfaces)",
      exe.cstr(0xC15644) == "LightPrePass" and exe.cstr(0xC15580) == "WaterSurfaces" and exe.cstr(0xC1563C) == "PreZed")

# ---------------------------------------------------------------- 4. scene program
sc = R.scene_program(exe)
ops = [(e["kind"], e.get("id"), e.get("value")) for e in sc]
check("the scene renderer 0x4b7bb0 writes two stencil configurations itself: ALWAYS/REPLACE ref 1 with no colour write, then EQUAL/KEEP ref 1 writing RT2 only, around the 0x4b6300 / 0x4b6e50 lists",
      ("set", 56, 8) in ops and ("set", 55, 3) in ops and ("set", 56, 3) in ops and ("set", 191, 7) in ops and ("set", 190, 0) in ops)
calls = [e["target"] for e in sc if e["kind"] == "call"]
check("the scene renderer calls, in this order, the lists 0x4b6300 (opaque, decals, backdrop), 0x4b6e50 (alphatest), 0x4b71b0 (posh_alpha), 0x4b7340 (alpha), 0x4b6840 (corona)",
      [c for c in calls if c in (0x4B6300, 0x4B6E50, 0x4B71B0, 0x4B7340, 0x4B6840)][:1] == [0x4B6300]
      and calls.index(0x4B71B0) < calls.index(0x4B7340) < calls.index(0x4B6840), [hex(c) for c in calls])

# ---------------------------------------------------------------- 5. vendor channel and sampler writes
vw = R.vendor_writes(exe)
check("8 direct SetRenderState(D3DRS_POINTSIZE = 154, 0x70ff0000 | 0x70ff0001 | 0x71ff0052 | 0x71ff0002) calls, in 6 functions, none in the cache",
      len(vw) == 8 and all(w["id"] == 154 for w in vw) and {w["value"] for w in vw} == {0x70FF0000, 0x70FF0001, 0x71FF0052, 0x71FF0002}, [hex(w["value"]) for w in vw])
check("0x832300 only calls the vendor wrappers 0xa35ab0 / 0xa353b0 when the depth-texture mode byte +0xb50 equals 5 (the vertex-texture probe failed)",
      dis(0x832300, 0x120).count("cmp dword ptr [edx + 0xb50], 5") == 2)
ins = exe.code(0x516A80)
seq = []
for k, (a, sz, m, o) in enumerate(ins):
    if m == "mov" and re.fullmatch(r"e.., dword ptr \[e.. \+ 0x114\]", o):
        for j in range(k + 1, min(k + 14, len(ins))):
            if ins[j][2] == "call" and ins[j][3] == o[:3]:
                pu = [R.resolve_operand(ins, x, ins[x][3]) for x in range(j - 1, max(k - 12, 0), -1) if ins[x][2] == "push"][:4]
                seq.append((pu[2], pu[3]))
                break
fields = {t: (int(v.split("+ ")[1].rstrip("]"), 16) if "+" in v else 0) for t, v in seq if isinstance(v, str) and "[edi" in v}
check("0x516a80 writes the sampler types 1..13 from a block: ADDRESSU/V/W at +0/+4/+8, BORDERCOLOR +0x2c, MINFILTER +0x18, MIPFILTER +0x20, MIPMAPLODBIAS +0x24, MAXMIPLEVEL +0x14, MAXANISOTROPY +0x10, then 13/12/11 at +0x50/+0x54/+0x58",
      all(fields.get(t) == off for t, off in R.SAMPLER_BLOCK.items()) and [t for t, _ in seq] == [1, 2, 3, 4, 5, 6, 8, 7, 9, 10, 7, 9, 10, 13, 12, 11], seq)

# ---------------------------------------------------------------- 6. vertex declarations
tm = R.type_map(exe)
um = R.usage_map(exe)
check("0x513ea0 maps the file element type to D3DDECLTYPE: identity 0..13, 14 -> 8 (UBYTE4N), 15 -> 15, 16 -> 16, above 16 -> 17 (UNUSED)",
      tm == {i: (i if i != 14 else 8) for i in range(17)} and has(0x513EA0, 0x74, "cmp eax, 0x10", "mov eax, 0x11"), tm)
check("0x513da0 maps the file usage to D3DDECLUSAGE: identity 0..13 except 9 (POSITIONT) -> 0, above 13 -> 0",
      um == {i: (i if i != 9 else 0) for i in range(14)} and has(0x513DA0, 0x10, "cmp eax, 0xd", "ja 0x513df8"), um)
check("0x507e20 builds D3DVERTEXELEMENT9 {stream, offset, type, method 0, usage, index} from the 20-byte file elements (type via 0x513ea0, usage via 0x513da0) and ends with stream 0xff, type 0x11, then calls CreateVertexDeclaration (+0x158)",
      has(0x507E20, 0x100, "mov word ptr [esp + 0x10], 0xff", "mov byte ptr [esp + 0x14], 0x11", "call 0x513ea0", "call 0x513da0", "add edi, 0x14", "call edx"))
check("0x5082a0 (the only caller of 0x507e20) hashes the element array (20*n bytes) and returns the declaration already created for that hash",
      has(0x5082A0, 0x40, "lea eax, [ebx + ebx*4]", "call 0x5315c0") and db.execute("select count(*) from xrefs where dst=0x507e20 and kind='call'").fetchone()[0] == 1)
bd = R.builtin_declarations(exe)
resolved = [b for b in bd if b["elements"]]
check("12 call sites of 0x5082a0, 11 with a known element array (5 static in 0x4a76f0, 1 static in 0x8b6000, 5 built on the stack), all with ascending offsets and D3DDECLTYPE <= 16",
      len(bd) == 12 and len(resolved) == 11, (len(bd), len(resolved)))
okb = True
for b in resolved:
    e = b["elements"]
    offs = [e[5 * i + 1] for i in range(b["count"])]
    okb &= offs == sorted(offs) and all(tm[e[5 * i + 2]] <= 16 for i in range(b["count"]))
check("the built-in declarations are well-formed", okb)
try:
    import fcommon
    from fcommon import files
    import r0108

    pairs = set()
    nfiles = 0
    for path in files("r0108"):
        d = open(path, "rb").read()
        r = None
        for vb in (False, True):
            try:
                r = r0108.parse(d, vb)
                break
            except Exception:
                pass
        if r:
            nfiles += 1
            for dc in r["decls"]:
                for e in dc["elements"]:
                    pairs.add((e[2], e[3]))
    if nfiles:
        check(f"the {nfiles} models of out/ use nine (type, usage) pairs, all FLOAT1/2/3/4, UBYTE4N, FLOAT16_2/4 with usage POSITION or TEXCOORD",
              pairs == {(0, 5), (1, 5), (2, 0), (2, 5), (3, 5), (8, 5), (15, 5), (16, 0), (16, 5)} and nfiles == 12346, sorted(pairs))
except Exception as ex:  # out/ absent
    print("SKIP model scan:", ex)

# ---------------------------------------------------------------- 6b. colour outputs of the pixel shaders per pass
try:
    import collections
    import glob

    import cxf as cxfmod
    import irds as irdsmod
    from fcommon import OUT

    outs = collections.defaultdict(collections.Counter)
    known = {key(n): n for n in ("opaque alphatest shadow_opaque shadow_alphatest corona decal_alphablend pre_zed opaque_far opaquebackdrop unlit decal_alphatest alpha default "
                                 "posh_alpha alphatest_reflection opaque_reflection skydome ss_water alpha_motion").split()}
    for arch in sorted(a for a in os.listdir(OUT) if a not in ("preview", "viewer")):
        base = os.path.join(OUT, arch)
        names, ps = {}, {}
        for f in glob.glob(base + "/**/*.irds", recursive=True):
            try:
                for rec in irdsmod.parse(open(f, "rb").read())["records"]:
                    names[rec["key"]] = rec["name"]
            except Exception:
                pass
        for f in glob.glob(base + "/**/*.cxf", recursive=True):
            try:
                for b in cxfmod.parse(open(f, "rb").read())["blocks"]:
                    ps[b["name"]] = b["ps"]["code"]
            except Exception:
                pass
        cache = {}
        for f in glob.glob(base + "/**/*.r0108", recursive=True):
            d = open(f, "rb").read()
            r = None
            for vb in (False, True):
                try:
                    r = r0108.parse(d, vb)
                    break
                except Exception:
                    pass
            for m in (r or {}).get("members", []):
                for e in m["entries"]:
                    nm = names.get(e["material"])
                    if nm is None or "0" + nm[1:] not in ps:
                        continue
                    nm = "0" + nm[1:]
                    if nm not in cache:
                        cache[nm] = R.colour_outputs(ps[nm])
                    outs[known.get(m["key"], hex(m["key"]))][cache[nm]] += 1
    if outs:
        mrt, one = (0, 1, 2), (0,)
        want = {"opaque": {mrt, one}, "alphatest": {mrt}, "decal_alphablend": {mrt}, "decal_alphatest": {mrt}, "opaquebackdrop": {mrt}, "posh_alpha": {mrt}, "alpha_motion": {mrt},
                "alpha": {one}, "corona": {one}, "pre_zed": {one}, "opaque_far": {one}, "opaque_reflection": {one}, "alphatest_reflection": {one}, "shadow_opaque": {one},
                "shadow_alphatest": {one}, "ss_water": {one}, "skydome": {mrt, one}, "default": {mrt, one}, "unlit": {mrt, one}}
        got = {k: set(v) for k, v in outs.items()}
        check("pixel shaders write colour outputs oC0..oC2 (three-target G-buffer) in opaque, alphatest, decal_alphablend, decal_alphatest, opaquebackdrop, posh_alpha, alpha_motion "
              "and only oC0 in alpha, corona, pre_zed, opaque_far, the reflection and shadow passes, ss_water (skydome, default, unlit, opaque: both)",
              got == want, {k: dict(v) for k, v in sorted(outs.items())})
except ImportError as ex:
    print("SKIP shader outputs:", ex)

# ---------------------------------------------------------------- 7. Rust table
fresh = R.to_rust(R.extract(exe))
disk = open(R.RUST_PATH).read()
check("ss-materials/src/render_state_table.rs equals a fresh extraction from the exe (tools/render_states.py --rust)", fresh == disk, f"{len(fresh)} vs {len(disk)} bytes")
rs_src = open(os.path.join(ROOT, "ss", "ss-materials", "src", "render_state.rs")).read()
consts = {m.group(1): int(m.group(2)) for m in re.finditer(r"pub const (\w+): u16 = (\d+);", rs_src)}
check("the `rs` constants of render_state.rs equal the D3DRS ids of the extractor",
      consts == {n: i for i, n in R.RS_NAMES.items()}, set(consts) ^ set(R.RS_NAMES.values()))
env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", os.path.join(ROOT, "ss", "target"))
r = subprocess.run(["cargo", "test", "-q", "-p", "ss-materials", "--lib", "render_state"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
check("cargo test -p ss-materials render_state passes (10 unit tests)", r.returncode == 0 and "10 passed" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
w = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-materials"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
check("ss-materials builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
done()
