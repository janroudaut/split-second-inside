"""SPEC audio-1: the audio stack (FMOD Ex 4.28.9 + FMOD Event, LLAudio2, DynamicMixer, AudioStateMachine) as measured.

  - FMOD imports (92 of 1114 exports), the EventSystem reached through its vtable, the one import with a hidden caller
  - the Audio::Interface thread: command lists (double buffer), dispatch table, flush/swap, per-frame update chain
  - the audio data: banks on disk vs the project list in the code, DynamicMixer/patch bay/state-engine XML, level triggers
  - the recorded command stream (data/audio/replay) and the RTTI census
"""
import collections
import csv
import glob
import os
import re
import struct
import xml.etree.ElementTree as ET

import capstone
import pefile
from common import GAME, ROOT, check, done, hash_path

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
AUDIO = GAME + "/data/audio"
OUT = ROOT + "/out/resident"
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]
text = exe[0x1000:0x1000 + 0x799F91]


def fo(va):
    return next(f + va - v for v, f, s in SECS if v <= va < v + s)


def dis(va, n):
    return [f"{i.mnemonic} {i.op_str}".strip() for i in md.disasm(exe[va - 0x400000:va - 0x400000 + n], va)]


def disa(va, n):
    return [(i.address, f"{i.mnemonic} {i.op_str}".strip()) for i in md.disasm(exe[va - 0x400000:va - 0x400000 + n], va)]


def cstr(va):
    o = fo(va)
    return exe[o:exe.index(b"\0", o)].decode("latin-1")


def raw_callers(targets):
    """Every rel32 call/jmp site (function-agnostic, includes tail jumps that calls.tsv misses)."""
    res = collections.defaultdict(list)
    for m in re.finditer(rb"[\xe8\xe9]", text):
        i = m.start()
        if i + 5 > len(text):
            continue
        t = 0x401000 + i + 5 + struct.unpack_from("<i", text, i + 1)[0]
        if t in targets:
            res[t].append(0x401000 + i)
    return res


# --- 1. FMOD binaries and imports ------------------------------------------------------------------------------
pe = pefile.PE(EXE)
imps = {}
for e in pe.DIRECTORY_ENTRY_IMPORT:
    d = e.dll.decode().lower()
    if d in ("fmodex.dll", "fmod_event.dll"):
        imps[d] = [(i.address, i.name.decode()) for i in e.imports]
exports = {}
for d in ("fmodex.dll", "fmod_event.dll"):
    p = pefile.PE(GAME + "/" + d)
    f = p.VS_FIXEDFILEINFO[0]
    ver = (f.FileVersionMS >> 16, f.FileVersionMS & 0xFFFF, f.FileVersionLS >> 16, f.FileVersionLS & 0xFFFF)
    check(f"{d}: file version 0.4.28.9 (FMOD 4.28.09)", ver == (0, 4, 28, 9), str(ver))
    exports[d] = [(s.name or b"").decode() for s in p.DIRECTORY_ENTRY_EXPORT.symbols]
import datetime
stamp = lambda p: datetime.datetime.fromtimestamp(pefile.PE(p, fast_load=True).FILE_HEADER.TimeDateStamp, datetime.timezone.utc).strftime("%Y-%m-%d %H:%M:%S")
check("link dates (UTC): fmodex.dll 2010-04-01 16:22:45, fmod_event.dll 2010-04-01 12:06:44, SplitSecond.exe 2010-05-05 09:37:42",
      [stamp(GAME + "/fmodex.dll"), stamp(GAME + "/fmod_event.dll"), stamp(EXE)] == ["2010-04-01 16:22:45", "2010-04-01 12:06:44", "2010-05-05 09:37:42"], "")
check("the exe imports 66 functions of fmodex.dll (693 exports) and 26 of fmod_event.dll (421 exports)",
      (len(imps["fmodex.dll"]), len(exports["fmodex.dll"]), len(imps["fmod_event.dll"]), len(exports["fmod_event.dll"])) == (66, 693, 26, 421),
      f"{len(imps['fmodex.dll'])}/{len(exports['fmodex.dll'])} + {len(imps['fmod_event.dll'])}/{len(exports['fmod_event.dll'])}")
ev = [n for _, n in imps["fmod_event.dll"]]
cls = collections.Counter(re.match(r"\?\w+@(\w+)@FMOD@@", n).group(1) for n in ev if n.startswith("?"))
ev_exp = collections.Counter(re.match(r"\?\w+@(\w+)@FMOD@@", n).group(1) for n in exports["fmod_event.dll"] if n.startswith("?"))
check("fmod_event: 20 of the 35 Event methods and 4 of the 12 EventParameter methods are imported; EventSystem only through _FMOD_EventSystem_Create",
      cls["Event"] == 20 and ev_exp["Event"] == 35 and cls["EventParameter"] == 4 and ev_exp["EventParameter"] == 12
      and not any(c in cls for c in ("EventSystem", "EventGroup", "EventProject", "EventCategory", "MusicSystem"))
      and "_FMOD_EventSystem_Create@4" in ev, f"{dict(cls)}")
imp_names = [n for _, n in imps["fmodex.dll"]]
allc = collections.Counter(re.match(r"\?\w+@(\w+)@FMOD@@", n).group(1) if n.startswith("?") else "C" for n in imp_names + ev)
expc = collections.Counter()
for d in ("fmodex.dll", "fmod_event.dll"):
    expc.update(re.match(r"\?\w+@(\w+)@FMOD@@Q", n).group(1) for n in exports[d] if re.match(r"\?\w+@(\w+)@FMOD@@Q", n))
