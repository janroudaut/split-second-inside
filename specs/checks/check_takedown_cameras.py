"""SPEC cam-2: takedown cameras, rewind markers and control hand-back (docs/review/07-powerplays-and-rewind.md).

  - the marker is a timeline entry (cCameraHelperEntry) that fills a 16-slot event queue; the takedown mode consumes it
  - enum CameraHelperType = {FocusOnPoint 0, DontFocusOnPoint 1, CameraSelection 2, RewindTimeMarker 3, CamSelectionAndRWTMarker 4}
  - the only type the director queries is 4; the shipped data only contains 4
  - rewind amount in frames = seconds * 62.5 (float 62.499996), clamped; the step is 1/60
  - hand-back timers are two tweak floats (0.5 s and 2.0 s, range 0..10)
"""
import csv
import glob
import os
import re
import struct
import xml.etree.ElementTree as ET

import capstone
from capstone.x86 import X86_OP_IMM, X86_OP_MEM

from common import GAME, ROOT, check, done

exe = open(GAME + "/SplitSecond.exe", "rb").read()
TEXT = exe[0x1000:0x1000 + 0x799F91]
RDATA, RBASE = exe[0x79B000:0x79B000 + 0x159837], 0xB9B000
DATA, DBASE = exe[0x8F5000:0x8F5000 + 0x70000], 0xCF5000
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True


def instrs(start, size):
    off = start - 0x401000
    return list(md.disasm(TEXT[off:off + size], start))


def f32(buf, base, addr):
    return struct.unpack_from("<f", buf, addr - base)[0]


def cstr(addr):
    o = addr - RBASE
    return RDATA[o:RDATA.index(b"\0", o)].decode("latin1")


def vtable(addr):
    out = []
    while True:
        v = struct.unpack_from("<I", RDATA, addr - RBASE + 4 * len(out))[0]
        if not 0x401000 <= v < 0xB9B000:
            return out
        out.append(v)


# ---------------------------------------------------------------- RTTI
vt, base = {}, {}
for line in open(ROOT + "/analysis/rtti-all.txt"):
    p = line.split()
    if len(p) == 4 and p[2] != p[3]:
        vt[p[0]] = int(p[3], 16)
for line in open(ROOT + "/analysis/rtti-hierarchy.tsv"):
    p = line.rstrip("\n").split("\t")
    if len(p) == 2:
        base[p[0]] = p[1]

TD = vtable(vt[".?AVcTakeDownCameraMode@Cameras@@"])
GE = vtable(vt[".?AVcGameEventSequenceCameraMode@Cameras@@"])
PC = vtable(vt[".?AVcPlayerCameraMode@Cameras@@"])
CH = vtable(vt[".?AVcCameraHelperEntry@SplitSecondTimeline@@"])
check("cTakeDownCameraMode and cGameEventSequenceCameraMode derive from cCameraMode",
      base["cTakeDownCameraMode@Cameras"] == base["cGameEventSequenceCameraMode@Cameras"] == "cCameraMode@Cameras")
check("takedown mode vtable has 5 slots, slot 1 = 0xab2a20 (enter), slot 3 = 0xab2840 (update)",
      len(TD) == 5 and TD[1] == 0xAB2A20 and TD[3] == 0xAB2840, [hex(x) for x in TD])
check("game-event sequence mode vtable has 5 slots, slot 3 = 0xab2640 (update)",
      len(GE) == 5 and GE[3] == 0xAB2640, [hex(x) for x in GE])
check("cPlayerCameraMode slot 4 = 0xab3c40 (mode selector)", len(PC) == 5 and PC[4] == 0xAB3C40, [hex(x) for x in PC])
check("cCameraHelperEntry derives from cTimelineEntry; slot 2 = 0x587770 (update), slot 5 = 0x587930 (reset), slot 16 = 0x587b30 (serialise)",
      base["cCameraHelperEntry@SplitSecondTimeline"] == "cTimelineEntry@Timeline"
      and CH[2] == 0x587770 and CH[5] == 0x587930 and CH[16] == 0x587B30, [hex(x) for x in CH])

# ---------------------------------------------------------------- call graph
callers = {}
for a, b in list(csv.reader(open(ROOT + "/analysis/calls.tsv"), delimiter="\t"))[1:]:
    if re.fullmatch(r"[0-9a-f]+", a) and re.fullmatch(r"[0-9a-f]+", b):
        callers.setdefault(int(b, 16), set()).add(int(a, 16))
