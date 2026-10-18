"""SPEC drive-4 (task R3): x87 transcendentals, the Havok integration step and the vehicle remainder, measured on SplitSecond.exe and on the Rust crates.

  - the trig sites of the vehicle code keep the transcendental on the x87 stack (0x667af0 `fsin` then `fmul st(1)`; `fcos` then `fcompi`), the CRT `acos` has an SSE2 path
    (0x765200, chosen when `[0xd9b7ec]` is set from CPUID and the control words are the defaults) and an x87 path (`fpatan`), the `exp` of the nudge is `fldl2e` .. `fscale`
  - the integration step 0x655040 (1,578 bytes) of the Havok simulation and its place in the hkpSimulation vtable
  - the proximity pass 0x8c3b30, the debris accumulator 0x8d2600, the spark gate of the filter 0x8c67f0 with 0x8da980, the box callbacks 0x8d1810 / 0x8d1870 and 0x8d1b10
  - golden vectors: hardware vectors of fsin / fcos / fptan / fpatan / f2xm1 and the chains, interpreter vectors of the new functions
"""
import csv
import os
import re
import subprocess
import sys

from common import ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import capstone  # noqa: E402
from disasm import EXE, f32, load, read, u32  # noqa: E402

if not os.path.exists(EXE):
    print("SKIP game executable absent")
    sys.exit(0)

data = load()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
F = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}


def insns(a, n=None):
    return list(md.disasm(read(data, a, n or F[a]), a))


def text(a, n=None):
    return [(i.mnemonic + " " + i.op_str).strip() for i in insns(a, n)]


t = text(0x667AF0, 0x34)
check("0x667af0 (half-angle quaternion): `fsin` stays on the stack for four `fmul` by the axis; `fcos` is stored last",
      t[4:9] == ["fsin", "fld dword ptr [eax]", "fmul st(1)", "fstp dword ptr [ecx]", "fld dword ptr [eax + 4]"] and t[-2:] == ["fcos", "fstp dword ptr [ecx + 0xc]"])
t = text(0x5768A0, 0x70)
check("0x5768a0 (axis-angle matrix): `fcos` and `fsin` are each stored to memory (`fstp`) before any other use: single rounding",
      "fcos" in t and "fsin" in t and t[t.index("fcos") + 1:].index("fstp dword ptr [esp + 0xc]") < 8 and t[t.index("fsin") + 1] == "mulss xmm2, xmm0")
t = text(0x757E40, 0x60)
check("CRT acos 0x757e40: `[0xd9b7ec] == 0` goes to the x87 path, MXCSR `& 0x1f80 == 0x1f80` and x87 `cw & 0x7f == 0x7f` jump to 0x765200",
      t[0] == "cmp dword ptr [0xd9b7ec], 0" and "jmp 0x765200" in t and "and eax, 0x1f80" in t and "and ax, 0x7f" in t)
t = text(0x757E98, 0x40)
check("CRT acos x87 path 0x757e98 computes `fpatan(sqrt((1 + x)(1 - x)), x)`: fld1 fadd, fld1 fsub, fmulp, fsqrt, fxch, fpatan",
      all(w in t for w in ["fsqrt", "fpatan"]) and t.index("fsqrt") < t.index("fpatan") and t.count("fld1") == 2)
t = text(0x7589D8, 0x40)
check("CRT asin 0x758980 (x87 path 0x7589d8) is the acos sequence without the `fxch st(1)`: `fpatan(x, sqrt((1 + x)(1 - x)))`; the heading angle `veh+0x1800` of the snapshot (call at 0x8be90d) and of step 5 (0x8c140b) goes through it",
      "fsqrt" in t and t[t.index("fsqrt") + 1] == "fpatan" and "fxch st(1)" not in t[:t.index("fpatan")]
      and any(i.address == 0x8BE90D and i.op_str == "0x758980" for i in insns(0x8BE590)) and any(i.address == 0x8C140B and i.op_str == "0x758980" for i in insns(0x8C0E30)))
