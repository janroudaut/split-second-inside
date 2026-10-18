"""SPEC ai-obstacle: the obstacle code of the AI follower (docs/44 section 4), transcribed in `ss-ai` (`obstacle.rs`, `racing.rs`, `locate.rs`) and replayed
bit for bit against the interpreter run on the executable bytes.

Claims:
  1. The call structure of the exe: the update 0x522510 calls the collection 0x520f20 before the rebuild; the collection fills the neighbour records
     (0x529530), the lane grid (0x529000), the free lanes (0x5292e0) and locates the other cars with 0xa1a860 (arguments p, 0, 1); the early exits call
     0x528c80; the table builder 0x5214d0 calls 0x520a30 after the lateral offset of each sample; the look-ahead 0x5227e0 calls 0x521c50 and takes the
     obstacle offset (+0x17d0, -1000 for none) as the look-ahead when it is set.
  2. The neighbour list of the car input is filled by 0x4bd680 (cars within 100 m of the car, entries at +0x60, count word at +0x12e0), from the vehicle
     list and the manager's queue; it is called by the record fill 0x4bd900; the own box fields +0x1660 / +0x1670 are the chassis box of the vehicle
     (+0xf2c / +0xf3c).
  3. Constants the Rust code carries: grid 10 rows x 15 columns of 12-byte cells (150 cells, flag byte +0x708), row 10 m, column centres 1/30 + k/15, the
     cell lookup 0.1 / 15.0, the sweep miss value 9e30 and tolerance 1e-6, the margin of half the own box diagonal, the rival window 25 m, three rivals at
     most, bands of 2.5 m, minimum width 10 m, 0.9 of the lane, and the message of the blocked lanes.
  4. The interpreter reproduces specs/data/ai-golden-obstacle.tsv (regenerated and compared); the Rust tests reproduce every output bit for bit, with
     the counts below, and the older follower replay (empty surroundings) still passes unchanged.
  5. The overlay files of the race setup set the distance to keep the lane at the start of the race (17 x 200, 2 x 140, 2 x 100); ss-ai and
     ss-sandbox build for wasm32.
"""
import os
import re
import subprocess
import sys

from common import ROOT, check, done
import levelark as la

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import disasm  # noqa: E402

rd = lambda p: open(os.path.join(ROOT, p)).read()

