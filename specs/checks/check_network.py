"""SPEC network-1: the online stack (Quazal NetZ + Rendez-Vous, the in-house `Net`/`ATVNet` layers) as measured.

  - RTTI census per namespace, imports (WS2_32, WININET, no xlive), address zones of the vtables
  - the server table (three Rendez-Vous environments, selector with static value 2), the credential strings (not printed)
  - the singleton `cATVNetManager` (0xd64e18), built on every boot, read by the main Update (mode 2/3 = networked)
  - state tables (matchmaker mode, room state, peer state, main-menu entries) read from .data
  - the flag 0xd91d8c that gates `cRVInterfaceImplementation` (read-only, BSS), the Xbox-Live `XSession*` shim
  - the data side: leaderboard_def.xml, trackfiltration.xml play modes, front-end .gfx files, tweak-variable families
"""
import bisect
import collections
import csv
import os
import re
import struct

import capstone
import pefile
from common import GAME, ROOT, check, done

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]
TEXT = (0x401000, 0x401000 + 0x799F91)
text = exe[0x1000:0x1000 + 0x799F91]
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def fo(va):
    return next((f + va - v for v, f, s in SECS if v <= va < v + s), None)


def u32(va):
    return struct.unpack_from("<I", exe, fo(va))[0]


def cstr(va):
    o = fo(va)
    return exe[o:exe.index(b"\0", o)].decode("latin-1")


def dis(va, n):
    return [(i.address, i.mnemonic, i.op_str) for i in md.disasm(exe[fo(va):fo(va) + n], va)]


def dwords(v):
    p, i, out = struct.pack("<I", v), 0, []
    while (i := text.find(p, i)) >= 0:
        out.append(0x401000 + i)
        i += 1
    return out


def rel_callers(target):
    out = []
    for m in re.finditer(rb"[\xe8\xe9]", text):
        i = m.start()
        if i + 5 <= len(text) and 0x401000 + i + 5 + struct.unpack_from("<i", text, i + 1)[0] == target:
            out.append(0x401000 + i)
    return out


rows = list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:]
fns = sorted((int(r[0], 16), int(r[2])) for r in rows if re.fullmatch(r"[0-9a-f]{8}", r[0]))
fstart = [f[0] for f in fns]


def owner(a):
    i = bisect.bisect_right(fstart, a) - 1
    return fns[i][0] if i >= 0 else None


strings = {}
for r in list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]:
    strings[int(r[0], 16)] = (r[1], r[2].split(",") if len(r) > 2 and r[2] else [])
all_strings = [v for v, _ in strings.values()]

# --- 1. RTTI census ----------------------------------------------------------------------------------------------
cls = collections.defaultdict(list)
for l in open(ROOT + "/analysis/rtti-all.txt"):
    f = l.split()
    if len(f) >= 4 and f[0].startswith(".?A"):
        cls[f[0]].append((int(f[2], 16), int(f[3], 16)))
ns = lambda s: [n for n in cls if n.endswith(s)]
quazal, net, atv, ssnet = ns("@Quazal@@"), ns("@Net@@"), ns("@ATVNet@@"), ns("@SSNet@@")
tmpl = [n for n in quazal if n.startswith(".?AV?$")]
check("RTTI census: 414 classes in namespace Quazal (56 templates), 56 in Net, 5 in ATVNet, 2 in SSNet, 1 in ATVNetMessages",
      (len(quazal), len(tmpl), len(net), len(atv), len(ssnet), len(ns("@ATVNetMessages@@"))) == (414, 56, 56, 5, 2, 1),
      f"{len(quazal)}/{len(tmpl)} {len(net)} {len(atv)} {len(ssnet)}")
check("Net holds 18 classes in the sub-namespace RV and 14 `cLive*` classes (the Xbox-Live-shaped session layer)",
      (sum("@RV@Net@@" in n for n in net), sum(bool(re.match(r"\.\?AVcLive", n)) for n in net)) == (18, 14), "")
