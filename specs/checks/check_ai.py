"""SPEC ai-1: the AI of the original exe (docs/review/08-ai.md).

Measured on the exe bytes (objdump listing, vtables, rtti-hierarchy.tsv, calls.tsv) and on the `.params` data in out/:
  - class inventory (SSAI, AIBase, DrivingAI, AITrack, SSAITrack) and the base -> game -> player chains
  - cAIManager: vtable shape, base update 0xabcb30, SSAI wrapper 0x5193f0 (dt, call order), event queue 0x519190
  - placement in the frame: manager created by 0x4a9020 into [game+0xbc]; updated once per image after the sub-steps
    (never inside the sub-step loop); events pushed from inside the sub-step loop through 0x4bd520
  - construction chain: cAIPlayer -> 5 kinds of contexts -> actions; Nemesis contexts -> their own actions; classes never built
  - 17 AIStat names; loaded file names; the data files (difficulty, per-car, drivers, evolution, DCB) and their name coverage
"""
import csv
import json
import os
import re
import struct
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "tools", "cameras"))
import params  # noqa: E402
from common import GAME, ROOT, check, done, hash_path, out_walk  # noqa: E402

EXE = GAME + "/SplitSecond.exe"
d = open(EXE, "rb").read()
pe = struct.unpack_from("<I", d, 0x3C)[0]
nsec = struct.unpack_from("<H", d, pe + 6)[0]
opt = struct.unpack_from("<H", d, pe + 20)[0]
secs = []
for i in range(nsec):
    o = pe + 24 + opt + 40 * i
    vs, va, rs, ro = struct.unpack_from("<IIII", d, o + 8)
    secs.append((0x400000 + va, max(vs, rs), ro))


def off(va):
    for a, n, ro in secs:
        if a <= va < a + n:
            return ro + va - a
    raise ValueError(hex(va))


u32 = lambda va: struct.unpack_from("<I", d, off(va))[0]


def vtable(va, cap=40):
    out = []
    for i in range(cap):
        x = u32(va + 4 * i)
        if not 0x401000 <= x < 0xB9B000:
            break
        out.append(x)
    return out


def dis(start, stop):
    out = subprocess.run(["objdump", "-d", "-M", "intel", f"--start-address={start:#x}", f"--stop-address={stop:#x}", EXE],
                         capture_output=True, text=True, check=True).stdout
    ins = []
    for line in out.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t(?:[0-9a-f]{2} )+\s*\t?(.*)", line)
        if m and m.group(2).strip():
            ins.append((int(m.group(1), 16), re.sub(r"\s+", " ", m.group(2).strip())))
    return ins


def has_seq(ins, pats):
    """patterns matched in order on consecutive instructions; returns the address of the first one or None"""
    for i in range(len(ins) - len(pats) + 1):
        if all(re.fullmatch(p, ins[i + k][1]) for k, p in enumerate(pats)):
            return ins[i][0]
    return None


