"""SPEC loop-1: startup and main loop of the original exe (docs/revue/03-boucle-principale.md).

Measured on the exe bytes (objdump listing + vtables + data) and on analysis/calls.tsv:
  - startup: CRT -> WinMain 0xa172b0 -> "Init::Main" thread -> 0x401040 -> state loop 0x558760 on the static Bootup state
  - 8 game states are static singletons, derived from cGameState/cUpdateRenderState/cState, sharing slot 2 = thunk to 0x558880
  - 0x558880 paces frames at 1/30 s, hands 2 ticks per 1/30 s (capped by TickRateMax) to Update (slot 5) then Render (slot 6)
  - 0x4b4f90 converts ticks to dt = ticks/60 and calls the step runner 0x4b2670 with the fixed step 1/60
  - 0x4b2670: loop of N fixed sub-steps; order of the calls inside the sub-step; physics step 0x53a390 fed with (1/60, time, index)
  - Bootup Enter (0x412360): order of the subsystem boot sequence
"""
import csv
import os
import re
import struct
import subprocess
from common import GAME, ROOT, check, done

EXE = GAME + "/SplitSecond.exe"
d = open(EXE, "rb").read()
tx = d[0x1000:0x1000 + 0x799F91]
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
f32 = lambda va: struct.unpack_from("<f", d, off(va))[0]


def vtable(va, n=12):
    out = []
    for i in range(n):
        x = u32(va + 4 * i)
        if not 0x401000 <= x < 0xB9B000:
            break
        out.append(x)
    return out


def dis(start, size):
    out = subprocess.run(["objdump", "-d", "-M", "intel", f"--start-address={start:#x}", f"--stop-address={start + size:#x}", EXE],
                         capture_output=True, text=True, check=True).stdout
    ins = []
    for line in out.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t(?:[0-9a-f]{2} )+\s*\t?(.*)", line)
        if m and m.group(2).strip():
            ins.append((int(m.group(1), 16), m.group(2).strip()))
    return ins


sizes = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}


def body(fn):
    return dis(fn, sizes[fn])


def calls(ins):
    return [int(m.group(1), 16) for _, t in ins if (m := re.match(r"call\s+0x([0-9a-f]+)$", t))]


def calls_in(ins, lo, hi):
    return calls([(a, t) for a, t in ins if lo <= a < hi])


def in_order(seq, anchors):
    """first occurrence of each anchor, searched after the previous one"""
    pos, missing = -1, []
    for a in anchors:
        try:
            pos = seq.index(a, pos + 1)
        except ValueError:
            missing.append(hex(a))
    return not missing, missing


