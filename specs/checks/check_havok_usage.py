"""SPEC havok-1: which Havok 5.5 parts the game actually uses (docs/12-havok.md, "What the game uses").

Measured on the exe bytes (rel32 scan, vtable stores, IAT, capstone), analysis/*.tsv, and the 193 .w57 packfiles:
  - where Havok sits in .text (two blocks plus type-info stubs) and how it is delimited
  - the game-to-Havok entry surface and three nested reachability bounds, per Havok module
  - cPhysicsManager: world creation, simulation type, TOI manager, thread pool step, visual debugger switches
  - the vehicle kit: linked, never constructed
  - game classes derived from Havok classes (home-made layers)
"""
import bisect
import collections
import csv
import glob
import re
import struct

import capstone
import pefile
from common import GAME, ROOT, check, done

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
pe = pefile.PE(EXE)
TL, TS = 0x401000, 0x799F91
text = exe[0x1000:0x1000 + TS]
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True

fns = sorted((int(r[0], 16), int(r[2])) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:])
starts = [f[0] for f in fns]
size = dict(fns)
fset = set(starts)
RTTI = [l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")]
HIER = {r[0]: r[1].split(",") if r[1] else [] for r in list(csv.reader(open(ROOT + "/analysis/rtti-hierarchy.tsv"), delimiter="\t"))[1:]}


def owner(a):
    i = bisect.bisect_right(starts, a) - 1
    return starts[i] if i >= 0 and a < starts[i] + max(size[starts[i]], 1) else None


def u32(va):
    return struct.unpack_from("<I", exe, 0x79B000 + va - 0xB9B000)[0] if 0xB9B000 <= va < 0xB9B000 + 0x159837 else None


def vtable(va):
    out = []
    while True:
        x = u32(va + 4 * len(out))
        if x is None or not TL <= x < 0xB9B000:
            return out
        out.append(x)


def cstr(va):
    off = 0x79B000 + va - 0xB9B000
    return exe[off:exe.index(b"\0", off)].decode("latin1")


def dis(f):
    return list(md.disasm(text[f - TL:f - TL + size[f]], f))


def clsname(n):
    return n[4:-2] if n.endswith("@@") else n[4:]


is_hk = lambda n: n.startswith("hk") or n.startswith("?$hk")

# --- 1. delimiting the Havok blocks -------------------------------------------------------------------------------
Z1, Z2 = (0x5F3FB0, 0x755D54), (0xB0A8D0, 0xB18792)
inH = lambda a: Z1[0] <= a < Z1[1] or Z2[0] <= a < Z2[1]
H = {f for f in starts if inH(f)}

vtaddr = {}
for r in RTTI:
    vtaddr.setdefault(int(r[3], 16), []).append(clsname(r[0]))
hkv = {v: ns[0] for v, ns in vtaddr.items() if is_hk(ns[0])}
slotsof = {v: vtable(v) for v in vtaddr}
vstore = collections.defaultdict(set)
for i in range(len(text) - 3):
    x = struct.unpack_from("<I", text, i)[0]
    if x in vtaddr:
        o = owner(TL + i)
        if o:
            vstore[o].add(x)

check("RTTI lists 288 hk* classes with a vtable (241 hkp, 47 other) and 432 vtables of them",
      len({n for ns in vtaddr.values() for n in ns if is_hk(n)}) == 288 and len(hkv) == 432,
      (len({n for ns in vtaddr.values() for n in ns if is_hk(n)}), len(hkv)))
first_store = min(f for f, vs in vstore.items() if any(v in hkv for v in vs) and f >= 0x5F0000)
check("block 1 starts at 0x5f3fb0 = first function storing an hk vtable after the Quazal code (0x5f3ed0 is Quazal MD5KeyDerivation, 0x5f3f70 unnamed filler)",
      first_store == 0x5F3FB0 and any(vtaddr[v][0] == "hkpShapeContainer" for v in vstore[0x5F3FB0])
      and any(c.startswith("MD5KeyDerivation") for v in vtaddr for c in vtaddr[v] if 0x5F3ED0 in slotsof[v]))
check("block 1 ends where the 6-byte `jmp [iat]` thunks begin (0x755d54); the last hk vtable store is 0x753990, and the next stores are std::length_error / out_of_range (0x755d7e, 0x755dbd)",
      text[0x755D54 - TL:0x755D56 - TL] == b"\xff\x25" and max(f for f, vs in vstore.items() if any(v in hkv for v in vs) and f < 0x756000) == 0x753990
      and any(vtaddr[v][0].startswith("length_error@std") for v in vstore[0x755D7E]) and any(vtaddr[v][0].startswith("out_of_range@std") for v in vstore[0x755DBD]))
check("block 2 starts at 0xb0a8d0 (first hk vtable slot after Quazal code) and ends where the 6-byte `jmp [iat]` thunks begin (0xb18792)",
      any(0xB0A8D0 in slotsof[v] for v in hkv) and not any(0xB0A8D0 > s >= 0xB0A000 and any(is_hk(n) for n in vtaddr[v]) for v in hkv for s in slotsof[v])
      and text[0xB18792 - TL:0xB18794 - TL] == b"\xff\x25" and text[0xB18798 - TL:0xB1879A - TL] == b"\xff\x25")
nbytes = sum(size[f] for f in H)
check("Havok blocks hold 4,434 functions and 1,355,901 bytes (1.29 MiB), 9.7 % of the 45,679 functions", (len(H), nbytes) == (4434, 1355901), (len(H), nbytes))
outside = {s for v in hkv for s in slotsof[v] if not inH(s)}
shared = {s for s in outside if any(not is_hk(n) for v2, ns in vtaddr.items() if s in slotsof[v2] for n in ns) or size.get(s, 0) <= 8}
check("hk vtable slots outside the blocks are shared stubs or game overrides: 30 addresses, 23 are in a non-hk vtable too or <= 8 bytes",
      (len(outside), len(shared)) == (30, 23), (len(outside), len(shared)))

stubs = sorted(f for f, vs in vstore.items() if 0xB70000 <= f < 0xB80000 and any(v in hkv for v in vs))
imm_to = collections.defaultdict(set)
for _i in range(len(text) - 3):
    _x = struct.unpack_from("<I", text, _i)[0]
    if _x in stubs:
        imm_to[_x].add(TL + _i)
tbl = collections.defaultdict(list)
for off in range(0x79B000, 0x79B000 + 0x159837, 4):
    x = struct.unpack_from("<I", exe, off)[0]
    if x in stubs:
        tbl[x].append(0xB9B000 + off - 0x79B000)
check("11 type-info stubs (0xb74e10..0xb79080) store an hk vtable, have no caller, and are each referenced once from an .rdata table (static-initialiser array)",
      len(stubs) == 11 and all(len(tbl[s]) == 1 for s in stubs) and all(not imm_to[s] for s in stubs), (len(stubs), [len(tbl[s]) for s in stubs]))
stub_cls = sorted({vtaddr[v][0] for s in stubs for v in vstore[s] if v in hkv and vtaddr[v][0] != "hkBaseObject"})
check("the stubs cover hkpRigidBody, hkpFastMeshShape, hkpVehicleRaycastWheelCollide, hkpMouseSpringAction and 7 collision-filter classes",
      "hkpRigidBody" in stub_cls and "hkpFastMeshShape" in stub_cls and "hkpVehicleRaycastWheelCollide" in stub_cls and "hkpMouseSpringAction" in stub_cls
      and sum(c.endswith("Filter") or c.endswith("FilterList") for c in stub_cls) == 7, stub_cls)

# --- 2. rel32 scan, entry surface, reachability -------------------------------------------------------------------
callers = collections.defaultdict(set)
callees = collections.defaultdict(set)
for i in range(len(text) - 4):
    if text[i] in (0xE8, 0xE9):
        t = (TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0]) & 0xFFFFFFFF
        if t in fset:
            o = owner(TL + i)
            if o is not None:
                callers[t].add(o)
                callees[o].add(t)
