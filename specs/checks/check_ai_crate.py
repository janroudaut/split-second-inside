"""SPEC ai-2: the ss-ai crate matches the executable and the data it was derived from.

  - the generated structs (difficulty block, tweak globals, per-car variables) equal tools/ai/gen_ai_params.py output
  - the difficulty block: every variable of the five files maps to one offset (no overlap except the documented duplicate
    binding of +0xd4), loops and the constructor defaults are read from the registrar 0x522e20 / constructor 0x522990
  - the consumers read the block at the offsets the Rust code uses (0x527140, 0x527470, 0x5276b0, 0x518e10)
  - update order of the manager (0x5193f0, 0xabcb30, 0x518d60, 0x518e10), the event queue 0x519190, driver construction 0x519d00
  - the control chain 0x524ac0 -> 0x5243e0 / 0x524710 / 0x524870 (operands, constants, tweak defaults) and the record copy 0x7cd550
  - the crate forbids unsafe, has no I/O, passes its tests and builds for wasm32-unknown-unknown
"""
import os
import re
import struct
import subprocess
import sys
import tempfile
import time

from common import ROOT, check, done

TOOLS = ROOT + "/tools/ai"
sys.path.insert(0, ROOT + "/tools/cameras")
sys.path.insert(0, TOOLS)
import defaults
import gen_ai_params as gen_params
import layout
import params
from common_exe import EXE, cstr, f32, off, u32

CRATE = ROOT + "/ss/ss-ai"
R = ROOT + "/out/resident"
SIZES = {}
for line in open(ROOT + "/analysis/functions.tsv").read().splitlines()[1:]:
    p = line.split("\t")
    SIZES[int(p[0], 16)] = int(p[2])


def dis(a, size=None):
    size = size or SIZES[a]
    out = subprocess.run(["objdump", "-d", "-M", "intel", "--no-show-raw-insn", f"--start-address={a:#x}", f"--stop-address={a + size:#x}", EXE],
                         capture_output=True, text=True, check=True).stdout
    ins = []
    for line in out.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t(.*)", line)
        if m and m.group(2).strip():
            ins.append((int(m.group(1), 16), re.sub(r"\s+", " ", m.group(2).strip())))
    return ins


_cache = {}


def code(a):
    if a not in _cache:
        _cache[a] = dis(a)
    return _cache[a]


def calls(a):
    return [int(m.group(1), 16) for _, t in code(a) if (m := re.fullmatch(r"call 0x([0-9a-f]+)", t))]


def disps(a, reg):
    """displacements used with register `reg` in [reg+0x..] operands"""
    return {int(m.group(1), 16) for _, t in code(a) for m in re.finditer(rf"\[{reg}\+0x([0-9a-f]+)\]", t)}


def globals_read(a):
    return {int(m.group(1), 16) for _, t in code(a) for m in re.finditer(r"ds:0x([0-9a-f]+)", t)}


def where(a, pat):
    return [ad for ad, t in code(a) if re.search(pat, t)]


# ---- generated code ------------------------------------------------------------------------------------------------
r = subprocess.run([sys.executable, TOOLS + "/gen_ai_params.py", "--check"], capture_output=True, text=True)
check("difficulty_gen.rs, tweaks_gen.rs and percar_gen.rs equal the generator output", r.returncode == 0, r.stdout.strip())

# ---- difficulty block layout ---------------------------------------------------------------------------------------
rows = layout.entries()
by_off = {}
for n, o, c, a in rows:
    by_off.setdefault(o, []).append(n)
names = {n for n, o, c, a in rows}
FILES = ["001default", "002hardestppsc", "003hardest", "champ", "elimination"]
G = {f: params.parse(open(f"{R}/gamelogic/difficultymodifiers/{f}.params", encoding="latin1").read())[0]["groups"] for f in FILES}
flat = {f: [(g, k) for g, v in G[f].items() for k in v] for f in FILES}


def exe_name(k):
    k = k.replace("\\'", "'")
    k = re.sub(r"Player\s+\d+ ", "Player %2d ", k)
    return re.sub(r"in the \d+ leaderboard", "in the %i leaderboard", k)


bound = names | set(layout.LOOPS)
curve_parts = {"Speed multiplier_AbscissaMax", "Speed multiplier_OrdinateScale"}
unbound = {f: sorted({k for g, k in flat[f] if exe_name(k) not in bound and k not in gen_params.EXTRA_GLOBALS and k not in curve_parts})
           for f in FILES}