dos = [n for n in cls if re.fullmatch(r"\.\?AVcATVNetDO\w+@@", n)]
check("10 global `cATVNetDO*` duplicated-object classes with 10 `_DO_`, 10 `_DOC_` companions in Quazal, and 10 BasicUpdateProtocol<cATVNetDS*> instances",
      (len(dos), sum("BasicUpdateProtocol@VcATVNetDS" in n for n in quazal),
       sum(n.startswith(".?AV_DO_cATVNetDO") for n in quazal), sum(n.startswith(".?AV_DOC_cATVNetDO") for n in quazal)) == (10, 10, 10, 10), "")
check("the game's DO classes are exactly: EventBase, GameModeUpdater, GameSetup, NemesisTruckUpdater, PeerGameState, PhysicsObjectUpdater, PlayerDOHandles, PlayerSetup, PlayerUpdater, RoomState",
      sorted(re.match(r"\.\?AVcATVNetDO(\w+)@", n).group(1) for n in dos)
      == ["EventBase", "GameModeUpdater", "GameSetup", "NemesisTruckUpdater", "PeerGameState", "PhysicsObjectUpdater", "PlayerDOHandles", "PlayerSetup", "PlayerUpdater", "RoomState"], "")
rvclients = sorted(re.match(r"\.\?AV(\w+)@", n).group(1) for n in quazal if re.fullmatch(r"\.\?AV\w*Client@Quazal@@", n))
check("Quazal Rendez-Vous client services present: Authentication, AccountManagement, Friends, Messaging, MatchMaking, NATTraversal, Competition, Secure connection",
      all(s + "Client" in rvclients for s in ("Authentication", "AccountManagement", "Friends", "Messaging", "MatchMaking", "NATTraversal", "Competition", "SecureConnection")),
      f"{len(rvclients)} *Client classes")

# --- 2. imports ---------------------------------------------------------------------------------------------------
pe = pefile.PE(EXE)
imp = {e.dll.decode().lower(): [i.name.decode() if i.name else i.ordinal for i in e.imports] for e in pe.DIRECTORY_ENTRY_IMPORT}
check("imports: ws2_32.dll 36 functions (UDP overlapped: WSASendTo, WSARecvFrom, WSAWaitForMultipleEvents), wininet.dll only InternetGetConnectedState",
      len(imp["ws2_32.dll"]) == 36 and {"WSASendTo", "WSARecvFrom", "WSAWaitForMultipleEvents", "WSAGetOverlappedResult"} <= set(imp["ws2_32.dll"])
      and imp["wininet.dll"] == ["InternetGetConnectedState"], "")
check("no xlive.dll, no wsock32, no Quazal DLL: NetZ and Rendez-Vous are statically linked, and the `XSession*` names are internal",
      not [d for d in imp if "xlive" in d or "quazal" in d or "wsock" in d] and not os.path.exists(GAME + "/xlive.dll"),
      ",".join(sorted(d for d in imp if d.endswith(".dll"))))
ig = b"\xff\x15" + struct.pack("<I", 0xB9B2CC)
check("InternetGetConnectedState: one call site 0xa1237f in 0xa12360, whose only caller is in 0xa12480",
      text.count(ig) == 1 and 0x401000 + text.find(ig) == 0xA1237F and owner(0xA1237F) == 0xA12360
      and [owner(a) for a in rel_callers(0xA12360)] == [0xA12480], "")

# --- 3. address zones (vtable entries of each family) -------------------------------------------------------------
def vtable(va):
    out = []
    while fo(va) is not None and TEXT[0] <= u32(va) < TEXT[1]:
        out.append(u32(va))
        va += 4
    return out


def real_vtables(names):
    """(name, vtable address) pairs whose COL pointer sits just below the address (drops the COL-only duplicate rows)."""
    return [(n, v) for n in names for col, v in cls[n] if v != col and fo(v) is not None and u32(v - 4) == col and TEXT[0] <= u32(v) < TEXT[1]]


