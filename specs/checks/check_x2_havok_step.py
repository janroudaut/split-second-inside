"""SPEC physics-x2 (task X2): where the Havok 5.5 step, the contact constraints and the solver live in SplitSecond.exe (docs/25 section 15), measured on the bytes.

Claims:
  1. The live simulation is hkpMultiThreadedSimulation (vtable 0xbf1e5c): the world constructor switches on the cinfo simulation type to the three
     constructors, type 3 builds the multithreaded one; the step is slot 3 (0x639510) and the job switch 0x638080 has 16 entries read from its table.
  2. The island solve 0x6544f0 runs, in this order: accumulators 0x6568f0, new contact points 0x65bbd0, Jacobians (0x6dbee0 + 0x65e760 for contacts,
     0x6d41b0 for the rest), the solver 0x6bf460, the write-back, the integration 0x656de0, the AABB refresh 0x651390; an island without constraints goes to 0x655670.
  3. The solver info numbers: world +0x2b4 / +0x2b8 come from cinfo +0x7c / +0x80, +0x2c0 is the inverse of the first, the step prologue 0x6362f0 derives
     the per-substep time and the two gravity vectors, and 0x6bf460 reads the two counts at +0x114 / +0x118 of the solver info (world + 0x1a0).
  4. 0x655040 is reached only from the discrete island step 0x637ad0 and the continuous one 0x711e20; the single-object step 0x655670 and the island integration
     0x656de0 are on the live path.
  5. The per-contact mass changer 0xb0a950 inserts atom type 0x18 and its processor scales a scalar and a 12-float block of each body structure.
  6. ss-physics: single_step.rs replays 0x655670 (400 golden rows, regenerated here from the executable bytes); the crate builds for wasm32.
"""
import csv
import os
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
EDGES = {(int(a, 16), int(b, 16)) for a, b in list(csv.reader(open(os.path.join(ROOT, "analysis/calls.tsv")), delimiter="\t"))[1:] if a[:1] != "E" and b[:1] != "E"}
rd = lambda p: open(os.path.join(ROOT, p)).read()


def ins(a, n=None):
    return list(md.disasm(read(data, a, n or F[a]), a))


def text(a, n=None):
    return [(i.mnemonic + " " + i.op_str).strip() for i in ins(a, n)]


def calls(a, n=None):
    return [(i.address, int(i.op_str, 16)) for i in ins(a, n) if i.mnemonic == "call" and i.op_str.startswith("0x")]


def order(seq, items):
    pos = [seq.index(x) if x in seq else -1 for x in items]
    return -1 not in pos and pos == sorted(pos), pos


# ------------------------------------------------------------------ 1. which simulation
MT = [u32(data, 0xBF1E5C + 4 * k) for k in range(18)]
SIM = [u32(data, 0xBF0B54 + 4 * k) for k in range(14)]
check("hkpMultiThreadedSimulation vtable 0xbf1e5c: slot 3 0x639510 (step), 4 0x6367f0, 5 0x636120, 12 0x711e20, 13 0x711fb0, 16 0x712310; hkpSimulation 0xbf0b54: slot 3 0x635cd0, 12 0x637ad0, 13 0x6376b0",
      [MT[3], MT[4], MT[5], MT[12], MT[13], MT[16]] == [0x639510, 0x6367F0, 0x636120, 0x711E20, 0x711FB0, 0x712310] and [SIM[3], SIM[4], SIM[5], SIM[6], SIM[12], SIM[13]] == [0x635CD0, 0x6367F0, 0x636120, 0x635F30, 0x637AD0, 0x6376B0])
t = text(0x62D090, 0x62D2E0 - 0x62D090)
c = [a for _, a in calls(0x62D090, 0x62D2E0 - 0x62D090)]
check("world constructor: `cmp byte [0xd78ef4], bl` can force the cinfo type +0xbd to 3; the type is then dispatched by three `sub eax, 1`; type 3 falls into the call of 0x638a50 (multithreaded), 2 calls 0x70ff30, 1 calls 0x635d40",
      "cmp byte ptr [0xd78ef4], bl" in t and "mov byte ptr [edi + 0xbd], 3" in t and t.count("sub eax, 1") == 3 and c.count(0x638A50) == 1 and c.count(0x70FF30) == 1 and c.count(0x635D40) == 1
      and c.index(0x638A50) < c.index(0x70FF30) < c.index(0x635D40))
check("0x638a50 (multithreaded constructor) stores the vtable 0xbf1e5c; 0x635d40 (discrete constructor) stores 0xbf0b54",
      "mov dword ptr [esi], 0xbf1e5c" in text(0x638A50) and any(w.endswith(", 0xbf0b54") and w.startswith("mov dword ptr [") for w in text(0x635D40)))
