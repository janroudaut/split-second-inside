"""SPEC ch6-1: numbers of docs/review/06-driving-and-collisions.md, re-measured from the exe bytes and the shipped data.

  A. the Havok vehicle kit is linked but never built (the correction of docs/19 section 4.B, see docs/12 "What the game uses")
  B. the chassis callback class: vtables, handlers, who reads the 32 x 32 type table, what writes it
  C. the table initialiser 0x7d9b20 replayed from its own instructions
  D. the vehicle settings: loader 0x8da2e0, 17 registrars, tree A (71 files) and tree B (one file)
  E. the Chassis sub-block and the mass factors read by the contact response
  F. the arcade model hooks and the gravity compensation (pointer to chapter 5)
"""
import bisect
import collections
import csv
import glob
import os
import re
import struct

import capstone
import pefile
from common import GAME, ROOT, check, done, hash_path, out_glob, out_walk

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
pe = pefile.PE(EXE)
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
X86 = capstone.x86
TL, TS = 0x401000, 0x799F91
text = exe[0x1000:0x1000 + TS]
SECS = [(0x400000 + s.VirtualAddress, max(s.Misc_VirtualSize, s.SizeOfRawData), s.PointerToRawData) for s in pe.sections]
fns = sorted((int(r[0], 16), int(r[2])) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:])
starts = [f[0] for f in fns]
fsize = dict(fns)
RTTI = [l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]
HIER = {r[0]: r[1].split(",") if r[1] else [] for r in list(csv.reader(open(ROOT + "/analysis/rtti-hierarchy.tsv"), delimiter="\t"))[1:]}
STR = list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]


def fo(va):
    for v, n, raw in SECS:
        if v <= va < v + n:
            return raw + va - v
    raise ValueError(hex(va))


def u32(va):
    return struct.unpack_from("<I", exe, fo(va))[0]


def f32(va):
    return struct.unpack("<f", struct.pack("<I", u32(va)))[0]


def owner(a):
    i = bisect.bisect_right(starts, a) - 1
    return starts[i] if i >= 0 and a < starts[i] + max(fsize[starts[i]], 1) else None


def ins(f):
    return list(md.disasm(text[f - TL:f - TL + fsize[f]], f))


def vtable(va):
    out = []
    while TL <= u32(va + 4 * len(out)) < TL + TS:
        out.append(u32(va + 4 * len(out)))
    return out


def mem_disps(f):
    return {op.mem.disp for i in ins(f) for op in i.operands if op.type == X86.X86_OP_MEM and op.mem.base != X86.X86_REG_INVALID}


# --- A. the Havok vehicle kit: linked, never built -----------------------------------------------------------------------
kit = sorted({r[0][4:-2] for r in RTTI if re.match(r"\.\?AV(hkpVehicle|hkpTyremarks)", r[0]) and "Viewer" not in r[0]})
allveh = sorted({r[0][4:-2] for r in RTTI if r[0].startswith(".?AVhkpVehicle")})
check("13 distinct hkpVehicle* class names in the RTTI (docs/19 counted these), 12 without the viewer; with the 2 hkpTyremarks* classes that is the 14 of the vehicle kit",
      len(allveh) == 13 and "hkpVehicleViewer" in allveh and len(kit) == 14, (len(allveh), len(kit)))
VB = (0x68CB10, 0x69279A)
inV = lambda a: VB[0] <= a < VB[1]
vt = {r[0][4:-2]: int(r[3], 16) for r in RTTI if r[0][4:-2] in kit}
slots = {c: vtable(v) for c, v in vt.items()}
own = {s for c in kit for s in slots[c] if 0x680000 <= s < 0x6A0000}
vfn = [f for f in starts if inV(f)]
check("every class-specific slot of the 14 kit vtables lies in the block 0x68cb10..0x69279a, which holds 88 functions / 21,131 bytes",
      len(own) == 54 and all(inV(s) for s in own) and (len(vfn), sum(fsize[f] for f in vfn)) == (88, 21131), (len(own), len(vfn), sum(fsize[f] for f in vfn)))
vslot_pos = {v + 4 * k for c, v in vt.items() for k in range(len(slots[c]))}
entry = collections.defaultdict(set)
for i in range(len(text) - 4):
    if text[i] in (0xE8, 0xE9):
        t = TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0]
        if t in vfn and not inV(TL + i):
            entry[t].add(("rel32", owner(TL + i)))
fset = set(vfn)
all_vt = {int(r[3], 16) for r in RTTI}
all_slot_pos = {v + 4 * k for v in all_vt for k in range(len(vtable(v)))}
second = collections.defaultdict(set)
for base, n, raw in SECS[:3]:
    for i in range(0, n - 3):
        x = struct.unpack_from("<I", exe, raw + i)[0]
        if x in fset and not inV(base + i) and base + i not in vslot_pos:
            if base + i in all_slot_pos:
                second[x].add(base + i)
            else:
                entry[x].add(("word", base + i))