check("imports by class: System 21 of 97, Channel 12 of 67, ChannelGroup 12 of 34, DSP 16 of 29, Sound 2 of 45, DSPConnection 2 of 9, Event 20 of 35, EventParameter 4 of 12, 3 C functions; Geometry, Reverb, SoundGroup, File: none",
      dict(allc) == {"System": 21, "Channel": 12, "ChannelGroup": 12, "DSP": 16, "Sound": 2, "DSPConnection": 2, "Event": 20, "EventParameter": 4, "C": 3}
      and (expc["System"], expc["Channel"], expc["ChannelGroup"], expc["DSP"], expc["Sound"], expc["DSPConnection"]) == (97, 67, 34, 29, 45, 9)
      and not any(expc[k] and allc[k] for k in ("Geometry", "Reverb", "SoundGroup", "File")), str(dict(allc)))
for bad in ("set3DAttributes@Event", "set3DAttributes@Channel", "set3DListenerAttributes@System", "update@System", "getPosition@Channel"):
    check(f"no import of {bad}", not any(bad in n for n in imp_names + ev), "")

thunk_of = {}
for a, n in imps["fmodex.dll"] + imps["fmod_event.dll"]:
    p = b"\xff\x25" + struct.pack("<I", a)
    k = text.find(p)
    thunk_of[a] = 0x401000 + k if k >= 0 and text.find(p, k + 1) < 0 else None
check("every one of the 92 imports has exactly one jmp [iat] thunk, all in 0xb18792..0xb189ba", None not in thunk_of.values()
      and min(thunk_of.values()) == 0xB18792 and max(thunk_of.values()) == 0xB189B4, f"{hex(min(thunk_of.values()))}..{hex(max(thunk_of.values()))}")
rc = raw_callers(set(thunk_of.values()))
by_name = {n: rc.get(thunk_of[a], []) for a, n in imps["fmodex.dll"] + imps["fmod_event.dll"]}
check("all 92 imports have at least one rel32 call site (registerDSP included)", all(by_name.values()), f"zero={[n for n, v in by_name.items() if not v]}")
rd = [n for n in by_name if n.startswith("?registerDSP")][0]
check("registerDSP: single call site 0x867248, inside the code at 0x867210 that no function entry covers",
      by_name[rd] == [0x867248], str([hex(x) for x in by_name[rd]]))
cb = dis(0x867210, 0x49)
check("0x867210 is a callback: for each item of the list [0xd84388] it calls System::registerDSP([[0xd91c48]+8], item->vfunc+0x10())",
      cb[0] == "mov eax, dword ptr [0xd91c48]" and "mov ebp, dword ptr [eax + 8]" in cb and "mov edi, dword ptr [0xd84388]" in cb
      and "mov eax, dword ptr [edx + 0x10]" in cb and "call 0xb188be" in cb, "")
fn_starts = sorted(int(r[0], 16) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:])
check("calls.tsv has no function entry between 0x867210 and 0x867248 (the blind spot behind 'registerDSP unused')",
      not any(0x867210 <= a <= 0x867248 for a in fn_starts), "")
outside = {n for n, v in by_name.items() if v and not all(0x860000 <= x < 0x870000 for x in v)}
dsp_users = sorted({x for n in outside for x in by_name[n] if not 0x860000 <= x < 0x870000})
check("FMOD callers outside LLAudio2 (0x860000-0x870000) call only DSP methods (createDSP, release, reset, setActive, setBypass, getBypass, disconnectAll, getUserData) and sit in 0x7ee14d, 0x7f49e4-0x7f820d or 0x8a58f2-0x8a5b84",
      {n.split("@")[0] for n in outside} == {"?createDSP", "?release", "?reset", "?setActive", "?setBypass", "?getBypass", "?disconnectAll", "?getUserData"}
      and all(x == 0x7EE14D or 0x7F49E4 <= x <= 0x7F820D or 0x8A58F2 <= x < 0x8A5C00 for x in dsp_users), f"sites={len(dsp_users)}")
cd = by_name[[n for n in by_name if n.startswith("?createDSP@System")][0]]
check("System::createDSP is called from 19 sites: 17 in 0x7f49e4-0x7f54f3 (one per plugin), 0x8a58f2 (VoiceDSP) and 0x86a5d9 (LLAudio2)",
      len(cd) == 19 and sorted(cd)[:17] == [x for x in sorted(cd) if 0x7F49E4 <= x <= 0x7F54F3] and sorted(cd)[17:] == [0x86A5D9, 0x8A58F2], f"{len(cd)}")

# --- 2. EventSystem through its vtable --------------------------------------------------------------------------
dll = pefile.PE(GAME + "/fmod_event.dll")
img = dll.get_memory_mapped_image()
base = dll.OPTIONAL_HEADER.ImageBase
ex = {s.address: (s.name or b"").decode() for s in dll.DIRECTORY_ENTRY_EXPORT.symbols}
td = img.find(b".?AVEventSystemI@FMOD@@\0") - 8
col = [m.start() - 12 for m in re.finditer(re.escape(struct.pack("<I", base + td)), img)]
vt = None
for c in col:
    for m in re.finditer(re.escape(struct.pack("<I", base + c)), img):
        vt = m.start() + 4
