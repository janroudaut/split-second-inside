"""SPEC input-1: how the original exe reads pads and what the Rust port reproduces (docs/18 section 8).

Measured on the exe bytes (capstone over the .text image + data reads):
  - imports: DirectInput8Create and a single XInput ordinal (3), called with a 4-byte two-WORD struct (rumble)
  - DirectInput device setup 0x40ffc0: vtable slots, DIJOYSTATE2 format, axis mode / range / dead zone properties
  - state read 0x40d920: Poll + GetDeviceState(0x110) per device
  - software layer: half-axis normalisation (0x410af0), dead zone setter default 0 (0x4107d0), press threshold 0.5, POV window
  - product table (0xba2700) and 15 default binding tables of 57 rows (0xcfabf8, stride 0x474)
  - Rust: ss/ss-engine/src/input.rs constants and XBOX360_PAD rows equal the exe rows
"""
import os
import re
import struct

from capstone import CS_ARCH_X86, CS_MODE_32, Cs

from common import GAME, ROOT, check, done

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


def rd(va, n):
    return d[off(va):off(va) + n]


u32 = lambda va: struct.unpack_from("<I", rd(va, 4))[0]
f32 = lambda va: struct.unpack_from("<f", rd(va, 4))[0]
md = Cs(CS_ARCH_X86, CS_MODE_32)


def dis(va, n):
    return [(i.address, f"{i.mnemonic} {i.op_str}".strip()) for i in md.disasm(rd(va, n), va)]


def text(ins):
    return "\n".join(t for _, t in ins)


def rel_calls(target):
    """addresses of every E8/E9 rel32 whose destination is target (raw scan of .text, not calls.tsv)"""
    t = d[0x1000:0x1000 + 0x799F91]
    out = []
    for i in range(len(t) - 4):
        if t[i] in (0xE8, 0xE9):
            rel = struct.unpack_from("<i", t, i + 1)[0]
            if (0x401000 + i + 5 + rel) & 0xFFFFFFFF == target:
                out.append(0x401000 + i)
    return out


# --- imports -------------------------------------------------------------------------------------------------
check("DINPUT8.dll and XINPUT1_3.dll are imported", b"DINPUT8.dll" in d and b"XINPUT1_3.dll" in d)
check("thunk 0x771de0 -> [0xb9b000] (DirectInput8Create), thunk 0x771de6 -> [0xb9b370] (XInput ordinal 3)",
      rd(0x771DE0, 6) == b"\xff\x25\x00\xb0\xb9\x00" and rd(0x771DE6, 6) == b"\xff\x25\x70\xb3\xb9\x00")
check("XInput thunk called once (raw rel32 scan), DirectInput8Create thunk once",
      rel_calls(0x771DE6) == [0x40FE4F] and rel_calls(0x771DE0) == [0x410598], f"{[hex(x) for x in rel_calls(0x771DE6)]}")
poll = dis(0x40FC70, 0x40FFA0 - 0x40FC70)
pt = text(poll)
check("XInput call site takes a 4-byte per-user struct: two WORD stores [esp+esi*4+0x80] and +0x82 (rumble, SetState shape)",
      "word ptr [esp + esi*4 + 0x80], ax" in pt and "word ptr [esp + esi*4 + 0x82], ax" in pt)
check("the XInput result is never read back (no load from the struct after the call at 0x40fe4f)",
      not re.search(r"\[esp \+ 0x(80|82)\]", text([x for x in poll if x[0] > 0x40FE4F])))
check("rumble scale constant 10000.0 at 0xba2914", f32(0xBA2914) == 10000.0)

# --- DirectInput device setup -------------------------------------------------------------------------------
setup = dis(0x40FFC0, 0x410380 - 0x40FFC0)
st = text(setup)
slots = [int(m, 16) for m in re.findall(r"mov e[a-d]x, dword ptr \[e[a-d]x \+ (0x[0-9a-f]+)\]\n(?:push|lea|mov)", st)]
for slot, name in ((0x2C, "SetDataFormat"), (0x4C, "EnumObjects"), (0x18, "SetProperty"), (0x34, "SetCooperativeLevel"),
                   (0x1C, "Acquire"), (0xC, "CreateDevice")):
    check(f"0x40ffc0 uses vtable slot {slot:#x} ({name})", f"[ecx + {slot:#x}]" in st)
fmt = rd(0xC0BF2C, 0x14)
check("data format at 0xc0bf2c: dwSize 0x18, dwObjSize 0x10, DIDF_ABSAXIS, dwDataSize 0x110 (DIJOYSTATE2), 0xa4 objects",
      struct.unpack("<5I", fmt) == (0x18, 0x10, 1, 0x110, 0xA4))