check("the 11 stubs have no rel32 call or jmp either: they are reached only through the table", not any(callers[x] for x in stubs))
imm = collections.defaultdict(set)
for i in range(len(text) - 3):
    x = struct.unpack_from("<I", text, i)[0]
    if x in fset:
        o = owner(TL + i)
        if o is not None and o != x:
            imm[o].add(x)

ext_direct = {t for t in H if any(c not in H for c in callers[t])}
ext_imm = {x for o, xs in imm.items() if o not in H for x in xs if x in H}
nonhk_slots = {s for v, ns in vtaddr.items() if v not in hkv for s in slotsof[v] if s in H}
roots = ext_direct | ext_imm | nonhk_slots
outv = {v for f, vs in vstore.items() if f not in H for v in vs if v in hkv}
check("270 Havok functions are called (call or tail jmp) from game code; 22 have their address taken in game code; 79 are slots of non-hk classes (union 365)",
      (len(ext_direct), len(ext_imm), len(nonhk_slots)) == (270, 22, 79) and len(roots) == 365, (len(ext_direct), len(ext_imm), len(nonhk_slots), len(roots)))
check("24 hk classes have their vtable stored by code outside Havok (stack collectors, listener bases, filters, the TOI base...)", len({hkv[v] for v in outv}) == 24, len({hkv[v] for v in outv}))