slots = []
while True:
    t = struct.unpack_from("<I", img, vt + 4 * len(slots))[0] - base
    if not 0 < t < len(img):
        break
    slots.append(t)
nm = lambda i: re.match(r"\?(\w+)@", ex.get(slots[i], "?")).group(1)
check("fmod_event.dll EventSystemI vtable: slot 0 setRegisterPluginCallback, 1 init, 3 update, 6 getVersion, 8 getSystemObject, 10 load, 39 preloadFSB, 40 unloadFSB",
      [nm(i) for i in (0, 1, 3, 6, 8, 10, 39, 40)] == ["setRegisterPluginCallback", "init", "update", "getVersion", "getSystemObject", "load", "preloadFSB", "unloadFSB"], "")
ctor = dis(0x8674F0, 0x1F0)
k = ctor.index("call 0xb18798")
seq = ctor[k:k + 12]
check("0x8674f0 (LLAudio2 system ctor): this -> [0xd91c48]; EventSystem_Create(&this+4); vtable +0x20 (getSystemObject, out this+8), +0x18 (getVersion), compare with 0x42809",
      "mov dword ptr [0xd91c48], edi" in ctor and "lea ebx, [edi + 4]" in ctor and "lea ebp, [edi + 8]" in ctor and seq[1:6] == ["mov eax, dword ptr [ebx]", "mov ecx, dword ptr [eax]", "mov edx, dword ptr [ecx + 0x20]", "push ebp", "push eax"]
      and "mov eax, dword ptr [ecx + 0x18]" in ctor[k:k + 20] and "cmp dword ptr [esp + 0x14], 0x42809" in ctor[k:k + 20], str(seq))
upd = dis(0x8634C0, 0x8F)
j = upd.index("mov eax, dword ptr [0xd91c48]")
check("0x8634c0 (LLAudio2::Update): [[0xd91c48]+4] is the EventSystem and its vtable slot 3 (+0xc, update) is called",
      upd[j:j + 6] == ["mov eax, dword ptr [0xd91c48]", "mov eax, dword ptr [eax + 4]", "mov ecx, dword ptr [eax]", "mov edx, dword ptr [ecx + 0xc]", "push eax", "call edx"], "")
sub = [s for s in upd if s.startswith("call 0x")]
check("0x8634c0 calls, in order: network info, timer, 2 managers, EventManager pre-update, [EventSystem::update], group/reverb/live-update/event managers",
      sub == ["call 0x8671c0", "call 0x44d4f0", "call 0x8662b0", "call 0x867b00", "call 0x868180", "call 0x8665b0", "call 0x865550", "call 0x867b50"] and upd[-1] == "jmp 0x7d8120",
      str(sub))
check("0x861650 is a bare tail jump to 0x8634c0", dis(0x861650, 5) == ["jmp 0x8634c0"], "")
zones = struct.unpack_from("<8I", exe, 0x942CBC)
check("the 8 'LLAudio2::*_Update' profiler-zone pointers (data 0xd42cbc..) have no absolute reference anywhere in the exe",
      all(cstr(z).startswith("LLAudio2::") for z in zones) and not any(struct.pack("<I", 0xD42CBC + 4 * i) in exe for i in range(8)), "")

# --- 3. The audio thread, the command lists, the game-side facade -------------------------------------------------
capu = dis(0x7ECAC0, 0x373)
check("cApu ctor 0x7ecac0: sets the run flag [0xd84268]=1, builds the functor {0, this, 0x7ecab0} and starts it through 0x405f80",
      "mov byte ptr [0xd84268], 1" in capu and "mov edi, 0x7ecab0" in capu and "call 0x405f80" in capu and "mov dword ptr [0xd7d9dc], eax" in capu, "")
check("0x7ecab0 is the thread entry thunk: mov ecx,[esp+4]; jmp 0x7ec9b0", dis(0x7ECAB0, 9) == ["mov ecx, dword ptr [esp + 4]", "jmp 0x7ec9b0"], "")
names = {i.address: i.name.decode() for e in pe.DIRECTORY_ENTRY_IMPORT for i in e.imports if i.name}
th = [(a, ins) for a, ins in disa(0x405EB0, 0xCD) if "call dword ptr [0xb9b1" in ins]
check("0x405eb0 (thread object start): CreateThread, SetThreadPriority, SetThreadAffinityMask, ResumeThread in this order",
      [names[int(i.split("[")[1][:-1], 16)] for _, i in th] == ["CreateThread", "SetThreadPriority", "SetThreadAffinityMask", "ResumeThread"], "")
loop = dis(0x7EC9B0, 0xFD)
a = loop.index("mov al, byte ptr [0xd84268]")
check("0x7ec9b0 loop: while [0xd84268]: 0x7ec410(this); wait(0xd8426c, 0x64)",
      loop[a:a + 10] == ["mov al, byte ptr [0xd84268]", "test al, al", "je 0x7eca5f", "mov ecx, esi", "call 0x7ec410", "push 0x64", "mov ecx, 0xd8426c", "call 0x8360f0",
                         "mov cl, byte ptr [0xd84268]", "test cl, cl"], "")
check("0x8360f0 -> 0x409a40 -> 0x409900 waits with WaitForSingleObject (IAT 0xb9b11c)", "call 0x409900" in dis(0x409A40, 0x3A) and "mov ebp, dword ptr [0xb9b11c]" in dis(0x409900, 12)
      and names[0xB9B11C] == "WaitForSingleObject", names[0xB9B11C])