check("the registrar yields 58 named registrations at a known offset (the loop names are formats, bound by LOOPS)",
      len(rows) == 58 and all(o is not None for n, o, c, a in rows), len(rows))
check("001default, champ and elimination: all 82 variables are bound (55 registrar names, 24 loop slots, the curve parts, one global)",
      all(not unbound[f] and len(flat[f]) == 82 for f in ("001default", "champ", "elimination")), unbound["001default"])
check("the two hardest files have 76 variables, 13 of which no registration binds",
      all(len(flat[f]) == 76 and len(unbound[f]) == 13 for f in ("002hardestppsc", "003hardest")) and unbound["002hardestppsc"] == unbound["003hardest"])
exe_bytes = open(EXE, "rb").read()
check("... and those 13 names occur nowhere in the executable", all(exe_bytes.find(n.encode()) < 0 for n in unbound["003hardest"]))
shipped = {exe_name(k) for f in FILES for g, k in flat[f]}
absent = sorted(n for n in names if n not in shipped)
check("three registered variables occur in none of the five files: end fraction +0xb8, 'start reducing' +0xbc, 'no skill increase' +0xc0",
      absent == ["Distance to the end of the race to have no skill increase", "Distance to the end of the race to start reducing the max skill offset",
                 "Percentage of the race to consider the end of the script"], absent)
dup = {o: v for o, v in by_off.items() if len(v) > 1}
check("only +0xd4 is registered twice ('just behind ... use the maximum skill' and 'any AI behind ... force the maximum skill')",
      list(dup) == [0xD4] and sorted(dup[0xD4]) == ["Distance for any AI behind the player to force the maximum skill",
                                                     "Distance for the AI just behind the player to use the maximum skill"], dup)
check("no registration writes +0xe4, yet the constructor initialises it (700) and 0x527470 reads mgr+0x134 = block+0xe4",
      0xE4 not in by_off and defaults.replay()[0xE4] == 700.0 and 0x134 in disps(0x527470, "esi"))
unreg = sorted(set(gen_params.FIELDS) - set(by_off))
check("the generated fields are the registered offsets plus the loops (0x28, 0x174, 0x194) and the unregistered +0xe4",
      set(by_off) <= set(gen_params.FIELDS) and unreg == [0x28, 0xE4, 0x174, 0x194], [hex(x) for x in unreg])
width = {"f": 4, "b": 1, "c": 40, "a8": 32}
spans = sorted((o, o + width[k]) for o, (n, k) in gen_params.FIELDS.items())
check("no two fields overlap", all(a[1] <= b[0] for a, b in zip(spans, spans[1:])), spans)
txt_ins = [t for _, t in layout.disasm()]
check("the loops are as assumed: multipliers from +0x28 (step 4, 8 times), initial distances from +0x174, final from +0x194",
      "lea ebx,[ebp+0x28]" in txt_ins and "lea ebx,[ebp+0x194]" in txt_ins and "lea edx,[ebx-0x20]" in txt_ins
      and txt_ins.count("add ebx,0x4") == 2 and "cmp eax,0x8" in txt_ins and "cmp edi,0x8" in txt_ins)
check("loop name formats: 'Player %2d Initial Distance' / 'Final Distance' and the leaderboard format are exe strings",
      cstr(0xBC2234) == "Player %2d Initial Distance" and cstr(0xBC2214) == "Player %2d Final Distance"
      and cstr(0xBC2E18) == "Powerplay chances multiplier when player is in the %i leaderboard position")
check("the manager constructor 0x5196c0 passes mgr+0x50 as the block base to 0x522990",
      where(0x5196C0, r"lea ecx,\[esi\+0x50\]") and calls(0x5196C0).count(0x522990) == 1)
rep = defaults.replay()
check("the curve is registered at +0x104 with 0x488620; the constructor fills 10 points of 1.0 (9 indexed stores after the first)",
      ("Speed multiplier", 0x104, "0x488620") in [(n, o, c) for n, o, c, a in rows] and rep[0x14C] == 1.0
      and len(where(0x522990, r"movss DWORD PTR \[esi\+ecx\*4\+0x14c\],xmm1")) == 9 and rep[0x100] == 1)