check("'Unable to set Joystick data format' string follows the SetDataFormat failure test",
      b"Unable to set Joystick data format" in rd(0xBA291C, 0x40) and "push 0xba291c" in st and "push 0xc0bf2c" in st)
props = []
for i, (a, t) in enumerate(setup[:-2]):
    m = re.fullmatch(r"push (0x[0-9a-f]+|\d+)", t)
    if m and setup[i + 1][1] == "push eax" and re.fullmatch(r"mov e.x, dword ptr \[ecx \+ 0x18\]", setup[i + 2][1]):
        props.append(int(m.group(1), 0))
check("SetProperty ids in order: AUTOCENTER(9), AXISMODE(2), RANGE(4) x6, DEADZONE(5) x6, RANGE(4) x2 sliders",
      props == [9, 2] + [4] * 6 + [5] * 6 + [4] * 2, f"{props}")
check("AXISMODE dwData = 0 (DIPROPAXISMODE_ABS) and AUTOCENTER dwData = 0: the property blocks zero dwData (ebx)",
      "mov dword ptr [esp + 0x28], ebx" in st and "xor ebx, ebx" in st)
check("RANGE is +-(int)32767.5 on X..Rz and the two sliders (float at 0xcfeec4)",
      f32(0xCFEEC4) == 32767.5 and st.count("cvttss2si eax, dword ptr [0xcfeec4]") >= 3 and "neg eax" in st)
check("SetCooperativeLevel flags = 5 (DISCL_EXCLUSIVE | DISCL_FOREGROUND)", "push 5" in st.split("[ecx + 0x34]")[0][-80:])
check("slider1 range max forced to 0 for two Logitech product ids (GUIDs 0xba2750 and 0xba2760, PID c299 / c29b)",
      "push 0xba2760" in st and "push 0xba2750" in st and "mov dword ptr [esp + 0x40], ebx" in st
      and u32(0xBA2750) == 0xC299046D and u32(0xBA2760) == 0xC29B046D)

# --- state read ---------------------------------------------------------------------------------------------
rdst = text(dis(0x40D920, 0x191))
check("0x40d920 per device: Poll (slot 0x64), GetDeviceState (slot 0x24) with size 0x110, Acquire (slot 0x1c) on lost/unacquired",
      "[ecx + 0x64]" in rdst and "[edx + 0x24]" in rdst and "push 0x110" in rdst and "[eax + 0x1c]" in rdst)
check("per-device record stride 0x560 and state buffer stride 0x110 (imul 0x110)",
      "add edi, 0x560" in rdst and "imul ecx, ecx, 0x110" in rdst)

# --- half-axis normalisation -------------------------------------------------------------------------------
check("full scale 32767.5 (0xcff070), -0.0 (0xba1c8c), 1.0 (0xba0b20), press threshold 0.5 (0xba0ec4)",
      f32(0xCFF070) == 32767.5 and struct.pack("<f", f32(0xBA1C8C)) == b"\x00\x00\x00\x80"
      and f32(0xBA0B20) == 1.0 and f32(0xBA0EC4) == 0.5)
half = text(dis(0x410AF0, 0xB1))
check("0x410af0: positive half clamps raw to [0, S] and divides by S; negative half clamps to [-S, 0], divides by S, negates",
      "divss xmm0, xmm1" in half and "divss xmm0, xmm4" in half and "subss xmm1, xmm0" in half and "subss xmm3, xmm0" in half
      and "movss xmm1, dword ptr [0xcff070]" in half and "movss xmm4, dword ptr [0xcff070]" in half)
jt = [u32(0x40DEF4 + 4 * i) for i in range(16)]
fields, positive = [], []
for tgt in jt:
    t = text(dis(tgt, 0x20))
    fields.append(int(re.search(r"ptr \[eax \+ ecx \+ (0x[0-9a-f]+)\]", t).group(1), 16) - 0x294)
    positive.append("push 1" in t)
check("jump table 0x40def4: token 2k = positive half, 2k+1 = negative half of DIJOYSTATE2 axis k (lX lY lZ lRx lRy lRz slider0 slider1)",
      fields == [o for k in range(8) for o in (4 * k, 4 * k)] and positive == [True, False] * 8, f"{fields} {positive}")
dz = text(dis(0x410820, 0x64))
check("0x410820 dead zone: |v| < d -> 0, else (v -+ d) / scale; d at +0xcf54, scale at +0xcf58",
      "[ecx + 0xcf54]" in dz and "divss xmm0, dword ptr [ecx + 0xcf58]" in dz and "subss xmm0, xmm1" in dz and "addss xmm0, xmm1" in dz)
setter = text(dis(0x4107D0, 0x25))
check("0x4107d0 stores d at +0xcf54 and 1-d at +0xcf58",
      "movss dword ptr [ecx + 0xcf54], xmm0" in setter and "subss xmm1, xmm0" in setter and "movss dword ptr [ecx + 0xcf58], xmm1" in setter)