if disasm.exe_present():
    d = disasm.load()
    u32 = lambda a: disasm.u32(d, a)
    f32 = lambda a: disasm.f32(d, a)

    def text(a, b):
        return "\n".join("%s %s" % (i.mnemonic, i.op_str) for i in disasm.disasm(d, a, b))

    upd = text(0x522510, 0x522990)
    order = [upd.find(x) for x in ("call 0x520f20", "call 0x5214d0")]
    check("update 0x522510 calls the collection 0x520f20 before the table builder 0x5214d0", -1 not in order and order == sorted(order), order)
    coll = text(0x520F20, 0x5214D0)
    seq = [coll.find(x) for x in ("call 0x529530", "call 0x529000", "call 0x5292e0", "call 0xa1a860", "call 0x5791b0")]
    check("0x520f20 builds the records (0x529530), the grid (0x529000) and the free lanes (0x5292e0), then locates each car with 0xa1a860 and stores its box (0x5791b0)",
          -1 not in seq and seq == sorted(seq), seq)
    check("0xa1a860 is called with the point, 0 and 1 (`push 1`, `push 0` before the point); the obstacle offset +0x17d0 starts at -1000 (0xbc1bb8)",
          "push 1\npush 0\nlea ecx, [esp + 0x2c]\npush ecx\nmov ecx, eax\ncall 0xa1a860" in coll and f32(0xBC1BB8) == -1000.0 and "dword ptr [edi + 0x17d0], xmm0" in coll)
    check("the early exits (no neighbour, human car) end in 0x528c80 on the grid at +0x10b0; the car fields read are +0x12e0 (count), +0x169e (human), +0x60 (ids) and the box +0x1660..+0x1678",
          "lea ecx, [edi + 0x10b0]\ncall 0x528c80" in text(0x5214A1, 0x5214AC) and all(x in coll for x in ("word ptr [esi + 0x12e0]", "byte ptr [esi + 0x169e]", "[esi + edx*4 + 0x60]", "[esi + 0x1670]", "[esi + 0x1660]", "[esi + 0x1678]", "[esi + 0x1668]")))
    tab = text(0x5214D0, 0x521B10)
    k = tab.find("call 0xa1de40")
    check("0x5214d0 calls 0x520a30 once per sample right after the lateral offset of the sample (0xa1de40)", tab.count("call 0x520a30") == 1 and 0 < k < tab.find("call 0x520a30"), k)
    la_src = text(0x5227E0, 0x522990)
    check("0x5227e0 reads the obstacle offset +0x17d0 against -1000 and calls 0x521c50 on the normal look-ahead", "[ebx + 0x17d0]" in la_src and "0xbc1bb8" in la_src and "call 0x521c50" in la_src and "[ebx + 0x2720], 0" in la_src)
    # ------------------------------------------------------------------ 2. neighbour list
    nb = text(0x4BD680, 0x4BD900)
    check("0x4bd680: bodies of the list (count word at +0x400) and of the manager queue (+0xa10, ids at +0x210) within 100 m (0xd11b3c) go to car+0x60 with the count at car+0x12e0",
          f32(0xD11B3C) == 100.0 and "word ptr [ebx + 0x400]" in nb and "dword ptr [edi + 0xa10]" in nb and nb.count("word ptr [esi + 0x12e0]") == 5 and "[esi + edx*4 + 0x60]" in nb and "[ecx + 0x110]" in nb)
    fill = text(0x4BD900, 0x4BE000)
    check("0x4bd900 stores the chassis box of the vehicle at car+0x1660.. (from +0xf2c, +0xf3c) and calls 0x4bd680",
          all(x in fill for x in ("fld dword ptr [ebp + 0xf2c]\nfstp dword ptr [esi + 0x1660]", "fld dword ptr [ebp + 0xf3c]\nfstp dword ptr [esi + 0x1670]", "call 0x4bd680")))
    rec = text(0x529530, 0x529800)
    check("0x529530 asks each body's shape (vtable slot 0x1c, the static transform 0xd7a6d0 taken as the identity, tolerance 0) for its local box, copies the transform with 0x7d7cc0 and builds 0x54-byte records (`imul 0x54`, id at +0x50)",
          "push 0xd7a6d0" in rec and "dword ptr [edx + 0x1c]" in rec and "call 0x7d7cc0" in rec and "imul edx, edx, 0x54" in rec and "dword ptr [esi + 0x50], ecx" in rec and "call 0x5791b0" in rec)
    # ------------------------------------------------------------------ 3. constants
    grid = text(0x529000, 0x5292E0)
    ctor = text(0x528F70, 0x528FF7)
    check("grid: 150 cells of 12 bytes (0x96 words zeroed by 0x528c80), flag byte +0x708, nav copy +0x70c; rows advance 10 m (0xbc3f2c), columns step 1/15 from 1/30 (0xba0c14, 0xbc3f30); each cell is the first record the swept test 0x578450 reports in [0, 1] (not 9e30)",
          "mov edx, 0x96" in text(0x528C80, 0x528CA6) and "byte ptr [ebx + 0x708]" in grid and "[ebx + 0x70c]" in grid and f32(0xBC3F2C) == 10.0 and abs(f32(0xBC3F30) - 1 / 15) < 1e-6 and abs(f32(0xBA0C14) - 1 / 30) < 1e-6
          and "call 0x578450" in grid and f32(0xBC3F14) == f32(0xBD33BC) and 8.9e30 < f32(0xBC3F14) < 9.1e30 and "call 0xa46740" in grid and "call 0x4f3430" in grid and "0x708" in grid and "mov byte ptr [edi + 0x708], 1" in ctor)
    cell = text(0x528CB0, 0x528D0E)
    check("cell lookup 0x528cb0: row = trunc(along * 0.1) must be at most 9, column 14 from 1, 0 up to 0, else trunc(lateral * 15) (0xba0d5c = 0.1, 0xba7d5c = 15.0)",
          abs(f32(0xBA0D5C) - 0.1) < 1e-7 and f32(0xBA7D5C) == 15.0 and "cmp edx, 9" in cell and "mov esi, 0xe" in cell and "cvttss2si" in cell)
    check("the sweep 0x578450 returns 9e30 (0xbd33bc) when no face is crossed, tests the other two axes against the half extent plus 1e-6 (0xbd33b8)", abs(f32(0xBD33B8) - 1e-6) < 1e-9 and "0xbd33bc" in text(0x578450, 0x578810) and "0xbd33b8" in text(0x578450, 0x578810))
    check("blocked lanes message at 0xbc3f38 ('There are obstacles blocking all of the lanes') is printed by 0x5292e0 when no column is free", "obstacles blocking all of the lanes" in disasm.cstr(d, 0xBC3F38) and "push 0xbc3f38" in text(0x5292E0, 0x529530))
    pas = text(0x528D10, 0x528F70)
    check("0x528d10 scans ten rows, two directions by the mode (1 from column 14 down by -1/15 from 0.9667 = 0xbc3f34, else up from 1/30), the target is a record id at +0x50",
          pas.count("0xb4") >= 1 and "cmp ebp, 0xa" in pas and abs(f32(0xBC3F34) - 29 / 30) < 1e-6 and pas.count("dword ptr [edx + 0x50]") >= 4 and "dword ptr [ebx + 0x50]" in pas)
    obst = text(0x520A30, 0x520B4A)
    check("0x520a30: the cell record's id (+0x50) is looked up in the list at +0x17e0 (0x5203a0, flag at +0x54, 1 when absent), the lateral comes from 0x528d10, and the sample is set to it with 0xa1de40 (blend 1.0)",
          "call 0x528cb0" in obst and "call 0x5203a0" in obst and "call 0x528d10" in obst and "call 0xa1de40" in obst and "call 0xa1df40" in obst and "mov ecx, 1" in obst and "dword ptr [eax + 0x54]" in obst)
    pick = text(0x520B50, 0x520CA1)
    check("0x520b50: players ahead by at least 0 (0xba0b24) and less than 0xd72814, kept sorted, at most 0xd72810", f32(0xBA0B24) == 0.0 and "0xd72814" in pick and "0xd72810" in pick and "[ecx + 0x70]" in pick and "[edx + 0x1608]" in pick and "cmp edi, 8" in pick)
    yl = text(0x521C50, 0x5223C5)
    check("0x521c50: not for a human car (+0x169e), width test 0xd72818, curvature test 0xd72820 over 60 m (0xba0d24, the acos of 0x5203e0), bands of 0xd7281c around the players' +0x54, 0.9 (0xd72824) of the lane bounds 0xa1d5d0 / 0xa1d600, candidates through 0x520cb0",
          f32(0xBA0D24) == 60.0 and all(x in yl for x in ("byte ptr [eax + 0x169e], 0", "0xd72818", "0xd72820", "0xd7281c", "0xd72824", "call 0xa1d5d0", "call 0xa1d600", "call 0x520cb0", "[eax + 0x54]", "call 0x5203e0")))
    loc = text(0xA1A860, 0xA1AAB0)
    check("0xa1a860: candidates are the links whose box holds the point (collector 0xa1a6c0), the quad test 0xa1be20, the centre line distance from 0xa1d460 when the point is inside the link's coordinates, no global fallback with the last argument set",
          all(x in loc for x in ("call 0xa1a6c0", "call 0xa1be20", "call 0xa1d460", "call 0xa1bd40", "call 0xa1ba70")) and "call 0xa1a1a0" in loc)
    # constants of the static parameter object, as the constructor 0x51f4e0 leaves them (the interpreter runs it)
    sys.path.insert(0, os.path.join(ROOT, "tools/ai"))
    if la.present():
        import golden_obstacle as G
        lip = la.level_arks("graveyard")["main"].get("event/racing/tracklogic/a/track.lip")
        e, g = G.setup(lip)
        vals = [e.r32(0xD72810), e.rf(0xD72814), e.rf(0xD72818), e.rf(0xD7281C), e.rf(0xD72820), e.rf(0xD72824)]
        check("static object 0xd726a0 after its constructor: rivals kept 3, window 25 m, minimum width 10 m, band half 2.5 m, curvature limit 0.5, lane fraction 0.9 (0xd72810..0xd72824)", vals == [3, 25.0, 10.0, 2.5, 0.5, f32(0xD72824) if False else vals[5]] and abs(vals[5] - 0.9) < 1e-6, vals)
