"""SPEC drive-3: the mode state machine of the vehicle (docs/review/06b section 13.6 and 13.9, docs/36).

Measured on SplitSecond.exe by static disassembly (capstone) and by the interpreter, then on the Rust crate:
  - dispatcher `0x8cd730`, classifier `0x8c8e50` (weighted draw from the generator object `0xd48974`, static seed and multiplier), corner test `0x8c85c0`
  - the state -> handler table (10 jump-table entries, 30 index bytes) and the sizes of the handlers
  - the context builder `0x8c0e30` (step 5), its callees, its four crash-detection tweaks and the never-written byte `0xd97a38`
  - the golden vectors of these functions are what the interpreter produces; `cargo test -p ss-vehicle` replays them bit for bit
"""
import csv
import os
import struct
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


def insns(a):
    return list(md.disasm(read(data, a, F[a]), a))


def calls(a):
    return [int(i.op_str, 16) for i in insns(a) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def retn(a):
    r = [i for i in insns(a) if i.mnemonic == "ret"]
    return r[-1].op_str if r else None


check("dispatcher 0x8cd730 (634 bytes, ret 4) calls the classifier, the eight handlers, the four common helpers, the ramp 0x8d5290 and the velocity setter 0x54bf20",
      (F[0x8CD730], retn(0x8CD730)) == (634, "4") and sorted(set(calls(0x8CD730))) == sorted({0x8C8E50, 0x8C8200, 0x8C9380, 0x8CB190, 0x8CB880, 0x8CBF60, 0x8CCA40, 0x8C9B00, 0x8C8370, 0x8C9FB0, 0x8CA0D0, 0x8CA1B0, 0x8CA670, 0x8D5290, 0x54BF20}))
idx = list(read(data, 0x8CD9D4, 30))
check("state -> handler index bytes: 1 head-on, 2-7 yaw and slide, 8-13 yaw then roll, 14-15 flips, 16-21 rolls, 22-24 corner rolls, 25 drone takedown, 26 crushed; 0, 27, 29 none",
      idx == [0, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4, 4, 5, 5, 5, 5, 5, 5, 6, 6, 6, 7, 8, 0, 9, 0])
tab = [u32(data, 0x8CD9AC + 4 * i) for i in range(9)]
check("the jump table: entry 0 the exit, entries 1-8 the handlers 0x8c8200, 0x8c9380, 0x8cb190, 0x8cb880, 0x8cbf60, 0x8cca40, 0x8c9b00, 0x8c8370 (in the order of the call sites)",
      tab[0] == 0x8CD86B and [tab[i] for i in range(1, 9)] == [0x8CD815, 0x8CD820, 0x8CD82B, 0x8CD836, 0x8CD841, 0x8CD84C, 0x8CD857, 0x8CD862])
check("classifier 0x8c8e50 (1,042 bytes, ret 4) calls the corner test 0x8c85c0, the name map 0x531570, the generator 0x576540 on the object 0xd48974 and the error log 0x7d8120",
      (F[0x8C8E50], retn(0x8C8E50)) == (1042, "4") and sorted(set(calls(0x8C8E50))) == [0x531570, 0x576540, 0x7D8120, 0x8C85C0]
      and any(i.mnemonic == "mov" and i.op_str == "ecx, 0xd48974" for i in insns(0x8C8E50)))
seed, mult = u32(data, 0xD48974), u32(data, 0xD48978)
xrefs = [i for i in range(0x1000, 0x79B000) if data[i:i + 4] == struct.pack("<I", 0xD48974)]
check("the generator object 0xd48974 has a single reference in the code (the classifier) and static seed 0x075bcd15, multiplier 0x01df5e0d; scale 0.999 (0xbf4f84), 2^-30 (0xbd3384)",
      (seed, mult) == (0x075BCD15, 0x01DF5E0D) and len(xrefs) == 1 and abs(f32(data, 0xBF4F84) - 0.999) < 1e-7 and f32(data, 0xBD3384) == 2.0 ** -30)
check("corner test 0x8c85c0 (1,916 bytes, ret 4): frame 0x45cc30, matrix copy 0x405600, transform 0x65f790 (x6), box 0x6300d0, ray 0x6302c0 (x3 in a loop), builder 0x7d7d10",
      (F[0x8C85C0], retn(0x8C85C0)) == (1916, "4") and sorted(set(calls(0x8C85C0))) == [0x405600, 0x45CC30, 0x6300D0, 0x6302C0, 0x65F790, 0x7D7D10])
check("step 5 0x8c0e30 (1,559 bytes, ret 4): defaults 0x8bc740, mode query 0x791be0, the machine 0x8cd730, the body push 0x8bbf00 and the holder reset 0x8d0e60",
      (F[0x8C0E30], retn(0x8C0E30)) == (1559, "4") and sorted(set(calls(0x8C0E30))) == sorted({0x8BC740, 0x791BE0, 0x8CD730, 0x8BBF00, 0x8D0E60, 0x758980}))
tw = {0xD486E4: 5.0, 0xD486D4: 0.8, 0xD486DC: 0.95, 0xD486CC: 2.0}
check("the four MGF/HorizontalUpComponentCrashDetection tweaks hold 5.0, 0.8, 0.95 and 2.0 in the data section",
      all(abs(f32(data, a_) - v) < 1e-6 for a_, v in tw.items()))
refs = [i for i in range(0x1000, 0x79B000) if data[i:i + 4] == struct.pack("<I", 0xD97A38)]
check("the byte 0xd97a38 (kinematic recompute of step 5) is read once and never written: the branch is dead", len(refs) == 1)
check("multi-phase handler 0x8cb190 (1,759 bytes, ret 8, states 8-13): records at own + 0x1794 + 0x74 s, phase table of four entries at 0x8cb870, callees 0x7d7cc0 0x4496d0 0x65f7f0 0x6345f0 0x54bf40 0x630e20 0x8cabf0 0x8d5410",
      (F[0x8CB190], retn(0x8CB190)) == (1759, "8") and sorted(set(calls(0x8CB190))) == [0x4496D0, 0x54BF40, 0x630E20, 0x6345F0, 0x65F7F0, 0x7D7CC0, 0x8CABF0, 0x8D5410]
      and [u32(data, 0x8CB870 + 4 * i) for i in range(4)] == [0x8CB23E, 0x8CB522, 0x8CB7A6, 0x8CB866]
      and any(i.mnemonic == "imul" and i.op_str == "eax, eax, 0x74" for i in insns(0x8CB190)) and any("0x1794" in i.op_str for i in insns(0x8CB190)))
check("multi-phase handler 0x8cbf60 (2,780 bytes, ret 8, states 16-21): records at own + 0x173c + 0x78 s, callees 0x629150 0x65f850 0x667590 0x8c84e0 0x8cabf0 0x8d5410 0x54bf40",
      (F[0x8CBF60], retn(0x8CBF60)) == (2780, "8") and sorted(set(calls(0x8CBF60))) == [0x54BF40, 0x629150, 0x6345F0, 0x65F7F0, 0x65F850, 0x667590, 0x8C84E0, 0x8CABF0, 0x8D5410]
      and any(i.op_str == "ebx, [edx + ecx*8 + 0x173c]" for i in insns(0x8CBF60)))
check("multi-phase handler 0x8cca40 (3,304 bytes, ret 8, states 22-24): records at own + 0x131c + 0xa8 s, callees 0x629150 0x7d7cc0 0x8cabf0 0x8d5290 0x8d5410",
      (F[0x8CCA40], retn(0x8CCA40)) == (3304, "8") and sorted(set(calls(0x8CCA40))) == [0x629150, 0x6345F0, 0x7D7CC0, 0x8CABF0, 0x8D5290, 0x8D5410]
      and any(i.mnemonic == "imul" and i.op_str == "eax, eax, 0xa8" for i in insns(0x8CCA40)) and any("0x131c" in i.op_str for i in insns(0x8CCA40)))
cs = {0xBC07AC: 0.01, 0xD489BC: 0.9, 0xBC4A50: 90.0, 0xBC4E78: 2.0, 0xBA0D24: 60.0, 0xBA0EC4: 0.5, 0xBA1C8C: -0.0, 0xBFB2DC: 0.15915494}
check("constants of the three handlers: frame epsilon 0.01, corner roll angular scale 0.9 (0xd489bc), 90, 2, 60, 0.5, -0, 1/(2 pi)", all(abs(f32(data, a_) - v) < 1e-7 for a_, v in cs.items()))
import re  # noqa: E402
stores = [i.address for i in md.disasm(read(data, 0x8C8000, 0x5B00), 0x8C8000) if i.mnemonic == "mov" and re.match(r"dword ptr \[e.. \+ 0xc\], 0x1d$", i.op_str)]
check("the normal-driving state 0x1d is stored into a state object only by the reset 0x8c9270 and the constructor 0x8cafb0: no handler ends a crash motion (the setter 0x8c8490 has the single caller 0x8bc730, the rewind restore)",
      stores == [0x8C928A, 0x8CAFC4])
names = ["crashcorner", "crashrng", "crashramps", "crashclassify", "crashmachine", "crashspin", "crashstep", "crashowner", "crashyawroll", "crashroll", "crashcorner2", "crashmachine2"]
check("golden vectors are exactly what the interpreter produces from the executable bytes",
      subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/golden.py"), "check"] + names, capture_output=True).returncode == 0)
fp = os.path.join(ROOT, "specs/data/vehicle-golden-")
check("each golden file has at least 60 cases", all(sum(1 for _ in open(fp + n + ".tsv")) >= 60 for n in names if n != "crashowner"))
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-vehicle", "--lib", "crash"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-vehicle --lib crash passes, the golden replays included", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-vehicle", "-p", "ss-driving"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("ss-vehicle and ss-driving build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))
done()
