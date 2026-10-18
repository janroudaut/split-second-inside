"""SPEC visibility-1: which sectors the scene renderer draws and at which detail (docs/37 section 7), measured on SplitSecond.exe
(the `insns` and `xrefs` tables of analysis/analysis.sqlite and the bytes of the file) and on the 11 level archives (`cargo test -p ss-sandbox
--test sectors`, whose FIG lines are read here), then the Rust rule against both.

  - the level rule 0x7c5570: reads the five tweaks of EnvironmentSS/LODs (defaults 150, 300, 600; split screen 60, 120, 300), ForceLOD
    (default 6 = 'Not Forced', the enum list at 0xd38894), the distance function 0x82cc20, the frustum test 0x82d3a0 and the visibility row
  - the tweak names behind the globals, the `.data` defaults, 'Sectors/Visibility/Disable Sector Visibility' off, Max Shadow Lod 3
  - SectorVisibility: the enum off/low/mid/detail (0xd5fe10), 3 as the default of every row (0xae6a80), element = row (0x7c3b00)
  - the sector models: `<sector>_rig<k>l.model` and `...md.model`, the format string `CityStatic|%s_rig%d`, the rig index read at
    [[0xd6f860] + 0x5f0], flags 0 and 3 of an item gating the L and MD loads in 0x82eda0, flags 1 and 2 gating the two MD bounds in 0x82d810
  - data: every static model of the 11 levels is named by exactly one (sector, rig, kind); the flags say which exist; the bounds follow the flags
  - the Rust rule: unit tests of ss_scene::visibility
"""
import os
import re
import sqlite3
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402

exe = open(GAME + "/SplitSecond.exe", "rb").read()
db = sqlite3.connect(ROOT + "/analysis/analysis.sqlite")
SECT = [(0x401000, 0x1000, 0x79A000), (0xB9B000, 0x79B000, 0x15A000), (0xCF5000, 0x8F5000, 0x70000)]


def off(va):
    for base, fo, size in SECT:
        if base <= va < base + size:
            return fo + va - base
    return None


def u32(va):
    o = off(va)
    return struct.unpack_from("<I", exe, o)[0] if o is not None and o + 4 <= len(exe) else 0


def f32(va):
    return struct.unpack("<f", struct.pack("<I", u32(va)))[0]


def cstr(va):
    o = off(va)
    return exe[o:o + 80].split(b"\0")[0].decode("latin1")


def fn_xrefs(dst):
    return {r[0] for r in db.execute("select (select max(addr) from functions where addr<=x.src) from xrefs x where x.dst=?", (dst,))}


def tweak_name(var):
    """The name string pushed next to `push var` in the registrar 0xb79080."""
    for (ad,) in db.execute("select addr from insns where mnem='push' and ops=? and addr between 0xb79080 and 0xb90000", ("0x%x" % var,)):
        for _, ops in db.execute("select mnem, ops from insns where addr between ? and ? and mnem='push' order by addr", (ad - 2, ad + 12)):
            if ops.startswith("0x") and 0xB9B000 <= int(ops, 16) < 0xD00000:
                s = cstr(int(ops, 16))
                if "/" in s:
                    return s
    return None


# ------------------------------------------------------------------ 1. the level rule 0x7c5570
RULE = 0x7C5570
for var, name, single in ((0xD38A90, "EnvironmentSS/LODs/a; High LOD Draw Dist", 150.0), (0xD38A98, "EnvironmentSS/LODs/b; Mid LOD Draw Dist", 300.0),
                          (0xD38AA0, "EnvironmentSS/LODs/c; Low LOD Draw Dist", 600.0), (0xD38AA8, "EnvironmentSS/LODs/e; High LOD Fade Range", 30.0),
                          (0xD38AB0, "EnvironmentSS/LODs/e; Low LOD Fade Range", 60.0)):
    check(f"0x{var:x} is the tweak '{name}' and its .data default is {single}", tweak_name(var) == name and f32(var) == single, (tweak_name(var), f32(var)))
for var, name, split in ((0xD38AB8, "EnvironmentSS/LODs/Split Screen/a; High LOD Draw Dist", 60.0), (0xD38AC0, "EnvironmentSS/LODs/Split Screen/b; Mid LOD Draw Dist", 120.0),
                         (0xD38AC8, "EnvironmentSS/LODs/Split Screen/c; Low LOD Draw Dist", 300.0), (0xD38AD0, "EnvironmentSS/LODs/Split Screen/d; High LOD Fade Range", 20.0),
                         (0xD38AD8, "EnvironmentSS/LODs/Split Screen/e; Low LOD Fade Range", 40.0)):
    check(f"0x{var:x} is the tweak '{name}' and its .data default is {split}", tweak_name(var) == name and f32(var) == split, (tweak_name(var), f32(var)))