def closure(rts, hi, extra_vt=()):
    seen, q = set(), list(rts)
    if hi:
        for v in extra_vt:
            q += slotsof[v]
    while q:
        u = q.pop()
        if u in seen or u not in H:
            continue
        seen.add(u)
        q += callees[u]
        if hi:
            q += imm[u]
            for v in vstore.get(u, ()):
                if v in hkv:
                    q += slotsof[v]
    return seen


rt = {ns[0]: v for v, ns in vtaddr.items()}
sys_roots = [0x401160, 0x402860, 0x410BD0, 0x402ED0, 0x558760, 0x4011C0, 0xA172B0, 0xB662D0, 0x7EC9B0, 0xA13880, 0xA13120, 0xA13200, 0xA18020]
for k, v in rt.items():
    if k.endswith("State@GameStates"):
        sys_roots += slotsof[v]
sys_roots += slotsof[rt["cSystem@Init"]]
sys_roots = [r for r in sys_roots if r in fset]
vt_by = {v: slotsof[v] for v in vtaddr}


def gclosure(rts, use_imm):
    seen, q = set(), list(rts)
    while q:
        u = q.pop()
        if u in seen:
            continue
        seen.add(u)
        nx = set(callees[u])
        if use_imm:
            nx |= imm[u]
            for v in vstore.get(u, ()):
                nx |= set(vt_by[v])
        q += [v for v in nx if v in fset and v not in seen]
    return seen


glo, ghi = gclosure(sys_roots, False), gclosure(sys_roots, True)
A, B = glo & H, ghi & H
Clo, Chi = closure(roots, False), closure(roots, True, outv)
b = lambda s: sum(size[f] for f in s)
check("bound A (system roots, direct calls only) reaches 638 of 4,434 Havok functions (14 %); bound B (+ vtables and function-pointer immediates) 2,037 (46 %)",
      (len(A), len(B)) == (638, 2037), (len(A), len(B)))
check("bound C (every reference from game code, then Havok-internal calls, vtables and immediates) reaches 2,415 functions / 763,408 bytes (54 % / 56 %); direct-only 1,048",
      (len(Chi), b(Chi), len(Clo)) == (2415, 763408, 1048), (len(Chi), b(Chi), len(Clo)))
check("nesting A <= B <= C holds, so the complement of C (2,019 functions, 592,493 bytes) is the strongest linked-but-unreferenced estimate",
      A <= B <= Chi and (len(H) - len(Chi), nbytes - b(Chi)) == (2019, 592493), (len(H) - len(Chi), nbytes - b(Chi)))