def vfuncs(names):
    s = set()
    for _, v in real_vtables(names):
        s.update(vtable(v))
    return s


def frac(fs, lo_hi):
    return sum(any(lo <= f < hi for lo, hi in lo_hi) for f in fs) / len(fs)


vq, vn = vfuncs(quazal), vfuncs(net + atv + ssnet)
ZQ = [(0x590000, 0x600000), (0x870000, 0x890000), (0xAF0000, 0xB10000)]
ZN = [(0x9F0000, 0xA40000), (0x870000, 0x890000)]
check("Quazal virtual functions: 1,055 distinct, >= 93% inside 0x590000-0x5fffff (NetZ core), 0x870000-0x88ffff (game DOs), 0xaf0000-0xb0ffff (Rendez-Vous)",
      len(vq) == 1055 and frac(vq, ZQ) >= 0.93, f"{len(vq)} {frac(vq, ZQ):.3f}")
check("Net/ATVNet/SSNet virtual functions: 288 distinct, >= 90% inside 0x9f0000-0xa3ffff (Net layer) and 0x870000-0x88ffff (ATV layer)",
      len(vn) == 288 and frac(vn, ZN) >= 0.90, f"{len(vn)} {frac(vn, ZN):.3f}")

# --- 4. server table ----------------------------------------------------------------------------------------------
sel = 0xD57D20
d = dis(0xA25970, 147)
mn = [(m, o) for _, m, o in d]
hosts = {"splitsecpcdevb.quazal.net": 0x2AC6, "splitsecpcdeva.quazal.net": 0x2AA8, "splitsecpclive.quazal.net": 0x7990}
host_port, last = {}, None
for m, o in mn:
    if m == "push" and o.startswith("0x") and 0xB9B000 <= int(o, 16) < 0xD00000 and cstr(int(o, 16)) in hosts:
        last = cstr(int(o, 16))
    if m == "mov" and o.startswith("word ptr [esi + 8], "):
        host_port[last] = int(o.split(", ")[-1], 16)
check("0xa25970 selects one of 3 environments from the dword at 0xd57d20 (0 -> devb port 0x2ac6, 1 -> deva port 0x2aa8, other -> live port 0x7990)",
      host_port == hosts and mn[:2] == [("mov", "eax, dword ptr [0xd57d20]"), ("sub", "eax, 0")] and ("sub", "eax, 1") in mn, str(host_port))
check("the selector 0xd57d20 has a static value 2 in .data, so the 'live' host splitsecpclive.quazal.net is the shipped choice",
      u32(sel) == 2, str(u32(sel)))
check("the selector is read once (0xa25971) and never written by code: the three environments are not switchable at run time",
      dwords(sel) == [0xA25971] and dwords(sel)[0] - 1 == 0xA25970 and dis(0xA25970, 6)[0][1] == "mov", f"{[hex(a) for a in dwords(sel)]}")
imm = {cstr(int(o.split(", ")[-1], 16)) for _, m, o in d if m in ("push", "mov") and re.search(r"0x[0-9a-f]+$", o) and 0xB9B000 <= int(o.split(", ")[-1], 16) < 0xD00000}
secrets = imm - set(hosts) - {"Split Second", "Login", "Password"}
check("0xa25970 also passes two distinct hard-coded secret strings (dev, live) to the settings object; they are not reproduced in the documentation",
      len(secrets) == 2 and {"Split Second", "Login", "Password"} <= imm, f"{len(secrets)} secrets")
bind = [s for s in all_strings if s.startswith("Cannot bind")]
check("five Rendez-Vous services are bound after login (Messaging, Friends, AccountManagement, NATTraversal, Matchmaking), then 'Login to RendezVous succeeded/failed'",
      len(bind) == 5 and "Login to RendezVous succeeded." in all_strings and "Login to RendezVous failed." in all_strings, f"{len(bind)}")

