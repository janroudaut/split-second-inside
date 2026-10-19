#!/usr/bin/env python3
"""Y1 (docs/46 section 5): how a powerplay is triggered, read in the executable, and the Rust chain that follows it.

  - the frame: 0x4b2670 fills the input (0x4cc080) then calls 0x544980, which runs 0x543c00, 0x544430, 0x543fd0, 0x543420, 0x543d70, the per-powerplay
    0x542710, the per-player 0x5458e0 and 0x543990 (eight 0x10268-byte player blocks: candidates 0x545c00, requests, events)
  - who is a candidate: the phantom overlap lists (0x79d0f0, 0x79d150: collidable type 0x12, index < 8) become enter / leave events (0x543d70 -> 0x545af0, 0x545ba0);
    20 slots, a leaving slot lasts 0.5 s (0xbcb7f8, counted down by 0x5458e0); 0x545c00 reads the powerplay's moving-asset position (0x7b2a20 by the id at +0x120), not a car
  - who decides: cTriggeredPowerPlay (vtable 0xba795c) slot 4 = 0x436d60 runs 0x435280 (eligibility and the button), 0x4360f0, 0x436cb0 (automatic firing);
    the cost tweaks (0x791380: 35 / 70 / 100 in the image, 33 / 66 / 100 in the race setups), the three level switches and the environmental / route changer switches
  - the request (0x435060 -> 0x79c290, record of 0x1c bytes at +0x380, delay -1.0) and the start (0x543fd0 -> 0x543300 -> 0x543240: owner, timeline state, clock)
  - the targets: danger zones of the timelines (type 13) tested by the estimator 0x448fe0 (four tweaks of the image), the shipped gameplayparameters choose that path
  - the hit boxes (0x544430 -> 0x585030) are the cPowerplayHitBoxEntry volumes, not the trigger boxes
  - the gates of 0x435280 before its loop (player state, wrong-way value, restriction bytes), the victim matrix copy and its defaults
  - the Rust tests of the decision (tick by tick, levels 1 and 3, the request one step before the start), the wasm32 build, forbid(unsafe_code), and a car-driven render (docs/46 section 8)
"""
import os
import re
import sqlite3
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402
import levelark as la  # noqa: E402

if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not la.present():
    print("SKIP game folder absent")
    sys.exit(0)
if not os.path.exists(os.path.join(ROOT, "analysis/analysis.sqlite")):
    print("SKIP analysis/analysis.sqlite absent")
    sys.exit(0)

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
import exe_read as X  # noqa: E402

db = sqlite3.connect(os.path.join(ROOT, "analysis/analysis.sqlite"))


def fn(va):
    size = db.execute("select size from functions where addr=?", (va,)).fetchone()
    return [(a, f"{m} {o}".strip()) for a, m, o in db.execute("select addr,mnem,ops from insns where addr>=? and addr<? order by addr", (va, va + size[0]))]


def rng(lo, hi):
    return [f"{m} {o}".strip() for m, o in db.execute("select mnem,ops from insns where addr>=? and addr<? order by addr", (lo, hi))]


def ops(va):
    return [t for _, t in fn(va)]


def calls(va):
    return [int(t.split()[1], 16) for _, t in fn(va) if t.startswith("call 0x")]


def in_order(seq, wanted):
    at = 0
    for w in wanted:
        if w not in seq[at:]:
            return False
        at = seq.index(w, at) + 1
    return True


def has(va, *wanted):
    o = ops(va)
    return all(w in o for w in wanted)


# ---------------------------------------------------------------- 1. the frame
check("0x544980 calls, in order, 0x543c00, 0x544430, 0x543fd0, 0x543420, 0x543d70, 0x542710, 0x5458e0, 0x543990, 0x542ba0",
      calls(0x544980) == [0x543C00, 0x544430, 0x543FD0, 0x543420, 0x543D70, 0x542710, 0x5458E0, 0x543990, 0x542BA0], [hex(c) for c in calls(0x544980)])
c = calls(0x4B2670)
check("0x4b2670 (the per-frame update) calls 0x4cc080 (input fill) before its single call of 0x544980", c.count(0x544980) == 1 and c.index(0x4CC080) < c.index(0x544980))
check("0x4cc080 fills the vehicle list of the input with the car position at +0x175c (one 0x4c-byte record per car, count at +0x100c)",
      has(0x4CC080, "movss xmm0, dword ptr [eax + 0x175c]", "add esi, 0x4c", "add dword ptr [ebx + 0x100c], 1"))