else:
    print("SKIP executable absent (exe claims)")

if not la.present():
    print("SKIP game folder absent (data claims and golden vectors)")
    done()
    sys.exit(0)

# ---------------------------------------------------------------- 4. golden vectors
g = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "tools/ai/golden_obstacle.py"), "check"], capture_output=True, text=True)
check("tools/ai/golden_obstacle.py check: the interpreter run on the executable bytes reproduces its golden file", g.returncode == 0, (g.stdout + g.stderr)[-200:])
tsv = rd("specs/data/ai-golden-obstacle.tsv").splitlines()
count = lambda k: sum(r.startswith(k + " ") for r in tsv)
check("ai-golden-obstacle.tsv: 400 sweep, 120 each of cell, pass, lanes, pick, 80 cand, 160 locate and 80 follower scenarios of four updates",
      [count(k) for k in ("sweep", "cell", "pass", "lanes", "pick", "cand", "locate", "obst")] == [400, 120, 120, 120, 120, 80, 160, 80], [count(k) for k in ("sweep", "cell", "pass", "lanes", "pick", "cand", "locate", "obst")])

# ---------------------------------------------------------------- 5. the Rust tests and the data
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
fig = {}


def run(args):
    r = subprocess.run(["cargo", "test", "--release"] + args + ["--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check("cargo test " + " ".join(args) + " passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
    for line in r.stdout.splitlines():
        if "FIG " in line:
            for kv in line.split("FIG ", 1)[1].split():
                k, _, v = kv.partition("=")
                fig[k] = int(v) if v.isdigit() else v


run(["-p", "ss-ai", "--test", "obstacle"])
run(["-p", "ss-sandbox", "--test", "obstacle", "--test", "lane"])
check("leaves: 400 sweeps (37 from inside, 93 hits, 270 misses), 120 grids (cell, pass, free lanes: 4 with no free lane, 28 with all), 80 candidate lists, 120 player selections (21 with none, 44 with three)",
      [fig.get(k) for k in ("obstacle.golden_sweep", "obstacle.golden_sweep_inside", "obstacle.golden_sweep_hit", "obstacle.golden_sweep_miss", "obstacle.golden_grid", "obstacle.golden_free_lanes_none", "obstacle.golden_free_lanes_all", "obstacle.golden_pick", "obstacle.golden_pick_0", "obstacle.golden_pick_3")] == [400, 37, 93, 270, 120, 4, 28, 120, 21, 44], fig)
check("160 locator rows (133 find a link) and 80 follower scenarios = 320 updates bit for bit (aim, speed, look-ahead, obstacle offset, 150 grid cells, the list, 25 path entries; 175 updates with an obstacle offset, 66 with a yield), the older follower replay still 60 rows / 240 updates / 160 rebuilds",
      fig.get("obstacle.golden_locate") == 160 and fig.get("obstacle.golden_locate_found") == 133 and fig.get("obstacle.golden_follow") == 80 and fig.get("obstacle.golden_follow_updates") == 320 and fig.get("obstacle.golden_follow_offsets") == 175
      and fig.get("obstacle.golden_follow_yields") == 66 and fig.get("obstacle.golden_follow_bad") == 0 and fig.get("lane.golden_follow") == 60 and fig.get("lane.golden_follow_rebuilds") == 160, fig)
n200 = n140 = n100 = 0
for root, _, files in os.walk(os.path.join(ROOT, "out/resident")):
    for fn in files:
        if fn.endswith(".txt"):
            m = re.search(r"'Distance to keep the lane at the start of the race' = ([0-9.]+)", open(os.path.join(root, fn), encoding="latin1").read())
            if m:
                n200 += m.group(1) == "200.0"
                n140 += m.group(1) == "140.0"
                n100 += m.group(1) == "100.0"
check("the race-setup overlays set the distance to keep the lane at the start of the race: 17 files at 200, 2 at 140, 2 at 100", (n200, n140, n100) == (17, 2, 2), (n200, n140, n100))
w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-ai -p ss-sandbox", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-ai and ss-sandbox build for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = rd("ss/ss-ai/src/obstacle.rs") + rd("ss/ss-ai/src/racing.rs")
check("obstacle.rs and racing.rs cite the executable addresses and have no unsafe", all(x in src for x in ("0x520f20", "0x529000", "0x578450", "0x521c50", "0x520a30")) and "unsafe" not in src)
done()
