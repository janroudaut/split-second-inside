"""SPEC drive-3b: the chassis collision callback `0x8c7570` (docs/review/06b section 13.10, docs/19 section 3).

Structure measured on SplitSecond.exe, then the golden vectors (interpreter on the original bytes) and the Rust replay.
"""
import csv
import os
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


def retn(a):
    r = [i for i in insns(a) if i.mnemonic == "ret"]
    return r[-1].op_str if r else None


check("the chassis callback vtable 0xc362e8 holds the destructor, the response 0x8c6e10, the event 0x8c7570, the empty 0x8881c0, the reaction 0x8c6760 and the filter 0x8c67f0",
      [u32(data, 0xC362E8 + 4 * i) for i in range(6)] == [0x8C6520, 0x8C6E10, 0x8C7570, 0x8881C0, 0x8C6760, 0x8C67F0])
check("event 0x8c7570 is 3,121 bytes and pops 8 (contact, result); response 0x8c6e10 1,857; filter 0x8c67f0 1,553 (ret 0xc)",
      (F[0x8C7570], retn(0x8C7570), F[0x8C6E10], F[0x8C67F0], retn(0x8C67F0)) == (3121, "8", 1857, 1553, "0xc"))
calls = sorted({int(i.op_str, 16) for i in insns(0x8C7570) if i.mnemonic == "call" and i.op_str.startswith("0x")})
check("event 0x8c7570 calls the allocator 0x8bbfc0, the record init 0x8d02f0, 0x8c6480 / 0x8c64c0 / 0x8c6380 / 0x8c6550 / 0x8c6640 and the helpers (map 0xa4d8e0, normalise 0x42cb70, abs 0x410ab0, objects 0x7a4840 / 0x7a4970 / 0x7ad960 / 0x8d2600 / 0x4af720)",
      calls == sorted({0x8BBFC0, 0x8D02F0, 0x8C6480, 0x8C64C0, 0x8C6380, 0x8C6550, 0x8C6640, 0xA4D8E0, 0x42CB70, 0x410AB0, 0x7A4840, 0x7A4970, 0x7AD960, 0x8D2600, 0x4AF720}), str([hex(c) for c in calls]))
check("the type table is read as [0xd830c0 + 4 * (layer_a * 32 + layer_b)] and the jump table 0x8c81a4 maps types 1..10 to 0x8c7740, 0x8c79a7 (2, 5, 10), 0x8c7e7a (3), 0x8c7e43 (4), 0x8c7e33 (6), 0x8c80af (9), exit (7, 8)",
      [u32(data, 0x8C81A4 + 4 * i) for i in range(10)] == [0x8C7740, 0x8C79A7, 0x8C7E7A, 0x8C7E43, 0x8C79A7, 0x8C7E33, 0x8C8198, 0x8C8198, 0x8C80AF, 0x8C79A7]
      and any(i.mnemonic == "mov" and "0xd830c0" in i.op_str for i in insns(0x8C7570)))
check("constants: -0.0 (0xba1c8c), -1.0 (0xba0d54), 0.2 (0xba1a80), 0.5 (0xba0ec4); tweaks 0xd48874 = -1.0, 0xd4887c = 0xd4888c = -0.3, byte 0xd48884 = 1",
      str(f32(data, 0xBA1C8C)) == "-0.0" and f32(data, 0xBA0D54) == -1.0 and abs(f32(data, 0xBA1A80) - 0.2) < 1e-7 and f32(data, 0xBA0EC4) == 0.5
      and f32(data, 0xD48874) == -1.0 and abs(f32(data, 0xD4887C) + 0.3) < 1e-7 and abs(f32(data, 0xD4888C) + 0.3) < 1e-7 and data[0xD48884 - 0x400000] == 1)
check("the chassis block constructor 0x8deee0 sets +0x9c and +0xa0 (cfg +0x11bc, +0x11c0) to 0.7, unregistered and so never overwritten by the file",
      subprocess.run([sys.executable, "-I", "-c", "import sys;sys.path.insert(0,'%s');from vmem import Env;e=Env();e.run_fn(0x8deee0,ecx=0x27000000);sys.exit(0 if (e.r32(0x27000000+0x9c),e.r32(0x27000000+0xa0))==(0x3f333333,0x3f333333) else 1)" % os.path.join(ROOT, "tools/vehicle")], capture_output=True).returncode == 0)