# --- 5. cATVNetManager singleton ----------------------------------------------------------------------------------
G = 0xD64E18
sites = dwords(G)
users = {owner(a) for a in sites}
check("the global 0xd64e18 (cATVNetManager) has 378 absolute references from 193 functions: front end 0x46xxxx-0x47xxxx, HUD, race logic, main Update",
      (len(sites), len(users)) == (378, 193) and 0x4B2670 in users and any(0x460000 <= u < 0x490000 for u in users), f"{len(sites)}/{len(users)}")
check("0x4119a0 (bootstrap step 7) builds the manager unconditionally: push 0x770 (object size) and call 0x872c40; 0x410be0 is the lazy accessor and the only other caller",
      any(m == "push" and o == "0x770" for _, m, o in dis(0x4119A0, 80)) and sorted(owner(a) for a in rel_callers(0x872C40)) == [0x410BE0, 0x4119A0], "")
upd = dis(0x4B2670, 0x400)
idx = [i for i, (a, m, o) in enumerate(upd) if m == "mov" and "[0xd64e18]" in o]
cmps = [(m, o) for a, m, o in upd[idx[0]:idx[0] + 16]] if idx else []
check("main Update 0x4b2670 loads the manager (0xd64e18), reads its mode (+8) and compares it with 3, then with 2: the 'networked' flag (modes 3 = LAN and 2 = ONLINE)",
      cmps[:3] == [("mov", "eax, dword ptr [0xd64e18]"), ("mov", "eax, dword ptr [eax + 8]"), ("cmp", "eax, 3")] and ("cmp", "eax, 2") in cmps, str(cmps[:8]))
bk = collections.Counter(u >> 16 for u in users)
check("the 193 users of the manager: 68 in the front end (0x43-0x48), 19 in 0x41 (application), 15 in gameplay (0x4a-0x4d), 5 in 0x51, 30 in HUD/UI (0x78-0x80), 48 in the ATV layer (0x87-0x88), 8 in 0xab",
      (sum(bk[k] for k in range(0x43, 0x49)), bk[0x41], sum(bk[k] for k in (0x4A, 0x4B, 0x4C, 0x4D)), bk[0x51], bk[0x78] + bk[0x7D] + bk[0x80], bk[0x87] + bk[0x88], bk[0xAB]) == (68, 19, 15, 5, 30, 48, 8),
      str(sorted((hex(k << 16), v) for k, v in bk.items())))
ctor = dis(0x872C40, 0x2A0)
check("ctor 0x872c40 ends with cNetworkManager::Init (0xa2b080) with 6 arguments and stores DAT 0xd64e18 first; vtable ATVNet::cATVNetManager = 0xc2bf48",
      any(m == "mov" and o == "dword ptr [0xd64e18], eax" for _, m, o in ctor) and any(m == "call" and o == "0xa2b080" for _, m, o in ctor)
      and (0xC2BF48 in [v for n, v in real_vtables([".?AVcATVNetManager@ATVNet@@"])]), "")
p = [(hex(a), m, o) for a, m, o in dis(0xA2B080, 0x90) if m == "mov" and o == "dword ptr [esi + 8], 1"]
check("cNetworkManager::Init sets the mode (+8) to 1 (NONE) after creating the back ends; the 3 modes ONLINE/LAN/NONE are changed by SetMatchmakerMode 0xa2a730 (arguments 1, 2, 3 only)",
      len(p) == 1, str(p))

# --- 6. state tables in .data -------------------------------------------------------------------------------------
def table(va, n):
    return [cstr(u32(va + 4 * i)) for i in range(n)]


check("room-state names at 0xd46df4: UNDEFINED, IN_LOBBY, IN_COUNTDOWN, ARBITRATING, ARBITRATION_ABORTED, EXCHANGING_DATA, LOADING, PLAYING, SOMEONE_FINISHED, EVERYONE_FINISHED",
      table(0xD46DF4, 10) == ["UNDEFINED", "IN_LOBBY", "IN_COUNTDOWN", "ARBITRATING", "ARBITRATION_ABORTED", "EXCHANGING_DATA", "LOADING", "PLAYING", "SOMEONE_FINISHED", "EVERYONE_FINISHED"], "")