sizes = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}
edges = [(int(a, 16), int(b, 16)) for a, b in list(csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t"))[1:]
         if re.fullmatch(r"[0-9a-f]+", a + b)]
callees, callers = {}, {}
for a, b in edges:
    callees.setdefault(a, set()).add(b)
    callers.setdefault(b, set()).add(a)
hier = {r[0]: r[1].split(",") if r[1] else [] for r in csv.reader(open(os.path.join(ROOT, "analysis/rtti-hierarchy.tsv")), delimiter="\t")}

rd = d[off(0xB9B000):off(0xB9B000) + 0x159837]
dat = d[off(0xCF5000):off(0xCF5000) + 0x70000]

# ---- 1. class inventory --------------------------------------------------------------------------------
NS = ("SSAI", "AIBase", "DrivingAI", "AITrack", "SSAITrack")
count = {n: sum(1 for k in hier if k.endswith("@" + n) and not k.startswith("?$")) for n in NS}
check("class inventory per namespace (non-template RTTI classes)",
      count == {"SSAI": 40, "AIBase": 12, "DrivingAI": 8, "AITrack": 4, "SSAITrack": 5}, count)
check("the 3 cAIStatValue<T> templates derive from cAIStatEntry",
      all(hier[f"?$cAIStatValue@{t}@cAIStatsManager@SSAI"] == ["cAIStatEntry@cAIStatsManager@SSAI"] for t in ("H", "M", "_N")))
check("AIBase is the root: none of its 12 classes has an ancestor",
      all(hier[k] == [] for k in hier if k.endswith("@AIBase")))
chains = {
    "cPlayerDrivingContext@SSAI": ["cDrivingContext@SSAI", "cDrivingContext@DrivingAI", "cAIContext@AIBase"],
    "cNemesisTruckDrivingContext@SSAI": ["cDrivingContext@SSAI", "cDrivingContext@DrivingAI", "cAIContext@AIBase"],
    "cTutorialDroneContext@SSAI": ["cDrivingContext@SSAI", "cDrivingContext@DrivingAI", "cAIContext@AIBase"],
    "cPowerplayContext@SSAI": ["cAIContext@AIBase"],
    "cAIPlayer@SSAI": ["cAIActor@AIBase"],
    "cAIManager@SSAI": ["cAIManager@AIBase"],
    "cFollowCloseRacingLine@SSAI": ["cFollowRacingLine@SSAI", "cFollowRacingLine@DrivingAI", "cAction@AIBase"],
    "cRespawnAction@SSAI": ["cDrivingContextAction@SSAI", "cAction@AIBase"],
    "cTriggerPowerplayAction@SSAI": ["cPowerplayContextAction@SSAI", "cAction@AIBase"],
    "cSSTrackNavigator@SSAI": ["cTrackNavigator@DrivingAI"],
    "cNemesisTruckRoutePlanner@SSAI": ["cRoutePlanner@SSAI", "cRoutePlanner@DrivingAI"],
}
check("ancestor chains of the driving contexts, actions, player, manager, navigator, planner", all(hier[k] == v for k, v in chains.items()))
ctx = sorted(k for k in hier if "cAIContext@AIBase" in hier[k] and k.endswith("@SSAI"))
check("context classes of SSAI (derived from cAIContext@AIBase): 7 = 6 driving (base, player, tutorial drone, Nemesis truck, demolition, demolition boss) + powerplay",
      len(ctx) == 7 and sum(1 for k in ctx if "Powerplay" in k) == 1, ctx)
actions = sorted(k for k in hier if "cAction@AIBase" in hier[k])
check("action classes (derived from cAction@AIBase): 17, of which 15 in SSAI and 2 in DrivingAI (cDriveNoWhere, cFollowRacingLine)", len(actions) == 17 and sum(k.endswith("@DrivingAI") for k in actions) == 2, actions)
check("the 'follow racing line' family (cFollowRacingLine@SSAI as ancestor) has 8 members",
      sum(1 for k in hier if "cFollowRacingLine@SSAI" in hier[k]) == 8,
      sorted(k for k in hier if "cFollowRacingLine@SSAI" in hier[k]))
check("Nemesis AI components are NOT in the SSAI hierarchy: 3 independent cNemesisComponent classes",
      all(hier[f"cNemesis{n}AIComponent@SplitSecondNemesis"] == ["cNemesisComponent@SplitSecondNemesis"] for n in ("Truck", "Helicopter", "Demolition")))
check("cAIInputStream sits in PlayerInput, next to the other input streams (derives cInputStream)",
      hier["cAIInputStream@PlayerInput"] == ["cInputStream@PlayerInput"])

# ---- 2. the manager ------------------------------------------------------------------------------------
vb, vs = vtable(0xC60144), vtable(0xBC0A84)
check("cAIManager@AIBase has 13 slots, cAIManager@SSAI 14", (len(vb), len(vs)) == (13, 14), (len(vb), len(vs)))
over = [i for i in range(13) if vb[i] != vs[i]]
check("SSAI overrides slots 0,1,2,6,7,8,10,11 and adds slot 13; slots 3,4,5,9,12 are inherited",
      over == [0, 1, 2, 6, 7, 8, 10, 11], over)
check("base slots 10 and 11 are the empty stub 0x8881c0, slot 12 is 0x5a0130 (3 bytes)",
      vb[10] == vb[11] == 0x8881C0 and vb[12] == 0x5A0130 and sizes[0x5A0130] == 3)
ins = dis(0x5A0130, 0x5A0132 + 1)[:2]
check("slot 12 (0x5a0130) is `xor al,al ; ret`: the base manager is never paused", [t for _, t in ins] == ["xor al,al", "ret"], ins)
ins = dis(0xABCB30, 0xABCBB8)
txt = [t for _, t in ins]
check("base update 0xabcb30 calls virtual slots +0x30 (paused?), then +0x28, per-actor +0xc, then +0x2c, then blackboard manager +8",
      has_seq(ins, [r"mov edx,DWORD PTR \[eax\+0x30\]", r"call edx"]) is not None
      and has_seq(ins, [r"mov edx,DWORD PTR \[edx\+0x28\]"]) is not None
      and has_seq(ins, [r"mov edx,DWORD PTR \[edx\+0xc\]"]) is not None
      and has_seq(ins, [r"mov edx,DWORD PTR \[eax\+0x2c\]"]) is not None
      and has_seq(ins, [r"mov ecx,DWORD PTR \[edi\+0xc\]", r"mov eax,DWORD PTR \[ecx\]", r"mov edx,DWORD PTR \[eax\+0x8\]"]) is not None
      and txt.index("mov edx,DWORD PTR [edx+0x28]") < txt.index("mov edx,DWORD PTR [edx+0xc]") < txt.index("mov edx,DWORD PTR [eax+0x2c]"),
      "pause test, gather, per-actor loop, apply, blackboards")
check("the per-actor call of the base update is cAIPlayer slot 3 (0x51a8b0)", vtable(0xBC0BB4)[3] == 0x51A8B0 and u32(0xBC0BB4 + 12) == 0x51A8B0)
ins = dis(0x5193F0, 0x51947D)
check("0x5193f0 (slot 13): frame dt read from [[0xd71940]+0xc], added to the manager clock [this+0x28], then 0xabcb30(P[0], P[1])",
      has_seq(ins, [r"mov eax,ds:0xd71940", r"mov ecx,DWORD PTR \[eax\]", r"movss xmm0,DWORD PTR \[ecx\+0xc\]",
                    r"addss xmm0,DWORD PTR \[esi\+0x28\]", r"movss DWORD PTR \[esi\+0x28\],xmm0",
                    r"mov edx,DWORD PTR \[eax\+0x4\]"]) is not None and (0x519434, "call 0xabcb30") in ins)
ins = dis(0x519190, 0x5191CB)
check("event queue 0x519190: capacity 0x200 entries at this+0x210, counter at this+0xa10, appended only while count < 0x200",
      has_seq(ins, [r"cmp eax,0x200", r"jae 0x5191c8", r"lea edx,\[eax\+0x1\]", r"mov DWORD PTR \[ecx\+0xa10\],edx",
                    r"mov edx,DWORD PTR \[esp\+0x4\]", r"mov DWORD PTR \[ecx\+eax\*4\+0x210\],edx"]) is not None)
ins = dis(0x519330, 0x5193D4)
wr = {m.group(1) for _, t in ins if (m := re.fullmatch(r"(?:mov|movss) DWORD PTR \[esi\+(0x[0-9a-f]+)\],(?:ebp|xmm0)", t))}
check("slot 2 (0x519330, reset): clears this+0x1c, this+0x20 (clock), this+0xa10 (event queue) and the three timers +0xa1c, +0xa20, +0xa24",
      wr == {"0x1c", "0x20", "0xa10", "0xa1c", "0xa20", "0xa24"}, sorted(wr))

# ---- 3. creation and place in the frame ---------------------------------------------------------------
ins = dis(0x4A9020, 0x4A90D0)
check("0x4a9020: allocates 0xa2c bytes, calls the manager constructor 0x5196c0 and stores it at [game+0xbc]",
      any(t == "push 0xa2c" for _, t in ins) and (0x4A9082, "call 0x5196c0") in ins
      and any(t == "mov DWORD PTR [esi+0xbc],eax" for _, t in ins))
ins = dis(0x4A9020, 0x4A9050)
check("0x4a9020 only builds the manager when [game+0x10c] is non-null and 0x49d160 answers true",
      has_seq(ins, [r"mov ecx,DWORD PTR \[esi\+0x10c\]", r"test ecx,ecx", r"je 0x4a90b7", r"call 0x49d160", r"test al,al", r"je 0x4a90b7"]) is not None)
check("the manager constructor 0x5196c0 has a single caller, 0x4a9020; 0x4a9020 a single caller (0x4ae930)",
      callers[0x5196C0] == {0x4A9020} and callers[0x4A9020] == {0x4AE930})
check("0x5196c0 writes vtable 0xbc0a84 (at 0x5196fc) and calls 0x5191d0 (slot 1, Load)",
      any("0xbc0a84" in t for _, t in dis(0x5196C0, 0x519740))
      and 0x5191D0 in callees[0x5196C0] and vs[1] == 0x5191D0)

step = dis(0x4B2670, 0x4B4F80)
sites = []
for k in range(len(step) - 3):
    if re.fullmatch(r"mov (e[a-z]{2}),DWORD PTR \[e[a-z]{2}\+0xbc\]", step[k][1]):
        window = step[k:k + 6]
        if any(re.fullmatch(r"mov eax,DWORD PTR \[edx\+0x34\]", t) for _, t in window) and any(t == "call eax" for _, t in window):
            sites.append(next(a for a, t in window if t == "call eax"))
check("exactly 2 virtual calls to slot 13 (+0x34) of the object at [game+0xbc] in 0x4b2670", len(sites) == 2, [hex(s) for s in sites])
BR0, BR1 = 0x4B2AA7, 0x4B2C0D
loop_lo, loop_hi = 0x4B2DD0, 0x4B31BE
ins_br = dict(step)
check("the reduced (debug-freeze) branch is bounded by `je 0x4b2c12` at 0x4b2aa7 and `jmp 0x4b4f71` at 0x4b2c0d",
      ins_br[BR0] == "je 0x4b2c12" and ins_br[BR1] == "jmp 0x4b4f71")
inside = [s for s in sites if BR0 < s < BR1]
after = [s for s in sites if loop_hi < s < 0x4B4F71]
check("one update call is in the frozen branch (dt = 0, `fldz`), the other after the sub-step loop in the normal path",
      len(inside) == 1 and len(after) == 1, (inside, after))
check("no slot-13 call inside the sub-step loop 0x4b2dd0..0x4b31be", not [s for s in sites if loop_lo <= s < loop_hi])
seg = [(a, t) for a, t in step if 0x4B2B00 <= a < 0x4B2BA4]
check("frozen branch: `fldz` precedes the 0x4bee50 call (dt = 0)", any(t == "fldz" for _, t in seg) and (0x4B2B8C, "call 0x4bee50") in step)
seg = [(a, t) for a, t in step if 0x4B3EA0 <= a < 0x4B3F70]
check("normal path: dt loaded from [esp+0x10] just before 0x4bee50, then the slot-13 call",
      (0x4B3EC5, "fld DWORD PTR [esp+0x10]") in seg and (0x4B3F58, "call 0x4bee50") in seg)
conv = [t for a, t in step if 0x4B2700 <= a < 0x4B2730]
check("first write of the slot [esp+0x10]: N (0x7bdea0) x 1/60, before the 0x4af810 call (later reuse of the slot is NOT excluded: 0x4b3a64 stores to it with the stack depth unresolved)",
      "cvtsi2ss xmm1,esi" in conv and "mulss xmm1,xmm0" in conv and "movss DWORD PTR [esp+0x1c],xmm1" in conv)
ins = dis(0x4BEE50, 0x4BEE9C)
check("0x4bee50 stores its dt argument at [[0xd71940][0]+0xc], the field the manager reads in 0x5193f0",
      has_seq(ins, [r"mov eax,ds:0xd71940", r"mov edi,DWORD PTR \[eax\]"]) is not None
      and any(t == "movss DWORD PTR [edi+0xc],xmm0" for _, t in ins))
bd = [(a, t) for a, t in step if loop_lo <= a < loop_hi]
check("inside the sub-step loop, the only AI-related call is 0x4bd520(this+0xb0, [game+0xbc]) at 0x4b2ffe",
      (0x4B2FFE, "call 0x4bd520") in bd and sum(1 for _, t in bd if t == "call 0x4bd520") == 1
      and (0x4B2FF0, "mov ecx,DWORD PTR [eax+0xbc]") in bd)
ins = dis(0x4BD5F0, 0x4BD625)
check("0x4bd520 pushes an event id to the AI manager (0x519190) only when the event type is 4",
      has_seq(ins, [r"cmp DWORD PTR \[esp\+0x70\],0x4", r"jne 0x4bd61b", r"mov ecx,DWORD PTR \[ebp\+0xc\]", r"push edi", r"call 0x519190"]) is not None)
tr = dis(0x4B3B15, 0x4B3B44)
check("on the game-state transition into state 6, 0x518c70(2) is called on the manager (sets clock-mode 2)",
      has_seq(tr, [r"mov eax,ds:0xd6c258", r"cmp DWORD PTR \[eax\+0x4\],0x6"]) is not None
      and any(t == "push 0x2" for _, t in dis(0x4B3B33, 0x4B3B44)) and (0x4B3B3F, "call 0x518c70") in step)
check("0x518c70 (set mode): mode 0 zeroes the timer +0x20; mode 2 copies +0x20 to +0x24 and raises the flag +0x2c",
      [t for _, t in dis(0x518C70, 0x518C9B)][:6] == ["mov eax,DWORD PTR [esp+0x4]", "mov edx,eax", "sub edx,0x0", "mov DWORD PTR [ecx+0x1c],eax", "je 0x518c90", "sub edx,0x2"]
      and (0x518C86, "mov BYTE PTR [ecx+0x2c],0x1") in dis(0x518C70, 0x518C9B))

# ---- 4. who builds what --------------------------------------------------------------------------------
player_ctors = {0x525B00, 0x525C00, 0x525F60, 0x526050, 0x526380, 0x526A70}
check("cAIPlayer slot 1 (0x519d00) constructs the 6 context types", player_ctors <= callees[0x519D00] and vtable(0xBC0BB4)[1] == 0x519D00,
      sorted(hex(x) for x in callees[0x519D00] & player_ctors))
ins = dis(0x519D00, 0x519EC8)
tab = [u32(0x519EC8 + 4 * i) for i in range(5)]
bounds = sorted(tab) + [0x519EB6]
seg = lambda i: {int(m.group(1), 16) for a, t in ins if bounds[bounds.index(tab[i])] <= a < bounds[bounds.index(tab[i]) + 1] and (m := re.fullmatch(r"call 0x([0-9a-f]+)", t))} - {0x530290}
check("cAIPlayer::Init (0x519d00) switches on this+0x20 (5 kinds, jump table 0x519ec8): 0 player+powerplay, 1 Nemesis truck, 2 demolition, 3 demolition boss+powerplay, 4 tutorial drone",
      has_seq(ins, [r"mov eax,DWORD PTR \[esi\+0x20\]", r"cmp eax,0x4"]) is not None
      and [seg(i) for i in range(5)] == [{0x526A70, 0x526380}, {0x526050}, {0x525F60}, {0x525C00, 0x526380}, {0x525B00}],
      [sorted(hex(x) for x in seg(i)) for i in range(5)])
act = {0x51F400: "Drift", 0x5223D0: "FollowClose", 0x527D40: "FollowRacingLine", 0x52A650: "HoldFormation", 0x52A680: "TurnAround",
       0x52ABA0: "Respawn", 0x52DB00: "BlockVehicle"}
check("cDrivingContext@SSAI slot 1 (0x5281d0) constructs the 7 base actions", set(act) <= callees[0x5281D0] and vtable(0xBC3CCC)[1] == 0x5281D0)
check("the player context (0x525c20 is slot 1 of boss / player contexts) builds the same actions minus BlockVehicle",
      (set(act) - {0x52DB00}) <= callees[0x525C20] and 0x52DB00 not in callees[0x525C20] and vtable(0xBC37D4)[1] == 0x525C20)
check("Nemesis truck context (slot 1 0x526070) builds NemesisBlockVehicle + TruckFollowRacingLine; its planner 0x526170 builds the truck route planner",
      {0x52BB30, 0x52BB70} <= callees[0x526070] and 0x52BBF0 in callees[0x526170] and vtable(0xBC36F4)[1] == 0x526070)
check("powerplay context (0x5263a0) builds TriggerNemesis, GainPowerBar, TriggerPowerplay actions",
      {0x52BD70, 0x52BE10, 0x52C8B0} <= callees[0x5263A0] and vtable(0xBC3768)[1] == 0x5263A0)
check("demolition context builds DroneFollowRacingLane (0x52b550 from 0x525f80); tutorial drone context builds its own follower (0x52a310 from 0x525b30)",
      0x52B550 in callees[0x525F80] and 0x52A310 in callees[0x525B30])
# classes reachable only through the base (library) context slot 1, which the SSAI context overrides
base_ctor_callers = callers[0x5280F0]
check("cDrivingContext@SSAI is only ever a base: its constructor 0x5280f0 is called only by the 5 derived constructors (0x525b00, 0x525c00, 0x525f60, 0x526050, 0x526a70), its slot 1 0x5281d0 is in no other table and has no caller",
      base_ctor_callers == {0x525B00, 0x525C00, 0x525F60, 0x526050, 0x526A70} and callers.get(0x5281D0) is None
      and (rd.count(struct.pack("<I", 0x5281D0)) + dat.count(struct.pack("<I", 0x5281D0))) == 1)
check("cBlockVehicleAction (vtable 0xbc4a5c) is built only by 0x52db00, whose only caller is 0x5281d0: never instantiated",
      callers[0x52DB00] == {0x5281D0} and struct.pack("<I", 0x52DB00) not in rd)
ctx_vts = [0xBC3CCC, 0xBC37D4, 0xBC35A4, 0xBC36F4, 0xBC3694, 0xBC361C, 0xBC3768]
check("every SSAI context overrides slot 1 (action factory): none keeps 0xa467e0, the DrivingAI default that builds cDriveNoWhere",
      all(vtable(v)[1] != 0xA467E0 for v in ctx_vts) and vtable(0xC5109C)[1] == 0xA467E0, [hex(vtable(v)[1]) for v in ctx_vts])
dword = lambda x: struct.pack("<I", x)
count_ref = lambda x: rd.count(dword(x)) + dat.count(dword(x))
check("0xa467e0 occurs once as a pointer in the file (its own vtable slot) and has no direct caller", count_ref(0xA467E0) == 1 and 0xA467E0 not in callers)
fam = [k for k in hier if "cFollowRacingLine@SSAI" in hier[k]] + ["cFollowRacingLine@SSAI"]
rt = {l.split()[0][4:-2]: int(l.split()[-1], 16) for l in open(os.path.join(ROOT, "analysis/rtti-all.txt"))
      if l.startswith(".?AV") and l.split()[-1] != l.split()[-2]}
check("every SSAI follower class overrides slot 10 (navigator factory) with 0x527ee0 (cSSTrackNavigator); the DrivingAI default 0xa46bd0 builds cSlidingTrackNavigator",
      all(vtable(rt[k])[10] == 0x527EE0 for k in fam) and vtable(0xC51124)[10] == 0xA46BD0, len(fam))
check("0xa46bd0 occurs once as a pointer in the file (the DrivingAI vtable slot) and has no direct caller: cSlidingTrackNavigator is never built",
      count_ref(0xA46BD0) == 1 and 0xA46BD0 not in callers)

body = lambda f: d[off(f):off(f) + sizes[f]]
vt_of = lambda n: rt[n + "@SSMegabowles"]
check("the dev game modes cAISkillTestsMode and cLDCMode are constructed in 0xa21560 (their vtables are written in its body), which the Bootup Enter 0x412360 calls; cProfileLapMode in 0xa20de0",
      all(dword(vt_of(n)) in body(0xA21560) for n in ("cAISkillTestsMode", "cLDCMode")) and 0xA21560 in callees[0x412360]
      and dword(vt_of("cProfileLapMode")) in body(0xA20DE0) and 0xA20DE0 in callees[0xA21560],
      {n: hex(vt_of(n)) for n in ("cAISkillTestsMode", "cLDCMode", "cProfileLapMode")})

# ---- 5. AIStat table and loaded names -----------------------------------------------------------------
stats = []
for a in range(0xD1783C, 0xD17880, 4):
    stats.append(d[off(u32(a)):off(u32(a)) + 60].split(b"\0")[0].decode())
check("17 AIStat names in the pointer table 0xd1783c..0xd1787c", len(stats) == 17 and all(s.startswith("AIStat_") for s in stats), stats)
strs = {r[1]: r[2] for r in list(csv.reader(open(os.path.join(ROOT, "analysis/strings.tsv")), delimiter="\t"))[1:]}
check("cTrackSearch (SSAITrack) is built by 0x4e78e0, which sits between the helicopter AI strings 'cNemesisHelicopterAIComponent' (0x4e7810) and 'WaitingForPlayerAtLink' (0x4e7a20)",
      callers[0xAE8C90] == {0x4E78E0} and "004e7810" in strs["cNemesisHelicopterAIComponent"] and "004e7a20" in strs["WaitingForPlayerAtLink"]
      and 0x4E7810 < 0x4E78E0 < 0x4E7A20)
fmt = {k.split("|")[-1]: v for k, v in strs.items()}
check("the manager Load (0x5191d0) names 001Default.params, a '%s.params' difficulty file and SSAI/PerCarInfo.params",
      "0051b960" in fmt["SSAI/%s/%s.params"] and "005191d0" in fmt["GameLogic/DifficultyModifiers/001Default.params"]
      and "005191d0" in fmt["GameLogic/DifficultyModifiers/%s.params"] and "005191d0" in fmt["SSAI/PerCarInfo.params"])
check("0x5190c0 builds 'AI/AI_%s.params' (per level) and 0x51b960 'SSAI/%s/%s.params' with '%s-%s' (car-track)",
      "005190c0" in fmt["AI/AI_%s.params"] and "0051b960" in fmt["SSAI/%s/%s.params"] and "0051b960" in fmt["%s-%s"])
check("AI track data: 0x49d850 reads Track.logicinfo, Track.checkpoints, Track.linkorigins, Track.lip; 0x49d490 reads Track.nis",
      all("0049d850" in fmt[f"%s/Track.{e}"] for e in ("logicinfo", "checkpoints", "linkorigins", "lip")) and "0049d490" in fmt["%s/Track.nis"])
hs = {f.split(".")[0] for _dp, _d, fs in out_walk(os.path.join(ROOT, "out")) for f in fs}
lv = ["airport_test_03", "docks", "downtown", "end_sequence", "graveyard", "powerplant", "nem_downtown", "nem_graveyard", "nem_storm",
      "nem_training", "nem_warehouse", "airport"]
subs = [""] + list("abcdef") + lv
cand = set()
for l in lv:
    for x in subs + ["subtracks"]:
        for y in subs:
            for e in ("logicinfo", "checkpoints", "linkorigins", "lip", "nis"):
                cand.add(f"environments/levels/{l}/event/{x}/tracklogic/{y}/track.{e}".replace("//", "/"))
                cand.add(f"event/{x}/tracklogic/{y}/track.{e}".replace("//", "/"))
check("none of the %d candidate paths 'environments/levels/<level>/event/<x>/tracklogic/<y>/track.<ext>' (and without the mount prefix) hashes to an extracted file: the AI track data is NOT found under these patterns" % len(cand),
      len(cand) > 10000 and not any("%08x" % hash_path(c) in hs for c in cand), len(cand))
check("LDC is marked deprecated in the exe: the string 'Error! LDC has been deprecated!' exists", b"LDC has been deprecated" in d)

# ---- 6. data -------------------------------------------------------------------------------------------
R = os.path.join(ROOT, "out/resident")
P = lambda f: params.parse(open(os.path.join(R, f), encoding="latin1").read())[0]["groups"]
files = ["001default", "002hardestppsc", "003hardest", "champ", "elimination"]
G = {f: P(f"gamelogic/difficultymodifiers/{f}.params") for f in files}
names_json = json.load(open(os.path.join(ROOT, "tools/names.json")))
check("the 5 difficulty files and the SSAI/AI data are at paths whose hash is a name resolved in tools/names.json",
      all(names_json.get("%08x" % hash_path(f"gamelogic/difficultymodifiers/{f}.params")) == f"gamelogic/difficultymodifiers/{f}.params" for f in files)
      and names_json.get("%08x" % hash_path("ssai/percarinfo.params")) == "ssai/percarinfo.params"
      and names_json.get("%08x" % hash_path("ssai/evolutionconfig.params")) == "ssai/evolutionconfig.params"
      and names_json.get("%08x" % hash_path("gamelogic/aidriversdatabase/aidriversdatabase.params")) == "gamelogic/aidriversdatabase/aidriversdatabase.params")
check("difficulty files: default/champ/elimination have 7 groups and 82 variables, the two 'hardest' 6 groups and 76",
      all((len(G[f]), sum(len(v) for v in G[f].values())) == (7, 82) for f in ("001default", "champ", "elimination"))
      and all((len(G[f]), sum(len(v) for v in G[f].values())) == (6, 76) for f in ("002hardestppsc", "003hardest")))
check("'hardest' files have no Powerplays/Multipliers group (the 8 leaderboard multipliers are the only difference of group set)",
      {g.split("/")[-1] for g in G["001default"]} - {g.split("/")[-1] for g in G["003hardest"]} == {"Multipliers"})
flat = lambda g: {(a.split("/")[-1], k): v[0] for a, vv in g.items() for k, v in vv.items()}
fd = flat(G["001default"])
diff_el = {k: (fd[k], v) for k, v in flat(G["elimination"]).items() if fd.get(k) != v}
check("elimination differs from default by one variable: 'Distance for any AI ahead of the player to force the minimum skill' 500 -> 550",
      list(diff_el) == [("RaceScript", "Distance for any AI ahead of the player to force the minimum skill")] and list(diff_el.values()) == [(500.0, 550.0)], diff_el)
diff_ch = {k: (fd[k], v) for k, v in flat(G["champ"]).items() if fd.get(k) != v}
check("champ differs from default by 18 variables: 14 of the 'Drivers' distances, 2 multipliers, 2 RaceScript distances",
      len(diff_ch) == 18 and sum(1 for g, _ in diff_ch if g == "Drivers") == 14 and sum(1 for g, _ in diff_ch if g == "Multipliers") == 2
      and sum(1 for g, _ in diff_ch if g == "RaceScript") == 2, len(diff_ch))
h3 = flat(G["003hardest"])
check("'hardest': speed multiplier curve is flat 1.0 (10 points), default's is 0.6 .. 1.0",
      h3[("Driving", "Speed multiplier")] == [1.0] * 10 and fd[("Driving", "Speed multiplier")][0] == 0.6 and fd[("Driving", "Speed multiplier")][-1] == 1.0
      and len(fd[("Driving", "Speed multiplier")]) == 10)
check("'hardest': every Player N Initial/Final Distance is 10000 (the variable maximum); default player 0 is 0/0",
      all(v == 10000.0 for (g, k), v in h3.items() if g == "Drivers") and fd[("Drivers", "Player  0 Initial Distance")] == 0.0)
check("default: AI gaps to the human at start (player 1..7) are -250,-175,-100,-50,0,100,50; at the end -700,-500,-300,-200,-100,50,0",
      [fd[("Drivers", f"Player  {i} Initial Distance")] for i in range(1, 8)] == [-250.0, -175.0, -100.0, -50.0, 0.0, 100.0, 50.0]
      and [fd[("Drivers", f"Player  {i} Final Distance")] for i in range(1, 8)] == [-700.0, -500.0, -300.0, -200.0, -100.0, 50.0, 0.0])
raw = open(os.path.join(R, "gamelogic/difficultymodifiers/001default.params"), encoding="latin1").read()
names = [k for v in G["001default"].values() for k in v]
miss = []
for k in names:
    b = re.sub(r"_(AbscissaMax|OrdinateScale)$", "", k).replace("\\'", "'").encode()
    if re.match(rb"Player\s+\d+ (Initial|Final) Distance$", b):
        continue
    if b not in d:
        miss.append(k)
check("of the 82 default variable names, every one but the 8 'leaderboard position' multipliers occurs as a string in the exe (Player %2d Initial/Final Distance excepted: format strings); the multipliers come from the format 'Powerplay chances multiplier when player is in the %i leaderboard position' (0xbc2e18, owned by the registrar 0x522e20)",
      "00522e20" in strs["Powerplay chances multiplier when player is in the %i leaderboard position"] and len(miss) == 8 and all(m.startswith("Powerplay chances multiplier when player is in the") for m in miss), miss[:3])
check("'Player %2d Initial Distance' / 'Final Distance' are format strings in the exe (0xbc2234, 0xbc2214)",
      d[off(0xBC2234):off(0xBC2234) + 25] == b"Player %2d Initial Distance"[:25] and d[off(0xBC2214):off(0xBC2214) + 23] == b"Player %2d Final Distance"[:23])
check("the difficulty registrar 0x522e20 owns the strings 'Speed multiplier' (0xbc23e0) and 'RaceScript' (0xbc2208)",
      "00522e20" in strs["Speed multiplier"] and "00522e20" in strs["RaceScript"] and sizes[0x522E20] == 5563)

pc = P("ssai/percarinfo.params")
cars = sorted({g.split("/")[3] for g in pc if len(g.split("/")) >= 5})
check("percarinfo.params: 62 cars x (Drift 3 + Driving 3) variables", len(cars) == 62 and len(pc) == 125
      and all(len(pc[f"/SSAI/PerCarInfo/{c}/{s}"]) == 3 for c in cars for s in ("Drift", "Driving")), len(cars))
rng = {(s, k): {(v[1], v[2]) for g, vv in pc.items() if g.endswith("/" + s) for kk, v in vv.items() if kk == k}
       for s in ("Drift", "Driving") for k in pc["/SSAI/PerCarInfo/Musclecar_01/" + s]}
check("the (min, max) of each per-car variable is the same for all 62 cars, except 'Sideways factor' (max 2.0 for 40 cars, 1.0 for 22)",
      all(len(v) == 1 for k, v in rng.items() if k[1] != "Sideways factor") and rng[("Drift", "Sideways factor")] == {(0.0, 1.0), (0.0, 2.0)}
      and sum(1 for c in cars if pc[f"/SSAI/PerCarInfo/{c}/Drift"]["Sideways factor"][2] == 1.0) == 22, rng[("Drift", "Sideways factor")])
check("per-car variable names are the six of the 'Evolution' tool: 3 drift factors, 3 max speeds at 20/40/60 m turn radius",
      sorted(k for (_, k) in rng) == sorted(["Curvature ahead factor", "Distance ahead to check at 180mph", "Sideways factor",
                                             "Max Speed for Turn Radius of 20 meters", "Max Speed for Turn Radius of 40 meters",
                                             "Max Speed for Turn Radius of 60 meters"]))
check("max speeds are monotone in the turn radius for every car (20 m <= 40 m <= 60 m)",
      all(pc[f"/SSAI/PerCarInfo/{c}/Driving"]["Max Speed for Turn Radius of 20 meters"][0]
          <= pc[f"/SSAI/PerCarInfo/{c}/Driving"]["Max Speed for Turn Radius of 40 meters"][0]
          <= pc[f"/SSAI/PerCarInfo/{c}/Driving"]["Max Speed for Turn Radius of 60 meters"][0] for c in cars))
ov = []
for dp, _d, fs in out_walk(os.path.join(ROOT, "out")):
    for f in fs:
        p = os.path.join(dp, f)
        with open(p, "rb") as fh:
            if fh.read(30).startswith(b"!directory: /SSAI/PerCarInfo/"):
                ov.append(p)
ovc = {}
for p in ov:
    ovc.setdefault(params.parse(open(p, encoding="latin1").read())[0]["root"].split("/")[3], []).append(p)
check("per car-and-track override files: 47 files, 20 cars, 1 to 5 per car, all cars among the 62 of percarinfo.params",
      len(ov) == 47 and len(ovc) == 20 and set(ovc) <= set(cars) and 1 <= min(map(len, ovc.values())) and max(map(len, ovc.values())) == 5,
      (len(ov), len(ovc)))
dr = P("gamelogic/aidriversdatabase/aidriversdatabase.params")
gd = [k for k in dr if re.fullmatch(r"/AIDriversDatabase/\w+/[^/]+", k)]
skills = {}
for k in gd:
    skills.setdefault(k.split("/")[2], []).append(dr[k]["DriverSkill"][0])
check("AI drivers database: 28 championship drivers and 92 generic drivers, DriverSkill only in {0.2, 0.4, 0.6, 0.8}",
      {k: len(v) for k, v in skills.items()} == {"ChampionshipDrivers": 28, "GenericDrivers": 92}
      and all(set(v) <= {0.2, 0.4, 0.6, 0.8} for v in skills.values()))
champ = [k for k in gd if "/ChampionshipDrivers/" in k]
byname = {}
for k in champ:
    byname.setdefault(dr[k]["Name"][0], []).append(dr[k]["DriverSkill"][0])
check("championship rivals: 7 names (RIGG, BRAWN, THE HAMMER, TORPEDO, LIVE WIRE, RAPTOR, VIXEN) x 4 skill tiers 0.2/0.4/0.6/0.8, with negative race numbers -1..-7",
      sorted(n.strip("'") for n in byname) == sorted(["RIGG", "BRAWN", "THE HAMMER", "TORPEDO", "LIVE WIRE", "RAPTOR", "VIXEN"])
      and all(sorted(v) == [0.2, 0.4, 0.6, 0.8] for v in byname.values())
      and {dr[k + "/VehicleDesc"]["Number"][0] for k in champ} == set(range(-7, 0)), byname)
vd = [dr[k + "/VehicleDesc"] for k in gd]
check("in all 120 drivers the 19 'Level for Achievement NN' fields are 0: the field is unused data",
      len(vd) == 120 and all(v[f"Level for Achievement {i:02d}"][0] == 0 for v in vd for i in range(19)))
veh = {dr[k + "/VehicleDesc"]["Vehicle Name"][0] for k in gd if k + "/VehicleDesc" in dr}
check("drivers' vehicles: 39 distinct names, all of them cars of percarinfo.params", len(veh) == 39 and veh <= set(cars), sorted(veh - set(cars)))
ev = P("ssai/evolutionconfig.params")
tests = [k for k in ev if re.search(r"/Test\d+$", k)]
vars_ = {re.sub(r"/Test\d+$", "", k) for k in tests}
check("EvolutionConfig: 6 variables x 8 test slots = 48 'TestN' groups, the variables are the 6 per-car ones",
      len(tests) == 48 and len(vars_) == 6 and {v.split("/")[-1] for v in vars_} == {k for (_, k) in rng})
validn = sum(1 for k in tests if ev[k].get("Valid", (False,))[0] is True)
check("EvolutionConfig: only 15 of the 48 test slots are marked Valid (the others are unused)", validn == 15, validn)
rs = []
for dp, _d, fs in out_walk(os.path.join(ROOT, "out")):
    for f in fs:
        p = os.path.join(dp, f)
        with open(p, "rb") as fh:
            if fh.read(11) != b"!directory:":
                continue
        t = open(p, encoding="latin1").read()
        if "/RaceSetup/DCB/AI Skill:" in t:
            rs.append(re.findall(r"'0[1-4];[^']*' = ([\d.]+)", t.split("/RaceSetup/DCB/AI Skill:")[1].split("\n\n")[0]))
check("RaceSetup 'DCB/AI Skill' (initial min/max limit, final min/max limit): 14 files, 5 distinct 4-tuples, values in [0,1], not ordered min<=max (so they are not plain ranges)",
      len(rs) == 14 and len({tuple(x) for x in rs}) == 5 and all(len(x) == 4 and all(0 <= float(y) <= 1 for y in x) for x in rs)
      and any(float(x[2]) > float(x[3]) for x in rs), sorted({tuple(x) for x in rs}))
dcb = P("gamelogic/racesetupstatic.params")
check("RaceSetupStatic DCB: Easy 0.55, Medium 0.8, Hard 1.1 and 'Max Player DCB allowed' 0.55",
      [dcb["/RaceSetupStatic/DCB/Difficulty Choice"][k][0] for k in ("Easy", "Medium", "Hard")] == [0.55, 0.8, 1.1]
      and dcb["/RaceSetupStatic/DCB"]["Max Player DCB allowed"][0] == 0.55)
check("DCB increments per leaderboard position (Race): +0.03 for 1st down to -0.075 for 8th, linear steps of 0.015",
      [round(dcb["/RaceSetupStatic/DCB/Race"][f"Player DCB increment for leaderboard position {i}"][0], 3) for i in range(1, 9)]
      == [0.03, 0.015, 0.0, -0.015, -0.03, -0.045, -0.06, -0.075])
done()