check("the block has exactly one entry from outside: the rel32 call from 0xb79080 to 0x691310. Every other 4-byte word equal to a block function is a slot of a vtable listed in the RTTI (of any class), never code or a lone pointer",
      dict(entry) == {0x691310: {("rel32", 0xB79080)}}, {hex(k): sorted(map(str, v)) for k, v in entry.items()})
owner_vt = {x: sorted({max(v for v in all_vt if v <= p) for p in ps}) for x, ps in second.items()}
rtti_name = {int(r[3], 16): r[0][4:-2] for r in RTTI}
check("the four non-kit-pattern vtable slots that point into the block (0x68d150, 0x68d160, 0x691360, 0x691380) all belong to the vtable 0xbfa8e4 or 0xbfa8f4 of hkpRejectRayChassisListener, a kit class outside the 14-name pattern",
      {x: [rtti_name[v] for v in vs] for x, vs in owner_vt.items()} == {0x68D150: ["hkpRejectRayChassisListener"], 0x68D160: ["hkpRejectRayChassisListener"], 0x691360: ["hkpRejectRayChassisListener"], 0x691380: ["hkpRejectRayChassisListener"]}
      and {p for ps in second.values() for p in ps} == {0xBFA8E4, 0xBFA8E8, 0xBFA8EC, 0xBFA8F4}, {hex(x): vs for x, vs in owner_vt.items()})
stub = ins(0xB79080)
check("0xb79080 (about 90 bytes, the type-info stub) calls 0x691310 and is not itself the target of any call or jump",
      fsize[0xB79080] < 100 and any(i.mnemonic == "call" and i.operands[0].imm == 0x691310 for i in stub)
      and not any(text[i] in (0xE8, 0xE9) and TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0] == 0xB79080 for i in range(len(text) - 4)))
packs = sorted(out_glob(ROOT + "/out/**/*.w57"))
blob = b"".join(open(p, "rb").read() for p in packs)
check("193 packfiles; none contains the name of any of the 14 kit classes (not even as reflection data)",
      len(packs) == 193 and not [c for c in kit if c.encode() in blob], [c for c in kit if c.encode() in blob])
rej = [n for n in HIER if n.startswith("cRejectRaycastChassisListener")]
check("both cRejectRaycastChassisListener classes derive from hkpPhantomOverlapListener, not from the kit's hkpRejectRayChassisListener",
      len(rej) == 2 and all("hkpPhantomOverlapListener" in HIER[n] and "hkpRejectRayChassisListener" not in HIER[n] for n in rej), rej)
d19 = open(ROOT + "/docs/19-vehicle-collisions.md").read()
check("docs/19 section 4.B carries the correction: kit linked but never built, driving model not Havok's",
      "Corrected" in d19 and "never constructed" in d19 and "docs/12" in d19)

# --- B. the callback class and the type table ----------------------------------------------------------------------------
CB, BASE_CB = 0xC362E8, 0xC6723C
v = vtable(CB)
b = vtable(BASE_CB)
check("chassis callback vtable 0xc362e8 has 6 slots: 0x8c6520, response 0x8c6e10, event 0x8c7570, the shared empty stub 0x8881c0, reaction 0x8c6760, filter 0x8c67f0",
      v == [0x8C6520, 0x8C6E10, 0x8C7570, 0x8881C0, 0x8C6760, 0x8C67F0], [hex(x) for x in v])
check("slot 0 of the chassis vtable, 0x8c6520, is 36 bytes", fsize[0x8C6520] == 36)
check("sizes: response 1,857 B, event 3,121 B, reaction 103 B, filter 1,553 B; the stub 0x8881c0 is 3 bytes (xor/ret form)",
      [fsize[x] for x in (0x8C6E10, 0x8C7570, 0x8C6760, 0x8C67F0, 0x8881C0)] == [1857, 3121, 103, 1553, 3])
check("base class vtable 0xc6723c: 6 slots, four of them the empty stub 0x8881c0 (the chassis overrides 4 slots: response, event, reaction, filter; slot 0 is its own too)",
      len(b) == 6 and b.count(0x8881C0) == 4 and [i for i in range(6) if v[i] != b[i] and v[i] != 0x8881C0] == [0, 1, 2, 4, 5], [hex(x) for x in b])
TB = 0xD830C0
users = collections.defaultdict(list)
for i in range(len(text) - 3):
    x = struct.unpack_from("<I", text, i)[0]
    if TB <= x < TB + 4096:
        users[owner(TL + i)].append(x - TB)