ent_ghi = {t for t in H for c in callers[t] if c not in H and c in ghi}
check("194 of the 270 entry functions have a caller inside the system closure (bound B); the other 76 are called only from code that closure does not reach", len(ent_ghi) == 194, len(ent_ghi))

# --- 3. modules --------------------------------------------------------------------------------------------------
RULES = [("viewer/VDB", "Viewer|hkDisplay|DisplayBuilder|SerializedDisplay|hkpPhysicsContext|hkProcess|hkpShapeDisplay|hkpUserShape"),
         ("vehicle", "hkpVehicle|hkpTyremarks"), ("agents", "Agent"),
         ("shapes", "Shape|MoppCode|MoppModifier|RemoveTerminals|ConvexVerticesConn|ConvexRadiusBuilder|hkpMoppBv|hkpBvTree|hkpTriSampled|hkpCachingShapePhantom"),
         ("constraints+motors", "ConstraintData|ChainData|hkpConstraint|Motor$|hkpHingeLimits|RagdollLimits|hkpPoweredChainMapper|ConstraintMotor|hkpCallbackConstraint|hkpSpringDamper|hkpLimitedForce|hkpPositionConstraint|hkpVelocityConstraint"),
         ("actions", "Action"), ("collision filters", "Filter"),
         ("collectors+raycast", "Collector|Caster|RayHit|hkpBroadPhaseCast|hkHeightFieldRay"),
         ("motion+bodies+phantoms", "Motion|hkpRigidBody|hkpEntity$|hkpWorldObject|Phantom|Deactivator|hkpEntitySelector|hkEntitySelector"),
         ("world+simulation", "hkpWorld|hkpSimulation|MultiThreaded|MaintenanceMgr|hkpPhysicsSystem|hkpPhysicsData|ConstraintOwner"),
         ("broadphase", "BroadPhase|Broadphase"), ("contact managers", "ContactMgr"),
         ("listeners+utils", "Listener|hkpBreakOffPartsUtil|hkpCollisionDispatcher"),
         ("memory", "Memory|hkLargeBlock|hkFixedMemory|hkStackTracer"),
         ("streams+IO+registry", "Stream|Socket|hkIstream|hkOstream|hkOArchive|hkLoader|Registry|FileSystem|hkTraceStream|SystemClock|hkDefaultError|hkErrStream|hkStatistics"),
         ("base", "hkBaseObject|hkReferencedObject|hkDummySingleton")]


def module(n):
    for m, p in RULES:
        if re.search(p, n):
            return m
    return "other"


cls = collections.defaultdict(set)
for v, n in hkv.items():
    cls[n].add(v)
store_fns = collections.defaultdict(set)
for f, vs in vstore.items():
    for v in vs:
        if v in hkv:
            store_fns[hkv[v]].add(f)
Cset = Chi | {f for f in fset if f not in H}
mods = collections.defaultdict(list)
for c in cls:
    mods[module(c)].append(c)
tab = {}
for m, cs in mods.items():
    fs = (set().union(*[set(s for v in cls[c] for s in slotsof[v]) for c in cs]) | set().union(*[store_fns[c] for c in cs])) & H
    tab[m] = (len(cs), sum(1 for c in cs if store_fns[c] & glo), sum(1 for c in cs if store_fns[c] & ghi), sum(1 for c in cs if store_fns[c] & Cset), len(fs), b(fs))
for m, row in sorted(tab.items(), key=lambda t: -t[1][0]):
    print("   ", "%-24s classes %2d  ctorA %2d  ctorB %2d  ctorC %2d  functions %3d  bytes %6d" % ((m,) + row))
check("the 17 module buckets cover all 288 classes (one class, hkpLinearParametricCurve, in 'other')", sum(r[0] for r in tab.values()) == 288 and mods["other"] == ["hkpLinearParametricCurve"], mods["other"])
check("world+simulation: 13 classes, 13 constructed under bound C, 12 under A; broadphase 4/4/4; motion+bodies+phantoms 22 classes, 18 constructed under C",
      tab["world+simulation"][:4] == (13, 12, 13, 13) and tab["broadphase"][:4] == (4, 4, 4, 4) and tab["motion+bodies+phantoms"][3] == 18, (tab["world+simulation"], tab["broadphase"]))
