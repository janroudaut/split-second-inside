"""SPEC n26-sky-per-rig-1: what the light rig feeds to the sky, the colour grade and the material shaders (docs/40 section 28), task N26.

Claims (exe read statically; the game is not run; renders are offscreen `ss-native --png`, skipped when the binary, the game or the captures are absent):
  1. Exe, rig loader `0x84e..`: `/Emissive/Emissive Scale` is stored at rig `+0x180`, `/Emissive/Sky Emissive Scale` at `+0x184`, `/ColorCube/Set Name` (a string) at `+0x390`.
  2. Exe: the per-frame writer `0x88ac50` stores rig `+0x180` at stage `+0xd4` and `+0x184` at `+0xd8`; the stage method `0x88aba0` (four callers) passes
     (x, y, stage `+0xd4`, stage `+0xd8`) to `0x889cc0`, whose only caller it is and which is the setter of the handle at stage `+0x1b4` (`sslighting_constants1`, docs/40 section 16.1):
     `z` = Emissive Scale, `w` = Sky Emissive Scale. The lighting stage keeps the rig's cube-set string at stage `+0x1b8` (`0x88c00e`).
  3. Shaders: none of the 294 light blocks reads `sslighting_constants1.z` (x, y, w only, or nothing); the material pixel shaders that read it read `.z` alone
     (60 blocks of the 59 CXF libraries of `downtown.ark`, 5 of `truck_03_mid.fxc`; the emissive term `pulse x brightness x c.z`).
  4. Data: every rig of every level has a `Set Name`, and `colorcubes/<set>/default.textures` exists in its level archive for 26 of the 28; the set equals the rig name for 13 rigs and
     differs for 15 (two names have no cube directory: nem_storm midday_v02, nem_warehouse sunset) (`sunset_02` -> Sunset, `midday_03` -> Midday, airport `sunrise` -> Morning ...); `Emissive Scale` of the five captured rigs is 4.0 / 4.0 / 3.32 / 3.0 / 2.0.
  5. Port: `Rig` reads `Set Name` and `Emissive Scale`, `post.rs` takes the cube set from the rig, `visual.rs` and `powerplay.rs` feed `sslighting_constants1` to the level,
     the car, the wheels and the powerplay layers, the unit test passes, the heading switch of the measurements is off by default.
  6. Measure (offscreen): event 1 (airport `midday`, slot 1, 5 m ahead) keeps EMD <= 0.026 and mean luma 116.8 +- 0.3 against `scratchpad/A1/orig_idle.png`; season event 4
     (downtown A `sunset_02`) has whole-frame saturation within 0.05 of the original's 0.435 (0.259 before the cube set was read from the rig) and EMD <= 0.08 (0.098 before).
  7. Measure: the sky box of downtown A `midday` changes by more than 30 levels of luma with a camera yaw of -20 degrees (`SS_CAM_YAW`): the K25 sky-box gaps are heading, not rig.
  8. Docs: docs/40 has section 28, the annex lists this check.
"""
import csv
import os
import re
import subprocess
import sys

import numpy as np

from common import GAME, ROOT, check, done

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
rd = lambda p: open(os.path.join(ROOT, p), encoding="utf-8").read()

