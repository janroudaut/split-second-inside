"""SPEC physics-crate: ss/ss-physics (docs/25) states what it takes from the exe, and the numbers are the exe's.

  A. generated tables (filter 0x7da200, type matrix 0x7d9b20, friction decode table) equal a fresh replay; shape of the data
  B. config constants equal the replayed hkpWorldCinfo (0x634190 + 0x53a110), the TOI tweak defaults, the shipped params files
  C. material mixing of 0x63bd90: friction = sqrt(fA*fB) through the 8-bit table, restitution = sqrt(rA*rB) in 1/128 units
  D. the crate keeps the engineering rules (forbid unsafe, no I/O, no threads, no hash iteration, no dependency) and
     carries the analytic scenarios; its tests pass and it builds for wasm32
"""
import os
import re
import subprocess
import sys

from common import GAME, ROOT, check, done

sys.path.insert(0, ROOT + "/tools/physics")
CRATE = ROOT + "/ss/ss-physics"
SRC = {os.path.basename(p): open(os.path.join(CRATE, "src", p)).read() for p in os.listdir(CRATE + "/src") if p.endswith(".rs")} if os.path.isdir(CRATE + "/src") else {}
ALL = "\n".join(SRC.values())
CORE = {k: v.split("\n#[cfg(test)]")[0] for k, v in SRC.items()}
HAVE_GAME = os.path.exists(GAME + "/SplitSecond.exe")

check("the crate exists and is a member of the ss workspace", os.path.isfile(CRATE + "/Cargo.toml") and '"ss-physics"' in open(ROOT + "/ss/Cargo.toml").read())

# ---------------------------------------------------------------- A. tables
T = SRC.get("tables.rs", "")
tab = [int(x, 16) for x in re.findall(r"^\s+(0x[0-9a-f]{8}),$", T, re.M)][:32]
mat = [list(map(int, r.split(","))) for r in re.findall(r"^\s+\[([0-9, ]+)\],$", T, re.M)]
fric = [float(x) for x in re.findall(r"^\s+([0-9.e+-]+),$", T[T.find("FRICTION_DECODE"):], re.M)]
pairs = {(a, b) for a in range(32) for b in range(a, 32) if len(tab) == 32 and tab[a] >> b & 1}
check("tables.rs: 32 filter words, symmetric, 153 colliding layer pairs, layer 0 meets all 32, layers 1/18/20 meet layer 0 only",
      len(tab) == 32 and all((tab[a] >> b & 1) == (tab[b] >> a & 1) for a in range(32) for b in range(32)) and len(pairs) == 153
      and tab[0] == 0xFFFFFFFF and tab[1] == tab[18] == tab[20] == 1, len(pairs))
tp = {(a, b) for a in range(32) for b in range(a, 32) if len(mat) == 32 and mat[a][b]}
check("tables.rs: 32x32 type matrix, symmetric, 30 typed pairs over 17 types (no type 7); 27 of them are enabled by the filter",
      len(mat) == 32 and all(len(r) == 32 for r in mat) and all(mat[a][b] == mat[b][a] for a in range(32) for b in range(32)) and len(tp) == 30
      and len({mat[a][b] for a, b in tp}) == 17 and 7 not in {mat[a][b] for a, b in tp} and len(tp & pairs) == 27, len(tp & pairs))
check("tables.rs: 256-entry friction decode table, strictly increasing from 0.0 by 0.01 steps",
      len(fric) == 256 and fric[0] == 0.0 and abs(fric[1] - 0.01) < 1e-7 and all(fric[k] < fric[k + 1] for k in range(255)), len(fric))
if HAVE_GAME:
    r = subprocess.run([sys.executable, ROOT + "/tools/physics/gen_tables.py", "--check"], capture_output=True)
    check("tables.rs equals a fresh replay of the exe (tools/physics/gen_tables.py --check)", r.returncode == 0)