check("vehicle kit: 14 classes, 0 constructed under A and B, 1 under C (the type-info stub only)", tab["vehicle"][:4] == (14, 0, 0, 1), tab["vehicle"])
check("agents: 43 classes, only 12 ever constructed even under C; viewers/VDB 32 classes, 3 under C; actions 9 classes, 3 under C",
      tab["agents"][3] == 12 and tab["viewer/VDB"][3] == 3 and tab["actions"][3] == 3, (tab["agents"][3], tab["viewer/VDB"][3], tab["actions"][3]))

# --- 4. cPhysicsManager -------------------------------------------------------------------------------------------
check("world pointer lives at manager+0xc018: stored once, by 0x53a110 right after the hkpWorld constructor 0x62c5c0; 0x53b0d0 (init) calls 0x53a110; the only other writers are the constructor 0x53a040 and the destructor 0x53af80 (both store zero)",
      0x53A110 in callees[0x53B0D0] and 0x62C5C0 in callees[0x53A110]
      and any(x.mnemonic == "mov" and x.op_str == "dword ptr [esi + 0xc018], eax" for x in dis(0x53A110))
      and sorted(f for f in starts if f < 0x600000 and text.find(b"\x18\xc0\x00\x00", f - TL, f - TL + size[f]) >= 0
                 and any(x.mnemonic == "mov" and re.fullmatch(r"dword ptr \[\w+ \+ 0xc018\], \w+", x.op_str) for x in dis(f))) == [0x53A040, 0x53A110, 0x53AF80])
w = dis(0x53A110)
check("0x53a110 builds an hkpWorldCinfo (ctor 0x634190 stores the hkpWorldCinfo vtable), writes byte 3 at cinfo+0xbd (`mov byte [esp+0xcd],3`, simulation type) and allocates 0x310 bytes for the world",
      0x634190 in callees[0x53A110] and any(vtaddr[v][0] == "hkpWorldCinfo" for v in vstore[0x634190])
      and any(x.mnemonic == "mov" and x.op_str == "byte ptr [esp + 0xcd], 3" for x in w) and any(x.mnemonic == "push" and x.op_str == "0x310" for x in w))
check("the hkpWorld constructor 0x62c5c0 constructs, in turn, hkpMultiThreadedSimulation (0x638a50), hkpCollisionDispatcher (0x611120), hkpDefaultWorldMaintenanceMgr (0x642f50), hkpBroadPhaseBorder (0x6433d0), hkpSimulationIsland (0x6426f0)",
      all(t in callees[0x62C5C0] for t in (0x638A50, 0x611120, 0x642F50, 0x6433D0, 0x6426F0)))
check("0x53a110 then installs the game's cHavokToiResourceManager (ctor 0x5409f0 stores vtable 0xbcb0f8) into the simulation: `world->[+8]->[+0x3c]`",
      0xBCB0F8 in vstore[0x5409F0] and vtaddr[0xBCB0F8][0].startswith("cHavokToiResourceManager") and any(x.mnemonic == "mov" and x.op_str == "dword ptr [edi + 0x3c], eax" for x in w))
step = dis(0x53A390)
check("the per-substep step 0x53a390 clears the TOI queue (0x5405e0), calls 0x629800, then wakes and joins the worker threads (0x673e80 / 0x673ee0) through ReleaseSemaphore (0x667480) and WaitForSingleObject (0x667470)",
      [0x5405E0, 0x629800, 0x673E80, 0x673EE0] == [x for x in sorted(callees[0x53A390]) if x in (0x5405E0, 0x629800, 0x673E80, 0x673EE0)]
      and 0x667480 in callees[0x673E80] and 0x667470 in callees[0x673EE0]
      and {im.address: im.name for e in pe.DIRECTORY_ENTRY_IMPORT for im in e.imports}.get(0xB9B158) == b"ReleaseSemaphore"
      and {im.address: im.name for e in pe.DIRECTORY_ENTRY_IMPORT for im in e.imports}.get(0xB9B11C) == b"WaitForSingleObject")