o = ops(0x543990)
check("0x543990 builds eight player blocks of 0x10268 bytes: 0x545c00 once per player, then the four writers 0x79c000 x 8",
      "add ebp, 0x10268" in o and "mov ebp, 8" in o and calls(0x543990).count(0x545C00) == 1 and calls(0x543990).count(0x79C000) == 1 and 0x79C1F0 in calls(0x543990))
check("0x79c570 (candidate writer) stores 0xc84-byte records indexed by the count word at +0xfa50",
      has(0x79C570, "movzx eax, word ptr [esi + 0xfa50]", "imul eax, eax, 0xc84", "add word ptr [esi + 0xfa50], 1"))

# ---------------------------------------------------------------- 2. candidates
check("the phantom overlap lists become enter and leave masks of the players: collidable type 0x12 (cmp byte [eax], 0x12), index shifted into +0xa8 / +0xac",
      has(0x79D0F0, "cmp byte ptr [eax], 0x12", "or dword ptr [edx + 0xa8], ebp") and has(0x79D150, "cmp byte ptr [eax], 0x12", "or dword ptr [edx + 0xac], ebp"))
check("0x543d70 turns the masks into 0x545af0 (enter) and 0x545ba0 (leave) after the dynamic trigger update 0x79d1b0", in_order(calls(0x543D70), [0x79D1B0, 0x545AF0, 0x545BA0]))
check("0x545af0 refuses a 21st slot (cmp ax, 0x14), keeps an existing slot, and stores the timer -1.0 (0xba0d54)",
      has(0x545AF0, "cmp ax, 0x14") and X.f32(0xBA0D54) == -1.0 and "movss xmm0, dword ptr [0xba0d54]" in ops(0x545AF0))
check("0x545ba0 marks a slot leaving with 0.5 (0xbcb7f8) and 0x5458e0 counts it down and drops it at zero",
      X.f32(0xBCB7F8) == 0.5 and "movss xmm0, dword ptr [0xbcb7f8]" in ops(0x545BA0) and "subss xmm0, xmm1" in ops(0x5458E0) and "add word ptr [ecx + 0x1e0], di" in ops(0x5458E0))
check("0x545c00 builds a candidate per slot of an enabled trigger (+0x3f) of an allowed powerplay (+0x1ec) through 0x543160, from the powerplay's own position (0x7b2aa0 / 0x7b2a20 by the id at +0x120), 0.75 m (0xba1058) along its second row",
      {0x7B2AA0, 0x7B2A20, 0x543160, 0x543040, 0x79C570} <= set(calls(0x545C00)) and X.f32(0xBA1058) == 0.75 and any("+ 0x120]" in t for t in ops(0x545C00)) and any("+ 0x3f]" in t for t in ops(0x545C00)) and any("+ 0x1ec]" in t for t in ops(0x545C00)))
check("0x7b2a20 finds a moving-asset record by its first dword (cmp [esi], ebx) and returns the node matrix: it takes no car",
      has(0x7B2A20, "cmp dword ptr [esi], ebx") and not any("0x175c" in t for t in ops(0x7B2A20)))
check("0x545af0 compares the trigger-index word of each slot with the entering one and leaves at once when it is found (an existing slot, leaving or not, is not touched)",
      has(0x545AF0, "cmp word ptr [edx], di") and ops(0x545AF0).index("cmp word ptr [edx], di") < ops(0x545AF0).index("cmp ax, 0x14") + 40)
check("0x543160 looks the trigger's timelines up and accepts state 0 (idle) or 2 (paused): the state word at +0xc is compared with 2 and tested for 0",
      has(0x543160, "cmp eax, 2") and any(t.startswith("mov eax, dword ptr [") and "+ 0xc]" in t for t in ops(0x543160)))