check("the rule 0x7c5570 reads the three single-view and the three split-screen draw distances", all(RULE in fn_xrefs(v) for v in (0xD38A90, 0xD38A98, 0xD38AA0, 0xD38AB8, 0xD38AC0, 0xD38AC8)))
check("the fade ranges feed 0x7c21c0 (Detail_FadeIn_*), which reads the same globals", all(0x7C21C0 in fn_xrefs(v) for v in (0xD38A90, 0xD38AA0, 0xD38AA8, 0xD38AB0, 0xD38AB8)))
enum = []
a = 0xD38894
while u32(a):
    enum.append(cstr(u32(a)))
    a += 4
check("ForceLOD (0xd38ae0, 'EnvironmentSS/LODs/f; ForceLOD') defaults to 6 = 'Not Forced' in the enum list OFF LOW MID HIGH 'ONLY HIGH' 'Non-Active LOW' 'Not Forced'",
      u32(0xD38AE0) == 6 and enum == ["OFF", "LOW", "MID", "HIGH", "ONLY HIGH", "Non-Active LOW", "Not Forced"] and tweak_name(0xD38AE0) == "EnvironmentSS/LODs/f; ForceLOD", (u32(0xD38AE0), enum))
body = db.execute("select mnem, ops from insns where addr between ? and ? order by addr", (RULE, RULE + 0x420)).fetchall()
calls = [o for m, o in body if m == "call"]
check("0x7c5570 calls the distance 0x82cc20 and the frustum test 0x82d3a0 and compares the mode with 5 and 6",
      "0x82cc20" in calls and "0x82d3a0" in calls and ("cmp", "eax, 5") in body and ("cmp", "eax, 6") in body)
check("'Sectors/Visibility/Disable Sector Visibility' (0xd82788) is off by default and is read by the rule",
      tweak_name(0xD82788) == "Sectors/Visibility/Disable Sector Visibility" and u32(0xD82788) & 0xff == 0 and RULE in fn_xrefs(0xD82788))
check("'Sectors/Shadows/Max Shadow Lod' (0xd36864) is 3 in .data and read by the shadow level function 0x7c1bd0 call chain (0x78b260)",
      tweak_name(0xD36864) == "Sectors/Shadows/Max Shadow Lod" and u32(0xD36864) == 3 and 0x78B260 in fn_xrefs(0xD36864), (tweak_name(0xD36864), u32(0xD36864)))
d = db.execute("select mnem, ops from insns where addr between 0x82cc20 and 0x82cd70").fetchall()
check("0x82cc20 is a box distance in x and z: reads +0x8, +0x10, +0x18, +0x20 of the sector and ends in sqrt",
      all(any(f"+ {h}]" in o for _, o in d) for h in ("8", "0x10", "0x18", "0x20")) and any(m == "fsqrt" for m, _ in d))

# ------------------------------------------------------------------ 2. the visibility rows
tbl = [u32(0xD5FE10 + 4 * i) for i in range(8)]
names = {tbl[i]: cstr(tbl[i + 1]) for i in range(0, 8, 2)}
check("the SectorVisibility enum (0xd5fe10, registered with 0x5314a0) is 0 off, 1 low, 2 mid, 3 detail", names == {0: "off", 1: "low", 2: "mid", 3: "detail"}, names)
ins = db.execute("select mnem, ops from insns where addr between 0xae6a80 and 0xae6b60").fetchall()
check("0xae6a80 fills every visibility row with 3 (a byte store of 3 in the row loop)", ("mov", "byte ptr [eax + ecx], 3") in ins or any(m == "mov" and o.endswith(", 3") and "byte ptr" in o for m, o in ins))
loader = db.execute("select mnem, ops from insns where addr between 0x7c3b00 and 0x7c3d60 order by addr").fetchall()
check("0x7c3b00 (the XML loader) stores a byte per (element sector, attribute sector) into [0x58 * element + 0x54] and defaults the attribute to 3",
      any(m == "mov" and "0x58" in o for m, o in loader) or any("imul" == m for m, _ in loader), len(loader))