else:
    print("SKIP generated tables vs exe replay: game folder absent")

# ---------------------------------------------------------------- B. constants
def const(name):
    m = re.search(rf"pub const {name}: [a-z0-9]+ = ([-0-9.e_/ ]+);", SRC.get("config.rs", ""))
    return eval(m.group(1).replace("_", "")) if m else None


if HAVE_GAME:
    from replay import namespace
    ns = namespace()
    W, fl, TW = ns["W"], ns["fl"], ns["TW"]
    f32v = lambda k: fl(W[k])
    close = lambda a, b: a is not None and abs(a - b) <= 1e-6 * max(1.0, abs(b))
    want = {"SOLVER_TAU": f32v("solverTau"), "SOLVER_DAMPING": f32v("solverDamp"), "SOLVER_ITERATIONS": W["solverIterations"],
            "COLLISION_TOLERANCE": f32v("collisionTolerance"), "EXPECTED_MAX_LINEAR_VELOCITY": f32v("expectedMaxLinearVelocity"),
            "EXPECTED_MIN_PSI_DELTA_TIME": f32v("expectedMinPsiDeltaTime"), "WORLD_HALF_EXTENT": -fl(W["broadPhaseWorldAabb"]),
            "TOI_EVENT_QUEUE_SIZE": W["sizeOfToiEventQueue"], "MIN_DESIRED_ISLAND_SIZE": W["minDesiredIslandSize"],
            "DEACTIVATION_REFERENCE_DISTANCE": f32v("deactivationReferenceDistance"),
            "LINEAR_CAST_EARLY_OUT_DISTANCE": f32v("iterativeLinearCastEarlyOutDistance"), "LINEAR_CAST_MAX_ITERATIONS": W["iterativeLinearCastMaxIterations"],
            "TOI_RESPONSE_ROTATE_NORMAL": f32v("toiCollisionResponseRotateNormal"), "BORDER_BEHAVIOUR": W["broadPhaseBorderBehaviour"],
            "CONTACT_POINT_GENERATION": W["contactPointGeneration"], "SNAP_CONVEX_EDGE_THRESHOLD": f32v("snapCollisionToConvexEdgeThreshold"),
            "SNAP_CONCAVE_EDGE_THRESHOLD": f32v("snapCollisionToConcaveEdgeThreshold")}
    bad = {k: (const(k), v) for k, v in want.items() if not close(const(k), v)}
    check("config.rs: every hkpWorldCinfo constant equals the replayed value (solver 0.9/1.1/8, tolerance 0.05, +-3500, TOI queue 100, island 8, ...)", not bad, bad)
    check("the cinfo leaves the deactivation periods unset and contactRestingVelocity at HK_REAL_MAX; the crate states both as open (None / the replayed value)",
          W["highFrequencyDeactivationPeriod"] is None and W["lowFrequencyDeactivationPeriod"] is None and fl(W["contactRestingVelocity"]) > 3.4e38
          and "pub const DEACTIVATION_PERIODS: Option<(f32, f32)> = None;" in SRC.get("config.rs", ""))
    tw = lambda s: next(v["init"] for k, v in TW.items() if k.endswith(s))
    toi = {"TOI_LOWEST_ITERATIONS_ABOVE": tw("Num tois per frame to force lowest solver iterations"), "TOI_LOW_ITERATIONS_ABOVE": tw("Num tois per frame to force low solver iterations"),
           "TOI_REJECTION_DOT": tw("Toi rejection dot product threshold"), "TOI_MAX_PER_BODY": tw("max num tois per body")}
    bad = {k: (const(k), v) for k, v in toi.items() if not close(const(k), v)}
    check("config.rs: TOI policy constants equal the tweak defaults of the exe (18, 12, 0.8, 4)", not bad, bad)
else:
    print("SKIP config constants vs exe replay: game folder absent")