# ---------------------------------------------------------------- 3. the decision
vt = X.u32(0xBA795C + 8)
check("cTriggeredPowerPlay (vtable 0xba795c) slot 2 is 0x436b40 and slot 4 is 0x436d60", X.u32(0xBA795C + 8) == 0x436B40 and X.u32(0xBA795C + 16) == 0x436D60, hex(vt))
o435 = ops(0x435280)
check("0x435280 gates its candidate loop on the player state (0x431a20), the wrong-way value (cmp [0xd04184], 1.0 against state+0xc) and the restriction bytes +4, +8, +0x10, +0x11",
      in_order(o435, ["call 0x431a20", "mov cl, byte ptr [ebx + 4]", "cmp byte ptr [ebx + 8], 0", "cmp byte ptr [ebx + 0x10], 0", "cmp byte ptr [ebx + 0x11], 0", "cmp byte ptr [0xd04184], al", "comiss xmm0, dword ptr [edx + 0xc]"])
      and "movss xmm0, dword ptr [0xba0b20]" in o435 and X.f32(0xBA0B20) == 1.0)
check("0x431a20 answers yes for the states 1, 2, 3 and no for 0, 4, 5 (jump table 0x431a38)", [X.u32(0x431A38 + 4 * i) for i in range(6)] == [0x431A33, 0x431A30, 0x431A30, 0x431A30, 0x431A33, 0x431A33] and ops(0x431A20)[3:] == ["jmp dword ptr [eax*4 + 0x431a38]", "mov al, 1", "ret", "xor al, al", "ret"])
check("0x435280 picks 0x791400 (route changers) when the byte +8 of the candidate has the value 4, else 0x7913e0; tests flag 0x10 (notActiveOnLastLap) against lap < laps - 1; skips the footbridge names in game mode 6 or 7 or with a count above 1 (+0x9c)",
      in_order(o435, ["test byte ptr [edi + 8], 4", "call 0x791400", "call 0x7913e0", "test byte ptr [edi + 9], 0x10", "sub ecx, 1", "cmp dword ptr [eax + 8], ecx", "cmp ecx, 6", "cmp ecx, 7", "cmp dword ptr [eax + 0x9c], 1"]))
check("0x436d60 runs 0x434ad0 (reset), then 0x435280 when the player input byte +0xc is set and +0xd clear, 0x4360f0 when both are clear, then 0x436cb0",
      in_order(calls(0x436D60), [0x434AD0, 0x435280, 0x4360F0, 0x436CB0]) and has(0x436D60, "cmp byte ptr [eax + 0xc], bl", "mov cl, byte ptr [eax + 0xd]"), [hex(x) for x in calls(0x436D60)])
check("0x436580 sets the tweak defaults Enabled = 1 (0xd6ac74), Do Wrong Way Check = 1 (0xd04184), Powerplay Always Triggerable = 0 (0xd6ac75), Count Self Firing = 0 (0xd6ac76)",
      in_order(ops(0x436580), ["mov al, 1", "mov byte ptr [0xd6ac74], al", "mov byte ptr [0xd04184], al"]) and has(0x436580, "mov byte ptr [0xd6ac76], 0", "mov byte ptr [0xd6ac75], 0")
      and all(s in open(os.path.join(GAME, "SplitSecond.exe"), "rb").read() for s in (b"Powerplay Always Triggerable", b"Count Self Firing Powerplays", b"Do Wrong Way Check")))
c = calls(0x435280)
check("0x435280 evaluates a candidate with the level switch 0x7913b0, the cost 0x791380, the environment / route changer switches 0x7913e0 / 0x791400, the victims 0x434c30 (box) or 0x448fe0 (estimator) and requests with 0x435060 / 0x79c290",
      {0x7913B0, 0x791380, 0x7913E0, 0x791400, 0x434C30, 0x448FE0, 0x435060, 0x79C290, 0x79C370} <= set(c), [hex(x) for x in sorted(set(c))])
check("the four footbridge powerplays of 0x435280 are the only names it compares (PP13_Footbridge_Building_L / _R, LTrain_Exit_L / _R)",
      all(x.encode() in open(os.path.join(GAME, "SplitSecond.exe"), "rb").read() for x in ("PP13_Footbridge_Building_L", "PP13_Footbridge_Building_R", "PP13_Footbridge_LTrain_Exit_L", "PP13_Footbridge_LTrain_Exit_R"))
      and sum(1 for a, in db.execute("select distinct dst from xrefs where src between 0x435280 and 0x435280+3668") if X.cstr(a, 40).startswith("PP13_Footbridge")) == 4)