c410 = dis(0x7EC410, 0x10B)
check("0x7ec410 (one audio-thread iteration): process the front list with the cCommandProcessor (0x835960), then cAudioManager::Update(dt) 0x7f28b0 on [0xd84294]",
      "call 0x835960" in c410 and c410[-12:-7] == ["call 0x405430", "fstp dword ptr [esp + 4]", "mov ecx, dword ptr [0xd84294]", "add esp, 4", "call 0x7f28b0"], str(c410[-12:-6]))
am = dis(0x7F28B0, 0x1F6)
iu = am.index("mov ecx, dword ptr [0xd84394]")
check("0x7f28b0 (cAudioManager::Update) ends with LLAudio2: call 0x861650 on [0xd84394], then 0x8640f0",
      am[iu:iu + 2] == ["mov ecx, dword ptr [0xd84394]", "call 0x861650"] and "call 0x8640f0" in am, "")
rcs = raw_callers({0x7EC410, 0x7F28B0, 0x7EC9B0, 0x7ECAB0, 0x8634C0, 0x861650})
check("rel32 sites: 0x7ec9b0 only from the thunk 0x7ecab0; nothing jumps to 0x7ecab0; 0x7ec410 only from 0x7ec9b0 (0x7eca44); 0x7f28b0 only from 0x7ec410 (0x7ec504); 0x8634c0 only from 0x861650",
      rcs[0x7EC9B0] == [0x7ECAB4] and not rcs[0x7ECAB0] and rcs[0x7EC410] == [0x7ECA44] and rcs[0x7F28B0] == [0x7EC504] and rcs[0x8634C0] == [0x861650], str({hex(k): [hex(x) for x in v] for k, v in rcs.items()}))
check("0x7f28b0 is not referenced by any dword either (no vtable/callback holds it)", struct.pack("<I", 0x7F28B0) not in exe, "")

u = disa(0x417940, 0x494)
cs = [(a, i) for a, i in u if i.startswith("call ")]
ia = [a for a, i in cs if i == "call 0x4b4f90"]
ib = [a for a, i in cs if i == "call 0x4af6a0"]
check("InGameRun.Update 0x417940 calls the fixed-step runner 0x4b4f90 and, right after it, 0x4af6a0 (audio frame update + flush)", len(ia) == 1 and len(ib) == 1 and ib[0] > ia[0]
      and [i for a, i in cs if ia[0] <= a <= ib[0]] == ["call 0x4b4f90", "call 0x4af6a0"], "")
f6a0 = dis(0x4AF6A0, 16)
check("0x4af6a0: this+0xddc -> 0x4bcf30 (in-game audio update), then tail-jump to the flush wrapper 0x784350", f6a0 == ["add ecx, 0xddc", "call 0x4bcf30", "jmp 0x784350"], "")
check("0x784350 -> (if not already syncing, [apu+0x4460c]) tail-jump to cApu::Flush 0x7ec270; guarded by the 'audio disabled' byte [0xd7d9d4]",
      dis(0x784350, 36)[0] == "cmp byte ptr [0xd7d9d4], 0" and dis(0x784350, 36)[-3:-1] == ["mov ecx, dword ptr [0xd7d9dc]", "jmp 0x7ec270"] and dis(0x7EB040, 7) == ["mov al, byte ptr [ecx + 0x4460c]", "ret"], "")
fl = dis(0x7EC270, 0x194)
check("cApu::Flush 0x7ec270: wait (Sleep via 0x5a4a40, <= 0x1388 turns) while the front list is busy, flip the index [+0x32318] = 1 - index, clear the new back list, signal 0xd8426c",
      "call 0x835890" in fl and "cmp edi, 0x1388" in fl and "call 0x5a4a40" in fl and fl.count("mov dword ptr [esi + 0x32318], eax") == 1
      and "sub eax, dword ptr [esi + 0x32318]" in fl and "call 0x835880" in fl and "mov ecx, 0xd8426c" in fl and "call 0x8360e0" in fl and names[0xB9B120] == "Sleep", names[0xB9B120])
push = dis(0x7EB150, 0x88)
check("0x7eb150 (Audio::Interface::Push): under lock +0x32368, writes into list (1 - index) at +0x300 + n*0x19008",
      "lea ecx, [esi + 0x32368]" in push and "sub eax, ecx" in push and "imul eax, eax, 0x19008" in push and "call 0x8358d0" in push, "")
cl = dis(0x8358D0, 0x8A)
check("cCommandList::Push 0x8358d0: capacity 0x19000, 12-byte record header 0xaabbccdd / size / 0xddccbbaa, payload memcpy, used size at +0x19004",
      "cmp ecx, 0x19000" in cl and "mov dword ptr [esp + 8], 0xaabbccdd" in cl and "mov dword ptr [esp + 0x10], 0xddccbbaa" in cl and "add dword ptr [esi + 0x19004], 0xc" in cl, "")
cp = dis(0x835960, 0x3D)
check("cCommandList::Process 0x835960: walks the records, calls vtable slot 1 of the processor with (payload, size)",
      "add esi, 0xc" in cp and "mov eax, dword ptr [edx + 4]" in cp and "call eax" in cp, "")
check("cCommandProcessor vtable 0xc1d3e4 slot 1 = 0x834820: handler = table[0xd8b500 + 4 * u32(payload)], skipped when null",
      struct.unpack_from("<2I", exe, fo(0xC1D3E4)) == (0x7EB080, 0x834820) and dis(0x834820, 0xD)[:3] == ["mov ecx, dword ptr [esp + 4]", "mov eax, dword ptr [ecx]", "mov eax, dword ptr [eax*4 + 0xd8b500]"], "")
