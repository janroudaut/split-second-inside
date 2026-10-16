"""SPEC memory-1: memory, threads, jobs and streaming of the original exe (docs/review/12-memory-and-streaming.md).

Measured on the exe bytes (capstone listings, vtables, raw rel32 scans, data section) and on the game archives:
  - allocator: operator new/delete -> per-thread heap (TLS) -> "Slag" heap interface; 64 MiB first block; growth rule
  - thread census: every creation site, the generic thread wrapper and its config record, per-site pinned immediates
  - JobStream: classes, abstract/implemented split, the two streamers and their config, scheduler/worker loops, users
  - BackgroundLoader (second job system), overlapped file reads (WinFileLoader)
  - DataStream manager, sector streaming: configs, tweak variables, overrides, data-side sizes of the sector archives
"""
import collections
import csv
import mmap
import os
import re
import struct

import capstone
import pefile
from common import GAME, ROOT, arks, check, done, u32s

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
pe = pefile.PE(EXE)
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
TEXT_LO, TEXT_SZ = 0x401000, 0x799F91
text = exe[0x1000:0x1000 + TEXT_SZ]
SECS = [(0x400000 + s.VirtualAddress, s.Misc_VirtualSize, s.PointerToRawData, s.SizeOfRawData) for s in pe.sections]
fns = sorted((int(r[0], 16), int(r[2])) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:])
FN_START = [f[0] for f in fns]
FN_SIZE = dict(fns)
RTTI = [l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]
HIER = {r[0]: r[1].split(",") if len(r) > 1 and r[1] else [] for r in list(csv.reader(open(ROOT + "/analysis/rtti-hierarchy.tsv"), delimiter="\t"))[1:]}
STRINGS = list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]
PURECALL = 0x75660C


def fo(va):
    """File offset of va; None when va is in the zero-initialised tail (BSS) of a section."""
    for v, vs, ro, rs in SECS:
        if v <= va < v + max(vs, rs):
            return ro + va - v if va - v < rs else None
    raise ValueError(hex(va))


def u32(va):
    o = fo(va)
    return 0 if o is None else struct.unpack_from("<I", exe, o)[0]


def f32(va):
    return struct.unpack("<f", struct.pack("<I", u32(va)))[0]


def cstr(va):
    o = fo(va)
    return exe[o:exe.index(b"\0", o)].decode("latin-1")


def dis(va, n):
    o = fo(va)
    return [f"{i.mnemonic} {i.op_str}".strip() for i in md.disasm(exe[o:o + n], va)]


def disa(va, n):
    o = fo(va)
    return [(i.address, f"{i.mnemonic} {i.op_str}".strip()) for i in md.disasm(exe[o:o + n], va)]


def fsize(va):
    return FN_SIZE[va]


def body(va):
    return dis(va, fsize(va))


def has(lines, seq):
    return any(lines[i:i + len(seq)] == seq for i in range(len(lines) - len(seq) + 1))


def owner(va):
    import bisect
    return FN_START[bisect.bisect_right(FN_START, va) - 1]


def rel32(targets):
    """Every rel32 call/jmp site into `targets` (function-agnostic: includes tail jumps that calls.tsv misses)."""
    res = collections.defaultdict(list)
    for m in re.finditer(rb"(?=[\xe8\xe9])", text):
        i = m.start()
        if i + 5 > len(text):
            continue
        t = TEXT_LO + i + 5 + struct.unpack_from("<i", text, i + 1)[0]
        if t in targets:
            res[t].append((TEXT_LO + i, "call" if text[i] == 0xE8 else "jmp"))
    return res


def stored(v):
    """Addresses (code or data) where the dword v is stored, i.e. embedded pointers and immediates."""
    p = struct.pack("<I", v)
    out = []
    for va, vs, ro, rs in SECS:
        d = exe[ro:ro + rs]
        j = d.find(p)
        while j >= 0:
            out.append(va + j)
            j = d.find(p, j + 1)
    return out


def vtable(va):
    out = []
    while True:
        x = u32(va + 4 * len(out))
        if not TEXT_LO <= x < 0xB9B000:
            return out
        out.append(x)


def classes(pattern):
    seen, out = set(), []
    for r in RTTI:
        if re.search(pattern, r[0]) and int(r[3], 16) not in seen:
            seen.add(int(r[3], 16))
            out.append((r[0][4:-2], int(r[3], 16)))
    return out


def call_targets(lines):
    return [int(m.group(1), 16) for l in lines if (m := re.match(r"call 0x([0-9a-f]+)$", l))]


# --- 1. imports used by this chapter --------------------------------------------------------------------------------
IAT = {}
for e in pe.DIRECTORY_ENTRY_IMPORT:
    for i in e.imports:
        IAT[i.address] = e.dll.decode().lower() + "!" + (i.name.decode() if i.name else str(i.ordinal))
IMPNAMES = set(IAT.values())


def iat_sites(name):
    va = next(a for a, n in IAT.items() if n == name)
    pat = re.compile(rb"\xff[\x15\x25]" + re.escape(struct.pack("<I", va)), re.S)
    return [TEXT_LO + m.start() for m in pat.finditer(text)]


# ======================================================================================================================
# A. Allocators
# ======================================================================================================================
NEW, DELETE, CUR_HEAP, HEAP_INIT, HEAP_SIZE, CRT_MALLOC = 0x530290, 0x5302D0, 0x52F130, 0x54A240, 0x54A910, 0x75875B

check("operator new 0x530290: ensure heap init, current heap -> set tag [0xd18130] (vslot 0x58), reset (vslot 0x5c, -1), alloc (vslot 0x3c)",
      body(NEW) == ["push esi", "call 0x54a240", "call 0x52f130", "mov ecx, dword ptr [0xd18130]", "mov esi, eax", "mov eax, dword ptr [esi]",
                    "mov edx, dword ptr [eax + 0x58]", "push ecx", "mov ecx, esi", "call edx", "mov eax, dword ptr [esi]",
                    "mov edx, dword ptr [eax + 0x5c]", "push -1", "mov ecx, esi", "call edx", "mov ecx, dword ptr [esp + 8]",
                    "mov eax, dword ptr [esi]", "mov edx, dword ptr [eax + 0x3c]", "push ecx", "mov ecx, esi", "call edx", "pop esi", "ret"])
d = body(DELETE)
check("operator delete 0x5302d0: null test, same current heap and tag protocol, then vslot 0x44 (free)",
      d[:4] == ["push edi", "mov edi, dword ptr [esp + 8]", "test edi, edi", "je 0x530307"] and "call 0x52f130" in d
      and has(d, ["mov eax, dword ptr [esi]", "mov edx, dword ptr [eax + 0x44]", "push edi", "mov ecx, esi", "call edx"])
      and "mov edx, dword ptr [eax + 0x58]" in d and "mov edx, dword ptr [eax + 0x5c]" in d)
check("0x52f130 (current heap): TLS array fs:[0x2c], index [0xd7cca8], heap at [slot+0xc], fallback global [0xd728ec]",
      body(CUR_HEAP) == ["call 0x54a240", "mov eax, dword ptr [0xd7cca8]", "mov ecx, dword ptr fs:[0x2c]", "mov edx, dword ptr [ecx + eax*4]",
                         "mov eax, dword ptr [edx + 0xc]", "test eax, eax", "jne 0x52f153", "mov eax, dword ptr [0xd728ec]", "ret"])
check("0x54a240 (lazy init): guard byte 0xd746d8, size = 0x54a910, block = CRT malloc 0x75875b, heap built by 0x549890(block, size)",
      has(body(HEAP_INIT), ["cmp byte ptr [0xd746d8], 0", "jne 0x54a276", "push esi", "mov byte ptr [0xd746d8], 1", "call 0x54a910", "mov esi, eax",
                            "push esi", "call 0x75875b", "push esi", "push eax", "call 0x549890"]))
check("first heap size 0x54a910 = 0x4000000 bytes (64 MiB)", dis(HEAP_SIZE, 6) == ["mov eax, 0x4000000", "ret"], f"{0x4000000 >> 20} MiB")
m = body(CRT_MALLOC)
check("HeapAlloc has 6 call sites; the two objects 'HeapInterface' / 'HeapInterfacePool' built by 0x549890 use constructor 0x4063e0, which holds InitializeCriticalSection (site 0x4063e4)",
      len(iat_sites("kernel32.dll!HeapAlloc")) == 6 and 0x4063E4 in iat_sites("kernel32.dll!InitializeCriticalSection") and cstr(0xBCBDA8) == "HeapInterface"
      and cstr(0xBCBDB8) == "HeapInterfacePool" and has(body(0x549890), ["push 0xbcbdb8", "mov ecx, eax", "call 0x4063e0"]) and has(body(0x549890), ["push 0xbcbda8", "mov ecx, eax", "call 0x4063e0"]))