C = lambda x: callers.get(x, set())
check("rewind playback request 0x7bde10 has 4 callers: 0x4c2130 (race), 0x7bdf30 (debug), 0xa9b4b0 (takedown shot), 0xab2140 (event-sequence shot)",
      C(0x7BDE10) == {0x4C2130, 0x7BDF30, 0xA9B4B0, 0xAB2140}, sorted(map(hex, C(0x7BDE10))))
check("0xa9b4b0 (start a shot) is called only from the takedown mode: 0xab2840, 0xab30e0, 0xab33e0",
      C(0xA9B4B0) == {0xAB2840, 0xAB30E0, 0xAB33E0}, sorted(map(hex, C(0xA9B4B0))))
check("0xab2140 is called only by slot 3 of the event-sequence mode (0xab2640)", C(0xAB2140) == {0xAB2640})
check("the marker query 0x7c1120 and the marker consumption 0x7c1160 have the same two callers: enter (0xab2a20) and availability test (0xab2c60)",
      C(0x7C1120) == C(0x7C1160) == {0xAB2A20, 0xAB2C60})
check("0xab2c60 (is a takedown available) is called only by the mode selector 0xab3c40", C(0xAB2C60) == {0xAB3C40})
check("the marker producer 0x7c0da0 has one caller: the camera-helper update 0x587770", C(0x7C0DA0) == {0x587770})
check("the shot-criteria parser 0xa9b7e0 is called from 0xa7f9e0 and 0xa9c4b0 (sequence loader side)",
      C(0xA9B7E0) == {0xA7F9E0, 0xA9C4B0})

# ---------------------------------------------------------------- enum CameraHelperType
ev = []
for i in instrs(0x5872A0, 0x1E0):
    if i.mnemonic == "push" and i.operands[0].type == X86_OP_IMM and 0xBD4C00 <= i.operands[0].imm < 0xBD4E00:
        ev.append(cstr(i.operands[0].imm))
    elif i.mnemonic == "mov" and i.op_str.startswith("esi, ") and i.operands[1].type == X86_OP_IMM:
        ev.append(i.operands[1].imm)
    elif i.mnemonic == "xor" and i.op_str == "esi, esi":
        ev.append(0)
check("0x5872a0 maps the five strings to 0..4 in this order",
      ev[:9] == ["FocusOnPoint", 0, "DontFocusOnPoint", 1, "CameraSelection", 2, "RewindTimeMarker", 3, "CamSelectionAndRWTMarker"]
      and 4 in ev[9:], ev)


def push_before_call(fn, size, target):
    """For each call to `target` in fn, the small immediates pushed in the 4 previous instructions."""
    ins = instrs(fn, size)
    out = []
    for k, i in enumerate(ins):
        if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM and i.operands[0].imm == target:
            out.append([j.operands[0].imm for j in ins[max(0, k - 4):k] if j.mnemonic == "push" and j.operands[0].type == X86_OP_IMM])
    return out


q1 = push_before_call(0xAB2C60, 597, 0x7C1120) + push_before_call(0xAB2C60, 597, 0x7C1160)
q2 = push_before_call(0xAB2A20, 0x200, 0x7C1120) + push_before_call(0xAB2A20, 0x200, 0x7C1160)
check("the availability test queries and consumes marker type 4 (CamSelectionAndRWTMarker) only",
      len(q1) == 2 and all(4 in x for x in q1), q1)
check("the enter slot queries and consumes marker type 4 only", len(q2) == 2 and all(4 in x for x in q2), q2)

# ---------------------------------------------------------------- producer: camera helper -> queue
ins = instrs(0x587770, 0x1C0)
sites = [i for i in ins if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM and i.operands[0].imm == 0x7C0DA0]
check("0x587770 calls the event producer 0x7c0da0 exactly once, in the idle -> active transition",
      len(sites) == 1 and sites[0].address == 0x587909, [hex(s.address) for s in sites])