check("InternalParameters 'Maximum width...' is a static-init global at 0xd17a0c (0.75, .data)",
      f32(0xD17A0C) == 0.75 and "SSAI/DifficultySetting/InternalParameters/Maximum width percentage to offset from Racing Line" in gen_params.tweaks())

# ---- consumers of the block ----------------------------------------------------------------------------------------------------
c5276 = calls(0x5276B0)
check("0x527470 (neighbour rules) reads mgr+0x114..0x134 = block+0xc4..0xe4",
      disps(0x527470, "esi") >= {0x114, 0x118, 0x11C, 0x120, 0x124, 0x128, 0x12C, 0x130, 0x134}, sorted(map(hex, disps(0x527470, "esi"))))
check("0x5276b0 calls 0x527140 then 0x527470 (consecutively); 0x6ace90 returns [ecx+0xc]",
      c5276[c5276.index(0x527140) + 1] == 0x527470 and [t for _, t in code(0x6ACE90)][0] == "mov eax,DWORD PTR [ecx+0xc]", [hex(c) for c in c5276])
check("0x527140 reads block+0xbc, +0xc0, the scale at +4 of its table argument, and the globals 0xd17044/4c/54/5c, -1.0 and 1.0",
      disps(0x527140, "eax") >= {0x4, 0xBC, 0xC0} and globals_read(0x527140) >= {0xD17044, 0xD1704C, 0xD17054, 0xD1705C, 0xBA0D54, 0xBA0B20})
check("0x5276b0 reads block+0xb8 (end fraction) and +0x1b4 (time to skill 1) with ebp = mgr+0x50",
      disps(0x5276B0, "ebp") >= {0xB8, 0x1B4} and where(0x5276B0, r"add ebp,0x50"))
check("the AI input record fields read by 0x5276b0: laps +0x1698, lap fraction +0x1604, progress +0x1608, lap length +0x15fc; written: +0x1624, +0x1628; skill stored at player+0x24",
      disps(0x5276B0, "edi") >= {0x1698, 0x1604, 0x1608, 0x15FC, 0x1624, 0x1628} and 0x24 in disps(0x5276B0, "eax"))
tail518 = dis(0x518F34, 0x6C)  # the shortcut branch lies after the function's last `ret`
alld = lambda a: {int(m.group(1), 16) for _, t in code(a) for m in re.finditer(r"\+0x([0-9a-f]+)\]", t)}
check("0x518e10 arms mgr+0xa1c / 0xa20 / 0xa24 from the pairs +0xf0/f4, +0xf8/fc, +0x100/104 (block 0xa0..0xb4); flag bit 2 selects 0xa24, bit 3 0xa20, else 0xa1c",
      {0xA1C, 0xA20, 0xA24, 0xF0, 0xF4, 0xF8, 0xFC, 0x100, 0x104} <= alld(0x518E10) | {int(m.group(1), 16) for _, t in tail518 for m in re.finditer(r"\+0x([0-9a-f]+)\]", t)} and where(0x518E10, r"shr cl,0x3") and where(0x518E10, r"shr al,0x2")
      and where(0x518E10, r"movss DWORD PTR \[edi\+0xa24\],xmm1") and where(0x518E10, r"movss DWORD PTR \[edi\+0xa1c\],xmm1")
      and [t for _, t in tail518 if "0xa20" in t] == ["movss DWORD PTR [edi+0xa20],xmm1"])
check("rubber-band constants: 1.0 at 0xba0b20, -1.0 at 0xba0d54, 0.0 at 0xba0b24, -0.0 at 0xba1c8c",
      (f32(0xBA0B20), f32(0xBA0D54), f32(0xBA0B24), u32(0xBA1C8C)) == (1.0, -1.0, 0.0, 0x80000000))

# ---- manager update order, queue, construction ---------------------------------------------------------------------------------------------
check("wrapper 0x5193f0: dt from [[0xd71940]+0xc] added to mgr+0x28 (addss), then 0xabcb30(inputs, outputs)",
      0xD71940 in globals_read(0x5193F0) and where(0x5193F0, r"movss xmm0,DWORD PTR \[ecx\+0xc\]") and where(0x5193F0, r"addss xmm0,DWORD PTR \[esi\+0x28\]")
      and calls(0x5193F0)[0] == 0xABCB30)