tab = {}
for ad, ins in disa(0x835630, 0x21D):
    m = re.fullmatch(r"mov dword ptr \[(0xd8b[0-9a-f]{3})\], (0x[0-9a-f]+)", ins)
    if m:
        tab[(int(m.group(1), 16) - 0xD8B500) // 4] = int(m.group(2), 16)
stubs = sorted(k for k, v in tab.items() if v == 0x7D8120)
check("0x835630 fills a 52-entry handler table at 0xd8b500; 5 entries (7, 28, 31, 32, 33) point at the 1-byte 'ret' stub 0x7d8120",
      len(tab) == 52 and sorted(tab) == list(range(52)) and stubs == [7, 28, 31, 32, 33] and exe[fo(0x7D8120)] == 0xC3, str(stubs))
check("handlers 0 and 1 both end by calling the state machine object [0xd8429c] (0x8a4420 / 0x8a4490)",
      "call 0x8a4420" in dis(0x834840, 0x4C) and "call 0x8a4490" in dis(0x834890, 0x4C), "")
sizes = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:]}
check("41 of the 47 non-stub handler entry points are absent from functions.tsv (the export misses most handlers)", sum(1 for v in tab.values() if v != 0x7D8120 and v not in sizes) == 41, str(sum(1 for v in tab.values() if v != 0x7D8120 and v not in sizes)))
sync = dis(0x7EC550, 0x66)
check("0x784330 -> 0x7ec550 pushes command 0x1f three times (8-byte payload), each followed by a Flush", sync.count("call 0x7eb150") == 3 and sync.count("call 0x7ec270") == 3
      and "mov dword ptr [esp + 0xc], 0x1f" in sync, "")
facade = [a for a in fn_starts if 0x784160 <= a < 0x7846D0]
facade = [a for a in fn_starts if 0x784160 <= a < 0x7846D0]
check("game-side facade: 20 function entries in 0x784160-0x7846b0 (start-up 0x784160/0x784180, shutdown 0x784220, then thin wrappers over cApu 0xd7d9dc)", len(facade) == 20, str(len(facade)))
edges = collections.defaultdict(set)
for a, b in list(csv.reader(open(ROOT + "/analysis/calls.tsv"), delimiter="\t"))[1:]:
    if re.fullmatch(r"[0-9a-f]+", a) and re.fullmatch(r"[0-9a-f]+", b):
        edges[int(a, 16)].add(int(b, 16))
fset = set(fn_starts)
import bisect
for m in re.finditer(rb"[\xe8\xe9]", text):
    i = m.start()
    if i + 5 <= len(text):
        t = 0x401000 + i + 5 + struct.unpack_from("<i", text, i + 1)[0]
        if t in fset:
            o = fn_starts[bisect.bisect_right(fn_starts, 0x401000 + i) - 1]
            if o != t:
                edges[o].add(t)


def reach(root):
    seen, st = {root}, [root]
    while st:
        for y in edges.get(st.pop(), ()):
            if y not in seen:
                seen.add(y)
                st.append(y)
    return seen


rU, rS = reach(0x417940), reach(0x4B2670)
check("static graph (calls.tsv + rel32 incl. tail jumps): Update 0x417940 reaches the flush 0x784350 and cApu::Flush 0x7ec270; the sub-step runner 0x4b2670 reaches the playSound-style facade 0x784300 but not the flush",
      {0x784350, 0x7EC270, 0x784300} <= rU and 0x784300 in rS and 0x784350 not in rS and 0x7EC270 not in rS, f"|U|={len(rU)} |S|={len(rS)}")
check("no static path from Update to the audio-thread chain 0x7ec9b0 / 0x7ec410 / 0x7f28b0 / 0x861650 / 0x8634c0 (a different thread runs it)", not ({0x7EC9B0, 0x7EC410, 0x7F28B0, 0x861650, 0x8634C0} & rU), "")
check("voice pools: cVoicePoolHandle<cVoice2D, 0x20> and <cVoice3D, 0x40>; the cApu ctor loops run 0x20 and 0x40 times",
      "cmp edi, 0x20" in capu and "cmp edi, 0x40" in capu and any(".?AV?$cVoicePoolHandle@VcVoice2D@Voice@Audio@@$0CA@@" in l for l in open(ROOT + "/analysis/rtti-all.txt"))
      and any(".?AV?$cVoicePoolHandle@VcVoice3D@Voice@Audio@@$0EA@@" in l for l in open(ROOT + "/analysis/rtti-all.txt")), "")

# --- 4. RTTI census -------------------------------------------------------------------------------------------
cl = [l.split("\t")[0] for l in open(ROOT + "/analysis/rtti-hierarchy.tsv")][1:]
anc = {l.split("\t")[0]: l.rstrip("\n").split("\t")[1] for l in open(ROOT + "/analysis/rtti-hierarchy.tsv")}
cn = collections.Counter()
for n in cl:
    if n.endswith("@LLAudio2"):
        cn["LLAudio2"] += 1
    elif n.endswith("@DynamicMixer") or "DynamicMixer@DebugHUD" in n:
        cn["DynamicMixer"] += 1
    elif n.endswith("@AudioStateMachine"):
        cn["AudioStateMachine"] += 1
    elif n.endswith("Audio") and "@Audio" in n:
        cn["Audio::*"] += 1
    elif "AudioAllocator" in n:
        cn["AudioAllocator"] += 1
    elif "Audio" in n and "SplitSecondTimeline" in n:
        cn["Timeline"] += 1