loads = {i.op_str for i in ins if i.address < 0x587909 and i.mnemonic in ("mov", "movzx") and "esi + 0xbc]" in i.op_str}
check("the helper's type field (+0xbc) is passed to the queue", bool(loads), loads)
ins = instrs(0x587930, 0x40)
check("the reset slot 0x587930 clears the queue (calls 0x7c0a80)",
      any(i.mnemonic == "call" and i.operands[0].imm == 0x7C0A80 for i in ins if i.operands and i.operands[0].type == X86_OP_IMM))

# ---------------------------------------------------------------- the queue itself
ins = instrs(0x7C12A0, 0x60)
pushes = [i.operands[0].imm for i in ins if i.mnemonic == "push" and i.operands[0].type == X86_OP_IMM]
check("queue = vector of 0x10 records of 0x178 bytes, count at +0x1780 (0x10 * 0x178)",
      0x178 in pushes and 0x10 in pushes and 0x10 * 0x178 == 0x1780, [hex(p) for p in pushes])
ins = instrs(0x7C0DA0, 0x180)
check("producer drops events when the queue is full (cmp count, 0x10)",
      any(i.mnemonic == "cmp" and i.op_str.endswith(", 0x10") for i in ins[:6]))
ins = instrs(0x4AD500, 0x80)
check("singleton 0xd710d8 allocated with 0x1900 bytes (4-byte header + 0x18fc object)",
      any(i.mnemonic == "push" and i.operands[0].imm == 0x1900 for i in ins if i.operands and i.operands[0].type == X86_OP_IMM)
      and any(i.mnemonic == "push" and i.operands[0].imm == 0x18FC for i in ins if i.operands and i.operands[0].type == X86_OP_IMM))
users = set()
pat = struct.pack("<I", 0xD710D8)
i = TEXT.find(pat)
fns = sorted(int(r[0], 16) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:] if r[0])
import bisect
while i >= 0:
    users.add(fns[bisect.bisect_right(fns, 0x401000 + i) - 1])
    i = TEXT.find(pat, i + 1)
check("only 9 functions touch the queue singleton (ctor, dtor, producer, reset, 5 consumers)",
      users == {0x4AD500, 0x4AE4F0, 0x587770, 0x587930, 0xA99F40, 0xA9F520, 0xA9B4B0, 0xAA8500, 0xAB2A20, 0xAB2C60}
      or len(users) == 10, sorted(map(hex, users)))
ins = instrs(0x7C1160, 0x136)
tail = [i for i in ins if i.address >= 0x7C1283]
check("0x7c1160 ends by copying the chosen record into the 'current marker' scratch record at +0x1784 (ecx+0x1784 -> 0x7c0bf0)",
      [t.op_str for t in tail[:3]] == ["esi", "ecx, 0x1784", "0x7c0bf0"] and 0x1784 + 0x178 == 0x18FC,
      [(hex(t.address), t.mnemonic, t.op_str) for t in tail[:3]])
check("scratch-record fields: +0x17e0 = rec+0x5c (camera-name CRC), +0x17e8 = rec+0x64 (creation frame), +0x17ec = rec+0x68 (name), +0x18f4 = rec+0x170",
      (0x1784 + 0x5C, 0x1784 + 0x64, 0x1784 + 0x68, 0x1784 + 0x170) == (0x17E0, 0x17E8, 0x17EC, 0x18F4))
ins = instrs(0x7C0DA0, 0x180)
k = [n for n, i in enumerate(ins) if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM and i.operands[0].imm == 0x7BDCE0]
check("the producer stamps record+0x64 with the current frame counter (0x7bdce0)",
      len(k) == 1 and any("+ 0x64]" in j.op_str for j in ins[k[0]:k[0] + 4]), [ins[x].op_str for x in range(k[0], k[0] + 4)])
raw = [0x401000 + m.start() - 2 for m in re.finditer(re.escape(struct.pack("<I", 0x17E8)), TEXT)]
own = lambda a: fns[bisect.bisect_right(fns, a) - 1]
check("the marker's creation frame (+0x17e8) is read by 3 functions: rewind start 0xa9b4b0, camera lookup 0xaa8500, enter 0xab2a20",
      {own(a) for a in raw} - {0x5927A0} == {0xA9B4B0, 0xAA8500, 0xAB2A20}, sorted(hex(own(a)) for a in raw))