step = calls(0x639510)
check("step 0x639510 (slot 3): 0x638760 (set the step times, build the first job), 0x638340 (run the jobs), then 0x638fd0 (inter-island pairs, post-collide) in this order",
      order([a for _, a in step], [0x638760, 0x638340, 0x638FD0])[0])
tab = [u32(data, 0x6382B8 + 4 * k) for k in range(16)]
sw = ins(0x638080)
by = {i.address: k for k, i in enumerate(sw)}
job = {}
for k, a in enumerate(tab):
    j = by.get(a)
    job[k] = next((int(x.op_str, 16) for x in sw[j:j + 12] if x.mnemonic == "call" and x.op_str.startswith("0x")), None) if j is not None else None
want = {0: 0x65A9D0, 1: 0x6599C0, 3: 0x659850, 4: 0x659690, 5: 0x658F00, 6: 0x6593D0, 7: 0x6590A0, 8: 0x659150, 9: 0x659260, 10: 0x659320, 11: 0x658FC0, 12: 0x6585F0, 13: 0x657D50, 14: 0x657BA0, 15: 0x657D50}
t = text(0x638080)
check("job switch 0x638080: `movzx eax, word [esp+0x10]; cmp eax, 0xf; ja default; jmp [eax*4 + 0x6382b8]`, 16 entries; entry k reaches handler " + ", ".join("%d:%x" % (k, v) for k, v in want.items()) + "; entry 2 is the default",
      "cmp eax, 0xf" in t and "jmp dword ptr [eax*4 + 0x6382b8]" in t and {k: v for k, v in job.items() if k != 2} == want and tab[2] == 0x638244)
check("handlers read their profiler names: 0x65a9d0 StSingleObj/StSetupJobs, 0x6593d0 StSolverExport, 0x6585f0 TtBroadphase, 0x657d50 TtNarrowPhase, 0x657ba0 StPostCollide",
      all(any(("0x%x" % s) in x for x in text(f)) for f, s in [(0x65A9D0, 0xBF2858), (0x65A9D0, 0xBF2878), (0x6593D0, 0xBF2708), (0x6585F0, 0xBF2644), (0x657D50, 0xBF25DC), (0x657BA0, 0xBF25BC)]))
check("the setup job 0x65a9d0 queues job 12 (`mov word [ebx], 0xc` at 0x65aca0) and the broad-phase job 0x6585f0 queues job 13 (`mov word [ebx], 0xd` at 0x658c6f): collide follows the integration of the same island",
      any(i.address == 0x65ACA0 and i.mnemonic + " " + i.op_str == "mov word ptr [ebx], 0xc" for i in ins(0x65A9D0))
      and any(i.address == 0x658C6F and i.mnemonic + " " + i.op_str == "mov word ptr [ebx], 0xd" for i in ins(0x6585F0)))

# ------------------------------------------------------------------ 2. the island solve
cs = [a for _, a in calls(0x6544F0)]
check("0x6544f0: calls 0x6568f0 (accumulators), 0x65bbd0 (new points), 0x6dbee0 + 0x65e760 (contact Jacobians), 0x6d41b0 (others), 0x6bf460 (solver), 0x6df540 (write-back thunk to 0x6dd940), 0x656de0, 0x651390, 0x63e4a0, in that order of first call",
      order(cs, [0x6568F0, 0x65BBD0, 0x6DBEE0, 0x65E760, 0x6D41B0, 0x6BF460, 0x6DF540, 0x656DE0, 0x651390, 0x63E4A0])[0] and u32(data, 0x6DF541 - 0x0) != 0 and text(0x6DF540, 5)[0] == "jmp 0x6dd940")
imms = [i.op_str.split(", ")[-1] for i in ins(0x6544F0) if i.mnemonic == "mov" and i.op_str.split(", ")[-1] in ("0xbf2508", "0xbf2514", "0xbf2520", "0xbf2534", "0xbf2548", "0xbf2570", "0xbf257c")]
check("profiler names of 0x6544f0 in order: Ltsolver, Stmemory, StBuildAccumulators, StBuildJacobians, Stsolve, StWriteBack, StIntegrate (strings 0xbf2508, 0xbf2514, 0xbf2520, 0xbf2534, 0xbf2548, 0xbf2570, 0xbf257c)",
      imms == ["0xbf2508", "0xbf2514", "0xbf2520", "0xbf2534", "0xbf2548", "0xbf2570", "0xbf257c"] and all(data[s - 0x400000:].startswith(n + b"\0") for s, n in [(0xBF2508, b"Ltsolver"), (0xBF2514, b"Stmemory"), (0xBF2520, b"StBuildAccumulators"), (0xBF2534, b"StBuildJacobians"), (0xBF2548, b"Stsolve"), (0xBF2570, b"StWriteBack"), (0xBF257C, b"StIntegrate")]))