check("config.rs: TOI time epsilon 0.004 and limits (2, 1000, 1000, 1000) as documented in docs/review/05 section 9 (re-measured by check_physics_rest.py)",
      const("TOI_TIME_EPSILON") == 0.004 and "pub const TOI_LIMITS: [f32; 4] = [2.0, 1000.0, 1000.0, 1000.0];" in SRC.get("config.rs", ""))
GR = os.path.join(ROOT, "out/resident/generic/params/artificialgravity.params")
RB = os.path.join(ROOT, "out/resident/generic/params/rigidbodies.params")
if os.path.exists(GR) and os.path.exists(RB):
    m = re.search(r"Gravity = ([0-9.]+)", open(GR).read())
    check("config.rs SHIPPED_GRAVITY equals the Gravity of artificialgravity.params (16.0)", m and const("SHIPPED_GRAVITY") == float(m.group(1)) == 16.0)
    rb = open(RB).read()
    ok = True
    for fam in ("Heavy", "Medium", "Light", "Static"):
        blk = rb[rb.index(f"Families/{fam}:"):].split("\n\n")[0]
        fr = float(re.search(r"Friction' = ([0-9.]+)", blk).group(1))
        re_ = float(re.search(r"Restitution' = ([0-9.]+)", blk).group(1))
        m = re.search(rf"FAMILY_{fam.upper()}: Family = Family \{{ mass: (?:Some\([0-9.]+\)|None), friction: ([0-9.]+), restitution: ([0-9.]+)", SRC.get("config.rs", ""))
        ok &= bool(m) and abs(float(m.group(1)) - fr) < 1e-6 and abs(float(m.group(2)) - re_) < 1e-6
    check("config.rs FAMILY_* equal the friction and restitution of rigidbodies.params (Heavy, Medium, Light, Static)", ok)
else:
    print("SKIP params constants: out/resident/generic/params absent")

# ---------------------------------------------------------------- C. material mixing
if HAVE_GAME:
    f = ns["fn"](0x63BD90)
    check("0x63bd90 (contact material): friction = fsqrt(entity.A[+0x84] * entity.B[+0x84]) stored through the 8-bit table search 0x665a10; restitution = fsqrt(A[+0x88] * B[+0x88]) * 128.0 rounded by fistp into a byte",
          ns["has"](f, ["fld dword ptr [ebx + 0x84]", "fmul dword ptr [ebp + 0x84]"]) and ns["has"](f, ["fld dword ptr [ebx + 0x88]", "fmul dword ptr [ebp + 0x88]", "fsqrt", "fmul dword ptr [0xbf1f2c]"])
          and "call 0x665a10" in f and "fistp dword ptr [esp + 0x24]" in f and ns["f32"](0xBF1F2C) == 128.0 and ns["f32"](0xBF1F28) == 0.0078125)
    check("the friction table searched by 0x665a10 starts at 0xbf46d0 with 256 increasing floats equal to FRICTION_DECODE",
          all(abs(ns["f32"](0xBF46D0 + 4 * k) - fric[k]) <= 1e-6 * max(1, fric[k]) for k in range(256)))

if HAVE_GAME:
    lo, hi = 0x5F3FB0, 0x755D54
    mn = [i.mnemonic for i in ns["md"].disasm(ns["exe"][ns["fo"](lo):ns["fo"](lo) + hi - lo], lo)]
    sse = {"movss", "movaps", "movups", "movlps", "movhps", "addss", "subss", "mulss", "divss", "addps", "subps", "mulps", "divps", "sqrtss", "sqrtps", "sqrtsd", "cvtsi2ss", "cvttss2si", "shufps", "xorps", "andps"}
    x87 = sum(1 for m in mn if m.startswith("f") and m not in ("fs",))
    check("the Havok block 0x5f3fb0..0x755d54 is x87 code: over 20,000 x87 instructions, 59 fsqrt, no SSE move, arithmetic or square root; the only fldcw/fnstcw pair is a truncating float-to-int conversion (0x62936f)",
          x87 > 20000 and mn.count("fsqrt") == 59 and not (sse & set(mn)) and mn.count("fldcw") == 2 and mn.count("fnstcw") == 1, f"{x87} x87, {mn.count('fsqrt')} fsqrt")