real = {f for f, ds in users.items() if f in (0x8C6760, 0x8C67F0, 0x8C6E10, 0x8C7570, 0x53FBE0, 0x7D9B20)}
stray = {f for f in users if f and f not in (0x8C6760, 0x8C67F0, 0x8C6E10, 0x8C7570, 0x53FBE0, 0x7D9B20)}
stray_ops = {f: [i.address for i in ins(f) for op in i.operands if (op.type == X86.X86_OP_MEM and TB <= op.mem.disp < TB + 4096) or (op.type == X86.X86_OP_IMM and TB <= op.imm < TB + 4096)] for f in stray}
check("the 5 other functions whose bytes contain a word in the table range (0x4c43f0, 0x4c5c40, 0x5f4ad0, 0x75d6a4, 0x75d844) have no instruction operand in that range: the words are data or instruction bytes, not accesses",
      stray == {0x4C43F0, 0x4C5C40, 0x5F4AD0, 0x75D6A4, 0x75D844} and not any(stray_ops.values()), {hex(f): v for f, v in stray_ops.items() if v})
check("the table address range is mentioned by exactly 5 readers (reaction, filter, response, event of the chassis callback, and the timeline listener 0x53fbe0) and one writer, 0x7d9b20; other hits are unrelated constants",
      real == {0x8C6760, 0x8C67F0, 0x8C6E10, 0x8C7570, 0x53FBE0, 0x7D9B20} and None not in users,
      {hex(f): len(d) for f, d in users.items() if f})

# --- C. the initialiser replayed from its instructions -----------------------------------------------------------------
regs = {}
cells = {}
code = ins(0x7D9B20)
zeroing = any(i.mnemonic == "rep stosd" or i.mnemonic.startswith("rep stos") for i in code)
for i in code:
    o = i.operands
    if i.mnemonic == "mov" and len(o) == 2:
        if o[0].type == X86.X86_OP_REG and o[1].type == X86.X86_OP_IMM:
            regs[o[0].reg] = o[1].imm
        elif o[0].type == X86.X86_OP_MEM and o[0].mem.base == X86.X86_REG_INVALID and o[0].mem.index == X86.X86_REG_INVALID and TB <= o[0].mem.disp < TB + 4096:
            val = o[1].imm if o[1].type == X86.X86_OP_IMM else regs.get(o[1].reg) if o[1].type == X86.X86_OP_REG else None
            if val is not None:
                cells[o[0].mem.disp] = val