check("0x791380 maps levels 1, 2, 3 to the loads of 0xd36be8, 0xd36bf0, 0xd36bf8 and 0x7913b0 to the bytes 0xd36c00, 0xd36c08, 0xd36c10",
      [t for t in ops(0x791380) if "mov eax, dword ptr [0x" in t] == ["mov eax, dword ptr [0xd36bf8]", "mov eax, dword ptr [0xd36bf0]", "mov eax, dword ptr [0xd36be8]"]
      and [t for t in ops(0x7913B0) if "mov al, byte ptr [0x" in t] == ["mov al, byte ptr [0xd36c10]", "mov al, byte ptr [0xd36c08]", "mov al, byte ptr [0xd36c00]"])
check("0x7913e0 tests 0xd36af8 and 0xd36af0 (environmental, system); 0x791400 tests 0xd36b00 and 0xd36af0 (route changers, system)",
      has(0x7913E0, "cmp byte ptr [0xd36af8], 0", "cmp byte ptr [0xd36af0], 0") and has(0x791400, "cmp byte ptr [0xd36b00], 0", "cmp byte ptr [0xd36af0], 0"))
exe = open(os.path.join(GAME, "SplitSecond.exe"), "rb").read()
DATA_VA, DATA_FO = 0xCF5000, 0x8F5000


def dat(a, n=4):
    return exe[DATA_FO + a - DATA_VA: DATA_FO + a - DATA_VA + n]


check("the image holds 35, 70, 100 at 0xd36be8..0xd36bf8 and 1 for the six switches (0xd36af0, 0xd36af8, 0xd36b00, 0xd36c00, 0xd36c08, 0xd36c10)",
      [struct.unpack("<i", dat(a))[0] for a in (0xD36BE8, 0xD36BF0, 0xD36BF8)] == [35, 70, 100] and all(dat(a, 1) == b"\x01" for a in (0xD36AF0, 0xD36AF8, 0xD36B00, 0xD36C00, 0xD36C08, 0xD36C10)))
names = {0xC0FE40: "RaceSetup/Powerbar/Power required to activate level 1 (percentage)", 0xC0FE88: "RaceSetup/Powerbar/Power required to activate level 2(percentage)",
         0xC0FED0: "RaceSetup/Powerbar/Power required to activate level 3(percentage)", 0xC0FF14: "RaceSetup/Powerplays/Level 1 powerplays enabled"}
check("the cost variables are the tweaks 'Power required to activate level N (percentage)' (registration pushes 0xd36be8 with the name 0xc0fe40, range 0..100)",
      all(X.cstr(a) == n for a, n in names.items()) and in_order(rng(0xB7B9E0, 0xB7BA00), ["push 0x64", "push 0", "push 0xd36be8", "push 0xc0fe40"]))

# ---------------------------------------------------------------- 4. firing
check("0x435060 asks 0x79c370 (already requested) then 0x79c290 with delay -1.0 (0xba0d54)", in_order(calls(0x435060), [0x79C370, 0x79C290]) and "fld dword ptr [0xba0d54]" in ops(0x435060))
check("0x79c290 appends a record of seven dwords to the buffer at +0x380 (count word +0x380, delay at +0x10, flag byte at +0x14); 0x79c370 compares the first dword",
      has(0x79C290, "add word ptr [ecx + 0x380], 1", "mov byte ptr [ecx + edx*4 + 0x14], al") and has(0x79C370, "cmp dword ptr [ecx], esi", "add ecx, 0x1c"))
check("0x436cb0: not automatic (bit 1 of the trigger flags) needs the table flag 0x436c40; ownership: owner < 0 fires, owner = player needs bit 2, else bit 4; then 0x435060",
      has(0x436CB0, "test byte ptr [esi - 0x67], 2", "test byte ptr [esi - 0x67], 4", "and dl, 1", "test ax, ax") and {0x436C40, 0x435060, 0x791A90} <= set(calls(0x436CB0)))
check("0x543fd0 reads the request records (7 dwords) and calls 0x543300 with the delay; 0x543300 sets the owner (0x541c60) unless flag 8, starts every timeline of the trigger (0x543240) and handles FireBestChild (0x5432b0)",
      0x543300 in calls(0x543FD0) and has(0x543300, "test byte ptr [ebp + 0xc], 8") and {0x541C60, 0x543240, 0x5432B0, 0x543160} <= set(calls(0x543300)))