slots = []
for k, (a, t) in enumerate(code(0xABCB30)):
    if t == "call edx":
        prev = [x for x in code(0xABCB30)[:k] if re.fullmatch(r"mov edx,DWORD PTR \[e.x\+0x[0-9a-f]+\]", x[1])][-1][1]
        slots.append(int(re.search(r"\+(0x[0-9a-f]+)", prev).group(1), 16))
check("base Update 0xabcb30 calls slots +0x30 (paused), +0x28 (pre), +0xc (actor, in a loop), +0x2c (post), +0x8 (blackboards) in this order",
      slots == [0x30, 0x28, 0xC, 0x2C, 0x8], [hex(x) for x in slots])
pre = code(0x518D60)
i51 = [a for a, t in pre if t == "call 0x51cd30"][0]
tm = [a for a, t in pre if re.search(r"\[ebx\+0xa(1c|20|24)\]", t)]
sl = [a for a, t in pre if t == "mov eax,DWORD PTR [edx+0x40]"]
check("pre-update 0x518d60: mgr+0x20 += dt, race script 0x51cd30, the three cooldown decrements, then actor slot +0x40 in a loop",
      where(0x518D60, r"addss xmm0,DWORD PTR \[esi\+0xc\]") and tm and i51 < min(tm) and max(tm) < sl[0] and len(sl) == 1)
check("post-update 0x518e10 calls actor slot +0x44 and then reads the pending route record via 0x519b60",
      where(0x518E10, r"mov edx,DWORD PTR \[eax\+0x44\]") and 0x519B60 in calls(0x518E10))
check("event queue 0x519190: counter mgr+0xa10 compared with 0x200 (512), storage mgr+0x210, overflow flag 0xd72528 raised once",
      where(0x519190, r"cmp eax,0x200") and where(0x519190, r"\[ecx\+eax\*4\+0x210\]") and where(0x519190, r"\[ecx\+0xa10\]") and 0xD72528 in globals_read(0x519190))
init = calls(0x519D00)
want = [0x526A70, 0x526380, 0x526050, 0x525F60, 0x525C00, 0x526380, 0x525B00]
check("cAIPlayer::Init 0x519d00 constructs, in address order: player 0x526a70, powerplay 0x526380, truck 0x526050, demolition 0x525f60, boss 0x525c00, powerplay 0x526380, drone 0x525b00",
      [c for c in init if c != 0x530290][3:] == want or [c for c in init if c in set(want)] == want, [hex(c) for c in init])
check("the Init jump table has five entries (kinds 0 to 4) at 0x519ec8, all inside 0x519d00", all(0x519D00 <= u32(0x519EC8 + 4 * k) < 0x519EE0 for k in range(5)))
src = open(CRATE + "/src/player.rs").read()
check("the Rust PLAYER_TICK and SCRIPT_TICK names are AIStat_ strings of the exe",
      all(("AIStat_" + n).encode() in exe_bytes for n in re.findall(r'"(\w+)",', src.split("PLAYER_TICK")[1].split("];")[0]))
      and all(("AIStat_" + n).encode() in exe_bytes for n in re.findall(r'"(\w+)"', src.split("SCRIPT_TICK")[1].split("];")[0])))

# ---- control chain ------------------------------------------------------------------------------------------------------------------------
check("0x524ac0 calls steering demand 0x5243e0, pedals 0x524710, PI 0x524870, then 0x524580 (evolution tool)",
      [c for c in calls(0x524AC0) if c in (0x5243E0, 0x524710, 0x524870, 0x524580)] == [0x5243E0, 0x524710, 0x524870, 0x524580])
check("0x524ac0 writes brake +0x10, throttle +0x18, steering +0x1c and the byte +0xcd of the controls record",
      {0x10, 0x18, 0x1C, 0xCD} <= disps(0x524AC0, "ebx"))
check("0x524ac0 uses 1/30 (0xba0c14), the steering-rate limit 0xd173cc / flag 0xd173c4 and the steer+brake limit 0xd17404",
      globals_read(0x524AC0) >= {0xBA0C14, 0xD173CC, 0xD173C4, 0xD17404, 0xBA1C8C} and f32(0xBA0C14) == struct.unpack("<f", struct.pack("<f", 1 / 30))[0])
check("0x5243e0: quadratic below 0xd173f4 (0.1), scale 2/pi (0xbc3048), acos 0x757e40",
      {0xD173F4, 0xBC3048} <= globals_read(0x5243E0) and abs(f32(0xD173F4) - 0.1) < 1e-6 and abs(f32(0xBC3048) - 2 / 3.14159265358979) < 1e-7
      and calls(0x5243E0).count(0x757E40) == 1)