check("RTTI census: LLAudio2 35, DynamicMixer 21, AudioStateMachine 11, Audio::* 74, AudioAllocator 3, timeline audio 4",
      dict(cn) == {"Audio::*": 74, "LLAudio2": 35, "DynamicMixer": 21, "AudioStateMachine": 11, "Timeline": 4, "AudioAllocator": 3}, str(dict(cn)))
plug = [n for n in cl if n.startswith("?$cPluginAudioDSP@")]
fm = [n for n in cl if re.fullmatch(r"cFMod\w+@FMOD@LLAudio2", n) and "cDSP@Common@DSP@Audio" in anc[n]]
check("18 home-made DSP plugin templates (cPluginAudioDSP<...>) and 15 cFMod* wrappers deriving from cDSP", len(plug) == 18 and len(fm) == 15, f"{len(plug)} {len(fm)}")

# --- 5. Banks on disk vs the code --------------------------------------------------------------------------------
lst = open(OUT + "/audio/streamedaudiofilelist.txt").read().split("\0")[:-1] if open(OUT + "/audio/streamedaudiofilelist.txt").read().endswith("\0") else open(OUT + "/audio/streamedaudiofilelist.txt").read().split("\0")
rel = [p for p in lst if p.startswith("Audio/Release/")]
sub = [p for p in lst if p.startswith("Audio/Submission/")]
present = [p for p in rel if os.path.exists(GAME + "/data/" + p.lower())]
check("streamedaudiofilelist.txt: 46 paths = 23 Release + 23 Submission; 22 Release files exist on disk (Speech.fsb absent), the Submission tree is absent",
      (len(lst), len(rel), len(sub), len(present)) == (46, 23, 23, 22) and not os.path.exists(AUDIO + "/submission")
      and [p for p in rel if p not in present] == ["Audio/Release/Speech/Speech.fsb"], f"{len(lst)} {len(rel)} {len(sub)} {len(present)}")
fsb = sorted(glob.glob(AUDIO + "/release/*/*.fsb") + glob.glob(AUDIO + "/release/locales/*/*.fsb"))
fev = sorted(glob.glob(AUDIO + "/release/*/*.fev"))
tot, ok_sz, ok_h = 0, True, True
for f in fsb:
    d = open(f, "rb").read(0x40)
    i, n, sh, da, v, mo = struct.unpack_from("<4sIIIII", d, 0)
    tot += n
    ok_sz &= i == b"FSB4" and os.path.getsize(f) == 0x30 + sh + da
    if os.path.exists(f[:-4] + ".fev"):
        ok_h &= d[0x18:0x20] in open(f[:-4] + ".fev", "rb").read()
check("15 .fsb (FSB4, size = 0x30 + header + data) holding 422 samples; 7 .fev (FEV1, version word 0x3d0000), each carrying its .fsb's 8-byte id at +0x18",
      len(fsb) == 15 and len(fev) == 7 and tot == 422 and ok_sz and ok_h and all(open(f, "rb").read(8) == b"FEV1\0\0\x3d\0" for f in fev), f"{len(fsb)} {len(fev)} {tot}")
check("no .fev for the 8 locale banks (locales/*/*_streamed.fsb)", len([f for f in fsb if "/locales/" in f]) == 8 and not glob.glob(AUDIO + "/release/locales/*/*.fev"), "")
proj = []
ins_l = disa(0x7F5900, 0xF3)
for n, (ad, ins) in enumerate(ins_l):
    m = re.fullmatch(r"push (0xc1d[0-9a-f]{3})", ins)
    if m and any(x[1] in ("call 0x7f2f20", "call 0x7f3030", "call 0x7f2fa0") for x in ins_l[n:n + 4]) and cstr(int(m.group(1), 16)) not in ("Level",):
        proj.append(cstr(int(m.group(1), 16)))
check("0x7f5900 loads 15 FEV projects: 12 via 0x7f2f20, Menu/FrontEndMenu via 0x7f2fa0 (second argument 'Level'), Music/Music and Global/Global_Streamed via 0x7f3030",
      proj == ["Global/ReverbAndGroups", "Tonic/Tonic", "Vehicles/Generic/Generic", "Menu/Menu", "Swooshes/Swooshes", "Scrapes/Scrapes", "GenericPowerPlays/Generic_LFE",
               "Collision/CollisionEffects", "Collision/Collision", "Surface/Surface", "Particles/particles", "GenericPowerPlays/GenericPowerPlays",
               "Menu/FrontEndMenu", "Music/Music", "Global/Global_Streamed"], str(proj))
fmt = [cstr(0xC1D84C), cstr(0xC1D868), cstr(0xC1DA00)]
ld = dis(0x7F3030, 0x88)
check("0x7f3030 loader: 'Audio/Release/<name>.fev' must exist (0x402300) before 0x861540 loads 'Audio/Release/<name>'; the name is never prefixed with DEBUG_",
      fmt == ["Audio(noassert)|Audio/%s/%s", "Release", "Audio(noassert)|Audio/%s/%s.fev"] and "call 0x402300" in ld and "call 0x861540" in ld and b"DEBUG_" not in exe and b"D\0E\0B\0U\0G\0_\0" not in exe, str(fmt))
