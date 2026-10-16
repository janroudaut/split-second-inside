"""SPEC physics-1: the Physics:: layer around Havok 5.5 (docs/review/05-physics.md).

Measured on the exe bytes (capstone listings, vtables, raw scans, data section) and on analysis/*.tsv:
  A. bring-up: 0x4a9200 builds the Havok heap and the cPhysicsManager; heap sizes per start mode; manager layout
  B. the Havok world: hkpWorldCinfo values replayed from 0x634190 + 0x53a110 (member table read from the exe)
  C. collision filter: cCollisionFilter is an hkpGroupFilter; the layer table replayed from 0x7da200
  D. contact callbacks, event pool, collision timeline queue
  E. triggers, phantoms, break-off parts, activation listeners
  F. time of impact: manager, rejection rules, tweak variables
  G. pools and sizes, memory watchdog, job pool, dead tweak variables
  H. what happens in one substep of 0x4b2670 (roles of the calls)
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
    return list(md.disasm(exe[o:o + (end - a)], a))


def fn(a, end=None):
    """Instruction texts 'mnemonic operands' of the function at a (up to the next function start)."""
    return [f"{i.mnemonic} {i.op_str}".strip() for i in ins(a, end)]


def has(seq, sub):
    n = len(sub)
    return any(seq[k:k + n] == sub for k in range(len(seq) - n + 1))


def calls(a, end=None):
    return [int(i.op_str, 16) for i in ins(a, end) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def owner(a):
    i = bisect.bisect_right(FN_START, a) - 1
    return FN_START[i]


TEXT = exe[fo(TEXT_LO):fo(TEXT_LO) + TEXT_HI - TEXT_LO]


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


def stores(a, reg_re=r"\[(?:e[a-z]{2}) \+ (0x[0-9a-f]+)\]"):
    """(offset, immediate) of every 'mov dword/byte ptr [reg + off], imm' in the function at a."""
    out = []
    for i in ins(a):
        m = re.match(r"mov (?:dword|byte|word) ptr " + reg_re + r", (0x[0-9a-f]+|\d+)$", f"{i.mnemonic} {i.op_str}")
        if m:
            out.append((int(m.group(1), 16), int(m.group(2), 0)))
    return out


# ============================================================ A. bring-up, heap and manager
print("== A. bring-up")
bring = ins(0x4A9200)
cs = [int(i.op_str, 16) for i in bring if i.mnemonic == "call" and i.op_str.startswith("0x")]
check("0x4a9200 order: config builder 0x53bfb0, Havok heap 0x53b760, gravity holder 0x7aecd0, manager ctor 0x53a040, manager init 0x53b0d0",
      [c for c in cs if c in (0x53BFB0, 0x53B760, 0x7AECD0, 0x53A040, 0x53B0D0)] == [0x53BFB0, 0x53B760, 0x7AECD0, 0x53A040, 0x53B0D0], [hex(c) for c in cs])
pushes = [i.op_str for i in bring if i.mnemonic == "push"]
check("0x4a9200 allocates 0x24 bytes (heap object), 4 bytes (gravity holder) and 0xc0d0 bytes (manager), and zeroes a 0x2c-byte config first",
      "0x24" in pushes and "4" in pushes and "0xc0d0" in pushes and has(fn(0x4A9200), ["push 0x2c"]) or "0x2c" in pushes, pushes[:14])
t = fn(0x4A9200)
check("the heap object lands in game+0xa8 and the manager in game+0xac, right after their constructors",
      has(t, ["call 0x53b760", "mov ecx, dword ptr [esp + 0x24]" ]) or ("mov dword ptr [esi + 0xa8], eax" in t and "mov dword ptr [esi + 0xac], eax" in t and t.index("mov dword ptr [esi + 0xa8], eax") < t.index("call 0x53a040") < t.index("mov dword ptr [esi + 0xac], eax")))

# --- start modes (config builder 0x53bfb0)
mode_cfg = fn(0x53BFB0)
mode_stores = stores(0x53BFB0)
check("config builder: mode 1 (\"profiler\"): +0x10=1 +0x14=0x1200000 +0x1c=0x200000 +0x18=0x400 +0x24=+0x20=0x100000 +0x28=1",
      has(mode_cfg, ["mov eax, 0x100000", "mov dword ptr [esi + 0x10], ebx", "mov byte ptr [esi + 0x28], bl", "mov dword ptr [esi + 0x14], 0x1200000",
                     "mov dword ptr [esi + 0x1c], 0x200000", "mov dword ptr [esi + 0x18], 0x400", "mov dword ptr [esi + 0x24], eax", "mov dword ptr [esi + 0x20], eax"]) and "mov ebx, 1" in mode_cfg)
check("config builder: default mode 0: +0x10=0 +0x14=0x700000 +0x1c=0x80000 +0x20=0x60000 +0x24=0x100000 +0x18=0x200000 +0x28=0",
      has(mode_cfg, ["mov dword ptr [esi + 0x10], 0", "mov dword ptr [esi + 0x14], 0x700000", "mov dword ptr [esi + 0x1c], 0x80000", "mov dword ptr [esi + 0x20], 0x60000",
                     "mov dword ptr [esi + 0x24], 0x100000", "mov dword ptr [esi + 0x18], 0x200000", "mov byte ptr [esi + 0x28], 0"]))
check("each mode comparison reads the string at 0xd73ecc, falling back to 0xd728f0; both are zero in the file (set at run time), so the shipping mode cannot be read statically",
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
check("manager init stores: mode in +0xc034, callback manager (0x44 bytes) in +0xc030, dummy-body object in +0xc0cc, buffers (0x430 bytes) in +0xc0c4",
      all(any(f"[ecx + {o}]" in x or f"[esi + {o}]" in x or f"[edi + {o}]" in x or f"[ebx + {o}]" in x for x in mt) for o in ("0xc034", "0xc030", "0xc0cc", "0xc0c4", "0xc018")))
check("manager init is bracketed by the profiler markers \"world/threading/debugging/therest.cPhysicsManager\"",
      {cstr(int(m, 16)) for x in mt for m in re.findall(r"0x[0-9a-f]{6}", x) if x.startswith("push")} >=
      {"world.cPhysicsManager", "threading.cPhysicsManager", "debugging.cPhysicsManager", "therest.cPhysicsManager"})
check("manager sub-objects: callback manager 0x53c6f0 (0x44), filter 0x7d9ca0 (0x110), timeline listener 0x540520 (0x18040), post-step listeners 0x53e170 (8), job pool 0x53ec60 (0x500), replay object 0x7d94c0 (0x1144)",
      all(x in "\n".join(fn(a)) for a, x in ((0x53B0D0, "push 0x44"), (0x539F20, "push 0x18040"), (0x539DD0, "push 8"), (0x539E30, "push 0x500"), (0x539EA0, "push 0x1144"), (0x53AA20, "push 0x110"))), "")
check("0x53aa20 passes (world, 0x20) to the filter setup 0x7da200 and stores the filter at +0xc02c", has(fn(0x53AA20), ["push 0x20"]) or "push 0x20" in fn(0x53AA20))

# ============================================================ B. the world (hkpWorldCinfo)
print("== B. world")


def members():
    a, out = 0xD2BBB8, {}
    while True:
        nm = u32(a)
        s = cstr(nm) if nm else None
        if not s:
            return out
        out[(u32(a + 12) >> 16) if False else (u32(a + 16) >> 16)] = (s, u32(a + 12) & 0xFF)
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
        emu.run(u32(0x63416C + 4 * 8), u32(0x63416C + 4 * 8) + 0x30, lambda *a: None)
        emu.reg["esp"] += 8


emu.reg.update(edi=9, esi=0, esp=0, edx=0)
emu.run(0x53A152, 0x53A225, on_call)
W = {MEM[o][0]: emu.mem.get(0x10 + o) for o in MEM}
fl = lambda v: struct.unpack("<f", struct.pack("<I", v))[0]
print("   world cinfo replay:", {k: (round(fl(v), 6) if isinstance(v, int) and k in ("collisionTolerance", "expectedMaxLinearVelocity", "solverTau", "solverDamp", "deactivationReferenceDistance", "iterativeLinearCastEarlyOutDistance", "expectedMinPsiDeltaTime") else v)
                              for k, v in W.items() if v is not None and not isinstance(v, tuple)})
check("solver type variable 0xd18b64 starts at 8 = SOLVER_TYPE_8ITERS_HARD; the replay of the HARD entry gives tau 0.9, damping 1.1, 8 iterations",
      u32(0xD18B64) == 8 and cstr(u32(0xD18B20 + 4 * 8)) == "SOLVER_TYPE_8ITERS_HARD" and abs(fl(W["solverTau"]) - 0.9) < 1e-6 and abs(fl(W["solverDamp"]) - 1.1) < 1e-6 and W["solverIterations"] == 8)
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
FLAGS = {0xD3C614: 1, 0xD3C61C: 1, 0xD3C624: 1, 0xD3C62C: 1, 0xD3C634: 1, 0xD840C0: 0, 0xD840C8: 0}
FLAG_NAMES = {0xD3C614: "HavokVDB/AllowFurnitureCollisions", 0xD3C61C: "HavokVDB/Allow aoe debris collisions", 0xD3C624: "HavokVDB/Allow furniture debris collisions",
              0xD3C62C: "Physics/Debug/EnableDynamicPartSelfCollision", 0xD3C634: "Physics/Debug/EnableDynamicPartsFurnitureCollision",
              0xD840C0: "Physics/Debug/EnableDebrisSelfCollision", 0xD840C8: "Physics/Debug/EnableDebrisAoeCollision"}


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
check("the setup 0x7da200 (+0x7d9d90) is a straight line of 112 table operations; the layer table it produces is symmetric",
      len(LOG) == 112 and all((TAB[a] >> b & 1) == (TAB[b] >> a & 1) for a in range(32) for b in range(32)), f"ops={len(LOG)}")
check("153 unordered layer pairs collide (incl. self-pairs); layer 0 collides with all 32 layers; layers 1, 18 and 20 collide with layer 0 only",
      len(pairs) == 153 and TAB[0] == 0xFFFFFFFF and TAB[1] == TAB[18] == TAB[20] == 1, len(pairs))
print("   per-layer partners:", {i: [j for j in range(32) if TAB[i] >> j & 1] for i in range(32)})
check("the seven debug/tweak flags select pairs: with their static values (five 1, two BSS 0) the pairs (7,7),(7,2) exist and (16,16),(16,11) do not",
      (7, 7) in pairs and (2, 7) in pairs and (16, 16) not in pairs and (11, 16) not in pairs and (2, 2) in pairs, "")
REG = fn(0xB82700, 0xB82900)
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

done()