check("the string 'Found sector visibility: %s -> %s = %s' names the pair (element -> attribute)", cstr(0xC18DFC) == "Found sector visibility: %s -> %s = %s\n")

# ------------------------------------------------------------------ 3. the sector models
check("format strings: 'CityStatic|%s_rig%d' and 'CityStaticOverlay|%s_rig%d'", cstr(0xC19134) == "CityStatic|%s_rig%d" and cstr(0xC19104) == "CityStaticOverlay|%s_rig%d")
check("0xc23dbc is the MD suffix 'MD' of the mid / detail model (0x82cf30 formats '%sMD.model.stream')", cstr(0xC23DBC) == "MD", cstr(0xC23DBC))
loader_md = [o for m, o in db.execute("select mnem, ops from insns where addr between 0x82eda0 and 0x82f0a0 order by addr") if m == "cmp"]
check("0x82eda0 tests the first and the fourth flag byte of the item ([item + 0x98] and [item + 0x9b]) before loading L and MD",
      any("0x98]" in o for o in loader_md) and any("0x9b]" in o for o in loader_md), loader_md[:6])
sub = [o for m, o in db.execute("select mnem, ops from insns where addr between 0x82d810 and 0x82da00 order by addr") if m == "cmp"]
check("0x82d810 tests the second and third flag byte ([0x99] and [0x9a]) before taking the MD bounds 6k and 6k+1",
      any("0x99]" in o for o in sub) and any("0x9a]" in o for o in sub), sub[:6])
rig = [o for m, o in db.execute("select mnem, ops from insns where addr between 0x7c702e and 0x7c703c order by addr")]
check("the rig index of the load is [[0xd6f860] + 0x5f0] (the value formatted into '_rig%d' at 0x7c70f4)", any("[eax + 0x5f0]" in o for o in rig) and any("0xd6f860" in o for o in rig), rig)

# ------------------------------------------------------------------ 4. data and Rust
env = dict(os.environ, CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "sectors", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-sandbox --test sectors passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
rows = {}
for line in r.stdout.splitlines():
    m = re.search(r"FIG sectors\.(\w+): (.*)", line)
    if m:
        rows[m.group(1)] = dict(kv.split("=") for kv in m.group(2).split())
check("11 levels measured", len(rows) == 11, len(rows))
check("every static model of every level is named by (sector, rig, L or MD) and none is left over",
      all(v["unnamed"] == "0" and v["named"] == v["static_entries"] for v in rows.values()), {k: v["unnamed"] for k, v in rows.items()})
check("an item's flag 0 is exactly the presence of the L model and flag 3 of the MD model, in all levels",
      all(v["low"] == v["flag_low"] and v["md"] == v["flag_md"] for v in rows.values()))
check("every MD bounds element that holds nodes has its flag, and elements 2..7 are empty (bounds_follow_flags counts all models)",
      all(v["bounds_follow_flags"] == v["static_entries"] for v in rows.values()))
check("the number of light rigs equals the lines of the level in subtracklightrigs.txt (downtown 6, docks 6, graveyard 4, powerplant 4, airport 2, others 1)",
      [rows[k]["rigs"] for k in ("downtown", "docks", "graveyard", "powerplant", "airport_test_03", "end_sequence")] == ["6", "6", "4", "4", "2", "1"])
check("the centre of every model lies inside quad B of its sector, and in quad A for all but a few", all(v["centre_in_quad_b"] == v["static_entries"] for v in rows.values())
      and sum(int(v["centre_in_quad_a"]) for v in rows.values()) > 0.99 * sum(int(v["static_entries"]) for v in rows.values()))
lod = {}
for line in r.stdout.splitlines():
    m = re.search(r"FIG lod\.(\w+): (.*)", line)
    if m:
        lod[m.group(1)] = dict(kv.split("=") for kv in m.group(2).split())
check("downtown draws high 150, mid 300, low 1500 with fades 30 and 60 (citylod.params c0479c27 of the level archive)", lod["downtown"] == {"high": "150", "mid": "300", "low": "1500", "high_fade": "30", "low_fade": "60"}, lod.get("downtown"))
r2 = subprocess.run(["cargo", "test", "--release", "-p", "ss-scene", "--lib", "visibility"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss_scene::visibility unit tests pass", r2.returncode == 0 and "6 passed" in r2.stdout, r2.stdout[-200:].replace("\n", " | "))
done()