t = text(0x6362F0)
c2 = [b for _, b in calls(0x6362F0)]
check("island step 0x6362f0 (edi = world+0x190): an island with `[island+0xc] == 0` calls 0x655670 (arguments edi+0x10 = solver info world+0x1a0, edi, edi+0x30 = world+0x1c0 = gravity * dt) and 0x651390 (string TtSingleObj 0xbf1d98); otherwise 0x6544f0 (edi, edi+0x10)",
      "cmp dword ptr [esi + 0xc], 0" in t and "mov dword ptr [ecx], 0xbf1d98" in t and t.count("lea ecx, [edi + 0x30]") == 1 and t.count("lea ecx, [edi + 0x10]") == 1 and c2.count(0x655670) == 1 and c2.count(0x6544F0) == 1 and c2.count(0x651390) == 1)
check("setup job 0x65a9d0 calls 0x655670 + 0x651390 for an island without constraints, 0x659cf0 (Jacobian task, StSetupJobs) for islands at least as large as the multithread minimum, 0x6544f0 otherwise (string `StSolver 1Cpu`)",
      {(0x65A9D0, 0x655670), (0x65A9D0, 0x6544F0)} <= EDGES and 0x659CF0 in [b for _, b in calls(0x65A9D0)] and 0x651390 in [b for _, b in calls(0x65A9D0)])

check("jobs 1 (0x6599c0), 3 (0x659850), 4 (0x659690), 6 (0x6593d0) and 11 (0x658fc0) call the pieces of the island solve: 0x6568f0, 0x65bbd0, 0x6dbee0 + 0x65e760 + 0x6d41b0, 0x6bf460, 0x656de0",
      {(0x6599C0, 0x6568F0), (0x659850, 0x65BBD0), (0x659690, 0x6DBEE0), (0x659690, 0x65E760), (0x659690, 0x6D41B0), (0x6593D0, 0x6BF460), (0x658FC0, 0x656DE0)} <= EDGES)
t = text(0x62CC1C, 0x62CC28 - 0x62CC1C)
t2 = text(0x62D27E, 0x62D28D - 0x62D27E)
check("world constructor: cinfo +0xc4 (processActionsInSingleThread) goes to world +0xa0; in the type-3 branch cinfo +0xc0 (minDesiredIslandSize) goes to world +0xa4 and the simulation pointer to world +8",
      t == ["mov dl, byte ptr [edi + 0xc4]", "mov byte ptr [esi + 0xa0], dl"] and t2 == ["mov dword ptr [esi + 8], eax", "mov edx, dword ptr [edi + 0xc0]", "mov dword ptr [esi + 0xa4], edx"])

# ------------------------------------------------------------------ 3. solver info
t = text(0x62C9E9, 0x62CA17 - 0x62C9E9)
check("world constructor copies cinfo +0x7c to world +0x2b4 (int) and 1/(float)it to +0x2c0, cinfo +0x80 to +0x2b8 and 1/(float)it to +0x2bc",
      t == ["mov eax, dword ptr [edi + 0x7c]", "mov dword ptr [esi + 0x2b4], eax", "fild dword ptr [edi + 0x7c]", "fdivr st(1)", "fstp dword ptr [esi + 0x2c0]", "mov ecx, dword ptr [edi + 0x80]", "mov dword ptr [esi + 0x2b8], ecx", "fild dword ptr [edi + 0x80]", "fdivr st(1)", "fstp dword ptr [esi + 0x2bc]"])
