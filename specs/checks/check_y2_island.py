"""SPEC physics-y2 (task Y2): the island pieces of the Havok step transcribed from SplitSecond.exe (docs/25 section 16), measured on the bytes.

Claims:
  1. The accumulator builder 0x6568f0 and the island integration 0x656de0: jump tables, helper calls, the sanity constants, the quantisation constant, the packer
     0x6679f0 and the reset vector 0xd7a6d0 (filled by the static initialiser 0xb77b20, whose address sits in the table at 0xb9d1dc and which the interpreter runs to
     (1, 0, 0, 0)).
  2. The golden vectors vehicle-golden-accumulators.tsv (400 rows) and vehicle-golden-integrate.tsv (651 rows) are exactly what the interpreter produces from the
     executable bytes, and together they execute every instruction of the two routines (barring the empty-island early exit and alignment padding).
  3. ss-physics: island.rs replays both files bit for bit (cargo test), the optional exe-order path of World is off by default, the crate builds for wasm32 and island.rs
     obeys the source rules (no unsafe, no I/O, no thread, no clock).
  4. The docs: section 16 of docs/25 and the annex row.
"""
import csv
import os
import re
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
F = {int(r[0], 16): int(r[2]) for r in list(csv.reader(open(os.path.join(ROOT, "analysis/functions.tsv")), delimiter="\t"))[1:]}
rd = lambda p: open(os.path.join(ROOT, p)).read()


def ins(a, n):
    return list(md.disasm(read(data, a, n), a))


def calls(a, n):
    return [int(i.op_str, 16) for i in ins(a, n) if i.mnemonic == "call" and i.op_str.startswith("0x")]


# ------------------------------------------------------------------ 1. the routines
INT_END = 0x657B70            # the jump table follows the code (0x656de0 + 3469 = 0x657b6d)
tab = [u32(data, 0x657B70 + 4 * k) for k in range(10)]
check("0x656de0 ends at 0x657b6d and its jump table 0x657b70 (motion type -> front section) is 0 and 8 -> 0x656e2c, 1 and 7 -> 0x657677 (no integration), 2 and 9 -> 0x657093, 3 -> 0x656fae, 4 -> 0x656e9c, 5 -> 0x656f1d, 6 -> 0x656ff5",
      F[0x656DE0] == 3469 and tab == [0x656E2C, 0x657677, 0x657093, 0x656FAE, 0x656E9C, 0x656F1D, 0x656FF5, 0x657677, 0x656E2C, 0x657093])
c = calls(0x656DE0, 3469)
check("0x656de0 calls 0x65f850 (matrix times vector) three times, 0x61f960 (quaternion product), 0x6674d0 (quaternion to matrix) and the packer 0x6679f0 once each, nothing else",
      sorted(c) == sorted([0x65F850] * 3 + [0x61F960, 0x6674D0, 0x6679F0]))
t = [(i.mnemonic + " " + i.op_str).strip() for i in ins(0x656DE0, 3469)]
check("sanity limits: `fcomp [0xd2cd70]` and the loads of 0xd2cd70..7c (1e6 each in the data), reset vector loads `fld [0xd7a6d0]` / `[0xd7a6dc]` three times each",
      "fcomp dword ptr [0xd2cd70]" in t and all(abs(__import__("struct").unpack("<f", read(data, 0xD2CD70 + 4 * k, 4))[0] - 1e6) < 1 for k in range(4))
      and t.count("fld dword ptr [0xd7a6d0]") == 3 and t.count("fld dword ptr [0xd7a6dc]") == 3)
check("velocity limits come from the table 0xbf46d0 indexed by the bytes motion +0xbc / +0xbd (`movzx edx, byte [edi+0xac]` / `[edi+0xad]` after edi = motion + 0x10); the deactivation tail reads the class record at solverInfo + 0x64 + 28 class (`lea edx, [eax*8]`, `sub edx, eax`, `+ 0x64`)",
      "movzx edx, byte ptr [edi + 0xac]" in t and "movzx eax, byte ptr [edi + 0xad]" in t and "lea edx, [eax*8]" in t and "sub edx, eax" in t and any("edx*4 + 0x64]" in x for x in t))
check("the deactivation counter: `movzx eax, byte [esi+9]; add eax, 1; test al, 3; ... test al, 0xf; ... cmp eax, 0x100; mov byte [esi+9], 0xff`; the history word is written with `shl dx, 7` twice",
      all(x in t for x in ["movzx eax, byte ptr [esi + 9]", "add eax, 1", "test al, 3", "test al, 0xf", "cmp eax, 0x100", "mov byte ptr [esi + 9], 0xff"]) and t.count("shl dx, 7") == 2)