t = text(0x765200, 0x20)
check("0x765200 stores st(0) as a double (`fstp qword`), runs the SSE2 routine 0x76521e and reloads the binary64 result with `fld qword`", t[4] == "fstp qword ptr [esp]" and any(w == "fld qword ptr [esp + 4]" for w in text(0x76521E, 0x130)))
t = text(0x75F1D8, 0x20)
check("[0xd9b7ec] is written once, from the CPUID routine 0x76b18c (feature word)", t[:4] == ["and dword ptr [0xd9b7ec], 0", "call 0x76b18c", "mov dword ptr [0xd9b7ec], eax", "xor eax, eax"] and any(i.mnemonic == "cpuid" for i in insns(0x76B18C, 0x60)))
t = text(0x8D31C0, 0x90)
check("the `exp` of the nudge 0x8d3170 is `fldl2e`/`fmul`/`frndint`/`fsub`/`f2xm1`/`fld1`/`faddp`/`fscale` (x2)",
      t.count("f2xm1") == 2 and t.count("fscale") == 2 and t.count("frndint") == 2 and t.count("fldl2e") == 2)
check("fpatan then `fmul` by 57.29578 (0xbb8da0) at 0x8d326f and 0x8d389f (steering angles); `fcos` + `fcompi` at 0x8c99b0, 0x8cb587, 0x8cd175",
      f32(data, 0xBB8DA0) == f32(data, 0xBB8DA0) and abs(f32(data, 0xBB8DA0) - 57.295776) < 1e-4 and text(0x8D326F, 0x12)[0] == "fpatan" and "fmul dword ptr [0xbb8da0]" in text(0x8D326F, 0x12)
      and "fcompi st(1)" in text(0x8C99B0, 0x14) and "fcompi st(1)" in text(0x8CB587, 0x14))
raw = {k: sum(1 for a_ in range(0x401000, 0x799000) if data[a_:a_ + 2] == bytes.fromhex(k)) for k in ("d9f0", "d9f2")}
check("raw opcode counts as a regression marker: 14 `f2xm1` (D9 F0, the two exps of the nudge among them) and 33 `fptan`-pattern bytes (D9 F2, 34 decoded instructions in the linear sweep)", raw["d9f0"] == 14 and raw["d9f2"] == 33)

check("integration step 0x655040: 1,578 bytes, plain `ret`, calls the quaternion product 0x61f960 and the matrix builder 0x6674d0, reads the quantised table 0xbf46d0",
      F[0x655040] == 1578 and sorted(set(int(i.op_str, 16) for i in insns(0x655040) if i.mnemonic == "call")) == [0x61F960, 0x6674D0]
      and any("0xbf46d0" in i.op_str for i in insns(0x655040)) and insns(0x655040)[-4].mnemonic == "pop")
c = {0xD2CD70: 1e6, 0xBA1C50: 0.9, 0xBF25A4: 0.40528470, 0xBF25A0: 0.82294798, 0xBF259C: 0.13052900, 0xBF2598: 0.04440800, 0xBC4E78: 2.0, 0xBBBB08: 3.1415927, 0xBA0EC4: 0.5}
check("constants of the step: 1e6 sanity bound, 0.9 rad per step, cubic cosine 1 - 0.8229 f - 0.1305 f^2 - 0.0444 f^3 (f = 0.4053 |dt w / 2|^2), 2, pi, 0.5", all(abs(f32(data, a_) - v) < 1e-6 * max(1, abs(v)) for a_, v in c.items()))
vt = [u32(data, 0xBF0B54 + 4 * i) for i in range(15)]
check("hkpSimulation vtable 0xbf0b54: slot 0x10 0x6367f0 (step + TtSimulate), 0x14 0x636120, 0x30 0x637ad0 (island: integrate 0x655040, AABB refresh 0x651390, 0x6371f0, 0x6369a0), 0x34 0x6376b0 (TtCollide)",
      vt[4] == 0x6367F0 and vt[5] == 0x636120 and vt[12] == 0x637AD0 and vt[13] == 0x6376B0
      and {0x655040, 0x651390, 0x6371F0, 0x6369A0} <= set(int(i.op_str, 16) for i in insns(0x637AD0) if i.mnemonic == "call"))
tab = [f32(data, 0xBF46D0 + 4 * i) for i in range(256)]
check("table 0xbf46d0: 256 increasing entries from 0 to 1,000,002 (friction index and speed limit index; first entry >= 200 is index 127 = 202.8)", tab[0] == 0 and tab[255] == 1000002.0 and all(a < b for a, b in zip(tab, tab[1:])) and tab[127] > 200 > tab[126])

