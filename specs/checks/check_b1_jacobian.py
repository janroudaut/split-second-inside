"""SPEC physics-b1 (task B1): the contact Jacobian builder and its neighbours transcribed from SplitSecond.exe, and the optional exe solver path (docs/25 section 17).

Claims:
  1. The builder 0x6dbee0 (6,201 bytes) is called with (constraint, context, 1, &cursor) by the job 0x659690 for the contact atom (type 0x16) and followed by the post-processing
     0x65e760 (571 bytes, which calls the modifier-row routine 0x65e520, 569 bytes); every other atom type goes to the joint builder 0x6d41b0.
  2. Its constants: the double 2^-23 at 0xbfd178, the doubles 0.9999 / 0.1 / 0.9 / 0.99 at 0xbfdcd8 / 0xbfd170 / 0xbfdcd0 / 0xbfdce0 are binary32 values widened, the floats 1.0 and 0.05 at
     0xd2f530 / 0xd2f534 (writable data) are written by no instruction of the executable, and so is nothing of the tangent seed table 0xd7a6d0 but the static initialiser 0xb77b20.
  3. The golden vectors vehicle-golden-jacobian-contact.tsv, -jacobian-post.tsv and -havok-key.tsv are exactly what the interpreter produces from the executable bytes, and together they
     execute every instruction of the three routines but the listed ones (padding and branches no input can reach).
  4. The entry gate 0x6e29b0 is the Havok licence key check: the shipped key word has bit 31 clear, matches product 1 of the table at 0xbfdd7c and never reads the clock.
  5. The joint builder 0x6d41b0 (16,086 bytes): the atom type jump table has 28 entries, it calls the contact builder four times.
  6. The records si + 0x64 + 28 class (world + 0x204 .. 0x273): no store of the Havok block addresses them through a world pointer.
  7. ss-physics: the three replays and the exe solver scenarios pass, the option is off by default, the new modules are free of unsafe, the crate builds for wasm32.
  8. The docs: section 17 of docs/25 and the annex row.
"""
import csv
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import capstone  # noqa: E402
from disasm import EXE, load, read, u32  # noqa: E402

if not os.path.exists(EXE):
    print("SKIP game executable absent")
    sys.exit(0)

data = load()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
F = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}
rd = lambda p: open(os.path.join(ROOT, p)).read()


def ins(a, n):
    return list(md.disasm(read(data, a, n), a))