# ---------------------------------------------------------------- 1, 2: exe
if os.path.exists(GAME + "/SplitSecond.exe"):
    from capstone import CS_ARCH_X86, CS_MODE_32, Cs

    import exe_read as E

    md = Cs(CS_ARCH_X86, CS_MODE_32)

    def ins(va, n):
        return [f"{i.mnemonic} {i.op_str}" for i in md.disasm(E.rd(va, 8 * n), va)][:n]

    def has(va, want):
        got = ins(va, len(want))
        return got == want

    check("0x84e3dc..0x84e3f0: `lea edx,[esi+0x180]`, name `/Emissive/Emissive Scale` pushed", has(0x84E3DC, ["lea edx, [esi + 0x180]", "fld dword ptr [0xc2aa08]", "lea eax, [esp + 0x14]", "fstp dword ptr [esp]", "push edx", "push 0xc286c4"]) and E.cstr(0xC286C4) == "/Emissive/Emissive Scale")
    check("0x84e422..0x84e436: `lea ecx,[esi+0x184]`, name `/Emissive/Sky Emissive Scale` pushed", has(0x84E422, ["lea ecx, [esi + 0x184]", "fld dword ptr [0xc2aa0c]", "lea edx, [esp + 0x14]", "fstp dword ptr [esp]", "push ecx", "push 0xc286a4"]) and E.cstr(0xC286A4) == "/Emissive/Sky Emissive Scale")
    check("0x84e856..0x84e85d: `lea ecx,[esi+0x390]`, name `/ColorCube/Set Name` pushed (a string field: its constructor copies a string at `+0x390`, 0x851203)", has(0x84E856, ["lea ecx, [esi + 0x390]", "push ecx", "push 0xc28498"]) and E.cstr(0xC28498) == "/ColorCube/Set Name" and has(0x851208, ["lea ecx, [esi + 0x390]"]))
    check("0x88af1f..0x88af3c: rig `+0x180` -> stage `+0xd4`, rig `+0x184` -> stage `+0xd8`", ins(0x88AF1F, 6) == ["fld dword ptr [esi + 0x180]", "fstp dword ptr [edi + 0xd4]", "fld dword ptr [esi + 0x184]", "movss dword ptr [edi + 0xc8], xmm0", "xorps xmm0, xmm0", "fstp dword ptr [edi + 0xd8]"])
    w = ins(0x88ABFC, 15)
    check("0x88aba0 (method of the stage, ret 4 at 0x88ac41) passes constants1 = (x, y, [stage+0xd4], [stage+0xd8]) to `0x889cc0` at 0x88ac3a", E.rd(0x88ABA0, 1) == b"\x56" and E.rd(0x88AC41, 3) == bytes.fromhex("c20400") and w[0] == "movss xmm3, dword ptr [esi + 0xd8]" and w[1] == "movss xmm4, dword ptr [esi + 0xd4]" and "movss dword ptr [eax + 8], xmm4" in w and "movss dword ptr [eax + 0xc], xmm3" in w and w[-1] == "call 0x889cc0", w[-1])
    check("0x889cc0 is the setter of the handle at stage +0x1b4: flag [+0x1b4], value pointer [+0x1b8], four floats written, counter [+0x1bc] incremented",
          ins(0x889CC0, 1) == ["cmp dword ptr [ecx + 0x1b4], 0"] and "mov eax, dword ptr [ecx + 0x1b8]" in ins(0x889CC0, 9) and "add dword ptr [eax], 1" in ins(0x889D07, 3) and "movss dword ptr [eax + 0xc], xmm0" in ins(0x889CF4, 4))
    exe_bytes = open(GAME + "/SplitSecond.exe", "rb").read()

    def callers(target):
        return [va for va in range(0x401000, 0x401000 + 0x799F91 - 5) if exe_bytes[va - 0x400000] == 0xE8 and va + 5 + int.from_bytes(exe_bytes[va - 0x400000 + 1:va - 0x400000 + 5], "little", signed=True) == target]

    check("0x889cc0 has one caller (0x88ac3a); 0x88aba0 has four (0x45613a, 0x4b7367, 0x4b7eba, 0x7a0851)", callers(0x889CC0) == [0x88AC3A] and callers(0x88ABA0) == [0x45613A, 0x4B7367, 0x4B7EBA, 0x7A0851], ([hex(v) for v in callers(0x889CC0)], [hex(v) for v in callers(0x88ABA0)]))
    check("0x88c00e: the lighting stage copies the rig's `+0x390` pointer (default `0xd728f0`) to stage `+0x1b8`", ins(0x88C00E, 7) == ["mov ecx, dword ptr [eax + 0x390]", "test ecx, ecx", "jne 0x88c01e", "mov ecx, dword ptr [0xd728f0]", "mov dword ptr [esi + 0x1b8], ecx", "mov ecx, dword ptr [eax + 0x3d8]", "test ecx, ecx"][:7])
else:
    print("SKIP SplitSecond.exe absent (claims 1, 2)")

# ---------------------------------------------------------------- 3, 4: shaders and data
try:
    import cxf
    import d3d9dis
    import levelark as la

    ok_game = la.present()
except Exception:
    ok_game = False
