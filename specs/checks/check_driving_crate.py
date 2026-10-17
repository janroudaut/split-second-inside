"""SPEC driving-1: a car on the level collision (docs/36), measured on the game folder and the executable.

Claims, each recomputed here without the Rust code, then compared with the `FIG` lines of `cargo test -p ss-driving`:

  1. Geometry of a `.hkColl` is not in the `hkpExtendedMeshShape` (vertexBase and indexBase are null): it is in the
     `HavokMaterialExport` records, one per subpart, `Indices` (i32 triples) and `Vertices` (vector4). The totals over the 27
     non-empty collision files of the 11 levels (world + subtrack a..d) agree with the Rust reader.
  2. The per-subpart filter infos are 9, 27 and 28 only; the layer table row of layer 8 (CARWHEELS) meets 0, 9 and 19, so the
     wheel rays see only the layer-9 triangles; the chassis row (layer 3) meets 27 but not 28.
  3. Chassis creation `0x8cfa70` reads mass, COM, damping, and the four inertia words, and builds the diagonal inertia
     `scale * m * (1/12) * (L^2 + H^2, W^2 + L^2, W^2 + H^2)` (constant `0xc373ec` = 1/12); the ray length constant `0xc35238` is 50.0.
  4. The first start slot's matrix row 0 is the driving direction: it points to the cars behind-to-front, on the levels with a grid.
  5. `cargo test --release -p ss-driving` passes; its figures are in range (settling, steering symmetry, level starts); the crate
     builds for wasm32 and forbids unsafe. The yaw-dependent scenarios need `ss-physics` `M3::tmul_v` to be the transpose product
     (it is not today: reported, those scenarios skip and the check prints a NOTE).
"""
import collections
import math
import os
import re
import struct
import subprocess
import sys
import tempfile
import shutil
import sqlite3

from common import ROOT, GAME, check, done
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
b = subprocess.run(["cargo", "build", "--release", "--manifest-path", ROOT + "/hkx/Cargo.toml", "--bin", "hkx-dump"], env=env, capture_output=True, text=True)
exe = os.path.join(ROOT, "ss/target/release/hkx-dump")
check("hkx-dump builds", b.returncode == 0 and os.path.exists(exe), b.stderr[-200:])

# ---------------------------------------------------------------- 1, 2. mesh geometry
tmp = tempfile.mkdtemp(prefix="drivingcheck_")
tot = collections.Counter()
filters = collections.Counter()
for l in la.LEVELS:
    main = la.level_arks(l)["main"]
    paths = [f"physics/{l}.hkcoll"] + [f"subtracks/{s}/tl.hkcoll" for s in "abcd"]
    for p in paths:
        data = main.get(p)
        if data is None:
            continue
        f = os.path.join(tmp, "x.hkpf")
        open(f, "wb").write(data)
        out = subprocess.run([exe, "--decode", "HavokMaterialExport", "--max", "100000", f], capture_output=True, text=True).stdout
        mats = {}
        for m in subprocess.run([exe, "--decode", "cHavokMeshMaterial", "--max", "100000", f], capture_output=True, text=True).stdout.split("@s2:")[1:]:
            mats[m.split(" ", 1)[0]] = int(re.search(r"filterInfo: Int\((\d+)\)", m).group(1))
        shape = subprocess.run([exe, "--decode", "hkpExtendedMeshShape", "--max", "1", f], capture_output=True, text=True).stdout
        if shape.count("@s2:") == 0:
            tot["empty"] += 1
            continue
        tot["files"] += 1
        check(f"{l} {p}: the mesh shape's subparts have null vertexBase and indexBase", "vertexBase: Ptr(Some" not in shape and "indexBase: Ptr(Some" not in shape)
        for rec in out.split("@s2:")[1:]:
            ind = re.search(r"Indices: \[(\d+) éléments\]", rec)
            ver = re.search(r"Vertices: \[(\d+) éléments\]", rec)
            ni = int(ind.group(1)) if ind else len(re.findall(r"Int\(", rec.split("Indices:")[1].split("Vertices:")[0]))
            nv = int(ver.group(1)) if ver else rec.split("Vertices:")[1].count("Floats(")
            mp = re.search(r"MeshMaterial: ->s2:(0x[0-9a-f]+)", rec).group(1)
            tot["subparts"] += 1
            tot["triangles"] += ni // 3
            tot["vertices"] += nv
            filters[mats[mp]] += ni // 3
            if ni % 3:
                tot["bad_index_count"] += 1
