"""SPEC physics-1: the Physics:: layer around Havok 5.5 (docs/review/05-physics.md).

Measured on the exe bytes (capstone listings, vtables, raw scans, data section) and on analysis/*.tsv:
  A. bring-up: 0x4a9200 builds the Havok heap and the cPhysicsManager; heap sizes per start mode; manager layout
  B. the Havok world: hkpWorldCinfo values replayed from 0x634190 + 0x53a110 (member table read from the exe)
  C. collision filter: cCollisionFilter is an hkpGroupFilter; the layer table replayed from 0x7da200
  D. contact callbacks, event pool, collision timeline queue
  E. triggers, phantoms, break-off parts, activation listeners
  F. time of impact: manager, rejection rules, tweak variables
  G. pools and sizes, memory watchdog, job pool, dead tweak variables
  H. what happens in one substep of 0x4b2670 (the 38 direct calls)
  I. smaller facts (gravity action, run gate, reject-ray listeners, file names, dummy bodies, RTTI census, custom constraints, level export classes)
  J. substep details (arcade model, wheel rays, empty listeners) and the licence strings
"""
import bisect
import collections
import csv
import re
import struct

import capstone
import pefile
from capstone.x86 import X86_OP_IMM, X86_OP_MEM, X86_OP_REG, X86_REG_ESP
from common import GAME, ROOT, check, done

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
pe = pefile.PE(EXE)
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
SECS = [(0x400000 + s.VirtualAddress, s.Misc_VirtualSize, s.PointerToRawData, s.SizeOfRawData) for s in pe.sections]
TEXT_LO, TEXT_HI = 0x401000, 0xB9AF91
FNS = sorted((int(r[0], 16), int(r[2])) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:])
FN_START = [f[0] for f in FNS]
HIER = {r[0]: r[1].split(",") if len(r) > 1 and r[1] else [] for r in list(csv.reader(open(ROOT + "/analysis/rtti-hierarchy.tsv"), delimiter="\t"))[1:]}
STR = {int(r[0], 16): r[1] for r in list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:] if r and r[0]}
VT = {}
for r in list(csv.reader(open(ROOT + "/analysis/physics-vtables.tsv"), delimiter="\t"))[1:]:
    VT.setdefault(r[0].split("@")[0], []).append((int(r[1], 16), [int(x, 16) for x in r[3].split()] if len(r) > 3 else []))
RTTI = [l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]


def fo(va):
    """File offset of va; None when va lies in the zero-initialised tail (BSS) of a section."""
    for v, vs, ro, rs in SECS:
        if v <= va < v + max(vs, rs):
            return ro + va - v if va - v < rs else None
    raise ValueError(hex(va))


def va_of(off):
    for v, vs, ro, rs in SECS:
        if ro <= off < ro + rs:
            return v + off - ro


def u32(va):
    o = fo(va)
    return 0 if o is None else struct.unpack_from("<I", exe, o)[0]


def u8(va):
    o = fo(va)
    return 0 if o is None else exe[o]


def f32(va):
    return struct.unpack("<f", struct.pack("<I", u32(va)))[0]


def cstr(va):
    o = fo(va)
    if o is None:
        return None
    e = exe.find(b"\0", o)
    s = exe[o:e]
    return s.decode("latin-1") if len(s) >= 3 and all(32 <= c < 127 or c in (9, 10) for c in s) else None


def fn_end(a):
    i = bisect.bisect_right(FN_START, a)
    return min(FN_START[i] if i < len(FN_START) else a + 0x1000, a + 0x2000)


def ins(a, end=None):
    end = end or fn_end(a)
    o = fo(a)
    out = []
    for i in md.disasm(exe[o:o + (end - a)], a):
        if i.mnemonic == "int3":
            break
        out.append(i)
    return out


def raw(a, end):
    """Instruction texts of a whole address range, padding included (for runs of tiny functions)."""
    o = fo(a)
    return [f"{i.mnemonic} {i.op_str}".strip() for i in md.disasm(exe[o:o + end - a], a)]


def fn(a, end=None):
    """Instruction texts 'mnemonic operands' of the function at a (up to the next function start)."""
    return [f"{i.mnemonic} {i.op_str}".strip() for i in ins(a, end)]


def has(seq, sub):
    n = len(sub)
    return any(seq[k:k + n] == sub for k in range(len(seq) - n + 1))


def order(seq, items):
    """True when items occur in seq in this order (gaps allowed)."""
    k = 0
    for x in seq:
        if k < len(items) and x == items[k]:
            k += 1
    return k == len(items)