if ok_game:
    res = la.Ark(la.DATA + "/resident.ark")

    def comps(code, reg):
        used = set()
        for line in d3d9dis.disasm(code)[0]:
            for m in re.finditer(r"\bc%d(?:\.([xyzw]+))?\b" % reg, line):
                used.add(m.group(1) or "xyzw")
        return used

    c = cxf.parse(res.read(0x26F00709))
    seen = set()
    for b in c["blocks"]:
        reg = [k["register"] for k in b["ps"]["consts"] if k["name"] == "sslighting_constants1"]
        seen |= comps(b["ps"]["code"], reg[0]) if reg else set()
    check("the 294 light blocks read sslighting_constants1 through .x .y .w only (never .z)", len(c["blocks"]) == 294 and seen <= {"xxxx", "yyyy", "wwww"} and "zzzz" not in seen, sorted(seen))

    names = {r[1]: int(r[0], 16) for r in csv.reader(open(os.path.join(ROOT, "analysis/ark-names.tsv"), encoding="utf-8"), delimiter="\t") if len(r) > 3 and r[3] == "cxf"}

    def z_only(libs):
        """(blocks reading sslighting_constants1, of which .z only) over parsed CXF libraries."""
        n = z = 0
        for lib in libs:
            for b in lib["blocks"]:
                reg = [k["register"] for k in b["ps"]["consts"] if k["name"] == "sslighting_constants1"]
                if reg:
                    n += 1
                    z += comps(b["ps"]["code"], reg[0]) == {"zzzz"}
        return n, z

    dt = la.Ark(la.DATA + "/environments/levels/downtown.ark")
    libs = []
    for h, (_flag, _off, _st, sz) in dt.entries.items():
        if sz <= 3_000_000:
            d = dt.read(h)
            if d[:4] == b"CXF\0":
                libs.append(cxf.parse(d))
    check("downtown.ark: 59 CXF libraries, 60 pixel blocks read sslighting_constants1 and all of them read .z only", (len(libs), *z_only(libs)) == (59, 60, 60), (len(libs), z_only(libs)))
    check("truck_03_mid.fxc: 5 pixel blocks read sslighting_constants1, .z only", z_only([cxf.parse(res.read(names["vehicles/bodies/truck_03/truck_03_mid.fxc"]))]) == (5, 5))

    lines = [l.strip().split(":") for l in open(os.path.join(ROOT, "out/resident/environments/subtracklightrigs.txt")) if l.count(":") == 2] if os.path.exists(os.path.join(ROOT, "out/resident/environments/subtracklightrigs.txt")) else []
    if not lines:
        lines = [l.strip().split(":") for l in res.get("environments/subtracklightrigs.txt").decode().splitlines() if l.count(":") == 2]
    rigs = {}
    for lv, _sub, rig in lines:
        if os.path.exists(la.DATA + "/environments/levels/%s.ark" % lv.lower()):
            rigs.setdefault(lv.lower(), set()).add(rig)
    same, diff, missing, emissive = 0, [], [], {}
    for lv, rs in sorted(rigs.items()):
        ark = la.Ark(la.DATA + "/environments/levels/%s.ark" % lv)
        for rig in sorted(rs):
            d = ark.get("lightrigs/%s/%s.params" % (rig.lower(), rig.lower()))
            m = re.search(rb"'Set Name' = ([^;]*);", d or b"")
            e = re.search(rb"'Emissive Scale' = ([0-9.]+)", d or b"")
            if not m:
                missing.append((lv, rig))
                continue
            sname = m.group(1).decode().strip("'")
            if not ark.has("colorcubes/%s/default.textures" % sname.lower()):
                missing.append((lv, rig, sname))
            if sname.lower() == rig.lower():
                same += 1
            else:
                diff.append((lv, rig, sname))
            emissive[(lv, rig)] = float(e.group(1)) if e else None
    check("every rig has a Set Name; its colorcubes/<set>/default.textures exists in the level archive except for nem_storm midday_v02 and nem_warehouse sunset (no cube there)", same + len(diff) == 28 and sorted(missing) == [("nem_storm", "midday_v02", "midday"), ("nem_warehouse", "sunset", "Sunset")], (same + len(diff), missing))
    check("the set equals the rig name for some rigs and differs for the others (sunset_02 -> Sunset, midday_03 -> Midday, airport sunrise -> Morning)", same >= 10 and ("downtown", "sunset_02", "Sunset") in diff and ("downtown", "midday_03", "Midday") in diff and ("airport_test_03", "sunrise", "Morning") in diff, (same, len(diff)))
    got = [emissive[("downtown", r)] for r in ("midday", "sunrise", "sunset_02")] + [emissive[("airport_test_03", r)] for r in ("midday", "sunrise")]
    check("Emissive Scale of the five captured rigs is 4.0, 4.0, 3.32, 3.0, 2.0", np.allclose(got, [4.0, 4.0, 3.32, 3.0, 2.0], atol=1e-5), got)
else:
    print("SKIP game data absent (claims 3, 4)")