pk = [(i.mnemonic + " " + i.op_str).strip() for i in ins(0x6679F0, 0x7F)]
check("the packer 0x6679f0: scale 0xbf4f70 (116.36) and magic 0xbf4f60 (196736.5) around four `fmul` / `fadd`, then `and edx, 0x3fc0`, `and eax, 0xffffffc0`, two `shl eax, 8`, two `add eax, eax`, `shr ecx, 6`",
      "fld dword ptr [0xbf4f70]" in pk and "fld dword ptr [0xbf4f60]" in pk and pk.count("and edx, 0x3fc0") == 1 and "and eax, 0xffffffc0" in pk and pk.count("shl eax, 8") == 2 and pk.count("add eax, eax") == 2 and "shr ecx, 6" in pk)
check("the table of static initialisers holds 0xb77b20 (at 0xb9d1dc), which copies the 16 floats of 0xd2ce40 (an identity matrix) to 0xd7a6d0..0xd7a70c",
      u32(data, 0xB9D1DC) == 0xB77B20 and [__import__("struct").unpack("<f", read(data, 0xD2CE40 + 4 * k, 4))[0] for k in range(16)] == [1.0 if k % 5 == 0 else 0.0 for k in range(16)])
g = subprocess.run([sys.executable, "-I", "-c", "import sys; sys.path.insert(0, %r); from vmem import Env; e = Env(); e.call(0xB77B20); print([e.rf(0xd7a6d0 + 4 * k) for k in range(4)])" % os.path.join(ROOT, "tools/vehicle")],
                   capture_output=True, text=True)
check("the interpreter, running that initialiser, leaves (1, 0, 0, 0) at 0xd7a6d0", g.stdout.strip() == "[1.0, 0.0, 0.0, 0.0]", g.stdout.strip() + g.stderr[-100:])

# ------------------------------------------------------------------ 2. golden vectors, regenerated, with instruction coverage
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import vmem  # noqa: E402
import golden_island  # noqa: E402
from golden import render  # noqa: E402

hit = set()
orig = vmem.Env.run_fn


def traced(self, addr, ecx=None, args=(), st=None):
    self.trace = lambda emu, i: hit.add(i.address)
    return orig(self, addr, ecx, args, st)


vmem.Env.run_fn = traced
for name, gen, lo, hi, allowed in (("accumulators", golden_island.accumulators, 0x6568F0, 0x656DB0, 0x656DA6), ("integrate", golden_island.integrate, 0x656DE0, 0x657B6D, None)):
    text = render(gen())
    path = os.path.join(ROOT, "specs/data/vehicle-golden-%s.tsv" % name)
    same = os.path.exists(path) and open(path).read() == text
    check("vehicle-golden-%s.tsv (%d rows) is exactly what the interpreter produces from the executable bytes" % (name, text.count("\n")), same)
    miss = [i.address for i in md.disasm(read(data, lo, hi - lo), lo) if i.address not in hit and i.mnemonic not in ("int3", "nop")]
    pad = [a for a in miss if any(x.address == a and x.mnemonic == "lea" and x.op_str == "ecx, [ecx]" for x in md.disasm(read(data, a, 8), a))]
    rest = [a for a in miss if a not in pad]
    check("the %s rows execute every instruction of the routine except %s" % (name, "the early exit of an empty island (0x656da6..0x656daf) and padding" if allowed else "alignment padding"),
          all(0x656DA6 <= a <= 0x656DAF for a in rest) if allowed else not rest, [hex(a) for a in rest][:6])
vmem.Env.run_fn = orig

# ------------------------------------------------------------------ 3. the crate
isl = rd("ss/ss-physics/src/island.rs")
check("island.rs and its use obey the source rules: no unsafe, no std::fs / std::time / std::thread / HashMap outside the test module",
      "unsafe" not in isl.replace("forbid(unsafe_code)", "") and not re.search(r"std::(fs|time|thread|io)|HashMap::new|Instant|SystemTime", isl.split("#[cfg(test)]")[0]))
cfg = rd("ss/ss-physics/src/config.rs")
check("WorldConfig::exe_island exists and defaults to false", "pub exe_island: bool" in cfg and "exe_island: false," in cfg)
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-j", "3", "-q", "-p", "ss-physics", "--lib", "island"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-physics --lib island passes: 0x6568f0 (400 rows), 0x656de0 (651 rows) replayed bit for bit", r.returncode == 0 and "2 passed" in r.stdout, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "test", "-j", "3", "-q", "-p", "ss-physics", "--test", "exe_island"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-physics --test exe_island passes: a car on the ground, both orders at rest at the same height and within 5 cm", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "check", "-j", "3", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-physics"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("ss-physics builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))

# ------------------------------------------------------------------ 4. docs
d25 = rd("docs/25-physics-crate.md")
check("docs/25 has section 16 (accumulator pass, island integration, optional path)", "## 16. The accumulator pass, the island integration" in d25 and "### 16.3 The optional path" in d25)
check("annex row", "check_y2_island.py" in rd("docs/review/17-annexes.md"))
done()