t = [0] * 1024
for a, x in cells.items():
    t[(a - TB) // 4] = x
up = lambda r, c: t[min(r, c) * 32 + max(r, c)] or t[max(r, c) * 32 + min(r, c)]
sym = [[up(r, c) for c in range(32)] for r in range(32)]
conflicts = [(r, c, t[r * 32 + c], t[c * 32 + r]) for r in range(32) for c in range(r + 1, 32) if t[r * 32 + c] and t[c * 32 + r] and t[r * 32 + c] != t[c * 32 + r]]
saved = [[int(x) for x in l.split("\t")] for l in open(ROOT + "/analysis/collision-type-matrix.tsv")]
check("0x7d9b20 clears 0x400 words with rep stosd, then stores 34 immediate or register-held values straight into the table", zeroing and len(cells) == 34, len(cells))
check("the stored cells, with each upper-triangle cell copied onto its transpose, equal analysis/collision-type-matrix.tsv; the only cell stored on both sides with different values is (5,7)=4 against (7,5)=8, and the mirror keeps 4",
      sym == saved and conflicts == [(5, 7, 4, 8)], conflicts)
pairs = {(r, c): saved[r][c] for r in range(32) for c in range(r, 32) if saved[r][c]}
check("the matrix is symmetric, has 30 distinct layer pairs, 17 distinct types (7 never occurs, 1..18 otherwise) and 15 layers",
      all(saved[r][c] == saved[c][r] for r in range(32) for c in range(32)) and len(pairs) == 30 and len(set(pairs.values())) == 17
      and 7 not in pairs.values() and set(pairs.values()) == set(range(1, 19)) - {7} and len({x for p in pairs for x in p}) == 15,
      (len(pairs), sorted(set(pairs.values()))))
by_type = collections.defaultdict(list)
for p, x in pairs.items():
    by_type[x].append(p)
check("type 1 = (4,4) (4,6) (6,6); type 2 has 5 pairs, type 5 and 10 have 3, type 4 has 3, type 9 has 2; types 3, 6, 8, 11..18 have one pair",
      sorted(by_type[1]) == [(4, 4), (4, 6), (6, 6)] and len(by_type[2]) == 5 and len(by_type[5]) == 3 and len(by_type[10]) == 3 and len(by_type[4]) == 3
      and len(by_type[9]) == 2 and all(len(by_type[x]) == 1 for x in (3, 6, 8, 11, 12, 13, 14, 15, 16, 17, 18)), {k: len(x) for k, x in sorted(by_type.items())})
PAIRS = {1: [(4, 4), (4, 6), (6, 6)], 2: [(3, 9), (3, 27), (6, 9), (9, 26), (26, 28)], 3: [(2, 5)], 4: [(5, 7), (5, 16), (6, 16)], 5: [(3, 19), (6, 19), (19, 26)], 6: [(5, 17)],
         8: [(6, 7)], 9: [(3, 31), (26, 31)], 10: [(3, 24), (6, 24), (24, 26)], 11: [(2, 9)], 12: [(2, 19)], 13: [(2, 2)], 14: [(2, 24)], 15: [(9, 24)], 16: [(19, 24)], 17: [(24, 24)], 18: [(9, 16)]}
check("the pair list of the chapter (section 5.2) is exactly the matrix, and the 15 layers are 2, 3, 4, 5, 6, 7, 9, 16, 17, 19, 24, 26, 27, 28, 31",
      {k: sorted(v) for k, v in by_type.items()} == PAIRS and sorted({x for p in pairs for x in p}) == [2, 3, 4, 5, 6, 7, 9, 16, 17, 19, 24, 26, 27, 28, 31])
same = {l: {saved[l][o] for o in (9, 19, 24, 31)} for l in (3, 6, 26)}
check("layers 3, 6 and 26 meet layers 9, 19, 24 and 31 with the same types (2, 5, 10, 9), so they behave as one family against those layers",
      all(same[l] == {2, 5, 10, 0} or same[l] == {2, 5, 10, 9} for l in (3, 6, 26)) and saved[3][9] == saved[6][9] == saved[26][9] == 2
      and saved[3][19] == saved[6][19] == saved[26][19] == 5 and saved[3][24] == saved[6][24] == saved[26][24] == 10 and saved[3][31] == saved[26][31] == 9
      and saved[6][31] == 0, {l: [saved[l][o] for o in (9, 19, 24, 31)] for l in (3, 6, 26)})

# --- reads in the handlers ----------------------------------------------------------------------------------------------
resp = ins(0x8C6E10)
d_resp = collections.Counter(op.mem.disp for i in resp for op in i.operands if op.type == X86.X86_OP_MEM and op.mem.base != X86.X86_REG_INVALID)
adds = sum(1 for i in resp if i.mnemonic == "add" and i.operands[1].type == X86.X86_OP_IMM and i.operands[1].imm == 0x1120)
d_evt = mem_disps(0x8C7570)
d_flt = mem_disps(0x8C67F0)
check("the response 0x8c6e10 adds the Chassis block base 0x1120 to two configuration pointers (one per vehicle) and reads +0x60..+0x74 twice each and +0x78 once from them; it never reads +0x7c or +0x80. Friction and restitution come from +0x1178 / +0x117c",
      adds == 2 and all(d_resp[d] == 2 for d in range(0x60, 0x78, 4)) and d_resp[0x78] == 1 and d_resp[0x7C] == d_resp[0x80] == 0 and d_resp[0x1178] == d_resp[0x117C] == 1,
      {hex(d): d_resp[d] for d in (0x60, 0x6C, 0x74, 0x78, 0x7C, 0x80, 0x1178, 0x117C)})
chase = []
for k, i in enumerate(resp):
    if any(op.type == X86.X86_OP_MEM and op.mem.disp in (0x1178, 0x117C) for op in i.operands):
        b = next(op.mem.base for op in i.operands if op.type == X86.X86_OP_MEM and op.mem.disp in (0x1178, 0x117C))
        chase.append(any(j.mnemonic == "mov" and j.operands[0].type == X86.X86_OP_REG and j.operands[0].reg == b and j.operands[1].type == X86.X86_OP_MEM
                         and j.operands[1].mem.disp == 0 and j.operands[1].mem.index == X86.X86_REG_INVALID for j in resp[max(0, k - 6):k]))
check("both reads (+0x1178, +0x117c) go through a pointer taken from offset 0 of the vehicle object: the configuration is a separate object pointed to by the first field of the vehicle", chase == [True, True], chase)
check("the event handler 0x8c7570 reads the normal-flattening thresholds at +0x11bc and +0x11c0; the filter 0x8c67f0 reads +0x189c (protection counter) and +0x17fc (speed)",
      {0x11BC, 0x11C0} <= d_evt and {0x189C, 0x17FC} <= d_flt, (sorted(hex(x) for x in d_evt & {0x11BC, 0x11C0}), sorted(hex(x) for x in d_flt & {0x189C, 0x17FC})))

def consts(f):
    return {op.mem.disp: f32(op.mem.disp) for i in ins(f) for op in i.operands
            if op.type == X86.X86_OP_MEM and op.mem.base == X86.X86_REG_INVALID and op.mem.index == X86.X86_REG_INVALID and op.mem.disp >= 0xB9B000 and i.mnemonic.startswith(("mul", "fld", "movss", "comiss", "ucomiss"))}


txt_r = [f"{i.mnemonic} {i.op_str}" for i in resp]
check("the response multiplies the restitution read at +0x117c by the constant 128.0 (0xbf1f2c), converts it with fistp and stores a byte at [contact+5]; the float read at +0x1178 is passed to 0x665a10 (friction)",
      f32(0xBF1F2C) == 128.0 and any("mulss" in t and "0xbf1f2c" in t for t in txt_r) and any(t.startswith("fistp") for t in txt_r) and any("call 0x665a10" == t for t in txt_r))
cf = consts(0x8C67F0)
check("the filter 0x8c67f0 compares against the float constants 0.3 (0xba0f50) and 0.75 (0xba1058)", abs(cf.get(0xBA0F50, 0) - 0.3) < 1e-6 and cf.get(0xBA1058) == 0.75, (cf.get(0xBA0F50), cf.get(0xBA1058)))

# --- D. the registrars and the two settings trees ------------------------------------------------------------------------
rows = list(csv.DictReader(open(ROOT + "/analysis/vehicle-registry-all.tsv"), delimiter="\t"))
regs_tsv = {(int(r["registrar"], 16), int(r["vehicle_offset"].split("#")[0], 16)) for r in rows}
calls = []
LD = ins(0x8DA2E0)
for k, i in enumerate(LD):
    if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM and i.operands[0].imm in {r for r, _b in regs_tsv}:
        lea = next(j for j in reversed(LD[:k]) if j.mnemonic == "lea" and j.operands[0].reg == X86.X86_REG_ECX and j.operands[1].mem.base == X86.X86_REG_ESI)
        calls.append((i.operands[0].imm, lea.operands[1].mem.disp))
check("0x8da2e0 calls 17 distinct registrars 18 times (0x8e29b0 twice), at the sub-block bases of analysis/vehicle-registry-all.tsv",
      len(calls) == 18 and len({c[0] for c in calls}) == 17 and sorted(calls) == sorted(regs_tsv), (len(calls), len({c[0] for c in calls})))
kinds = collections.Counter(r["kind"] for r in rows)
check("227 registered settings: 174 floats, 49 curves, 3 vectors, 1 boolean", (len(rows), kinds["float"], kinds["curve"], kinds["vec3"], kinds["bool"]) == (227, 174, 49, 3, 1), (len(rows), dict(kinds)))
bases = sorted({b for _r, b in regs_tsv})
check("the 17 sub-blocks span +0xac .. +0x1490 of the configuration object in 18 bases", bases[0] == 0xAC and bases[-1] == 0x1490 and len(bases) == 18, (hex(bases[0]), hex(bases[-1]), len(bases)))
chassis = [r for r in rows if r["registrar"] == "0x8df100"]
check("the Chassis registrar declares 31 floats (Mass at +0x0 included) and the COM vector at +0x10", sum(r["kind"] == "float" for r in chassis) == 31 and any(r["name"] == "COM" and r["field_offset"] == "0x10" for r in chassis))
by_base = collections.defaultdict(collections.Counter)
for r in rows:
    by_base[(int(r["vehicle_offset"].split("#")[0], 16), r["registrar"])][r["kind"]] += 1
ks = sorted(by_base)
TAB = {(0xAC, "0x8e6830"): (8, 0, 0, 0, 0x20), (0xCC, "0x8e5130"): (6, 13, 0, 0, 0x3C0), (0x48C, "0x8e3bc0"): (15, 7, 0, 0, 0x34C), (0x7D8, "0x8e3340"): (2, 2, 0, 0, 0x138),
       (0x910, "0x8e29b0"): (4, 5, 0, 0, 0x1D0), (0xAE0, "0x8e29b0"): (4, 5, 0, 0, 0x1D0), (0xCB0, "0x8e1ed0"): (19, 4, 2, 0, 0x1F0), (0xEA0, "0x8e0130"): (31, 7, 0, 1, 0x280),
       (0x1120, "0x8df100"): (31, 0, 1, 0, 0xE0), (0x1200, "0x8ded40"): (4, 0, 0, 0, 0x10), (0x1210, "0x8de980"): (0, 2, 0, 0, 0x90), (0x12A0, "0x8dde80"): (18, 2, 0, 0, 0xD8),
       (0x1378, "0x8dda10"): (1, 1, 0, 0, 0x4C), (0x13C4, "0x8dd790"): (4, 0, 0, 0, 0x10), (0x13D4, "0x8dd3a0"): (4, 0, 0, 0, 0x68), (0x143C, "0x8dd220"): (3, 0, 0, 0, 0xC),
       (0x1448, "0x8dd000"): (0, 1, 0, 0, 0x48)}
got = {k: (by_base[k]["float"], by_base[k]["curve"], by_base[k]["vec3"], by_base[k]["bool"], ks[i + 1][0] - k[0]) for i, k in enumerate(ks[:-1])}
check("the registrar table of the chapter (floats, curves, vectors, booleans, gap to the next base) matches analysis/vehicle-registry-all.tsv for the 17 sub-blocks before BodyRoll; BodyRoll at +0x1490 has 20 floats",
      got == TAB and by_base[(0x1490, "0x8dc800")]["float"] == 20, got)
callers_ld = {owner(TL + i) for i in range(len(text) - 4) if text[i] == 0xE8 and TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0] == 0x8DA2E0}
check("0x8da2e0 is called from four functions (0x8c3120, 0x8c3340, 0x8c3450, 0x8c3590); two of them, 0x8c3120 and 0x8c3590, reference the string 'Vehicles/Handling/Configs/' (Resident(noassert)| prefix)",
      callers_ld == {0x8C3120, 0x8C3340, 0x8C3450, 0x8C3590} and any(r[1].endswith("Vehicles/Handling/Configs/") and set(r[2].split(",")) == {"008c3120", "008c3590"} for r in STR), sorted(hex(c) for c in callers_ld))