check("0x524710: speed offsets 0xd173a4 (+10), 0xd173ac (-10), 0xd173b4 (-30), reverse threshold 0xbc07ac (0.01)",
      {0xD173A4, 0xD173AC, 0xD173B4, 0xBC07AC} <= globals_read(0x524710) and (f32(0xD173A4), f32(0xD173AC), f32(0xD173B4)) == (10.0, -10.0, -30.0)
      and abs(f32(0xBC07AC) - 0.01) < 1e-8)
check("0x524870: PI terms KP 0xd17394 (10) / KI 0xd7282c / KD 0xd72834 (both BSS, 0), angular term 0xd1739c (5), dead zone 0xd173fc (0.01)",
      {0xD17394, 0xD7282C, 0xD72834, 0xD1739C, 0xD173FC} <= globals_read(0x524870) and f32(0xD17394) == 10.0 and f32(0xD1739C) == 5.0
      and abs(f32(0xD173FC) - 0.01) < 1e-8 and off(0xD7282C) is None and off(0xD72834) is None)
check("0x524870 reads history entry [ecx+0x34] (index 5) when the count is above 6, and the input fields +0x1634 and +0x4",
      0x34 in disps(0x524870, "ecx") and {0x1634, 0x4} <= disps(0x524870, "edi") and where(0x524870, r"cmp esi,0x6"))
check("the controller constructor 0x524c80 starts both histories with 10 zeros",
      len(where(0x524C80, r"mov eax,DWORD PTR \[esi\+0x10\]")) == 10 and len(where(0x524C80, r"mov eax,DWORD PTR \[esi\+0x50\]")) == 10)
f51 = code(0x51A8B0)
ix = [k for k, (ad, t) in enumerate(f51) if t == "cmp BYTE PTR ds:0xd16f9c,0x0"]
jne = f51[ix[0] + 1] if ix else (0, "")
tgt = int(jne[1].split("0x")[-1], 16) if jne[1].startswith("jne") else 0
ca = lambda lo, hi: [t for ad, t in f51 if lo <= ad < hi and t.startswith("call 0x")]
check("0x51a8b0 polarity: with the flag 0xd16f9c set (jne) it calls 0x524ac0 on player+0x40; cleared it falls through to 0x525530 on player+0x28; .data value 1",
      len(ix) == 1 and jne[1].startswith("jne") and any(ad == tgt and t == "push edi" for ad, t in f51)
      and ca(jne[0] + 1, tgt) == ["call 0x525530"] and ca(tgt, tgt + 8) == ["call 0x524ac0"]
      and "lea ecx,[esi+0x28]" in [t for ad, t in f51 if jne[0] < ad < tgt] and "lea ecx,[esi+0x40]" in [t for ad, t in f51 if tgt <= ad < tgt + 8]
      and u32(0xD16F9C) & 0xFF == 1, (hex(tgt),))

# driver actions: which classes each slot 1 builds, and how the flag selects
VT = {}
for line in open(ROOT + "/analysis/rtti-all.txt"):
    p = line.split()
    if len(p) >= 4 and p[2] != p[3]:
        VT.setdefault(int(p[3], 16), re.sub(r"^\.\?AV(\w+)@.*", r"\1", p[0]))


def ctor_class(ca_):
    if ca_ not in SIZES or SIZES[ca_] > 600:
        return None
    vs = [VT[int(m.group(1), 16)] for _, t in code(ca_) for m in [re.fullmatch(r"mov DWORD PTR \[\w+(?:\+0x[0-9a-f]+)?\],0x([0-9a-f]+)", t)]
          if m and int(m.group(1), 16) in VT]
    return vs[-1] if vs else None


def built(a_):
    return [(ad, ctor_class(int(t.split("0x")[1], 16))) for ad, t in code(a_) if t.startswith("call 0x") and ctor_class(int(t.split("0x")[1], 16))]


def zero_branch(a_):
    """address the flag-cleared path jumps to (je after the flag test)"""
    c_ = code(a_)
    k = [i for i, (ad, t) in enumerate(c_) if t == "cmp BYTE PTR ds:0xd16f9c,0x0"]
    return int(c_[k[0] + 1][1].split("0x")[-1], 16) if len(k) == 1 and c_[k[0] + 1][1].startswith("je") else None