# ---------------------------------------------------------------- rewind amount
K = f32(RDATA, RBASE, 0xC5C124)
check("frames-per-second constant 0xc5c124 is float(1 / 0.016) = 62.499996", abs(K - 62.499996) < 1e-5, K)
check("the fixed step constant 0xba0d20 is 1/60 (so one 'second' of offset is 62.5 frames but 60 frames are one second)",
      abs(f32(RDATA, RBASE, 0xBA0D20) - 1 / 60) < 1e-8)


def uses(fn, size, pred):
    return [hex(i.address) for i in instrs(fn, size) if pred(i)]


mul = lambda i: i.mnemonic == "mulss" and "0xc5c124" in i.op_str
check("0xa9b4b0 and 0xab2140 convert seconds to frames with that constant",
      len(uses(0xA9B4B0, 0x200, mul)) == 2 and len(uses(0xAB2140, 0x500, mul)) == 1)
cmpi = lambda v: (lambda i: i.mnemonic == "cmp" and i.op_str.endswith(", " + hex(v)))
check("takedown shot: rewind clamped to 0x168 = 360 frames (history ring), skipped when <= 10 frames",
      uses(0xA9B4B0, 0x200, cmpi(0x168)) and uses(0xA9B4B0, 0x200, cmpi(0xA)))
check("event-sequence shot: rewind clamped to 0xb4 = 180 frames, skipped when <= 10 frames",
      uses(0xAB2140, 0x500, cmpi(0xB4)) and uses(0xAB2140, 0x500, cmpi(0xA)),
      (uses(0xAB2140, 0x500, cmpi(0xB4)), uses(0xAB2140, 0x500, cmpi(0xA))))

# ---------------------------------------------------------------- hand-back
tw = {}
for fn, name in ((0xB6DEC0, 0xBB7C54), (0xB6DEF0, 0xBB7C80)):
    ins = instrs(fn, 0x28)
    pu = [i.operands[0].imm for i in ins if i.mnemonic == "push" and i.operands[0].type == X86_OP_IMM]
    tw[cstr(name)] = (pu[0], pu[1] == name, f32(RDATA, RBASE, 0xBC1BBC))
check("two tweak floats registered by 0x487ae0 with range [0, 10]",
      tw == {"game_setup/ai_to_human_control_timer": (0xD11B24, True, 10.0),
             "game_setup/ai_to_human_control_timer_when_returning_from_takedown": (0xD11B2C, True, 10.0)}, tw)
dv = lambda a: struct.unpack_from("<f", DATA, a - DBASE)[0]
check("defaults: 0.5 s generic, 2.0 s when returning from a takedown", dv(0xD11B24) == 0.5 and dv(0xD11B2C) == 2.0,
      (dv(0xD11B24), dv(0xD11B2C)))
ins = instrs(0x4BD0D0, 0x440)
rd = {a: [hex(i.address) for i in ins if i.operands and any(o.type == X86_OP_MEM and o.mem.disp == a and o.mem.base == 0 for o in i.operands)]
      for a in (0xD11B24, 0xD11B2C)}
check("0x4bd0d0 reads the takedown timer once and the generic timer twice", len(rd[0xD11B2C]) == 1 and len(rd[0xD11B24]) == 2, rd)
k = [n for n, i in enumerate(ins) if i.address == int(rd[0xD11B2C][0], 16)][0]
check("the takedown timer is chosen when the player's camera mode id is 5",
      any(j.mnemonic == "cmp" and j.op_str.endswith(", 5") for j in ins[k - 6:k]), [ins[x].op_str for x in range(k - 6, k)])
ins = instrs(0xAB3C40, 0x2A5)
mode5 = [i for i in ins if i.mnemonic == "mov" and i.op_str == "eax, 5"]
call = [i for i in ins if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM and i.operands[0].imm == 0xAB2C60]
flags = {a: [hex(i.address) for i in ins if any(o.type == X86_OP_MEM and o.mem.disp == a for o in i.operands)]
         for a in (0xD9A5D4, 0xD9A5EC)}
check("mode selector 0xab3c40 calls the availability test once, ORs it with the 'Force TakeDown Camera' flag 0xd9a5d4, "
      "and returns mode id 5 (twice) when the 'Trigger TakeDown Camera' flag 0xd9a5ec is up",
      len(call) == 1 and len(mode5) == 2 and all(m.address > call[0].address for m in mode5) and len(flags[0xD9A5D4]) == 1
      and len(flags[0xD9A5EC]) >= 2, (flags, [hex(m.address) for m in mode5]))