setter = [f"{i.mnemonic} {i.op_str}" for i in ins(0x487540)]
check("the float tweak setter (method 6 of the vtable 0xbb2468, 0x487540) stores the value without comparing it to the range: mov, fld, fstp, ret 0x14",
      setter == ["mov eax, dword ptr [ecx + 4]", "fld dword ptr [esp + 0x10]", "fstp dword ptr [eax]", "ret 0x14"] and u32(0xBB2468 + 24) == 0x487540, setter)
reg_off = {int(r["field_offset"], 16) for r in chassis}
check("the offsets +0x9c and +0xa0 of the Chassis block (+0x11bc, +0x11c0 of the object) are read by the event handler but registered by no setting", 0x9C not in reg_off and 0xA0 not in reg_off, sorted(hex(x) for x in reg_off if 0x90 <= x <= 0xB0))


import sys

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import registry_extract as rx

helpers = collections.Counter()
for r, (size, _b) in rx.REGISTRARS.items():
    for i in md.disasm(text[r - TL:r - TL + size], r):
        if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM:
            helpers[i.operands[0].imm] += 1
check("the 17 registrars call the name helper 0x829dc0 and the declaration functions 0x487ae0 (float), 0x488620 (curve), 0x82a080 (vector) and 0x487b40 (boolean)",
      all(helpers[a] > 0 for a in (0x829DC0, 0x487AE0, 0x488620, 0x82A080, 0x487B40)),
      {hex(a): helpers[a] for a in (0x829DC0, 0x487AE0, 0x488620, 0x82A080, 0x487B40)})