SLOT1 = {"cPlayerDrivingContext": 0x525C20, "cNemesisDemolitionBossDrivingContext": 0x525C20, "cNemesisDemolitionDrivingContext": 0x525F80,
         "cNemesisTruckDrivingContext": 0x526070, "cTutorialDroneContext": 0x525B30, "cPowerplayContext": 0x5263A0, "cDrivingContext": 0x5281D0}
vt_by_class = {c: v for v, c in VT.items() if c in SLOT1 and 0xBC3000 < v < 0xBC4000}
check("slot 1 of the seven context vtables: player and boss 0x525c20, demolition 0x525f80, truck 0x526070, drone 0x525b30, powerplay 0x5263a0, base 0x5281d0",
      {c: u32(v + 4) for c, v in vt_by_class.items()} == SLOT1, {c: hex(u32(v + 4)) for c, v in vt_by_class.items()})
EXPECT = {
    0x525C20: ["cFollowCloseRacingLine", "cDriftAction", "cFollowRacingLine", "cRespawnAction", "cTurnAroundAction", "cHoldFormationAction"],
    0x5281D0: ["cFollowCloseRacingLine", "cDriftAction", "cFollowRacingLine", "cRespawnAction", "cTurnAroundAction", "cBlockVehicleAction", "cHoldFormationAction"],
    0x525F80: ["cDroneFollowRacingLane", "cFollowRacingLine"],
    0x526070: ["cTruckFollowRacingLine", "cNemesisBlockVehicleAction"],
    0x525B30: ["cTutorialDroneFollowRacingLine"],
    0x5263A0: ["cTriggerPowerplayAction", "cGainPowerBarAction", "cTriggerNemesisAction"],
}
check("action constructors of the slot 1 functions, in address order (the class of each constructor is its last vtable store)",
      {a_: [c for _, c in built(a_)] for a_ in EXPECT} == EXPECT, {hex(a_): [c for _, c in built(a_)] for a_ in EXPECT})
zb = {a_: zero_branch(a_) for a_ in (0x525C20, 0x5281D0, 0x525F80)}
plain = {a_: [ad for ad, c in built(a_) if c == "cFollowRacingLine"][0] for a_ in zb}
check("the Forza-like flag selects the follower: set builds cFollowCloseRacingLine + cDriftAction (player, boss, base) or cDroneFollowRacingLane (demolition); cleared builds the plain cFollowRacingLine",
      all(zb[a_] and zb[a_] < plain[a_] and plain[a_] - zb[a_] < 0x30 for a_ in zb)
      and [c for ad, c in built(0x525C20) if ad < zb[0x525C20]] == ["cFollowCloseRacingLine", "cDriftAction"]
      and [c for ad, c in built(0x525F80) if ad < zb[0x525F80]] == ["cDroneFollowRacingLane"], {hex(a_): hex(v) for a_, v in zb.items()})
zone = subprocess.run(["objdump", "-d", "-M", "intel", "--no-show-raw-insn", "--start-address=0x518c00", "--stop-address=0x52e910", EXE],
                      capture_output=True, text=True).stdout
refs = sorted(int(m.group(1), 16) for m in re.finditer(r"\s([0-9a-f]+):\t[^\n]*ds:0xd16f9c", zone))
check("the flag 0xd16f9c is read in the SSAI zone only by 0x51a8b0 (control path) and the three action builders 0x525c20, 0x525f80, 0x5281d0",
      refs == [0x51A8CC, 0x525C48, 0x525FA7, 0x5281F8], [hex(r) for r in refs])
src = open(CRATE + "/src/player.rs").read()
short = lambda c: c[1:].replace("Action", "") if c.endswith("Action") else c[1:]
check("player::actions lists the same classes in the same order (flag set and cleared) as the constructors",
      "FollowCloseRacingLine, Drift, Respawn, TurnAround, HoldFormation" in src and "FollowRacingLine, Respawn, TurnAround, HoldFormation" in src
      and "TruckFollowRacingLine, NemesisBlockVehicle" in src and "TriggerPowerplay, GainPowerBar, TriggerNemesis" in src
      and "DroneFollowRacingLane" in src and "TutorialDroneFollowRacingLine" in src)