# ---------------------------------------------------------------- D. rules and tests
check("every source file is covered by #![forbid(unsafe_code)] at the crate root and no 'unsafe' keyword is used", "#![forbid(unsafe_code)]" in SRC.get("lib.rs", "") and not re.search(r"\bunsafe\b(?! _code)", ALL.replace("forbid(unsafe_code)", "")))
STEP = "\n".join(v if k != "constraint.rs" else v[v.index("fn build_rows"):] for k, v in CORE.items())
check("no I/O, threads, clocks, env or hash maps in the core (in-file #[cfg(test)] modules excluded)", not re.search(r"std::(fs|net|thread|time|io|env|process)|\bHashMap\b|\bHashSet\b|println!|eprintln!", "\n".join(CORE.values())))
check("no trigonometry or transcendental function on the step path (setup only: sin_cos in math.rs Quat::from_axis_angle, sin/cos in ConeTwist::new)",
      not re.search(r"\.(sin|cos|tan|acos|asin|atan2?|powf|powi|exp|ln|log10|sinh|cosh|tanh)\(", STEP) and ALL.count("sin_cos") == 1 and "sin_cos" in SRC.get("math.rs", ""))
toml = open(CRATE + "/Cargo.toml").read() if os.path.exists(CRATE + "/Cargo.toml") else ""
check("Cargo.toml has no dependency", "[dependencies]" not in toml or not re.search(r"\[dependencies\]\s*\n\s*\w", toml))
TESTS_SRC = "".join(open(os.path.join(CRATE, "tests", p)).read() for p in sorted(os.listdir(CRATE + "/tests")) if p.endswith(".rs")) if os.path.isdir(CRATE + "/tests") else ""
tests = set(re.findall(r"fn (\w+)\(\)", ALL + TESTS_SRC))
need = ["free_fall", "sphere_rests_on_plane", "box_stack_is_stable", "restitution", "friction_slope", "filter_rejects", "group_filter_rule", "layer9_remap",
        "toi_policy", "raycast", "phantom", "carwheels", "constraint", "deactivation", "determinism", "broadphase", "material_mixing", "tunnelling"]
miss = [n for n in need if not any(n in t for t in tests)]
check("the analytic scenarios are present as tests: " + ", ".join(need), not miss, miss)
gjk = open(CRATE + "/src/gjk.rs").read()
check("EPA stops at EPA_MAX_FACES (1024) faces: an unclosed horizon on a degenerate hull multiplied them without end, World::step never returned (docs/44 section 6)",
      "const EPA_MAX_FACES: usize = 1024;" in gjk and "faces.len() > EPA_MAX_FACES" in gjk)
check("test rest_ticks_return steps a car at rest on airport_test_03 under a 300 s watchdog", "fn rest_ticks_return" in open(ROOT + "/ss/ss-sandbox/tests/ai.rs").read())
env = dict(os.environ, CARGO_BUILD_JOBS="2", CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", ROOT + "/ss/target"))
if os.path.isfile(CRATE + "/Cargo.toml"):
    r = subprocess.run(["nice", "cargo", "test", "-q", "-p", "ss-physics"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True, timeout=1500)
    check("cargo test -p ss-physics passes", r.returncode == 0, (r.stdout + r.stderr)[-300:].replace("\n", " | ") if r.returncode else f"{sum(int(n) for n in re.findall(r'(\d+) passed', r.stdout))} tests")
    r = subprocess.run(["nice", "cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-physics"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True, timeout=1500)
    check("cargo check --target wasm32-unknown-unknown -p ss-physics", r.returncode == 0, (r.stdout + r.stderr)[-300:] if r.returncode else "")
done()