disk = {os.path.relpath(f, AUDIO + "/release").lower()[:-4] for f in fev}
exact = sorted(p for p in proj if p.lower() in disk)
dbg = sorted(p for p in proj if p.lower() not in disk and (p.lower().split("/")[0] + "/debug_" + p.lower().split("/")[1]) in disk)
none = sorted(set(proj) - set(exact) - set(dbg))
check("of the 15 project paths: 3 exist as Audio/Release/<name>.fev (Global/Global_Streamed, Menu/FrontEndMenu, Music/Music); 4 exist only as debug_<name>.fev (Collision, GenericPowerPlays, Particles, Surface); 8 have no file",
      (len(exact), len(dbg), len(none)) == (3, 4, 8) and none == ["Collision/CollisionEffects", "GenericPowerPlays/Generic_LFE", "Global/ReverbAndGroups", "Menu/Menu", "Scrapes/Scrapes",
                                                                    "Swooshes/Swooshes", "Tonic/Tonic", "Vehicles/Generic/Generic"], f"{exact} {dbg} {none}")
check("each of the 4 debug_ FEVs stores a project name starting with 'DEBUG_' (header string at +0x14)",
      len([p for p in disk if "debug_" in p]) == 4 and all(open(AUDIO + "/release/" + p + ".fev", "rb").read()[0x14:0x1A] == b"DEBUG_" for p in disk if "debug_" in p), "")

# --- 6. DynamicMixer / patch bay / particles / state engine ----------------------------------------------------------
dm = ET.parse(OUT + "/audio/xml/dynamicmixer.xml").getroot()
ag = dm.find("AudioGroups")
grp = [g.tag for g in ag]
dsp = collections.Counter(e.tag for g in ag for e in g.find("DSP"))
check("dynamicmixer.xml: 16 audio groups x 7 DSP slots (112 slots)", len(grp) == 16 and all(len(g.find("DSP")) == 7 for g in ag), str(len(grp)))
check("DSP slots: 87 Empty, 16 BlackRock_VolumeMeter (always slot 7), 4 FMod_Lowpass (incl. 1 spelt Fmod_), 3 FMod_Highpass (incl. 1 Fmod_), 1 BlackRock_Flanger, 1 FMod_ParamEQ",
      dsp == collections.Counter({"Empty": 87, "BlackRock_VolumeMeter": 16, "FMod_Lowpass": 3, "Fmod_Lowpass": 1, "FMod_Highpass": 2, "Fmod_Highpass": 1, "BlackRock_Flanger": 1, "FMod_ParamEQ": 1})
      and all(g.find("DSP")[6].tag == "BlackRock_VolumeMeter" for g in ag), str(dict(dsp)))
check("9 stacks, 67 presets, 4 default presets (Default, XenonStereo, PS3Surround, PS3Stereo), PresetPriorities = NOTUSED",
      [s.tag for s in dm.find("Stacks")] == ["Frontend", "Game", "GamePaused", "GameResults", "GameCrashCam", "GameResultsNemesis", "GameCrashCamNemesis", "GameRubberNeckCam", "GamePowerPlayTakeDownCam"]
      and len(dm.find("Presets")) == 67 and [d.tag for d in dm.find("DefaultPresets")] == ["Default", "XenonStereo", "PS3Surround", "PS3Stereo"]
      and [p.tag for p in dm.find("PresetPriorities")] == ["NOTUSED"], "")
fevb = {f: open(f, "rb").read().lower() for f in fev}
found = [g for g in grp if any(b"\0" + g.lower().encode() + b"\0" in d for d in fevb.values())]
check("11 of the 16 mixer group names are FMOD event categories present in the on-disk FEVs; the 5 absent are PlayerEngine, CPUEngine, Swooshes, ReverbSubmix, Spot_Ambience",
      len(found) == 11 and sorted(set(grp) - set(found)) == ["CPUEngine", "PlayerEngine", "ReverbSubmix", "Spot_Ambience", "Swooshes"], str(sorted(set(grp) - set(found))))
pb = ET.parse(OUT + "/audio/xml/patchbay.xml").getroot()
unset = [i.get("mName") for i in pb if all(r.get("mSelectedGameParameter") == "UnSet" for r in i)]
check("patchbay.xml: 5 items (TigerSkid, PowerPlayAttack, UnSet_2, Whoosh, Triggerzone); PowerPlayAttack and UnSet_2 have every row 'UnSet'",
      [i.get("mName") for i in pb] == ["TigerSkid", "PowerPlayAttack", "UnSet_2", "Whoosh", "Triggerzone"] and unset == ["PowerPlayAttack", "UnSet_2"], str(unset))
pa = ET.parse(OUT + "/audio/xml/particles.xml").getroot()
check("particles.xml: 10 particle sounds, each an FMOD event path (project 'particles' or 'nem_truck')", len(pa) == 10 and all(p[0].get("fmod_event") for p in pa), "")
check("the strings 'FMod_Lowpass', 'BlackRock_VolumeMeter' are not in the exe: the XML tag -> DSP mapping is not visible as literal strings",
      all(s not in exe for s in (b"FMod_Lowpass", b"BlackRock_VolumeMeter", b"FMod_Highpass", b"BlackRock_Flanger")), "")


def unnamed(path):
    return open(f"{OUT}/_unnamed/{hash_path(path.lower()):08x}.txt").read()