hits = subprocess.run("find out \\( -path out/preview -o -path out/viewer \\) -prune -o -type f -size -2000k -print0 | xargs -0 grep -l -a -e Forza-like -e PIController -e DrivingControlProcessor",
                      shell=True, cwd=ROOT, capture_output=True, text=True).stdout.split()
check("no extracted file under 2 MB sets the control tweaks (Forza-like flag, PIController/*, DrivingControlProcessor/*): the .data values are the ones in force",
      hits == [], hits)
check("cAIInputStream vtable 0xc5ffcc: slot 2 is 0xabb4c0, which forwards [this+8] to 0x7cd550",
      u32(0xC5FFCC + 8) == 0xABB4C0 and 0x7CD550 in calls(0xABB4C0) and 8 in disps(0xABB4C0, "ecx"))
cp = {int(m.group(1), 16) for _, t in code(0x7CD550) for m in re.finditer(r"\[(?:eax|ecx)\+0x([0-9a-f]+)\]", t)}
check("0x7cd550 copies 0xc0 bytes (the last access is the word at +0xbe) and covers the offsets +0x10, +0x18 and +0x1c; +0xcd is outside the copy",
      max(cp) == 0xBE and {0x10, 0x18, 0x1C} <= cp and 0xCD not in cp)
check("0x4bee50 stores curve(skill) (call 0x579220, then fstp [edx+0x548]) in the vehicle component",
      where(0x4BEE50, r"fstp DWORD PTR \[edx\+0x548\]") and 0x579220 in calls(0x4BEE50))
c4 = calls(0x4BEE50)
check("0x4bee50 calls, per car, 0x579220 then 0x4bd900 then 0x4be000, and finally 0x4be250 (fills the input records)",
      [c for c in c4 if c in (0x579220, 0x4BD900, 0x4BE000, 0x4BE250)] == [0x579220, 0x4BD900, 0x4BE000, 0x4BE250])
check("the vehicle step copies veh+0x548 to veh+0x114 at 0x8c1a64..0x8c1a79 (06b-vehicle-update step 14)",
      [t for a, t in dis(0x8C1A64, 0x20)][:1] == ["fld DWORD PTR [esi+0x548]"] and "fstp DWORD PTR [esi+0x114]" in [t for a, t in dis(0x8C1A64, 0x20)])

# ---- initial skill ----------------------------------------------------------------------------------------------------------------------------
fl = [t for _, t in code(0x51C990) if re.fullmatch(r"fld DWORD PTR \[esi\+0x(8|c|10|14)\]", t)]
check("0x51c990 pushes the four terms to 0x78d0e0 as arguments (profile +8, event +0xc, vehicle +0x14, track circuit +0x10)",
      fl[:4] == ["fld DWORD PTR [esi+0x10]", "fld DWORD PTR [esi+0x14]", "fld DWORD PTR [esi+0xc]", "fld DWORD PTR [esi+0x8]"] and 0x78D0E0 in calls(0x51C990))
sm = [t for _, t in code(0x78D0E0)]
check("0x78d0e0 sums its four arguments with three addss after 0x78ccd0 has overwritten the first",
      calls(0x78D0E0) == [0x78CCD0] and sum(t.startswith("addss") for t in sm) == 3 and sm[2] == "call 0x78ccd0")
check("0x78cca0 maps the difficulty: 0 -> 0xd368d4, 2 -> 0xd368e4, 3 -> 0xd368ec, else 0xd368dc; .data defaults 0.2 / 0.5 / 0.8 / 0.7",
      [t for _, t in code(0x78CCA0)][:6] == ["mov eax,DWORD PTR [esp+0x4]", "sub eax,0x0", "je 0x78ccc8", "sub eax,0x2", "je 0x78ccc1", "sub eax,0x1"]
      and globals_read(0x78CCA0) == {0xD368D4, 0xD368DC, 0xD368E4, 0xD368EC}
      and [round(f32(a), 4) for a in (0xD368D4, 0xD368DC, 0xD368E4, 0xD368EC)] == [0.2, 0.5, 0.8, 0.7])
check("the debug text of 0x51c990 names the four terms in the log order",
      all(cstr(a).startswith(p) for a, p in [(0xBC10FC, "DCB Player Profile"), (0xBC10E0, "DCB Modifier Vehicle"), (0xBC10C8, "DCB Modifier Event"), (0xBC10A8, "Track Circuit DCB Modifier")]))