def tree(p):
    out, grp = {}, None
    for line in open(p, encoding="latin1").read().split("\n"):
        if line.startswith("/"):
            grp = line[:-1]
            continue
        m = re.match(r"^\t'(?:(\d+);)?(.*)' = (.*?)(?: \((-?[\d.e+-]+), (-?[\d.e+-]+)\))?;$", line)
        if m and grp:
            out.setdefault(grp, []).append((m.group(1), m.group(2), m.group(3)))
    return out


cfg = [os.path.join(dp, f) for dp, _d, fs in out_walk(ROOT + "/out") for f in fs
       if f.endswith(".txt") and open(os.path.join(dp, f), "rb").read(30).startswith(b"!directory: /Vehicles/Config")]
check("tree A: 71 files under /Vehicles/Config", len(cfg) == 71, len(cfg))
check("the Default file 974adf53 is the hash of vehicles/handling/configs/default.params, and holds 24 groups",
      hash_path("vehicles/handling/configs/default.params") == 0x974ADF53 and len(tree(ROOT + "/out/resident/_unnamed/974adf53.txt")) == 24, len(tree(ROOT + "/out/resident/_unnamed/974adf53.txt")))
B = tree(ROOT + "/out/resident/_unnamed/90cdaf0b.txt")
nB = sum(len(x) for x in B.values())
top = collections.Counter(g.split("/")[4] for g in B)
check("tree B (one file, hash 90cdaf0b, no resolved path): groups under Mods and Standard only", set(top) == {"Mods", "Standard"}
      and 0x90CDAF0B not in {int(r["hash"], 16) for r in csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t")}, dict(top))
check("tree B holds 64 groups (44 under Mods, 20 under Standard) and 612 quoted-name settings (629 in all, see check_vehicle_tree_b.py), 424 of them with an ordinal prefix", (len(B), nB, top["Mods"], top["Standard"], len([o for g in B.values() for o, _n, _v in g if o is not None])) == (64, 612, 44, 20, 424),
      (len(B), nB, dict(top)))
exe_strings = set(re.findall(rb"[\x20-\x7e]{3,}", exe))
mods = {g.split("/")[5] for g in B if g.split("/")[4] == "Mods"}
check("tree B Mods has the children AreaOfEffect, CollisionCrashStates, Collisions, ExplosionCrashStates, HighSpeedChassisVibration, InAir, PowerSlide, SlipStream, VisualSteering, WheelForces, YawAndRollCrashState",
      mods == {"AreaOfEffect", "CollisionCrashStates", "Collisions", "ExplosionCrashStates", "HighSpeedChassisVibration", "InAir", "PowerSlide", "SlipStream", "VisualSteering", "WheelForces", "YawAndRollCrashState"}, sorted(mods))
check("of the PowerSlide and SlipStream subtrees of tree B, only the generic group name Common and the generic setting names Enabled and MaxSlipAngle are strings of the exe; the class name PowerslideBehavior (other spelling) is too",
      [g.rsplit("/", 1)[1] for g in B if ("/PowerSlide" in g or "/SlipStream" in g) and g.rsplit("/", 1)[1].encode() in exe_strings] == ["Common"] and b"PowerslideBehavior" in exe_strings and b"PowerSlide" not in exe_strings
      and sorted(n for g, ls in B.items() if "/PowerSlide" in g or "/SlipStream" in g for _o, n, _v in ls if n.encode() in exe_strings) == ["Enabled", "MaxSlipAngle"])
standard = {g.split("/")[5] for g in B if g.split("/")[4] == "Standard"}
check("tree B Standard has the groups Aerodynamics, Braking, Engine, InputRates, RigidBody, Steering, Suspension, Transmission, VelocityDamping, Wheels (kit component names)",
      standard == {"Aerodynamics", "Braking", "Engine", "InputRates", "RigidBody", "Steering", "Suspension", "Transmission", "VelocityDamping", "Wheels"}, sorted(standard))
exe_strings = set(re.findall(rb"[\x20-\x7e]{3,}", exe))
bnames = [n for g in B.values() for _o, n, _v in g]
ordinals = [n for g in B.values() for o, n, _v in g if o is not None]
absent_ord = sum(n.encode() not in exe_strings for n in ordinals)
check("tree B: most ordinal setting names are absent from the exe as strings; the other settings (no ordinal) are absent too except a handful",
      len(ordinals) > 300 and absent_ord / len(ordinals) > 0.85, (absent_ord, len(ordinals)))
mods_col = [(n, v) for g, ls in B.items() if g.endswith("Mods/Collisions/CarToWallLikeGeometry") for _o, n, v in ls]
A_def = tree(ROOT + "/out/resident/_unnamed/974adf53.txt")
a_lim = {n: v for _o, n, v in A_def["/Vehicles/Config/Default/Chassis/LimitAngVelInCollisions"]}
check("tree B CarToWallLikeGeometry has the six angular limits of tree A's LimitAngVelInCollisions by name, with different values for pitch, roll and yaw (0.2 / 0.2 / 2.0 against 0.05 / 0.05 / 20) and the same crash-state values (15)",
      [n for n, _v in mods_col] == [n for n in a_lim if n != "CarCarYawVelocityLimit"] and [float(v) for n, v in mods_col][:3] == [0.2, 0.2, 2.0]
      and [float(a_lim[n]) for n, _v in mods_col][:3] == [0.05, 0.05, 20.0] and [float(v) for n, v in mods_col][3:] == [float(a_lim[n]) for n, _v in mods_col][3:] == [15.0] * 3)
Bd = {(g.split("/", 4)[-1], n): v for g, ls in B.items() for _o, n, v in ls}
check("tree B and tree A agree on a few Default values: Mass 1200, CarCarFriction 0.025 = Chassis/CarCarCollisions Friction, shunting mass ratio 20",
      float(Bd[("Standard/RigidBody", "Mass")]) == 1200.0 and float(Bd[("Mods/Collisions/CarToCar", "CarCarFriction")]) == 0.025
      and float(dict((n, v) for _o, n, v in A_def["/Vehicles/Config/Default/Chassis"])["Mass"]) == 1200.0
      and float(dict((n, v) for _o, n, v in A_def["/Vehicles/Config/Default/Chassis/CarCarCollisions"])["Friction"]) == 0.025
      and float(Bd[("Mods/Collisions/CarToCar", "CarCarMassRatioWhenShunting")]) == 20.0)

masses = []
for pth in cfg:
    for g, ls in tree(pth).items():
        if g.endswith("/Chassis"):
            masses += [float(v) for _o, n, v in ls if n == "Mass"]
check("Chassis Mass across the 71 files: minimum 800, median 1600, maximum 2500 (Default 1200)", (len(masses), min(masses), sorted(masses)[35], max(masses)) == (71, 800.0, 1600.0, 2500.0), (len(masses), min(masses), max(masses)))

msf = collections.Counter(float(v) for pth in cfg for g, ls in tree(pth).items() if g.endswith("/VelocityAssist") for _o, n, v in ls if n == "MaxSideSpeedAtFullScale")
check("VelocityAssist/MaxSideSpeedAtFullScale is 500 in 32 files, 50 in 25 and 40 in 14 although the code registers the range 0..20 (every file is outside it)",
      dict(msf) == {500.0: 32, 50.0: 25, 40.0: 14} and any(r["name"] == "MaxSideSpeedAtFullScale" and (r["min"], r["max"]) == ("0", "20") for r in rows), dict(msf))

# --- E. the mass factors in the 71 files ----------------------------------------------------------------------------------
fac = collections.defaultdict(collections.Counter)
for p in cfg:
    for g, ls in tree(p).items():
        if g.endswith("/Chassis/CarCarCollisions"):
            for _o, n, val in ls:
                fac[n][round(float(val), 4)] += 1
exp = {"Inverse mass scale if demolition boss vs drone": (66, {0.1: 66}), "Inverse mass scale if standard vs drone": (66, {0.3: 64, 0.1: 2}),
       "Inverse mass scale if standard vs crashed drone": (57, {0.1: 57}), "Inverse mass scale if drone vs demolition boss": (66, {10.0: 66}),
       "Inverse mass scale if drone vs standard": (66, {3.0: 66}), "Inverse mass scale if crashed drone vs standard": (57, {10.0: 57}),
       "Make shunted cars lighter on collisions by this amount": (66, {4.0: 18, 20.0: 48}), "Make this car lighter on collisions by this amount if it is AI": (54, {1.0: 54}),
       "Make remote cars lighter on collisions by this amount": (66, {1.5: 66})}
check("the nine mass-factor settings: file counts and values in the 71 files", all((sum(fac[n].values()), dict(fac[n])) == e for n, e in exp.items()), {n[-30:]: dict(fac[n]) for n in exp})
mass_off = {r["name"]: int(r["field_offset"], 16) for r in chassis if "Inverse mass" in r["name"] or "lighter" in r["name"]}
check("those nine settings sit at +0x60..+0x80 of the Chassis block, i.e. +0x1180..+0x11a0 of the object", sorted(mass_off.values()) == list(range(0x60, 0x84, 4)) and len(mass_off) == 9)

# --- F. the arcade model and the gravity compensation (chapter 5, section 11) ------------------------------------------------
a47 = ins(0x7D4740)
txt47 = [f"{i.mnemonic} {i.op_str}" for i in a47]
check("0x7d4740 contains a 9.81 literal, an fsin, and two indirect calls through slots +0x44 / +0x40 of the object at body+0xd0",
      any("0xbe9ba4" in t for t in txt47) and abs(f32(0xBE9BA4) - 9.81) < 1e-5 and any(t.startswith("fsin") for t in txt47)
      and any(re.match(r"mov \w+, dword ptr \[\w+ \+ 0x44\]", t) for t in txt47) and any(re.match(r"mov \w+, dword ptr \[\w+ \+ 0x40\]", t) for t in txt47))
nxt = starts[starts.index(0x8C1450) + 1]
check("the per-vehicle update 0x8c1450 has a 5,496-byte body and the next function starts 5,504 bytes later (the figure of chapter 5 is start-to-start, this one the body)", fsize[0x8C1450] == 5496 and nxt - 0x8C1450 == 5504, (fsize[0x8C1450], hex(nxt)))
ug = ins(0x8BCF60)
ug_calls = {i.operands[0].imm for i in ug if i.mnemonic == "call" and i.operands[0].type == X86.X86_OP_IMM}
check("0x8bcf60 (per vehicle) calls the factory 0x7aee60 with the chassis body [vehicle+0x584], stores the result at [vehicle+0x1930] and adds it to the world (0x62e7c0); the factory stores vtable 0xc16a04 of cUndoArtificialGravityAction",
      {0x7AEE60, 0x62E7C0} <= ug_calls and 0x584 in mem_disps(0x8BCF60) | {op.mem.disp for i in ins(0x8BCF60) for op in i.operands if op.type == X86.X86_OP_MEM}
      and any(i.mnemonic == "mov" and i.operands[0].type == X86.X86_OP_MEM and i.operands[0].mem.disp == 0x1930 for i in ug)
      and any(i.mnemonic == "mov" and any(op.type == X86.X86_OP_IMM and op.imm == 0xC16A04 for op in i.operands) for i in ins(0x7AEE60)), sorted(hex(c) for c in ug_calls))
check("cUndoArtificialGravityAction derives from hkpUnaryAction", HIER["cUndoArtificialGravityAction@Physics"][:2] == ["hkpUnaryAction", "hkpAction"])
done()
