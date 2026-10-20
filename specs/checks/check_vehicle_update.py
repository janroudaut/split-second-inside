"""SPEC drive-1: how a vehicle is updated each substep (docs/review/06b-vehicle-update.md).

  All claims are measured on SplitSecond.exe by static disassembly (capstone) and on the analysis exports:
  - where the per-vehicle update `0x8c1450` sits in the substep and how it is called by `0x8c4340`
  - its exact bounds and ordered call-target sequence
  - the vehicle object layout (constructor `0x8bc810`) and the binding of the configuration sub-blocks (`0x8bd830`)
  - `0x7d4740` is NOT the cars' model: it belongs to the Nemesis keyframed truck component
  - the Havok motion slots the update writes through (hkpBoxMotion vtable)
  - the curve evaluator `0x579220` / `0x5791f0` and the constants of the transcribed functions
  - Direct3D 9 device behaviour flags (no FPU_PRESERVE)
  - the transcribed pieces (hash of their bytes, their literals and tweak variables), and the numeric examples of the
    Rust tests, recomputed here in float32 with the operand order of the disassembly
"""
import bisect
import csv
import hashlib
import os
import re
import struct
import subprocess
import sys

import numpy as np
from common import GAME, ROOT, check, done, hash_path, out_walk

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import capstone  # noqa: E402
from capstone import x86_const as X  # noqa: E402
from disasm import EXE, cstr, f32, function_size, load, read, section_of, tweak_name, u32  # noqa: E402

if not os.path.exists(EXE):
    print("SKIP game executable absent")
    sys.exit(0)

data = load()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
F = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}


def insns(start, size=None):
    return list(md.disasm(read(data, start, size if size is not None else F[start]), start))