check("0x51c990 adds 0xd17064 (0.1, 'Final Championship Race') to +0x10 when the event name is FinalChampRace.params",
      0xD17064 in globals_read(0x51C990) and cstr(0xBC0854) == "FinalChampRace.params" and abs(f32(0xD17064) - 0.1) < 1e-6
      and where(0x51C990, r"addss xmm0,DWORD PTR ds:0xd17064"))
check("RaceSetup/DCB/AI Skill globals 0xd17044/4c/54/5c are registered under that path with values 0.3, 0.3, 0.1, 0.2",
      len([t for t in gen_params.tweaks().split("\n") if "RaceSetup/DCB/AI Skill" in t]) == 4
      and [round(f32(a), 3) for a in (0xD17044, 0xD1704C, 0xD17054, 0xD1705C)] == [0.3, 0.3, 0.1, 0.2])
gp = open(R + "/gamelogic/gameplayparameters.params", encoding="latin1").read()
check("the skill-gain scale is GameplayParameters/AI Skills/Skill update buffer distance: 200 in the data, 20 in the exe (object 0xd6acd8, +4)",
      "'001;Skill update buffer distance' = 200.0" in gp and f32(0xBA60E8) == 20.0 and 0xD6ACD8 in globals_read(0x5276B0) | {int(m.group(1), 16) for _, t in code(0x5276B0) for m in re.finditer(r"ds:0x([0-9a-f]+)", t)})

# ---- Rust sources vs the cited constants ----------------------------------------------------------------------------------
rs = "".join(open(f"{CRATE}/src/{f}").read() for f in os.listdir(CRATE + "/src") if not f.endswith("_gen.rs"))
cited = ["0x519190", "0x5193f0", "0xabcb30", "0x518d60", "0x518e10", "0x5276b0", "0x527140", "0x527470", "0x524ac0", "0x5243e0", "0x524710",
         "0x524870", "0x7cd550", "0xabb4c0", "0x78d0e0", "0x78cca0", "0x519d00", "0x51c990"]
check("every address the docs rely on is cited in the Rust sources", all(a in rs for a in cited), [a for a in cited if a not in rs])
check("FRAME_DT and the 2/pi constant in the Rust sources equal the exe values",
      "0.636_619_75_f32" in rs and abs(0.63661975 - f32(0xBC3048)) < 1e-7 and "1.0 / 30.0" in rs and f32(0xBA0C14) == struct.unpack("<f", struct.pack("<f", 1 / 30))[0])
sk = open(CRATE + "/tests/real_data.rs").read()
check("the Rust data tests assert the measured figures (62 cars, 47 overrides, 20 cars, 120 drivers, 28 + 92, 39 vehicles, 0.55/0.8/1.1)",
      all(s in sk for s in ("len(), 62", "files.len(), 47", "cars.len(), 20", "d.len(), 120", "count(), 28", "count(), 92", "len(), 39", "(0.55, 0.8, 1.1)")))

# ---- crate hygiene and build ----------------------------------------------------------------------------------------------
check("#![forbid(unsafe_code)] at the crate root", open(CRATE + "/src/lib.rs").read().startswith("#![forbid(unsafe_code)]"))
check("no file I/O in the library", not re.search(r"std::(fs|io|net)\b", "".join(open(f"{CRATE}/src/{f}").read() for f in os.listdir(CRATE + "/src"))))
env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", ROOT + "/ss/target")
env.setdefault("CARGO_BUILD_JOBS", "2")


def cargo(*args):
    for _ in range(3):
        r = subprocess.run(["cargo", *args], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
        if "failed to load manifest" not in r.stderr:
            return r
        time.sleep(10)
    iso = tempfile.mkdtemp(prefix="ss-ai-iso-")
    open(iso + "/Cargo.toml", "w").write('[workspace]\nresolver = "3"\nmembers = ["ss-ai"]\n[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n')
    os.symlink(CRATE, iso + "/ss-ai")
    print("note: ss workspace does not load, using an isolated workspace")
    return subprocess.run(["cargo", *args], cwd=iso, env=env, capture_output=True, text=True)


r = cargo("test", "-q", "-p", "ss-ai")
check("cargo test -p ss-ai passes", r.returncode == 0, (r.stdout + r.stderr)[-300:].replace("\n", " "))
r = cargo("check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-ai")
check("ss-ai builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:].replace("\n", " "))
done()