def calls_of(a):
    return sorted({int(i.op_str, 16) for i in insns(a) if i.mnemonic == "call" and i.op_str.startswith("0x")})


check("response 0x8c6e10 (ret 8) calls the lean test 0x8c65c0, the friction setter 0x665a10, the mass getter 0x629150, the callback map 0xa4d8e0 and the mass changers 0xb0a950 / 0xb0aa80; its jump table 0x8c7554 maps types 1..6 to 0x8c709d, 0x8c6eb8, 0x8c700d, 0x8c700d, 0x8c7435, 0x8c700d",
      retn(0x8C6E10) == "8" and calls_of(0x8C6E10) == [0x629150, 0x665A10, 0x8C65C0, 0xA4D8E0, 0xB0A950, 0xB0AA80]
      and [u32(data, 0x8C7554 + 4 * i) for i in range(6)] == [0x8C709D, 0x8C6EB8, 0x8C700D, 0x8C700D, 0x8C7435, 0x8C700D])
check("filter 0x8c67f0 (ret 0xc) calls the frame copy 0x7d7cc0 / 0x8c6480, the material 0x8c6550, the plane 0x57a490, 0x8beae0, 0x8bf3e0, 0x791be0 and the emitter 0x575140 / 0x8da530 / 0x8da980 / 0x629150",
      calls_of(0x8C67F0) == [0x575140, 0x57A490, 0x629150, 0x791BE0, 0x7D7CC0, 0x8BEAE0, 0x8BF3E0, 0x8C6480, 0x8C6550, 0x8DA530, 0x8DA980])
check("reaction 0x8c6760 (103 bytes, ret 8): types 1..9 index [0, 1, 3, 3, 1, 3, 3, 3, 2] into 0x8c6793 (0x24, 0x1c), 0x8c67a7 (0x1c, 0x20), 0x8c67bb (0x28), exit; the four helpers lower a counter and keep it at 0 or more",
      (F[0x8C6760], retn(0x8C6760)) == (103, "8") and list(read(data, 0x8C67D8, 9)) == [0, 1, 3, 3, 1, 3, 3, 3, 2]
      and [u32(data, 0x8C67C8 + 4 * i) for i in range(4)] == [0x8C6793, 0x8C67A7, 0x8C67BB, 0x8C67C3] and calls_of(0x8C6760) == [0x8BF410, 0x8BF440, 0x8BF470, 0x8BF4A0])
check("response and filter constants: 128.0 (0xbf1f2c), 1.25 (0xd4891c), 1.75 (0xd4890c), 2000.0 (0xba9f0c), 0.1 (0xba0d5c), 0.7 (0xbad4e0), 0.3 (0xba0f50), 0.75 (0xba1058), 5.0 (0xbc17a8), 0.25 (0xd486a4); tweaks 0xd4886c = 0.7071, bytes 0xd48914 = 0xd488f4 = 1",
      [f32(data, a_) for a_ in (0xBF1F2C, 0xD4891C, 0xD4890C, 0xBA9F0C)] == [128.0, 1.25, 1.75, 2000.0] and abs(f32(data, 0xBA0D5C) - 0.1) < 1e-7
      and abs(f32(data, 0xBAD4E0) - 0.7) < 1e-7 and abs(f32(data, 0xBA0F50) - 0.3) < 1e-7 and f32(data, 0xBA1058) == 0.75 and f32(data, 0xBC17A8) == 5.0 and f32(data, 0xD486A4) == 0.25
      and abs(f32(data, 0xD4886C) - 0.7071) < 1e-6 and data[0xD48914 - 0x400000] == 1 and data[0xD488F4 - 0x400000] == 1)
check("golden vectors are what the interpreter produces from the executable bytes (callback 900, response 1500, filter 2500 cases)",
      subprocess.run([sys.executable, "-I", os.path.join(ROOT, "tools/vehicle/golden_callback.py"), "check"], capture_output=True).returncode == 0)
check("the golden files have at least 900, 1500 and 2500 cases", [sum(1 for _ in open(os.path.join(ROOT, "specs/data/vehicle-golden-%s.tsv" % n))) for n in ("callback", "callbackresp", "callbackfilter")] >= [900, 1500, 2500])
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-q", "-j2", "-p", "ss-vehicle", "--lib", "chassis_"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-vehicle --lib chassis_ passes, the golden replay included", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
done()