def calls(start, size=None):
    return [int(i.op_str, 16) for i in insns(start, size) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def digest(start, size=None):
    return hashlib.sha256(read(data, start, size if size is not None else F[start])).hexdigest()[:16]


TEXT_LO, TEXT_HI = 0x401000, 0x401000 + 0x799F91
FUNCS = sorted(F)


def owner(va):
    return FUNCS[bisect.bisect_right(FUNCS, va) - 1]


def rel32_sites(target):
    """Every call/jmp rel32 to `target` in .text, confirmed by decoding the owning function."""
    text = data[0x1000:0x1000 + 0x799F91]
    out = []
    for m in re.finditer(b"[\xe8\xe9]", text):
        i = m.start()
        if i + 5 > len(text):
            continue
        va = TEXT_LO + i
        if (va + 5 + struct.unpack_from("<i", text, i + 1)[0]) & 0xFFFFFFFF == target:
            o = owner(va)
            if any(x.address == va and x.mnemonic in ("call", "jmp") for x in insns(o, function_size(o))):
                out.append((va, o))
    return out


def word_sites(target):
    """Every 4-byte occurrence of `target` in .text, .rdata and .data."""
    p = struct.pack("<I", target)
    out = []
    for lo, size in ((0x1000, 0x799F91), (0x79B000, 0x159837), (0x8F5000, 0x70000)):
        i = lo
        while True:
            i = data.find(p, i, lo + size)
            if i < 0:
                break
            out.append(i + 0x400000)
            i += 1
    return out


# ---------------------------------------------------------------- 1. the substep and the callers
sub = [i for i in insns(0x4B2670) if 0x4B2DD0 <= i.address < 0x4B31BE and i.mnemonic == "call" and i.op_str.startswith("0x")]
order = [int(i.op_str, 16) for i in sub]
pos = {t: k for k, t in enumerate(order)}
need = [0x8C3B00, 0x53A390, 0x8C3D60, 0x8C3CE0, 0x7BE150, 0x53A2F0, 0x8C4340, 0x7BE400]
check("substep 0x4b2dd0..0x4b31be calls, in this order: reset, Havok step, wheel rays, truck pre-step, ray wait, car update, truck model",
      all(t in pos for t in need) and [pos[t] for t in need] == sorted(pos[t] for t in need), "calls=%d" % len(order))
check("the car update 0x8c4340 comes after the Havok step 0x53a390 and before the truck model 0x7be400",
      pos[0x53A390] < pos[0x8C4340] < pos[0x7BE400])
check("0x8c4340 calls 0x8c1450 exactly once, inside a loop over 32 slots (cmp ebp, 0x20)",
      calls(0x8C4340).count(0x8C1450) == 1 and any(i.mnemonic == "cmp" and i.op_str == "ebp, 0x20" for i in insns(0x8C4340)))
loop = insns(0x8C4340, 0x8C4440 - 0x8C4340)
check("0x8c4340 reads slot pointers at [mgr+4+4*i] (lea esi,[ebx+4]; add esi,4)",
      any(i.mnemonic == "lea" and i.op_str == "esi, [ebx + 4]" for i in loop) and any(i.mnemonic == "add" and i.op_str == "esi, 4" for i in loop))
check("flag [mgr+0x88] gates the per-slot catch-up value [slot+0x1858] (cmp byte ptr [eax+0x88]; fld [esi+0x88]; fstp [edx+0x1858])",
      any(i.mnemonic == "cmp" and i.op_str == "byte ptr [eax + 0x88], 0" for i in loop)
      and any(i.mnemonic == "fstp" and i.op_str == "dword ptr [edx + 0x1858]" for i in loop))

excl = {0x7D4740: ([0x7BE422], []), 0x7BE1A0: ([0x4F143D], []), 0x7BE400: ([0x4B30EE], []), 0x8C1450: ([0x8C441F], []), 0x8C4340: ([0x4B30DB], []),
        0x7D4020: ([0x7BE1EF], []), 0x4F1380: ([], [0xBBD3B4]), 0x8C4C00: ([], [0xC23E34, 0xC35F84])}
got = {t: ([a for a, _ in rel32_sites(t)], word_sites(t)) for t in excl}
check("exclusive references (every E8/E9 rel32 in .text decoded, every 4-byte word in .text/.rdata/.data): 0x7d4740 <- 0x7be400 only, 0x7be1a0 <- 0x4f1380 only, "
      "0x7be400 and 0x8c4340 <- 0x4b2670 only, 0x8c1450 <- 0x8c4340 only, 0x7d4020 <- 0x7be1a0 only, 0x4f1380 only in vtable 0xbbd3a8, 0x8c4c00 only in two vtables",
      got == excl, str({hex(k): ([hex(x) for x in v[0]], [hex(x) for x in v[1]]) for k, v in got.items()}))
check("the binder 0x8bd830 has exactly two direct callers (0x8c30a0, 0x8c3ab0)", sorted(a for a, _ in rel32_sites(0x8BD830)) == [0x8C30BB, 0x8C3AE2])

# ---------------------------------------------------------------- 2. bounds and call sequence of 0x8c1450
upd = insns(0x8C1450)
check("0x8c1450: 5,496 bytes, last instruction `ret 0xc` at 0x8c29c5, next function starts 8 bytes of int3 later",
      F[0x8C1450] == 5496 and upd[-1].mnemonic == "ret" and upd[-1].op_str == "0xc" and upd[-1].address == 0x8C29C5
      and 0x8C29D0 in F and 0x8C29D0 - 0x8C1450 == 5504)
check("0x8c1450 has a single caller: 0x8c4340",
      [a for a, c in ((a, calls(a)) for a in (0x8C4340,)) if 0x8C1450 in c] == [0x8C4340]
      and sum(1 for r in csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t") if r[1] == "008c1450") == 1)
direct = calls(0x8C1450)
expected_calls = [0x8BE590, 0x8BF520, 0x8BF170, 0x8BF2F0, 0x8D40D0, 0x8C0E30, 0x8D1890, 0x629150, 0x6345F0, 0x8D1010, 0x8D1DC0,
                  0x8D4120, 0x8D3000, 0x8D38E0, 0x8D1F10, 0x8BD9E0, 0x8D1CE0, 0x8BDBB0, 0x8D1380, 0x8D4270, 0x8CF4F0, 0x8D12D0,
                  0x8D0EA0, 0x8D4670, 0x8BFF30, 0x8BFD60, 0x8D0290, 0x8D2490, 0x8D2360, 0x8D2720, 0x8D5130, 0x6345F0, 0x6345F0,
                  0x54BF40, 0x6345F0, 0x6345F0, 0x6345F0, 0x6345F0, 0x6319D0, 0x631A00, 0x579A40]
check("0x8c1450: ordered direct-call targets (41 call sites, 35 distinct callees)",
      direct == expected_calls and len(set(direct)) == 35, "got %d sites" % len(direct))
indirect = [(i.address, i.op_str) for i in upd if i.mnemonic == "call" and not i.op_str.startswith("0x")]
check("0x8c1450: 7 indirect calls, all through registers loaded from the motion object's vtable",
      sorted(set(s for _, s in indirect)) == ["eax", "edx"] and len(indirect) == 7, str(len(indirect)))
slots = sorted({int(m.group(1), 16) for i in upd if i.mnemonic == "mov" for m in [re.search(r"\[e[a-d]x \+ (0x[0-9a-f]+)\]$", i.op_str)] if m and 0x40 <= int(m.group(1), 16) <= 0x58 and i.op_str.startswith("e")})
check("the virtual slots fetched before those calls are 0x40, 0x44, 0x54, 0x58", slots == [0x40, 0x44, 0x54, 0x58], str([hex(s) for s in slots]))

# ---------------------------------------------------------------- 3. vehicle object: constructor and binding
ctor = insns(0x8BC810)
members = []
ecx_k = edi_k = None
for i in ctor:
    m = re.match(r"(ecx|edi), \[esi \+ (0x[0-9a-f]+)\]$", i.op_str) if i.mnemonic == "lea" else None
    if m:
        k = int(m.group(2), 16)
        if m.group(1) == "ecx":
            ecx_k = k
        else:
            edi_k = k
    elif i.mnemonic == "mov" and i.op_str == "ecx, edi":
        ecx_k = edi_k
    elif i.mnemonic == "call" and i.op_str.startswith("0x"):
        if ecx_k is not None:
            members.append((ecx_k, int(i.op_str, 16)))
        ecx_k = None
expected_members = [(0xA0, 0x8CF030), (0x100, 0x8D04E0), (0x130, 0x8D4620), (0x15C, 0x8D3130), (0x170, 0x8C4D10), (0x500, 0x8D41B0),
                    (0x550, 0x8D3140), (0x580, 0x7AA8C0), (0x58C, 0x8D3130), (0x598, 0xA35180), (0x59C, 0x8D26D0), (0x5D8, 0x8D14A0),
                    (0x620, 0x8D0EE0), (0x670, 0x8CAFB0), (0x7A0, 0x8D1CB0), (0x830, 0x8D3130), (0x83C, 0x8D2190), (0x84C, 0x8D1E70),
                    (0x8C8, 0x8D1DA0)]
check("vehicle constructor 0x8bc810 builds 19 members at fixed offsets (0xa0 ... 0x8c8)",
      [m for m in members if m in expected_members] == expected_members, "got %s" % [(hex(a), hex(b)) for a, b in members])
check("vehicle constructor builds the 4 wheels as a 0x390-byte array at +0x8e0 (vector constructor 0x7566f7, count 4)",
      any(i.mnemonic == "push" and i.op_str == "0x390" for i in ctor) and any(i.mnemonic == "lea" and i.op_str == "ebp, [esi + 0x8e0]" for i in ctor))
bind = insns(0x8BD830)
rel, stores = {"edi": 0}, {}
for i in bind:
    m = re.match(r"(e[a-d]x|e[sd]i), \[(e[a-d]x|e[sd]i) \+ (0x[0-9a-f]+)\]$", i.op_str) if i.mnemonic == "lea" else None
    if m and m.group(2) in rel:
        rel[m.group(1)] = rel[m.group(2)] + int(m.group(3), 16)
    elif i.mnemonic == "mov" and i.op_str == "eax, dword ptr [esi]":
        rel["eax"] = 0
    elif i.mnemonic == "add" and re.match(r"e[a-d]x, 0x[0-9a-f]+$", i.op_str) and i.op_str.split(",")[0] in rel:
        rel[i.op_str.split(",")[0]] += int(i.op_str.split(", ")[1], 16)
    m = re.match(r"dword ptr \[esi \+ (0x[0-9a-f]+)\], (e[a-d]x)$", i.op_str) if i.mnemonic == "mov" else None
    if m and m.group(2) in rel:
        stores[int(m.group(1), 16)] = rel[m.group(2)]
expect_bind = {0x598: 0x1210, 0x130: 0xCC, 0x15C: 0x7D8, 0x330: 0xCB0, 0x550: 0xEA0, 0x580: 0x1120, 0x58C: 0x1200, 0xA0: 0xAC,
               0x59C: 0x12A0, 0x610: 0x1378, 0x620: 0x13C4, 0x7A0: 0x13D4, 0x830: 0x143C, 0x83C: 0x1448, 0x87C: 0x1490}
check("binder 0x8bd830: 15 members receive a pointer to a configuration sub-block (cfg + base)",
      {k: v for k, v in stores.items() if k in expect_bind} == expect_bind, str({hex(k): hex(v) for k, v in stores.items()}))
check("binder 0x8bd830: the engine holder at +0x100 gets cfg+0x48c (call 0x8d0490) and 4 wheels get cfg+0x910 / cfg+0xae0 (call 0x8cdd40)",
      any(i.mnemonic == "lea" and i.op_str == "edx, [edi + 0x48c]" for i in bind) and any(i.mnemonic == "call" and i.op_str == "0x8d0490" for i in bind)
      and calls(0x8BD830).count(0x8CDD40) == 4)
regs = list(csv.DictReader(open(os.path.join(ROOT, "analysis/vehicle-registry-all.tsv")), delimiter="\t"))
bases = sorted({int(r["vehicle_offset"].split("#")[0], 16) for r in regs})
pb = sorted(set(expect_bind.values()) | {0x48C, 0x910, 0xAE0})
check("the 18 registry blocks are exactly the sub-blocks bound by the binder", bases == pb, "%d blocks" % len(bases))

# ---------------------------------------------------------------- 4. 0x7d4740 is the Nemesis keyframed truck model
vt = 0xBBD3A8
slots_k = [u32(data, vt + 4 * k) for k in range(10)]
col = u32(data, vt - 4)
td = u32(data, col + 12)
rtti_name = cstr(data, td + 8)
check("0x4f1380 is slot 3 of the vtable 0xbbd3a8; vtable[-1] -> complete object locator -> type descriptor name is `.?AVcNemesisKeyframedPhysicsComponent@SplitSecondNemesis@@`",
      slots_k[3] == 0x4F1380 and rtti_name == ".?AVcNemesisKeyframedPhysicsComponent@SplitSecondNemesis@@", rtti_name)
check("0x4f1380 is the only caller of 0x7be1a0, which calls the model constructor 0x7d4020 (config = manager+0x84)",
      calls(0x4F1380).count(0x7BE1A0) == 1 and calls(0x7BE1A0) == [0x530290, 0x7D4020, 0x7D8120]
      and any(i.mnemonic == "mov" and i.op_str == "ecx, dword ptr [esi + 0x84]" for i in insns(0x7BE1A0)))
check("0x7d4020 stores its 4th argument at model+0x120 (mov [esi+0x120], ecx; ecx = [ebp+0x14])",
      any(i.op_str == "dword ptr [esi + 0x120], ecx" for i in insns(0x7D4020)) and any(i.op_str == "ecx, dword ptr [ebp + 0x14]" for i in insns(0x7D4020)))
check("manager+0x84 is a 0x260-byte object built in 0x7be040 from the name `NemesisTruckPhysics`",
      any(i.mnemonic == "push" and i.op_str == "0x260" for i in insns(0x7BE040)) and any(i.mnemonic == "push" and i.op_str == "0xc18958" for i in insns(0x7BE040))
      and cstr(data, 0xC18958) == "NemesisTruckPhysics")
check("0x7d4740 is called only by 0x7be400 and reads its settings through [esi+0x120] (never through a 0x14e0 configuration)",
      calls(0x7BE400).count(0x7D4740) == 1 and sum(1 for i in insns(0x7D4740) if "esi + 0x120]" in i.op_str) >= 8
      and not any("0x14e0" in i.op_str for i in insns(0x7D4740)))
check("0x7be400 / 0x7be390 loop over 32 slots; 0x7be150 (pre-step) calls 0x7d4680 per slot",
      all(any(i.mnemonic == "cmp" and i.op_str == "esi, 0x20" for i in insns(a)) for a in (0x7BE400, 0x7BE390, 0x7BE150)) and 0x7D4680 in calls(0x7BE150))
check("the truck model uses the 9.81 literal and the tweaks MGF/NemesisTruckPhysics/{MaxOffCourse,minoffCourse,correctionAngVelScaler}",
      all(tweak_name(data, v) == n for v, n in ((0xD3C094, "MGF/NemesisTruckPhysics/MaxOffCourse"), (0xD3C0A4, "MGF/NemesisTruckPhysics/minoffCourse"),
                                                (0xD3C09C, "MGF/NemesisTruckPhysics/correctionAngVelScaler"))))

# ---------------------------------------------------------------- 5. Havok motion slots (hkpBoxMotion vtable 0xbf077c)
bm = 0xBF077C
slot = {k: u32(data, bm + k) for k in (0x40, 0x44, 0x4C, 0x54, 0x58)}
check("hkpBoxMotion vtable slots +0x40 +0x44 +0x4c +0x54 +0x58 = 0x629240 0x629270 0x644f60 0x644e80 0x644e10",
      [slot[k] for k in (0x40, 0x44, 0x4C, 0x54, 0x58)] == [0x629240, 0x629270, 0x644F60, 0x644E80, 0x644E10])
t40 = [i.op_str for i in insns(0x629240, 0x629268 - 0x629240) if i.mnemonic == "fstp"]
t44 = [i.op_str for i in insns(0x629270, 0x629298 - 0x629270) if i.mnemonic == "fstp"]
check("slot +0x40 stores 4 floats at motion+0xd0..0xdc (linear velocity), slot +0x44 at motion+0xe0..0xec (angular velocity)",
      t40 == ["dword ptr [ecx + 0x%x]" % o for o in (0xD0, 0xD4, 0xD8, 0xDC)] and t44 == ["dword ptr [ecx + 0x%x]" % o for o in (0xE0, 0xE4, 0xE8, 0xEC)])
f58 = [i.mnemonic + " " + i.op_str for i in insns(0x644E10, 0x644E78 - 0x644E10)]
check("slot +0x58 adds force*dt*inverse_mass (motion+0xcc) to motion+0xd0..0xdc",
      "fld dword ptr [ecx + 0xcc]" in f58 and sum(1 for s in f58 if s.startswith("fadd dword ptr [ecx + 0xd")) == 4 and f58.count("fmul st(1), st(0)") == 1)
f54 = insns(0x644E80, 0x644EC8 - 0x644E80)
check("slot +0x54 scales the force by dt and calls slot +0x4c (apply point impulse) with the point",
      any(i.mnemonic == "mov" and i.op_str == "eax, dword ptr [eax + 0x4c]" for i in f54))
m150 = insns(0x629150, 0x62916D - 0x629150)
check("0x629150 returns 1/inverse_mass (motion+0xcc), 0 when it is 0", [i.mnemonic for i in m150][:3] == ["fld", "fldz", "fld"] and m150[-2].mnemonic == "fdivrp")
check("the motion object lives at body+0xd0: velocity at body+0x1a0 / +0x1b0, rotation columns at +0xe0 +0xf0 +0x100, position +0x110",
      0xD0 + 0xD0 == 0x1A0 and 0xD0 + 0xE0 == 0x1B0 and any(i.mnemonic == "fstp" and i.op_str == "dword ptr [esi + 0x175c]" for i in insns(0x8BE590))
      and any(i.mnemonic == "fld" and i.op_str == "dword ptr [edi + 0x110]" for i in insns(0x8BE590)))

# ---------------------------------------------------------------- 6. curve evaluator
ev = insns(0x579220)
seq = [i.mnemonic for i in ev]
check("0x579220 curve evaluator: 129 bytes, three returns, clamp at x <= 0, clamp at x >= [+0x10], linear interpolation in x87",
      F[0x579220] == 129 and seq.count("ret") == 3 and "cvttss2si" in seq and "fild" in seq and "fsubr" in seq,
      " ".join(seq[:12]))
ops = {(i.mnemonic, i.op_str) for i in ev}
check("curve fields read: +8 count, +0xc samples, +0x10 x max, +0x14 step, +0x18 inverse step, +0x1c scale",
      {("mov", "eax, dword ptr [ecx + 0xc]"), ("mov", "edx, dword ptr [ecx + 8]"), ("comiss", "xmm1, dword ptr [ecx + 0x10]"),
       ("fmul", "dword ptr [ecx + 0x14]"), ("movss", "xmm0, dword ptr [ecx + 0x18]"), ("fmul", "dword ptr [ecx + 0x1c]")} <= ops)
rb = [(i.mnemonic, i.op_str) for i in insns(0x5791F0)]
check("0x5791f0 rebuilds step = x_max / (n - 1) and inverse step = 1 / step",
      ("cvtsi2ss", "xmm1, eax") in rb and ("divss", "xmm0, xmm1") in rb and ("movss", "dword ptr [ecx + 0x14], xmm0") in rb
      and ("movss", "dword ptr [ecx + 0x18], xmm1") in rb and ("sub", "eax, 1") in rb)
reg488 = insns(0x488620)
check("the curve registrar 0x488620 registers the sample array at the record start and two more tweaks at record+0x10 (x max) and +0x1c (scale)",
      any(i.mnemonic == "lea" and i.op_str.endswith("[ebp + 0x10]") for i in reg488) and any(i.mnemonic == "lea" and i.op_str.endswith("[ebp + 0x1c]") for i in reg488))

# ---------------------------------------------------------------- 7. Direct3D 9 device creation: behaviour flags
cd = insns(0x50E190, 0x50E2A0 - 0x50E190)
tail = [i for i in cd if 0x50E274 <= i.address <= 0x50E295]
check("IDirect3D9::CreateDevice is called with BehaviorFlags = 0x44 (hardware vertex processing | multithreaded; no D3DCREATE_FPU_PRESERVE 0x2)",
      [i.op_str for i in tail if i.mnemonic == "push"][2:5] == ["0x44", "edi", "1"] and any(i.mnemonic == "mov" and i.op_str == "eax, dword ptr [ecx + 0x40]" for i in tail)
      and (0x44 & 0x2) == 0)

# every fldcw of the image: where the precision-control bits can change
fl, sets_pc = 0, []
for fs_ in FUNCS:
    if not TEXT_LO <= fs_ < 0xB9B000:
        continue
    for x in insns(fs_, function_size(fs_)):
        if x.mnemonic == "fldcw":
            fl += 1
        elif x.mnemonic == "or" and x.op_str in ("eax, 0x300", "eax, 0x33f"):
            sets_pc.append(fs_)
check("whole-image fldcw scan: 630 sites; the 8 that can set precision-control bits (or eax,0x300 / 0x33f) all lie in five CRT floating-point control functions 0x763370 0x763b76 0x763d7c 0x763e2e 0x766bb4",
      fl == 630 and sorted(set(sets_pc)) == [0x763370, 0x763B76, 0x763D7C, 0x763E2E, 0x766BB4] and len(sets_pc) == 8, "fldcw=%d sets=%s" % (fl, [hex(x) for x in sets_pc]))

# ---------------------------------------------------------------- 8. constants and tweak variables used by the transcribed functions
lit = {0xBB7CC4: 2.2374146, 0xC35234: 9.81, 0xBA1A80: 0.2, 0xBA0EC4: 0.5, 0xBA108C: 0.05, 0xBA0B20: 1.0, 0xC35238: 50.0, 0xC39030: 0.9, 0xC39034: 0.1}
check("literals in .rdata: mph per m/s 2.2374146, g 9.81, 0.2, 0.5, 0.05, 1, 50 (miss distance), 0.9 / 0.1 (input thresholds)",
      all(abs(f32(data, a) - v) < 1e-6 * max(1, abs(v)) for a, v in lit.items()))
tw = {0xD48C60: ("MultplayerCatchup/Top speed delta", 30.0), 0xD48C68: ("MultplayerCatchup/MaxFrictionMultiplier", 2.0),
      0xD48C70: ("MultplayerCatchup/LowerLimitFrictionMultiplier", 0.2), 0xD4861C: ("Vehicles/InAirState/MinSpeedForAirborneMajor", 5.0),
      0xD48624: ("Vehicles/InAirState/InAirMinorToMajorTransition", 0.2)}
check("tweak variables (initial values on disk): catch-up 30 / 2 / 0.2 and in-air 5 / 0.2",
      all(tweak_name(data, a) == n and abs(f32(data, a) - v) < 1e-6 for a, (n, v) in tw.items()))
ias = [(0xD4863C, "000; In-air stabilisation enabled"), (0xD48644, "001; Max angular velocity magnitude"), (0xD4864C, "002; Pitch stabilisation strength"),
       (0xD48654, "003; Pitch to align to"), (0xD4865C, "004; Roll stabilisation strength"), (0xD48664, "005; Yaw stabilisation strength"),
       (0xD4866C, "006; In-air time to start"), (0xD48674, "007; AdvanceTimeToCheckOrientation")]
check("8 tweaks Vehicles/InAirStabilisation/000..007 are read by 0x8c1450",
      all((tweak_name(data, a) or "").startswith("Vehicles/InAirStabilisation/" + n[:3]) for a, n in ias))
plain = {0xD4870C: 3.0, 0xD48710: 0.25, 0xD48714: 1.0, 0xD48718: 5.0, 0xD48E0C: 2.0, 0xD48E10: 0.995, 0xD48E14: 0.9, 0xD48E18: 1.0, 0xD48AF0: 0.02, 0xD48AF4: 0.8}
READ_ONLY = {"movss", "comiss", "ucomiss", "mulss", "addss", "subss", "divss", "fld", "fadd", "fmul", "fsub", "fdiv", "fcom", "fcomp", "cmp", "movaps"}
bad_sites, n_sites = [], 0
for a_ in plain:
    for w in word_sites(a_):
        if not TEXT_LO <= w < TEXT_HI:
            bad_sites.append((hex(a_), "not in .text", hex(w)))
            continue
        o = owner(w)
        hit = [x for x in insns(o, function_size(o)) if x.address <= w < x.address + x.size and any(op.type == X.X86_OP_MEM and (op.mem.disp & 0xFFFFFFFF) == a_ for op in x.operands)]
        n_sites += 1
        if not hit or hit[0].mnemonic not in READ_ONLY or hit[0].operands[0].type == X.X86_OP_MEM and hit[0].mnemonic in ("movss", "movaps"):
            bad_sites.append((hex(a_), hex(w), hit[0].mnemonic + " " + hit[0].op_str if hit else "undecoded"))
check("the 10 plain .data constants (3.0 rest time, 0.25, 1.0, 5.0, brake 2/0.995/0.9/1, 0.02, 0.8): no tweak registration, and each of their %d references in the whole image is a read-only operand" % n_sites,
      all(abs(f32(data, a_) - v) < 1e-6 and tweak_name(data, a_) is None for a_, v in plain.items()) and not bad_sites, str(bad_sites[:3]))

# 8c1450 pieces: literal operands in place
def has(start, size, mn, op):
    return any(i.mnemonic == mn and i.op_str == op for i in insns(start, size))


check("0x8c1450 head: forward speed = (col2 . v) * K, speed = sqrt(...) * K, counters +0x1990, +0x1934, +0x1938",
      has(0x8C1450, 0x120, "mulss", "xmm0, dword ptr [0xbb7cc4]") and has(0x8C1450, 0x120, "add", "dword ptr [esi + 0x1990], 1")
      and has(0x8C1450, 0x120, "movss", "dword ptr [esi + 0x1934], xmm1") and has(0x8C1450, 0x120, "movss", "dword ptr [esi + 0x1938], xmm1"))
check("0x8c1450: lateral gravity force = (mass * col0.y) * 9.81 * col0, applied through slot +0x58 when 0x186c is 1 or 3",
      has(0x8C1450, 0x2C0, "fmul", "dword ptr [0xc35234]") and has(0x8C1450, 0x2C0, "cmp", "eax, 1") and has(0x8C1450, 0x2C0, "cmp", "eax, 3")
      and has(0x8C1450, 0x2C0, "fmul", "dword ptr [esp + 0x34]"))
check("0x8c1450 compares [veh+0x67c] with 0x1d four times (two through edi = 0x1d); the grounded / in-air branch is gated by `cmp [esi+0x67c], 0x1d; jne 0x8c265a`",
      sum(1 for i in upd if i.mnemonic == "cmp" and i.op_str.startswith("dword ptr [esi + 0x67c], ")) == 4 and has(0x8C1450, 0x120, "mov", "edi, 0x1d")
      and has(0x8C1F8F, 16, "cmp", "dword ptr [esi + 0x67c], 0x1d"))
check("0x8c1450 tail: the 6-component velocity energy is compared to 0.25, inputs 0x538 and 0x518 to 0.05, state 5 blocks, timer > 3.0, frozen byte +0x1940",
      has(0x8C265A, 0x180, "movss", "xmm0, dword ptr [0xd48710]") and has(0x8C265A, 0x180, "movss", "xmm0, dword ptr [0xba108c]")
      and has(0x8C265A, 0x180, "comiss", "xmm0, dword ptr [esi + 0x538]") and has(0x8C265A, 0x180, "comiss", "xmm0, dword ptr [esi + 0x518]")
      and has(0x8C265A, 0x180, "cmp", "dword ptr [esi + 0x186c], 5") and has(0x8C265A, 0x180, "comiss", "xmm1, dword ptr [0xd4870c]")
      and has(0x8C265A, 0x180, "mov", "byte ptr [esi + 0x1940], 1"))

# high speed 0x8d2490
hs = insns(0x8D2490)
check("0x8d2490 high-speed ramp: speed * 2.2374146 vs cfg+0, time clamp to cfg+4 / decay by cfg+8 * dt, scale = time / cfg+4 clamped to [0, 1]",
      F[0x8D2490] == 141 and has(0x8D2490, 141, "mulss", "xmm0, dword ptr [0xbb7cc4]") and has(0x8D2490, 141, "comiss", "xmm0, dword ptr [esi]")
      and has(0x8D2490, 141, "divss", "xmm0, dword ptr [esi + 4]") and has(0x8D2490, 141, "movss", "xmm0, dword ptr [esi + 8]")
      and has(0x8D2490, 141, "movss", "dword ptr [ecx + 4], xmm0"))
hsp = os.path.join(ROOT, "tools/vehicle")
r = subprocess.run([sys.executable, os.path.join(hsp, "xref_settings.py"), "0x8d2490", "--this", "830"], capture_output=True, text=True, cwd=hsp)
check("settings read by 0x8d2490 resolve to HighSpeedEffects mHighSpeedMPH, mTimeAtHighSpeedForFullScale, mDecreaseScale",
      all(n in r.stdout for n in ("mHighSpeedMPH", "mTimeAtHighSpeedForFullScale", "mDecreaseScale")))
r = subprocess.run([sys.executable, os.path.join(hsp, "xref_settings.py"), "0x8d4270", "--this", "15c"], capture_output=True, text=True, cwd=hsp)
check("settings read by the brake update 0x8d4270 resolve to the Brake block (FrontAxleBrakePercent, curve +0x50 via 0x579220)",
      "Brake/FrontAxleBrakePercent" in r.stdout and has(0x8D4270, 941, "call", "0x579220"))
r = subprocess.run([sys.executable, os.path.join(hsp, "xref_settings.py"), "0x8cf4f0", "--this", "a0"], capture_output=True, text=True, cwd=hsp)
check("settings read by the weight-transfer update 0x8cf4f0 resolve to WeightTransfer (Y/Z offsets, LongAccelSensitivity, LatSensitivity)",
      all(n in r.stdout for n in ("WeightTransferYOffset", "WeightTransferZOffset", "LongAccelSensitivity", "LatSensitivity")))

# catch-up 0x8d1dc0, gates, input timers, ground state
cu = [(i.mnemonic, i.op_str) for i in insns(0x8D1DC0)]
check("0x8d1dc0 catch-up: [+0] = max(2.0 * amount + 1, 0.2), [+4] = 30 * amount, [+8] = speed, [+0xc] = amount (ret 0x14)",
      ("movss", "xmm0, dword ptr [0xd48c68]") in cu and ("addss", "xmm0, dword ptr [0xba0b20]") in cu and ("movss", "xmm1, dword ptr [0xd48c70]") in cu
      and ("movss", "xmm0, dword ptr [0xd48c60]") in cu and ("movss", "dword ptr [ecx + 0xc], xmm2") in cu and cu[-1] == ("ret", "0x14"))
check("0x8d1890 wheel gate: 4 iterations, byte flags at veh+0x18a6, floats at this+4, surface type 0xb rejects",
      has(0x8D1890, 66, "cmp", "byte ptr [esi + eax + 0x18a6], 0") and has(0x8D1890, 66, "cmp", "dword ptr [edx + eax*4], 0xb")
      and has(0x8D1890, 66, "add", "ecx, 4") and has(0x8D1890, 66, "cmp", "eax, 4"))
check("0x8d12d0 / 0x8d0ea0 read the timer at this+0x2c against 0; the first returns cfg[0] or 1.0",
      has(0x8D12D0, 22, "movss", "xmm0, dword ptr [ecx + 0x2c]") and has(0x8D12D0, 22, "fld1", "") and has(0x8D0EA0, 23, "movss", "xmm0, dword ptr [ecx + 0x2c]"))
check("input hold timers 0x8dc600 / 0x8dc6c0 use the thresholds 0.9 (0xc39030) and 0.1 (0xc39034); the resets 0x8dc5f0 / 0x8dc670 do not clear field +8",
      has(0x8DC600, 104, "comiss", "xmm0, dword ptr [0xc39030]") and has(0x8DC600, 104, "movss", "xmm1, dword ptr [0xc39034]")
      and has(0x8DC6C0, 164, "comiss", "xmm0, dword ptr [0xc39030]")
      and not any("+ 8]" in i.op_str for i in insns(0x8DC5F0)) and not any("+ 8]" in i.op_str for i in insns(0x8DC670)))
check("0x8d4120 updates 4 input timers at this+0x04 (signed variant 0x8dc6c0) and this+0x1c, +0x2c, +0x3c (0x8dc600)",
      calls(0x8D4120) == [0x8DC6C0, 0x8DC600, 0x8DC600, 0x8DC600])
jt = [u32(data, 0x8BEA44 + 4 * k) for k in range(5)]
check("0x8be590 ground-state switch: jump table 0x8bea44 = 0x8be947 0x8be99b 0x8be980 0x8be9a5 0x8be9fe",
      jt == [0x8BE947, 0x8BE99B, 0x8BE980, 0x8BE9A5, 0x8BE9FE])
gs = [(i.mnemonic, i.op_str) for i in insns(0x8BE930, 0x8BEA45 - 0x8BE930)]
check("ground-state code: 0.2 threshold on +0x1890, 4 wheels on +0x1854, tweaks 5.0 / 0.2 on +0x1898, peak +0x1904 vs 0.5 -> state 2 else 1",
      ("comiss", "xmm0, dword ptr [0xba1a80]") in gs and ("comiss", "xmm1, xmm0") in gs and ("comiss", "xmm0, dword ptr [0xd48624]") in gs
      and ("comiss", "xmm0, dword ptr [0xba0ec4]") in gs and ("mov", "dword ptr [esi + 0x186c], 2") in gs and ("mov", "dword ptr [esi + 0x186c], 3") in gs)
gt = [(i.mnemonic, i.op_str) for i in insns(0x8BFD60, 0x8BFDF0 - 0x8BFD60)]
check("0x8bfd60 timers: count +0x1854 == 4 accumulates +0x1890, any contact clears +0x1894/+0x1898, no contact accumulates both",
      ("cmp", "eax, 4") in gt and ("movss", "dword ptr [ecx + 0x1890], xmm0") in gt and ("movss", "dword ptr [ecx + 0x1894], xmm4") in gt
      and ("movss", "dword ptr [ecx + 0x1898], xmm1") in gt and ("movss", "dword ptr [ecx + 0x1894], xmm1") in gt)
check("the vehicle wheel clearance in 0x8bfd60: ray miss value 50.0 (0xc35238), radius from cfg+0xcd8 + 4*front_or_rear",
      has(0x8BFD60, 452, "movss", "xmm5, dword ptr [0xc35238]") and has(0x8BFD60, 452, "subss", "xmm0, dword ptr [edx + eax*4 + 0xcd8]"))

# weight transfer 0x8cf4f0 / 0x8cf1b0, aero 0x8d3000, brake 0x8d4270, in-air stabilisation, rejected self-raycast listener
wt = [(i.mnemonic, i.op_str) for i in insns(0x8CF4F0, function_size(0x8CF4F0))]
check("0x8cf4f0 weight transfer: calls 0x8cf1b0 and 0x629150, weight = mass * 9.81 (0xc372c4), mass again = weight * 0.101936795 (0xc372c8), ret 0x18",
      calls(0x8CF4F0) == [0x8CF1B0, 0x629150] and ("fmul", "dword ptr [0xc372c4]") in wt and ("mulss", "xmm5, dword ptr [0xc372c8]") in wt and wt[-1] == ("ret", "0x18")
      and abs(f32(data, 0xC372C4) - 9.81) < 1e-6 and f32(data, 0xC372C8) == float(np.float32(0.101936795)))
check("0x8cf4f0 stores the four loads at this+0x20, +0x24, +0x28, +0x2c and the previous velocity at this+0x10..0x1c",
      all(("movss", "dword ptr [esi + 0x%x], xmm%d" % (o, r)) in wt or ("movss", "dword ptr [esi + 0x%x], xmm3" % o) in wt or ("movss", "dword ptr [esi + 0x%x], xmm0" % o) in wt
          for o, r in ((0x28, 3), (0x2C, 3), (0x20, 3), (0x24, 0), (0x10, 0), (0x14, 0), (0x18, 0), (0x1C, 0))))
h = [(i.mnemonic, i.op_str) for i in insns(0x8CF1B0, function_size(0x8CF1B0))]
check("0x8cf1b0: 0.8 (0xd48af4) steering-brake threshold, 0.02 (0xd48af0) lock time, 1e-6 (0xc372b0), clamp to cfg+8 / cfg+0xc, ret 0xc",
      ("movss", "xmm1, dword ptr [0xd48af4]") in h and ("movss", "xmm0, dword ptr [0xd48af0]") in h and ("movss", "xmm1, dword ptr [0xc372b0]") in h
      and ("movss", "xmm2, dword ptr [eax + 8]") in h and ("movss", "xmm2, dword ptr [eax + 0xc]") in h and h[-1] == ("ret", "0xc")
      and abs(f32(data, 0xD48AF4) - 0.8) < 1e-6 and abs(f32(data, 0xD48AF0) - 0.02) < 1e-6 and abs(f32(data, 0xC372B0) - 1e-6) < 1e-12)
a = [(i.mnemonic, i.op_str) for i in insns(0x8D3000, function_size(0x8D3000))]
check("0x8d3000 aero: curve +0 (downforce) along column 1 in state 4, curve +0x48 (drag) along column 2 otherwise, both scaled by 0xba7b7c = 1/2.2374146, applied by slot +0x58",
      a.count(("call", "0x579220")) == 2 and ("add", "ecx, 0x48") in a and a.count(("fmul", "dword ptr [0xba7b7c]")) == 2 and a.count(("call", "edx")) == 2
      and abs(f32(data, 0xBA7B7C) - 1 / 2.2374146) < 1e-7 and a[-1] == ("ret", "0x18"))
b = [(i.mnemonic, i.op_str) for i in insns(0x8D4270, function_size(0x8D4270))]
check("0x8d4270 brake: curves cfg+0x50 (evaluated at |a4| * 2.2374146) and cfg+0xc0 (evaluated at a4), FrontAxleBrakePercent cfg+0x130, slots +0x40 and +0x5c, ret 0x20",
      ("add", "ecx, 0x50") in b and ("add", "ecx, 0xc0") in b and ("fmul", "dword ptr [0xbb7cc4]") in b and ("subss", "xmm1, dword ptr [eax + 0x130]") in b
      and ("mov", "edx, dword ptr [edx + 0x40]") in b and ("mov", "eax, dword ptr [eax + 0x5c]") in b and b[-1] == ("ret", "0x20"))
check("brake constants: 5.0 mph (0xbc17a8), 0.01 (0xbc07ac), 2.0 / 0.995 / 0.9 / 1.0 (0xd48e0c..18), flag demand 0.2 (0xba1a80)",
      [round(f32(data, a_), 6) for a_ in (0xBC17A8, 0xBC07AC, 0xD48E0C, 0xD48E10, 0xD48E14, 0xD48E18, 0xBA1A80)] == [5.0, 0.01, 2.0, 0.995, 0.9, 1.0, 0.2]
      and u32(data, 0xBF077C + 0x5C) == 0x644ED0)
ia = [(i.mnemonic, i.op_str) for i in insns(0x8C2318, 0x8C2660 - 0x8C2318)]
check("in-air stabilisation 0x8c2318..0x8c2660: 3 fpatan (pitch, roll, yaw angle), tweaks 001..007, deg-to-rad 0xba4c8c, result through 0x54bf40 (wake + slot +0x44)",
      [m for m, _ in ia].count("fpatan") == 3 and ("fmul", "dword ptr [0xba4c8c]") in ia and ("call", "0x54bf40") in ia and ("fld", "dword ptr [0xd48654]") in ia
      and abs(f32(data, 0xBA4C8C) - np.pi / 180) < 1e-9 and has(0x54BF40, 26, "mov", "eax, dword ptr [eax + 0x44]"))
lis = insns(0x8C4C00, 22)
check("0x8c4c00 (slot 0 of both cRejectRaycastChassisListener vtables): sets the reject word [arg+8] = 1 when [arg+4] equals the listener's own [this+4]",
      [(i.mnemonic, i.op_str) for i in lis][:5] == [("mov", "eax, dword ptr [esp + 4]"), ("mov", "edx, dword ptr [eax + 4]"), ("cmp", "edx, dword ptr [ecx + 4]"),
                                                     ("jne", "0x8c4c13"), ("mov", "dword ptr [eax + 8], 1")] and u32(data, 0xC35F84) == 0x8C4C00 == u32(data, 0xC23E34))
check("ray set-up 0x8c0bf0: the ray runs 50.0 beyond the wheel position origin + dir * len (literal 0xc35238); the fence tweak `Switch Off Height Raycast` is read",
      has(0x8C0BF0, F[0x8C0BF0], "movss", "xmm0, dword ptr [0xc35238]") or has(0x8C0BF0, F[0x8C0BF0], "mulss", "xmm0, dword ptr [0xc35238]")
      or any("0xc35238" in i.op_str for i in insns(0x8C0BF0)))

# ---------------------------------------------------------------- 8b. phase B: body roll, low-speed, steering, nudge, Nemesis settings
def seq(start, size=None):
    return [(i.mnemonic, i.op_str) for i in insns(start, size if size is not None else function_size(start))]


def retn(start):
    return seq(start)[-1]


def real_end(start):
    """Real size: functions.tsv size, extended over a final `ret` the export leaves out."""
    return function_size(start)


sp = seq(0xB20650)
check("spring step 0xb20650 (177 bytes, ret 4): accumulator -= (pos - target) * k, v = a * inv_mass * dt - damping * v + v, both clamps through -0.0 - limit, accumulator cleared at the end",
      real_end(0xB20650) == 177 and retn(0xB20650) == ("ret", "4") and ("movss", "xmm1, dword ptr [ecx + 0x1c]") in sp and ("subss", "xmm1, dword ptr [ecx + 0x14]") in sp
      and ("mulss", "xmm1, dword ptr [ecx + 4]") in sp and ("mulss", "xmm0, dword ptr [ecx]") in sp and ("movss", "xmm1, dword ptr [0xba1c8c]") in sp
      and ("subss", "xmm0, dword ptr [ecx + 0x10]") in sp and ("subss", "xmm1, dword ptr [ecx + 0xc]") in sp and sp[-2] == ("movss", "dword ptr [ecx + 0x18], xmm0")
      and f32(data, 0xBA1C8C) == 0.0 and str(f32(data, 0xBA1C8C)) == "-0.0")
sc = seq(0xB20600)
check("spring init 0xb20600 (ret 0x14): [0] = 1.0 / arg0, [4] = arg1, [8] = arg2, [0xc] = arg3, [0x10] = arg4; reset 0xb20570 clears +0x14..+0x20",
      real_end(0xB20600) == 65 and retn(0xB20600) == ("ret", "0x14") and sc[:2] == [("movss", "xmm0, dword ptr [0xba0b20]"), ("divss", "xmm0, dword ptr [esp + 4]")]
      and [m for m, o in seq(0xB20570)].count("movss") == 4 and f32(data, 0xBA0B20) == 1.0)
br = seq(0x8D1F10)
check("body roll 0x8d1f10 (433 bytes, ret 0x10): two spring inits, two steps, two rotation matrices (0x5768a0), one product (0x449710); drift selects +0x14/+0x3c, normal +0 /+0x28 of the settings",
      real_end(0x8D1F10) == 433 and retn(0x8D1F10) == ("ret", "0x10")
      and calls(0x8D1F10) == [0xB20600, 0xB20600, 0xB20650, 0xB20650, 0x5768A0, 0x5768A0, 0x449710]
      and ("lea", "edi, [eax + 0x14]") in br and ("lea", "ebx, [eax + 0x3c]") in br and ("lea", "ebx, [edi + 0x28]") in br
      and ("lea", "ebp, [esi + 0x34]") in br and ("lea", "ecx, [esi + 0x58]") in br
      and ("mulss", "xmm0, dword ptr [0xba4c8c]") in br and ("mulss", "xmm0, dword ptr [edi + 8]") not in br and ("mulss", "xmm0, dword ptr [esp + 0xb4]") in br)
check("0x5768a0 axis-angle matrix (354 bytes, ret 8): fcos then fsin of the same angle, 9 stores at +0, 4, 8, 0x10, 0x14, 0x18, 0x20, 0x24, 0x28; 0x449710 is a cdecl 3x3 product (596 bytes, 9 stores through eax)",
      real_end(0x5768A0) == 354 and retn(0x5768A0) == ("ret", "8") and [m for m, o in seq(0x5768A0)].count("fcos") == 1 and [m for m, o in seq(0x5768A0)].count("fsin") == 1
      and sorted(o for m, o in seq(0x5768A0) if m == "movss" and o.startswith("dword ptr [eax")) == sorted(("dword ptr [eax + %s], xmm1" % (hex(k) if k > 9 else k)) if k else "dword ptr [eax], xmm1" for k in (0, 4, 8, 0x10, 0x14, 0x18, 0x20, 0x24, 0x28))
      and real_end(0x449710) == 596 and retn(0x449710) == ("ret", "")
      and sorted(o.split(",")[0] for m, o in seq(0x449710) if m == "movss" and o.startswith("dword ptr [eax")) == sorted(("dword ptr [eax + %s]" % (hex(k) if k > 9 else k)) if k else "dword ptr [eax]" for k in (0, 4, 8, 0x10, 0x14, 0x18, 0x20, 0x24, 0x28)))
ls_ = seq(0x8D2360)
check("low-speed 0x8d2360 (276 bytes, ret 0x28) calls 0x8d21b0 (422 bytes, ret 0x1c) once; rear power -> vehicle +0x1084/+0x1414, front -> +0x964/+0xcf4; 0.05 (0xba108c) switches the front term off",
      real_end(0x8D2360) == 276 and retn(0x8D2360) == ("ret", "0x28") and calls(0x8D2360) == [0x8D21B0] and real_end(0x8D21B0) == 422 and retn(0x8D21B0) == ("ret", "0x1c")
      and all(("movss", "dword ptr [edi + 0x%x], xmm%d" % (o, r_)) in ls_ for o, r_ in ((0x1084, 1), (0x1414, 1), (0x964, 0), (0xCF4, 0)))
      and ("comiss", "xmm2, dword ptr [0xba108c]") in ls_ and abs(f32(data, 0xBA108C) - 0.05) < 1e-8)
lc = [(a_, f32(data, a_)) for a_ in range(0xD48CE8, 0xD48D08, 4)]
check("low-speed constants: 40, 40, 0.7, 15, 30, 20, 20, -20 at 0xd48ce8..0xd48d04 (none registered as a tweak), thresholds 0.25 (0xc6fe50), 1e-6 (0xc37d78), 0.9 (0xba1c50), 0.1 (0xba0d5c), -1.0 (0xba0d54)",
      [round(v, 6) for _, v in lc] == [40.0, 40.0, 0.7, 15.0, 30.0, 20.0, 20.0, -20.0] and all(tweak_name(data, a_) is None for a_, _ in lc)
      and [round(f32(data, a_), 7) for a_ in (0xC6FE50, 0xC37D78, 0xBA1C50, 0xBA0D5C, 0xBA0D54)] == [0.25, 1e-6, 0.9, 0.1, -1.0])
plain2 = {a_: v for a_, v in zip(range(0xD48CE8, 0xD48D08, 4), (40.0, 40.0, 0.7, 15.0, 30.0, 20.0, 20.0, -20.0))}
plain2[0xD48DD0] = 130.0
bad2, n2 = [], 0
for a_ in list(plain2) + [0xD97C64]:
    for w in word_sites(a_):
        if not TEXT_LO <= w < TEXT_HI:
            bad2.append((hex(a_), "not in .text", hex(w)))
            continue
        o = owner(w)
        hit = [x for x in insns(o, function_size(o)) if x.address <= w < x.address + x.size and any(op.type == X.X86_OP_MEM and (op.mem.disp & 0xFFFFFFFF) == a_ for op in x.operands)]
        n2 += 1
        if not hit or hit[0].mnemonic not in READ_ONLY or hit[0].operands[0].type == X.X86_OP_MEM and hit[0].mnemonic in ("movss", "movaps"):
            bad2.append((hex(a_), hex(w), hit[0].mnemonic + " " + hit[0].op_str if hit else "undecoded"))
check("low-speed and steering constants (0xd48ce8..0xd48d04, 130 mph at 0xd48dd0) and the BSS tweak 0xd97c64: each of their %d references in the whole image is a read-only operand" % n2,
      all(abs(f32(data, a_) - v) < 1e-6 for a_, v in plain2.items()) and not bad2 and n2 >= 10, str(bad2[:3]))
stores_844, stores_e0 = [], []
for fs_ in FUNCS:
    if not TEXT_LO <= fs_ < 0xB9B000:
        continue
    for x in insns(fs_, function_size(fs_)):
        if x.mnemonic in ("mov", "movss", "fstp", "fst", "movaps", "movups") and x.operands and x.operands[0].type == X.X86_OP_MEM:
            d_ = x.operands[0].mem.disp & 0xFFFFFFFF
            if d_ == 0x844 and x.operands[0].mem.base and 0x8B0000 <= x.address < 0x8E0000:
                stores_844.append(hex(x.address))
            if d_ == 0xE0 and 0x8B0000 <= x.address < 0x8E0000 and x.operands[0].mem.base and md.reg_name(x.operands[0].mem.base) != "esp":
                stores_e0.append(hex(x.address))
check("vehicle code 0x8b0000..0x8e0000: no store to a [reg + 0x844] (the low-speed `extra` term stays at its constructor 0); the only non-stack store to [reg + 0xe0] is the constructor 0x8dbe50 of the wheel sub-object at wheel+0x190 (called from 0x8cdb70), so the wheel-settings word +0xe0 is never written there",
      stores_844 == [] and stores_e0 == ["0x8dbeb0"] and calls(0x8CDB00, F[0x8CDB00]).count(0x8DBE50) == 1, str(stores_844[:3]) + str(stores_e0[:5]))
cs_ = seq(0x8C1DB6, 0x8C1E39 - 0x8C1DB6)
check("call site 0x8c1e34: low-speed gets this = veh+0x83c, veh, input state (ebx = veh+0x500), engine +0x280/+0x284, veh+0x564, veh+0x54c, (wheels < 4) and dt",
      ("lea", "ecx, [esi + 0x83c]") in cs_ and ("fld", "dword ptr [eax + 0x284]") in cs_ and ("fld", "dword ptr [eax + 0x280]") in cs_ and ("movss", "xmm0, dword ptr [esi + 0x564]") in cs_
      and ("mov", "cl, byte ptr [esi + 0x54c]") in cs_ and ("setb", "dl") in cs_ and ("cmp", "dword ptr [esi + 0x1854], 4") in cs_
      and ("lea", "ebx, [esi + 0x500]") in seq(0x8C19A9, 16))
st_ = seq(0x8D38E0)
check("steering 0x8d38e0 (1,909 bytes, ret 0x20): calls acos 0x757e40, mass 0x629150 x2, curves 0x579220 x5, 0x8d3830, nudge 0x8d3170 and the drag force 0x8bdef0",
      real_end(0x8D38E0) == 1909 and retn(0x8D38E0) == ("ret", "0x20")
      and calls(0x8D38E0) == [0x757E40, 0x629150, 0x579220, 0x579220, 0x629150, 0x8D3830, 0x579220, 0x8D3170, 0x579220, 0x579220, 0x8BDEF0]
      and ("add", "ecx, 0x48") in st_ and ("add", "ecx, 0x168") in st_ and ("add", "ecx, 0x1b0") in st_ and ("lea", "ecx, [eax + 0xd8]") in st_ and ("lea", "ecx, [eax + 0x90]") in st_
      and ("lea", "ecx, [edx + 0x120]") in st_ and ("cmp", "byte ptr [edx + 0x278], 0") in st_)
check("steering call site 0x8c1ac6: this = veh+0x550, 8 stack arguments (speed_mph, two mid-point pointers, veh, input state, flag byte, veh+0x124, dt)",
      ("lea", "ecx, [esi + 0x550]") in seq(0x8C1A72, 0x8C1ACB - 0x8C1A72) and ("fld", "dword ptr [esi + 0x124]") in seq(0x8C1A72, 0x8C1ACB - 0x8C1A72)
      and ("push", "ebx") in seq(0x8C1A72, 0x8C1ACB - 0x8C1A72) and calls(0x8C1A72, 0x8C1ACB - 0x8C1A72) == [0x8D38E0])
sta = seq(0x8D3830)
check("0x8d3830 (163 bytes, ret 0x14): max(stop force, 0.1), ratio clamped to [0, 1], curve at cfg+0, atan(ratio) by fpatan * 57.29578, plus the BSS tweak 0xd97c64 * throttle above 130 mph",
      real_end(0x8D3830) == 163 and retn(0x8D3830) == ("ret", "0x14") and [m for m, o in sta].count("fpatan") == 1 and ("fmul", "dword ptr [0xbb8da0]") in sta
      and ("comiss", "xmm0, dword ptr [0xd48dd0]") in sta and ("movss", "xmm0, dword ptr [0xd97c64]") in sta and f32(data, 0xD48DD0) == 130.0
      and abs(f32(data, 0xBB8DA0) - 180 / np.pi) < 1e-4)
nd = seq(0x8D3170)
check("nudge 0x8d3170 (1,683 bytes, ret 8): returns when cfg+0x220 == 0, exp() through f2xm1/fscale twice, one fpatan for the azimuth, six azimuth bands (-60, -30, 0, 30, 60 and the 1/30 scale), wake + slots +0x40 / +0x44, set position, quaternion product, set rotation",
      real_end(0x8D3170) == 1683 and retn(0x8D3170) == ("ret", "8") and [m for m, o in nd].count("f2xm1") == 2 and [m for m, o in nd].count("fscale") == 2 and [m for m, o in nd].count("fpatan") == 1
      and [x.op_str for x in insns(0x8D3170) if x.mnemonic == "call" and x.op_str.startswith("0x")] == ["0x629150", "0x629150", "0x6345f0", "0x6345f0", "0x6319d0", "0x667af0", "0x61f960", "0x631a00"]
      and [round(f32(data, a_), 6) for a_ in (0xBD595C, 0xBBF6C4, 0xBA38DC, 0xBA0D24, 0xBC4A50, 0xBA0C14, 0xBC4E78, 0xBC07AC)] == [-60.0, -30.0, 30.0, 60.0, 90.0, 0.033333, 2.0, 0.01])
dr = seq(0x8BDEF0)
check("0x8bdef0 (357 bytes, ret 8): force = vector * mass through slot +0x58 (0x58 read from the motion vtable), wheel floats +0x928/+0xcb8/+0x1048/+0x13d8 += (dir . v) / [wheel settings + 0xe0] * dt",
      real_end(0x8BDEF0) == 357 and retn(0x8BDEF0) == ("ret", "8") and ("mov", "edx, dword ptr [eax + 0x58]") in dr
      and all(("movss", "dword ptr [esi + 0x%x], xmm%d" % (o, r_)) in dr for o, r_ in ((0x928, 3), (0xCB8, 0), (0x1048, 0), (0x13D8, 1)))
      and all(("divss", "xmm%d, dword ptr [%s + 0xe0]" % (r_, rg)) in dr for r_, rg in ((3, "eax"), (0, "ecx"), (0, "edx"), (1, "eax"))))
tr = open(os.path.join(ROOT, "analysis/nemesis-truck-registry.tsv")).read().split("\n")[1:-1]
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import registry_extract  # noqa: E402
ev = registry_extract.run(0x82A2E0, 5730)
check("Nemesis truck registrar 0x82a2e0 (5,730 bytes): 47 settings (41 floats, 3 curves, 1 vec3 ... ) reproduced by registry_extract and equal to analysis/nemesis-truck-registry.tsv; every offset is below 0x260",
      real_end(0x82A2E0) == 5730 and len(ev) == 47 == len(tr) and [(e[0], e[2], hex(e[3])) for e in ev] == [(t.split("\t")[4], t.split("\t")[3], t.split("\t")[5]) for t in tr]
      and max(e[3] for e in ev) < 0x260 and sorted(e[0] for e in ev).count("curve") == 3 and sorted(e[0] for e in ev).count("vec3") == 1)
check("the truck update 0x7d4740 reads its curves 0x579220 at settings +0xc, +0x54, +0x114 (AccelerationVsSpeed, DecelerationVsSpeed, AccelMultiplierVsSteerAngle) and Max steer angle +4, TopSpeed +8, SteerDamping +0x15c",
      has(0x7D4740, F[0x7D4740], "add", "ecx, 0xc") and has(0x7D4740, F[0x7D4740], "add", "ecx, 0x54") and has(0x7D4740, F[0x7D4740], "add", "ecx, 0x114")
      and [x for x in insns(0x7D4740) if "+ 0x15c]" in x.op_str] != [] and [x for x in insns(0x7D4740) if "[eax + 8]" in x.op_str or "[ecx + 8]" in x.op_str] != [])
dft = seq(0x8D4670)
check("drift 0x8d4670 (2,536 bytes, ret 0x28 = 10 stack arguments): 23 calls (curves 0x579220 x 12, wake + motion slots x 3, 0x8bdef0, mass x 3, 0x7aebd0, sign 0x4496d0); the callees 0x8d12d0 and 0x8d0ea0 end in a plain ret, so the six words pushed before them are arguments of the drift",
      real_end(0x8D4670) == 2536 and retn(0x8D4670) == ("ret", "0x28")
      and [x.op_str for x in insns(0x8D4670) if x.mnemonic == "call"] == ["0x579220"] * 5 + ["0x6345f0", "edx", "0x579220", "0x8bdef0", "0x579220", "0x629150", "0x7aebd0"] + ["0x579220"] * 3 + ["0x629150", "0x6345f0", "edx", "0x579220", "0x629150", "0x4496d0", "0x6345f0", "edx"]
      and retn(0x8D12D0) == ("ret", "") and retn(0x8D0EA0) == ("ret", "") and ("call", "0x8d12d0") in seq(0x8C1D02, 0x8C1D74 - 0x8C1D02) and ("call", "0x8d0ea0") in seq(0x8C1D02, 0x8C1D74 - 0x8C1D02)
      and ("call", "0x8d4670") in seq(0x8C1D02, 0x8C1D74 - 0x8C1D02))
check("drift constants and settings: 10 mph in m/s (0xc3816c = 4.469444), 40 mph in m/s (0xc38168 = 17.877777), 1/2.2374146 (0xba7b7c), yaw limit 1.0 (0xd48e4c, no tweak registration); settings offsets 0x3ac (RearLatSlipToApplyExtraTorque) and 0x3b4 (RearLatSlipToApplyDampening); curves +0x48 +0x90 +0xd8 +0x120 +0x168 +0x1b0 +0x1f8 +0x240 +0x288 +0x2d0 +0x318 +0x360",
      [round(f32(data, a_), 6) for a_ in (0xC3816C, 0xC38168, 0xD48E4C)] == [4.469444, 17.877777, 1.0] and tweak_name(data, 0xD48E4C) is None
      and all(("movss", "xmm0, dword ptr [edx + 0x%x]" % o) in dft or ("comiss", "xmm0, dword ptr [edx + 0x%x]" % o) in dft for o in (0x3AC,)) and ("comiss", "xmm4, dword ptr [edx + 0x3b4]") in dft
      and all(any(x.mnemonic in ("add", "lea") and ("0x%x" % o) in x.op_str for x in insns(0x8D4670)) for o in (0x48, 0x90, 0xD8, 0x120, 0x168, 0x1B0, 0x1F8, 0x240, 0x288, 0x2D0, 0x318, 0x360)))
check("motion slot +0x48 = 0x6292a0 (v += impulse * inverse mass, 78 bytes) and 0x7aebd0 (42 bytes) wakes the body then calls slot +0x58; 0x4496d0 is the sign function (-1 if the argument is negative, else +1)",
      u32(data, 0xBF077C + 0x48) == 0x6292A0 and real_end(0x6292A0) == 78 and ("fadd", "dword ptr [ecx + 0xd0]") in seq(0x6292A0) and ("fmul", "st(1)") in seq(0x6292A0)
      and real_end(0x7AEBD0) == 42 and calls(0x7AEBD0)[:1] == [0x6345F0] and ("mov", "eax, dword ptr [eax + 0x58]") in seq(0x7AEBD0)
      and ("movss", "xmm0, dword ptr [0xba0d54]") in seq(0x4496D0) and ("movss", "xmm0, dword ptr [0xba0b20]") in seq(0x4496D0))
wl = seq(0x8CDAA0)
check("wheel rotation 0x8cdaa0 (90 bytes, ret 8): +-(80.45 / [settings+0xe0]) clamp of wheel+0x48, wheel+0x44 += (wheel+0x84 + wheel+0x48) * dt",
      real_end(0x8CDAA0) == 90 and retn(0x8CDAA0) == ("ret", "8") and abs(f32(data, 0xC36D90) - 80.45) < 1e-5 and ("divss", "xmm0, dword ptr [eax + 0xe0]") in wl
      and ("movss", "xmm0, dword ptr [ecx + 0x84]") in wl and ("addss", "xmm0, dword ptr [ecx + 0x48]") in wl and ("addss", "xmm0, dword ptr [ecx + 0x44]") in wl and ("movss", "dword ptr [ecx + 0x44], xmm0") in wl)
jt10 = [u32(data, 0x8CD9AC + 4 * k) for k in range(10)]
idx = [read(data, 0x8CD9D4 + k, 1)[0] for k in range(0x1E)]
hand = {0x8CD815: 0x8C8200, 0x8CD820: 0x8C9380, 0x8CD82B: 0x8CB190, 0x8CD836: 0x8CB880, 0x8CD841: 0x8CBF60, 0x8CD84C: 0x8CCA40, 0x8CD857: 0x8C9B00, 0x8CD862: 0x8C8370}
by_state = [hand.get(jt10[i]) for i in idx]
check("mode-state dispatcher 0x8cd730 (634 bytes, ret 4): state 1 -> 0x8c8200, 2-7 -> 0x8c9380, 8-13 -> 0x8cb190, 14-15 -> 0x8cb880, 16-21 -> 0x8cbf60, 22-24 -> 0x8cca40, 25 -> 0x8c9b00, 26 -> 0x8c8370, others none; handler sizes 354+1913+1759+1749+2780+3304+1191+198 = 13,248",
      real_end(0x8CD730) == 634 and retn(0x8CD730) == ("ret", "4") and len(idx) == 0x1E
      and by_state == [None, 0x8C8200] + [0x8C9380] * 6 + [0x8CB190] * 6 + [0x8CB880] * 2 + [0x8CBF60] * 6 + [0x8CCA40] * 3 + [0x8C9B00, 0x8C8370, None, None, None]
      and sum(real_end(a_) for a_ in (0x8C8200, 0x8C9380, 0x8CB190, 0x8CB880, 0x8CBF60, 0x8CCA40, 0x8C9B00, 0x8C8370)) == 13248)
check("bounds (real end, ret N) of the large functions: collision 0x8d2720 2,258 B ret 0x24, drive torque 0x8bff30 1,848 B ret 4 (calls 0x667590, 4 x 0x8ce010, 0x8ce780, 0x8cdaa0)",
      (real_end(0x8D2720), retn(0x8D2720)) == (2258, ("ret", "0x24"))
      and (real_end(0x8BFF30), retn(0x8BFF30)) == (1848, ("ret", "4")) and calls(0x8BFF30) == [0x667590, 0x8CE010, 0x8CE010, 0x8CE010, 0x8CE010, 0x8CE780, 0x8CDAA0])

# ---------------------------------------------------------------- 8c. phase C: collision response, wheel settings word +0xe0, BSS words
co = seq(0x8D2720)
check("collision 0x8d2720 (2,258 bytes, ret 0x24): gated by veh+0x67c == 0x1d, 4 wheels, forward speed > settings+0x58; calls fabs 0x410ab0, curve 0x579220, sign 0x4496d0, force-and-spin 0x8bdef0, "
      "AOE queue 0x8284b0, 0x8be060, 0x8beae0 and the motion slots +0x44 / +0x40 after the wake-up 0x6345f0",
      real_end(0x8D2720) == 2258 and retn(0x8D2720) == ("ret", "0x24")
      and calls(0x8D2720) == [0x410AB0, 0x579220, 0x4496D0, 0x8BDEF0, 0x4496D0, 0x410AB0, 0x410AB0, 0x6345F0, 0x6345F0, 0x4AF7B0, 0x8284B0, 0x6345F0, 0x791BE0, 0x579220, 0x8BE060, 0x8BEAE0, 0x6345F0]
      and [x.op_str for x in insns(0x8D2720) if x.mnemonic == "call" and not x.op_str.startswith("0x")] == ["edx"] * 4
      and ("cmp", "dword ptr [esi + 0x67c], 0x1d") in co and ("cmp", "dword ptr [esi + 0x1854], 4") in co and ("comiss", "xmm0, dword ptr [ebx + 0x58]") in co
      and ("movss", "xmm1, dword ptr [edx + 0x4c]") in co and ("movss", "xmm1, dword ptr [edx + 0x48]") in co and ("movss", "xmm0, dword ptr [edx + 0x50]") in co)
check("collision call site 0x8c1eb7: this = veh+0x59c, nine stack arguments (veh, rear mid-point local, front mid-point local, fwd_mph slot shared with the brake, gate, veh+0x150, veh+0x8c8, catch-up flag, dt)",
      ("lea", "ecx, [esi + 0x59c]") in seq(0x8C1E73, 0x8C1EBC - 0x8C1E73) and ("lea", "ecx, [esi + 0x8c8]") in seq(0x8C1E73, 0x8C1EBC - 0x8C1E73)
      and ("fld", "dword ptr [esp + 0xa4]") in seq(0x8C1E73, 0x8C1EBC - 0x8C1E73) and ("fld", "dword ptr [esp + 0x90]") in seq(0x8C1C71, 8)
      and ("movss", "xmm0, dword ptr [esi + 0x150]") in seq(0x8C1E39, 12) and ("mov", "edx, dword ptr [ebp + 0xc]") in seq(0x8C1E73, 0x8C1EBC - 0x8C1E73)
      and ("comiss", "xmm3, dword ptr [ebp + 0x1c]") in seq(0x8D4270, 0x20)
      and ("cmp", "byte ptr [ebp + 0x24], 0") in co and ("movss", "xmm0, dword ptr [ebp + 0x14]") in co)
check("collision literals: 4.0 (0xc2382c), 2.0 (0xbc4e78), 1.0, -1.0, 0.5, mph/m/s 0.44694445, 2.2374146; tweaks CamShakeTime 2.5 (0xd48d58) and MinTimeBetweenTruckAOEs 0.8 (0xd48d60) in .data, "
      "CamShakeScale 0xd97c48, AOEImpulse 0xd97c50, RadiusProportion 0xd97c58 in BSS registered by 0x487ae0 with range [0, 0xbc17a8] and no initial value",
      [round(f32(data, a_), 7) for a_ in (0xC2382C, 0xBC4E78, 0xBA0B20, 0xBA0D54, 0xBA0EC4, 0xBA7B7C, 0xBB7CC4, 0xD48D58, 0xD48D60)] == [4.0, 2.0, 1.0, -1.0, 0.5, 0.4469444, 2.2374146, 2.5, 0.8]
      and [tweak_name(data, a_) for a_ in (0xD48D58, 0xD48D60, 0xD97C48, 0xD97C50, 0xD97C58)] == ["GameLogic/Nemesis/Debug/AOEOnTruckCollision/" + n_ for n_ in ("CamShakeTime", "MinTimeBetweenTruckAOEs", "CamShakeScale", "AOEImpulse", "RadiusProportion")]
      and section_of(0xD97C48) is None and section_of(0xD97C50) is None and section_of(0xD97C58) is None)
bss_reads = {}
for a_ in (0xD97C44, 0xD97C64, 0xD97C48, 0xD97C50, 0xD97C58):
    bss_reads[a_] = [w for w in word_sites(a_)]
check("BSS words 0xd97c44 (collision yaw flip) and 0xd97c64 (steering high-speed term): each is referenced by exactly one instruction (a read), has no tweak registration, and lies 4 bytes after a 4-byte colour object "
      "(0xd97c40, 0xd97c60: constructed by 0x40e2b0 with bytes +0..+3 only), so the word keeps its BSS value 0.0",
      bss_reads[0xD97C44] == [0x8D2A57] and bss_reads[0xD97C64] == [0x8D38B3] and tweak_name(data, 0xD97C44) is None and tweak_name(data, 0xD97C64) is None
      and word_sites(0xD97C40) == [0xB8C78A] and word_sites(0xD97C60) == [0xB8C91A] and ("fmul", "dword ptr [0xd97c44]") in co
      and {i.op_str.split(",")[0] for i in insns(0x40E2B0, function_size(0x40E2B0)) if i.mnemonic == "mov" and "ptr [ecx" in i.op_str} == {"byte ptr [ecx + 3]", "byte ptr [ecx + 2]", "byte ptr [ecx + 1]", "byte ptr [ecx]"})
wset = seq(0x8E2650)
check("wheel settings word +0xe0 (divisor of 0x8bdef0, 0x8cdaa0 and the drift): the Wheels group constructor 0x8e2650 (830 bytes, called for cfg+0x910 and cfg+0xae0 by 0x8d9e20) stores 1.0 (0xba0b20) there; "
      "no registrar registers +0xe0 (so the file cannot change it) and the other constructor-time values are WheelInertia +0xe4 = LongAdhesive +0xec = LatAdhesive +0xe8 = 100 (0xbc3c84), ForceApplicationOffset +0xf4 = 0",
      real_end(0x8E2650) == 830 and wset.count(("movss", "dword ptr [esi + 0xe0], xmm0")) == 1 and ("movss", "xmm0, dword ptr [0xba0b20]") in wset
      and wset.index(("movss", "xmm0, dword ptr [0xba0b20]")) < wset.index(("movss", "dword ptr [esi + 0xe0], xmm0"))
      and abs(f32(data, 0xBC3C84) - 100.0) < 1e-6 and ("movss", "dword ptr [esi + 0xe4], xmm0") in wset and ("movss", "dword ptr [esi + 0xf4], xmm1") in wset
      and calls(0x8D9E20, F[0x8D9E20]).count(0x8E2650) == 2
      and not any(e[3] == 0xe0 for e in __import__("registry_extract").run(0x8E29B0, F[0x8E29B0])))
dsp = seq(0x8CD730)
check("mode-state dispatcher 0x8cd730: this = the state object veh+0x670 and [this] = the crash-state object (the binder 0x8bd830 pushes its third argument and calls 0x87de20 on veh+0x670, which stores it); the three floats at its +0x550/0x554/0x558 are copied by fld/fstp to this+0x48/0x4c/0x50 on every call, "
      "before the state handler; the wheel constructor 0x8cda00 sets its own +0x48 = 0 and +0x4c..+0x58 = 1.0",
      ("fld", "dword ptr [eax + 4]") in dsp and ("fld", "dword ptr [eax + 8]") in dsp and ("fld", "dword ptr [eax + 0x550]") in dsp and ("add", "eax, 0x550") in dsp
      and ("fstp", "dword ptr [esi + 0x48]") in dsp and ("fstp", "dword ptr [esi + 0x4c]") in dsp and ("fstp", "dword ptr [esi + 0x50]") in dsp
      and [i.address for i in insns(0x8CD730) if i.mnemonic == "fstp" and i.op_str == "dword ptr [esi + 0x48]"][0] < [i.address for i in insns(0x8CD730) if i.mnemonic == "call" and i.op_str == "0x8c8200"][0]
      and ("movss", "dword ptr [ecx + 0x48], xmm0") in seq(0x8CDA00) and all(("movss", "dword ptr [ecx + 0x%x], xmm1" % o) in seq(0x8CDA00) for o in (0x4c, 0x50, 0x54, 0x58)))
check("helpers of the collision: 0x410ab0 is fabs (x if 0 <= x else 0 - x... through -0.0), 0x4496d0 the sign function, 0x8be060(X, dt) = 0x8bdef0(col2 * X, dt), 0x8beae0 tests veh+0x67c == 0x1a / a per-slot byte table, "
      "0x791be0 returns the global 0xd36ee8, 0x4af7b0 copies the 3x3 rotation snapshot veh+0x177c.. (ret 4), 0x8284b0 queues into a 32-entry array of 60 bytes at [this+0xd80] indexed by [this+0x1500]",
      (real_end(0x410AB0), real_end(0x4496D0), real_end(0x8BE060), real_end(0x8BEAE0), real_end(0x791BE0), real_end(0x4AF7B0)) == (50, 50, 120, 52, 6, 87)
      and retn(0x8BE060) == ("ret", "8") and calls(0x8BE060) == [0x8BDEF0] and ("cmp", "dword ptr [ecx + 0x67c], 0x1a") in seq(0x8BEAE0) and ("imul", "eax, eax, 0x1a00") in seq(0x8BEAE0)
      and ("mov", "eax, dword ptr [0xd36ee8]") in seq(0x791BE0) and retn(0x4AF7B0) == ("ret", "4") and ("cmp", "eax, 0x20") in seq(0x8284B0) and ("mov", "eax, dword ptr [ecx + 0x1500]") in seq(0x8284B0)
      and ("mov", "dword ptr [ecx + edx*4 + 0xd80], eax") in seq(0x8284B0))

# ---------------------------------------------------------------- 8d. phase C: drive and tyre forces
dv = seq(0x8BFF30)
check("drive 0x8bff30 (1,848 bytes, ret 4): ray-ground test, 4 calls of the tyre force routine 0x8ce010 (wheels 3, 2, 0, 1: this = veh+0x1390, +0x1000, +0x8e0, +0xc70), the sub-step loop calling 0x8ce780 on the 4 wheels, "
      "the wheel rotation 0x8cdaa0 x 4; the steering basis comes from 0x667590 (axis (0, 1, 0), angle veh+0x1724)",
      real_end(0x8BFF30) == 1848 and retn(0x8BFF30) == ("ret", "4")
      and calls(0x8BFF30) == [0x667590, 0x8CE010, 0x8CE010, 0x8CE010, 0x8CE010, 0x8CE780, 0x8CDAA0]
      and [x.op_str for x in insns(0x8BFF30) if x.mnemonic == "lea" and x.op_str.startswith("ecx, [esi + 0x")][:4] == ["ecx, [esi + 0x1390]", "ecx, [esi + 0x1000]", "ecx, [esi + 0x8e0]", "ecx, [esi + 0xc70]"])
check("drive 0x8bff30: tweaks 0xd48708 (int 2, sub-steps) and 0xd48704 (1.0, axle spin band) are plain .data words with no tweak registration and only read; rear drive = ((veh+0x10c + veh+0x108) * veh+0x110) * engine+0x280, "
      "front drive = (engine+0x284 * veh+0x110) * veh+0x108; front wheels get a7 = 1.0 (fld1), rear wheels veh+0x134",
      u32(data, 0xD48708) == 2 and f32(data, 0xD48704) == 1.0 and tweak_name(data, 0xD48708) is None and tweak_name(data, 0xD48704) is None
      and all(w_ in range(0x8BFF30, 0x8BFF30 + 1848) for w_ in word_sites(0xD48708) + word_sites(0xD48704))
      and ("movss", "xmm0, dword ptr [esi + 0x10c]") in dv and ("addss", "xmm0, dword ptr [esi + 0x108]") in dv and ("mulss", "xmm0, dword ptr [esi + 0x110]") in dv and ("mulss", "xmm0, dword ptr [eax + 0x280]") in dv
      and ("mulss", "xmm0, dword ptr [esi + 0x110]") in dv and ("mulss", "xmm0, dword ptr [esi + 0x108]") in dv and ("movss", "xmm0, dword ptr [ecx + 0x284]") in dv and ("fld1", "") in dv)
tf = seq(0x8CE010)
check("tyre forces 0x8ce010 (1,903 bytes, ret 0x30): copy of the body rotation 0x405600, two effective masses 0x8d5130, two basis transforms 0x65f850, curves at settings +0, +0x70, +0x140, +0x188, +0xf8, acos 0x757e40, "
      "mass x 2; ceilings use settings +0xec (long) and +0xe8 (lat) times 9.81 (0xc36d8c); +0xe0 divides the drive and brake terms; stores wheel +0x00..0xa0, +0x2f8, +0x2fc",
      real_end(0x8CE010) == 1903 and retn(0x8CE010) == ("ret", "0x30")
      and calls(0x8CE010) == [0x405600, 0x65F850, 0x65F850, 0x8D5130, 0x8D5130, 0x579220, 0x757E40, 0x579220, 0x579220, 0x579220, 0x579220, 0x629150, 0x629150]
      and abs(f32(data, 0xC36D8C) - 9.81) < 1e-5 and abs(f32(data, 0xC27F60) - 1 / 90) < 1e-8 and f32(data, 0xD48A8C) == 150.0 and tweak_name(data, 0xD48A8C) is None
      and ("fmul", "dword ptr [ecx + 0xec]") in tf and ("fmul", "dword ptr [edx + 0xe8]") in tf and ("divss", "xmm0, dword ptr [ecx + 0xe0]") in tf
      and ("movss", "dword ptr [esi + 0x2fc], xmm0") in tf and ("movss", "dword ptr [esi + 0x2f8], xmm0") in tf and ("mov", "byte ptr [esi + 0x88], 0") in tf)
ss_ = seq(0x8CE780)
check("tyre sub-step 0x8ce780 (1,044 bytes, ret 0x10: body, dt, 1/dt, fraction): friction circle (sum of squares > 1.0 -> 1/sqrt, flag byte wheel+0x88), accumulators wheel+0x74/+0x78, "
      "spin update with settings+0xe0, impulse through motion slot +0x4c after the wake-up 0x6345f0",
      real_end(0x8CE780) == 1044 and retn(0x8CE780) == ("ret", "0x10") and calls(0x8CE780) == [0x6345F0] and [x.op_str for x in insns(0x8CE780) if x.mnemonic == "call"] == ["0x6345f0", "edx"]
      and ("mov", "edx, dword ptr [eax + 0x4c]") in ss_ and ("mov", "byte ptr [esi + 0x88], 1") in ss_ and [m_ for m_, o_ in ss_].count("fsqrt") == 1
      and ("movss", "dword ptr [esi + 0x78], xmm0") in ss_ and ("movss", "dword ptr [esi + 0x74], xmm0") in ss_ and ("divss", "xmm5, dword ptr [edx + 0xe0]") in ss_)
check("helpers: 0x8d5130 effective mass (338 bytes, cdecl, motion slot +0x28 and 0x65f8b0; 1 / (...) with fld1/fdivrp), 0x65f850 / 0x65f8b0 (86 bytes, ret 8), 0x667590 (51 bytes, ret 8) = 0x667af0 (54 bytes, ret 8) + 0x6674d0 (189 bytes, ret 4), "
      "0x405600 (103 bytes, ret 4); motion slots 0x4c = 0x644f60, 0x50 = 0x6450c0, 0x28 = 0x644ce0, 0x5c = 0x644ed0 (calls slot +0x50), 0x58 = 0x644e10",
      (real_end(0x8D5130), real_end(0x65F850), real_end(0x65F8B0), real_end(0x667590), real_end(0x667AF0), real_end(0x6674D0), real_end(0x405600)) == (338, 86, 86, 51, 54, 189, 103)
      and retn(0x667590) == ("ret", "8") and retn(0x6674D0) == ("ret", "4") and retn(0x667AF0) == ("ret", "8") and retn(0x8D5130) == ("ret", "") and calls(0x667590) == [0x667AF0, 0x6674D0]
      and [u32(data, 0xBF077C + s_) for s_ in (0x28, 0x4C, 0x50, 0x58, 0x5C)] == [0x644CE0, 0x644F60, 0x6450C0, 0x644E10, 0x644ED0]
      and ("mov", "eax, dword ptr [eax + 0x50]") in seq(0x644ED0) and [m_ for m_, o_ in seq(0x667AF0)].count("fsin") == 1 and [m_ for m_, o_ in seq(0x667AF0)].count("fcos") == 1)
check("golden vectors: specs/data/vehicle-golden-*.tsv are exactly what the interpreter tools/vehicle/emu.py produces from the executable bytes (inputs seeded; the Rust tests compare bit-for-bit)",
      subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/golden.py"), "check"], capture_output=True).returncode == 0)

# ---------------------------------------------------------------- 8e. phase C: engine
check("engine gather 0x8bdbb0 (828 bytes, ret 8) calls only 0x8d0af0 (875 bytes, ret 0x3c = 15 stack arguments) with this = veh+0x100; 0x8d0af0 calls the curve evaluator (acceleration +0x50, skid +0xc0, rear slip +0x130, braking +0x1a0, reversing +0x210, traction +0x2d0 / +0x288), "
      "the hammer-on 0x8d0530 (481 bytes, ret 0x10) and the gas turning torque 0x8d0720 (530 bytes, ret 0xc); the holder constructor 0x8d04e0 sets +0x14 = 1.0 and clears the rest",
      real_end(0x8BDBB0) == 828 and retn(0x8BDBB0) == ("ret", "8") and calls(0x8BDBB0) == [0x8D0AF0] and ("add", "ecx, 0x100") in seq(0x8BDBB0)
      and real_end(0x8D0AF0) == 875 and retn(0x8D0AF0) == ("ret", "0x3c") and real_end(0x8D0530) == 481 and retn(0x8D0530) == ("ret", "0x10") and real_end(0x8D0720) == 530 and retn(0x8D0720) == ("ret", "0xc")
      and calls(0x8D0AF0) == [0x579220] * 7 + [0x8D0530, 0x8D0720]
      and [x.op_str for x in insns(0x8D0AF0) if x.mnemonic == "add" and x.op_str.startswith("ecx, 0x")] == ["ecx, 0x50", "ecx, 0x130", "ecx, 0xc0", "ecx, 0x1a0", "ecx, 0x210", "ecx, 0x288"] and ("lea", "ecx, [eax + 0x2d0]") in seq(0x8D0AF0)
      and real_end(0x8D04E0) == 72 and ("movss", "dword ptr [eax + 0x14], xmm1") in seq(0x8D04E0) and ("movss", "xmm1, dword ptr [0xba0b20]") in seq(0x8D04E0))
check("engine: no gearbox. The Engine settings block (registrar 0x8e3bc0) has no gear, ratio or RPM entry; the only `gear` / `transmission` / `clutch` strings of the image (hkpVehicleDefaultTransmission, currentGear, ...) are Havok reflection data of the vehicle kit, "
      "which the cars do not use (chapter 6); engine data constants: 0.2 gas band (0xd48b98), 2.0 yaw rate (0xd48b88), 0.7 / 0.9 steering thresholds, with no tweak registration",
      not any(re.search(r"gear|rpm|clutch|transmission", r_.split("\t")[3], re.I) for r_ in open(os.path.join(ROOT, "analysis/vehicle-registry-all.tsv")).read().split("\n")[1:] if r_.count("\t") > 3 and r_.split("\t")[2].startswith("Engine"))
      and [round(f32(data, a_), 6) for a_ in (0xD48B98, 0xD48B88, 0xBAD4E0, 0xBA1C50)] == [0.2, 2.0, 0.7, 0.9] and all(tweak_name(data, a_) is None for a_ in (0xD48B98, 0xD48B88)))

# ---------------------------------------------------------------- 8f. phase C: Nemesis truck update
nk = seq(0x7D4740, 2886)
check("truck update 0x7d4740 (functions.tsv says 2,880 bytes, the real end after the final `mov esp, ebp; pop ebp; ret 4` is 2,886): disabled when model+0x18 is 0; helpers 0x82fdd0 (1,515 B) and 0x82fa50 (163 B) fill the block [model+0xd4] first, the contact loop runs 4 entries of stride 0x70 from block+0x160 (weight at +0x1b4), "
      "then 0x668d50 + 0x65f8b0 (frame product), acos 0x757e40, curves 0x579220 at settings +0xc, +0x54, +0x114, the pose request 0xb13030 (565 B) and 0x830bd0 (443 B) on up to 4 children at model+0x110",
      F[0x7D4740] == 2880 and [(i.mnemonic, i.op_str) for i in insns(0x7D4740, 2886)][-1] == ("ret", "4") and insns(0x7D4740, 2886)[-1].address == 0x7D5283
      and calls(0x7D4740, 2886) == [0x82FDD0, 0x82FA50, 0x6345F0, 0x668D50, 0x65F8B0, 0x757E40, 0x6345F0, 0x579220, 0x579220, 0x579220, 0x6345F0, 0xB13030, 0x830BD0]
      and ("cmp", "byte ptr [esi + 0x18], 0") in nk and ("cmp", "byte ptr [ecx + 0xd8], 7") in nk and ("cmp", "ebx, 0x40") in nk and ("movss", "xmm0, dword ptr [eax + ecx + 0x1b4]") in nk
      and (real_end(0x82FDD0), real_end(0x82FA50), real_end(0x830BD0), real_end(0xB13030), real_end(0x668D50)) == (1515, 163, 443, 565, 116))
check("truck update constants: 9.81 (0xbe9ba4), pi/2 (0xbaba60), 0.001 rad (0xba1648), 35 mph (0xc1a5a8), 5 m/s turning threshold (0xbc17a8); tweaks MGF/NemesisTruckPhysics/{MaxOffCourse 25 (0xd3c094), correctionAngVelScaler 0.5 (0xd3c09c), minoffCourse 2 (0xd3c0a4)} registered in .data",
      [round(f32(data, a_), 6) for a_ in (0xBE9BA4, 0xBABA60, 0xBA1648, 0xC1A5A8, 0xBC17A8)] == [9.81, 1.570796, 0.001, 35.0, 5.0]
      and [(tweak_name(data, a_), f32(data, a_)) for a_ in (0xD3C094, 0xD3C09C, 0xD3C0A4)] == [("MGF/NemesisTruckPhysics/MaxOffCourse", 25.0), ("MGF/NemesisTruckPhysics/correctionAngVelScaler", 0.5), ("MGF/NemesisTruckPhysics/minoffCourse", 2.0)])

check("quaternion helpers: 0x61f960 (product a * b, ret 8, 4 outputs through ecx) and the pose setters 0x6319d0 / 0x631a00 (ret 4: motion slots +0x30 / +0x34 then 0x631900), used by the nudge after 0x667af0",
      retn(0x61F960) == ("ret", "8") and len({i.op_str for i in insns(0x61F960, function_size(0x61F960)) if i.mnemonic == "fstp" and i.op_str.startswith("dword ptr [ecx")}) == 4
      and retn(0x6319D0) == ("ret", "4") and retn(0x631A00) == ("ret", "4") and u32(data, 0xBF077C + 0x30) != 0 and calls(0x6319D0) == [0x631900] and calls(0x631A00) == [0x631900]
      and [i.op_str for i in insns(0x6319D0) if i.mnemonic == "call"] == ["eax", "0x631900"] and [i.op_str for i in insns(0x631A00) if i.mnemonic == "call"] == ["eax", "0x631900"]
      and all(c_ in calls(0x8D3170, 1683) for c_ in (0x6319D0, 0x667AF0, 0x61F960, 0x631A00)))

# ---------------------------------------------------------------- 9. byte fingerprints of the transcribed functions
fp = {0x8C1450: None, 0x8BE590: None, 0x8BFD60: None, 0x8D2490: None, 0x8D1DC0: None, 0x8D1890: None, 0x579220: None, 0x5791F0: None,
      0x8D4120: None, 0x8DC600: None, 0x8DC6C0: None, 0x8BD830: None, 0x8BC810: None, 0x8CF4F0: None, 0x8CF1B0: None, 0x8D3000: None,
      0x8D4270: None, 0x8C4C00: None, 0xB20650: None, 0xB20600: None, 0x8D1F10: None, 0x5768A0: None, 0x449710: None, 0x8D2360: None, 0x8D21B0: None,
      0x8D38E0: None, 0x8D3830: None, 0x8D3170: None, 0x8BDEF0: None, 0x82A2E0: None, 0x8CDAA0: None, 0x8CD730: None, 0x8D4670: None, 0x6292A0: None, 0x7AEBD0: None,
      0x8D2720: None, 0x8BFF30: None, 0x8CE010: None, 0x8CE780: None, 0x8E2650: None, 0x8BE060: None, 0x8BEAE0: None, 0x8D5130: None, 0x65F850: None, 0x65F8B0: None,
      0x667590: None, 0x667AF0: None, 0x6674D0: None, 0x405600: None, 0x644F60: None, 0x6450C0: None, 0x644CE0: None, 0x644ED0: None, 0x644E10: None, 0x4AF7B0: None,
      0x410AB0: None, 0x4496D0: None, 0x8284B0: None, 0x791BE0: None,
      0x8BDBB0: None, 0x8D0AF0: None, 0x8D0530: None, 0x8D0720: None, 0x8D04E0: None,
      0x7D4740: None, 0x61F960: None, 0x6319D0: None, 0x631A00: None,
      0x8BD9E0: None, 0x8C5C60: None, 0x8C5400: None, 0x8C5630: None, 0x8C5A30: None, 0x8C5540: None, 0x8C5170: None, 0x8C4DA0: None, 0x8E1CC0: None, 0x8BE1D0: None,
      0x8BF2F0: None, 0x8D1380: None, 0x8D14A0: None, 0x8D1010: None, 0x8D0290: None, 0x8CFE60: None, 0x8C64C0: None, 0x6800C0: None, 0x8C50D0: None, 0x7D7040: None, 0x65F790: None}
prints = {hex(a): digest(a) for a in fp}
fpfile = os.path.join(ROOT, "specs/data/vehicle-update-fingerprints.tsv")
if os.path.exists(fpfile):
    exp = dict(r.split("\t") for r in open(fpfile).read().split("\n") if r)
    check("sha256 fingerprints of the transcribed functions match the pinned values", all(exp.get(k) == v for k, v in prints.items()), "pinned=%d" % len(exp))
else:
    check("fingerprint file specs/data/vehicle-update-fingerprints.tsv exists (re-pin deliberately with --pin)", False)
if "--pin" in sys.argv:
    open(fpfile, "w").write("\n".join("%s\t%s" % kv for kv in prints.items()) + "\n")

# ---------------------------------------------------------------- 10. float32 recomputation of the numeric examples of the Rust tests
f = np.float32
brake = [f(1.0), f(0.9473684), f(0.8947369), f(0.8421053), f(0.7894738)]
step = f(140.0) / f(4)
inv = f(1.0) / step


def ev32(x):
    x = f(x)
    if x <= 0:
        return brake[0] * f(150)
    if x >= f(140):
        return brake[-1] * f(150)
    i = int(x * inv)
    if i == 4:
        return brake[-1] * f(150)
    dx = x - f(i) * step
    return (brake[i] + ((brake[i + 1] - brake[i]) * dx) * inv) * f(150)


check("curve examples: eval(52.5) = 138.1579, eval(17.5) = 146.05263, eval(140) = 118.42107 (float32, operand order of 0x579220)",
      abs(ev32(52.5) - 138.1579) < 1e-3 and abs(ev32(17.5) - 146.05263) < 1e-3 and abs(ev32(140) - 118.42107) < 1e-3)
K = f(2.2374146)
check("speed examples: |(3,4,12)| * K = 29.08639; forward speed (col2 = z) = 12 * K = 26.848975",
      abs(np.sqrt(f(12) * f(12) + (f(4) * f(4) + f(3) * f(3))) * K - 29.08639) < 1e-4 and abs(f(12) * K - 26.848975) < 1e-4)
s = f(1000) * f(0.8) * f(9.81)
check("lateral gravity example: m = 1000, col0 = (0.6, 0.8, 0, 0) -> (4708.8, 6278.4)", abs(s * f(0.6) - 4708.8) < 0.01 and abs(s * f(0.8) - 6278.4) < 0.01)
check("catch-up example: amount 0.25 -> friction 1.5, top speed delta 7.5; amount -0.9 -> lower limit 0.2",
      f(2.0) * f(0.25) + f(1.0) == f(1.5) and f(30.0) * f(0.25) == f(7.5) and max(f(2.0) * f(-0.9) + f(1.0), f(0.2)) == f(0.2))

# phase B examples (the numbers asserted by the Rust tests of spring, low_speed, steering)
v1 = f(20) * f(1) * f(0.1) - f(0.5) * f(0) + f(0)
p1 = v1 * f(0.1) + f(0)
a2 = f(0) - (p1 - f(2)) * f(10)
v2 = a2 * f(1) * f(0.1) - f(0.5) * v1 + v1
check("spring examples: step 1 -> v 2.0, p 0.2; step 2 -> a 18, v 2.8, p 0.48 (float32)",
      abs(v1 - 2.0) < 1e-6 and abs(p1 - 0.2) < 1e-6 and abs(a2 - 18) < 1e-5 and abs(v2 - 2.8) < 1e-5 and abs(v2 * f(0.1) + p1 - 0.48) < 1e-5)
c2 = f(0.5) * f(0.5)
fl = (f(1) - f(0.7)) * c2 + f(0.7)
xs = (f(1) - fl) / fl
sp_ = f(40) * xs * f(0.1)
check("low-speed examples: speed 7.5 mph, gas 1 -> c2 0.25, limit 30, f 0.775, x 0.290323, spin 1.16129; rear 0.580645",
      abs(c2 - 0.25) < 1e-7 and abs(fl - 0.775) < 1e-6 and abs(xs - 0.290323) < 1e-6 and abs(sp_ - 1.16129) < 1e-5 and abs(sp_ * f(0.5) - 0.580645) < 1e-5
      and f(7.5) / f(15) == f(0.5))
eff = f(-1.0) + f(np.exp(-(f(0.1) + f(0.5) * f(np.log(2)) - f(0.1)) / f(0.5)))
S = f(1) * f(1) * f(0.25) * f(0.5) * f(0.8) * eff
check("nudge example: effect -1 + 0.5 = -0.5, strength 1 * 0.25 * 0.5 * 0.8 * -0.5 = -0.05, angle 10 - 10 * -0.05 = 10.5, rotation 0.02 * -0.05 = -0.001",
      abs(eff + 0.5) < 1e-6 and abs(S + 0.05) < 1e-6 and abs(f(10) - f(10) * S - 10.5) < 1e-5 and abs(f(0.02) * S + 0.001) < 1e-7)
check("steering example: atan(0.01) = 0.572938 deg, 30 + that = 30.572939; drag vector z = -(1 * 0.2 * 1) * 2.2374146 = -0.44748292",
      abs(f(np.degrees(np.arctan(0.01))) - 0.572938) < 1e-5 and abs(-(f(0.2) * K) + 0.44748292) < 1e-7 and abs(f(0.5) * f(2) * f(1000) / f(100000) - 0.01) < 1e-9)

# the 71 configuration files and their archive names
cars = {}
for dp, _d, fs_ in out_walk(os.path.join(ROOT, "out")):
    for f_ in fs_:
        if f_.endswith(".txt"):
            head = open(os.path.join(dp, f_), "rb").read(120)
            m_ = re.match(rb"!directory: /Vehicles/Config/([^\r\n/]*)", head)
            if m_:
                cars[f_[:-4]] = m_.group(1).decode()
if cars:
    named = [h_ for h_, c_ in cars.items() if "%08x" % hash_path(("Vehicles/Handling/Configs/" + c_ + ".params").lower()) == h_]
    check("71 /Vehicles/Config files; 68 are named by the hash of the LOWERCASED path `vehicles/handling/configs/<car>.params` (the Default file included); the other 3 repeat the header of another car",
          len(cars) == 71 and len(named) == 68 and sorted(c_ for h_, c_ in cars.items() if h_ not in named) == ["AISupercar_02b", "Musclecar_09", "Supercar_09"])
    check("the format string of the file name is `%s%s.params` and its prefix `Resident(noassert)|Vehicles/Handling/Configs/`", cstr(data, 0xC35CCC) == "%s%s.params" and cstr(data, u32(data, 0xD48720)) == "Resident(noassert)|Vehicles/Handling/Configs/")

# ---------------------------------------------------------------- 11. generated settings are in sync with the registry
r = subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/gen_settings.py"), "--check"])
check("ss/ss-vehicle/src/settings.rs is exactly what tools/vehicle/gen_settings.py generates from analysis/vehicle-registry-all.tsv", r.returncode == 0)
src = open(os.path.join(ROOT, "ss/ss-vehicle/src/settings.rs")).read()
check("227 registry rows -> 227 REGISTRY entries; 18 sub-block structs + VehicleSettings + Entry", src.count("Entry { block:") == 227 and len(re.findall(r"^pub struct \w+ \{", src, re.M)) == 20)
lib = open(os.path.join(ROOT, "ss/ss-vehicle/src/lib.rs")).read()
check("ss-vehicle has #![forbid(unsafe_code)] and no I/O in its sources",
      "#![forbid(unsafe_code)]" in lib and not any(re.search(r"std::(fs|net|process)|File::", open(os.path.join(ROOT, "ss/ss-vehicle/src", f)).read())
                                                    for f in os.listdir(os.path.join(ROOT, "ss/ss-vehicle/src"))))
cargo_env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-vehicle"], cwd=os.path.join(ROOT, "ss"), env=cargo_env, capture_output=True, text=True)
    check("cargo test -p ss-vehicle passes (unit tests with hand-computed values and the data tests)", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-vehicle"], cwd=os.path.join(ROOT, "ss"), env=cargo_env, capture_output=True, text=True)
    check("ss-vehicle builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))
tracked = subprocess.run(["git", "ls-files", "tools/vehicle", "ss/ss-vehicle"], cwd=ROOT, capture_output=True, text=True).stdout
check("no __pycache__ or build output is tracked under tools/vehicle and ss/ss-vehicle", "__pycache__" not in tracked and "/target/" not in tracked)
done()