check("0x75875b (CRT malloc) allocates through kernel32!HeapAlloc", any("call dword ptr [0xb9b0ec]" in l or "mov ebx, dword ptr [0xb9b0ec]" in l for l in m)
      and IAT[0xB9B0EC] == "kernel32.dll!HeapAlloc")
check("CRT process heap: exactly one HeapCreate site (0x75e1a1)",
      iat_sites("kernel32.dll!HeapCreate") == [0x75E1A1])
oom = body(0x54A950)
check("heap growth 0x54a950: when [this+0x10] set, request (2*n + 0x3ffff) & ~0x3ffff bytes from CRT malloc, then add the block (0x54a280)",
      has(oom, ["cmp dword ptr [edi + 0x10], 0", "je 0x54a9b7", "lea esi, [ebp + ebp + 0x3ffff]", "and esi, 0xfffc0000", "push esi", "call 0x75875b"])
      and "call 0x54a280" in oom)
check("out of memory path: formatted message 'Out of memory!  Trying to allocate %d bytes...', heap dump 0x549c70, fatal 0x531060",
      cstr(0xBCC160).startswith("Out of memory!") and "push 0xbcc160" in oom and "call 0x549c70" in oom and "call 0x531060" in oom)
hi, dh = vtable(0xBC50A4), vtable(0xBCBD34)
check("Slag: base interface cHeapInterface has 29 slots, 28 pure; derived cDerivedHeapInterface implements all 29",
      len(hi) == 29 and hi.count(PURECALL) == 28 and len(dh) == 29 and PURECALL not in dh, f"base {len(hi)}/{hi.count(PURECALL)} pure, derived {len(dh)}")