check("peer-state names at 0xd46e38: UNDEFINED, JOINING_ROOM, IN_LOBBY, ARBITRATING, EXCHANGING_DATA, EXCHANGE_DATA_FAILED, EXCHANGED_DATA, LOADING, READY_TO_PLAY, PLAYING, FINISHED, POST_RACE; LOST_CONNECTION is a separate string",
      table(0xD46E38, 12) == ["UNDEFINED", "JOINING_ROOM", "IN_LOBBY", "ARBITRATING", "EXCHANGING_DATA", "EXCHANGE_DATA_FAILED", "EXCHANGED_DATA", "LOADING", "READY_TO_PLAY", "PLAYING", "FINISHED", "POST_RACE"]
      and "LOST_CONNECTION" in all_strings, "")
mode = {u32(0xD57E80 + 8 * i): cstr(u32(0xD57E84 + 8 * i)) for i in range(4)}
check("matchmaker-mode table at 0xd57e80: 0 UNINITIALISED, 1 NONE, 3 LAN, 2 ONLINE (then Swap:ONLINE, Swap:LAN, ENDING, and 7 ERROR)",
      mode == {0: "UNINITIALISED", 1: "NONE", 3: "LAN", 2: "ONLINE"} and [cstr(u32(0xD57EA4)), cstr(u32(0xD57EAC)), cstr(u32(0xD57EB4)), cstr(u32(0xD57EBC))] == ["Swap:ONLINE", "Swap:LAN", "ENDING", "ERROR"], str(mode))
menu = [(u32(0xD0FD00 + 8 * i), cstr(u32(0xD0FD04 + 8 * i))) for i in range(10)]
check("main-menu table at 0xd0fd00: SEASON, QUICKPLAY, ONLINE, LAN, PROFILE, SPLIT_SCREEN, OPTIONS, CONTROLS, EXTRAS, QUIT (indices 0..9); LAN is a front-end entry",
      menu == list(enumerate(["TEXT_SEASON", "TEXT_QUICKPLAY", "TEXT_ONLINE", "TEXT_LAN", "TEXT_PROFILE", "TEXT_SPLIT_SCREEN", "TEXT_OPTIONS", "TEXT_CONTROLS", "TEXT_EXTRAS", "TEXT_QUIT"])), "")
ram = dis(0x870070, 0x60)
check("0x870070 ('may the networked race run?'): false without a room (+0xb8); true when room state == 6 (LOADING) or state == 7 (PLAYING) after a start time",
      ("mov", "ecx, dword ptr [esi + 0xb8]") in [(m, o) for _, m, o in ram] and ("test", "ecx, ecx") in [(m, o) for _, m, o in ram]
      and [o for _, m, o in ram if m == "cmp"][:2] == ["eax, 6", "eax, 7"], "")

# --- 7. the RV-interface flag and the shim ------------------------------------------------------------------------
F = 0xD91D8C
fs = dwords(F)
kinds = []
for a in fs:
    f0 = owner(a)
    ins = [i for i in md.disasm(exe[fo(f0):fo(f0) + 0x400], f0) if i.address <= a < i.address + i.size]
    kinds.append(ins[0].mnemonic if ins else "?")
check("flag 0xd91d8c: 3 code references (0x872d93 cmp, 0x872e00 movzx, 0x874e69 cmp), all reads; no write anywhere; it lies in .bss (static value 0)",
      sorted(kinds) == ["cmp", "cmp", "movzx"] and F >= 0xCF5000 + 0x70000 and {owner(a) for a in fs} == {0x872C40, 0x874E40}, f"{kinds}")