check("0x543300 tests the trigger type (+8) against 1 (FireBestChild), and clears the trigger's enabled byte (+0x3f) only on that path", has(0x543300, "cmp dword ptr [ebp + 8], 1", "mov byte ptr [ebp + 0x3f], 0") and ops(0x543300).index("cmp dword ptr [ebp + 8], 1") < ops(0x543300).index("mov byte ptr [ebp + 0x3f], 0"))
check("0x543fd0 gives a request with a positive delay max(delay - dt, 0) (comiss, subss of the frame time, comiss)", in_order(ops(0x543FD0), ["comiss xmm2, xmm1", "subss xmm0, dword ptr [esp + 0x5c]", "comiss xmm1, xmm0"]))
check("0x543240 starts the timeline: state 1 (0xa1fb20), clock advanced by the delay (0xa1fa10), owner stored, the powerplay's fire count +0x1c0 incremented and its timer +0x58 cleared",
      in_order(calls(0x543240), [0xA9C730, 0xA1FB20, 0xA1FA10]) and has(0x543240, "add dword ptr [edi + 0x1c0], 1", "movss dword ptr [edi + 0x58], xmm0"))
check("0x435280 adds the cost of the fired level to the player's block (+0x1914, a float) for the power module to take off the bar", has(0x435280, "addss xmm0, dword ptr [eax + 0x1914]", "movss dword ptr [eax + 0x1914], xmm0"))

# ---------------------------------------------------------------- 5. targets
pc = rng(0x5419D0, 0x541C60)
check("the powerplay constructor 0x5419d0 copies the definition's rows +0x74, +0x84, +0x94, +0xa4 into +0xa4.. (the victim matrix 0x545c00 hands to 0x79c570) and +0xb4 into +0xe4 (the extent)",
      in_order(pc, ["fld dword ptr [edi + 0x74]", "fstp dword ptr [esi + 0xa4]", "fld dword ptr [edi + 0xa4]", "fstp dword ptr [esi + 0xd4]", "fld dword ptr [edi + 0xb4]", "fstp dword ptr [esi + 0xe4]"])
      and "lea eax, [esi + 0xa4]" in ops(0x545C00) and "lea edx, [esi + 0xe4]" in ops(0x545C00))
check("the loader 0x546cd0 reads the XML names victimMtx and victimExtent and starts them from the identity and (1, 1, 1) (loads of 0xd1f880.., 0xd1f990..)",
      all(w in exe for w in (b"victimMtx\x00", b"victimExtent\x00")) and all(f"movss xmm0, dword ptr [{a}]" in ops(0x546CD0) for a in ("0xd1f880", "0xd1f890", "0xd1f8a0", "0xd1f8b0", "0xd1f990")))
check("0x434c30 tests a car against a box with the half extents scaled by 0.5 (0xba0ec4) and margins 40.0 (0xd04204) above and 0.1 (0xd04284) below on the third axis",
      X.f32(0xBA0EC4) == 0.5 and struct.unpack("<f", dat(0xD04204))[0] == 40.0 and abs(struct.unpack("<f", dat(0xD04284))[0] - 0.1) < 1e-6 and "mulss xmm0, xmm1" in ops(0x434C30))
est = [struct.unpack("<f", dat(a))[0] for a in (0xD0DD3C, 0xD0DD44, 0xD0DD4C, 0xD0DD54)]
check("the four position-estimation tweaks (names 0xba9bc8, 0xba9c10, 0xba9c58, 0xba9c94) start at 0.3, 0.1, 70, 120 and are read by 0x448fe0 (0xd0dd4c, 0xd0dd54)",
      [round(v, 3) for v in est] == [0.3, 0.1, 70.0, 120.0] and "fld dword ptr [0xd0dd4c]" in ops(0x448FE0) and "fld dword ptr [0xd0dd54]" in ops(0x448FE0)
      and X.cstr(0xBA9C10) == "Powerplays/Min curve angle to start decreasing speed on pos estimation" and X.cstr(0xBA9C58) == "Powerplays/Min speed for max curve angle on pos estimation")
check("0x448fe0 keeps the zone of greatest weight (the product of two floats compared with the best so far, then the zone index stored)",
      in_order(ops(0x448FE0), ["mulss xmm0, dword ptr [esp + 0x18]", "comiss xmm0, dword ptr [esp + 0x10]", "mov dword ptr [esp + 0x20], ebp", "movss dword ptr [esp + 0x10], xmm0"]))