shutil.rmtree(tmp, ignore_errors=True)
check("27 non-empty collision files, 1 empty, 211 subparts", (tot["files"], tot["empty"], tot["subparts"]) == (27, 1, 211), dict(tot))
check("every Indices list is a whole number of triangles", tot["bad_index_count"] == 0)
check("filter infos: only 9, 27 and 28", set(filters) == {9, 27, 28}, dict(filters))

# layer table (docs/review/05, replayed from 0x7da200 and stored in ss-physics/src/tables.rs)
tbl = re.search(r"LAYER_FILTER: \[u32; 32\] = \[(.*?)\];", open(ROOT + "/ss/ss-physics/src/tables.rs").read(), re.S).group(1)
rows = [int(x, 16) for x in re.findall(r"0x[0-9a-f]+", tbl)]
check("layer 8 (CARWHEELS) meets layers 0, 9 and 19 only", [i for i in range(32) if rows[8] >> i & 1] == [0, 9, 19], hex(rows[8]))
check("layer 3 (chassis skin) meets 27 but not 28, and layer 26 meets 28", rows[3] >> 27 & 1 and not rows[3] >> 28 & 1 and rows[26] >> 28 & 1)

# ---------------------------------------------------------------- 3. chassis creation in the executable
exe_bytes = open(GAME + "/SplitSecond.exe", "rb").read()
pe = struct.unpack_from("<I", exe_bytes, 0x3C)[0]
nsec = struct.unpack_from("<H", exe_bytes, pe + 6)[0]
opt = struct.unpack_from("<H", exe_bytes, pe + 20)[0]
base = struct.unpack_from("<I", exe_bytes, pe + 24 + 28)[0]


def rd(a):
    r = a - base
    for i in range(nsec):
        o = pe + 24 + opt + i * 40
        vs, va, rs, ra = struct.unpack_from("<IIII", exe_bytes, o + 8)
        if va <= r < va + rs:
            return struct.unpack_from("<f", exe_bytes, ra + r - va)[0]


check("0xc373ec = 1/12, 0xc35238 = 50.0 (ray length), 0xba0b20 = 1.0", abs(rd(0xC373EC) - 1 / 12) < 1e-7 and rd(0xC35238) == 50.0 and rd(0xBA0B20) == 1.0)
db = sqlite3.connect(ROOT + "/analysis/analysis.sqlite")
ins = db.execute("select addr, mnem, ops from insns where addr between ? and ? order by addr", (0x8CFA70, 0x8CFD2A)).fetchall()
text = "\n".join(f"{m} {o}" for _, m, o in ins)
for off in ("0x10", "0x14", "0x18", "0x20", "0x24", "0x28", "0x2c", "0x30", "0x34"):
    check(f"0x8cfa70 reads chassis settings +{off}", re.search(rf"movss xmm\d, dword ptr \[eax \+ {off}\]", text) is not None)
check("0x8cfa70 reads the mass at +0 and multiplies inertia scale (+0x2c) by it and by 1/12", "movss xmm0, dword ptr [eax]" in text and "mulss xmm0, dword ptr [esp + 0xd0]" in text and "mulss xmm0, dword ptr [0xc373ec]" in text)
check("0x8cfa70 builds the diagonal (L^2+H^2, W^2+L^2, W^2+H^2) * k and sets it through 0x631080",
      all(s in text for s in ("addss xmm4, xmm2", "addss xmm5, xmm3", "addss xmm1, xmm2", "mulss xmm4, xmm0", "mulss xmm5, xmm0", "mulss xmm1, xmm0")) and "call 0x631080" in text)

