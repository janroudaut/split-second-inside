"""SPEC physics-b22 (task B22): the solver-info block, the step context, the new-contact routine, the export pass and the joint rows of the Havok island solve, transcribed
from SplitSecond.exe (docs/25 section 18).

Claims:
  1. The world constructor 0x62c5c0 writes the solver-info block, the six class records included, in the stretch 0x62c954..0x62cbdb: a loop of six iterations over a five-entry
     jump table, the records addressed by `lea ecx, [esi + eax*4 + 0x204]`; the constants it reads.
  2. The step prologue 0x6362f0 calls the context constructor 0x637d40(ctx, solverInfo, timestep) before handing the context to 0x6544f0; 0x637d40 fills the words the docs name.
  3. 0x65bbd0(world, context, constraint) is called by the Jacobian loop for entries with flag bit 0; its constants.
  4. The export pass 0x6dd940 (stub 0x6df540): the 29-entry jump table, the size and result-count tables equal those of the Rust ports, the doubles 1.5 and 0.99.
  5. The solver's dispatch table sends the types 5..14, 23, 24 to the handlers whose sizes the docs give, and 26..28 to the call-outs.
  6. The six golden files are exactly what the interpreter produces from the executable bytes and execute every instruction of the ported code but the listed ones.
  7. ss-physics: the replays and the exe-solver scenarios pass, the option is off by default, the new modules are free of unsafe, the crate builds for wasm32.
  8. The docs: section 18 of docs/25 and the annex row.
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
flt = lambda a: struct.unpack("<f", read(data, a, 4))[0]
dbl = lambda a: struct.unpack("<d", read(data, a, 8))[0]
f32 = lambda x: struct.unpack("<f", struct.pack("<f", x))[0]


def ins(a, n):
    return list(md.disasm(read(data, a, n), a))


def text(a, n):
    return [(i.mnemonic + " " + i.op_str).strip() for i in ins(a, n)]


def calls(a, n):
    return [int(i.op_str, 16) for i in ins(a, n) if i.mnemonic == "call" and i.op_str.startswith("0x")]


# ------------------------------------------------------------------ 1. the world constructor
t = text(0x62C954, 0x62CBDB - 0x62C954)
check("0x62c954..0x62cbdb: `fld1; fst [esi + 0x1a0]`, tau and damp from cinfo +0x74 / +0x78 to +0x1a4 / +0x1a8, the ratios at +0x1d0.. and +0x1e0.., the counts at +0x2b4 / +0x2b8",
      all(x in t for x in ("fst dword ptr [esi + 0x1a0]", "fld dword ptr [edi + 0x74]", "fld dword ptr [edi + 0x78]", "fst dword ptr [esi + 0x1a4]", "fstp dword ptr [esi + 0x1dc]",
                           "fstp dword ptr [esi + 0x1ec]", "mov dword ptr [esi + 0x2b4], eax", "mov dword ptr [esi + 0x2b8], ecx", "fstp dword ptr [esi + 0x2c0]")))
check("the class records: `lea ecx, [esi + eax*4 + 0x204]` with eax = 7 class, the stores at ecx +0, +4, +8, +0xc, +0x10, +0x14 and the half-float words at +0x18 / +0x1a, a loop `cmp edx, 6; jl`",
      all(x in t for x in ("lea ecx, [esi + eax*4 + 0x204]", "fstp dword ptr [ecx + 8]", "fstp dword ptr [ecx]", "fstp dword ptr [ecx + 4]", "fstp dword ptr [ecx + 0xc]", "fst dword ptr [ecx + 0x10]",
                           "fstp dword ptr [ecx + 0x14]", "mov word ptr [ecx + 0x18], ax", "mov word ptr [ecx + 0x1a], ax", "cmp edx, 6")) and "lea eax, [edx*8]" in t and "sub eax, edx" in t)
tab = [u32(data, 0x62D700 + 4 * k) for k in range(5)]
check("the class pairs come from a five-entry jump table at 0x62d700 (classes 0 and 1 share an entry) into the stretch", all(0x62C954 <= x < 0x62CBDB for x in tab) and tab[0] == tab[1] and len(set(tab)) == 4)
check("constants: 0.5, 0.01 / 0.08, 0.017 / 0.2, 0.02 / 0.3, 0.025 / 0.4, 1.19e-7, 0.016, 4, 8, 0.1, 9.81, the largest-below-1e38 clear threshold 0x7d7fffee",
      [flt(a) for a in (0xBA0EC4, 0xBC07AC, 0xBBF404, 0xBE9BA0, 0xBA1A80, 0xBA0F14, 0xBA0F50, 0xBE9B9C, 0xBA28E8, 0xBD3424, 0xBD4CB8, 0xC2382C, 0xBA815C, 0xBA0D5C, 0xBE9BA4)]
      == [0.5, f32(0.01), f32(0.08), f32(0.017), f32(0.2), f32(0.02), f32(0.3), f32(0.025), f32(0.4), 2.0 ** -23, f32(0.016), 4.0, 8.0, f32(0.1), f32(9.81)] and u32(data, 0xBE9B98) == 0x7D7FFFEE)
check("the motion constructor 0x645fb0 stores class 2 in the byte +0xbe (`mov byte [esi + 0xbe], 2`)", "mov byte ptr [esi + 0xbe], 2" in text(0x645FB0, 0x70))

# ------------------------------------------------------------------ 2. prologue and context
t = text(0x6362F0, 0x330)
check("0x6362f0: `lea ecx, [esp + 0x38]; push timestep; push world + 0x1a0; call 0x637d40` then the island loop calls 0x6544f0 with the context",
      "call 0x637d40" in t and t.index("call 0x637d40") < t.index("call 0x6544f0") and "lea ecx, [esp + 0x38]" in t)
check("0x6362f0 stores world +0x2ac = [+0x2c0] dt and +0x2b0 = (float)[+0x2b4] (1 / dt) (`fstp [eax + 0x10c]`, `fild [eax + 0x114]; fmul [esi + 0xc]; fstp [eax + 0x110]`) and the gravity products at +0x1b0 / +0x1c0",
      all(x in t for x in ("fstp dword ptr [eax + 0x10c]", "fild dword ptr [eax + 0x114]", "fstp dword ptr [eax + 0x110]", "fstp dword ptr [eax + 0x10]", "fstp dword ptr [eax + 0x20]")))
t = text(0x637D40, 0x78)
stores = [re.search(r"\[ecx( \+ (\w+))?\]", x).group(2) or "0" for x in t if x.startswith("fstp dword ptr [ecx")]
check("0x637d40 writes the context words +0, +4, +8, +0x14, +0x18, +0x40, +0x44, +0x1c, +0x20, +0x24 from the solver info and +0xc, +0x10 from the timestep",
      stores == ["0", "4", "8", "0x14", "0x18", "0x40", "0x44", "0x1c", "0x20", "0x24"] and "mov dword ptr [ecx + 0xc], edx" in t and "mov dword ptr [ecx + 0x10], eax" in t, str(stores))

# ------------------------------------------------------------------ 3. 0x65bbd0
check("0x65bbd0 has 891 bytes and is called from the Jacobian loops 0x654140 and 0x6544f0 after `test byte [edx + 0x12], 1`",
      F[0x65BBD0] == 891 and 0x65BBD0 in calls(0x654140, 0x3B0) and 0x65BBD0 in calls(0x6544F0, 0x1000) and "test byte ptr [edx + 0x12], 1" in text(0x654140, 0x3B0))
check("its constants: 1/128 at 0xbf1f28, 1e-10 at 0xbf1f30, 0.3 at 0xba0f50, -0.2 at 0xba1a7c, -1.3 at 0xbf2888, the restitution table at 0xbf46d0",
      [flt(a) for a in (0xBF1F28, 0xBF1F30, 0xBA0F50, 0xBA1A7C, 0xBF2888)] == [0.0078125, f32(1e-10), f32(0.3), f32(-0.2), f32(-1.3)] and flt(0xBF46D0) == 0.0)
t = text(0x65BBD0, 891)
check("it clears the flag with `and byte [ecx + 0xf], 0xfe`, writes the state at +0x10 and calls the listeners 0x63db00, 0x63d0d0 and the bounce routine 0x65eb50",
      "and byte ptr [ecx + 0xf], 0xfe" in t and "fstp dword ptr [ecx + 0x10]" in t and all(c in calls(0x65BBD0, 891) for c in (0x63DB00, 0x63D0D0, 0x65EB50, 0x63E4A0)))

# ------------------------------------------------------------------ 4. the export pass
check("0x6df540 is `jmp 0x6dd940` and the export pass has 7,040 bytes", text(0x6DF540, 5) == ["jmp 0x6dd940"] and F[0x6DD940] == 7040)
exp = [u32(data, 0x6DF4C0 + 4 * k) for k in range(29)]
check("the export jump table at 0x6df4c0 has 29 entries inside the routine; the contact types 0xf..0x16 go to 0x6ddd7f (0xf, 0x10), 0x6ddd86 (0x11, 0x12), 0x6dda9a (0x13, 0x14), 0x6de498 (0x15), 0x6de79d (0x16)",
      all(0x6DD940 <= x < 0x6DF540 for x in exp) and exp[0xF:0x17] == [0x6DDD7F, 0x6DDD7F, 0x6DDD86, 0x6DDD86, 0x6DDA9A, 0x6DDA9A, 0x6DE498, 0x6DE79D])
sizes = list(read(data, 0xD2F570, 29))
counts = list(read(data, 0xD2F590, 29))
rs = rd("ss/ss-physics/src/export.rs")
rk = rd("ss/ss-physics/src/hksolve.rs")
check("the element size table 0xd2f570 and the result-count table 0xd2f590 equal ELEMENT_SIZE (export.rs) and RESULT_COUNT (hksolve.rs)",
      sizes == [int(x) for x in re.search(r"ELEMENT_SIZE: \[u8; 29\] = \[([^\]]*)\]", rs).group(1).split(",")] and counts == [int(x) for x in re.search(r"RESULT_COUNT: \[u8; 29\] = \[([^\]]*)\]", rk).group(1).split(",")])
check("the doubles 1.5 (0xbfdce8) and 0.99 (0xbfdce0) of the export pass; the sub-step products read si +0x50, +0x58, +0x10c, +0x114",
      dbl(0xBFDCE8) == 1.5 and dbl(0xBFDCE0) == f32(0.99) and all(x in text(0x6DD940, 0x80) for x in ("fld dword ptr [eax + 0x50]", "fmul dword ptr [eax + 0x10c]", "fld dword ptr [eax + 0x58]", "fild dword ptr [eax + 0x114]")))

# ------------------------------------------------------------------ 5. the dispatch of the solver
disp = [u32(data, 0x6C5EE8 + 4 * k) for k in range(29)]
want = {5: (0x6C3046, 872), 6: (0x6C33AE, 1773), 7: (0x6C3E4B, 1381), 8: (0x6C3A9B, 944), 9: (0x6C43B0, 1879), 10: (0x6C4B07, 851), 11: (0x6C2E34, 530), 12: (0x6C2411, 1415), 13: (0x6C21B1, 608), 14: (0x6C2998, 1180)}
check("solver dispatch table 0x6c5ee8: types 5..14 go to the ten handlers of docs/25 section 16.4, 23 to 0x6c4e5a, 24 to 0x6c4e91, 26..28 to 0x6c4f72 / 0x6c4fab / 0x6c4fe9",
      all(disp[k] == v[0] for k, v in want.items()) and (disp[23], disp[24], disp[26], disp[27], disp[28]) == (0x6C4E5A, 0x6C4E91, 0x6C4F72, 0x6C4FAB, 0x6C4FE9))
c = {26: 0x6B5F10, 27: 0x6B65F0, 28: 0x6B8B50}
check("the call-outs 0x6b5f10, 0x6b65f0, 0x6b8b50 have 1,746 / 5,482 / 3,832 bytes and are called with (solverInfo, scratch, accumulators, element, results) from the handlers",
      (F[0x6B5F10], F[0x6B65F0], F[0x6B8B50]) == (1746, 5482, 3832) and all(a in calls(0x6C4F72, 0x95) for a in c.values()))
body = text(0x6C4E91, 217)
check("type 24 selects the accumulator with `neg ecx; and eax, ecx; xor eax, esi` over the word at +0x10 and scales the kick by `fimul [esp + 0x3c]` (the step index)", "neg ecx" in body and "fimul dword ptr [esp + 0x3c]" in body and "and eax, ecx" in body)

# ------------------------------------------------------------------ 6. golden vectors with coverage
import vmem  # noqa: E402
import golden_class  # noqa: E402
import golden_contact  # noqa: E402
import golden_export  # noqa: E402
import golden_joints  # noqa: E402
from golden import render  # noqa: E402

hit = set()
orig = vmem.Env.__init__


def traced(self, *a, **k):
    orig(self, *a, **k)
    self.trace = lambda emu, i: hit.add(i.address)


vmem.Env.__init__ = traced
files = (("class-records", golden_class.class_records), ("step-context", golden_class.step_context), ("new-points", golden_contact.new_points),
         ("export-rows", golden_export.export_rows), ("solve-joints", golden_joints.solve_joints), ("solve-steps", golden_joints.solve_steps))
for name, gen in files:
    out = render(gen())
    path = os.path.join(ROOT, "specs/data/vehicle-golden-%s.tsv" % name)
    check("vehicle-golden-%s.tsv (%d rows) is exactly what the interpreter produces from the executable bytes" % (name, out.count("\n")), os.path.exists(path) and open(path).read() == out)
vmem.Env.__init__ = orig


def missing(lo, n):
    return [i.address for i in ins(lo, n) if i.address not in hit and i.mnemonic not in ("int3", "nop")]


check("the class-record vectors execute every instruction of 0x62c954..0x62cbdb, the context vectors every instruction of 0x637d40 and of the prologue stretch 0x636362..0x6363d5",
      not missing(0x62C954, 0x62CBDB - 0x62C954) and not missing(0x637D40, 0x79) and not missing(0x636362, 0x6363D5 - 0x636362))
m = missing(0x65BBD0, 891)
check("the new-point vectors execute every instruction of 0x65bbd0 but the two per-body listener calls (0x65bd71..0x65bd7c, 0x65bd89..0x65bd94) and the bounce event (0x65be84..0x65beb7)",
      all(0x65BD71 <= a <= 0x65BD7C or 0x65BD89 <= a <= 0x65BD94 or 0x65BE84 <= a <= 0x65BEB7 for a in m), [hex(a) for a in m][:6])
entry = [0x6DDA01, 0x6DDD7F, 0x6DDD86, 0x6DDA9A, 0x6DE498, 0x6DE79D, 0x6DDDEF, 0x6DF4A5, 0x6DF066]
check("the export vectors reach the header, the ends, and the five contact handlers of 0x6dd940 (the joint types are not generated)", all(a in hit for a in entry if a != 0x6DF066), [hex(a) for a in entry if a not in hit])
m = [a for ty, (lo, n) in want.items() for a in missing(lo, n)] + missing(0x6C4E5A, 55) + missing(0x6C4E91, 217)
check("the joint vectors execute every instruction of the handlers of types 5..14, 23 and 24 but two alignment `lea esp, [esp]` (0x6c33b9, 0x6c241a)", set(m) <= {0x6C33B9, 0x6C241A}, [hex(a) for a in m][:6])

# ------------------------------------------------------------------ 7. ss-physics
names = ("solver_info", "new_points", "export", "hksolve_joint", "exe_solve")
src = {n: rd("ss/ss-physics/src/%s.rs" % n) for n in names}
check("the new modules contain no `unsafe` and no clock, thread or I/O", all(not re.search(r"\bunsafe\b|std::time|std::thread|std::fs|std::io", s) for s in src.values()))
check("WorldConfig::exe_solver is false by default", re.search(r"exe_solver: false", rd("ss/ss-physics/src/config.rs")) is not None)
check("hksolve_joint.rs is the output of tools/vehicle/gen_joint_rs.py (header, ten row functions)", "GENERATED by `tools/vehicle/gen_joint_rs.py`" in src["hksolve_joint"] and len(re.findall(r"pub\(crate\) fn row_\d+", src["hksolve_joint"])) == 10)
for pkg_args, what in ((["test", "-j", "3", "-p", "ss-physics", "--lib", "solver_info"], "class records and step context replays"),
                       (["test", "-j", "3", "-p", "ss-physics", "--lib", "new_points"], "new-point replay"),
                       (["test", "-j", "3", "-p", "ss-physics", "--lib", "export"], "export replay"),
                       (["test", "-j", "3", "-p", "ss-physics", "--lib", "hksolve"], "solver replays (contact, joint and step rows)"),
                       (["test", "-j", "3", "-p", "ss-physics", "--lib", "exe_solve"], "carried normal impulses at rest"),
                       (["test", "-j", "3", "-p", "ss-physics", "--test", "exe_solver"], "exe solver scenarios"),
                       (["check", "-j", "3", "-p", "ss-physics", "--target", "wasm32-unknown-unknown"], "wasm32 build")):
    r = subprocess.run(["cargo"] + pkg_args, cwd=os.path.join(ROOT, "ss"), capture_output=True, text=True, timeout=1500)
    check("cargo %s: %s" % (" ".join(pkg_args[:1] + pkg_args[3:]), what), r.returncode == 0, (r.stdout + r.stderr)[-200:] if r.returncode else "")

# ------------------------------------------------------------------ 8. docs
d25 = rd("docs/25-physics-crate.md")
check("docs/25 has section 18 (solver info, new points, export, joint rows, decision on the default) with subsections 18.1 to 18.6",
      "## 18. The solver-info block" in d25 and all("### 18.%d" % k in d25 for k in range(1, 7)) and "**Decision: `exe_solver` stays off by default.**" in d25)
check("annex row", "check_b22_solver.py" in rd("docs/review/17-annexes.md"))
done()