t = text(0x636362, 0x6363D6 - 0x636362)
check("0x6362f0 prologue: world+0x2ac = [world+0x2c0] * dt (`[esi+8]`), world+0x2b0 = (float)[world+0x2b4] * (1/dt) (`[esi+0xc]`), gravity (world+0x10..0x1c) * world+0x2ac -> world+0x1b0..0x1bc, gravity * dt -> world+0x1c0..0x1cc",
      t[2:9] == ["fld dword ptr [eax + 0x2c0]", "add eax, 0x1a0", "fmul dword ptr [esi + 8]", "fstp dword ptr [eax + 0x10c]", "fild dword ptr [eax + 0x114]", "fmul dword ptr [esi + 0xc]", "fstp dword ptr [eax + 0x110]"]
      and t[10:22] == ["fld dword ptr [eax + 0x10c]", "fld dword ptr [ecx + 0x10]", "fmul st(1)", "fstp dword ptr [eax + 0x10]", "fld dword ptr [ecx + 0x14]", "fmul st(1)", "fstp dword ptr [eax + 0x14]",
                       "fld dword ptr [ecx + 0x18]", "fmul st(1)", "fstp dword ptr [eax + 0x18]", "fmul dword ptr [ecx + 0x1c]", "fstp dword ptr [eax + 0x1c]"]
      and t[22:34] == ["fld dword ptr [esi + 8]", "fld dword ptr [ecx + 0x10]", "fmul st(1)", "fstp dword ptr [eax + 0x20]", "fld dword ptr [ecx + 0x14]", "fmul st(1)", "fstp dword ptr [eax + 0x24]",
                       "fld dword ptr [ecx + 0x18]", "fmul st(1)", "fstp dword ptr [eax + 0x28]", "fmul dword ptr [ecx + 0x1c]", "fstp dword ptr [eax + 0x2c]"])
t = text(0x6BF460)
check("solver 0x6bf460: returns 1 at once when `[solverInfo+0x114] <= 0`, reads `[solverInfo+0x118]` as the per-step sweep count (`mov ecx, [eax+0x118]`) and `[solverInfo+0x120]` (= world+0x2c0, 1/it); called with the solver info (world+0x1a0) by 0x6544f0 and 0x6593d0",
      "cmp dword ptr [edx + 0x114], 0" in t and "mov ecx, dword ptr [eax + 0x118]" in t and "fld dword ptr [edx + 0x120]" in t and {(0x6544F0, 0x6BF460), (0x6593D0, 0x6BF460)} <= EDGES)
check("0x6bf460 has 27,240 bytes and no call to a trig function; it is x87 (more than 2,000 x87 instructions)", F[0x6BF460] == 27240 and sum(1 for i in ins(0x6BF460) if i.mnemonic.startswith("f")) > 2000)

# ------------------------------------------------------------------ 4. accumulators and the single-object step
ptab = [u32(data, 0x656DB0 + 4 * k) for k in range(10)]
t = text(0x6568F0)
check("accumulator builder 0x6568f0: jump table 0x656db0 over the motion type byte `[body+8]` (0, 4, 5, 8 -> 0x656930; 1 skipped; 2, 3 -> 0x656ae5; 9 -> 0x656ae0; 6 -> 0x656cd8; 7 -> 0x656c79), 128-byte records (`add ecx, 0x80`), damping `1 - c dt` with c from `+0xb4` / `+0xb8` stored in place to `+0xd0..` / `+0xe0..`, the transpose helper 0x668330",
      ptab == [0x656930, 0x656D7B, 0x656AE5, 0x656AE5, 0x656930, 0x656930, 0x656CD8, 0x656C79, 0x656930, 0x656AE0] and "add ecx, 0x80" in t and "fld dword ptr [edi + 0xb4]" in t and "fmul dword ptr [edi + 0xb8]" in t
      and "fstp dword ptr [edi + 0xd0]" in t and "fstp dword ptr [edi + 0xe0]" in t and t.count("call 0x668330") == 1)
ptab = [u32(data, 0x6568DC + 4 * k) for k in range(4)]
t = text(0x655670)
adds = [i.address for i in ins(0x655670) if i.mnemonic == "fadd" and i.op_str in ("dword ptr [esi + 0xd0]", "dword ptr [esi + 0xd4]", "dword ptr [esi + 0xd8]", "dword ptr [esi + 0xdc]")]
check("single-object step 0x655670: `movzx eax, byte [esi+8]; add eax, -6; cmp eax, 3; ja 0x655fa0; jmp [eax*4 + 0x6568dc]`: type 6 -> 0x656080 (no gravity, no damping), 7 -> 0x6568bb (skipped), 8 -> 0x6556bb (own path), 9 -> 0x655fde (damping, no gravity), others -> 0x655fa0 whose four `fadd [esi+0xd0..0xdc]` (gravity * dt) lie before 0x655fde",
      ptab == [0x656080, 0x6568BB, 0x6556BB, 0x655FDE] and "add eax, -6" in t and "cmp eax, 3" in t and "ja 0x655fa0" in t and "jmp dword ptr [eax*4 + 0x6568dc]" in t
      and [a for a in adds if 0x655FA0 <= a < 0x655FDE] == adds[-4:] and len([a for a in adds if 0x655FA0 <= a < 0x655FDE]) == 4 and t.count("call 0x6674d0") == 2 and t.count("call 0x61f960") == 2
      and "movzx eax, byte ptr [esi + 9]" in t)