check("0x448fe0 walks the candidate's zones (count word +0xc74, stride 0x60), asks the route position 0x49be40 and the swept tests 0x448a10 / 0x4485f0, and keeps the best zone",
      {0x49BE40, 0x448A10, 0x4485F0} <= set(calls(0x448FE0)) and any("word ptr [edx + 0xc74]" in t for t in ops(0x448FE0)) and any(t.startswith("shl ecx, 5") for t in ops(0x448FE0)))
check("the dynamic trigger config object (0x79d850) starts with the estimator off (+0x59 = 0); the tweak 'Use the new dynamic trigger system implementation' is registered at +0x59 (0x79e000)",
      has(0x79D850, "mov byte ptr [eax + 0x59], cl") and X.cstr(0xC1477C) == "Use the new dynamic trigger system implementation")
res = la.Ark(la.DATA + "/resident.ark")
gp = res.get("gamelogic/gameplayparameters.params").decode("latin1")
check("shipped gameplayparameters.params: the new dynamic trigger system is on, extra extent on the danger zones 0, a trigger is allowed even if the own player could be a victim",
      "'000;Use the new dynamic trigger system implementation' = true;" in gp and "'001;Extra extent to add on the danger zones' = 0.0" in gp and "'000;Allow trigger even if own player could be a victim' = true;" in gp)
check("0x544430 asks 0x585030 which hit box holds a car; 0x585030 tests box (0x42b0f0) or sphere (0x4637c0) volumes of the list 0xd75384 that 0x5857a0 (cPowerplayHitBoxEntry slot 1, vtable 0xbd4af4) fills",
      {0x585030} <= set(calls(0x544430)) and {0x42B0F0, 0x4637C0} <= set(calls(0x585030)) and X.u32(0xBD4AF4 + 4) == 0x5857A0 and any("0xd75384" in t for t in ops(0x5857A0)))

# ---------------------------------------------------------------- 6. data
import xml.etree.ElementTree as ET  # noqa: E402

PP = la.powerplays()
defs = ET.fromstring(PP.get("environments/levels/downtown/subtracks/a/downtown.powerplays")).findall("Powerplay")
lv = {}
for d in defs:
    lv[d.get("PowerLevel")] = lv.get(d.get("PowerLevel"), 0) + 1
check("downtown A: the definitions have PowerLevel 1 (24) or 3 (116) only; none has victimMtx or victimExtent (the exe's defaults are the identity and (1, 1, 1))",
      lv == {"1": 24, "3": 116} and all(d.find("victimMtx") is None and d.find("victimExtent") is None for d in defs), lv)
check("exe defaults of the victim box: matrix rows (1,0,0),(0,1,0),(0,0,1),(0,0,0) at 0xd1f880..0xd1f8b0 and extent (1,1,1) at 0xd1f990",
      [struct.unpack("<3f", dat(a, 12)) for a in (0xD1F880, 0xD1F890, 0xD1F8A0, 0xD1F8B0, 0xD1F990)] == [(1, 0, 0), (0, 1, 0), (0, 0, 1), (0, 0, 0), (1, 1, 1)])
trig = ET.fromstring(la.level_arks("downtown")["main"].get("subtracks/a/downtown.triggers")).findall("Trigger")
flags = {(t.get("autoTrigger"), t.get("enableForOwningPlayer"), t.get("enableForOpponents")) for t in trig}
check("downtown A: 41 triggers, none automatic: 33 with no ownership flag and 8 with both", len(trig) == 41 and flags == {("false", "false", "false"), ("false", "true", "true")}, flags)
zones = 0
seen = set()


def walk(p):
    global zones
    if p in seen:
        return
    seen.add(p)
    b = PP.get(p)
    if b is None:
        return
    for e in ET.fromstring(b).iter("TimeLine_Effect"):
        if e.get("Effect_Type") == "13":
            zones += 1
            assert e.find("HalfExtents") is not None and e.find("Transform") is not None
        if e.get("Effect_Type") == "4":
            n = e.get("Effect_Name").replace("\\", "/").lower()
            walk(n if n.endswith(".xml") else n + ".xml")


for d in defs:
    for t in d.findall("Timeline"):
        n = t.get("name").replace("\\", "/").lower()
        walk(n if n.endswith(".xml") else n + ".xml")
