"""SPEC drive-2: the suspension unit, the kinematic snapshot and the small hooks of the vehicle update (docs/review/06b section 13.8, docs/36).

Measured on SplitSecond.exe by static disassembly (capstone) and on the extracted archives, then on the Rust crate:
  - `0x8bd9e0` is the suspension: ray results `0x8c5c60`, spring impulse `0x8c5630`, graphical penetration; its callees, entry stride, literals and tweaks
  - the suspension rays are `radius + spring length` long, cast by `0x8c0a20` from `veh+0x340` to `veh+0x3c0`; the 50 m rays are the clearance job of `0x8c0bf0`
  - the material type -> surface slot table (`0xc1ad68`) and the slot names (`0xd3c258`, the order of the `SurfaceMaterials` registrar)
  - the wheel centres come from `<car>.rdata` (`0x8da170`, 56 bytes); 39 of the 68 car names have one; the others keep the constructor values (`0x8e1900`)
  - the kinematic snapshot `0x8be590` with the ground frame `0x8be1d0`, the clearance half of `0x8bfd60`
  - the hooks `0x8bf2f0`, `0x8d1380`, `0x8d1010`, `0x8d0290` -> `0x8cfe60` (callees, bounds, literals)
  - the golden vectors of these functions are what the interpreter produces; `cargo test -p ss-vehicle` replays them bit for bit
"""
import csv
import glob
import os
import re
import struct
import subprocess
import sys

from common import GAME, ROOT, check, done, hash_path, out_walk

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import capstone  # noqa: E402
from disasm import EXE, cstr, f32, load, read, u32  # noqa: E402

if not os.path.exists(EXE):
    print("SKIP game executable absent")
    sys.exit(0)

data = load()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
F = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}


def insns(a):
    return list(md.disasm(read(data, a, F[a]), a))