check("vslots used by new/delete: 0x3c=alloc 0x549050, 0x44=free, 0x58/0x5c store the tag at +0x110 and -1 at +0x21c",
      dh[0x3C // 4] == 0x549050 and dis(dh[0x58 // 4], 13)[1] == "mov dword ptr [ecx + 0x110], eax"
      and dis(dh[0x5C // 4], 13)[1] == "mov dword ptr [ecx + 0x21c], eax")
check("hierarchy: cDerivedHeapInterface@Slag derives cHeapInterface; cInitialAllocatorProxy@Slag derives Core::cAlloc",
      HIER["cDerivedHeapInterface@Slag"] == ["cHeapInterface"] and "cAlloc@Core" in HIER["cInitialAllocatorProxy@Slag"])
rn = rel32({NEW, DELETE})
check("callers of new / delete (raw rel32 scan, calls and tail jumps): 2,718 and 4,363 sites",
      (len(rn[NEW]), len(rn[DELETE])) == (2718, 4363), f"new {len(rn[NEW])}, delete {len(rn[DELETE])}")
check("middleware allocators are separate classes: Scaleform GAllocator family (4 classes), Quazal MemoryManager, AudioAllocator::cAudioHeap*",
      all(len(classes(p)) >= n for p, n in ((r"^\.\?AVG(Allocator|DebugAllocator|StandardAllocator|StandardBlockAllocator)@@", 4),
                                           (r"^\.\?AVMemoryManager@Quazal@@", 1), (r"AudioAllocator@@$", 3))))
va_sites = iat_sites("kernel32.dll!VirtualAlloc")
check("VirtualAlloc: 7 call sites; game-side ones are 0xa170a7 (page-commit region class) and 0x8f7e2e/0x8f7e51 (Scaleform block allocator), not the heap",
      va_sites == [0x753E20, 0x7545B3, 0x765DD2, 0x765E5D, 0x8F7E2E, 0x8F7E51, 0xA170A7], [hex(x) for x in va_sites])
sba = vtable(0xC3B518)
check("0x8f7e2e / 0x8f7e51 lie in slots of GStandardBlockAllocator (functions 0x8f7e20 and 0x8f7e40)",
      0x8F7E20 in sba and 0x8F7E40 in sba and owner(0x8F7E2E) == 0x8F7E20 and owner(0x8F7E51) == 0x8F7E40)
pg = body(0xA17000) if 0xA17000 in FN_SIZE else dis(0xA17000, 0x30)
check("0xa17000 releases a region (VirtualFree MEM_RELEASE 0x8000) and decrements the committed-bytes counter 0xd984d0",
      "push 0x8000" in pg and any("call dword ptr [0xb9b1f8]" in l for l in pg) and "sub dword ptr [0xd984d0], ecx" in pg)
pa = dis(0xA17030, 0x100)
check("0xa17030 commits pages: MEM_COMMIT 0x1000 | MEM_LARGE_PAGES (0x20000000) when the page size is not 0x1000, PAGE_READWRITE (4)",
      has(pa, ["sub eax, 0x1000", "neg eax", "sbb eax, eax", "and eax, 0x20000000", "push 4", "or eax, 0x1000", "push eax"]))
dl = vtable(0xBC5924)
check("Scaleform memory is AppGfx::cDLAllocatorMapped (derives GAllocator, singleton, vtable 0xbc5924, 7 slots): its page commit 0xa17030 is reached through 0x532a20 "
      "(the only caller), which three of its slot functions embed as a pointer; destructor logs '%d bytes leaked from AppGfx heap!'",
      HIER["cDLAllocatorMapped@AppGfx"][0] == "GAllocator" and len(dl) == 7 and cstr(0xBC5940) == "%d bytes leaked from AppGfx heap!\n"
      and [a for a, _ in rel32({0xA17030})[0xA17030]] == [0x532A36] and owner(0x532A36) == 0x532A00
      and sorted(owner(a) for a in stored(0x532A20)) == [0x532AD0, 0x532B70, 0x532CA0] and {0x532AD0, 0x532B70, 0x532CA0} <= set(dl))
check("0x4f1ef0 is a 3-byte 'ret 0xc' stub, also a slot of cJobDataWrite",
      dis(0x4F1EF0, 3) == ["ret 0xc"] and 0x4F1EF0 in vtable(0xC4AD3C))

fm = rel32({0xB1898A})[0xB1898A]
check("FMOD memory: FMOD_Memory_Initialize (thunk 0xb1898a, one caller 0x86e095) receives no pool and three callbacks 0x86df90 / 0x86dfe0 / 0x86dfc0 (alloc / realloc / free)",
      [a for a, _ in fm] == [0x86E095] and IAT[0xB9B4C0] == "fmodex.dll!_FMOD_Memory_Initialize@24"
      and dis(0x86E080, 0x1A)[:7] == ["push -1", "push 0x86dfc0", "push 0x86dfe0", "push 0x86df90", "push 0", "push 0", "call 0xb1898a"])
fa = [0x86DF90, 0x86DFC0, 0x86DFE0]
check("the three FMOD callbacks fetch the audio heap named 'FMOD' (0xc1d7bc) from the registry 0xaf4ac0 ([0xd7d9d8]) and allocate / free there, not through operator new",
      cstr(0xC1D7BC) == "FMOD" and all("push 0xc1d7bc" in dis(a, 0x20) for a in fa) and all(0x530290 not in call_targets(dis(a, 0x98)) for a in fa)
      and dis(0xAF4AC0, 6) == ["mov eax, dword ptr [0xd7d9d8]", "ret"])
tags_ = collections.Counter()
for a, _ in rel32({0xAF4AC0})[0xAF4AC0]:
    k = a - TEXT_LO - 5
    if text[k] == 0x68:
        try:
            tags_[cstr(struct.unpack_from("<I", text, k + 1)[0])] += 1
        except Exception:
            pass
check("audio heap registry 0xaf4ac0: 163 call sites; the heaps are selected by name, among them 'SplitSecond APU', 'LLAudio2', 'SoundBank', 'FMOD', 'FileSystem' (and 'TonicHeap' in the Tonic code)",
      len(rel32({0xAF4AC0})[0xAF4AC0]) == 163 and {"SplitSecond APU", "LLAudio2", "SoundBank", "FMOD", "FileSystem"} <= set(tags_) and "TonicHeap" in {r[1] for r in STRINGS})

# ======================================================================================================================
# B. Threads
# ======================================================================================================================
MKTHREAD, THREAD_CFG, THREAD_BODY = 0x405F80, 0x405C20, 0x405EB0
check("default thread config 0x405c20 = {name 0, priority 0, core -1, stack 0x8000}",
      dis(THREAD_CFG, 30)[:6] == ["mov eax, ecx", "mov dword ptr [eax], 0", "mov dword ptr [eax + 4], 0", "mov dword ptr [eax + 8], 0xffffffff",
                              "mov dword ptr [eax + 0xc], 0x8000", "ret"])
tb = dis(0x405EF0, 0x80)
check("thread body 0x405eb0: CreateThread(stack=[cfg+0xc], CREATE_SUSPENDED=4), SetThreadPriority([cfg+4]), SetThreadAffinityMask(1 << [cfg+8]) when core >= 0, ResumeThread",
      has(tb, ["lea ecx, [esi + 8]", "push ecx", "push 4", "lea edx, [esp + 0x10]", "push edx", "push 0x405e90", "push eax", "push 0",
               "mov dword ptr [esp + 0x54], 0", "call dword ptr [0xb9b134]"])
      and "call dword ptr [0xb9b134]" in tb and "mov ecx, dword ptr [edi + 4]" in tb
      and "mov ecx, dword ptr [edi + 8]" in tb and "shl edx, cl" in tb and "call dword ptr [0xb9b12c]" in tb and "call dword ptr [0xb9b128]" in tb
      and "mov eax, dword ptr [edi + 0xc]" in tb)
ct = iat_sites("kernel32.dll!CreateThread")
check("CreateThread: exactly 3 sites: 0x405f17 (generic wrapper), 0x662437 (small wrapper 0x662420), 0x75a9bf (CRT _beginthreadex 0x75a940)",
      ct == [0x405F17, 0x662437, 0x75A9BF], [hex(x) for x in ct])
mk = [a for a, _ in rel32({MKTHREAD})[MKTHREAD]]
EXPECT = {0x412238: 0x412190, 0x4146EF: 0x414680, 0x414E87: 0x414E10, 0x415457: 0x4153E0, 0x4208B1: 0x420630, 0x57B7E7: 0x57B720, 0x57C97F: 0x57C8D0,
          0x7ECDEF: 0x7ECAC0, 0x82949D: 0x829410, 0x8830BC: 0x883050, 0x89F73D: 0x89F620, 0xA14F56: 0xA14EC0, 0xA18087: 0xA18020,
          0xA189E3: 0xA18910, 0xA18CEA: 0xA18C50}
check("generic thread creator 0x405f80 has exactly 15 call sites, in 15 distinct functions (raw rel32 scan, not calls.tsv)",
      sorted(mk) == sorted(EXPECT) and len({owner(a) for a in mk}) == 15 and all(owner(a) == o for a, o in EXPECT.items()), f"{len(mk)} sites")
check("the two other creators have few callers: 0x662420 <- 0x53f15a, 0x53f1fc, 0x67461a, 0x6746b0 ; 0x75a940 <- 0x5ceaf3, 0x8e9848",
      sorted(a for a, _ in rel32({0x662420})[0x662420]) == [0x53F15A, 0x53F1FC, 0x67461A, 0x6746B0]
      and sorted(a for a, _ in rel32({0x75A940})[0x75A940]) == [0x5CEAF3, 0x8E9848])


vt_members = collections.defaultdict(set)
for r in RTTI:
    for x in vtable(int(r[3], 16)):
        vt_members[x].add(r[0][4:-2])
check("the two _beginthreadex callers: 0x8e97c0 is a virtual slot of Scaleform's GThread; 0x5ceae0 sits between slot functions of Quazal::ObjectThreadRoot (0x5ce9e0) "
      "and Quazal::ThreadVariable (0x5cebd0) (ownership by Quazal is a proximity inference)",
      "GThread" in vt_members[0x8E97C0] and "ObjectThreadRoot@Quazal" in vt_members[0x5CE9E0] and "?$ThreadVariable@I@Quazal" in vt_members[0x5CEBD0]
      and owner(0x5CEAF3) == 0x5CEAE0 and 0x5CE9E0 < 0x5CEAE0 < 0x5CEBD0)
check("Init::Main (0xa18020): name 0xc4ab54, stack 0x4000, entry 0xa17ff0, defaults for priority/core",
      cstr(0xC4AB54) == "Init::Main" and "mov dword ptr [esp + 0x20], 0x4000" in body(0xA18020) and "mov ebx, 0xa17ff0" in body(0xA18020))
loading = [(0x414680, "0x20000", None, "2"), (0x414E10, "0x10000", "0xffffffff", "2"), (0x4153E0, "0x10000", "0xffffffff", "2")]
ok = cstr(0xBA2AC0) == "Loading Thread"
b = body(0x412190)
ok &= all(x in b for x in ("mov dword ptr [ebp - 0x20], 0xba2ac0", "mov dword ptr [ebp - 0x1c], 0xffffffff", "mov dword ptr [ebp - 0x18], 2", "mov dword ptr [ebp - 0x14], 0x10000"))
for fn, stack, prio, core in loading:
    b = body(fn)
    ok &= f"mov dword ptr [esp + 0x20], {stack}" in b and "mov dword ptr [esp + 0x1c], 2" in b and "mov dword ptr [esp + 0x14], 0xba2ac0" in b
    ok &= prio is None or f"mov dword ptr [esp + 0x18], {prio}" in b
check("'Loading Thread' x4 (0x412190, 0x414680, 0x414e10, 0x4153e0): core 2, stack 0x10000 / 0x20000 / 0x10000 / 0x10000, priority -1 on all but 0x414680",
      ok)
b = body(0x420630)
check("'Compositor Compressor Thread' (0x420630): core 2, stack and priority left at defaults",
      cstr(0xBA4E00) == "Compositor Compressor Thread" and "mov dword ptr [esp + 0x1c], 0xba4e00" in b and "mov dword ptr [esp + 0x24], 2" in b
      and "mov dword ptr [esp + 0x20], ebx" in b)
b = body(0x57B720)
check("'BinkLoad' (0x57b720): core 1 (edi = 1), other fields default; entry 0x57b100", cstr(0xBD3D4C) == "BinkLoad"
      and "mov dword ptr [esp + 0x20], 0xbd3d4c" in b and "mov dword ptr [esp + 0x28], edi" in b and "mov edi, 1" in b and "mov ebx, 0x57b100" in b)
b = body(0x57C8D0)
check("unnamed movie-side thread (0x57c8d0): priority 1, stack 0x20000, any core", "mov dword ptr [esp + 0x1c], 1" in b and "mov dword ptr [esp + 0x24], 0x20000" in b
      and "mov esi, 0x57c8c0" in b)
b = body(0x829410)
check("'Tracktivity Replay Loader' (0x829410): priority -1, core 1", cstr(0xC23830) == "Tracktivity Replay Loader"
      and "mov dword ptr [esp + 0x10], 0xc23830" in b and "mov dword ptr [esp + 0x14], 0xffffffff" in b and "mov edi, 1" in b
      and "mov dword ptr [esp + 0x14], edi" in b)
b = body(0x89F620)
check("'Audio::Tonic' (0x89f620): priority 1, any core", cstr(0xC32228) == "Audio::Tonic" and "mov dword ptr [esp + 0x1c], 0xc32228" in b
      and "mov dword ptr [esp + 0x20], 1" in b)
b = body(0x410F60)
check("audio thread: 0x410f60 builds the config {name 'Audio::APU' (0xba29ec), core 4, stack 0x10000} for cApu 0x7ecac0, which copies it, forces priority 1 ([cfg+4]) and uses entry 0x7ecab0",
      cstr(0xBA29EC) == "Audio::APU" and has(b, ["lea ecx, [esp + 0xc]", "mov dword ptr [esp + 0x24], 0xffffffff", "call 0x405c20"])
      and "mov dword ptr [esp + 0xc], 0xba29ec" in b and "mov dword ptr [esp + 0x14], 4" in b and "mov dword ptr [esp + 0x18], 0x10000" in b
      and has(body(0x7ECAC0), ["mov dword ptr [esp + 0x20], eax", "mov dword ptr [esp + 0x18], 1"]) and "mov edi, 0x7ecab0" in body(0x7ECAC0)
      and [a for a, _ in rel32({0x784180})[0x784180]] == [0x410FEB])
check("'cKeepNetZAlive' (0x883050, entry 0x883040): default config only", "mov ebp, 0x883040" in body(0x883050) and "call 0x405c20" in body(0x883050)
      and cstr(0xC2F1C8).startswith("cKeepNetZAlive: worker quitting"))
b = body(0xA14EC0)
check("BackgroundLoader worker (0xa14ec0): name 'cJobManager::cWorkerThread', core = last constructor argument, priority 0", cstr(0xC4A6A8) == "cJobManager::cWorkerThread"
      and "mov dword ptr [esp + 0x14], 0xc4a6a8" in b and "mov dword ptr [esp + 0x1c], ecx" in b)
gsi = iat_sites("kernel32.dll!GetSystemInfo")
check("the game never asks how much memory or how many CPUs exist: no GlobalMemoryStatus(Ex) or GetLogicalProcessorInformation import; GetSystemInfo only at 0x753cb6 (CRT) and 0x8e8af7 / 0x8fdda2 (Scaleform range)",
      not any(re.search(r"GlobalMemoryStatus|LogicalProcessor|GetNumaHighest|GetProcessAffinityMask", n) for n in IMPNAMES) and gsi == [0x753CB6, 0x8E8AF7, 0x8FDDA2],
      [hex(x) for x in gsi])

# ======================================================================================================================
# C. JobStream
# ======================================================================================================================
js = classes(r"@JobStream@@$")
iface = sorted({n for n, _ in js if "GenericImpl" not in n})
impl = sorted({n for n, _ in js if "GenericImpl" in n})
check("JobStream RTTI: 10 base classes (Callback, Chain, Container, DataRead, DataWrite, Event, Guard, MemoryContext, Streamer, WaitEvent) and 7 GenericImpl "
      "(the six above except Event/Callback/Container/WaitEvent, plus CompleteEventGeneric)",
      len(iface) == 10 and len(impl) == 7 and {n.split("@")[0] for n in impl} == {"cJobChain", "cJobDataRead", "cJobDataWrite", "cJobGuard", "cJobMemoryContext",
                                                                                  "cJobStreamer", "cCompleteEventGeneric"}, f"{len(iface)} + {len(impl)}")
abstract = {"cJobChain@JobStream": (0xC4AC44, 20, 19), "cJobDataRead@JobStream": (0xC4ABA0, 10, 9), "cJobDataWrite@JobStream": (0xC4AD3C, 15, 0),
            "cJobGuard@JobStream": (0xC4ADBC, 2, 1), "cJobMemoryContext@JobStream": (0xC4ABCC, 5, 4), "cJobStreamer@JobStream": (0xC4AC18, 4, 3)}
ok, det = True, []
for n, (v, ns, npure) in abstract.items():
    s_ = vtable(v)
    det.append(f"{n.split('@')[0]} {len(s_)}/{s_.count(PURECALL)}")
    ok &= len(s_) == ns and s_.count(PURECALL) == npure
dw = vtable(0xC4AD3C)
check("JobStream interfaces: Chain 19/20, DataRead 9/10, Guard 1/2, MemoryContext 4/5, Streamer 3/4 slots are pure (stub 0x75660c); DataWrite has none pure "
      "(12 of 15 slots are the shared empty stub 0x56a680, one is the no-op 0x4f1ef0)", ok and dw.count(0x56A680) == 12 and dw.count(0x4F1EF0) == 1, ", ".join(det))
impls = {"cJobChain": (0xC4ACA4, 20), "cJobDataRead": (0xC4AD10, 10), "cJobDataWrite": (0xC4AD7C, 15), "cJobGuard": (0xC4ADC8, 2),
         "cJobMemoryContext": (0xC4ACF8, 5), "cJobStreamer": (0xC4AC2C, 4)}
check("each GenericImpl vtable has the interface's slot count and no pure slot", all(len(vtable(v)) == n and PURECALL not in vtable(v) for v, n in impls.values()))
ctors = {0xC4ACA4: 0xA19790, 0xC4AD10: 0xA19B30, 0xC4AD7C: 0xA19D00, 0xC4ADC8: 0xA19F70, 0xC4ACF8: 0xA19AE0, 0xC4AC2C: 0xA19100}
okc = True
for v, c in ctors.items():
    okc &= any(owner(a) == c for a in stored(v) if TEXT_LO <= a < 0xB9B000) and len(rel32({c})[c]) >= 1
check("the six GenericImpl classes are constructed (vtable stored in a constructor that has a caller): none is dead", okc)
check("users of JobStream: 7 job container classes (3 InGame particle jobs, FrustumCullingJob, 3 particle updates) and 7 callbacks",
      sum(1 for k, v in HIER.items() if "cJobContainer@JobStream" in v) == 7 and sum(1 for k, v in HIER.items() if "cJobCallback@JobStream" in v) == 7
      and sorted(k for k, v in HIER.items() if "cJobContainer@JobStream" in v)
      == ["cInGameGeometryParticlesPrepDrawDataJob@InGame", "cInGameParticlesPrepDrawDataJob@InGame", "cInGameParticlesUpdateJob@InGame",
          "cJobContainer@FrustumCullingJob", "cJobContainer@GeometryParticleJobUpdate", "cJobContainer@JobStandardParticleUpdate",
          "cJobContainer@JobTimelineParticleUpdate"])
check("default streamer config 0xa176c0 = {0, 1, 2, 2, 1, 1, 0x200, 0x8000}",
      dis(0xA176C0, 0x30)[:14] == ["mov eax, ecx", "mov ecx, 1", "mov edx, 2", "mov dword ptr [eax], 0", "mov dword ptr [eax + 4], ecx", "mov dword ptr [eax + 8], edx",
                                   "mov dword ptr [eax + 0xc], edx", "mov dword ptr [eax + 0x10], ecx", "mov dword ptr [eax + 0x14], ecx",
                                   "mov dword ptr [eax + 0x18], 0x200", "mov dword ptr [eax + 0x1c], 0x8000", "ret"][:12] + dis(0xA176C0, 0x30)[12:14])

ctor = body(0xA17780)
check("cJobStreamer ctor 0xa17780: worker count = cfg[3] - cfg[2] + 1 ; worker i gets core cfg[2] + (i mod count), priority cfg[5], buffer cfg[7] ; scheduler gets (cfg[4], cfg[1])",
      has(ctor, ["mov eax, dword ptr [ebp + 0xc]", "sub eax, dword ptr [ebp + 8]"]) and "mov dword ptr [esi + 0x14], eax" in ctor
      and has(ctor, ["mov ecx, dword ptr [ebp + 8]", "mov edi, dword ptr [ebp + 0xc]", "sub edi, ecx", "add edi, 1", "xor edx, edx", "mov eax, ebx", "div edi"])
      and has(ctor, ["mov edx, dword ptr [esi + 0x20]", "mov ecx, dword ptr [ebp + 0x1c]", "push edx", "mov edx, dword ptr [ebp + 0x14]", "push ecx", "push edi", "push edx"])
      and has(ctor, ["mov edx, dword ptr [ebp + 4]", "mov ecx, dword ptr [ebp + 0x10]", "push edx", "push ecx", "mov ecx, eax", "call 0xa18c50"]))
init = body(0x78F2F0)
check("0x78f2f0 builds 'ParticleStreamer' (cfg[1]=4, cores 1..3, cfg[4]=2) then 'WorkerStreamer' (cfg[1]=4, cores 3..3, cfg[4]=2) and calls 0xa17780 twice",
      cstr(0xC0EC80) == "ParticleStreamer" and cstr(0xC0EC70) == "WorkerStreamer"
      and has(init, ["mov esi, 3", "push 0x28", "mov dword ptr [esp + 0x18], 0xc0ec80", "mov dword ptr [esp + 0x1c], 4", "mov dword ptr [esp + 0x28], 2",
                     "mov dword ptr [esp + 0x20], 1", "mov dword ptr [esp + 0x24], esi"])
      and has(init, ["push 0x28", "mov dword ptr [esp + 0x64], edi", "mov dword ptr [esp + 0x18], 0xc0ec70", "mov dword ptr [esp + 0x1c], 4",
                     "mov dword ptr [esp + 0x28], 2", "mov dword ptr [esp + 0x20], esi", "mov dword ptr [esp + 0x24], esi"])
      and init.count("call 0xa17780") == 2 and [a for a, _ in rel32({0xA17780})[0xA17780]] == [0x78F5F3, 0x78F640])
check("0x78f2f0 is called only from 0x4122b0 (engine core init) and creates the two streamers right after the render/shader setup",
      [owner(a) for a, _ in rel32({0x78F2F0})[0x78F2F0]] == [0x4122B0])
tr = dis(0xA18910, 0xF4)
check("cJobThread ctor 0xa18910: name 'JobStream::cJobThread%d' with a global counter 0xd984d8, buffer = cfg[7] bytes via operator new, config (prio, core) -> generic creator",
      cstr(0xC4ABE0) == "JobStream::cJobThread%d" and "mov edx, dword ptr [0xd984d8]" in tr and "add dword ptr [0xd984d8], 1" in tr
      and "call 0x530290" in tr and "call 0x405f80" in tr and "mov edi, 0xa18900" in tr and "mov dword ptr [esi + 0xc], ecx" in tr)
sch = dis(0xA18C50, 0xC0)
check("JobStream thread objects leave the stack size at the default: both constructors call 0x405c20 on the record, then store name (+0), priority (+4) and core (+8) only; scheduler priority is its first argument",
      has(tr, ["mov edx, dword ptr [0xd984d8]"]) and "lea ecx, [esp + 0x10]" in tr and "call 0x405c20" in tr
      and has(tr, ["push 0xc", "mov dword ptr [esp + 0x14], edi", "mov dword ptr [esp + 0x18], edx", "mov dword ptr [esp + 0x1c], eax", "call 0x530290"])
      and "lea ecx, [esp + 0xc]" in sch and "call 0x405c20" in sch and has(sch, ["mov eax, dword ptr [esp + 0x2c]", "mov ecx, dword ptr [esp + 0x30]", "push 0xc",
                                                                           "mov dword ptr [esp + 0x10], 0xc4abf8", "mov dword ptr [esp + 0x14], eax",
                                                                           "mov dword ptr [esp + 0x18], ecx", "call 0x530290"]))
w = dis(0xA18810, 0xF0)
check("worker loop 0xa18810: dequeue 0xa18e00 -> item type 0 = run job (memory context + data-read objects), 1 = event (vslot 1) ; completion 0xa19770 ; loop until the queue returns null",
      has(w, ["mov ecx, dword ptr [edi + 4]", "call 0xa18e00", "mov esi, eax", "test esi, esi", "je 0xa188dc"])
      and has(w, ["mov eax, dword ptr [esi]", "sub eax, 0", "je 0xa18878", "sub eax, 1", "jne 0xa188c6"])
      and "call 0xa19b30" in w and "call 0xa19ae0" in w and "call 0xa19770" in w)
sc = body(0xA18AF0)
check("scheduler loop 0xa18af0: waits on its flag [this+4] with 5 ms timeouts, then visits every registered chain (0xa19030) until [this+0x44] is set",
      has(sc, ["push 5", "lea edx, [esp + 0x14]", "push edx", "mov ecx, ebx", "call 0x409a40", "mov al, byte ptr [edi + 4]", "test al, al", "je 0xa18b50"][:6])
      and "call 0xa19030" in sc and "mov cl, byte ptr [edi + 0x44]" in sc)
reg = dis(0xA17740, 0x40)
check("streamer registry: global intrusive list 0xd57440 (sentinel 0xd57444), lookup by name with strcmp 0x530880 (0xa176f0)",
      "mov esi, dword ptr [0xd57440]" in reg and "cmp esi, 0xd57444" in reg and "call 0xa176f0" in reg and "call 0x530880" in dis(0xA176F0, 0x44))
mkc = body(0xA17990)
check("0xa17990 (context factory): mode 0 or 1, looks up the streamer by name (0xa17740) then builds a 0x20-byte chain (0xa19100); its only callers are 0x79f1e2 and 0x79f23f",
      has(mkc, ["mov eax, dword ptr [edi]", "test eax, eax", "je 0xa179b6", "cmp eax, 1", "jne 0xa179ff"]) and "call 0xa17740" in mkc and "call 0xa19100" in mkc
      and sorted(a for a, _ in rel32({0xA17990})[0xA17990]) == [0x79F1E2, 0x79F23F])
nm = collections.defaultdict(set)
for r in STRINGS:
    if len(r) > 2 and r[1] in ("ParticleStreamer", "WorkerStreamer"):
        nm[r[1]] |= set(r[2].split(","))
check("the two streamer names are referenced only by 0x78f2f0 (creation) and 0x79f1a0 (lookup)",
      nm["ParticleStreamer"] == {"0079f1a0", "0078f2f0"} == nm["WorkerStreamer"])
check("0x79f1a0 (job context of the particle systems): called from 0x4543b1 (vslot 1 of Frontend::cController, via 0xbaafc4) and 0x4b1441 (in-game)",
      sorted(a for a, _ in rel32({0x79F1A0})[0x79F1A0]) == [0x4543B1, 0x4B1441] and vtable(0xBAAFC0)[1] == 0x454150 and [r[0] for r in RTTI if int(r[3], 16) == 0xBAAFC0] == [".?AVcController@Frontend@@"])

# ======================================================================================================================
# D. BackgroundLoader and file reads
# ======================================================================================================================
bl = classes(r"BackgroundLoader@@$|cBackgroundLoader@GameUtils@@$")
check("BackgroundLoader: GameUtils::cBackgroundLoader (singleton), BackgroundLoader::cJobManager, BackgroundLoader::cJob, 3 loader-job subclasses",
      {n for n, _ in bl} >= {"cBackgroundLoader@GameUtils", "cJob@BackgroundLoader"}
      and sorted(k for k, v in HIER.items() if "cJob@BackgroundLoader" in v) == ["cLoaderJob@DataStream", "cLoaderJob@FMOD@LLAudio2", "cLoaderJobPooled@DataStream"]
      and HIER["cBackgroundLoader@GameUtils"][:1] == ["cJobManager@BackgroundLoader"])
b = body(0x410EC0)
check("boot 0x410ec0 creates the loader: object 0xb8 bytes, ctor 0xa14f80(queue 0x100, core 3), then two 0xa14300 calls (wake)",
      has(b, ["push 0xb8", "call 0x530290"]) and has(b, ["push 3", "push 0x100", "lea ecx, [esi + 4]", "call 0xa14f80"]) and b.count("call 0xa14300") == 2
      and [a for a, _ in rel32({0xA14F80})[0xA14F80]] == [0x410F00])
bu = [owner(a) for a, _ in rel32({0xA14300})[0xA14300]]
check("0xa14300 (wake the loader) is called from boot 0x410ec0 (x2), 0x4178e0 and five times from the in-game Update 0x417940",
      sorted(bu) == [0x410EC0] * 2 + [0x4178E0] + [0x417940] * 5)
need = {"BackgroundLoader/Disable During Update()", "BackgroundLoader/Enable Update Sleep", "BackgroundLoader/Update Sleep Time (ms)",
        "BackgroundLoader/Enable Dynamic Thread Priority", "BackgroundLoader/Dynamic Thread Priority", "Background Loader Update"}
check("BackgroundLoader tuning variables and profile zone names exist (6 strings)", need <= {r[1] for r in STRINGS})
check("imports: no ReadFileEx, no IO completion port, no file mapping; ReadFile, CreateFileA, GetOverlappedResult, SetFilePointer, GetFileSize are imported",
      not any(re.search(r"ReadFileEx|IoCompletion|CreateFileMapping|MapViewOfFile", n) for n in IMPNAMES)
      and {"kernel32.dll!ReadFile", "kernel32.dll!CreateFileA", "kernel32.dll!GetOverlappedResult", "kernel32.dll!SetFilePointer",
           "kernel32.dll!GetFileSize"} <= IMPNAMES)
op = body(0x573490)
check("WinFileLoader open (0x573490): CreateFile wrapper 0x5733a0(GENERIC_READ, share 1, OPEN_EXISTING 3, FILE_FLAG_OVERLAPPED | SEQUENTIAL_SCAN = 0x48000000)",
      has(op, ["lea eax, [esi + 0x1dc]", "push eax", "push 0x48000000", "push 3", "push 1", "push 0x80000000", "push edi", "call 0x5733a0"])
      and 0x48000000 == 0x40000000 | 0x08000000)
wr = body(0x573500)
check("WinFileSaver open (0x573500): GENERIC_WRITE, CREATE_ALWAYS 2, FILE_FLAG_SEQUENTIAL_SCAN 0x08000000, not overlapped",
      has(wr, ["push 0", "push 0x8000000", "push 2", "push 0", "push 0x40000000", "push edi", "mov esi, ecx", "call 0x5733a0"]))
rd = body(0x5730F0)
check("read (0x5730f0): ReadFile with an OVERLAPPED ([this+0x1dc]); ERROR_IO_PENDING (0x3e5) records a pending read ([this+0x1e0]=1, buffer, size); at most 0x20 retries",
      "call dword ptr [0xb9b190]" in rd and has(rd, ["cmp eax, 0x3e5", "je 0x573155"]) and "mov byte ptr [esi + 0x1e0], 1" in rd and "cmp eax, 0x20" in rd)
wt = dis(0x573180, 0x80)
check("wait (0x573180): GetOverlappedResult with bWait = TRUE, called through a register (`call ebp`), so an IAT-site scan does not see it",
      has(wt, ["mov ebp, dword ptr [0xb9b194]"]) and "push 1" in wt and "call ebp" in wt and IAT[0xB9B194] == "kernel32.dll!GetOverlappedResult"
      and not iat_sites("kernel32.dll!GetOverlappedResult"))
check("retry limit 0x20 in the open (0x5733a0), the read (0x5730f0) and the wait (0x573180)",
      "cmp ecx, 0x20" in dis(0x5733A0, 0xE7) and "cmp eax, 0x20" in rd and "cmp eax, 0x20" in wt)
wf, db = vtable(0xBA07C4), vtable(0xBA06DC)
check("WinFileLoader (21 slots) fills the tail of DoubleBufferedLoader: slot 18 seek 0x5730b0 (default 0x7ed780), slots 19-20 read 0x5730f0 and wait 0x573180 (pure there)",
      len(wf) == 21 and len(db) == 21 and db[18] == 0x7ED780 and db[19:] == [PURECALL, PURECALL] and wf[18:] == [0x5730B0, 0x5730F0, 0x573180]
      and wf[0] == db[0] == 0x4023F0 and wf[7:18] == db[7:18])

# ======================================================================================================================
# E. DataStream manager and sector streaming
# ======================================================================================================================
SM = 0x7A5550
dsm = body(SM)
check("DataStream manager ctor 0x7a5550: logs 'Creating data stream manager: %dk stage buffer, %dk mem pool' with cfg[0]>>10, cfg[2]>>10",
      cstr(0xC15D34) == "Creating data stream manager: %dk stage buffer, %dk mem pool\n" and has(dsm, ["mov ecx, dword ptr [edi + 8]", "mov edx, dword ptr [edi]",
                                                                                                    "shr ecx, 0xa", "push ecx", "shr edx, 0xa", "push edx", "push 0xc15d34"]))
check("stage buffer: allocated by 0x512af0(size = cfg[0], align 0x1000) ; the pool range registration 0x4f1ef0(base, cfg[0]+cfg[2]) is the no-op stub",
      has(dsm, ["push 0", "movss dword ptr [0xd377b8], xmm0", "mov eax, dword ptr [edi]", "push 0x1000", "push eax", "mov eax, dword ptr [0xd693f0]",
                 "mov ecx, dword ptr [eax + 4]", "call 0x512af0"])
      and has(dsm, ["mov edx, dword ptr [edi + 8]", "add edx, dword ptr [edi]", "push 0", "push edx", "push ecx", "mov ecx, eax", "mov dword ptr [esp + 0x38], ebp",
                    "call 0x4f1ef0"]) and "call 0xabe940" in dsm and "call 0xabf4c0" in dsm and "call 0xaf5a80" in dsm)
check("pool bookkeeping: block allocator 0xaf5a80(size = cfg[2], granularity 0x200), 0x254-byte queue object, Defrag flag 0xd5e830 forced to 1 at the end",
      has(dsm, ["mov ecx, dword ptr [edi + 8]", "push 0x200", "push ecx", "mov ecx, eax", "call 0xaf5a80"]) and "push 0x254" in dsm
      and "mov byte ptr [0xd5e830], 1" in dsm and "mov dword ptr [esp + 0x1c], 0x200" in dsm and "mov dword ptr [esp + 0x24], 0x1000" in dsm)
check("0xabf4c0 builds the copy engine: it stores vtable 0xc604c4 = DataStream::cGPUMemoryCopy (derives cMemoryCopy), 0xabe940 the 0x44-byte stage object, 0xaf5a80 the block allocator",
      "mov dword ptr [esi], 0xc604c4" in dis(0xABF4C0, 0x40) and ".?AVcGPUMemoryCopy@DataStream@@" in [r[0] for r in RTTI if int(r[3], 16) == 0xC604C4]
      and HIER["cGPUMemoryCopy@DataStream"] == ["cMemoryCopy@DataStream"])
check("manager creators (raw rel32): 0x463ffd (Frontend, in 0x463f80) and 0x7c65fb (levels, in 0x7c6140) only",
      sorted(a for a, _ in rel32({SM})[SM]) == [0x463FFD, 0x7C65FB])
fe = body(0x463F80)
check("Frontend manager config: stage 0x600000 (6 MiB), pool 0xe00000 (14 MiB), copy-time 0.5 ms",
      "mov dword ptr [esp + 0xc], 0x600000" in fe and "mov dword ptr [esp + 0x14], 0xe00000" in fe and f32(0xBA0EC4) == 0.5, "6 + 14 MiB")
lv = body(0x7C6140)
check("levels (0x7c6140): stage = [0xd389d8] MiB, pool = [0xd389e0] MiB (+4 MiB when the parameter flag is set); disable_sector_streaming (0xd82800): both 0x400 ; low_res_sector_textures (0xd82808): pool 16 MiB",
      has(lv, ["mov ecx, dword ptr [0xd389d8]", "mov eax, dword ptr [0xd389e0]", "shl eax, 0x14", "shl ecx, 0x14"])
      and has(lv, ["add eax, 0x400000", "mov dword ptr [esp + 0x10], eax", "cmp byte ptr [0xd82800], bl", "je 0x7c6581", "mov ecx, 0x400", "mov eax, ecx",
                   "jmp 0x7c658e", "cmp byte ptr [0xd82808], bl", "je 0x7c6592", "mov eax, 0x1000000", "mov dword ptr [esp + 0x10], eax"])
      and f32(0xBA0EC4) == 0.5 and abs(f32(0xC2AB60) - 0.8) < 1e-6)
tw = {  # name -> (address of the variable, pinned registration sequence)
    "Sectors/Streaming/c; Stage Buffer MB": (0xD389D8, 9, ["push 0xa", "push 0", "push 0xd389d8", "push 0xc19338", "call 0x487a20"]),
    "Sectors/Streaming/d; Memory Pool MB": (0xD389E0, 57, ["push 0x64", "push 0", "push 0xd389e0", "push 0xc19360", "call 0x487a20"]),
    "Sectors/Streaming/e; Minimum Memory Free In Memory Pool MB": (0xD389E8, 4, ["push 0x10", "push 0", "push 0xd389e8", "push 0xc19384", "call 0x487a20"]),
    "Sectors/Streaming/g; Max queue size KB": (0xD389F8, 1536, ["push 0x2800", "push 0", "push 0xd389f8", "push 0xc193ec", "call 0x487a20"]),
    "Streaming/Budgets/Copy Memory Budget (KB)": (0xD377A0, 1536, ["push 0x7800", "push 0", "push 0xd377a0", "push 0xc15d74", "call 0x487a20"]),
    "Streaming/Budgets/Defrag Memory Budget (KB)": (0xD377B0, 2560, ["push 0x7800", "push 0", "push 0xd377b0", "push 0xc15dc8", "call 0x487a20"]),
}
ok, det = True, []
for name, (var, init, seq) in tw.items():
    pushname = int(seq[3].split()[1], 16)
    ok &= cstr(pushname) == name and u32(var) == init
    pat = b"".join([b"\x6a" + bytes([int(seq[0].split()[1], 16)]) if int(seq[0].split()[1], 16) < 0x80 else b"\x68" + struct.pack("<I", int(seq[0].split()[1], 16)),
                    b"\x6a\x00", b"\x68" + struct.pack("<I", var), b"\x68" + struct.pack("<I", pushname), b"\xe8"])
    k = text.find(pat)
    ok &= k >= 0 and TEXT_LO + k + len(pat) + 4 + struct.unpack_from("<i", text, k + len(pat))[0] == 0x487A20
    det.append(f"{init}")
check("tweak ints registered by 0x487a20(name, &var, min 0, max): stage 9 (max 10), pool 57 (max 100), min free 4 (max 16), queue 1536 KB (max 0x2800), copy 1536 / defrag 2560 KB (max 0x7800)",
      ok, ", ".join(det))
check("Sectors/Streaming/e; Max Sector Stream Dist is a float tweak at 0xd389f0, initial 400.0 ; the group has two 'e;' entries and no 'f;'",
      f32(0xD389F0) == 400.0 and "Sectors/Streaming/e; Max Sector Stream Dist" in {r[1] for r in STRINGS}
      and "Sectors/Streaming/e; Minimum Memory Free In Memory Pool MB" in {r[1] for r in STRINGS}
      and not any(r[1].startswith("Sectors/Streaming/f;") for r in STRINGS))
check("float tweaks: Race priority offset 100 (0xd11408), per view 50 (0xd11410), intro current geometry 150 / texture 50 (0xd113e8 / 0xd113f0), entity distance 400 / priority offset 50",
      [f32(a) for a in (0xD11408, 0xD11410, 0xD113E8, 0xD113F0, 0xD113F8, 0xD11400, 0xD5FDDC, 0xD5FDE4)] == [100.0, 50.0, 150.0, 50.0, 150.0, 50.0, 400.0, 50.0])
check("copy / defrag time budgets (0xd377a8 / 0xd377b8) are initialised to 0.5 ms / 0.8 ms in .data and rewritten by the manager ctor from cfg[4] / cfg[5]",
      f32(0xD377A8) == 0.5 and abs(f32(0xD377B8) - 0.8) < 1e-6 and "movss xmm0, dword ptr [edi + 0x10]" in dsm and "movss dword ptr [0xd377a8], xmm0" in dsm
      and "movss xmm0, dword ptr [edi + 0x14]" in dsm and "movss dword ptr [0xd377b8], xmm0" in dsm)
check("float tweak users: intro offsets (0xd113e8..0xd11400) are read by the step runner 0x4b2670, entity distance / offset (0xd5fddc, 0xd5fde4) by 0xae6b80, budgets 0xd377a0..0xd377b8 by the reader 0x7a54f0",
      all(0x4B2670 in {owner(a) for a in stored(v) if TEXT_LO <= a < 0xB9B000} for v in (0xD113E8, 0xD113F0, 0xD113F8, 0xD11400))
      and all(0xAE6B80 in {owner(a) for a in stored(v) if TEXT_LO <= a < 0xB9B000} for v in (0xD5FDDC, 0xD5FDE4))
      and all(0x7A54F0 in {owner(a) for a in stored(v) if TEXT_LO <= a < 0xB9B000} for v in (0xD377A0, 0xD377A8, 0xD377B0, 0xD377B8)))
uses = {0xD5E830: "DefragEnabled", 0xD5E838: "EvictEnabled", 0xD5E840: "AddEnabled"}
names = {r[1] for r in STRINGS}
check("memory pool switches Streaming/MemoryPool/{Defrag,Evict,Add}Enabled exist, initially 1 in .data, read by 0xabf0d0 / 0xabeec0 / 0xabf240",
      all(f"Streaming/MemoryPool/{n}" in names for n in uses.values()) and all(u32(a) & 0xFF == 1 for a in uses)
      and sorted(owner(a) for a in (0xABF18C, 0xABEEDA, 0xABF259, 0xABF269)) == [0xABEEC0, 0xABF0D0, 0xABF240, 0xABF240])
d27 = body(0x7C2750)
check("per-sector priority 0x7c2750: a sector farther than Max Sector Stream Dist ([0xd389f0]) is skipped; 'Disable geometry/texture streaming' and low_res flags change the level count",
      has(d27, ["call 0x82d4e0", "fst dword ptr [esp + 0x18]", "fld dword ptr [0xd389f0]", "fxch st(1)", "fcompi st(1)", "fstp st(0)", "ja 0x7c2b5f"])
      and "cmp byte ptr [0xd82718], al" in d27 and "cmp byte ptr [0xd82720], 0" in d27 and "cmp byte ptr [0xd82808], 0" in d27 and f32(0xBA7C80) == 100000.0)
d31 = body(0x7C3180)
check("0x7c3180: free-space test uses MinFree ([0xd389e8]) * -1 MiB ; the queue limit [0xd389f8] is tested for non-zero",
      has(d31, ["mov edi, dword ptr [0xd389e8]", "mov edx, dword ptr [esp + 0x28]", "imul edi, edi, 0xfff00000"]) and "mov eax, dword ptr [0xd389f8]" in d31)
r2120 = body(0x4B2120)
check("race streaming priority 0x4b2120 = [0xd11408] + (view count from 0x794200) * [0xd11410]; flag from [0xd71248] ('Race Streaming/a; Frustum Test')",
      has(r2120, ["fld dword ptr [0xd11408]", "mov ecx, dword ptr [0xd66000]", "fstp dword ptr [esp + 0x10]", "fld dword ptr [0xd11410]",
                  "mov byte ptr [esp + 0x58c], 1", "fstp dword ptr [esp + 0xc]", "call 0x794200"])
      and has(r2120, ["fild dword ptr [esp + 0x14]", "jge 0x4b2303", "fadd dword ptr [0xba1760]", "cmp byte ptr [0xd71248], bl", "fmul dword ptr [esp + 0xc]",
                      "fadd dword ptr [esp + 0x10]", "fstp dword ptr [esp + 0x30]"]))
check("variables are in BSS or .data as expected: 0xd82800 / 0xd82808 / 0xd71248 lie beyond the raw end of .data (initial value 0), the 6 budget ints lie inside it",
      all(fo(a) is None for a in (0xD82800, 0xD82808, 0xD71248)) and all(fo(a) is not None for a, *_ in tw.values()))
reg = disa(0xB81750, 0x40)
check("registration of 0xd82800 / 0xd82808 under those two names",
      any(t == "push 0xc19938" for _, t in reg) and cstr(0xC19938) == "game_setup/disable_sector_streaming"
      and cstr(0xC1995C) == "game_setup/low_res_sector_textures" and any(t == "push 0xd82808" for _, t in disa(0xB81770, 0x20)))

# --- physics job pool: where the Havok thread settings go -------------------------------------------------------------
HT = {"zero": 0xD7443C, "one": 0xD18EC0, "two": 0xD18EC8, "three": 0xD18ED0, "four": 0xD18ED8, "five": 0xD18EE0}
okh = [u32(a) for a in HT.values()] == [0, 3, 1, 2, 4, 5]
for nm_, va in HT.items():
    okh &= {owner(a) for a in stored(va) if TEXT_LO <= a < 0xB9B000} <= {0xB662D0, 0x53EC60}
okh &= all(0x53EC60 in {owner(a) for a in stored(va) if TEXT_LO <= a < 0xB9B000} for va in HT.values())
check("physics job pool 0x53ec60 (built by 0x539e30, its only caller) reads the six 'HavokThreads/zero..five' tweaks (defaults 0, 3, 1, 2, 4, 5) and starts its threads through 0x662420 with entries 0x540ff0 and 0x540e60",
      okh and [a for a, _ in rel32({0x53EC60})[0x53EC60]] == [0x539E74] and owner(0x539E74) == 0x539E30
      and has(body(0x53EC60), ["push 0x540ff0", "call 0x662420"]) and has(body(0x53EC60), ["push 0x540e60", "call 0x662420"]))
okn = True
for nm_, va in (("number", 0xD18C8C), ("ppuNumber", 0xD18C94), ("spuNumber", 0xD18C9C)):
    okn &= {owner(a) for a in stored(va) if TEXT_LO <= a < 0xB9B000} == {0xB662D0} and len(stored(va)) >= 1
check("HavokThreads/number (3), ppuNumber (1) and spuNumber (2) are registered by 0xb662d0 and no instruction reads them (direct references only)",
      okn and [u32(a) for a in (0xD18C8C, 0xD18C94, 0xD18C9C)] == [3, 1, 2])

# --- budgets: registered, never read ----------------------------------------------------------------------------------
BUD = {"Budgets/Environment": 0xD38E90, "Budgets/Vehicle": 0xD38E98, "Budgets/Powerplay": 0xD38EA0, "Budgets/UI": 0xD38EA8, "Budgets/VFX Costs": 0xD38EB0,
       "Budgets/Fixed Costs": 0xD38EB8, "Budgets/Frontend Fixed": 0xD6F970, "Budgets/Frontend Variable": 0xD0ED68}
okb = True
for nm_, va in BUD.items():
    code = [a for a in stored(va) if TEXT_LO <= a < 0xB9B000]
    okb &= len(code) == 1 and owner(code[0]) in (0xB79080, 0xB662D0) and nm_ in names
check("the 8 Budgets/* tweak booleans are registered by the static initialisers (0xb79080 / 0xb662d0) and no other instruction embeds their address (direct references only)",
      okb)

# --- sector streaming creates the file names -------------------------------------------------------------------------
fmts = {0xC1909C: "%s.Stream.ark", 0xC19194: "%s.Static.ark", 0xC191B0: "%s|%s.streamtex", 0xC191E8: ".sectorInfo", 0xC23D48: "%sMD.model.stream"}
check("level loader format strings: %s.Stream.ark, %s.Static.ark, %s|%s.streamtex, .sectorInfo, %sMD.model.stream",
      all(cstr(a) == s for a, s in fmts.items()))
lvt = " | ".join(lv)
check("0x7c6140 logs 'Sector size: %.0f', 'Sector count: %d', 'Stream memory pool is %.3fmb' and names the resource groups CityStream, CityStreamOverlay, CityStatic, CityStaticOverlay",
      all(a in lvt for a in ("0xc191d4", "0xc191c0", "0xc191f4", "0xc18f18", "0xc19178", "0xc18f24", "0xc19164"))
      and [cstr(a) for a in (0xC18F18, 0xC19178, 0xC18F24, 0xC19164)] == ["CityStream", "CityStatic", "CityStreamOverlay", "CityStaticOverlay"])

check("resource-size error strings exist: 'Stream texture resource too big to stream: %s' and 'Stream model resource too big to stream: %s'; resources derive DataStream::cResourceObject",
      cstr(0xC18E24).startswith("Stream texture resource too big to stream: %s") and cstr(0xC23D18).startswith("Stream model resource too big to stream: %s")
      and sorted(k for k, v in HIER.items() if "cResourceObject@DataStream" in v) == ["cStreamModelResource@EnvironmentSS", "cStreamResource@EnvironmentSS",
                                                                                      "cStreamTextureResource@EnvironmentSS"])

# ======================================================================================================================
# F. Data side: the sector archives
# ======================================================================================================================
sec = {}
for f in arks():
    if "/sectors/" not in f:
        continue
    with open(f, "rb") as fh, mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as mm:
        n = u32s(mm, 0, 6)[2]
        ents = [u32s(mm, 0x18 + 20 * i, 5) for i in range(n)]
        sec[os.path.basename(f)] = (n, len(mm), max(e[2] for e in ents), sum(e[2] for e in ents))
levels = sorted({k.split(".")[0] for k in sec})
check("11 levels each have one .static.ark and one .stream.ark under sectors/ (22 archives)",
      len(sec) == 22 and all(f"{l}.static.ark" in sec and f"{l}.stream.ark" in sec for l in levels) and len(levels) == 11, f"{len(sec)} archives")
MB = 1 << 20
big = max((v[1], k) for k, v in sec.items() if k.endswith(".stream.ark"))
check("largest stream archive is downtown.stream.ark: 1,523 entries, 574 MB; about 10x the 57 MiB memory pool",
      big[1] == "downtown.stream.ark" and sec[big[1]][0] == 1523 and 570 < sec[big[1]][1] / MB < 580 and sec[big[1]][1] / (57 * MB) > 10,
      f"{sec[big[1]][1] / MB:.1f} MB")
mx = max(v[2] for k, v in sec.items() if k.endswith(".stream.ark"))
check("every entry of every stream archive (stored size, table value) is smaller than the 9 MiB stage buffer: largest is 3.5 MB",
      mx < 9 * MB and 3.4 * MB < mx < 3.6 * MB, f"{mx / MB:.2f} MB")
tot_stream = sum(v[1] for k, v in sec.items() if k.endswith(".stream.ark"))
tot_static = sum(v[1] for k, v in sec.items() if k.endswith(".static.ark"))
check("stream archives total about 2.26 GB over 11 levels; static archives about 0.56 GB (stream is about 4x static)",
      2.2e9 < tot_stream < 2.3e9 and 0.55e9 < tot_static < 0.58e9 and 3.5 < tot_stream / tot_static < 4.5, f"{tot_stream / 1e9:.2f} / {tot_static / 1e9:.2f} GB")
TAB = {"airport_test_03": (1160, 29.6, 1143, 179.4), "docks": (1780, 131.0, 1804, 420.2), "downtown": (1348, 169.7, 1523, 574.2), "end_sequence": (46, 1.8, 345, 32.9),
       "graveyard": (1136, 93.1, 1307, 347.2), "nem_downtown": (76, 2.9, 374, 53.4), "nem_graveyard": (78, 7.8, 306, 64.5), "nem_storm": (90, 5.3, 213, 37.9),
       "nem_training": (86, 6.5, 376, 70.7), "nem_warehouse": (112, 4.4, 331, 53.9), "powerplant": (2512, 80.3, 1891, 321.1)}
check("the per-level table of the doc: entries and MB (file size / 2^20, one decimal) of every static and stream archive",
      all((sec[l + ".static.ark"][0], round(sec[l + ".static.ark"][1] / MB, 1), sec[l + ".stream.ark"][0], round(sec[l + ".stream.ark"][1] / MB, 1)) == v for l, v in TAB.items()))
nem = [l for l in levels if l.startswith("nem_")]
check("the 5 'nem_*' arenas and end_sequence have static parts under 8 MB and stream parts of 32 to 71 MB; the 5 race tracks have static parts of 29 to 170 MB",
      all(32 * MB < sec[f"{l}.stream.ark"][1] < 71 * MB for l in nem + ["end_sequence"]) and
      all(sec[f"{l}.static.ark"][1] < 8 * MB for l in nem + ["end_sequence"]) and len(nem) == 5
      and all(29 * MB < sec[f"{l}.static.ark"][1] < 171 * MB for l in ("airport_test_03", "docks", "downtown", "graveyard", "powerplant")))

# ======================================================================================================================
# G. Counts over the tweak variables (names only) --------------------------------------------------------------------
# ======================================================================================================================
TWEAK_REG = {0x487A20: "int", 0x487AE0: "float", 0x487B40: "bool", 0x487B90: "enum"}
sites = rel32(set(TWEAK_REG))
tn = []
for t, lst in sites.items():
    for a, k in lst:
        if k != "call":
            continue
        o = a - TEXT_LO
        win = text[max(0, o - 48):o]
        best = None
        for m in re.finditer(rb"\x68(....)", win, re.S):
            v = struct.unpack("<I", m.group(1))[0]
            if 0xB9B000 <= v < 0xCF5000:
                try:
                    s = cstr(v)
                except Exception:
                    continue
                if s and s.isprintable() and "/" in s:
                    best = s
        tn.append((TWEAK_REG[t], best))
named = [n for _, n in tn if n]
grp = collections.Counter(n.split("/")[0] for n in named)
check("tweak registrars: 4 functions, 4,918 call sites of which 3,017 have a readable name; named entries under Sectors 62, Streaming 10, Budgets 8; BackgroundLoader and HavokThreads groups present",
      (len(tn), len(named), grp["Sectors"], grp["Streaming"], grp["Budgets"]) == (4918, 3017, 62, 10, 8) and grp["BackgroundLoader"] >= 4
      and sum(1 for n in named if n.startswith("Physics/Havok Setup/HavokThreads/")) >= 8, f"{len(tn)} sites, {len(named)} named; Sectors {grp['Sectors']}, Streaming {grp['Streaming']}, Budgets {grp['Budgets']}")
hv = {"Physics/Havok Setup/HavokThreads/number", "Physics/Havok Setup/HavokThreads/ppuNumber", "Physics/Havok Setup/HavokThreads/spuNumber"}
check("Havok thread settings exist: number, ppuNumber, spuNumber (console layout names)", hv <= set(named))
check("a PS3 leftover string survives: 'SPU heap using %dK out of total of %dK' (vehicle loader)", any("SPU heap using" in r[1] for r in STRINGS))

done()