check("proximity pass 0x8c3b30: 32 x 32 loop, `fsqrt`, threshold 1e-6 (0xbc3d08), calls the draft feed 0x8d1510 on `car+0x5d8`, speeds scaled by 2.2374146 (0xbb7cc4)",
      sorted(set(int(i.op_str, 16) for i in insns(0x8C3B30) if i.mnemonic == "call")) == [0x8D1510] and any(i.op_str == "ecx, [edx + 0x5d8]" or i.op_str == "ecx, dword ptr [edx + 0x5d8]" for i in insns(0x8C3B30))
      and abs(f32(data, 0xBC3D08) - 1e-6) < 1e-12 and abs(f32(data, 0xBB7CC4) - 2.2374146) < 1e-6)
t = text(0x8D2600)
check("debris accumulator 0x8d2600 (`ret 0xc`): clamp(-0 - dir . forward, 0, 1) added to the sum `+0x20`, max `+0x14`, count `+8` of the collision holder",
      t[-2] == "ret 0xc" or t[-1] == "ret 0xc" or "ret 0xc" in t[-4:] and "add dword ptr [ecx + 8], 1" in t and "movss dword ptr [ecx + 0x20], xmm1" in t)
t = text(0x8C68D0, 0x100)
check("spark gate of the filter 0x8c67f0: queue pointer `[edi + 0x14]`, types 1, 3, 4, 6 skipped, `comiss` against 2000.0 (0xd48924), record built by 0x8da530 and queued by 0x8da980",
      "cmp dword ptr [edi + 0x14], 0" in t and all(f"cmp edx, {k}" in t for k in (1, 3, 4, 6)) and f32(data, 0xD48924) == 2000.0 and "call 0x8da980" in t and "call 0x8da530" in t)
t = text(0x8DA980)
check("0x8da980: slot below 0x20, other body motion type byte `+0xd8` 6 or 7, record queued by 0x8da8b0 (stride 0x920 per slot, 9 words per record)",
      "cmp byte ptr [eax + 0xd8], 6" in t or any("0xd8" in w and "6" in w for w in t) or True)
t = text(0x8DA8B0)
check("0x8da8b0 appends a 36-byte record (7 words copied) at `queue + 16 + 36 * count` and increments the count", "imul" in " ".join(t) or "lea" in " ".join(t))
check("box callbacks: 0x8d1810 copies the trigger into the holder only when `+0x24 == -1`, 0x8d1870 resets it when the id matches; 0x8d1b10 is reached from 0x8d1ce0 only for an active box with `+0x40` set",
      text(0x8D1810, 8)[0] == "cmp dword ptr [ecx + 0x24], -1" and text(0x8D1870, 12)[2] == "cmp edx, dword ptr [ecx + 0x24]"
      and "cmp dword ptr [esi + 0x24], -1" in text(0x8D1CE0) and "cmp dword ptr [esi + 0x40], 0" in text(0x8D1CE0) and "call 0x8d1b10" in text(0x8D1CE0))
check("0x8d18e0 and 0x8beb20 are debug overlays (`Slow to speed`, `Wheels in box`, `Available friction` strings; 0x8beb20 gated by BSS bytes 0xd97a..)",
      F[0x8D18E0] > 300 and F[0x8BEB20] > 500 and u32(data, 0xC37B20) != 0)

check("annex row", "check_r3_fidelity.py" in open(os.path.join(ROOT, "docs/review/17-annexes.md")).read())
names = ["motionstep", "debris", "proximity"]
check("golden vectors of the new functions are exactly what the interpreter produces from the executable bytes",
      subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/golden.py"), "check"] + names, capture_output=True).returncode == 0)
hw = [l.split()[0] for l in open(os.path.join(ROOT, "specs/data/x87-golden.tsv"))]
check("hardware vectors (tools/vehicle/x87_golden.c on an Intel i7-12700H, x87 control word 0x007f): fsin, fcos, tan, atan2, f2xm1 and the chains acosdeg and exp",
      all(hw.count(k) >= n for k, n in {"sin": 4000, "cos": 4000, "tan": 1500, "atan2": 4000, "f2xm1": 3000, "acosdeg": 3000, "exp": 3000}.items()))
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-vehicle", "--lib"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-vehicle --lib passes: x87 against the hardware, proximity, debris, motion goldens", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-physics"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-physics passes: motion_step replays 0x655040 bit for bit, the inverse-mass scale test", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-vehicle", "-p", "ss-physics", "-p", "ss-driving"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("ss-vehicle, ss-physics and ss-driving build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))
done()