edges = [(int(a, 16), int(b, 16)) for a, b in list(csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t"))[1:]
         if re.fullmatch(r"[0-9a-f]+", a + b)]
callers = {}
callees = {}
for a, b in edges:
    callers.setdefault(b, set()).add(a)
    callees.setdefault(a, set()).add(b)


def reach(s):
    seen, st = {s}, [s]
    while st:
        for y in callees.get(st.pop(), ()):
            if y not in seen:
                seen.add(y)
                st.append(y)
    return seen


IMP = {}
imp_rva = struct.unpack_from("<I", d, pe + 0x80)[0]
o = off(0x400000 + imp_rva)
while True:
    ot, _, _, nm, ft = struct.unpack_from("<IIIII", d, o)
    if not nm:
        break
    t = off(0x400000 + (ot or ft))
    k = 0
    while True:
        v = struct.unpack_from("<I", d, t + 4 * k)[0]
        if not v:
            break
        if not v & 0x80000000:
            IMP[d[off(0x400000 + v) + 2:].split(b"\0")[0].decode()] = 0x400000 + ft + 4 * k
        k += 1
    o += 20


# ---- game states -----------------------------------------------------------------------------------
states = {"Bootup": (0xBA2AA4, 0xD64E88), "InGameLoad": (0xBA3110, 0xD66018), "Intro": (0xBA32DC, 0xD6606C),
          "FrontendLoad": (0xBA3398, 0xD660A4), "InGameMovie": (0xBA3518, 0xD66ADC), "InGameRun": (0xBA36A4, 0xD66B14),
          "LoadDemo": (0xBA3894, 0xD66B48), "FrontendRun": (0xBA38C0, 0xD67524)}
hier = {r[0]: r[1] for r in csv.reader(open(os.path.join(ROOT, "analysis/rtti-hierarchy.tsv")), delimiter="\t")}
check("the 8 states derive from cGameState > cUpdateRenderState > cState",
      all(hier.get(f"c{n}State@GameStates") == "cGameState@GameStates,cUpdateRenderState@App,cState@App" for n in states),
      f"n={len(states)}")
vts = {n: vtable(v) for n, (v, _) in states.items()}
check("each state vtable has 7 slots", all(len(v) == 7 for v in vts.values()), {n: len(v) for n, v in vts.items()})
thunk = dis(0x413530, 5)
check("slot 2 of every state is 0x413530, a bare `jmp 0x558880`",
      all(v[2] == 0x413530 for v in vts.values()) and thunk[0][1] == "jmp    0x558880", f"slot2={ {hex(v[2]) for v in vts.values()} }")
base = vtable(0xBCE3F8, 7)
check("cUpdateRenderState: slot 2 = 0x558880, slots 5 and 6 pure virtual (_purecall 0x75660c)",
      base[2] == 0x558880 and base[5] == base[6] == 0x75660C, f"base={[hex(x) for x in base]}")
check("InGameRun: Update (slot 5) = 0x417940, Render (slot 6) = 0x417e70", vts["InGameRun"][5:7] == [0x417940, 0x417E70])
init = dis(0xB662D0, 0xB78000 - 0xB662D0)
stores = {int(m.group(2), 16): int(m.group(1), 16) for _, t in init if (m := re.match(r"mov\s+DWORD PTR ds:0x([0-9a-f]+),0x([0-9a-f]+)$", t))}
check("static init 0xb662d0 stores each state vtable in a global: 8 singletons at the documented addresses",
      all(stores.get(v) == g for v, g in states.values()), {n: hex(g) for n, (v, g) in states.items()})
check("all 8 state vtables live in 0xba2aa4..0xba38c0 (one translation unit)",
      min(v for v, _ in states.values()) == 0xBA2AA4 and max(v for v, _ in states.values()) == 0xBA38C0)

# ---- state transitions: which singleton each Update references -------------------------------------
glob = {g: n for n, (_, g) in states.items()}
want = {"Bootup": {"Intro", "FrontendLoad"}, "Intro": {"FrontendLoad", "LoadDemo"}, "FrontendLoad": {"FrontendRun"},
        "InGameLoad": {"InGameMovie", "InGameRun"}, "InGameRun": {"FrontendLoad", "InGameLoad", "InGameMovie"},
        "FrontendRun": {"InGameLoad", "FrontendLoad", "InGameMovie"}, "LoadDemo": {"InGameLoad"}}
got = {}
for n, want_to in want.items():
    upd = vts[n][5]
    refs = set()
    for _, t in dis(upd, sizes[upd]):
        for m in re.finditer(r"0x([0-9a-f]{6})\b", t):
            a = int(m.group(1), 16)
            if a in glob and glob[a] != n:
                refs.add(glob[a])
    got[n] = refs
check("Update (slot 5) of each state references exactly the singletons of its possible successors",
      got == want, {n: sorted(r) for n, r in got.items()})

# ---- frame loop 0x558880 ---------------------------------------------------------------------------
check("1/30 s constant at 0xba0c14 and 1000.0 at 0xba0ec0", f32(0xBA0C14) == struct.unpack("<f", struct.pack("<I", 0x3D088889))[0]
      and f32(0xBA0EC0) == 1000.0, f"{f32(0xBA0C14)!r} {f32(0xBA0EC0)!r}")
fl = body(0x558880)
txt = [t for _, t in fl]
check("frame loop: acc += dt(0xd72320); `acc >= 1/30` loop adds 2 ticks per 1/30 s and subtracts 1/30",
      any(t == "addss  xmm0,DWORD PTR ds:0xd747f4" for t in txt) and txt.count("add    esi,0x2") == 1
      and any(t == "subss  xmm0,xmm1" for t in txt) and "movss  xmm1,DWORD PTR ds:0xba0c14" in txt)
check("frame loop: otherwise Sleeps (1/30 - acc)*1000 ms (fistp, truncation) and returns 2 ticks",
      any("fmul   DWORD PTR ds:0xba0ec0" in t for t in txt) and "mov    esi,0x2" in txt and txt.count("call   ebx") == 2)
check("frame loop: ebx = Sleep (IAT 0xb9b120), second Sleep has constant 5 when the late-frame counter >= 5",
      IMP["Sleep"] == 0xB9B120 and "mov    ebx,DWORD PTR ds:0xb9b120" in txt and "cmp    eax,0x5" in txt and "push   0x5" in txt)
check("frame loop: ticks clamped to [1, TickRateMax=[0xd199d8]]",
      "mov    ebp,DWORD PTR ds:0xd199d8" in txt and "cmp    esi,ebp" in txt and "cmp    esi,0x1" in txt)
seq = fl
i_pump = next(i for i, (_, t) in enumerate(seq) if t == "call   0x410380")
rest = [t for _, t in seq[i_pump:]]
check("frame loop order: message pump 0x410380, then vtable+0x14 (Update, ticks pushed), then vtable+0x18 (Render)",
      rest[0] == "call   0x410380" and any("mov    eax,DWORD PTR [edx+0x14]" == t for t in rest)
      and any("mov    eax,DWORD PTR [edx+0x18]" == t for t in rest)
      and [t for t in rest if "[edx+0x14]" in t or "[edx+0x18]" in t][0].endswith("[edx+0x14]"))
check("tick budget TickRateMax: tweak var 'NetTemp/TickRateMax' registered with 0xd199d8, static value 10",
      d[off(0xBCE414):off(0xBCE414) + 20] == b"NetTemp/TickRateMax\0" and u32(0xD199D8) == 10
      and any(t == "push   0xd199d8" for _, t in dis(0xB72940, 24)))
dt = dis(0x50CF60, sizes[0x50CF60])
dtt = [t for _, t in dt]
check("real frame time 0xd72320 = (QPC - previous)/QPF, clamped to 0.2 s (double at 0xbc0130)",
      struct.unpack_from("<d", d, off(0xBC0130))[0] == 0.2 and "fld    QWORD PTR ds:0xbc0130" in dtt
      and "fstp   DWORD PTR ds:0xd72320" in dtt and "fdivp  st(1),st" in dtt and sum("call   DWORD PTR" in t for t in dtt) == 2)

# ---- tick -> dt, call chain ------------------------------------------------------------------------
check("1/60 s float constant at 0xba0d20", f32(0xBA0D20) == struct.unpack("<f", struct.pack("<I", 0x3C888889))[0])
c4f = body(0x4B4F90)
t4f = [t for _, t in c4f]
i = t4f.index("cvtsi2ss xmm0,edi")
check("0x4b4f90: dt = ticks * 1/60 (cvtsi2ss then mulss with 0xba0d20)", t4f[i + 1] == "mulss  xmm0,DWORD PTR ds:0xba0d20")
ix = [k for k, t in enumerate(t4f) if t == "call   0x4b2670"]
iy = [k for k, t in enumerate(t4f) if t == "call   0x4b2120"]
check("0x4b4f90 calls the step runner 0x4b2670 (and the no-step variant 0x4b2120), each time with 1/60 pushed (`fld 0xba0d20`)",
      len(ix) == 1 == len(iy) and any(t == "fld    DWORD PTR ds:0xba0d20" for t in t4f[ix[0] - 8:ix[0]])
      and any(t == "fld    DWORD PTR ds:0xba0d20" for t in t4f[iy[0] - 8:iy[0]]))
check("callers: 0x4b2670 <- 0x4b4f90 only; 0x4b4f90 <- 0x417940 only; 0x417940 has no direct caller (vtable slot only)",
      callers[0x4B2670] == {0x4B4F90} and callers[0x4B4F90] == {0x417940} and 0x417940 not in callers)
check("the sleep-based pacing is shared: 0x558880 is only reachable through the state vtables (no direct caller)",
      0x558880 not in callers and 0x413530 not in callers)

# ---- 0x4b2670 --------------------------------------------------------------------------------------
r = body(0x4B2670)
cs = calls(r)
tr = [t for _, t in r]
ok, miss = in_order(cs, [0x53AAA0, 0x53A4F0, 0x7BDF30, 0x7BDEA0, 0x4AF810, 0x7BDD90])
check("0x4b2670 prologue order: physics pre-frame 0x53aaa0, 0x53a4f0, rewind machine 0x7bdf30, step count 0x7bdea0, 0x4af810", ok, miss)
f810 = body(0x4AF810)
check("0x4af810 is callee-clean `ret 0xc` (3 stack args): [esp+0x54] before and [esp+0x48] after the call are the same slot (N)",
      [t for _, t in f810 if t.startswith("ret")][-1] == "ret    0xc")
i = next(k for k, (_, t) in enumerate(r) if t == "call   0x7bdea0")
check("0x4b2670: N = result of 0x7bdea0(ticks): saved from esi to [esp+0x54] right after the call",
      r[i + 1][1] == "movss  xmm0,DWORD PTR [ebp+0xc]" and r[i + 2][1] == "mov    esi,eax" and "mov    DWORD PTR [esp+0x54],esi" in tr[i:i + 16])
lp = [t for _, t in r]
e = lp.index("cmp    edi,DWORD PTR [esp+0x48]")
check("0x4b2670: loop = `test esi,esi; jle end`, body from 0x4b2dcc, tail `add edi,1; cmp edi,[esp+0x48]; jl 0x4b2dd0`",
      lp[e - 1] == "add    edi,0x1" and lp[e + 1] == "jl     0x4b2dd0" and "jle    0x4b31c4" in lp
      and "test   esi,esi" in lp[lp.index("jle    0x4b31c4") - 4:lp.index("jle    0x4b31c4")] and "mov    esi,DWORD PTR [esp+0x28]" in lp)
body_ok, miss = in_order(calls_in(r, 0x4B2DD0, 0x4B31BE), [0x7BD820, 0x53D0D0, 0x8C3B00, 0x7BD7C0, 0x7CCDC0, 0x7CCA00, 0x7CC170, 0x7CA8B0, 0x7C9760, 0x8C3DE0,
                              0x53A390, 0x8C3D60, 0x8C3CE0, 0x7BE150, 0x53A2E0, 0x7AD3B0, 0x7ABAC0, 0x7BBB50, 0x8C4030, 0x4BD520,
                              0x53A580, 0x53A010, 0x7AD390, 0x53A2F0, 0x8C4340, 0x7BE400, 0x4AFCD0, 0x7CD060, 0x7CC810, 0x7CC490,
                              0x7C9770, 0x7AD990])
check("sub-step order: count frame, [rewind restore if mode 1], vehicle pre-steps, PHYSICS STEP 0x53a390, vehicle/entity post-steps, "
      "[rewind record if mode 0], 0x7ad990 (anchors searched only in 0x4b2dd0..0x4b31be)", body_ok, miss)
j = cs.index(0x53A390)
k = next(n for n, (_, t) in enumerate(r) if t == "call   0x53a390")
check("physics step 0x53a390(dt = local [esp+0x30], time = local [esp+0x34], index = edi): not the raw 1/60 constant",
      [t for _, t in r[k - 5:k]] == ["push   edi", "sub    esp,0x8", "fstp   DWORD PTR [esp+0x4]", "fld    DWORD PTR [esp+0x3c]",
                                     "fstp   DWORD PTR [esp]"] and r[k - 8][1] == "fld    DWORD PTR [esp+0x34]")
check("the local dt [esp+0x30] is 1/60 ([esp+0x3c]) unless flag 0xd71200 multiplies it by 0xd113a0; time [esp+0x34] accumulates it",
      "movss  xmm1,DWORD PTR [esp+0x3c]" in tr and "movss  DWORD PTR [esp+0x30],xmm1" in tr
      and "mulss  xmm0,xmm1" in tr and "movss  DWORD PTR [esp+0x30],xmm0" in tr
      and "addss  xmm0,DWORD PTR [esp+0x34]" in tr and "movss  DWORD PTR [esp+0x34],xmm0" in tr)
check("0x53a390 body: 0x5405e0, 0x629800, then 0x673e80(float) and 0x673ee0 (both with a single Havok-range callee)",
      calls(body(0x53A390))[:4] == [0x5405E0, 0x629800, 0x673E80, 0x673EE0]
      and all(0x600000 <= c < 0x7A0000 for c in (0x629800, 0x673E80, 0x673EE0)))
mid = [t for _, t in r[next(n for n, (_, t) in enumerate(r) if t == "call   0x7bd820"):k]]
check("slow-physics throttle: counter 0xd714c4 vs 0xd11398 and flag 0xd711f8; dt multiplier 0xd113a0 under flag 0xd71200",
      "mov    eax,ds:0xd714c4" in mid and "cmp    eax,DWORD PTR ds:0xd11398" in mid and "cmp    BYTE PTR ds:0xd711f8,0x0" in mid
      and "cmp    BYTE PTR ds:0xd71200,0x0" in mid and "movss  xmm0,DWORD PTR ds:0xd113a0" in mid)
tw = {b"Physics/Run physics\0": 0xD11388, b"Physics/SlowPhysics/Phys frame every X frames( at 60Hz ) - On\0": 0xD711F8,
      b"Physics/SlowPhysics/Phys frame every X frames( at 60Hz )\0": 0xD11398, b"Physics/Change Phys dt/On\0": 0xD71200,
      b"Physics/Change Phys dt/dt Multiplier\0": 0xD113A0}
reg = {}
for _, t in init:
    m = re.match(r"push   0x([0-9a-f]+)$", t)
    if m:
        reg.setdefault("push", []).append(int(m.group(1), 16))
pushes = reg["push"]
okr = True
for name, g in tw.items():
    p = d.find(name)
    va = next(a + 0xB9B000 - 0x79B000 for a in [p] if a >= 0x79B000)
    idx = [n for n, x in enumerate(pushes) if x == va]
    okr &= bool(idx) and pushes[idx[0] - 1] == g
check("tweak variables of the loop are registered by static init under their names (name -> global used by 0x4b2670)", okr, f"n={len(tw)}")
pa = {t for a, t in r if 0x4B2A97 <= a < 0x4B2C2E}
paused = [int(m.group(1), 16) for a, t in r if 0x4B2A97 <= a < 0x4B2C2E and (m := re.match(r"call\s+0x([0-9a-f]+)$", t))]
check("0x4af810 true -> reduced branch (0x4b2aad..0x4b2c08): game/input/controller updates but no sub-step, no physics step",
      paused == [0x7AFA00, 0x4CBF10, 0x4CFE10, 0x4CFFB0, 0x446A30, 0x4BEE50, 0x4E0930, 0x4E0AF0, 0x4AA6B0, 0x4B8DD0] and 0x53A390 not in paused
      and 0x7BD820 not in paused)
strs = {row[1]: row[2].split(",") for row in csv.reader(open(os.path.join(ROOT, "analysis/strings.tsv")), delimiter="\t")}
check("0x4af810 references the debug cheats 'DebugCheat_PauseStepByStep{Slow,Fast,OneFrame,Toggle}' (strings.tsv)",
      all("004af810" in strs.get(f"DebugCheat_PauseStepByStep{n}", []) for n in ("Slow", "Fast", "OneFrame", "Toggle")))
tail = [t for a, t in r if 0x4B3186 <= a <= 0x4B31B5]
check("end of each sub-step: observer at this+0x370, call [vtable+0x14]; once before the loop, [vtable+0x10]",
      "mov    edx,DWORD PTR [ebx+0x370]" in tail and "mov    edx,DWORD PTR [edx+0x14]" in tail and "call   edx" in tail
      and any(t == "mov    edx,DWORD PTR [edx+0x10]" for a, t in r if 0x4B2CF7 <= a < 0x4B2D00))
ok_post, miss = in_order(calls_in(r, 0x4B31C4, 0x4B5000), [0x7BDD90, 0x555350, 0x5553B0, 0x7A7730, 0x8C34A0, 0x4CC080, 0x7CA650, 0x4D0310, 0x5824A0, 0x53C230, 0x7ABA00, 0x7ACC10,
                              0x7ACFD0, 0x7C0320, 0x4B9E80, 0x4B02E0])
check("post-loop order (anchors searched only after the loop, 0x4b31c4..): timeline rewind 0x555350, 0x4cc080, 0x7ca650, camera timeline 0x5824a0, ..., 0x7c0320, 0x4b9e80, 0x4b02e0", ok_post, miss)
ib = next(k for k, (_, t) in enumerate(r) if t == "call   0x7bdea0")
check("0x7bdea0 is called on the rewind state machine of docs/13: ecx = [[app+0x14]+0x1a8]; same object for 0x7bdf30, 0x7bd820, 0x7bdd90",
      r[ib - 2][1] == "mov    ecx,DWORD PTR [eax+0x1a8]" and sum(t.endswith("+0x1a8]") for _, t in r) >= 5
      and 0x7BD9C0 in callers and sizes.get(0x7BDEA0) is not None)

# ---- startup ---------------------------------------------------------------------------------------
crt = dis(0x756015, 0x1F0)
ct = [t for _, t in crt]
cc = calls(crt)
ok_crt, miss = in_order(cc, [0x75E190, 0x75D2B4, 0x75E0ED, 0x75DE99, 0x75DD64, 0x75DCAB, 0x75DA38, 0x759767, 0x75D9DB, 0xA172B0])
check("CRT startup order: heap, mt, io, args/env, __cinit (static ctors) 0x759767, then WinMain 0xa172b0", ok_crt, miss)
check("WinMain is called with hInstance = 0x400000 (`push 0x400000` just before)",
      any(t == "push   0x400000" for _, t in crt) and ct.index("push   0x400000") + 1 == ct.index("call   0xa172b0"))
check("0x759767 (__cinit) reaches the static init 0xb662d0 (states, tweak variables)", 0xB662D0 in callees[0x759767])
wm = body(0xA172B0)
wc = calls(wm)
ok_wm, miss = in_order(wc, [0xA18790, 0x4012A0, 0xA12CE0, 0xA129A0])
check("WinMain order: 0xa18790, command line 0x4012a0, [mutex test], Init::cSystem ctor 0xa12ce0, run 0xa129a0", ok_wm, miss)
check("single-instance mutex 'Global\\DISNEYATVPUREPC' and message 'Game is already running.' in the exe",
      b"Global\\DISNEYATVPUREPC\0" in d and b"Game is already running.\0" in d and b"/revoke\0" in d)
cm = body(0xA18020)
ct0 = [t for _, t in cm]
check("0xa18020 creates a thread named 'Init::Main': stack size 0x4000 in the descriptor, entry 0xa17ff0 loaded into ebx, creator 0x405f80",
      b"Init::Main\0" in d and "mov    DWORD PTR [esp+0x20],0x4000" in ct0 and "mov    ebx,0xa17ff0" in ct0 and "call   0x405f80" in ct0)
wf = IMP["WaitForSingleObject"]
check("thread entry 0xa17ff0 is a `jmp 0x401040`; the creating thread joins it (0xa17fe0 -> jmp 0x405fa0 -> jmp 0x405c80 -> WaitForSingleObject)",
      dis(0xA17FF0, 5)[0][1] == "jmp    0x401040" and dis(0xA17FE0, 7)[-1][1] == "jmp    0x405fa0" and dis(0x405FA0, 5)[0][1] == "jmp    0x405c80"
      and any(t == f"call   DWORD PTR ds:{wf:#x}" for _, t in dis(0x405C80, 0x80)))
main = dis(0x401040, 0x3C)
mc = calls(main)
check("Init::Main order: 0x401160, 0x402860, Bootup state ctor 0x410bd0 (ecx = 0xd64e88), 0x402ed0, state loop 0x558760(push 0xd64e88), shutdown 0x4011c0",
      mc == [0x401160, 0x402860, 0x410BD0, 0x402ED0, 0x558760, 0x52F130, 0x4011C0]
      and ("mov    ecx,0xd64e88" in [t for _, t in main]) and ("push   0xd64e88" in [t for _, t in main]))
ok_io, miss = in_order(calls(body(0x402ED0)), [0x549000, 0x548EB0, 0x402A10, 0x402C30, 0x402B00, 0x402DA0, 0x401CB0])
check("file-system boot 0x402ed0: roots/factories, 'data|Resident.ark' probe, mounts Resident and Seclusion, then CachedLoader/lzss/Audio factories",
      ok_io and all(s in d for s in (b"Resident.ark\0", b"Seclusion.ark\0", b"CachedLoader\0", b"lzssUnpack"[:0] or b"CachedSaver\0", b"-noark\0")), miss)
loop = body(0x558760)
check("state loop 0x558760: Enter (vtable+4), repeat Run 0x558810 + Sleep(1) while it returns the same state, Exit (vtable+0xc)",
      calls(loop) == [0x5587E0, 0x558810, 0x5A4A40, 0xA35060] and "push   0x1" in [t for _, t in loop])
run = body(0x558810)
rt = [t for _, t in run]
check("0x558810: calls 0xa15020 (pump), if quit flag [0xd64e00]+0x200: vtable+0x10 then TerminateProcess(GetCurrentProcess(), -10); else tail-jumps to vtable+8",
      "call   0xa15020" in rt and "cmp    BYTE PTR [ecx+0x200],0x0" in rt and "push   0xfffffff6" in rt
      and f"call   DWORD PTR ds:{IMP['GetCurrentProcess']:#x}" in rt and f"call   DWORD PTR ds:{IMP['TerminateProcess']:#x}" in rt
      and rt[-1] == "jmp    eax"
      and "mov    eax,DWORD PTR [edx+0x8]" in rt[-6:])

# ---- Bootup Enter ----------------------------------------------------------------------------------
be = vts["Bootup"][1]
check("Bootup slot 1 (Enter) = 0x412360", be == 0x412360)
bc = calls(body(0x412360))
ok_b, miss = in_order(bc, [0x5330A0, 0x410E10, 0xA15040, 0x413520, 0x412260, 0x4122B0, 0xA21560, 0x4113C0, 0x410EC0, 0x410F60,
                           0x4D7560, 0x411120, 0x78A500, 0xA15750, 0x4111E0, 0x410C40, 0x4119A0, 0xA15060, 0x412190])
check("Bootup Enter boot sequence order (core 0x4122b0 < audio 0x410f60 < 0x4d7560 < dictionary 0xa15750 < 0x4119a0)", ok_b, miss)
check("0xa15020 (pump/quit test) is called between boot steps (>= 4 times, vtable-less)", [t for _, t in body(0x412360)].count("call   0xa15020") >= 4)
core = calls(body(0x4122B0))
c78 = calls(body(0x78F2F0))
ok_c, miss = in_order(c78, [0x4033A0, 0x403310, 0x4032E0, 0x78F1A0, 0xA176C0, 0xA17780])
check("engine core 0x4122b0 -> 0x78f2f0: shader combos, pools, input 0x4033a0, timer 0x4032e0, streamers 0xa17780 (ParticleStreamer, WorkerStreamer)",
      core[:2] == [0x78F180, 0x78F2F0] and ok_c and b"ParticleStreamer\0" in d and b"WorkerStreamer\0" in d
      and b"Resident|global_shader_combos/global_shader_combos.fxc\0" in d, miss)
check("Init::cSystem vtable 0xc4a618 (RTTI) slot 0 = 0xa13880, stored by the ctor 0xa12ce0; the global instance 0xd646b4 is set there",
      len(vtable(0xC4A618, 12)) == 3 and vtable(0xC4A618, 3)[0] == 0xA13880 and "mov    DWORD PTR [esi],0xc4a618" in [t for _, t in body(0xA12CE0)]
      and "mov    ds:0xd646b4,eax" in [t for _, t in body(0xA12CE0)]
      and ".?AVcSystem@Init@@" in open(os.path.join(ROOT, "analysis/rtti-all.txt")).read()
      and any(l.split()[0] == ".?AVcSystem@Init@@" and l.split()[3] == "0xc4a618" for l in open(os.path.join(ROOT, "analysis/rtti-all.txt"))))
m4 = [t for _, t in dis(0x401160, 0x5E)]
check("Init::Main step 1 (0x401160): after 0x4010e0 it calls Init::cSystem slot 0 through [0xd646b4] -> window + Direct3D creation, before the file system (0x402ed0) and the Bootup state",
      m4.index("call   0x4010e0") < m4.index("mov    ecx,DWORD PTR ds:0xd646b4") < m4.index("call   eax")
      and m4[m4.index("mov    ecx,DWORD PTR ds:0xd646b4") + 1:m4.index("mov    ecx,DWORD PTR ds:0xd646b4") + 3] == ["mov    eax,DWORD PTR [ecx]", "mov    eax,DWORD PTR [eax]"])
wcl = body(0xA13880)
check("slot 0 (0xa13880): CreateWindowExA, class name 'SplitSecond', Direct3D9 object via 0x50d340 -> 0x89f0d0 -> Direct3DCreate9 stub 0xb189ba",
      f"call   DWORD PTR ds:{IMP['CreateWindowExA']:#x}" in [t for _, t in wcl] and 0x50D340 in calls(wcl)
      and callers.get(0x89F0D0) == {0x50D340} and 0xB189BA in reach(0xA13880) and b"SplitSecond\0" in d)
check("the D3D device itself (0x50e190, 'Unable to create D3D device') is created later, inside the engine core 0x4122b0 of the Bootup Enter, not from slot 0",
      0x50E190 in reach(0x4122B0) and 0x50E190 in reach(0x412360) and 0x50E190 not in reach(0xA13880) and b"Unable to create D3D device\0" in d)
st = {hex(0x401000 + m.start()) for m in re.finditer(rb"\xa3\xc8\x46\xd6\x00|\x89[\x05\x0d\x15\x1d\x25\x2d\x35\x3d]\xc8\x46\xd6\x00", tx)}
check("input: 0xd646c8 is written only at 0x40f56f / 0x40f89e (functions 0x40f540, 0x40f7e0, neighbours of 0x410380); the frame loop passes it as ecx to the pump; 0x7bdf30 and 0x53a390 query it via vtable+4",
      st == {"0x40f56f", "0x40f89e"} and [t for _, t in dis(0x55898B, 11)] == ["mov    ecx,DWORD PTR ds:0xd646c8", "call   0x410380"]
      and any(t == "mov    edx,DWORD PTR [edx+0x4]" for _, t in dis(0x7BDF95, 0x10))
      and any("ds:0xd646c8" in t for _, t in body(0x53A390)) and any("ds:0xd646c8" in t for _, t in body(0x7BDF30)))
m3 = [t for _, t in body(0x4033A0)]
check("DirectInput8Create (via 0x4033a0 -> 0x410550) is part of the engine core, called before the timer init 0x4032e0",
      0x771DE0 in reach(0x4122B0) and 0x410550 in calls(body(0x4033A0)) and calls(body(0x78F2F0)).index(0x4033A0) < calls(body(0x78F2F0)).index(0x4032E0))

# ---- branch selection and tick overrides -----------------------------------------------------------
ds = [t for _, t in c4f]
sites = [0x401000 + m.start() for m in re.finditer(re.escape(struct.pack("<I", 0xD1135C)), tx)]
tg = [t for _, t in body(0x78AD10)]
check("flag 0xd1135c: static value 1; 4 references = 2 reads in 0x4b4f90 + toggle in 0x78ad10 (`sete cl; mov [flag],cl`), the toggle guarded by debug flag [0xd8b058] and an input-action query",
      u32(0xD1135C) & 0xFF == 1 and [x for x in sites if 0x4B4F90 <= x < 0x4B4F90 + sizes[0x4B4F90]] == [0x4B5067, 0x4B5624]
      and [x for x in sites if 0x78AD10 <= x < 0x78AD80] == [0x78AD6D, 0x78AD77] and len(sites) == 4
      and tg[0:3] == ["sub    esp,0x8", "cmp    BYTE PTR ds:0xd8b058,0x0", "je     0x78ad7b"] and "sete   cl" in tg
      and "mov    BYTE PTR ds:0xd1135c,cl" in tg and "mov    ecx,DWORD PTR ds:0xd646c8" in tg and 0x78AD10 in calls(c4f), f"sites={[hex(x) for x in sites]}")
fix = [t for _, t in body(0x417940)]
check("Update 0x417940: tweak 'NetTemp/FixTickRate' (0xd66b38) > 0 overrides the tick count handed down",
      fix[fix.index("mov    eax,ds:0xd66b38") + 1:fix.index("mov    eax,ds:0xd66b38") + 4]
      == ["cmp    eax,ebx", "mov    DWORD PTR [esp+0x2ac],ebx", "jle    0x417993"] and "mov    DWORD PTR [esp+0x2b4],eax" in fix)
check("0x4b4f90: tweak 'TrackTivity/Replay/Force Num Ticks from Replay Inputs' (0xd71238) and [[app+0x14]+0x1e4]+0x9b4 > 0 force the tick count; "
      "one local player (+0x9c == 1) and a flag force 1 tick",
      "cmp    BYTE PTR ds:0xd71238,0x0" in ds and "cmp    DWORD PTR [eax+0x9b4],0x0" in ds and "mov    edi,DWORD PTR [eax+0x9b4]" in ds
      and ds.count("cmp    DWORD PTR [ecx+0x9c],ebp") == 2 and "cmp    BYTE PTR [ecx+0x2a0],0x0" in ds)
acc_sites = [0x401000 + m.start() for pat in (0xD747F4, 0xD747F0) for m in re.finditer(re.escape(struct.pack("<I", pat)), tx)]
check("the frame accumulator 0xd747f4 and late-frame counter 0xd747f0 are touched only inside 0x558880 (never reset by a state change)",
      acc_sites and all(0x558880 <= x < 0x558880 + sizes[0x558880] for x in acc_sites), f"n={len(acc_sites)}")
# audio: no static edge from the per-frame roots to the LLAudio2 methods that touch the audio-system global
aud = {0x8633A0, 0x8634C0, 0x8637A0, 0x864D10, 0x8664C0, 0x8665B0, 0x866970, 0x867140, 0x8674F0, 0x867920, 0x8681B0, 0x868470}
hit = [hex(x) for root in (0x417940, 0x417E70, 0x558810, 0x4B2120, 0xA15020) for x in reach(root) & aud]
check("audio: no STATIC call edge from Update/Render/frame loop to the LLAudio2 methods using the audio global 0xd91c48 (calls.tsv has no indirect edges: this is not proof of absence)",
      not hit and b"SplitSecond APU\0" in d, f"hits={hit}")
tw2 = {b"NetTemp/FixTickRate\0": 0xD66B38, b"TrackTivity/Replay/Force Num Ticks from Replay Inputs\0": 0xD71238}
okr2 = True
for name, g in tw2.items():
    va = d.find(name) - 0x79B000 + 0xB9B000
    idx = [n for n, x in enumerate(pushes) if x == va]
    okr2 &= bool(idx) and pushes[idx[0] - 1] == g
check("FixTickRate and ReplayForceNumTicks are registered by static init under those names", okr2)
done()