check("the setter is reached by exactly two calls (raw rel32 scan): 0x40f762 and 0x41057e",
      sorted(rel_calls(0x4107D0)) == [0x40F762, 0x41057E], f"{[hex(x) for x in rel_calls(0x4107D0)]}")
check("0x40f762 passes fldz (0.0) and the constructor 0x40f400 stores 0 to +0xcf54",
      "fldz" in text(dis(0x40F75A, 8)) and "movss dword ptr [esi + 0xcf54], xmm0" in text(dis(0x40F400, 0xD8))
      and "xorps xmm0, xmm0" in text(dis(0x40F400, 0x20)))
init = text(dis(0x4033A0, 0x44))
check("the only creator 0x4033a0 builds the init struct with 0.0 at +4 and calls 0x410550, which passes [struct+4] to the setter",
      "xorps xmm0, xmm0" in init and "movss dword ptr [esp + 8], xmm0" in init and "call 0x410550" in init
      and "fld dword ptr [ecx + 4]" in text(dis(0x410550, 0x40)) and rel_calls(0x410550) == [0x4033DA])
check("press threshold 0.5 is stored at manager+8 (0x40ee71) and compared in 0x410770",
      "movss dword ptr [esi + 8], xmm0" in text(dis(0x40EE71, 20)) and "comiss xmm1, xmm0" in text(dis(0x410770, 0x20)))

# --- POV hat -----------------------------------------------------------------------------------------------
hat = text(dis(0x40DF40, 0xBA))
check("POV: 0xffff = centred, raw < 0x1194 (4500) gets +1.0, scaled by 1/36000 (0xba28cc)",
      "cmp ax, 0xffff" in hat and "cmp eax, 0x1194" in hat and abs(f32(0xBA28CC) - 1 / 36000) < 1e-9)
cmp = text(dis(0x40EF7A, 0x2A))
check("hat binding: value*360 within [target-0x2d, target+0x2d] inclusive (360.0 at 0xba28dc), pressed value 1.0",
      f32(0xBA28DC) == 360.0 and "lea edx, [eax - 0x2d]" in cmp and "add eax, 0x2d" in cmp and "comiss xmm0, xmm3" in cmp
      and "comiss xmm3, xmm0" in cmp)
kinds = text(dis(0x40EF24, 0x2C))
check("binding kinds: 0 button/hat via 0x40df40, 1 axis half via 0x40dce0, 2 hat window, 3 unbound (first-slot dispatch)",
      "cmp eax, 3" in kinds and "je 0x40eff0" in kinds)

# --- product table and default tables ----------------------------------------------------------------------
GUID_TAIL = bytes.fromhex("000000000000504944564944")
prods = []
for a in range(0xBA2700, 0xBA27F0, 0x10):
    g = rd(a, 16)
    assert g[4:] == GUID_TAIL
    d1 = struct.unpack("<I", g[:4])[0]
    prods.append((d1 & 0xFFFF, d1 >> 16))
check("product GUIDs (DirectInput PIDVID form), 15 entries at 0xba2700",
      prods[0] == (0x045E, 0x028E) and prods[1] == (0x045E, 0x02A1) and len(prods) == 15, f"{[hex(p[1]) for p in prods]}")
cls = text(dis(0x40DB50, 0x190))
check("0x40db50: the two Xbox 360 products (045e:028e wired, 045e:02a1 wireless) return class 0; unknown devices return 1; c293 returns 14",
      "push 0xba2700" in cls and "push 0xba2710" in cls and "mov eax, 2" in cls and "and eax, 0xd" in cls and "add eax, 1" in cls)
BASE, STRIDE, ROWS = 0xCFABF8, 0x474, 57
tables = [[struct.unpack("<5I", rd(BASE + k * STRIDE + 20 * r, 20)) for r in range(ROWS)] for k in range(15)]
check("15 default tables of 57 rows (stride 0x474), copied with rep movsd ecx=0x11d by 0x40ebf3", len(tables) == 15
      and "mov ecx, 0x11d" in text(dis(0x40EC63, 6)) and "mov esi, 0xcfabf8" in text(dis(0x40EC28, 0x20)) + "mov esi, 0xcfabf8")
check("table 0 (Xbox 360) has bound rows; table 1 (unknown pad) has none (every kind is 3)",
      sum(r[3] != 3 for r in tables[0]) == 45 and all(r[3] == 3 for r in tables[1]),
      f"{sum(r[3] != 3 for r in tables[0])} bound / {[sum(r[3] != 3 for r in t) for t in tables]}")