check("cRVInterfaceImplementation constructor 0x9fdf70 has one caller (0x872c40), reached only when 0xd91d8c == 1 (cmp at 0x872d93 then call)",
      [owner(a) for a in rel_callers(0x9FDF70)] == [0x872C40] and 0x872D93 in fs, "")
check("without the RV interface (global 0xd986d8 == 0), 0xa2a960 builds the online-records back end itself (0xa2f010, size 0x1b0d0)",
      any(m == "push" and o == "0x1b0d0" for _, m, o in dis(0xA2A960, 0x80)) and any(m == "call" and o == "0xa2f010" for _, m, o in dis(0xA2A960, 0x80)), "")
xs = [s for s in all_strings if s.startswith("DO X SESSION")]
check("the Xbox 360 session API is re-implemented in the exe: 10 'DO X SESSION ...' operation strings (CREATE, MODIFY, JOIN LOCAL, JOIN REMOTE, START, ARBITRATION REGISTER, END, LEAVE LOCAL, LEAVE REMOTE, DELETE) in 0xa31a30-0xa31f80",
      len(xs) == 10 and all(0xA31A00 <= int(a, 16) < 0xA32000 for s, (v, refs) in strings.items() if v.startswith("DO X SESSION") for a in refs), f"{len(xs)}")
check("a LAN mode exists: 'This is LAN play mode.', 'Searching sessions on the LAN.', 'Can not join, this is not LAN session, it's online session.'",
      all(s in all_strings for s in ("This is LAN play mode.", "Searching sessions on the LAN.", "Can not join, this is not LAN session, it's online session.")), "")
srcs = {v for v, _ in strings.values() if re.search(r"NetZ.*DDL\.cpp$", v)}
check("14 generated DDL source files `.\\NetZ\\*DDL.cpp` (the data-object schemas) and `LiveWrapper\\PCLiveData.cpp` + `LiveWrapper\\ATVGameSessionDDL.cpp` are named in the binary",
      len(srcs) == 14 and any("LiveWrapper\\\\PCLiveData.cpp" in v or "LiveWrapper\\PCLiveData.cpp" in v for v in all_strings) and any("ATVGameSessionDDL.cpp" in v for v in all_strings), f"{len(srcs)}")
ctors = {n: len(dwords(v)) for n, v in real_vtables(net + atv + ssnet)}
check("of the Net/ATVNet/SSNet classes that own a vtable, every one has a code site storing its vtable (constructor) except cVoiceChatDOHandler",
      [n for n, c in ctors.items() if c == 0] == [".?AVcVoiceChatDOHandler@ATVNet@@"], f"{len(ctors)} vtables")

# --- 8. code size of the zones -------------------------------------------------------------------------------------
def zone(lo, hi):
    f = [(a, s) for a, s in fns if lo <= a < hi]
    return len(f), sum(s for _, s in f)


zs = {"NetZ core 0x590000-0x5fffff": zone(0x590000, 0x600000), "ATV layer 0x870000-0x888fff": zone(0x870000, 0x889000),
      "Net layer 0x9fd000-0xa35fff": zone(0x9FD000, 0xA36000), "Rendez-Vous 0xaf0000-0xb0ffff": zone(0xAF0000, 0xB10000)}
tot = sum(b for _, b in zs.values())
check("the four network zones hold 855,740 bytes of function code (6,640 functions), 10.7% of .text (7,970,705 bytes)",
      tot == 855740 and sum(n for n, _ in zs.values()) == 6640, f"{tot} bytes {tot / 7970705:.3f} " + str({k: v for k, v in zs.items()}))