def calls(a):
    return [int(i.op_str, 16) for i in insns(a) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def retn(a):
    r = [i for i in insns(a) if i.mnemonic == "ret"]
    return (r[-1].op_str if r else None)


def has(a, mnem, ops):
    return any(i.mnemonic == mnem and i.op_str == ops for i in insns(a))


# ---------------------------------------------------------------- 1. the suspension unit
check("0x8bd9e0 (455 bytes, ret 4) calls 0x8c5c60 (ray results), 0x8c5630 (spring), 0x8c5a30 (graphical penetration, once per wheel) and the position setter 0x6319d0; "
      "the push is gated by the byte 0xd486c4 and the state 0x1d, over 4 wheels",
      (F[0x8BD9E0], retn(0x8BD9E0)) == (455, "4") and calls(0x8BD9E0) == [0x8C5C60, 0x8C5630, 0x8C5A30, 0x6319D0]
      and has(0x8BD9E0, "cmp", "byte ptr [0xd486c4], 0") and has(0x8BD9E0, "cmp", "dword ptr [esi + 0x67c], 0x1d") and has(0x8BD9E0, "cmp", "edi, 4"))
check("0x8c5c60 (1,776 bytes, ret 0xc): recomputes the ray block 0x8c5400, the box 0x8c5170, sets the phantom box 0x6300d0, looks the material up (0x5fd810, surface table 0x7d7040), "
      "falls back to 0x8c5540 on a miss; the 4 hit entries of the ray job at veh+0x1908 have stride 0x60 (cmp eax, 0x180)",
      (F[0x8C5C60], retn(0x8C5C60)) == (1776, "0xc") and calls(0x8C5C60) == [0x8C5400, 0x8C5170, 0x6300D0, 0x5FD810, 0x7D7040, 0x7A4970, 0x7A4840, 0x8C5540]
      and has(0x8C5C60, "cmp", "eax, 0x180") and has(0x8C5C60, "add", "eax, 0x60") and has(0x8C5C60, "cmp", "byte ptr [edx + eax + 0x18aa], 0"))
check("0x8c5400 (314 bytes) builds start, direction and end of the 4 rays with 0x8c4da0, 0x65f790 (point) and 0x65f850 (vector); 0x8c5630 (715 bytes, ret 0x10) evaluates two curves "
      "(force, relax), reads the mass 0x629150, wakes the body 0x6345f0 and calls motion slot +0x4c; 0x8c5a30 (185 bytes, ret 8) and 0x8c5540 (230 bytes, ret 8) have no callee",
      calls(0x8C5400) == [0x8C4DA0, 0x65F790, 0x65F850] and F[0x8C5400] == 314
      and (F[0x8C5630], retn(0x8C5630)) == (715, "0x10") and calls(0x8C5630) == [0x579220, 0x579220, 0x629150, 0x6345F0] and has(0x8C5630, "mov", "eax, dword ptr [eax + 0x4c]")
      and (F[0x8C5A30], retn(0x8C5A30), calls(0x8C5A30)) == (185, "8", []) and (F[0x8C5540], retn(0x8C5540), calls(0x8C5540)) == (230, "8", []))
check("literals: 0xd487a8 = 0.35 (tweak RejectWheelRaycastWithNonVerticalSurfacesCosLimit, compared with the world-up component of the normal), byte 0xd486c4 = 1 (doSuspensionPenetrationCode), "
      "0xba1a80 = 0.2 (largest push), 0xba0d54 = -1.0, 0xc35238 = 50.0",
      round(f32(data, 0xD487A8), 6) == 0.35 and data[0xD486C4 - 0x400000] == 1 and round(f32(data, 0xBA1A80), 6) == 0.2 and f32(data, 0xBA0D54) == -1.0 and f32(data, 0xC35238) == 50.0)

# ---------------------------------------------------------------- 2. the two ray jobs
j0 = insns(0x8C0A20)
check("0x8c0a20 (452 bytes, ret 4) casts the suspension job veh+0x1908 from veh+0x340+16k to veh+0x3c0+16k (the starts and ends 0x8c5400 left) against the ray phantom [veh+0x33c]",
      (F[0x8C0A20], retn(0x8C0A20)) == (452, "4") and calls(0x8C0A20) == [0x53D2E0, 0x53D180, 0x79E900, 0x540C50, 0x540CD0]
      and has(0x8C0A20, "lea", "esi, [edi + 0x348]") and has(0x8C0A20, "movss", "xmm0, dword ptr [esi + 0x78]") and has(0x8C0A20, "mov", "edx, dword ptr [edi + 0x33c]"))
check("0x8c0bf0 (565 bytes, ret 4) builds the long job veh+0x190c: from = start + direction * length (veh+0x400+4k), to = from + 50.0, only for wheels whose suspension entry has no body (cmp [edx+0x50], 0)",
      (F[0x8C0BF0], retn(0x8C0BF0)) == (565, "4") and calls(0x8C0BF0) == [0x53D2E0, 0x79E890] and has(0x8C0BF0, "movss", "xmm7, dword ptr [0xc35238]") and has(0x8C0BF0, "cmp", "dword ptr [edx + 0x50], 0")
      and has(0x8C0BF0, "mov", "edx, dword ptr [edi + 0x190c]"))

# ---------------------------------------------------------------- 3. tables: material -> surface slot, slot names
src = open(os.path.join(ROOT, "ss/ss-vehicle/src/suspension.rs")).read()
rust_tab = [int(x) for x in re.search(r"SURFACE_OF_MATERIAL: \[i32; 26\] = \[(.*?)\];", src).group(1).split(",")]
exe_tab = [struct.unpack_from("<i", data, 0xC1AD68 - 0x400000 + 20 * i)[0] for i in range(26)]
check("SURFACE_OF_MATERIAL (26 material types) is the first word of the 20-byte records at 0xc1ad68 read by 0x7d7040 (mov eax,[eax*4+0xc1ad68] after lea eax,[eax+eax*4])",
      rust_tab == exe_tab and has(0x7D7040, "mov", "eax, dword ptr [eax*4 + 0xc1ad68]") and has(0x7D7040, "lea", "eax, [eax + eax*4]"), str(exe_tab))
names = [cstr(data, u32(data, 0xD3C258 + 4 * i)) for i in range(12)]
hsrc = open(os.path.join(ROOT, "ss/ss-vehicle/src/handling.rs")).read()
rust_names = re.findall(r'"(HANDLING_[A-Z_]+)"', hsrc)
check("the 12 surface slots are named, in order, by the table 0xd3c258 that the SurfaceMaterials registrar 0x8dd3a0 walks (call 0x7d7050 with edi = 0..11); the file sections are the lower-cased names with spaces",
      rust_names == names and has(0x8DD3A0, "call", "0x7d7050") and names[0] == "HANDLING_TRACK" and names[11] == "HANDLING_NOT_DRIVEABLE", str(names))

# ---------------------------------------------------------------- 4. <car>.rdata
check("0x8c3590 reads `%s%s.rdata` (0xc35cd8) next to the .params file and hands it to 0x8da170 (365 bytes, ret 4), which reads two header words then 4 x 3 floats and calls the hub setter 0x8e1cc0 (393 bytes, ret 4)",
      cstr(data, 0xC35CD8) == "%s%s.rdata" and 0x8DA170 in calls(0x8C3590) and calls(0x8DA170) == [0x403010, 0x403080, 0x8E1CC0] and (F[0x8E1CC0], retn(0x8E1CC0)) == (393, "4"))
cars = {}
for dp, _, fs_ in out_walk(os.path.join(ROOT, "out")):
    for f_ in fs_:
        if f_.endswith(".txt"):
            m_ = re.match(rb"!directory: /Vehicles/Config/([^\r\n/]*)", open(os.path.join(dp, f_), "rb").read(120))
            if m_:
                cars[f_[:-4]] = m_.group(1).decode()
if cars:
    names_ = sorted(set(cars.values()))
    have, centres = [], {}
    for c_ in names_:
        g = glob.glob(os.path.join(ROOT, "out/*/_unnamed/%08x.*" % hash_path("vehicles/handling/configs/%s.rdata" % c_.lower())))
        if g:
            d = open(g[0], "rb").read()
            if len(d) == 56 and struct.unpack_from("<2I", d)[0:2] == (1, 4):
                have.append(c_)
                centres[c_] = struct.unpack_from("<12f", d, 8)
    missing = sorted(set(names_) - set(have))
    check("39 of the 68 distinct car names (71 files, three repeat a header) have a 56-byte `.rdata` (header 1, 4; 12 floats) in the archives; the 29 others are the 28 AI variants and Default",
          len(cars) == 71 and len(names_) == 68 and len(have) == 39 and len(missing) == 29 and all(c_.startswith("AI") for c_ in missing if c_ != "Default") and "Default" in missing
          and all(not c_.startswith("AI") for c_ in have), str(missing[:3]))
    m = centres["Musclecar_12"]
    check("Musclecar_12 wheel centres: front +x (0.858, 0.318, 1.321), front -x, rear +x (0.92, 0.339, -1.307), rear -x; x of the pairs mirrored within 3 mm, z shared by the pair",
          abs(m[0] - 0.8583) < 1e-3 and abs(m[1] - 0.3175) < 1e-3 and abs(m[2] - 1.3206) < 1e-3 and abs(m[6] - 0.92) < 1e-3 and abs(m[8] + 1.3066) < 1e-3
          and abs(m[0] + m[3]) < 3e-3 and abs(m[2] - m[5]) < 1e-3 and abs(m[6] + m[9]) < 3e-3)
d = [f32(data, a_) for a_ in (0xC3A2F4, 0xC3A2F8, 0xBBF400, 0xC3A2EC, 0xC3A2F0, 0xBCF274, 0xC3A328, 0xBB8D9C)]
check("constructor 0x8e1900 wheel centres of the cars without `.rdata`: x 0.86 / 0.92, z 1.32 / -1.31, y = spring length (0.66 front, 0.57 rear) + wheel radius 0.37 (the values the Rust crate uses)",
      [round(x, 6) for x in d] == [0.86, 1.32, 0.92, -1.31, -0.92, 0.66, 0.57, 0.37])

# ---------------------------------------------------------------- 5. snapshot and clearance
check("0x8be590 (1,203 bytes, ret 4) copies the origin to veh+0x175c, the columns to +0x177c/178c/179c, the velocities to +0x17bc/+0x17cc (previous ones to +0x17dc/+0x17ec), calls the ground frame 0x8be1d0 (959 bytes, ret 4, no callee), "
      "the inverse-cosine CRT 0x758980 and the matrix to quaternion 0x579a40",
      (F[0x8BE590], retn(0x8BE590)) == (1203, "4") and calls(0x8BE590) == [0x8BC000, 0x8CF9D0, 0x579A40, 0x8BE1D0, 0x758980] and (F[0x8BE1D0], retn(0x8BE1D0), calls(0x8BE1D0)) == (959, "4", [])
      and has(0x8BE590, "fstp", "dword ptr [esi + 0x175c]") and has(0x8BE590, "movss", "dword ptr [esi + 0x1804], xmm1"))
check("ground frame constants: best-dot floor -9.99 (0xc3526c), forward fallback length 1e-6 (0xc35218), speed epsilon 1e-5 (0xc38cb8), default direction (0, 0, 1) (0xd1f9c0..), angle gate 0.1 (0xba0d5c)",
      all(abs(f32(data, a_) - w_) <= 1e-6 * max(1.0, abs(w_)) for a_, w_ in zip((0xC3526C, 0xC35218, 0xC38CB8, 0xD1F9C0, 0xD1F9C4, 0xD1F9C8, 0xBA0D5C), (-9.99, 1e-06, 1e-05, 0.0, 0.0, 1.0, 0.1))))
check("0x8bfd60 (452 bytes, ret 4): the clearance of a wheel is 0 when its suspension entry has a body, the long-ray length minus the wheel radius (cfg+0xcd8 + 4a) when the long job hit, 50.0 otherwise; "
      "the sum veh+0x1900 is only written there and by the constructors (never cleared during play)",
      (F[0x8BFD60], retn(0x8BFD60), calls(0x8BFD60)) == (452, "4", []) and has(0x8BFD60, "cmp", "dword ptr [edx + eax + 0x50], 0") and has(0x8BFD60, "movss", "xmm5, dword ptr [0xc35238]")
      and has(0x8BFD60, "subss", "xmm0, dword ptr [edx + eax*4 + 0xcd8]"))

# ---------------------------------------------------------------- 6. the small hooks
check("hung up 0x8bf2f0 (229 bytes, ret 4, no callee): tweaks 5 mph (0xd4862c) and 5 s (0xd48634); the flag veh+0x18a4 is set when the timer veh+0x18a0 passes the limit",
      (F[0x8BF2F0], retn(0x8BF2F0), calls(0x8BF2F0)) == (229, "4", []) and f32(data, 0xD4862C) == 5.0 and f32(data, 0xD48634) == 5.0 and has(0x8BF2F0, "mov", "byte ptr [ecx + 0x18a4], 1"))
check("draft machine 0x8d1380 (260 bytes, ret 0xc, no callee) on the holder at veh+0x5d8; its constructor 0x8d14a0 (100 bytes) stores 99999.0 (0xd48c08..10) in +0x28..+0x30 and -1 in +0x14",
      (F[0x8D1380], retn(0x8D1380), calls(0x8D1380)) == (260, "0xc", []) and F[0x8D14A0] == 100 and [f32(data, a_) for a_ in (0xD48C08, 0xD48C0C, 0xD48C10)] == [99999.0] * 3
      and has(0x8D14A0, "mov", "dword ptr [eax + 0x14], 0xffffffff"))
check("area effect 0x8d1010 (689 bytes, ret 0xc) reads the mass 0x629150, wakes the body 0x6345f0 and applies an impulse through motion slot +0x48; the tweak 0xd48bd4 = 1.0 scales the steering kick",
      (F[0x8D1010], retn(0x8D1010)) == (689, "0xc") and calls(0x8D1010) == [0x629150, 0x6345F0] and has(0x8D1010, "mov", "edx, dword ptr [edx + 0x48]") and f32(data, 0xD48BD4) == 1.0)
reg = [r_.split("\t") for r_ in open(os.path.join(ROOT, "analysis/vehicle-registry-all.tsv")).read().split("\n")[1:] if r_.count("\t") > 4]
gw = {r_[3]: r_[5] for r_ in reg if r_[2] == "Chassis/GreasedWall"}
check("greased wall 0x8d0290 (21 bytes, ret 8) -> 0x8cfe60 (403 bytes, ret 8) calls the frame copy 0x8c64c0, the sign 0x4496d0 and the torque setter 0x6800c0; "
      "settings Chassis/GreasedWall/{MaxSpeed 0xc8, MinSteer 0xcc, MinThrottle 0xd0, TorqueMagnitude 0xd4}; torque scale 150000.0 (0xc0e218)",
      (F[0x8D0290], retn(0x8D0290)) == (21, "8") and calls(0x8D0290) == [0x8CFE60] and (F[0x8CFE60], retn(0x8CFE60)) == (403, "8") and calls(0x8CFE60) == [0x8C64C0, 0x4496D0, 0x6800C0]
      and f32(data, 0xC0E218) == 150000.0 and gw == {"MaxSpeed": "0xc8", "MinSteer": "0xcc", "MinThrottle": "0xd0", "TorqueMagnitude": "0xd4"}, str(gw))

# ---------------------------------------------------------------- 7. golden vectors and Rust
names = ["suspension", "snapshot", "clearance", "hungup", "draft", "areaeffect", "greasedwall", "dicking", "contact", "draftfeed", "boxpush"]
check("golden vectors of the new functions are exactly what the interpreter tools/vehicle/emu.py produces from the executable bytes",
      subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/golden.py"), "check"] + names, capture_output=True).returncode == 0)
fp = os.path.join(ROOT, "specs/data/vehicle-golden-")
check("each new golden file has at least 80 cases", all(sum(1 for _ in open(fp + n + ".tsv")) >= 80 for n in names))
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-vehicle", "--lib"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-vehicle --lib passes, the golden replays included (suspension, snapshot, clearance, hung up, draft, area effect, greased wall)", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-vehicle", "-p", "ss-driving"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("ss-vehicle and ss-driving build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))
done()