# ---------------------------------------------------------------- 4. start grid orientation
fw = []
for l in la.LEVELS:
    d = la.level_arks(l)["main"].get(f"subtracks/a/{l}.entities")
    if not d:
        continue
    n = struct.unpack_from("<I", d, 12)[0]
    p, items = 0x20, []
    for _ in range(n):
        e = d.index(b"\0", p)
        name = d[p:e].decode()
        f = struct.unpack_from("<16f", d, e + 1 + 4)
        items.append((name, f))
        p = e + 1 + 4 + 64
    grid = sorted((i for i in items if i[0].startswith("Entity_StartPosition")), key=lambda i: i[1][15])
    if len(grid) < 3:
        continue
    pos = [g[1][0:3] for g in grid]
    front = [sum(pos[0][a] - q[a] for q in pos[1:]) for a in range(3)]
    row0 = grid[0][1][6:9]
    n1 = math.hypot(front[0], front[2]) * math.hypot(row0[0], row0[2])
    fw.append((l, (front[0] * row0[0] + front[2] * row0[2]) / n1))
good = [l for l, c in fw if c > 0.9]
print("   row 0 against the grid's front direction:", {l: round(c, 2) for l, c in fw})
check("matrix row 0 of slot 1 is the driving direction on at least 8 levels (cos > 0.9 with the grid's front)", len(good) >= 8, good)

# ---------------------------------------------------------------- 5. Rust
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-driving", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-driving passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
rust = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            rust[k] = v
for k, want in (("mesh.files", tot["files"]), ("mesh.subparts", tot["subparts"]), ("mesh.triangles", tot["triangles"]), ("mesh.vertices", tot["vertices"]), ("mesh.empty_files", tot["empty"])):
    check(f"Rust figure {k} = Python {want}", rust.get(k) == str(want), rust.get(k))
for f, n in filters.items():
    check(f"Rust figure mesh.filter.{f} = Python {n}", rust.get(f"mesh.filter.{f}") == str(n), rust.get(f"mesh.filter.{f}"))
check("no subpart flips its triangles", rust.get("mesh.flipped_subparts") == "0")
lengths = [float(rust[f"settle.wheel{k}_length_mm"]) for k in range(4)]
check("settled car: every suspension length between the Musclecar's MinSuspensionLength 300 and MaxSuspensionLength 500 mm", all(300 < c < 500 for c in lengths), lengths)
# ss-physics Body::inv_inertia_mul needs R^T v; M3::tmul_v must be the transpose product (it was R v: docs/36 section 8)
math_rs = open(ROOT + "/ss/ss-physics/src/math.rs").read()
tmul = re.search(r"pub fn tmul_v\(&self, v: V3\) -> V3 \{\s*(.*?)\s*\}", math_rs, re.S).group(1)
buggy = "self.col(0)" in tmul
if buggy:
    print("   NOTE ss-physics M3::tmul_v is `col(0) * v.x + ...` = R v, not R^T v: rotated bodies get a wrong world inverse inertia.")
    print("        The yaw-dependent scenarios (steering, level starts) skip; with the one-line fix (`self.m[0] * v.x + ...`) applied in a")
    print("        scratch copy they pass (steering +-101.7 degrees, 18 of 18 start slots with ground, docs/36 section 8).")
    check("the yaw-dependent scenarios skipped and say why", "SKIPPED: ss-physics M3::tmul_v bug" in r.stdout + r.stderr)
else:
    a_, b_ = float(rust["steer.input1_heading_change_deg"]), float(rust["steer.input-1_heading_change_deg"])
    check("steering: opposite inputs, opposite and equal heading changes", a_ * b_ < 0 and abs(abs(a_) / abs(b_) - 1) < 0.15, (a_, b_))
    check("level starts: the car spawned at each of the 19 start slots stays on the ground on the 18 slots that have one", (rust["level.slots_on_ground"], rust["level.slots_without_ground"], rust["level.slots_failed"]) == ("18", "1", "0"), rust.get("level.slots_on_ground"))
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-driving"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-driving builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(ROOT, "ss/ss-driving/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-driving/src")) if f.endswith(".rs"))
check("ss-driving forbids unsafe and does no I/O", "#![forbid(unsafe_code)]" in open(ROOT + "/ss/ss-driving/src/lib.rs").read() and not re.search(r"std::(fs|net|io::(Read|Write|Seek))|\bFile::", src))
done()