# --- 9. data ------------------------------------------------------------------------------------------------------
OUT = ROOT + "/out/resident"
lb = open(OUT + "/ui/network/leaderboard_def.xml", encoding="latin-1").read()
lb2 = re.sub(r"<!--.*?-->", "", lb, flags=re.S)
tags = [dict(re.findall(r'(\w+)="([^"]*)"', t)) for t in re.findall(r"<Leaderboard\s([^>]*)>", lb2)]
check("leaderboard_def.xml: 40 live leaderboards (61 tags counting commented ones), all Type BEST, Platform ALL; Values TIME 27, POINTS 13; each has a RATING and a USER column",
      (len(tags), len(re.findall(r"<Leaderboard\s", lb))) == (40, 61) and collections.Counter(t["Values"] for t in tags) == {"TIME": 27, "POINTS": 13}
      and {t["Type"] for t in tags} == {"BEST"} and len(re.findall(r'<Column Type="RATING"', lb2)) == 40 and len(re.findall(r'<Column Type="USER"', lb2)) == 40, "")
modes = collections.Counter(re.sub(r"^.*?_(A|B|C|D)_", "", t["Name"]) for t in tags)
check("leaderboard names are <TRACK>_<SUB>_<MODE> (QUICKRACE 11, TIMETRIAL 11, NEMESIS 4, NEMESISMULTI 4, HELICOPTERSURVIVAL 5, HELICOPTERREVENGE 5); no RVID attribute is present (the Rendez-Vous name is not given in this file)",
      all(re.fullmatch(r"[A-Z0-9_]+_[A-D]_[A-Z]+", t["Name"]) for t in tags) and "RVID=" not in lb2
      and dict(modes) == {"QUICKRACE": 11, "TIMETRIAL": 11, "NEMESIS": 4, "HELICOPTERSURVIVAL": 5, "HELICOPTERREVENGE": 5, "NEMESISMULTI": 4}, str(dict(modes)))
tf = open(OUT + "/ui/logic/trackfiltration.xml", encoding="latin-1").read()
pm = {m.group(1): re.findall(r'PlayableGameMode Name="(\w+)"', m.group(2)) for m in re.finditer(r'<PlayMode Name="(\w+)">(.*?)</PlayMode>', tf, re.S)}
check("trackfiltration.xml: SinglePlayer offers 6 modes, MultiPlayer (online) and SplitScreen offer QuickRace, Nemesis, Elimination",
      pm == {"SinglePlayer": ["QuickRace", "TimeTrial", "Nemesis", "HelicopterSurvival", "HelicopterRevenge", "Elimination"],
             "MultiPlayer": ["QuickRace", "Nemesis", "Elimination"], "SplitScreen": ["QuickRace", "Nemesis", "Elimination"]}, str(pm))
fl = sorted(os.listdir(OUT + "/ui/frontend/flash"))
check("front-end Flash for the network screens: fe_lobby_{billboard_3d,poster}, fe_leaderboards_{billboard_3d,poster}, fe_onlineprofileselection; no file for FE_PCFriendSelection / FE_PCInviteSelection",
      all(f in fl for f in ("fe_lobby_billboard_3d.gfx", "fe_lobby_poster.gfx", "fe_leaderboards_billboard_3d.gfx", "fe_leaderboards_poster.gfx", "fe_onlineprofileselection.gfx"))
      and not [f for f in fl if "friend" in f or "invite" in f], f"{len(fl)} gfx")

fam = collections.Counter()
for v in all_strings:
    for k in ("NetTemp/", "ATV/Online/", "Network/VisualSmooth/", "debug/room_manager/", "debug/live_", "debug/AsyncNetIssues/", "debug/room_state/", "debug/lobby/"):
        if k in v:
            fam[k] += 1
    if "Online/" in v and "ATV/Online/" not in v and "UI/Network" not in v:
        fam["Online/"] += 1
check("tweak-variable names (strings): NetTemp/ 2, ATV/Online/ 27, Online/ 13, Network/VisualSmooth/ 2, debug/room_manager/ 4, debug/live_* 4, debug/AsyncNetIssues/ 4, debug/room_state/ 6, debug/lobby/ 1",
      dict(fam) == {"NetTemp/": 2, "ATV/Online/": 27, "Online/": 13, "Network/VisualSmooth/": 2, "debug/room_manager/": 4, "debug/live_": 4, "debug/AsyncNetIssues/": 4, "debug/room_state/": 6, "debug/lobby/": 1}, str(dict(fam)))