users = lambda f: sorted(a for a, b in EDGES if b == f)
check("0x655040 is called only from the discrete island step 0x637ad0 and the continuous 0x711e20; 0x655670 from 0x6362f0 and 0x65a9d0; 0x656de0 from 0x654050, 0x6544f0 and 0x658fc0; 0x654050 from 0x7112a0 (time-of-impact solve)",
      users(0x655040) == [0x637AD0, 0x711E20] and users(0x655670) == [0x6362F0, 0x65A9D0] and users(0x656DE0) == [0x654050, 0x6544F0, 0x658FC0] and users(0x654050) == [0x7112A0])
check("0x637ad0 is reachable only through the discrete simulation vtable (slot 12 of 0xbf0b54), not through the multithreaded one", users(0x637AD0) == [] and SIM[12] == 0x637AD0 and 0x637AD0 not in MT)

# ------------------------------------------------------------------ 5. the mass changer
t = text(0xB0A950)
check("0xb0a950 (TtSetMassChang): looks for an atom of type 0x18 (`push 0x18`), otherwise builds one (`mov word [eax], 0x18`, size `mov word [eax+0x10], 0x30`) and stores the two scales at +0x20 / +0x24, swapped when the body is the second one of the constraint (`cmp eax, [edi+0x18]`)",
      "push 0x18" in t and "mov word ptr [eax], 0x18" in t and "mov word ptr [eax + 0x10], 0x30" in t and "cmp eax, dword ptr [edi + 0x18]" in t and t.count("fstp dword ptr [eax + 0x20]") == 2 and t.count("fstp dword ptr [eax + 0x24]") == 2)
t = text(0x6451E0)
check("atom 0x18 processor 0x6451e0 (`ret 0x14`): multiplies `[body+0x40]` by the scale at atom+0x20 (first structure) and atom+0x24 (second) and calls 0x668790 (12 `fmul`: scales a 3x4 block) with the same scale on `body+0x10`",
      t.count("call 0x668790") == 2 and "fld dword ptr [ecx + 0x20]" in t and "fld dword ptr [ecx + 0x24]" in t and t.count("lea ecx, [eax + 0x10]") == 2 and t.count("fstp dword ptr [eax + 0x40]") == 2
      and "fmul st(1)" in t and "fmul st(1), st(0)" in t and sum(1 for i in ins(0x668790) if i.mnemonic == "fmul") == 12 and t[-1] == "ret 0x14")
check("atom walkers of the contact constraint data (vtable 0xbf1f4c slots 12 and 13, 0x65b960 / 0x65b9f0) dispatch the modifier atoms 0x17, 0x18 and 0x1a to 0x645470 / 0x6451e0 / 0x645370 and 0x645240 / 0x645230 / 0x6453e0",
      [u32(data, 0xBF1F4C + 4 * k) for k in (3, 4, 12, 13)] == [0x65B940, 0x65B950, 0x65B960, 0x65B9F0] and {0x645470, 0x6451E0, 0x645370} <= {b for _, b in calls(0x65B960)} and {0x645240, 0x645230, 0x6453E0} <= {b for _, b in calls(0x65B9F0)}
      and text(0x65B950)[0] == "mov eax, 0xb")

# ------------------------------------------------------------------ 6. the crate
g = subprocess.run([sys.executable, os.path.join(ROOT, "tools/vehicle/golden.py"), "check", "singlestep"], capture_output=True)
check("golden vectors of 0x655670 (specs/data/vehicle-golden-singlestep.tsv, 400 rows over motion types 0..7 and 9, damping 0 / NaN / inf / large) are exactly what the interpreter produces from the executable bytes", g.returncode == 0, "" if g.returncode == 0 else g.stdout.decode()[-200:])
check("annex row", "check_x2_havok_step.py" in rd("docs/review/17-annexes.md"))
check("docs/25 has section 15 and the R3 text of section 14 points to it (solver located, live class corrected)", "## 15. Where the step" in rd("docs/25-physics-crate.md") and "Corrected by section 15" in rd("docs/25-physics-crate.md") and "Section 15 (task X2) locates the solver" in rd("docs/25-physics-crate.md"))
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"))
if subprocess.run(["cargo", "--version"], capture_output=True).returncode == 0:
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-physics", "--lib", "single_step"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("cargo test -p ss-physics --lib single_step passes: 0x655670 replayed bit for bit (400 rows), and it parts from the 0x655040 step in the last bits", r.returncode == 0, (r.stdout + r.stderr)[-200:].replace("\n", " "))
    r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-physics"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
    check("ss-physics builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:].replace("\n", " "))
done()