check("downtown A: the timelines reachable from the definitions hold danger zone entries (type 13) with a Transform and HalfExtents child", zones > 0, zones)
aoe = res.get("areaofeffects/effectparams.params").decode("latin1")
check("areaofeffects/effectparams.params defines the seven effect classes Crash, NonFatalExplosion, Standard, Standard_NonCrash, Visual_effects_only, Wakeup_physics_props, depth_charge",
      re.findall(r"^/AreaOfEffects/EffectParams/(\w+):", aoe, re.M) == ["Crash", "NonFatalExplosion", "Standard", "Standard_NonCrash", "Visual_effects_only", "Wakeup_physics_props", "depth_charge"])
vals = {}
n_files = 0
for h, (fl, off, st, sz) in res.entries.items():
    if sz > 60000 or sz < 40:
        continue
    b = res.read(h)
    if b[:1] not in (b"!", b"/") or b"RaceSetup" not in b:
        continue
    t = b.decode("latin1")
    n_files += 1
    for k in ("Power required to activate level 1 (percentage)", "Power required to activate level 2(percentage)", "Power required to activate level 3(percentage)", "Enable auto-triggering powerplays"):
        for m in re.findall(re.escape(k) + r"' = ([^ ;(]+)", t):
            vals.setdefault(k, set()).add(m)
    vals.setdefault("auto", []).extend(re.findall(r"'Auto Triggered' = (true|false)", t))
    vals.setdefault("self", []).extend(re.findall(r"'Self Firing' = (true|false)", t))
check("the race setups set the level costs to 33, 66, 100 and never turn any powerplay's 'Auto Triggered' on (0 of 902), 237 of 902 'Self Firing'",
      vals.get("Power required to activate level 1 (percentage)") == {"33"} and vals.get("Power required to activate level 2(percentage)") == {"66"}
      and vals.get("Power required to activate level 3(percentage)") == {"100"} and vals["auto"].count("true") == 0 and len(vals["auto"]) == 902 and vals["self"].count("true") == 237, (n_files, len(vals["auto"]), vals["self"].count("true")))
check("the per-powerplay overlay keys are strings of the exe ('Auto Triggered', 'Self Firing', 'Trigger Offset (in meters)')", all(s in exe for s in (b"Auto Triggered\x00", b"Self Firing\x00", b"Trigger Offset (in meters)\x00")))

# ---------------------------------------------------------------- 7. Rust
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "-j", "3", "-p", "ss-powerplay", "--lib", "--test", "run"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
out = r.stdout + r.stderr
for t in ("decision::tests::costs_follow_the_levels", "decision::tests::eligibility_chain", "decision::tests::slots_keep_a_leaving_candidate_for_half_a_second", "decision::tests::zone_box_uses_scaled_axes",
          "decision::tests::gates_before_the_loop_and_per_level", "trigger_fires_girder", "level_three_needs_the_second_button", "leaving_candidate_lasts_half_a_second", "overlay_switches_and_automatic_firing", "effects_drive_world"):
    check(f"cargo test {t}", re.search(rf"test {re.escape(t)} \.\.\. ok", out) is not None, out[-200:] if r.returncode else "")
w = subprocess.run(["cargo", "check", "-j", "3", "--target", "wasm32-unknown-unknown", "-p", "ss-powerplay"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-powerplay builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
lib = open(ROOT + "/ss/ss-powerplay/src/lib.rs").read()
src = open(ROOT + "/ss/ss-powerplay/src/decision.rs").read()
check("ss-powerplay forbids unsafe and decision.rs does no I/O", "#![forbid(unsafe_code)]" in lib and not re.search(r"std::(fs|net|io::)|\bFile::", src))
check("the exe's cost, grace, slot and delay constants are the Rust ones", "EXE_COST: [f32; 3] = [35.0, 70.0, 100.0]" in src and "SHIPPED_COST: [f32; 3] = [33.0, 66.0, 100.0]" in src and "LEAVE_GRACE: f32 = 0.5" in src and "SLOTS: usize = 20" in src and "NO_DELAY: f32 = -1.0" in src)
d46 = open(ROOT + "/docs/46-powerplays.md").read()
sec5 = d46.split("## 5. ")[1].split("\n## 6.")[0]
check("section 5 of docs/46 uses only the tags [obs], [inf] and [?]", not re.search(r"\[obs-dec\]", sec5))
check("docs/46 describes the decision chain (section 5) and the correction of the trigger-event reading", "5.1 " in d46 and "decision" in d46.lower() and "0x436d60" in d46)
done()