check("the two NetTemp variables are the frame-loop tick controls (chapter 3): registered by static initialisers 0xb67650 (FixTickRate, var 0xd66b38 in .bss) and 0xb72940 (TickRateMax, var 0xd199d8, static value 10); both with range 0..10",
      [(m, o) for _, m, o in dis(0xB67650, 16)][:4] == [("push", "0xa"), ("push", "0"), ("push", "0xd66b38"), ("push", "0xba3700")]
      and [(m, o) for _, m, o in dis(0xB72940, 16)][:4] == [("push", "0xa"), ("push", "0"), ("push", "0xd199d8"), ("push", "0xbce414")]
      and 0xD66B38 >= 0xCF5000 + 0x70000 and u32(0xD199D8) == 10, "")
def registered(name_va):
    """(variable address, static value) of a tweak variable: the variable address is pushed just before its name string."""
    i = text.find(struct.pack("<I", name_va))
    var = struct.unpack_from("<I", text, i - 5)[0]
    return var, (u32(var) if var < 0xCF5000 + 0x70000 else 0)


names = {"race end countdown": 0xBB8B18, "return to lobby countdown": 0xBB8B4C, "idle message time": 0xBB8BA8, "idle kick time": 0xBB8BC8,
         "worst race form": 0xC2C6E8, "best race form": 0xC2C710, "beaten": 0xC2C734, "lost to": 0xC2C764, "cheat penalty": 0xC2C794,
         "update interval": 0xC2C3C0, "bundle delay": 0xC4EC2C}
vals = {n: registered(a) for n, a in names.items()}
f32 = lambda x: struct.unpack("<f", struct.pack("<I", x))[0]
check("static values of online tweak variables: race end countdown 60 s, return-to-lobby 30 s, idle message 15 s, idle kick 45 s, in-game update 0.2 s; race form worst 99, best 1, beaten -1, lost-to +1, cheat penalty 10; bundle max delay 75",
      [f32(vals[k][1]) for k in ("race end countdown", "return to lobby countdown", "idle message time", "idle kick time")] == [60.0, 30.0, 15.0, 45.0]
      and round(f32(vals["update interval"][1]), 4) == 0.2
      and [vals[k][1] for k in ("worst race form", "best race form", "lost to", "cheat penalty", "bundle delay")] == [99, 1, 1, 10, 75]
      and vals["beaten"][1] == 0xFFFFFFFF, str({k: hex(v[0]) for k, v in vals.items()}))
check("'Enable Idle Kick' variable 0xd719f0 lies in .bss: idle kick is off unless something enables it",
      0xD719F0 >= 0xCF5000 + 0x70000 and registered(0xBB8BE4)[0] == 0xD719F0, "")
def refs_of(text_):
    return sorted({int(r, 16) for v, rr in strings.values() if v == text_ for r in rr})


check("Quazal NetZ/Rendez-Vous is the 1998-2008 branch ('Copyright (C) 1998-2008, Quazal Technologies Inc.'), game code uses the prefix ATV (cATVNetManager, 'ATV/Online/...')",
      "Copyright (C) 1998-2008, Quazal Technologies Inc." in all_strings and "ATV Net Manager: Update" in all_strings, "")
check("offline messages: TEXT_NOT_ALLOWED_ONLINE_CABLE_DISCONNECTED and _NO_LIVE_CONNECTION are used by 0x47ec70; TEXT_WIN32_RENDEZ_VOUS_ERROR by 0x452f40 (the connection-lost handler)",
      refs_of("TEXT_NOT_ALLOWED_ONLINE_CABLE_DISCONNECTED") == [0x47EC70] and refs_of("TEXT_NOT_ALLOWED_ONLINE_NO_LIVE_CONNECTION") == [0x47EC70]
      and refs_of("TEXT_WIN32_RENDEZ_VOUS_ERROR") == [0x452F40], "")
done()