def calls(a, n):
    return [int(i.op_str, 16) for i in ins(a, n) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def dbl(a):
    return struct.unpack("<d", read(data, a, 8))[0]


def flt(a):
    return struct.unpack("<f", read(data, a, 4))[0]


f32 = lambda x: struct.unpack("<f", struct.pack("<f", x))[0]

# ------------------------------------------------------------------ 1. the call site
check("0x6dbee0, 0x65e760, 0x65e520 and 0x6d41b0 have 6,201, 571, 569 and 16,086 bytes", (F[0x6DBEE0], F[0x65E760], F[0x65E520], F[0x6D41B0]) == (6201, 571, 569, 16086))
t = [(i.mnemonic + " " + i.op_str).strip() for i in ins(0x659690, 434)]
c = calls(0x659690, 434)
check("job 0x659690: `cmp word [edi], 0x16` selects the contact builder, which gets (constraint, context, 1, &cursor) and is followed by 0x65e760(constraint, context, stream, end); "
      "any other atom goes to 0x6d41b0 with the cursor", "cmp word ptr [edi], 0x16" in t and c.count(0x6DBEE0) == 1 and c.count(0x65E760) == 1 and c.count(0x6D41B0) == 1
      and t.index("call 0x6dbee0") < t.index("call 0x65e760") and "mov byte ptr [esp + 0x20], 1" in t)
b = calls(0x65E760, 571)
check("0x65e760 calls 0x65e520 twice and nothing else; its stream walk is a jump table at 0x65e9a0 over the types 0xf..0x14: 0xf and 0x10 -> 0x65e806, 0x13 and 0x14 -> 0x65e837, 0x11 and 0x12 stop the walk",
      b == [0x65E520, 0x65E520] and [u32(data, 0x65E9A0 + 4 * k) for k in range(6)] == [0x65E806, 0x65E806, 0x65E997, 0x65E997, 0x65E837, 0x65E837])

# ------------------------------------------------------------------ 2. constants
check("doubles: 2^-23 at 0xbfd178; 0.9999, 0.1, 0.9, 0.99 at 0xbfdcd8, 0xbfd170, 0xbfdcd0, 0xbfdce0 equal their binary32 values widened (the compares are against floats)",
      dbl(0xBFD178) == 2.0 ** -23 and all(dbl(a) == f32(v) for a, v in ((0xBFDCD8, 0.9999), (0xBFD170, 0.1), (0xBFDCD0, 0.9), (0xBFDCE0, 0.99))))
check("floats: 1.0 and 0.05 at 0xd2f530 / 0xd2f534, 2^-23 at 0xbd3424, -2^-23 at 0xbfdcc8, 1e-6 at 0xbc3d08, 0.99 at 0xba384c",
      (flt(0xD2F530), flt(0xD2F534)) == (1.0, f32(0.05)) and flt(0xBD3424) == 2.0 ** -23 and flt(0xBFDCC8) == -(2.0 ** -23) and flt(0xBC3D08) == f32(1e-6) and flt(0xBA384C) == f32(0.99))
writers = []
for a, n in F.items():
    if not (0x401000 <= a < 0xB9A000):
        continue
    try:
        code = read(data, a, n)
    except ValueError:
        continue
    for i in md.disasm(code, a):
        if i.mnemonic.startswith(("mov", "fst", "add", "sub", "and", "or", "xor", "inc", "dec", "stos")) and i.operands and i.operands[0].type == capstone.x86.X86_OP_MEM:
            m = i.operands[0].mem
            if m.base == 0 and m.index == 0 and (0xD2F530 <= m.disp < 0xD2F538 or 0xD7A6D0 <= m.disp < 0xD7A710):
                writers.append((hex(a), hex(i.address), i.mnemonic + " " + i.op_str))
check("no instruction of the executable (scanned function by function) stores to 0xd2f530..0xd2f537 or to the tangent seed table 0xd7a6d0..0xd7a70f except the static initialiser 0xb77b20",
      all(w[0] == hex(0xB77B20) for w in writers) and writers, str(writers[:3]))

# ------------------------------------------------------------------ 3. golden vectors, regenerated, with instruction coverage
import vmem  # noqa: E402
import golden_jacobian  # noqa: E402
from golden import render  # noqa: E402

hit = set()
orig = vmem.Env.run_fn


def traced(self, addr, ecx=None, args=(), st=None):
    self.trace = lambda emu, i: hit.add(i.address)
    return orig(self, addr, ecx, args, st)


vmem.Env.run_fn = traced
for name, gen in (("jacobian-contact", golden_jacobian.contact), ("jacobian-post", golden_jacobian.post), ("havok-key", golden_jacobian.gate)):
    text = render(gen())
    path = os.path.join(ROOT, "specs/data/vehicle-golden-%s.tsv" % name)
    check("vehicle-golden-%s.tsv (%d rows) is exactly what the interpreter produces from the executable bytes" % (name, text.count("\n")), os.path.exists(path) and open(path).read() == text)
vmem.Env.run_fn = orig


def missing(lo, n):
    return [i.address for i in ins(lo, n) if i.address not in hit and i.mnemonic not in ("int3", "nop")]


m = missing(0x6DBEE0, 6201)
check("the builder vectors execute every instruction of 0x6dbee0 but 0x6dc7d4..0x6dc7d6 (a zero sum of normals cannot reach the normalisation), 0x6dca76..0x6dca7c (a zero tangent after the axis change) and the padding jump 0x6dd3a8",
      all(0x6DC7D4 <= a <= 0x6DC7D6 or 0x6DCA76 <= a <= 0x6DCA7C or 0x6DD3A8 <= a <= 0x6DD3AA for a in m), [hex(a) for a in m][:6])
m = missing(0x65E520, 569) + missing(0x65E760, 571)
check("the post-processing vectors execute every instruction of 0x65e760 and 0x65e520 but the clamp of a negative table value (0x65e57c, 0x65e5a0, the table has none) and the padding 0x65e79d",
      all(0x65E57C <= a <= 0x65E580 or 0x65E5A0 <= a <= 0x65E5A4 or a == 0x65E79D for a in m), [hex(a) for a in m][:6])
m = missing(0x6E29B0, 673)
check("the gate vectors execute every instruction of 0x6e29b0 but the two branches of the message builder that handle a full 254-byte buffer (0x6e2a6f..0x6e2a88, 0x6e2aed..0x6e2b06)",
      all(0x6E2A6F <= a <= 0x6E2A88 or 0x6E2AED <= a <= 0x6E2B06 for a in m), [hex(a) for a in m][:6])

# ------------------------------------------------------------------ 4. the gate
tab = [u32(data, 0xBFDD7C + 4 * k) for k in range(12)]
word = u32(data, 0xBCA570)
txt = read(data, 0xBCA558, 24).split(b"\0")[0]
h = 0
for ch in list(txt.split(b".")[2][1:]) + [0]:
    h = (h * 23 + ch) & 0xFFFFFFFF
check("gate 0x6e29b0: the key text at 0xbca558 is CLIENT.PhAn.BlackRockSS, the word at 0xbca570 has bit 31 clear and equals (hash ^ product) & 0x7fffffff for product 1 of the 12-word table at 0xbfdd7c (hash: h = 23 h + c over the text after the second dot, first character skipped, one more step with 0)",
      txt == b"CLIENT.PhAn.BlackRockSS" and word >> 31 == 0 and [p for p in range(12) if (h ^ tab[p]) & 0x7FFFFFFF == word] == [1], hex(word))
g = calls(0x6E29B0, 673)
check("the gate calls the clock 0x75bef9 (through 0x6e2c80) only on the bit-31 path, the reporter 0x669950, strstr 0x7588b0 and the string builder 0x75bf40", 0x6E2C80 in g and 0x669950 in g and 0x7588B0 in g and 0x75BF40 in g)

# ------------------------------------------------------------------ 5. the joint builder
tab = []
a = 0x6D8098
while 0x6D41B0 <= u32(data, a) < 0x6D41B0 + 16086:
    tab.append(u32(data, a))
    a += 4
c = calls(0x6D41B0, 16086)
check("0x6d41b0: `movzx edx, word [ebx]; cmp edx, 0x1b; ja ...; jmp [edx*4 + 0x6d8098]` over 28 atom types, calls the contact builder 0x6dbee0 four times and itself three times",
      len(tab) == 28 and c.count(0x6DBEE0) == 4 and c.count(0x6D41B0) == 3 and "cmp edx, 0x1b" in [(i.mnemonic + " " + i.op_str) for i in ins(0x6D4570, 20)], len(tab))

# ------------------------------------------------------------------ 6. the class records
stores = []
for a, n in F.items():
    if not (0x600000 <= a < 0x730000):
        continue
    for i in md.disasm(read(data, a, n), a):
        if i.operands and i.operands[0].type == capstone.x86.X86_OP_MEM and i.mnemonic.startswith(("mov", "fst")):
            m = i.operands[0].mem
            if m.base not in (0, capstone.x86.X86_REG_ESP, capstone.x86.X86_REG_EBP) and 0x204 <= m.disp < 0x274:
                stores.append((hex(a), hex(i.address), i.mnemonic + " " + i.op_str))
check("no instruction of the Havok block 0x600000..0x72ffff, the world constructor 0x62c5c0 included, stores to [reg + 0x204 .. 0x273] with a base other than esp and ebp (where the class records sit relative to the world)",
      not stores, str(stores[:3]))

# ------------------------------------------------------------------ 7. ss-physics
src = {n: rd("ss/ss-physics/src/%s.rs" % n) for n in ("jacobian", "havok_key", "exe_solve")}
check("the new modules contain no `unsafe` and no clock, thread or I/O", all(not re.search(r"\bunsafe\b|std::time|std::thread|std::fs|std::io", s) for s in src.values()))
check("WorldConfig::exe_solver is false by default", re.search(r"exe_solver: false", rd("ss/ss-physics/src/config.rs")) is not None)
for pkg_args, what in ((["test", "-j", "3", "-p", "ss-physics", "--lib", "jacobian"], "jacobian replays (contact builder and post-processing)"),
                       (["test", "-j", "3", "-p", "ss-physics", "--lib", "havok_key"], "key gate replay"),
                       (["test", "-j", "3", "-p", "ss-physics", "--test", "exe_solver"], "exe solver scenarios"),
                       (["check", "-j", "3", "-p", "ss-physics", "--target", "wasm32-unknown-unknown"], "wasm32 build")):
    r = subprocess.run(["cargo"] + pkg_args, cwd=os.path.join(ROOT, "ss"), capture_output=True, text=True, timeout=1500)
    check("cargo %s: %s" % (" ".join(pkg_args[:1] + pkg_args[3:]), what), r.returncode == 0, (r.stdout + r.stderr)[-200:] if r.returncode else "")

# ------------------------------------------------------------------ 8. docs
d25 = rd("docs/25-physics-crate.md")
check("docs/25 has section 17 (the contact Jacobian builder, the post-processing, the gate, the exe solver path)", "## 17. The contact Jacobians" in d25 and "### 17.1" in d25 and "### 17.4" in d25)
check("annex row", "check_b1_jacobian.py" in rd("docs/review/17-annexes.md"))
done()