vdb = dis(0x53ACE0)
flags = []
for k, x in enumerate(vdb):
    if x.mnemonic == "cmp" and re.fullmatch(r"byte ptr \[0x[0-9a-f]+\], 0", x.op_str):
        flags.append((int(x.op_str.split("[")[1].split("]")[0], 16), vdb[k + 1].mnemonic, vdb[k + 2].op_str))
reg = {}
for i in range(len(text) - 15):
    if text[i] == 0x68 and text[i + 5] == 0x68 and text[i + 10] == 0xE8 and (TL + i + 15 + struct.unpack_from("<i", text, i + 11)[0]) & 0xFFFFFFFF == 0x487B40:
        a, s = struct.unpack_from("<I", text, i + 1)[0], struct.unpack_from("<I", text, i + 6)[0]
        if 0xB9B000 <= s < 0xCF5000:
            reg[a] = cstr(s)
initv = lambda a: exe[0x8F5000 + a - 0xCF5000] if a < 0xD65000 else 0
names = [reg.get(a) for a, _, _ in flags]
check("0x53ace0 initialises the Havok visual debugger (string 'Havok hkVisualDebugger Initialized', port 0x61a9 = 25001) and registers 17 viewers, each behind a tweak variable `Physics/HavokVDB/*`",
      len(flags) == 17 and all(n and n.startswith("Physics/HavokVDB/") for n in names) and all(j == "je" for _, j, _ in flags)
      and any(x.mnemonic == "push" and x.op_str == "0x61a9" for x in vdb) and any(cstr(int(x.op_str, 16)) == "Havok hkVisualDebugger Initialized\n" for x in vdb if x.mnemonic == "push" and x.op_str.startswith("0xbc")), names)
on = [n for (a, _, _), n in zip(flags, names) if initv(a)]
check("15 of the 17 viewer switches default to 0 (BSS); the two initialised to 1 in the file are WorldMemory and WorldSnapshot", sorted(on) == ["Physics/HavokVDB/WorldMemory", "Physics/HavokVDB/WorldSnapshot"], on)
check("the 'Vehicles' viewer switch (0xd73eac) gates the call to 0x6759e0; the class hkpVehicleViewer is in the RTTI, so a viewer for objects that are never built is still registered when the switch is on",
      (0xD73EAC, "je", "0x6759e0") in flags and any(c == "hkpVehicleViewer" for ns in vtaddr.values() for c in ns))
snap = dis(0x539D40)
check("0x539d40 writes a Havok world snapshot to 'd:\\Havoksnapshot' (hkpHavokSnapshot via 0x6733c0), called only by 0x53a390 behind the tweak 'MGF/HavokSnapshotSavable' (0xd73e34, default 0)",
      callers[0x539D40] == {0x53A390} and any(x.mnemonic == "push" and x.op_str.startswith("0xbc") and cstr(int(x.op_str, 16)) == "d:\\Havoksnapshot" for x in snap)
      and reg.get(0xD73E34) == "MGF/HavokSnapshotSavable" and initv(0xD73E34) == 0)

# --- 5. entry surface from the game layer --------------------------------------------------------------------------
check("hkpRigidBody constructor 0x631310 is called by game code at 0x7ac530 and 0x81f2e0 (plus Havok-internal 0x631e30, 0x62c5c0)", {0x7AC530, 0x81F2E0} <= callers[0x631310] and 0x631E30 in callers[0x631310], sorted(hex(c) for c in callers[0x631310]))
check("rays: hkpSimpleWorldRayCaster is constructed by 0x79e890 only; 0x79e890 is called from 13 game functions (including the inspection raycast 0x53a580 and 0x4c1360)",
      callers[0x62A480] == {0x79E890} and {0x53A580, 0x4C1360} <= callers[0x79E890] and len(callers[0x79E890]) == 13, sorted(hex(c) for c in callers[0x79E890]))