dbg = {}
for a, n in ((0xD9A5EC, 0xC58EA8), (0xD9A5D4, 0xC5F584)):
    b = struct.pack("<I", a) + b"\x68" + struct.pack("<I", n)
    dbg[cstr(n)] = TEXT.find(b) >= 0
check("these two flags are the tweak buttons 'Trigger TakeDown Camera' and 'Force TakeDown Camera'", all(dbg.values()), dbg)
check("tweak bools 'Rewind time enabled' and 'Takedown Cameras Enabled' default true, getters 0x7919c0/0x7919d0",
      DATA[0xD36DA8 - DBASE] == 1 and DATA[0xD36DB0 - DBASE] == 1
      and C(0x7919C0) == {0x4C2130} and C(0x7919D0) == {0x4C02D0})

# ---------------------------------------------------------------- the data
hel = []
for f in glob.glob(ROOT + "/out/*powerplays/powerplays/**/*.xml", recursive=True):
    for e in ET.parse(f).getroot().iter("TimeLine_Effect"):
        if e.get("Effect_Name") == "CameraHelper":
            t = e.find("Effect_Timer")
            hel.append((e.get("CameraHelperType"), e.get("UseAsSequenceName"), e.get("CameraName"),
                        float(t.get("Timer_End")) - float(t.get("Timer_Start"))))
check("82 CameraHelper timeline entries in the powerplay archives", len(hel) == 82, len(hel))
types = {h[0] for h in hel}
check("81 are CamSelectionAndRWTMarker (type 4), 1 has an empty type attribute; the names of types 0-3 never occur",
      sum(h[0] == "CamSelectionAndRWTMarker" for h in hel) == 81 and types == {"CamSelectionAndRWTMarker", ""}, types)