# ---------------------------------------------------------------- 5: port
rig_rs, post_rs, vis_rs, pp_rs = (rd(f"ss/ss-sandbox/src/{f}") for f in ("rig.rs", "post.rs", "visual.rs", "powerplay.rs"))
lt_rs = rd("ss/ss-scene/src/lighting.rs")
check("Rig reads `Lighting/ColorCube/Set Name` and `Lighting/Emissive/Emissive Scale`", 'text(p, "Lighting/ColorCube", "Set Name")' in rig_rs and 'f("Lighting/Emissive", "Emissive Scale")' in rig_rs)
check("post.rs takes the cube set from the rig (cube_set(a, rig))", "cube_set(a, rig)" in post_rs and "rig.cube_set" in post_rs)
check("constants1 is fed to the level, the car, the wheels and the powerplay layers", vis_rs.count('"sslighting_constants1"') == 3 and "set_constants1" in vis_rs and "set_constants1" in pp_rs and "pub fn constants1" in lt_rs)
check("the heading switch is read from SS_CAM_YAW / SS_CAM_PITCH and returns at once when both are 0", 'num("SS_CAM_YAW")' in vis_rs and "if yaw == 0.0 && pitch == 0.0" in vis_rs)
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)
t = subprocess.run(["cargo", "test", "--release", "-j", "3", "-p", "ss-sandbox", "--test", "lighting", "the_rig_names"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
check("cargo test the_rig_names_its_cube_set_and_emissive_scale passes", t.returncode == 0 and "1 passed" in t.stdout, t.stdout[-200:] + t.stderr[-200:])
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-j", "3", "-p", "ss-scene", "-p", "ss-sandbox"], cwd=os.path.join(ROOT, "ss"), env=env, capture_output=True, text=True)
check("ss-scene and ss-sandbox compile for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-200:])
check("no unsafe in the touched files", not re.search(r"\bunsafe\b", rig_rs + post_rs + pp_rs + lt_rs) and "unsafe {" not in vis_rs)

# ---------------------------------------------------------------- 6, 7: measures
exe_native = os.path.join(ROOT, "ss/target/release/ss-native")
tmp = os.environ.get("TMPDIR", "/tmp")
K = os.path.join(ROOT, "scratchpad/ref/k25")
a1 = os.path.join(ROOT, "scratchpad/A1/orig_idle.png")
if os.path.exists(exe_native) and os.path.exists(GAME + "/SplitSecond.exe") and os.path.exists(a1) and os.path.exists(K + "/e4_1280x800.png"):
    import compare_look as C
    import multi_event_look as M

    def render(level, sub, rig, tag, **extra):
        out = os.path.join(tmp, f"n26_{tag}")
        e = dict(os.environ, SS_GAME_DIR=GAME, SS_SPAWN_AHEAD="5", SS_RIG=rig, **extra)
        subprocess.run([exe_native, "--level", level, "--subtrack", sub, "--car", "truck_03", "--slot", "1", "--size", "1280x800", "--png", "180", "--every", "180", "--out", out], env=e, capture_output=True, text=True, timeout=900)
        return M.load(os.path.join(out, "frame_0180.png"))

    stats = lambda im: C.stats(im)
    o1, p1 = stats(M.load(a1)), stats(render("airport_test_03", "a", "midday", "e1"))
    emd1, lum1 = C.emd(o1["hist"], p1["hist"]), p1["lum"]
    check("event 1 keeps EMD <= 0.026 and mean luma 116.8 +- 0.3", emd1 <= 0.026 and abs(lum1 - 116.8) <= 0.3, (round(emd1, 3), round(lum1, 1)))
    o4, p4 = stats(M.load(K + "/e4_1280x800.png")), stats(render("downtown", "a", "sunset_02", "e4"))
    emd4 = C.emd(o4["hist"], p4["hist"])
    check("event 4: whole-frame saturation within 0.05 of the original's and EMD <= 0.08", abs(p4["sat"] - o4["sat"]) <= 0.05 and emd4 <= 0.08, (round(o4["sat"], 3), round(p4["sat"], 3), round(emd4, 3)))
    box = next(c for c in M.CASES if c[0] == "e2")[8]
    lum = lambda m: 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2]
    a, b = lum(M.box(render("downtown", "a", "midday", "e2"), box)), lum(M.box(render("downtown", "a", "midday", "e2yaw", SS_CAM_YAW="-20"), box))
    check("downtown A midday: the sky box changes by more than 30 levels of luma with a yaw of -20 degrees", abs(a - b) > 30, (round(a, 1), round(b, 1)))
else:
    print("SKIP ss-native, the game, scratchpad/A1 or scratchpad/ref/k25 absent (claims 6, 7)")

# ---------------------------------------------------------------- 8: docs
d40 = rd("docs/40-lighting.md")
check("docs/40 has section 28 (N26) and cites this check", "## 28. N26" in d40 and "check_n26_sky_per_rig.py" in d40)
check("the annex lists this check", "check_n26_sky_per_rig.py" in rd("docs/review/17-annexes.md"))
done()