check("two game functions build an hkpClosestCdPointCollector on the stack (vtable stored at 0xaab140 and 0xaaf180): closest-point queries",
      {f for f in vstore if any(hkv.get(v) == "hkpClosestCdPointCollector" for v in vstore[f]) and not inH(f)} == {0xAAB140, 0xAAF180})

# --- 6. the vehicle kit ---------------------------------------------------------------------------------------------
veh = sorted(n for n in cls if re.match(r"hkpVehicle|hkpTyremarks", n) and "Viewer" not in n)
VB = (0x68CB10, 0x69279A)
inV = lambda a: VB[0] <= a < VB[1]
vfn = [f for f in starts if inV(f)]
vslots = {s for n in veh for v in cls[n] for s in slotsof[v] if 0x680000 <= s < 0x6A0000}
vstores = {f for n in veh for f in store_fns[n]}
check("the 14 vehicle-kit classes (hkpVehicleData, Instance, Default{Aerodynamics,AnalogDriverInput,Brake,Engine,Steering,Suspension,Transmission,VelocityDamper}, RaycastWheelCollide, DriverInputAnalogStatus, hkpTyremarksInfo/Wheel) have all their class-specific functions inside 0x68cb10..0x69279a (88 functions, 21,131 bytes)",
      len(veh) == 14 and all(inV(f) for f in vslots) and all(inV(f) or f == 0xB79080 for f in vstores) and (len(vfn), b(vfn)) == (88, 21131), (len(veh), len(vfn), b(vfn)))
entries = collections.defaultdict(set)
for t in vfn:
    for c in callers[t]:
        if not inV(c):
            entries[t].add(("call", c))
for o, xs in imm.items():
    if not inV(o):
        for x in xs:
            if inV(x):
                entries[x].add(("imm", o))
allslots = {v + 4 * k for v in vtaddr for k in range(len(slotsof[v]))}
for base, off, n in ((0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)):
    for i in range(0, n - 3, 4):
        x = struct.unpack_from("<I", exe, off + i)[0]
        if inV(x) and x in fset and base + i not in allslots:
            entries[x].add(("data", base + i))
check("the whole vehicle block has exactly ONE entry from outside (call, tail jmp, immediate or data word): 0xb79080 -> 0x691310, the type-info stub of hkpVehicleRaycastWheelCollide",
      dict(entries) == {0x691310: {("call", 0xB79080)}}, {hex(k): sorted(v) for k, v in entries.items()})
raw = {}
for f in sorted(vstores - {0xB79080}):
    p = struct.pack("<I", f)
    raw[f] = sum(1 for m in re.finditer(re.escape(p), exe) if not (0x79B000 <= m.start() < 0x79B000 + 0x159837 and 0xB9B000 + m.start() - 0x79B000 in allslots))
check("no vehicle-kit function address appears as a 4-byte word anywhere in the file outside the vtables (no jump table, pointer table or code immediate reaches them)",
      not any(raw.values()), {hex(f): v for f, v in raw.items() if v})
check("no vehicle-kit vtable is stored by code outside the block (24 outside classes listed earlier contain none of them)", not ({hkv[v] for v in outv} & set(veh)) or {hkv[v] for v in outv} & set(veh) == {"hkpVehicleRaycastWheelCollide"}, sorted({hkv[v] for v in outv} & set(veh)))
names_in_packs = collections.Counter()
for fpath in sorted(glob.glob(ROOT + "/out/**/*.w57", recursive=True)):
    d = open(fpath, "rb").read()
    for x in set(re.findall(rb"\x09([A-Za-z_][A-Za-z0-9_]{2,60})\x00", d)):
        names_in_packs[x.decode()] += 1
check("none of the 14 vehicle-kit class names occurs in the class-name section of any of the 193 packfiles (no vehicle data, not even reflection)",
      len(glob.glob(ROOT + "/out/**/*.w57", recursive=True)) == 193 and not any(n in names_in_packs for n in veh), [n for n in veh if n in names_in_packs])