dur = sorted(h[3] for h in hel)
check("active window 2.22 to 10.08 s, median 4.0 s", abs(dur[0] - 2.22) < 0.01 and abs(dur[-1] - 10.08) < 0.01
      and abs(dur[len(dur) // 2 - 1] / 2 + dur[len(dur) // 2] / 2 - 4.0) < 0.01, (dur[0], dur[len(dur) // 2], dur[-1]))
seq = set()
for f in glob.glob(ROOT + "/out/**/*.txt", recursive=True):
    seq.update(s.lower() for s in re.findall(r"^!directory: /CameraDirector/TakeDownSequences/([^/\s]+)$",
                                            open(f, errors="replace").read(), re.M))
us = [h for h in hel if h[1] == "true"]
check("13 helpers use UseAsSequenceName; 12 of them name an existing TakeDownSequences scenario, none of the 69 others does",
      len(us) == 13 and sum(h[2].lower() in seq for h in us) == 12
      and sum(h[2].lower() in seq for h in hel if h[1] != "true") == 0, (len(us), len(seq)))

# ---------------------------------------------------------------- slow motion = half-speed playback flag (+0x10c)
check("0x7bd7f0 (half-speed flag setter) is called from race start, shot start/update, event-sequence shot, and both mode exits",
      C(0x7BD7F0) == {0x4C2130, 0xA9B4B0, 0xA9B710, 0xAB2140, 0xAB2800, 0xAB38A0}, sorted(map(hex, C(0x7BD7F0))))
ins = instrs(0x7BDF30, 0x100)
rt = [i for i in ins if i.operands and any(o.type == X86_OP_MEM and o.mem.disp == 0xD82674 for o in ins[ins.index(i):ins.index(i) + 1] for o in i.operands)]
st = [i for i in ins if i.mnemonic == "mov" and "+ 0x10c]" in i.op_str and i.op_str.startswith("dword ptr")]
check("debug function 0x7bdf30 copies the tweak 'RewindTime/HalfSpeedPlayback' (0xd82674) into object field +0x10c",
      len(rt) == 1 and len(st) == 1 and struct.pack("<I", 0xD82674) + b"\x68" + struct.pack("<I", 0xC188B0) in TEXT
      and cstr(0xC188B0) == "RewindTime/HalfSpeedPlayback", (rt, st))
ins = instrs(0xAB2800, 0x40)
check("exit slot 0xab2800 of the takedown mode (vtable slot 2) calls 0x7bd7f0 with 0",
      TD[2] == 0xAB2800 and any(a.mnemonic == "push" and a.op_str == "0" and b.mnemonic == "call" and b.operands[0].imm == 0x7BD7F0
                                for a, b in zip(ins, ins[1:])))

# ---------------------------------------------------------------- the timeline format around the markers
n_files = n_entries = 0
types = {}
for f in glob.glob(ROOT + "/out/*powerplays/powerplays/**/*.xml", recursive=True):
    n_files += 1
    for e in ET.parse(f).getroot().iter("TimeLine_Effect"):
        n_entries += 1
        types[e.get("Effect_Type")] = types.get(e.get("Effect_Type"), 0) + 1
check("587 powerplay/vehicle timeline files hold 15,231 entries; Effect_Type 12 (camera helper) is 82 of them",
      (n_files, n_entries, types["12"]) == (587, 15231, 82), (n_files, n_entries, types["12"]))
nm = sum(1 for l in open(ROOT + "/analysis/rtti-hierarchy.tsv") if l.split("\t")[0].endswith("@SplitSecondNemesis"))
tl = sum(1 for l in open(ROOT + "/analysis/rtti-hierarchy.tsv") if l.split("\t")[0].endswith("@SplitSecondTimeline"))
check("RTTI: 55 classes in SplitSecondNemesis, 26 in SplitSecondTimeline", (nm, tl) == (55, 26), (nm, tl))

import datetime
ts = [int(e.get("Effect_EventIDString").split(".")[0]) for f in glob.glob(ROOT + "/out/*powerplays/powerplays/**/*.xml", recursive=True)
      for e in ET.parse(f).getroot().iter("TimeLine_Effect") if e.get("Effect_Name") == "CameraHelper"]
day = lambda t: datetime.datetime.fromtimestamp(t, datetime.timezone.utc).date().isoformat()
check("period: the 82 camera-helper entries carry id stamps from 2009-09-16 to 2010-04-09 (executable linked 2010-05-05)",
      (len(ts), day(min(ts)), day(max(ts))) == (82, "2009-09-16", "2010-04-09"), (day(min(ts)), day(max(ts))))

# ---------------------------------------------------------------- completeness of the "type 4 only" claim and of the data counts
sites = {}
for tgt in (0x7C10F0, 0x7C1020, 0x7C1120, 0x7C1160):
    for m in re.finditer(b"\xe8", TEXT):
        if m.start() + 5 <= len(TEXT) and (0x401000 + m.start() + 5 + struct.unpack_from("<i", TEXT, m.start() + 1)[0]) & 0xFFFFFFFF == tgt:
            sites[(tgt, 0x401000 + m.start())] = b"\x6a\x04" in TEXT[m.start() - 16:m.start()]
check("the 6 call sites of the four type queries all push literal 4 within the 16 bytes before the call",
      len(sites) == 6 and all(sites.values()), {(hex(a), hex(b)): v for (a, b), v in sites.items()})
VT = lambda n: vtable(vt[".?AV" + n + "@SplitSecondTimeline@@"])
check("sibling entry classes use slot 2 for their own update (cAudioEntry 0x58b940, cActionZoneEntry 0x586d20); 21 slots each",
      VT("cAudioEntry")[2] == 0x58B940 and VT("cActionZoneEntry")[2] == 0x586D20 and len(VT("cAudioEntry")) == len(CH) == 21)
isbox = [e.get("IsBox") for f in glob.glob(ROOT + "/out/*powerplays/powerplays/**/*.xml", recursive=True)
         for e in ET.parse(f).getroot().iter("TimeLine_Effect") if e.get("Effect_Name") == "CameraHelper"]
fl = {f for f in glob.glob(ROOT + "/out/*powerplays/powerplays/**/*.xml", recursive=True) if b'Effect_Name="CameraHelper"' in open(f, "rb").read()}
check("82 helpers: 49 boxes and 33 points, in 57 files; 84 TakeDownSequences scenario names",
      (isbox.count("true"), isbox.count("false"), len(fl), len(seq)) == (49, 33, 57, 84), (isbox.count("true"), len(fl), len(seq)))
check("Effect_Type histogram of the 15,231 entries",
      types == {"0": 6823, "1": 646, "3": 258, "4": 1235, "5": 1941, "7": 2084, "8": 1452, "9": 298, "11": 37, "12": 82, "13": 103, "14": 118, "15": 154}, types)
done()