def calls(a, end=None):
    return [int(i.op_str, 16) for i in ins(a, end) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def owner(a):
    i = bisect.bisect_right(FN_START, a) - 1
    return FN_START[i]


IAT = {imp.address: imp.name.decode() for ent in pe.DIRECTORY_ENTRY_IMPORT for imp in ent.imports if imp.name}
TEXT = exe[fo(TEXT_LO):fo(TEXT_LO) + TEXT_HI - TEXT_LO]
KIND = {0x487A20: "int", 0x487A80: "uint", 0x487AE0: "float", 0x487B40: "bool", 0x487B90: "enum", 0x487C50: "string"}


def tweak_sites():
    """name -> {kind, addr, init, min, max, site} of the static tweak registrations in the init area 0xb662d0..0xb90000."""
    sg = lambda v: v - (1 << 32) if v >= 1 << 31 else v
    lst = list(md.disasm(exe[fo(0xB662D0):fo(0xB662D0) + 0xB90000 - 0xB662D0], 0xB662D0))
    out = {}
    for k, i in enumerate(lst):
        if i.mnemonic == "call" and i.op_str.startswith("0x") and int(i.op_str, 16) in KIND:
            w = lst[max(0, k - 12):k]
            for q in range(len(w) - 1, -1, -1):
                if w[q].mnemonic in ("ret", "int3"):
                    w = w[q + 1:]
                    break
            pu = [x for x in w if x.mnemonic == "push" and x.op_str.startswith("0x")]
            if len(pu) < 2:
                continue
            nm = cstr(int(pu[-1].op_str, 16))
            if nm is None:
                continue
            kind, var = KIND[int(i.op_str, 16)], int(pu[-2].op_str, 16)
            rec = {"kind": kind, "addr": var, "site": i.address}
            if kind in ("int", "uint") and len(pu) >= 4:
                rec["min"], rec["max"] = sg(int(pu[-3].op_str, 16)), sg(int(pu[-4].op_str, 16))
            if fo(var) is None:
                rec["init"] = 0
            elif kind == "float":
                rec["init"] = f32(var)
            elif kind == "bool":
                rec["init"] = u8(var)
            else:
                rec["init"] = u32(var)
            out[nm] = rec
    return out


TW = tweak_sites()


def refs_dword(v, lo=TEXT_LO, hi=TEXT_HI):
    """Addresses in .text where the 32-bit value v occurs (immediates and absolute operands)."""
    p, i, out = struct.pack("<I", v), 0, []
    while True:
        i = TEXT.find(p, i)
        if i < 0:
            return out
        out.append(TEXT_LO + i)
        i += 1


def refs_rel32(target):
    """Sites of E8/E9 rel32 transfers to target (raw scan, independent of calls.tsv)."""
    out = []
    for i in range(len(TEXT) - 5):
        if TEXT[i] in (0xE8, 0xE9):
            rel = struct.unpack_from("<i", TEXT, i + 1)[0]
            if (TEXT_LO + i + 5 + rel) & 0xFFFFFFFF == target:
                out.append(TEXT_LO + i)
    return out


check("helper self-test: has() and order() reject a wrong sequence and accept a right one (so the instruction-sequence checks below can fail)",
      not has(["a", "b"], ["b", "a"]) and not order(["a", "b"], ["b", "a"]) and order(["a", "x", "b"], ["a", "b"]) and has(["a", "b", "c"], ["b", "c"]))

# ============================================================ A. bring-up, heap and manager
print("== A. bring-up")
bring = ins(0x4A9200)
cs = [int(i.op_str, 16) for i in bring if i.mnemonic == "call" and i.op_str.startswith("0x")]
check("0x4a9200 order: config builder 0x53bfb0, Havok heap 0x53b760, gravity holder 0x7aecd0, manager ctor 0x53a040, manager init 0x53b0d0",
      [c for c in cs if c in (0x53BFB0, 0x53B760, 0x7AECD0, 0x53A040, 0x53B0D0)] == [0x53BFB0, 0x53B760, 0x7AECD0, 0x53A040, 0x53B0D0], [hex(c) for c in cs])
t = fn(0x4A9200)
check("0x4a9200 zeroes a 0x2c-byte config, then allocates 0x24 bytes (heap object), 4 bytes (gravity holder) and 0xc0d0 bytes (manager) with 0x530290",
      has(t, ["push 0x2c", "lea eax, [esp + 0xc]", "push 0", "push eax", "mov esi, ecx", "call 0x756760"])
      and order(t, ["push 0x24", "call 0x530290", "push 4", "call 0x530290", "push 0xc0d0", "call 0x530290"]))
check("the heap object (ctor 0x53b760) lands in game+0xa8 and the manager (ctor 0x53a040) in game+0xac, which is stored just before the init call 0x53b0d0",
      t.index("call 0x53b760") < t.index("mov dword ptr [esi + 0xa8], eax") < t.index("call 0x7aecd0") < t.index("call 0x53a040") < t.index("mov dword ptr [esi + 0xac], eax") < t.index("call 0x53b0d0"))

# --- start modes (config builder 0x53bfb0)
mode_cfg = fn(0x53BFB0)
check("config builder: mode 1 (\"profiler\"): +0x10=1 +0x14=0x1200000 +0x1c=0x200000 +0x18=0x400 +0x24=+0x20=0x100000 +0x28=1",
      has(mode_cfg, ["mov eax, 0x100000", "mov dword ptr [esi + 0x10], ebx", "mov byte ptr [esi + 0x28], bl", "mov dword ptr [esi + 0x14], 0x1200000",
                     "mov dword ptr [esi + 0x1c], 0x200000", "mov dword ptr [esi + 0x18], 0x400", "mov dword ptr [esi + 0x24], eax", "mov dword ptr [esi + 0x20], eax"]) and "mov ebx, 1" in mode_cfg)
check("config builder: default mode 0: +0x10=0 +0x14=0x700000 +0x1c=0x80000 +0x20=0x60000 +0x24=0x100000 +0x18=0x200000 +0x28=0",
      has(mode_cfg, ["mov dword ptr [esi + 0x10], 0", "mov dword ptr [esi + 0x14], 0x700000", "mov dword ptr [esi + 0x1c], 0x80000", "mov dword ptr [esi + 0x20], 0x60000",
                     "mov dword ptr [esi + 0x24], 0x100000", "mov dword ptr [esi + 0x18], 0x200000", "mov byte ptr [esi + 0x28], 0"]))
check("each of the three comparisons reads the string at 0xd73ecc (the tweak game_setup/havok_tool, section G), falling back to the global 0xd728f0; both are zero in the file",
      mode_cfg.count("mov eax, dword ptr [0xd73ecc]") == 3 and mode_cfg.count("mov eax, dword ptr [0xd728f0]") == 3 and u32(0xD73ECC) == 0 and u32(0xD728F0) == 0)
check("config builder: mode 2 (\"VDB_lite\") +0x14=0x1e00000, slabs 0x200000, +0x18=0x100000; mode 3 (\"VDB_full\") +0x14=0x2800000, slabs 0x300000",
      has(mode_cfg, ["mov dword ptr [esi + 0x10], 2", "mov dword ptr [esi + 0x14], 0x1e00000", "mov eax, 0x200000", "jmp 0x53c06f"])
      and has(mode_cfg, ["mov dword ptr [esi + 0x10], 3", "mov dword ptr [esi + 0x14], 0x2800000", "mov eax, 0x300000"])
      and has(mode_cfg, ["mov byte ptr [esi + 0x28], bl", "mov dword ptr [esi + 0x1c], eax", "mov dword ptr [esi + 0x18], 0x100000", "mov dword ptr [esi + 0x24], eax", "mov dword ptr [esi + 0x20], eax"]))
mode_strings = [cstr(int(re.search(r"0x[0-9a-f]+", x).group(0), 16)) for x in mode_cfg if x.startswith("push 0xb") or x.startswith("push 0xc")]
check("the mode names compared are \"profiler\", \"VDB_lite\", \"VDB_full\" (command line or variable)",
      [s for s in mode_strings if s] == ["profiler", "VDB_lite", "VDB_full"], mode_strings)

# --- heap object (0x53b760)
hp = fn(0x53B760)
check("Havok heap total = (count-1)*cfg[+0x20] + cfg[+0x14] + cfg[+0x1c] + 0x401000 + [0xd18b88]",
      has(hp, ["mov ecx, dword ptr [edi + 8]", "sub ecx, 1", "imul ecx, dword ptr [edi + 0x20]", "add ecx, dword ptr [edi + 0x14]", "xor ebx, ebx", "add ecx, dword ptr [edi + 0x1c]"])
      and "lea eax, [eax + ecx + 0x401000]" in hp and u32(0xD18B88) == 0xFFFFFFFF)
total0 = (1 - 1) * 0x60000 + 0x700000 + 0x80000 + 0x401000 - 1
check("default heap = 0xb80fff bytes (12,062,719), logged as \"HAVOK HEAP: SHIPPING VERSION (blocksize=%d)\"",
      total0 == 0xB80FFF and cstr(0xBCAB24) == "HAVOK HEAP: SHIPPING VERSION (blocksize=%d)\n" and "push 0xbcab24" in hp, hex(total0))
check("Havok heap object (0x24 bytes): [+0]=block, [+4]=total, [+8]=cfg+0x18, [+0xc]=large-block allocator 0x6645f0 (0x18), [+0x10]=free-list memory 0x6640c0 (0xc38), [+0x14]=thread memory 0x65fee0 (0x330), [+0x1c]=stack of cfg+0x1c bytes, [+0x20]=cfg+0x1c, [+0x18]=watchdog",
      all(x in hp for x in ("mov dword ptr [esi + 4], eax", "mov dword ptr [esi], eax", "mov dword ptr [esi + 0xc], eax", "mov dword ptr [esi + 0x10], eax", "mov dword ptr [esi + 0x14], eax",
                            "mov ebx, dword ptr [edi + 0x1c]", "mov dword ptr [esi + 0x20], ebx", "mov dword ptr [esi + 0x1c], eax", "mov ecx, dword ptr [edi + 0x18]", "mov dword ptr [esi + 8], ecx",
                            "push 0xc38", "push 0x330", "call 0x6645f0", "call 0x6640c0", "call 0x65fee0")))
wd = fn(0x53D0E0)
check("cHavokMemoryWatchdog ctor 0x53d0e0: vtable 0xbcad10, [+8]=threshold, [+0xc]=0 (flag), global 0xd71268=this",
      has(wd, ["mov dword ptr [eax + 8], ecx", "mov dword ptr [0xd71268], eax", "mov dword ptr [eax], 0xbcad10", "mov byte ptr [eax + 0xc], 0"]))

# --- manager constructor 0x53a040 and init 0x53b0d0
mc = fn(0x53A040)
check("manager ctor 0x53a040: 256 contact-event slots of 0xc0 bytes from +0x10, then the 32x32 type matrix filler 0x7d9b20",
      has(mc, ["lea edi, [esi + 0x10]", "mov ebx, 0xff"]) and "add edi, 0xc0" in mc and "call 0x7d9b20" in mc, mc[:12])
check("manager ctor zeroes the fields +0xc018 (world) .. +0xc030 and +0xc0c0",
      all(any(x.startswith(f"mov dword ptr [esi + {o}]") for x in mc) for o in ("0xc018", "0xc01c", "0xc020", "0xc024", "0xc028", "0xc02c", "0xc030", "0xc0c0")))
mi = calls(0x53B0D0)
want = [0x53A110, 0x53AA20, 0x539DD0, 0x539F20, 0x7D96C0, 0x539E30, 0x5A4A40, 0x53ACE0, 0x539EA0, 0x53AC60, 0x53D760, 0x53D780, 0x53DAC0]
sel = [c for c in mi if c in want]
check("manager init 0x53b0d0: world, filter, listeners, timeline listener, dummy bodies, job pool, VDB, replay object, world table, path buffers (in this order)",
      sel == [0x53A110, 0x53AA20, 0x539DD0, 0x539F20, 0x7D96C0, 0x539E30, 0x5A4A40, 0x53ACE0, 0x539EA0, 0x53AC60, 0x53D760, 0x53D780, 0x53DAC0], [hex(c) for c in sel])
mt = fn(0x53B0D0)
check("manager init stores, in order: the mode into +0xc034, the callback manager into +0xc030, the dummy-body object into +0xc0cc, the path buffers (0x430 bytes) into +0xc0c4; the world pointer +0xc018 is read three times between",
      order(mt, ["mov dword ptr [esi + 0xc034], eax", "mov ecx, dword ptr [esi + 0xc018]", "mov dword ptr [esi + 0xc030], eax", "mov dword ptr [esi + 0xc0cc], eax", "mov dword ptr [esi + 0xc0c4], eax"]) and "push 0x430" in mt)
check("manager init is bracketed by the profiler markers \"world/threading/debugging/therest.cPhysicsManager\"",
      {cstr(int(m, 16)) for x in mt for m in re.findall(r"0x[0-9a-f]{6}", x) if x.startswith("push")} >=
      {"world.cPhysicsManager", "threading.cPhysicsManager", "debugging.cPhysicsManager", "therest.cPhysicsManager"})
check("manager sub-objects: callback manager 0x53c6f0 (0x44), filter 0x7d9ca0 (0x110), timeline listener 0x540520 (0x18040), post-step listeners 0x53e170 (8), job pool 0x53ec60 (0x500), replay object 0x7d94c0 (0x1144)",
      all(x in "\n".join(fn(a)) for a, x in ((0x53B0D0, "push 0x44"), (0x539F20, "push 0x18040"), (0x539DD0, "push 8"), (0x539E30, "push 0x500"), (0x539EA0, "push 0x1144"), (0x53AA20, "push 0x110"))), "")
f53aa20 = fn(0x53AA20)
check("0x53aa20 builds the filter (0x110 bytes, ctor 0x7d9ca0), stores it at +0xc02c, then calls 0x7da200 with (world = [+0xc018], 0x20)",
      has(f53aa20, ["push 0x27", "push 0x110"]) and has(f53aa20, ["call 0x7d9ca0", "mov ecx, dword ptr [esi + 0xc018]", "push 0x20", "push ecx", "mov ecx, eax"])
      and f53aa20.index("mov dword ptr [esi + 0xc02c], eax") < f53aa20.index("call 0x7da200"))

# ============================================================ B. the world (hkpWorldCinfo)
print("== B. world")


def members():
    a, out = 0xD2BBB8, {}
    while True:
        nm = u32(a)
        s = cstr(nm) if nm else None
        if not s:
            return out
        out[u32(a + 16) >> 16] = (s, u32(a + 12) & 0xFF)
        a += 24


MEM = members()
check("the exe holds the reflection table of hkpWorldCinfo (42 members from 'gravity' at +0x10 to 'frameMarkerPsiSnap' at +0xc8)",
      len(MEM) == 42 and MEM[0x10][0] == "gravity" and MEM[0xC8][0] == "frameMarkerPsiSnap" and MEM[0x50][0] == "collisionTolerance", len(MEM))


class Emu:
    """Just enough x86/x87/SSE to replay the world-cinfo constructor and its overrides."""

    def __init__(self):
        self.mem, self.reg, self.fpu, self.xmm = {}, {"esp": 0}, [], {}
        md.detail = True

    def rn(self, r):
        return md.reg_name(r)

    def ea(self, op):
        m = op.mem
        a = m.disp
        if m.base:
            a += self.reg[self.rn(m.base)]
        if m.index:
            a += self.reg[self.rn(m.index)] * m.scale
        return a

    def rv(self, r):
        n = self.rn(r)
        if n in self.reg:
            return self.reg[n]
        full = {"al": "eax", "cl": "ecx", "dl": "edx", "bl": "ebx", "dx": "edx", "cx": "ecx", "ax": "eax"}[n]
        return self.reg.get(full, 0) & (0xFFFF if n.endswith("x") else 0xFF)

    def ld(self, op):
        if op.mem.base and isinstance(self.reg.get(self.rn(op.mem.base)), tuple):
            return self.reg[self.rn(op.mem.base)]
        a = self.ea(op)
        if op.mem.base == 0 and op.mem.index == 0:
            return ("PTR", a) if a == 0xD710AC else u32(a)
        return self.mem.get(a, 0)

    def run(self, start, end, on_call):
        for i in md.disasm(exe[fo(start):fo(start) + end - start], start):
            m, o = i.mnemonic, i.operands
            if m == "call":
                on_call(i.operands[0].imm, i)
            elif m == "push":
                self.reg["esp"] -= 4
            elif m == "lea":
                self.reg[self.rn(o[0].reg)] = self.ea(o[1])
            elif m == "xor" and o[0].type == X86_OP_REG and o[1].type == X86_OP_REG and o[0].reg == o[1].reg:
                self.reg[self.rn(o[0].reg)] = 0
            elif m == "mov":
                if o[0].type == X86_OP_MEM:
                    self.mem[self.ea(o[0])] = o[1].imm if o[1].type == X86_OP_IMM else self.rv(o[1].reg)
                elif o[1].type == X86_OP_MEM:
                    self.reg[self.rn(o[0].reg)] = self.ld(o[1])
                elif o[1].type == X86_OP_IMM:
                    self.reg[self.rn(o[0].reg)] = o[1].imm
                else:
                    self.reg[self.rn(o[0].reg)] = self.rv(o[1].reg)
            elif m == "fld":
                self.fpu.append(struct.unpack("<f", struct.pack("<I", self.ld(o[0])))[0])
            elif m == "fldz":
                self.fpu.append(0.0)
            elif m == "fld1":
                self.fpu.append(1.0)
            elif m in ("fst", "fstp"):
                self.mem[self.ea(o[0])] = struct.unpack("<I", struct.pack("<f", self.fpu[-1]))[0]
                if m == "fstp":
                    self.fpu.pop()
            elif m == "fmul":
                self.fpu[-1] *= struct.unpack("<f", struct.pack("<I", self.ld(o[0])))[0] if o[0].type == X86_OP_MEM else self.fpu[-2]
            elif m == "movss":
                if o[0].type == X86_OP_MEM:
                    self.mem[self.ea(o[0])] = self.xmm[o[1].reg]
                else:
                    self.xmm[o[0].reg] = self.ld(o[1])
            elif m == "xorps":
                self.xmm[o[0].reg] = 0
            elif m == "subss":
                a, b = self.xmm[o[0].reg], self.xmm[o[1].reg]
                self.xmm[o[0].reg] = ("NEG", b) if isinstance(b, tuple) else struct.unpack("<I", struct.pack("<f", struct.unpack("<f", struct.pack("<I", a))[0] - struct.unpack("<f", struct.pack("<I", b))[0]))[0]
            elif m == "sub" and o[0].type == X86_OP_REG and o[0].reg == X86_REG_ESP:
                self.reg["esp"] -= o[1].imm
            elif m == "ret":
                return


emu = Emu()
SOLVER = u32(0xD18B64)


def mk(addr, this, argval=None):
    emu.reg.update(eax=this, ecx=this)
    s = emu.reg["esp"]
    if argval is not None:
        emu.mem[s - 4] = argval
    emu.reg["esp"] = s - 8
    emu.run(addr, fn_end(addr), lambda *a: None)
    emu.reg["esp"] = s


def on_call(t, i):
    if t == 0x634190:
        mk(t, emu.reg["ecx"])
    elif t == 0x634060:
        mk(t, emu.reg["ecx"], emu.mem[emu.reg["esp"]])
        emu.reg["esp"] += 4
    elif t == 0x634090:
        # jump-table entry 8 (SOLVER_TYPE_8ITERS_HARD = index 8 of the table at 0x63416c), edx=8 as set by the dispatcher
        emu.reg.update(eax=emu.reg["ecx"], edx=8)
        emu.reg["esp"] -= 4
        emu.run(u32(0x63416C + 4 * SOLVER), u32(0x63416C + 4 * SOLVER) + 0x30, lambda *a: None)
        emu.reg["esp"] += 8


emu.reg.update(edi=9, esi=0, esp=0, edx=0)
emu.run(0x53A152, 0x53A225, on_call)
W = {MEM[o][0]: emu.mem.get(0x10 + o) for o in MEM}
fl = lambda v: struct.unpack("<f", struct.pack("<I", v))[0]
print("   world cinfo replay:", {k: (round(fl(v), 6) if isinstance(v, int) and k in ("collisionTolerance", "expectedMaxLinearVelocity", "solverTau", "solverDamp", "deactivationReferenceDistance", "iterativeLinearCastEarlyOutDistance", "expectedMinPsiDeltaTime") else v)
                              for k, v in W.items() if v is not None and not isinstance(v, tuple)})
check("solver type variable 0xd18b64 (tweak \"Physics/SolverType/SolverType\", no .params file sets it) starts at 8 = SOLVER_TYPE_8ITERS_HARD; the replay of that jump-table entry gives tau 0.9, damping 1.1, 8 iterations",
      SOLVER == 8 and TW["Physics/SolverType/SolverType"]["addr"] == 0xD18B64 and cstr(u32(0xD18B20 + 4 * SOLVER)) == "SOLVER_TYPE_8ITERS_HARD" and abs(fl(W["solverTau"]) - 0.9) < 1e-6 and abs(fl(W["solverDamp"]) - 1.1) < 1e-6 and W["solverIterations"] == 8)
check("broad phase AABB = +-3500 on each axis (0x634060 called with 7000.0)", fl(W["broadPhaseWorldAabb"]) == -3500.0 and fl(emu.mem[0x10 + 0x40]) == 3500.0)
check("collision tolerance 0.05, expected max linear velocity 200, min PSI delta time 1/30, size of the TOI event queue 100 (default 250 overridden)",
      abs(fl(W["collisionTolerance"]) - 0.05) < 1e-7 and fl(W["expectedMaxLinearVelocity"]) == 200.0 and abs(fl(W["expectedMinPsiDeltaTime"]) - 1 / 30) < 1e-6 and W["sizeOfToiEventQueue"] == 100)
check("simulationType = 3 (MULTITHREADED: the 4 enum strings are consecutive INVALID, DISCRETE, CONTINUOUS, MULTITHREADED)", W["simulationType"] == 3 and
      [cstr(a) for a in (0xBEEC10, 0xBEEC28, 0xBEEC44, 0xBEEC60)] == ["SIMULATION_TYPE_INVALID", "SIMULATION_TYPE_DISCRETE", "SIMULATION_TYPE_CONTINUOUS", "SIMULATION_TYPE_MULTITHREADED"])
check("deactivation enabled (1), simulation islands enabled (1), min desired island size 8, reference distance 0.1",
      W["enableDeactivation"] == 1 and W["enableSimulationIslands"] == 1 and W["minDesiredIslandSize"] == 8 and abs(fl(W["deactivationReferenceDistance"]) - 0.1) < 1e-7)
check("TOI settings: weld rejection on, linear-cast early-out 0.005, 20 iterations, response rotate-normal 0 (default 0.2 overridden), multithreaded TOIs on",
      W["enableToiWeldRejection"] == 1 and abs(fl(W["iterativeLinearCastEarlyOutDistance"]) - 0.005) < 1e-7 and W["iterativeLinearCastMaxIterations"] == 20 and W["toiCollisionResponseRotateNormal"] == 0 and W["processToisMultithreaded"] == 1)
check("the border behaviour is 1 and the filter pointers start empty (the cCollisionFilter is installed afterwards by 0x7da200)",
      W["broadPhaseBorderBehaviour"] == 1 and W["collisionFilter"] == 0)
tw = fn(0x53A110)
check("0x53a110 builds the world with the version-check argument 0xc544 through hkpWorld ctor 0x62c5c0 and installs a 0xb20-byte TOI manager at [simulation+0x3c]",
      "push 0xc544" in tw and "call 0x62c5c0" in tw and "push 0xb20" in tw and "call 0x5409f0" in tw and "mov dword ptr [edi + 0x3c], eax" in tw)
check("hkpWorld.cpp carries the string \"** Havok libs built with version [\" and the build tag is Havok-5.5.0-r1", cstr(0xBE9960) == "** Havok libs built with version [" and cstr(0xBFDB90) == "Havok-5.5.0-r1")
g = fn(0x7AECD0)
check("gravity: the holder (4 bytes) stores itself in 0xd710ac, loads \"Generic/Params/ArtificialGravity.params\" (0xabc460), copies the tweak 0xd37b30 (default 9.81) into [this] and logs \"Gravity is %f\"",
      "mov dword ptr [0xd710ac], esi" in g and cstr(0xC16A34) == "Resident(noassert)|Generic/Params/ArtificialGravity.params" and "push 0xc16a34" in g and "call 0xabc460" in g
      and has(g, ["movss xmm0, dword ptr [0xd37b30]", "movss dword ptr [esi], xmm0"]) and abs(f32(0xD37B30) - 9.81) < 1e-5 and cstr(0xC16A24) == "Gravity is %f\n" and "push 0xc16a24" in g)
GRAV = open(ROOT + "/out/resident/generic/params/artificialgravity.params").read()
check("the shipped file sets Physics/ArtificialGravity/Gravity = 16.0 (range 0 .. 49.05), not the 9.81 default of the variable",
      "/Physics/ArtificialGravity:" in GRAV and "Gravity = 16.0 (0.0, 49.049999);" in GRAV, GRAV.strip().splitlines()[-1])
g2 = fn(0x7AEDB0)
check("0x7aedb0 (called every substep from 0x4b2d74) re-reads the tweak and, when it changed, writes -g into the world through 0x629710",
      "call 0x629710" in g2 and any("0xd37b30" in x for x in g2) and any(i.address == 0x4B2D74 for i in ins(0x4B2670, 0x4B2670 + 0x2000) if i.mnemonic == "call" and i.op_str == "0x7aedb0"))

# ============================================================ C. collision filter
print("== C. collision filter")
check("cCollisionFilter derives from hkpGroupFilter and the four filter interfaces (Havok 5.5 layout)",
      HIER["cCollisionFilter@Physics"] == "hkpGroupFilter,hkpCollisionFilter,hkReferencedObject,hkBaseObject,hkpCollidableCollidableFilter,hkpShapeCollectionFilter,hkpRayShapeCollectionFilter,hkpRayCollidableFilter".split(","))
cf = {v: s for v, s in VT["cCollisionFilter"]}
check("five vtables (0xc1ca54 main, 0xc1ca48, 0xc1ca34, 0xc1ca28, 0xc1ca1c) of 4,2,2,4,2 slots; the collidable-collidable one overrides slot 0 with 0x7da120",
      [len(cf[v]) for v in (0xC1CA54, 0xC1CA48, 0xC1CA34, 0xC1CA28, 0xC1CA1C)] == [4, 2, 4, 2, 2] and cf[0xC1CA34][0] == 0x7DA120, {hex(k): len(v) for k, v in cf.items()})
c606050 = fn(0x606050)
check("hkpGroupFilter::isCollisionEnabled (0x606050): group = bits 16-31, layer = bits 0-4, sub-system id bits 5-9, don't-collide-with bits 10-14, table at +0x34",
      all(x in c606050 for x in ("test esi, 0xffff0000", "test eax, 0xffff0000", "test edx, 0x3e0", "test eax, 0x3e0", "and ecx, 0x1f", "and eax, 0x1f", "test dword ptr [edx + eax*4 + 0x34], esi")), "")
c6280 = fn(0x606280)
check("filter base ctor 0x606280: 32 table words at +0x34..+0xb0 set to 0xffffffff (all enabled), +0x20=2, next system group +0x30=0",
      sum(1 for x in c6280 if re.match(r"mov dword ptr \[esi \+ 0x(3[4-9a-f]|[4-9a-b][0-9a-f]|b0)\], eax", x)) == 32 and "mov dword ptr [esi + 0x20], 2" in c6280 and "mov dword ptr [esi + 0x30], 0" in c6280)
check("cCollisionFilter ctor 0x7d9ca0: five vtables, then [+0x100]=[+0x104]=0 (system-group array)",
      fn(0x7D9CA0)[:3] == ["push esi", "mov esi, ecx", "call 0x606280"] and "mov dword ptr [esi + 0x100], eax" in fn(0x7D9CA0))

# replay of the layer setup
OPS = {0x6061A0: "enable_bitfield", 0x606240: "disable_bitfield", 0x6061E0: "enable_pair", 0x606210: "disable_pair"}
FLAG_NAMES = {0xD3C614: "HavokVDB/AllowFurnitureCollisions", 0xD3C61C: "HavokVDB/Allow aoe debris collisions", 0xD3C624: "HavokVDB/Allow furniture debris collisions",
              0xD3C62C: "Physics/Debug/EnableDynamicPartSelfCollision", 0xD3C634: "Physics/Debug/EnableDynamicPartsFurnitureCollision",
              0xD840C0: "Physics/Debug/EnableDebrisSelfCollision", 0xD840C8: "Physics/Debug/EnableDebrisAoeCollision"}


FLAGS = {a: u8(a) for a in FLAG_NAMES}
check("the seven filter flags read from the file are: five set (.data bytes 1) and two clear (BSS, outside the file image)",
      FLAGS == {0xD3C614: 1, 0xD3C61C: 1, 0xD3C624: 1, 0xD3C62C: 1, 0xD3C634: 1, 0xD840C0: 0, 0xD840C8: 0} and fo(0xD840C0) is None and fo(0xD840C8) is None, {hex(k): v for k, v in FLAGS.items()})


def replay(flags):
    tab, log = [0xFFFFFFFF] * 32, []

    def apply(t, a, b):
        if t == 0x6061A0:
            for i in range(32):
                if a >> i & 1:
                    tab[i] |= b
                if b >> i & 1:
                    tab[i] |= a
        elif t == 0x606240:
            for i in range(32):
                if a >> i & 1:
                    tab[i] &= ~b & 0xFFFFFFFF
                if b >> i & 1:
                    tab[i] &= ~a & 0xFFFFFFFF
        elif t == 0x6061E0:
            tab[a] |= 1 << b
            tab[b] |= 1 << a
        else:
            tab[a] &= ~(1 << b) & 0xFFFFFFFF
            tab[b] &= ~(1 << a) & 0xFFFFFFFF
        log.append((OPS[t], a, b))

    def run(start):
        code = {i.address: i for i in md.disasm(exe[fo(start):fo(start) + fn_end(start) - start], start)}
        pc, stack, zf = start, [], False
        while True:
            i = code[pc]
            nxt = pc + i.size
            if pc == 0x7D9F9A:
                pc, stack = 0x7D9FC6, []
                continue
            if i.mnemonic == "push":
                stack.append(i.operands[0].imm & 0xFFFFFFFF if i.operands[0].type == X86_OP_IMM else None)
            elif i.mnemonic == "call":
                t = i.operands[0].imm
                if t in OPS:
                    a, b = stack.pop(), stack.pop()
                    apply(t, a, b)
                elif t == 0x7D9D90:
                    run(t)
                elif t not in (0x62FE60, 0x54AD60):
                    raise ValueError(hex(t))
            elif i.mnemonic == "cmp" and i.operands[0].type == X86_OP_MEM and i.operands[0].mem.base == 0:
                zf = flags[i.operands[0].mem.disp] == i.operands[1].imm
            elif i.mnemonic == "je" and zf:
                nxt = i.operands[0].imm
            elif i.mnemonic == "jne" and not zf:
                nxt = i.operands[0].imm
            elif i.mnemonic == "ret":
                return
            pc = nxt

    md.detail = True
    run(0x7DA200)
    return tab, log


TAB, LOG = replay(FLAGS)
pairs = {(a, b) for a in range(32) for b in range(a, 32) if TAB[a] >> b & 1}
NSITES = sum(1 for c in calls(0x7DA200) + calls(0x7D9D90) if c in OPS)
check("the setup 0x7da200 (+0x7d9d90) has 117 operation call sites, 112 of them executed with the static flags (the other 5 are guarded by the flags); the layer table it produces is symmetric",
      NSITES == 117 and len(LOG) == 112 and all((TAB[a] >> b & 1) == (TAB[b] >> a & 1) for a in range(32) for b in range(32)), f"ops={len(LOG)}")
check("153 unordered layer pairs collide (incl. self-pairs); layer 0 collides with all 32 layers; layers 1, 18 and 20 collide with layer 0 only",
      len(pairs) == 153 and TAB[0] == 0xFFFFFFFF and TAB[1] == TAB[18] == TAB[20] == 1, len(pairs))
print("   per-layer partners:", {i: [j for j in range(32) if TAB[i] >> j & 1] for i in range(32)})
check("the seven debug/tweak flags select pairs: with their static values (five 1, two BSS 0) the pairs (7,7),(7,2) exist and (16,16),(16,11) do not",
      (7, 7) in pairs and (2, 7) in pairs and (16, 16) not in pairs and (11, 16) not in pairs and (2, 2) in pairs, "")
REG = raw(0xB82700, 0xB82900)
check("each of the seven flag variables is registered (bool tweak 0x487b40) under a name about furniture / dynamic parts / debris / AoE",
      all(any(REG[k] == f"push {a:#x}" and cstr(int(REG[k + 1].split()[1], 16)) == FLAG_NAMES[a] for k in range(len(REG) - 1)) for a in FLAG_NAMES), "")
alt, _ = replay({a: 1 - v for a, v in FLAGS.items()})
diff = sorted((a, b) for a in range(32) for b in range(a, 32) if (TAB[a] >> b & 1) != (alt[a] >> b & 1))
check("flipping all seven flags changes exactly the pairs (2,2) (2,7) (2,16) (7,7) (16,16); the (11,16) enable and disable cancel out",
      diff == [(2, 2), (2, 7), (2, 16), (7, 7), (16, 16)], diff)
mat = [list(map(int, l.split("\t"))) for l in open(ROOT + "/analysis/collision-type-matrix.tsv").read().splitlines() if l.strip()]
tp = {(a, b): mat[a][b] for a in range(32) for b in range(a, 32) if mat[a][b]}
miss = sorted(p for p in tp if p not in pairs)
check("of the 30 layer pairs that have a collision type (docs/19 matrix), 27 are enabled by the filter; (3,31), (6,6) and (26,31) are not",
      len(tp) == 30 and miss == [(3, 31), (6, 6), (26, 31)], miss)
f7da120 = fn(0x7DA120)
check("cCollisionFilter::isCollisionEnabled 0x7da120: finds the root collidables, asks 0x7da090, then 0x606050 (table) or 0x6060f0 (per-shape key path)",
      "call 0x7da090" in f7da120 and "call 0x606050" in f7da120 and "call 0x6060f0" in f7da120)
f7da090 = fn(0x7DA090, 0x7DA120)
check("0x7da090: when the shape type [shape+0xc] is 0xb and the filter info is exactly 9, the info is replaced by the sub-shape's (virtual call at +0x10)",
      has(f7da090, ["mov ecx, 0xb", "cmp dword ptr [edx + 0xc], ecx"]) and has(f7da090, ["mov eax, dword ptr [eax + 0x1c]", "cmp eax, 9"]) and "mov eax, dword ptr [eax + 0x10]" in f7da090 and "call eax" in f7da090)
g9 = fn(0x7D9D90, 0x7DA090)
check("0x7d9d90 pre-allocates 32 system groups: array +0x100 resized to the argument (0x20 from 0x53aa20), ids written as ++[+0x30]",
      "call 0x54ad60" in g9 and "add dword ptr [esi + 0x30], edx" in g9 and "mov dword ptr [ebx + eax*4], ecx" in g9)
last = fn(0x7DA200)
check("the last act of the setup is hkpWorld::setCollisionFilter (0x62fe60, world in ecx, runUpdateFilter=1)",
      has(last, ["push 1", "push 0", "push ecx"]) and "call 0x62fe60" in last)


# ============================================================ D. contact callbacks, event pool, timeline queue
print("== D. contact callbacks")
check("cCollisionCallbackManager is an hkpCollisionListener singleton with 5 slots (destructor + added, confirmed, removed, process callbacks); created by 0x53c6f0 from the manager init",
      HIER["cCollisionCallbackManager@Physics"][0] == "hkpCollisionListener" and VT["cCollisionCallbackManager"][0][1] == [0x53CBD0, 0x53CE90, 0x53C9D0, 0x53CF60, 0x53C6D0]
      and calls(0x53B0D0).count(0x53C6F0) == 1)
cb4 = {0x53CBD0: "added", 0x53CE90: "confirmed", 0x53C9D0: "removed", 0x53CF60: "process"}
check("each of the 4 callbacks takes the lock 0x406400, tests the owner kind byte against 0x12 on both bodies, and finds its event slot with 0x53a320 (added) or 0x53a350 (the others)",
      all(sum(1 for i in ins(a) if i.mnemonic == "cmp" and i.op_str.endswith(", 0x12")) == 2 and 0x406400 in calls(a) and 0x406420 in calls(a) for a in cb4)
      and 0x53A320 in calls(0x53CBD0) and all(0x53A350 in calls(a) for a in (0x53CE90, 0x53C9D0, 0x53CF60)))
pool = fn(0x53A320)
check("event slot allocator 0x53a320: 256 slots, stride 0xc0, 'in use' byte at slot+0x84, slots start at manager+0x10",
      has(pool, ["xor eax, eax", "lea edx, [ecx + 0x94]", "cmp byte ptr [edx], 0"]) and has(pool, ["add edx, 0xc0", "cmp eax, 0x100"]) and has(pool, ["lea eax, [eax + eax*2]", "shl eax, 6", "lea eax, [eax + ecx + 0x10]"]))
fnd = fn(0x53A350)
check("event slot lookup 0x53a350: scans the same 256 slots comparing the dword at slot+0xa8 with its argument",
      has(fnd, ["lea edx, [ecx + 0xb8]"]) and has(fnd, ["cmp dword ptr [edx], esi"]) and has(fnd, ["add edx, 0xc0", "cmp eax, 0x100"]))
disp = {0x53C800: ["mov edx, dword ptr [edx + 0x14]", "mov edx, dword ptr [eax + 4]"], 0x53C940: ["mov edx, dword ptr [edx + 8]"], 0x53CB40: ["mov edx, dword ptr [edx + 0xc]"], 0x53C9D0: ["mov eax, dword ptr [edx + 0x10]"]}
check("dispatch to the registered cCollisionCallbackInstance: added -> slot 5 (+0x14, filter) then slot 1 (+4, response); confirmed -> slot 2 (+8); process -> slot 3 (+0xc); removed -> slot 4 (+0x10); instance found by the key at body+0xc0",
      all(all(x in fn(a) for x in v) for a, v in disp.items()) and "mov ecx, dword ptr [eax + 0xc0]" in fn(0x53C800) and 0x53C800 in calls(0x53CBD0) and 0x53C940 in calls(0x53CE90) and 0x53CB40 in calls(0x53CF60))
ci = VT["cCollisionCallbackInstance"][0][1]
ch = [s for v, s in VT["cChassisCollisionCallbackInstance"] if s][0]
kt = [s for v, s in VT["cKeyframedTruckCollisionCallbackInstance"] if s][0]
check("cCollisionCallbackInstance has 6 slots, four of them the empty stub 0x8881c0; the chassis instance overrides slots 0 (destructor), 1, 2, 4 and 5, the keyframed-truck instance only slots 0 and 2",
      len(ci) == 6 and ci.count(0x8881C0) == 4 and [i for i in range(6) if ch[i] != 0x8881C0] == [0, 1, 2, 4, 5] and [i for i in range(6) if kt[i] != 0x8881C0 and kt[i] != 0x4F1EF0] == [0, 2], (ch, kt))
tl = fn(0x540520)
check("cCollisionTimelineListener: 0x18040-byte object, queue of 0x400 records of 0x60 bytes from +0x20, count at +0x10, spin word at +0x18030 starting at 1; singleton pointer 0xd74444",
      has(tl, ["mov dword ptr [eax], 0xbcb0c0", "lea ecx, [eax + 0x20]", "mov dword ptr [eax + 0x10], 0", "mov dword ptr [eax + 0x18020], ecx", "mov dword ptr [eax + 0x18030], 1"])
      and "mov dword ptr [0xd74444], eax" in tl and 0x20 + 0x400 * 0x60 == 0x18020 and "push 0x18040" in fn(0x539F20))
tl2 = fn(0x53FBE0)
check("the listener has one live slot (contact added, 0x53fbe0); the three others are the empty stub 0x56a680",
      VT["cCollisionTimelineListener"][0][1] == [0x53FBE0, 0x56A680, 0x56A680, 0x56A680, 0x540570] and HIER["cCollisionTimelineListener@Physics"][0] == "hkpCollisionListener")
check("0x53fbe0 acts only when a body has owner kind 0xf, 0x10 (furniture) or 0x11, reads the type matrix at 0xd830c0 and appends 0x60-byte records under an InterlockedCompareExchange spin lock, refusing the 0x401st record",
      {0xF, 0x10, 0x11, 0x12} <= {int(x.split(", ")[1], 16) for x in tl2 if re.match(r"cmp (al|cl|byte ptr \[\w+\]), 0x1?[0-9a-f]$", x)}
      and "mov eax, dword ptr [edx*4 + 0xd830c0]" in tl2 and sum(1 for x in tl2 if re.match(r"cmp dword ptr \[e[a-z]{2} \+ 0x10\], 0x400$", x)) == 4
      and tl2.count("call dword ptr [0xb9b17c]") == 4 and sum(1 for x in tl2 if re.match(r"lea e[a-z]{2}, \[e[a-z]{2} \+ 0x18030\]", x)) >= 3)
TLV = {"Physics/Collision timelines/a: max num timelines per body": 1, "Physics/Collision timelines/a: max num timelines per barrel": 3,
       "Physics/Collision timelines/g: close timelines proximity squared": 400, "Physics/Collision timelines/g: far timelines proximity squared": 6400}
check("timeline tweaks: at most 1 timeline per body and 3 per barrel, proximity thresholds 400 and 6400 (squared metres: 20 m and 80 m), high priority on",
      all(TW[k]["init"] == v for k, v in TLV.items()) and TW["Physics/Collision timelines/c: play high priority"]["init"] == 1, "")

# ============================================================ E. triggers, phantoms, break-off parts, activation
print("== E. triggers and furniture")
tm = fn(0x79D800)
check("trigger manager 0x79d800: an array of 0x100 cHavokTrigger of 0xb0 bytes (ctor 0x79cda0, dtor 0x79cde0), the live count at +0xb000",
      order(tm, ["push 0x79cda0", "push 0x79cde0", "push 0x100", "push 0xb0", "call 0x7566f7", "mov dword ptr [esi + 0xb000], 0"]) and 0x100 * 0xB0 == 0xB000)
check("cHavokTrigger: one vtable slot (destructor 0x79ce00); the clear function 0x79cde0 resets 'enabled' (+0x10) and a float at +0x58; 0x79ce20 sets enabled and copies a box transform",
      VT["cHavokTrigger"][0][1] == [0x79CE00] and has(fn(0x79CDE0), ["mov byte ptr [eax + 0x10], 0", "movss dword ptr [eax + 0x58], xmm0"]) and fn(0x79CE20)[:2] == ["mov eax, dword ptr [esp + 4]", "mov byte ptr [ecx + 0x10], 1"])
t7 = fn(0x7ABCF0)
check("0x7abcf0 reads the level export user data \"HavokTriggerPhantomExportUserDataContainer\" and \"HavokTriggerSystemExportUserData\", wraps a shape of type 0x1a in a 0x81c-byte phantom callback shape, and puts each phantom on filter info 10",
      [cstr(0xC165A8), cstr(0xC16584)] == ["HavokTriggerPhantomExportUserDataContainer", "HavokTriggerSystemExportUserData"] and order(t7, ["push 0xc165a8", "push 0xc16584"])
      and "cmp dword ptr [edi + 0xc], 0x1a" in t7 and order(t7, ["push 0x27", "push 0x81c", "call 0x8101c0"]) and "mov dword ptr [eax + 0x2c], 0xa" in t7 and "mov word ptr [edi + 0x2a], 3" in t7)
pcs = fn(0x8101C0)
vt_pcs = [sl for v, sl in VT["cHavokPhantomCallbackShape"] if sl][0]
check("cHavokPhantomCallbackShape is an hkpPhantomCallbackShape (shape type 0x1d, 0x81c bytes) whose enter/leave callbacks (slots 9 and 10) queue pairs: 128 entries each, at +0x18 and +0x418, refusing shape type 0xb",
      HIER["cHavokPhantomCallbackShape@Physics"][0] == "hkpPhantomCallbackShape" and "mov dword ptr [ecx + 0xc], 0x1d" in pcs and len(vt_pcs) == 11 and vt_pcs[9] == 0x8100F0 and vt_pcs[10] == 0x810130
      and order(fn(0x8100F0), ["cmp edx, 0x80", "cmp dword ptr [eax + 0xc], 0xb", "cmp dword ptr [ebx + 0xc], 0xb", "mov dword ptr [ecx + edx*8 + 0x18], esi", "mov dword ptr [ecx + edx*8 + 0x1c], eax"])
      and order(fn(0x810130), ["cmp edx, 0x80", "mov dword ptr [ecx + edx*8 + 0x418], esi", "mov dword ptr [ecx + edx*8 + 0x41c], eax"]) and 0x18 + 0x80 * 8 == 0x418)
fx, fx2 = fn(0x7AB4A0), fn(0x817080)
check("cFixRigidBodiesPhantom (an hkpAabbPhantom, built by 0x7ab4a0): AABB min (-3490,-3490,-3490), max (3490,-200,3490) from three float constants, filter info 0xf; 0x190-byte (100 pointers) buffer and capacity 100",
      HIER["cFixRigidBodiesPhantom@Physics"][0] == "hkpAabbPhantom" and [f32(0xC164DC), f32(0xC164D8), f32(0xBA7E88)] == [-3490.0, 3490.0, -200.0]
      and order(fx, ["movss xmm0, dword ptr [0xc164dc]", "movss xmm1, dword ptr [0xc164d8]", "movss xmm2, dword ptr [0xba7e88]", "movss dword ptr [esp + 0xc], xmm0", "movss dword ptr [esp + 0x10], xmm0",
                     "movss dword ptr [esp + 0x14], xmm0", "movss dword ptr [esp + 0x20], xmm1", "movss dword ptr [esp + 0x24], xmm2", "movss dword ptr [esp + 0x28], xmm1"])
      and order(fx, ["push 0x31", "push 0xf0", "push 0xf", "call 0x817080"]) and "push 0x190" in fx2 and "mov dword ptr [esi + 0xec], eax" in fx2 and "mov eax, 0x64" in fx2)
bo = fn(0x822590)
check("cHavokBreakOffPartsListener (hkpBreakOffPartsListener, 8 bytes, made by 0x7ae630): its slot 1 looks at the shape type (10 -> owner kind 0x10; 0xb -> owner kind 0xf or 0x10), calls the compound (0x820b90, 0x81fed0) and single (0x81b270) handlers, and returns 0 or 1",
      HIER["cHavokBreakOffPartsListener@Physics"][0] == "hkpBreakOffPartsListener" and VT["cHavokBreakOffPartsListener"][0][1] == [0x822420, 0x822590] and "push 8" in fn(0x7AE630)
      and "call 0x822440" in fn(0x7AE630) and {0x820B90, 0x81B270, 0x81FED0} <= set(calls(0x822590)) and "cmp al, 0xf" in bo and "cmp al, 0x10" in bo and "cmp byte ptr [eax], 0x10" in bo)
fm = fn(0x7AE630)
check("0x7ae630 (\"ctor.FurnitureBodies\") builds the break-off listener, a single-bodies manager (0x2458 bytes, ctor 0x81ac30), a compound-bodies manager (0x28d0 bytes, ctor 0x81f870), and registers the listener with the world through 0x822500",
      order(fm, ["push 8", "call 0x822440"]) and order(fm, ["push 0x2458", "call 0x81ac30"]) and order(fm, ["push 0x28d0", "call 0x81f870"]) and "call 0x822500" in fm and cstr(0xC167D0) == "ctor.FurnitureBodies")
tailjmp = lambda a: [i for i in ins(a, a + 0x40) if i.mnemonic == "jmp" and i.op_str.startswith("0x")][0]
check("activation listeners (hkpEntityActivationListener): slot 1 of each tail-jumps to a handler 0x818aa0 / 0x81be90, slot 2 to 0x818a70 / 0x81be50",
      [int(tailjmp(a).op_str, 16) for a in (0x848CC0, 0x848CA0, 0x84A0B0, 0x84A090)] == [0x818AA0, 0x818A70, 0x81BE90, 0x81BE50]
      and VT["cSingleBodiesActivationListener"][0][1] == [0x84A070, 0x848CC0, 0x848CA0] and VT["cCompoundBodiesActivationListener"][0][1] == [0x84A070, 0x84A0B0, 0x84A090]
      and HIER["cSingleBodiesActivationListener@Physics"] == HIER["cCompoundBodiesActivationListener@Physics"] == ["hkpEntityActivationListener"])
h1, h2, h3, h4 = fn(0x818AA0), fn(0x818A70), fn(0x81BE90), fn(0x81BE50)
single = ["shr edx, 6", "and edx, 0x3ff", "mov edx, dword ptr [ecx + edx*8 + 4]", "shr eax, 0x10", "and eax, 0x3ff"]
comp = ["shr edx, 6", "shr esi, 0x10", "and edx, 0x3ff", "mov edx, dword ptr [ecx + edx*8 + 4]", "and esi, 0x3ff", "mov ecx, dword ptr [edx + esi*8 + 4]", "shr eax, 0x1a"]
check("the handlers store byte 0 (0x818aa0, 0x81be90) or 1 (0x818a70, 0x81be50) into a paged table: singles (root at manager+0x243c) index by id bits 6-15 then 16-25, compounds (root at +0x284c) by bits 6-15, 16-25, then 26-31",
      all(order(h, single) and "mov ecx, dword ptr [ecx + 0x243c]" in h for h in (h1, h2)) and all(order(h, comp) and "mov ecx, dword ptr [ecx + 0x284c]" in h for h in (h3, h4))
      and "mov byte ptr [eax + edx], 0" in h1 and "mov byte ptr [eax + edx], 1" in h2 and "mov byte ptr [eax + ecx], 0" in h3 and "mov byte ptr [eax + ecx], 1" in h4)
rc = fn(0x7AD540)
check("memory reclaim (0x7ad540, \"Furniture Reclaim Mem: num removed = %d\"): removes furniture through 0x81b680 and 0x821750 until the tweak 0xd37a54 (\"Physics/ReclaimMemory/Num Furniture to remove\", default 50) is reached",
      TW["Physics/ReclaimMemory/Num Furniture to remove"]["init"] == 50 and TW["Physics/ReclaimMemory/Num Furniture to remove"]["addr"] == 0xD37A54
      and {0x81B680, 0x821750} <= set(calls(0x7AD540)) and sum("0xd37a54" in x for x in rc) == 2 and any(cstr(int(m, 16)) == "Furniture Reclaim Mem: num removed = %d \n" for x in rc for m in re.findall(r"0x[0-9a-f]{6}", x) if x.startswith("push")))
check("the reclaim is triggered by the memory watchdog: 0x53d110 sets the flag at +0xc and logs \"HavokMemoryWatchdog: workingFree = %d\"; the substep reads and clears it with 0x53d0d0",
      "mov byte ptr [ecx + 0xc], 1" in fn(0x53D110) and cstr(0xBCAD20) == "HavokMemoryWatchdog: workingFree = %d -- will free some up\n" and fn(0x53D0D0)[:3] == ["mov al, byte ptr [ecx + 0xc]", "mov byte ptr [ecx + 0xc], 0", "ret"]
      and VT["cHavokMemoryWatchdog"][0][1] == [0x53D140, 0x661450, 0x6614A0, 0x53D110] and HIER["cHavokMemoryWatchdog@Physics"][0] == "hkWorldMemoryAvailableWatchDog")

# ============================================================ F. time of impact
print("== F. time of impact")
tt = {k: v for k, v in TW.items() if k.startswith("Physics/Tois/")}
tt_order = sorted(tt, key=lambda k: tt[k]["site"])
check("ten Physics/Tois tweaks in registration order, bound to 0xd18fd0 0xd18fd8 0xd18fe0 0xd18fe8 0xd18ff0 0xd7444c 0xd18ff8 0xd19000 0xd19008 0xd19010",
      len(tt) == 10 and [tt[k]["addr"] for k in tt_order] == [0xD18FD0, 0xD18FD8, 0xD18FE0, 0xD18FE8, 0xD18FF0, 0xD7444C, 0xD18FF8, 0xD19000, 0xD19008, 0xD19010], len(tt))
dv = [round(tt[k]["init"], 6) for k in tt_order]
check("TOI defaults: 18 TOIs per step force the lowest solver effort, 12 the low one; rejection dot threshold 0.8; at most 4 TOIs per body; single-body reject on; near-downward reject off; similar direction on; similar time on; downward dot threshold 0.8; rejection on",
      dv == [18, 12, 0.8, 4, 1, 0, 1, 1, 0.8, 1], dv)
tmv = fn(0x5409F0)
check("cHavokToiResourceManager (hkpToiResourceMgr, 7 slots): 0xb20-byte object, 16 entries of 0xb0 from +0x10, per-solve memory budget [+8]=0x20000, step counters at +0xb10 and +0xb14, world at +0xc",
      HIER["cHavokToiResourceManager@Physics"][0] == "hkpToiResourceMgr" and len(VT["cHavokToiResourceManager"][0][1]) == 7 and "push 0xb20" in fn(0x53A110)
      and order(tmv, ["push 0x10", "push 0xb0", "call 0x7566f7", "mov dword ptr [esi + 8], 0x20000", "mov dword ptr [esi + 0xb10], ebx", "mov dword ptr [esi + 0xb14], ebx"]) and "mov dword ptr [esi + 0xc], eax" in tmv and 0x10 + 16 * 0xB0 == 0xB10)
rs = fn(0x5405E0)
check("0x53a390 begins every physics step with the TOI manager reset 0x5405e0: counters +0xb10 and +0xb14 and the first two words of each of the 16 entries set to 0",
      order(fn(0x53A390), ["mov eax, dword ptr [edi + 0xc018]", "mov ecx, dword ptr [eax + 8]", "mov ecx, dword ptr [ecx + 0x3c]", "call 0x5405e0"]) and rs[:3] == ["xor edx, edx", "mov dword ptr [ecx + 0xb10], edx", "mov dword ptr [ecx + 0xb14], edx"]
      and order(rs, ["mov dword ptr [eax], edx", "mov dword ptr [eax + 4], edx", "add eax, 0xb0", "sub ecx, 1", "jne 0x5405f6"]))
sl = fn(0x540A90)
check("solver effort drops with the number of TOIs this step ([mgr+0xb14]): above [0xd18fd0] (18) -> (0, 1); above [0xd18fd8] (12) -> (1, 2); else (3, 4)",
      order(sl, ["mov edi, dword ptr [edi + 0xb14]", "cmp edi, dword ptr [0xd18fd0]", "jle 0x540b76", "mov dword ptr [esi + 0x10], 0", "mov dword ptr [esi + 0x14], 1"])
      and order(sl, ["cmp edi, dword ptr [0xd18fd8]", "jle 0x540ad8", "mov dword ptr [esi + 0x10], 1", "mov dword ptr [esi + 0x14], 2"]) and order(sl, ["mov dword ptr [esi + 0x10], 3", "mov dword ptr [esi + 0x14], 4"]))
check("every TOI that is solved gets the limits (2, 1000, 1000, 1000) at [out+0], +4, +8, +0xc and a block of mgr[+8] bytes (rounded to 16) from the thread memory stack",
      order(sl, ["mov eax, 0x3e8", "mov dword ptr [esi + 8], eax", "mov dword ptr [esi + 0xc], eax", "mov dword ptr [esi + 4], eax", "mov dword ptr [esi], 2"]) and order(sl, ["lea ecx, [edi + 0x10]", "and ecx, 0xfffffff0"]))
rj = fn(0x540610)
check("TOI rejection (0x540610): stops at [0xd18fe8] (4) stored TOIs per body; rejects when dot(new, stored normal) > [0xd18fe0] if 0xd18ff8, when a stored time exceeds new time + 0.004 if 0xd19000, or on the downward test against [0xd19008] if 0xd7444c",
      order(rj, ["cmp edx, dword ptr [0xd18fe8]", "jl 0x540631", "xor al, al"]) and order(rj, ["comiss xmm6, dword ptr [0xd18fe0]", "jbe 0x54069f"]) and order(rj, ["cmp byte ptr [0xd18ff8], 0", "jne 0x540626"])
      and order(rj, ["comiss xmm6, xmm5", "cmp byte ptr [0xd19000], 0", "jne 0x540626"]) and order(rj, ["cmp byte ptr [0xd7444c], 0", "je 0x5406fe", "comiss xmm6, xmm4", "ja 0x540626"])
      and abs(f32(0xBCB0F0) - 0.004) < 1e-7 and "addss xmm5, dword ptr [0xbcb0f0]" in rj and "movss xmm4, dword ptr [0xd19008]" in rj)
sb = fn(0x5408F0)
check("single-body rejection (0x5408f0) acts only when the master switch 0xd19010 is on; only owner kind 0x12 bodies are tested (via 0x5407c0, once per body); with 0xd18ff0 set one rejecting body is enough, otherwise both must reject",
      "cmp byte ptr [0xd19010], 0" in sb and sum(1 for x in sb if x.startswith("cmp byte ptr [") and x.endswith(", 0x12")) == 2 and calls(0x5408F0).count(0x5407C0) == 2 and "cmp byte ptr [0xd18ff0], 0" in sb)
check("the TOI related world settings are those of section B; the timer \"TtTOIs\" and the \"Toi event queue full\" message are Havok's (hkpContinuousSimulation)",
      cstr(0xBFE7E8) == "TtTOIs" and cstr(0xBFE8A0).startswith("Toi event queue full"))

# ============================================================ G. pools, job pool, step thread, dead code
print("== G. pools and threads")
step = fn(0x53A390)
check("the world step: 0x53a390 calls 0x673e80(dt) and then 0x673ee0() on the object at [manager+0xc024][0]",
      order(step, ["mov edx, dword ptr [edi + 0xc024]", "mov ecx, dword ptr [edx]", "fstp dword ptr [esp]", "call 0x673e80", "mov eax, dword ptr [edi + 0xc024]", "mov ecx, dword ptr [eax]", "call 0x673ee0"]))
b, e = fn(0x673E80), fn(0x673EE0)
w_iat = lambda a: [IAT[int(re.search(r"0x[0-9a-f]+", x).group(0), 16)] for x in fn(a) if x.startswith("call dword ptr [0xb9b")]
check("0x673e80 stores dt at [+4], raises a 'stepping' byte (+0x24) and releases one semaphore per worker and one more with the worker count; 0x673ee0 waits once per worker on the done semaphore and clears the byte; 0x667480 / 0x667470 are ReleaseSemaphore / WaitForSingleObject",
      order(b, ["mov byte ptr [ebp + 0x24], 1", "fstp dword ptr [ebp + 4]", "mov byte ptr [ebp + 0x188], 1"]) and b.count("call 0x667480") == 2 and e.count("call 0x667470") == 1
      and order(e, ["cmp byte ptr [esi + 0x24], 0", "call 0x667470", "mov byte ptr [esi + 0x24], 0"]) and w_iat(0x667470) == ["WaitForSingleObject"] and w_iat(0x667480) == ["ReleaseSemaphore"], (w_iat(0x667470), w_iat(0x667480)))
w6 = fn(0x6745C0)
check("the step thread pool (0x6745c0) starts min(count, 6) workers with entry 0x674250 through the thread wrapper 0x662420; the count is cfg+8, which 0x53bfb0 sets to 1 in every mode",
      order(w6, ["cmp ebx, 6", "jle 0x6745e5", "mov ebx, 6"]) and 0x662420 in calls(0x6745C0) and "push 0x674250" in w6 and order(mode_cfg, ["mov ebx, 1", "mov dword ptr [esi + 8], ebx"]) and order(fn(0x6746D0), ["call 0x674150", "call 0x6745c0"]))
wc = calls(0x674250)
tw62 = [int(m, 16) for x in fn(0x62A1A0) for m in re.findall(r"mov dword ptr \[e[a-z]{2}\], (0x[0-9a-f]+)", x)]
disp67 = fn(0x67CE90)
check("the worker 0x674250 initialises the multithreaded step with dt (0x6297c0), fetches and finishes jobs (0x6297e0, 0x62a1a0 which times \"TtWatchDog:FreeMem\" around the watchdog), or dispatches by job type through the 101-entry handler table of 0x67ce90",
      {0x6297C0, 0x6297E0, 0x62A1A0, 0x67CE90} <= set(wc) and "TtWatchDog:FreeMem" in {cstr(v) for v in tw62 if 0xB9B000 <= v < 0xCF5000}
      and order(disp67, ["mov cx, word ptr [esp + 0x10]", "cmp cx, 0x64", "ja 0x67cef1", "movzx edx, cx", "mov edx, dword ptr [edi + edx*4]"]))
jp = fn(0x53EC60)
check("game job pool 0x53ec60 (built by 0x539e30 from the manager init, kept at +0xc024): +0x18 = cfg+8, +0x1c = cfg+8-1 ray-cast workers (entry 0x540ff0), +0x20 = tweak 0xd18ef8 (\"num Asynch anim threads\", default 1) task workers (entry 0x540e60)",
      order(jp, ["mov ecx, dword ptr [edi + 8]", "mov dword ptr [esi + 0x18], ecx", "mov edx, dword ptr [edi + 8]", "sub edx, 1", "mov dword ptr [esi + 0x1c], edx", "mov eax, dword ptr [0xd18ef8]", "mov dword ptr [esi + 0x20], eax"])
      and "push 0x540ff0" in jp and "push 0x540e60" in jp and jp.count("call 0x662420") == 2 and TW["Physics/Debug/num Asynch anim threads"]["init"] == 1 and TW["Physics/Debug/num Asynch anim threads"]["addr"] == 0xD18EF8
      and 0x539E30 in calls(0x53B0D0))
check("with cfg+8 = 1 the job pool therefore runs 0 ray-cast workers and 1 task worker; the six per-thread entries 0xd7443c 0xd18ec0 .. 0xd18ee0 are read by the pool",
      sum(1 for a in (0xD7443C, 0xD18EC0, 0xD18EC8, 0xD18ED0, 0xD18ED8, 0xD18EE0) if any(f"[0x{a:x}]" in x for x in jp)) == 6)
no, np_ = fn(0x502790), fn(0x54CAE0)
check("Nemesis barrel pool: cNemesisObjectPool (cObjectPool) built with capacity 0x10 by 0x502790; each entry is 0x58 bytes; the barrel type index is 5, or 6 when \"Physics/NemesisBarrels/UseBouncyBarrels\" (0xd1943c, default 1) is set",
      HIER["cNemesisObjectPool@Physics"] == ["cObjectPool@Physics"] and order(no, ["push 0x10", "call 0x54cae0"]) and "add dword ptr [esp + 0x24], 0x58" in np_
      and order(np_, ["cmp byte ptr [0xd1943c], bl", "setne cl", "add ecx, 5", "mov dword ptr [edi + 0x28], ecx"])
      and TW["Physics/NemesisBarrels/UseBouncyBarrels"]["init"] == 1 and TW["Physics/NemesisBarrels/UseBouncyBarrels"]["addr"] == 0xD1943C)
v8 = fn(0x8C3ED0)
check("vehicles: 32 slots (pointer table, 0x20 iterations), each vehicle object 0xfa8 bytes from the array 0xd6a04c, and an array of 32 'updated' flags at +0x1f500 (= 32 x 0xfa8)",
      order(v8, ["lea esi, [edi + 0x1f500]", "mov ebp, 0x20"]) and order(v8, ["call 0x8c29d0", "mov byte ptr [esi], 1"]) and "add edi, 0xfa8" in v8 and 0x20 * 0xFA8 == 0x1F500)
tm0 = fn(0x53BA00)
check("cThreadMemoryNoOverflow (hkThreadMemory) is created by 0x53ba00 (tag 0x484b544d), reached through the call at 0x414593 which calls.tsv does not contain",
      HIER["cThreadMemoryNoOverflow@Physics"][0] == "hkThreadMemory" and "mov dword ptr [esi], 0x484b544d" in tm0 and refs_rel32(0x53BA00) == [0x414593]
      and not any(r[1] == "0053ba00" for r in csv.reader(open(ROOT + "/analysis/calls.tsv"), delimiter="\t")))
dead = {"Physics/Havok Setup/HavokThreads/number": 0xD18C8C, "Physics/Havok Setup/HavokThreads/ppuNumber": 0xD18C94, "Physics/Havok Setup/HavokThreads/spuNumber": 0xD18C9C}
check("three thread-count tweaks are registered and never read: no instruction outside the registration area 0xb662d0.. embeds their address",
      all(TW[k]["addr"] == a and {owner(r) for r in refs_dword(a)} == {0xB662D0} for k, a in dead.items()), {hex(a): [hex(r) for r in refs_dword(a)] for a in dead.values()})

# --- start modes: what is dead in the shipping mode
check("the mode string is the tweak \"game_setup/havok_tool\" (string, empty by default, variable 0xd73ecc); only 0x53bfb0 reads it (3 compares; the other references are the registration, an exit-time destructor and a second string consumer), and no shipped .params file sets it",
      TW["game_setup/havok_tool"]["kind"] == "string" and TW["game_setup/havok_tool"]["addr"] == 0xD73ECC and {owner(r) for r in refs_dword(0xD73ECC)} == {0x53BFB0, 0xB398D0, 0xB662D0, 0xB93FF0} and [owner(r) for r in refs_dword(0xD73ECC)].count(0x53BFB0) == 3)
import glob
GROUPS = collections.Counter()
for fpath in glob.glob(ROOT + "/out/**/*.params", recursive=True):
    for line in open(fpath, encoding="latin1"):
        if re.match(r"^/[^ ]*:\s*$", line):
            GROUPS[line.strip().rstrip(":").split("/")[1]] += 1
phys_groups = set()
for fpath in glob.glob(ROOT + "/out/**/*.params", recursive=True):
    for line in open(fpath, encoding="latin1"):
        if line.startswith("/Physics") or line.startswith("/HavokVDB") or line.startswith("/game_setup"):
            phys_groups.add(line.strip().rstrip(":"))
check("only two shipped .params files touch Physics: artificialgravity.params and rigidbodies.params; no file sets /HavokVDB, /Physics/Tois, /Physics/Collision timelines, /Physics/SolverType, /Physics/Havok Setup, /Physics/Debug or /game_setup/havok_tool",
      all(g.startswith(("/Physics/RigidBodies", "/Physics/CustomRigidBodies", "/Physics/ArtificialGravity")) for g in phys_groups) and "/Physics/ArtificialGravity" in phys_groups and len(phys_groups) == 11, sorted(phys_groups))
RB = open(ROOT + "/out/resident/generic/params/rigidbodies.params").read()
over = {k: (TW["Physics/RigidBodies/Damping/" + k]["init"], float(re.search(r"'%s' = ([0-9.]+)" % k, RB).group(1))) for k in ("Up Speed limit", "Up damping", "Global Speed limit", "Global damping", "Body car collision age")}
check("the shipped rigidbodies.params overrides three of the five damping defaults of the exe: Up Speed limit 2 -> 5, Up damping 0.3 -> 0.34, Global damping 0.1 -> 0.15 (Global Speed limit 15 and Body car collision age 1 are unchanged)",
      [k for k, (a, b) in over.items() if abs(a - b) > 1e-3] == ["Up Speed limit", "Up damping", "Global damping"], over)
check("code that acts only in the debug modes: 0x53aaa0 and 0x53a4f0 test mode 3 / 2; 0x53a530 and the tail of 0x53a390 test mode 1 and [+0xc028]; 0x53ace0 returns at once when cfg+0x10 = 0; 0x539ea0 builds its object only when cfg+0x10 = 1",
      order(fn(0x53AAA0), ["mov eax, dword ptr [edi + 0xc034]", "cmp eax, 3", "cmp eax, 2"]) and order(fn(0x53A4F0), ["mov eax, dword ptr [esi + 0xc034]", "cmp eax, 3", "cmp eax, 2"])
      and order(fn(0x53A530), ["cmp dword ptr [esi + 0xc034], 1", "mov ecx, dword ptr [esi + 0xc028]", "test ecx, ecx"]) and order(step, ["mov ebp, 1", "cmp dword ptr [edi + 0xc034], ebp", "mov edi, dword ptr [edi + 0xc028]", "call 0x7d8140"])
      and order(fn(0x53ACE0), ["cmp dword ptr [ebp + 0x10], ebx", "je 0x53af69"]) and order(fn(0x539EA0), ["cmp dword ptr [esi + 0x10], 1", "jne 0x539f0a"]))

# ============================================================ H. the substep
print("== H. one substep of 0x4b2670")
sub = [int(i.op_str, 16) for i in ins(0x4B2DD0, 0x4B31BE) if i.mnemonic == "call" and i.op_str.startswith("0x")]
EXPECT = [0x8C3ED0, 0x7BD820, 0x53D0D0, 0x7AD540, 0x8C3B00, 0x7BD7C0, 0x7CCDC0, 0x7CCA00, 0x7CC170, 0x7CA8B0, 0x7C9760, 0x8C3DE0, 0x7D8120, 0x53A390, 0x7D8120, 0x8C3D60, 0x8C3CE0, 0x7BE150, 0x53A2E0,
          0x7AD3B0, 0x7ABAC0, 0x7BBB50, 0x8C4030, 0x4BD520, 0x53A580, 0x53A010, 0x7AD390, 0x53A2F0, 0x8C4340, 0x7BE400, 0x7BD7C0, 0x4AFCD0, 0x7CD060, 0x7CC810, 0x7CC490, 0x7D8120, 0x7C9770, 0x7AD990]
check("the substep body 0x4b2dd0..0x4b31be makes exactly these 38 direct calls in this order (plus two indirect observer calls)", sub == EXPECT, len(sub))
check("0x7d8120, called three times in the substep and with the manager in ecx, is a single `ret` (a stripped profiling hook); the same stub is reached from 0x53a390, 0x7aecd0 and 2,400 other sites",
      exe[fo(0x7D8120)] == 0xC3 and sub.count(0x7D8120) == 3 and any(f"{c:#x}" == "0x7d8120" for c in calls(0x53A390)) and len(refs_rel32(0x7D8120)) > 2000, len(refs_rel32(0x7D8120)))
l1 = fn(0x8C3B00)
check("0x8c3b00 walks all 32 vehicle slots, skipping empty ones, and calls 0x8bc690 for each",
      order(l1, ["mov edi, 0x20", "test ecx, ecx", "je 0x8c3b1b", "call 0x8bc690", "add esi, 4", "sub edi, 1", "jne 0x8c3b10"]))
w3 = {0x8C3DE0: 0x8BC6A0, 0x8C3D60: 0x8C0BF0, 0x8C3CE0: 0x8C0A20}
check("0x8c3de0, 0x8c3d60 and 0x8c3ce0 fetch the physics world from the one-entry world table (0x53d760 / 0x53d780), then call 0x8bc6a0 / 0x8c0bf0 / 0x8c0a20 for the vehicles in order, stopping at the first empty slot (at most 32)",
      all(order(fn(f), ["call 0x53d760", "mov ebx, dword ptr [ecx]", "test ecx, ecx", "push ebx", f"call {c:#x}", "cmp esi, 0x20", "call 0x53d780"]) for f, c in w3.items()) and fn(0x8C3DE0).count("je 0x8c3e3c") == 1)

# ============================================================ I. smaller facts
print("== I. smaller facts")
ug = fn(0x7AEC00)
check("cUndoArtificialGravityAction (an hkpUnaryAction) applies to its body, every step, a force (0, (G - 9.81) * mass, 0, 0) with G read through the holder pointer at [+0x1c]; mass = 1 / inverse mass read at [motion+0xcc]; the call goes through the motion's virtual slot +0x58 (applyForce [inf])",
      HIER["cUndoArtificialGravityAction@Physics"][:2] == ["hkpUnaryAction", "hkpAction"] and abs(f32(0xC169FC) - 9.81) < 1e-5
      and order(ug, ["mov eax, dword ptr [esi + 0x1c]", "movss xmm0, dword ptr [eax]", "mov eax, dword ptr [esi + 0x18]", "subss xmm0, dword ptr [0xc169fc]", "lea ecx, [eax + 0xd0]", "call 0x629150"])
      and order(ug, ["movss dword ptr [esp + 0x14], xmm0", "mulss xmm1, xmm0", "mov edx, dword ptr [esi + 0xd0]", "mov edx, dword ptr [edx + 0x58]", "call edx"])
      and order(fn(0x629150), ["fld dword ptr [ecx + 0xcc]", "fldz", "fucomp st(2)", "fstp st(1)", "ret"]) and VT["cUndoArtificialGravityAction"][0][1][3] == 0x7AEC00)
v1 = fn(0x8BCF60)
check("each vehicle gets one such action at creation: 0x8bcf60 builds it with the holder (ecx = [0xd710ac]) and the chassis body [vehicle+0x584], stores it at vehicle+0x1930 and adds it to the world (0x62e7c0)",
      order(v1, ["mov eax, dword ptr [esi + 0x584]", "mov ecx, dword ptr [0xd710ac]", "push eax", "call 0x7aee60", "push eax", "mov ecx, edi", "mov dword ptr [esi + 0x1930], eax", "call 0x62e7c0"]))
gate = fn(0x4B2670, 0x4B2670 + 0x2000)
check("the whole substep body is gated by the tweaks \"Physics/Run physics\" (0xd11388) and \"Screenshot/Run physics\" (0xd11390), both on by default",
      order(gate, ["cmp byte ptr [0xd11388], 0", "je 0x4b2e1a", "cmp byte ptr [0xd11390], 0", "je 0x4b2e1a"]) and TW["Physics/Run physics"]["addr"] == 0xD11388 and TW["Screenshot/Run physics"]["addr"] == 0xD11390
      and TW["Physics/Run physics"]["init"] == 1 and TW["Screenshot/Run physics"]["init"] == 1)
rl = {"VehiclePhysics": [s2 for v, s2 in VT["cRejectRaycastChassisListener"]], }
check("the two cRejectRaycastChassisListener classes (vehicle and keyframed-truck variants) are hkpPhantomOverlapListeners (the ray phantom's overlap filter), each with two 3-slot vtables",
      all("hkpPhantomOverlapListener" in HIER[k] for k in ("cRejectRaycastChassisListener@VehiclePhysics", "cRejectRaycastChassisListener@VehicleKeyframedPhysics"))
      and sorted(len(sl) for v, sl in VT["cRejectRaycastChassisListener"] if sl) == [3, 3, 3, 3])
envs = {0xBCAE24: "environment|Physics/%s.hkHBXs", 0xBCAE44: "environment|Physics/%s.hkRBXs", 0xBCAEAC: "environment|Physics/%s.hkColl"}
check("the level loader 0x53d910 builds the three per-level physics file names \"Physics/%s.hkHBXs\", \".hkRBXs\" and \".hkColl\" (environment mount) and reads them with cSSHavokBinaryPackfileReader (an hkBinaryPackfileReader)",
      all(cstr(a) == v and {owner(r) for r in refs_dword(a)} == {0x53D910} for a, v in envs.items()) and HIER["cSSHavokBinaryPackfileReader@Physics"][0] == "hkBinaryPackfileReader" and len(VT["cSSHavokBinaryPackfileReader"][0][1]) == 15)
d7 = fn(0x7D96C0)
check("four dummy rigid bodies (0x7d96c0, global 0xd830b8): 0.5 box shapes with convex radius 0.05, filter info 0xf, motion type 6, mass 10, friction/restitution 0.4, at (0, -100, 10*i) for i in 0..3",
      order(d7, ["movss xmm0, dword ptr [0xba0ec4]", "call 0x5f6360", "mov dword ptr [esp + 0x30], 0xf", "mov byte ptr [esp + 0xe0], 6"]) and f32(0xBA0EC4) == 0.5 and abs(f32(0xBA108C) - 0.05) < 1e-7 and f32(0xBC1BBC) == 10.0
      and abs(f32(0xBA28E8) - 0.4) < 1e-6 and f32(0xBA9ECC) == -100.0 and order(d7, ["cvtsi2ss xmm0, esi", "mulss xmm0, dword ptr [0xbc1bbc]"]) and any(x.startswith("cmp esi, 4") for x in d7))
cnt = lambda pat: len({r[0] for r in RTTI if re.search(pat, r[0])})
check("RTTI census of Havok: 272 names start with hk (225 hkp, 47 other), 298 contain 'hk'; the figures 288 / 241 of docs/12 are not reproduced by this rule",
      (cnt(r"^\.\?A[VU]hk"), cnt(r"^\.\?A[VU]hkp"), cnt(r"^\.\?A[VU]hk(?!p)"), cnt(r"hk")) == (272, 225, 47, 298), (cnt(r"^\.\?A[VU]hk"), cnt(r"^\.\?A[VU]hkp"), cnt(r"hk")))
cc = {"cConeAndTwistConstraintData": (0xB241D0, 0xAD82F0), "cUniversalJointData": (0xB247E0, 0xAD8920)}
check("HavokExtensions::cConeAndTwistConstraintData and cUniversalJointData are the studio's own hkpConstraintData subclasses (12-slot vtables), each built from one vehicle-side function (0xad82f0, 0xad8920); the Vehicle:: classes wrap them as dynamic-part joints",
      all(HIER[k + "@HavokExtensions"][0] == "hkpConstraintData" and len(VT[k][0][1]) == 12 and a in calls(b) for k, (a, b) in cc.items())
      and HIER["cConeAndTwistData@Vehicle"] == ["cDynamicPartConstraintData@Vehicle"] and HIER["cUniversalJointConstraintData@Vehicle"] == ["cDynamicPartConstraintData@Vehicle"])
import glob as _glob
W57 = _glob.glob(ROOT + "/out/**/*.w57", recursive=True)
blobs = [open(f, "rb").read() for f in W57]
cls = {b"HavokTriggerPhantomExportUserDataContainer": 14, b"HavokTriggerSystemExportUserData": 19, b"HavokAreaOfEffectExportUserDataContainer": 19, b"HavokFurnitureObjectExportUserData": 16,
       b"HavokRespotBoxExportUserDataContainer": 10, b"HavokAnimatedSystemExportUserDataContainer": 14, b"SingleBody_UD": 27, b"CompoundBody_UD": 16}
got = {k: sum(1 for b in blobs if k in b) for k in cls}
check("the 193 level packfiles carry the export classes the runtime consumes, in this many files: trigger phantom containers 14, trigger systems 19, AoE containers 19, furniture objects 16, respot boxes 10, animated systems 14, SingleBody_UD 27, CompoundBody_UD 16",
      len(W57) == 193 and got == cls, {k.decode(): v for k, v in got.items()})

# ============================================================ J. substep details used by section 11 of the chapter
print("== J. substep details")
a47 = fn(0x7D4740)
check("0x7d4740 (arcade model, group 15) contains the literal 9.81, an fsin, and writes the body's motion through virtual slots +0x40 and +0x44 of the object at body+0xd0",
      "mulss xmm3, dword ptr [0xbe9ba4]" in a47 and abs(f32(0xBE9BA4) - 9.81) < 1e-5 and "fsin" in a47 and order(a47, ["mov edx, dword ptr [ecx + 0xd0]", "mov eax, dword ptr [edx + 0x44]", "call eax"])
      and order(a47, ["mov edx, dword ptr [ebx + 0xd0]", "mov eax, dword ptr [edx + 0x40]", "call eax"]) and 0x7D4740 in calls(0x7BE400) and 0x7BE390 in calls(0x7BE400))
wr = fn(0x8C0BF0)
check("0x8c0bf0 (group 9) builds one ray per wheel with the length 50 (constant 0xc35238) and submits it through 0x79e890; 0x8c0a20 casts through 0x79e900 then flushes 0x540c50, or posts through 0x540cd0, depending on the first word at 0xd73ebc",
      "movss xmm7, dword ptr [0xc35238]" in wr and f32(0xC35238) == 50.0 and 0x79E890 in calls(0x8C0BF0) and {0x79E900, 0x540C50, 0x540CD0} <= set(calls(0x8C0A20)) and any("[0xd73ebc]" in x for x in fn(0x8C0A20)))
pl = {"cWorldPostCollideListener": [[0x53E160, 0x8881C0], [0x53E280, 0x661450, 0x6614A0]], "cWorldPostSimulationListener": [[0x53E150, 0x56A680, 0x56A680], [0x53E230, 0x661450, 0x6614A0]]}
check("the post-collide and post-simulation listeners are registered but empty: their callback slots are the shared empty stubs (0x8881c0 / 0x56a680) and the other slots are destructor thunks (0x53e150 / 0x53e160 -> 0x53e230 / 0x53e280)",
      all(sorted(sl for v, sl in VT[k] if sl) == sorted(w) for k, w in pl.items()) and fn(0x53E150) == ["sub ecx, 8", "jmp 0x53e230"] and fn(0x53E160) == ["sub ecx, 8", "jmp 0x53e280"]
      and HIER["cWorldPostCollideListener@Physics"][-1] == "hkpWorldPostCollideListener" and HIER["cWorldPostSimulationListener@Physics"][-1] == "hkpWorldPostSimulationListener")
check("break-off handler: it calls the compound handlers 0x820b90 / 0x81fed0 / 0x81d1b0, the single handler 0x81b270 and the sub-part owner lookup 0x821e00",
      {0x820B90, 0x81FED0, 0x81D1B0, 0x81B270, 0x821E00} <= set(calls(0x822590)))
check("the world object is 0x310 bytes (allocated in 0x53a110 before the constructor 0x62c5c0)", order(fn(0x53A110), ["push 0x2f", "push 0x310", "call 0x65fd80"]) and "call 0x62c5c0" in fn(0x53A110))
check("the retail exe still carries Havok's licence-check messages (Physics and Animation evaluation keys) and Havok's own source paths",
      cstr(0xBFDE30).startswith("Havok Physics evaluation key has expired") and cstr(0xBFD348).startswith("Havok Animation evaluation key has expired")
      and cstr(0xBE7CA0).startswith("c:/projects/ss_dev_quick_tests/contrib/Havok/Havok550/Physics/Collide/Dispatch/hkpCollisionDispatcher.cpp"))
body = [f"{i.mnemonic} {i.op_str}".strip() for i in ins(0x4B2DD0, 0x4B3190)]
check("inside the substep, when the byte [game+0xda8] is set the body calls only 0x8c3ed0(dt) and jumps to the end of the substep (0x4b3186)",
      order(body, ["cmp byte ptr [ebx + 0xda8], 0", "je 0x4b2e24", "call 0x8c3ed0", "jmp 0x4b3186"]))

# --- constructor-only replay (the "constructor default" column of the chapter) and the gravity vector
emu0 = Emu()
emu0.reg.update(eax=0x10, ecx=0x10, esp=-8)
emu0.run(0x634190, fn_end(0x634190), lambda *a: None)
D = {MEM[o][0]: emu0.mem.get(0x10 + o) for o in MEM}
dflt = {k: (fl(D[k]) if k in ("collisionTolerance", "expectedMaxLinearVelocity", "expectedMinPsiDeltaTime", "solverTau", "solverDamp", "deactivationReferenceDistance",
                              "iterativeLinearCastEarlyOutDistance", "toiCollisionResponseRotateNormal") else D[k]) for k in D if D[k] is not None and not isinstance(D[k], tuple)}
check("constructor defaults of 0x634190 (the baseline the game overrides): simulation type 2, tolerance 0.1, AABB +-500, TOI queue 250, solver 0.6 / 1.0 / 4 iterations, min island 64, deactivation distance 0.02, weld rejection off, early-out 0.01, response rotate-normal 0.2, border behaviour 0",
      dflt["simulationType"] == 2 and abs(dflt["collisionTolerance"] - 0.1) < 1e-6 and fl(emu0.mem[0x10 + 0x30]) == -500.0 and fl(emu0.mem[0x10 + 0x40]) == 500.0 and dflt["sizeOfToiEventQueue"] == 250
      and abs(dflt["solverTau"] - 0.6) < 1e-6 and dflt["solverDamp"] == 1.0 and dflt["solverIterations"] == 4 and dflt["minDesiredIslandSize"] == 64 and abs(dflt["deactivationReferenceDistance"] - 0.02) < 1e-6
      and dflt["enableToiWeldRejection"] == 0 and abs(dflt["iterativeLinearCastEarlyOutDistance"] - 0.01) < 1e-6 and abs(dflt["toiCollisionResponseRotateNormal"] - 0.2) < 1e-6 and dflt["broadPhaseBorderBehaviour"] == 0
      and dflt["enableDeactivation"] == dflt["enableSimulationIslands"] == dflt["processToisMultithreaded"] == dflt["processActionsInSingleThread"] == 1 and abs(dflt["expectedMinPsiDeltaTime"] - 1 / 30) < 1e-6,
      {k: dflt[k] for k in ("simulationType", "sizeOfToiEventQueue", "solverIterations", "minDesiredIslandSize")})
check("the cinfo gravity is (0, -G, 0, 0) with G read through the holder pointer 0xd710ac: x, z, w are 0 and y is the negation of the loaded value",
      emu.mem[0x10 + 0x10] == 0 and emu.mem[0x10 + 0x18] == 0 and emu.mem[0x10 + 0x1C] == 0 and emu.mem[0x10 + 0x14] == ("NEG", ("PTR", 0xD710AC)))
done()