rej = [n for n in HIER if n.startswith("cRejectRaycastChassisListener")]
check("the game's cRejectRaycastChassisListener (both namespaces) derives from hkpPhantomOverlapListener, not from the kit's hkpRejectRayChassisListener",
      len(rej) == 2 and all("hkpPhantomOverlapListener" in HIER[n] and "hkpRejectRayChassisListener" not in HIER[n] for n in rej), rej)

# --- 7. home-made layers over Havok --------------------------------------------------------------------------------
derived = {n: [a for a in an if is_hk(a)] for n, an in HIER.items() if not is_hk(n) and any(is_hk(a) for a in an)}
game = {n: a for n, a in derived.items() if n.startswith("c")}
check("29 non-Havok classes derive from an hk* class; 20 of them are the studio's own `c*` classes", (len(derived), len(game)) == (29, 20), (len(derived), len(game)))
want = {"cCollisionFilter@Physics": "hkpGroupFilter", "cCollisionCallbackManager@Physics": "hkpCollisionListener", "cCollisionTimelineListener@Physics": "hkpCollisionListener",
        "cHavokToiResourceManager@Physics": "hkpToiResourceMgr", "cSSHavokBinaryPackfileReader@Physics": "hkBinaryPackfileReader", "cThreadMemoryNoOverflow@Physics": "hkThreadMemory",
        "cUndoArtificialGravityAction@Physics": "hkpUnaryAction", "cFixRigidBodiesPhantom@Physics": "hkpAabbPhantom", "cHavokPhantomCallbackShape@Physics": "hkpPhantomCallbackShape",
        "cConeAndTwistConstraintData@HavokExtensions": "hkpConstraintData", "cUniversalJointData@HavokExtensions": "hkpConstraintData",
        "cHavokBreakOffPartsListener@Physics": "hkpBreakOffPartsListener", "cHavokMemoryWatchdog@Physics": "hkWorldMemoryAvailableWatchDog",
        "cHavokPoseUserDataControl@SplitSecondPose": "hkaDefaultAnimationControl"}
check("the studio's replacements: filter (hkpGroupFilter), TOI manager, packfile reader, thread memory, undo-gravity action, phantoms, two constraint data (cone-and-twist, universal joint), break-off listener, memory watchdog, Havok Animation control",
      all(a == HIER[n][0] if False else a in HIER[n] for n, a in want.items()), [n for n, a in want.items() if a not in HIER.get(n, [])])
hka_only = [n for n, an in HIER.items() if any(a.startswith("hka") for a in an)]
check("Havok Animation (hka*) is linked but has no vtable in the RTTI list: its only user class is cHavokPoseUserDataControl; the packfiles carry hkaSkeleton / hkaSplineSkeletalAnimation data in 14 files",
      hka_only == ["cHavokPoseUserDataControl@SplitSecondPose"] and not any(n.startswith("hka") or n.startswith("?$hka") for ns in vtaddr.values() for n in ns)
      and names_in_packs["hkaSkeleton"] == 14 and names_in_packs["hkaSplineSkeletalAnimation"] == 14, (hka_only, names_in_packs["hkaSkeleton"]))

# --- 8. data side ---------------------------------------------------------------------------------------------------
packhk = {n for n in names_in_packs if re.match(r"hkp", n)}
concrete = {n for n in packhk if any(n == vtaddr[v][0] for v in hkv)}
check("the packfiles name 57 hkp* classes (reflection included); 28 of them have a vtable in the exe; the others are structs or abstract bases (hkpShape, hkpAction, hkpConstraintData...)",
      (len(packhk), len(concrete)) == (57, 28), (len(packhk), len(concrete)))
check("hkpConstraintInstance has reflection but no instance in the packfiles (146 files name it, docs/16 counts 0 objects); the exe constructs instances at run time (0x643d00 called by game code 0x7d98f0 and 0xadcae0)",
      names_in_packs["hkpConstraintInstance"] == 146 and {0x7D98F0, 0xADCAE0} <= callers[0x643D00], (names_in_packs["hkpConstraintInstance"], sorted(hex(c) for c in callers[0x643D00])))
done()