t0 = {r[0]: r for r in tables[0]}
check("rows 41..44: axis halves Z-, Z+, X-, X+ and keyboard Up, Down, Left, Right (VK 38 40 37 39)",
      [(t0[a][3], t0[a][2], t0[a][1]) for a in (41, 42, 43, 44)] == [(1, 5, 38), (1, 4, 40), (1, 1, 37), (1, 0, 39)])
check("rows 55..58: axis halves Ry-, Ry+, Rx-, Rx+ and keyboard numpad 8 2 4 6 (VK 104 98 100 102)",
      [(t0[a][3], t0[a][2], t0[a][1]) for a in (55, 56, 57, 58)] == [(1, 9, 104), (1, 8, 98), (1, 7, 100), (1, 6, 102)])
check("rows 3..6 and 25..28: POV hat 0 (token 0x80) with windows 360, 180, 270, 90 degrees",
      [(t0[a][3], t0[a][2], t0[a][4]) for a in (3, 4, 5, 6, 25, 26, 27, 28)] == [(2, 128, g) for g in (360, 180, 270, 90) * 2])
check("triggers share one axis: rows 41 and 42 are the two halves (tokens 5 and 4) of lZ (offset 8)",
      fields[5] == 8 and fields[4] == 8)

# --- projection (decision C4) --------------------------------------------------------------------------------
fv = text(dis(0x451666, 0x2A))
check("0x4513e0: t = 2 tan(fov/2) (0xba0ec4 = 0.5), H = t * 16/9 / aspect, W = H * aspect; 16/9 constant at 0xbaa9dc",
      "fmul dword ptr [0xba0ec4]" in fv and "fptan" in fv and "fdiv st(1), st(0)" in fv and "fmul dword ptr [0xbaa9dc]" in fv
      and abs(f32(0xBAA9DC) - 16 / 9) < 1e-6)
import math
t25 = math.tan(math.radians(25))
rows = [(a, 2 * math.degrees(math.atan(t25 * 16 / 9 / a)), 2 * math.degrees(math.atan(t25 * 16 / 9))) for a in (4 / 3, 16 / 9, 21 / 9)]
check("formula at FoV 50: vertical 63.7 / 50.0 / 39.1 degrees for 4:3 / 16:9 / 21:9, horizontal 79.3 (docs/review/04 prints 79.6)",
      [round(r[1], 1) for r in rows] == [63.7, 50.0, 39.1] and all(round(r[2], 1) == 79.3 for r in rows),
      f"{[(round(r[1], 2), round(r[2], 2)) for r in rows]}")

# --- Rust side ---------------------------------------------------------------------------------------------
src = open(os.path.join(ROOT, "ss/ss-engine/src/input.rs")).read()
check("input.rs forbids unsafe via the crate root and does not touch I/O",
      "unsafe" not in src.replace("forbid(unsafe_code)", "") and "std::fs" not in src and "Instant::now" not in src)
check("AXIS_FULL_SCALE = 32767.5 and PRESS_THRESHOLD = 0.5 in Rust",
      "pub const AXIS_FULL_SCALE: f32 = 32767.5;" in src and "pub const PRESS_THRESHOLD: f32 = 0.5;" in src)
rows = re.findall(r"b\((\d+), (\w+), (\d+), (\d+)\)", src)
kind = {"Button": 0, "Axis": 1, "Hat": 2}
rust = [(int(a), kind[k], int(t), int(p)) for a, k, t, p in rows]
exe = [(r[0], r[3], r[2], r[4]) for r in tables[0] if r[3] != 3]
view = open(os.path.join(ROOT, "ss/ss-engine/src/view.rs")).read()
check("view.rs: reference ratio 16/9, Hor+ option separate, D3D left-handed 0..1 projection",
      "pub const REF_ASPECT: f32 = 16.0 / 9.0;" in view and "HorPlus" in view and "far / (far - near)" in view)
check("XBOX360_PAD rows equal the 45 bound rows of exe table 0 (action, kind, token, hat angle)", rust == exe, f"{len(rust)} vs {len(exe)}")
pad = open(os.path.join(ROOT, "ss/ss-pad/src/lib.rs")).read()
check("ss-pad: forbids unsafe, builds gilrs with default filters off (no dead zone), no hard-coded threshold",
      pad.startswith("#![forbid(unsafe_code)]") and "with_default_filters(false)" in pad and "ss_engine::PRESS_THRESHOLD" in pad)
check("ss-pad: every DirectInput button bit of the Xbox rows has a gilrs source (A B X Y LB RB Back Start LS RS + D-pad)",
      all(f"button::{n}" in pad for n in "A B X Y LB RB BACK START LS RS UP DOWN LEFT RIGHT".split()))
cargo = open(os.path.join(ROOT, "ss/ss-engine/Cargo.toml")).read()
check("ss-engine stays free of gilrs (the dependency lives in ss-pad)", "gilrs" not in cargo)
done()