es = re.sub(r"<!--.*?-->", "", unnamed("audio/tonic/_cartypespecific/engine_states.xml"), flags=re.S)
states = re.findall(r"<(\w+) Priority", es)
cbs = sorted(re.match(r"c(\w+)Callback@AudioStateMachine", n).group(1) for n in cl if re.match(r"c\w+Callback@AudioStateMachine", n) and not n.startswith("cAudioState"))
check("Engine_States.xml defines the 6 audio states and the AudioStateMachine has exactly 6 cXxxCallback classes with the same names",
      sorted(states) == cbs == ["GearChangeDown", "GearChangeUp", "GearUpWobble", "NormalDriving", "RevLimiter", "Skidding"], str(states))
cars = [c.strip() for c in open(OUT + "/directory.txt") if re.fullmatch(r"[A-Za-z_0-9]+", c.strip())]
r7 = [l.split("\t") for l in open(ROOT + "/analysis/ark-names-r7.tsv", encoding="utf-8").read().splitlines()[1:]]
grains = {ext: {m[1] for p_ in r7 if (m := re.fullmatch(r"audio/tonic/_outputfiles/(\w+)\." + ext, p_[1])) and int(p_[0], 16) == hash_path(p_[1])} for ext in ("tonic", "tonic2")}
old9 = {"supercar_04", "supercar_07", "supercar_08", "supercar_09", "supercar_10", "supercar_11", "truck_03", "truck_06", "truck_08"}
check("80 vehicle names in directory.txt; 30 car recordings, each a .tonic and a .tonic2 grain bank (60 banks of Audio/Tonic/_OutputFiles, R7), among them the 9 names first resolved",
      len(cars) == 80 and len(grains["tonic"]) == len(grains["tonic2"]) == 30 and grains["tonic"] == grains["tonic2"] and old9 <= grains["tonic"],
      f"{len(cars)} {len(grains['tonic'])} {len(grains['tonic2'])}")

# --- 7. Level audio data ----------------------------------------------------------------------------------------------
nt = ns = 0
rv, evn = collections.Counter(), collections.Counter()
for lv in ("airport", "docks", "downtown", "graveyard", "powerplant", "nem_training"):
    for suf in ("", "_reverb", "_swooshes"):
        t = unnamed(f"audio/locales/{lv}/{lv}_audio{suf}.xml")
        nt += len(re.findall(r"<AudioTrigger ", t))
        ns += len(re.findall(r"<AudioSwoosh ", t))
        rv.update(re.findall(r'reverb_type="(\w*)"', t))
        evn.update(re.findall(r'fmod_event_name="([^"]*)"', t))
check("6 locales (airport, docks, downtown, graveyard, powerplant, nem_training) carry 83 audio triggers and 408 audio swooshes; end_sequence and nem have no such file in resident.ark",
      (nt, ns) == (83, 408) and not any(os.path.exists(f"{OUT}/_unnamed/{hash_path(f'audio/locales/{lv}/{lv}_audio_reverb.xml'):08x}.txt") for lv in ("end", "nem", "end_sequence", "frontend")), f"{nt} {ns}")
check("trigger reverb types: HALL 36, OVERHEAD 33, LARGE_TANK 4, UnderBridge 3, none 3, LARGE_HALL 2, SMALL_TANK 2; swoosh events: 7 distinct names, OVERHEAD_LIGHT 154",
      dict(rv) == {"HALL": 36, "OVERHEAD": 33, "LARGE_TANK": 4, "": 3, "UnderBridge": 3, "LARGE_HALL": 2, "SMALL_TANK": 2} and len(evn) == 7 and evn["Swooshes/Swooshes/OVERHEAD_LIGHT"] == 154, str(dict(rv)))

# --- 8. The recorded command stream ---------------------------------------------------------------------------------------
rec = open(AUDIO + "/replay/audio_commands_recording.bin", "rb").read()
i, tags, ids, tm = 0, collections.Counter(), collections.Counter(), []
while i < len(rec):
    tg = rec[i:i + 4]
    v = struct.unpack_from(">I", rec, i + 4)[0]
    i += 8
    tags[tg] += 1
    if tg == b"cmd ":
        ids[struct.unpack_from(">I", rec, i)[0]] += 1
        i += v
    elif tg == b"time":
        tm.append(v)
check("replay/audio_commands_recording.bin (37 184 384 bytes): big-endian chunks vers=3, type=0, 7 838 'time', 121 823 'cmd ' (payload = id + arguments); it parses to the last byte",
      i == len(rec) and tags == collections.Counter({b"cmd ": 121823, b"time": 7838, b"vers": 1, b"type": 1}) and rec[:8] == b"vers\0\0\0\3" and tm == sorted(tm), str(tags))
check("recorded command ids: 28 distinct values, all < 52; ids 31, 32 and 33 (9, 3507, 145 occurrences) land on the stubbed handlers; ids 7 and 28 never occur",
      len(ids) == 28 and max(ids) == 50 and (ids[31], ids[32], ids[33]) == (9, 3507, 145) and ids[7] == 0 and ids[28] == 0, str(sorted(ids.items())))
check("no string of the exe names the recording or the Submission tree (ascii and utf-16: audio_commands, commands_recording, Audio/Submission)",
      all(s not in exe.lower() for s in (b"audio_commands", b"commands_recording", b"audio/submission", "audio_commands".encode("utf-16-le"), "submission".encode("utf-16-le"))), "")
done()
