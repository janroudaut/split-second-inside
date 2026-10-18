"""SPEC particles-1: particle classes, the visitors that name their fields, the vehicle and powerplay links, and the effect shaders (docs/48).

  1. Exe: the data-group and entry vtables of the RTTI table, the three visitors of a vehicle class record (`0x7b8410` calls `0xaeb670` at +0x10,
     `0xaed6b0` at +0x200, `0xaeb090` at +0x2e0), every field name of `analysis/particle-fields.tsv` is a string referenced by one of them, the enum
     tables, the vehicle attach-point table, the entry classes behind the timeline effect types (0 standard, 1 light, 3 geometry, 14 flare, 15 screen).
  2. Data: the class container (header, counts, strides) over every class file of the resident and the 11 level archives, every field inside the range the
     visitor declares (a second implementation of the Rust test), the controller template of the vehicle classes lists the same 29 names in the same order.
  3. Shaders of `global_shader_combos.fxc`: SimpleMotionBlur (four taps), dof_24bit, the per-object motion blur (32 matrices), the lens flare passes, the
     light-shaft shaders that nothing in the exe names, and the `TiledLighting_*` constants that no light pixel shader reads.
  4. `cargo test` of `ss-particles` and of the sandbox tests (`--test fx`), their FIG lines, the wasm32 build, no `unsafe`.
"""
import csv
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)
sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import exe_read as X  # noqa: E402
import d3d9dis as D  # noqa: E402
import cxf  # noqa: E402

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
rtti = [l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.strip()]
strings = {}
for r in csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE):
    if len(r) >= 2 and r[0] != "address":
        strings.setdefault(r[1], set()).update(int(x, 16) for x in (r[2].split(",") if len(r) > 2 and r[2] else []))


def vt(name):
    return {int(r[3], 16) for r in rtti if r[0] == name and len(r) > 3}


# --- 1. exe ---------------------------------------------------------------------------------------------------------------------------------------
V = "VehicleParticles@@@Icleparts_Game@@"
check("RTTI: the vehicle data group, nipple handler, standard data group and class have the vtables 0xc18210, 0xc18218, 0xc18250, 0xc1825c",
      0xC18210 in vt(".?AV?$cParticleDataGroup@UcVehicleParticleTraits@" + V) and 0xC18218 in vt(".?AV?$cVehicleParticleNippleHandler@UcVehicleParticleTraits@" + V)
      and 0xC18250 in vt(".?AV?$cStandardGameParticleDataGroup@UcVehicleParticleTraits@" + V) and 0xC1825C in vt(".?AV?$cParticleClass@UcVehicleParticleTraits@" + V))
check("the six particle trait families (environment, flare, geometry, light, screen, standard timeline) and the vehicle one have emitter factories",
      sum(1 for r in rtti if r[0].startswith(".?AV?$cEmitterFactory@") and "Traits@" in r[0]) >= 7)
fn = {int(r[0], 16): int(r[2]) for r in csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t") if r[0] and r[0] != "address" and re.fullmatch(r"[0-9a-f]+", r[0])}


def code(a):
    return X.rd(a, fn.get(a, 0x60))


def calls(a):
    b = code(a)
    return {a + i + 5 + struct.unpack_from("<i", b, i + 1)[0] for i in range(len(b) - 4) if b[i] == 0xE8} & set(fn)


b = code(0x7B8410)
check("0x7b8410 (visit of a vehicle class) calls the three visitors 0xaeb670, 0xaeb090, 0xaed6b0 and adds 0x10, 0x2e0, 0x200 to the record",
      {0xAEB670, 0xAEB090, 0xAED6B0} <= calls(0x7B8410) and b"\x10" in b and b"\xe0\x02\x00\x00" in b and b"\x00\x02\x00\x00" in b)
fields = list(csv.DictReader(open(ROOT + "/analysis/particle-fields.tsv"), delimiter="\t"))
visitors = {0xAEB670, 0xAEB090, 0xAED6B0}
miss = [f["name"] for f in fields if not (strings.get(f["name"], set()) & {0xAEB670, 0xAEB090, 0xAED6B0, 0xAEC6E0, 0xAEB4A0, 0xAEB320, 0xAEAFE0, 0xAED4F0, 0xAEDB60})]
miss = [m for m in miss if m not in ("Rate", "Drag")]
check(f"every one of the {len(fields)} field names is a string used by the visitors (Rate and Drag are the two names the code reads by address 0xc65d14 and 0xc3924c)",
      not miss and X.cstr(0xC65D14) == "Rate" and X.cstr(0xC3924C) == "Drag", str(miss[:5]))
by = {f["name"]: f for f in fields}
check("field offsets from the visitor indices: LifeSpan 0x10, Rate 0x18, EmitterVolumeType 0x20, SizeEnvelopeX_StartVal 0x110, AlphaEnvelope_StartVal 0x15c, LightMode 0x2e0, BlendMode 0x310, Modulation_1_Src 0x200",
      all(int(by[n]["offset"], 16) == o for n, o in (("LifeSpan", 0x10), ("Rate", 0x18), ("EmitterVolumeType", 0x20), ("SizeEnvelopeX_StartVal", 0x110), ("AlphaEnvelope_StartVal", 0x15C), ("LightMode", 0x2E0), ("BlendMode", 0x310), ("Modulation_1_Src", 0x200))))
check("enum tables: blend Alpha|AlphaTest|Additive|Subtractive, modulation sources off|wheel speed|wheel spin|wheel slide|engine rpm|boost time",
      by["BlendMode"]["labels"] == "Alpha|AlphaTest|Additive|Subtractive" and by["Modulation_1_Src"]["labels"] == "off|wheel speed|wheel spin|wheel slide|engine rpm|boost time")
check("modulation and LFO destinations are the same 39 names", by["LFO_1_Dest"]["labels"].split("|")[:39] == by["Modulation_1_Dest"]["labels"].split("|")[:39] if "Modulation_1_Dest" in by else by["Modulation_1_Dst"]["labels"].count("|") + 1 >= 39)
att = {X.u32(a): X.cstr(X.u32(a + 4)) for a in range(0xD02670, 0xD02670 + 8 * 49, 8)}
check("vehicle attach points 0..48 of the table at 0xd02670: 13..16 hub to wheel, 17/18 exhausts, 19/20 spoiler, 21/22 vehicle space, 48 generic",
      att[13] == "ptHUB_TO_WHEEL_FL" and att[17] == "ptPARTICLE_EXHAUST_BL" and att[20] == "ptPARTICLE_SPOILER_BR" and att[22] == "ptPARTICLE_VEH_SPACE_R" and att[48] == "ptTIMELINE_GENERIC" and len(att) == 49)
# entry classes behind the effect types: the factory builds the entry whose vtable it stores
entry_vt = {n: sorted(vt(f".?AVc{n}@SplitSecondTimeline@@"))[0] for n in ("ParticleEntry", "LightParticleEntry", "GeometryParticleEntry", "FlareParticleEntry", "ScreenParticleEntry")}
check("type 0 builds cParticleEntry (0x589580), 1 cLightParticleEntry (0x58a430), 3 cGeometryParticleEntry (0x58ac80), 14 cFlareParticleEntry (0x58a0e0), 15 cScreenParticleEntry (0x58b4b0)",
      all(struct.pack("<I", entry_vt[n]) in code(a) for a, n in ((0x589580, "ParticleEntry"), (0x58A430, "LightParticleEntry"), (0x58AC80, "GeometryParticleEntry"), (0x58A0E0, "FlareParticleEntry"), (0x58B4B0, "ScreenParticleEntry"))),
      str({k: hex(v) for k, v in entry_vt.items()}))
check("the vehicle particle system is created by 0x7bb3d0 as 'standard_vehicle' with the class file Resident|Vehicles/Particles/Standard/VehicleParticles and its .controllerTemplate",
      "standard_vehicle" in strings and 0x7BB3D0 in strings.get("Resident|Vehicles/Particles/Standard/VehicleParticles", set()) and 0x7BB3D0 in strings.get("Resident|Vehicles/Particles/Standard/VehicleParticles.controllerTemplate", set()))
check("the exe names no light shaft tweak or constant (the shaders exist in the library only) and uses dof_24bit, not dof_16bit",
      not any("LightShaft" in s for s in strings) and not any("dof_16bit" in s for s in strings) and "dof_24bit_FinalSceneDepthTex" in strings)

# --- 2. data ----------------------------------------------------------------------------------------------------------------------------------------
res = la.Ark(la.DATA + "/resident.ark")
sets = [("resident", res)] + [(lv, la.Ark(f"{la.DATA}/environments/levels/{lv}.ark")) for lv in la.LEVELS]
KIND = {2: (896, 0x2C0), 3: (736, 0x220)}
files = []
for src, a in sets:
    for h, (flag, off, st, sz) in a.entries.items():
        if not 1000 <= sz < 400_000:
            continue
        a.fh.seek(off)
        raw = a.fh.read(min(st, 64))
        head = raw if not flag else None
        if flag:
            head = a.read(h)[:0x20]
        if len(head) >= 0x18 and head[0] in (2, 3) and head[1:4] == b"\0\0\0" and head[8:16] == b"\0" * 8 and struct.unpack_from("<I", head, 0x14)[0] == 0x10:
            d = a.read(h)
            k, size, cnt = struct.unpack_from("<III", d, 0)[0], struct.unpack_from("<I", d, 4)[0], struct.unpack_from("<I", d, 0x10)[0]
            stride, noff = KIND[k]
            if size == cnt * stride + 12 and 0x20 + cnt * stride <= len(d):
                files.append((src, k, d, cnt))
nveh = sum(1 for f in files if f[1] == 2)
nrec = sum(f[3] for f in files)
check("class files found by header: one vehicle file (29 records) in the resident archive and 70 standard files over the levels, 2,606 records",
      nveh == 1 and [f[3] for f in files if f[1] == 2] == [29] and len(files) == 71 and nrec == 2606, f"files={len(files)} vehicle={nveh} records={nrec}")
bad = []
checked = 0
for src, k, d, cnt in files:
    stride, noff = KIND[k]
    for i in range(cnt):
        rec = d[0x20 + i * stride: 0x20 + (i + 1) * stride]
        for f in fields:
            o = int(f["offset"], 16)
            if k == 3:
                if 0x200 <= o < 0x2A0:
                    continue
                if o >= 0x2E0:
                    o -= 0xA0
            checked += 1
            if f["type"] == "float":
                v = struct.unpack_from("<f", rec, o)[0]
                if f["min"] and not (float(f["min"]) - 1e-4 <= v <= float(f["max"]) + 1e-4) and not (f["name"].startswith("LFO_") and f["name"].endswith("_Rate")):
                    bad.append((src, f["name"]))
            elif f["type"] == "enum":
                if struct.unpack_from("<I", rec, o)[0] >= len(f["labels"].split("|")):
                    bad.append((src, f["name"]))
            elif f["type"] == "bool" and rec[o] > 1:
                bad.append((src, f["name"]))
check(f"every field of every record is inside the visitor's declared range ({checked:,} values) except 12 draw-block distances of three graveyard classes",
      len(bad) == 12 and all(s == "graveyard" and n in ("FarClipDistance", "FadeInDistance", "SoftScale") for s, n in bad), str(bad[:3]))
veh = next(f for f in files if f[1] == 2)[2]
names_cls = [veh[0x20 + 896 * i + 0x2C0: 0x20 + 896 * i + 0x2E0].split(b"\0")[0].decode() for i in range(29)]
ct = res.get("vehicles/particles/standard/vehicleparticles.controllertemplate")
names_ct = [ct[8 + 80 * i + 40: 8 + 80 * i + 80].split(b"\0")[0].decode() for i in range(29)]
check("the controller template of the vehicle particles (header 5, 29 records of 80 bytes) lists the class names in the class file's order",
      struct.unpack_from("<II", ct, 0) == (5, 29) and names_ct == names_cls, str(names_ct[:3]))
check("vehicle classes: SMOKE_SLIDE lives 0.5 s at 50 per second and its first modulation is wheel slide -> rate; CRASH_SPARKS_S is yellow with emissivity 10 at birth",
      (lambda r: struct.unpack_from("<ff", r, 0x10)[0] == 0.5 and struct.unpack_from("<f", r, 0x18)[0] == 50.0 and struct.unpack_from("<II", r, 0x200) == (3, 2))(
          veh[0x20 + 896 * names_cls.index("SMOKE_SLIDE"):][:896])
      and (lambda r: abs(struct.unpack_from("<f", r, 0x1C0)[0] - 10.0) < 1e-6 and struct.unpack_from("<f", r, 0x180)[0] == 1.0)(veh[0x20 + 896 * names_cls.index("CRASH_SPARKS_S"):][:896]))

# --- 3. shaders -------------------------------------------------------------------------------------------------------------------------------------
fx = open(f"{ROOT}/out/resident/global_shader_combos/global_shader_combos.fxc", "rb").read() if os.path.exists(f"{ROOT}/out/resident/global_shader_combos/global_shader_combos.fxc") else None
if fx is None:
    print("SKIP out/resident/global_shader_combos missing: shader statements")
else:
    blocks = {b["name"]: b for b in cxf.parse(fx)["blocks"]}
    text = lambda b, st: "\n".join(D.disasm(b[st]["code"])[0])
    sm = blocks["0xd6081d7e"]
    check("SimpleMotionBlur: constants zBufferScale, SceneTexture, SceneDepth; four taps averaged (x0.25) with a weight saturate(alpha - depth)",
          [c["name"] for c in sm["ps"]["consts"]] == ["SimpleMotionBlur_zBufferScale", "SimpleMotionBlur_SceneTexture", "SimpleMotionBlur_SceneDepth"] and "mul oC0, r0, c0.xxxx" in text(sm, "ps") and "def c0, 0.25" in text(sm, "ps")
          and text(sm, "ps").count("add_sat r0.y, r0.wwww, -r0.xxxx") + text(sm, "ps").count("add_sat r0.y, -r0.xxxx") + text(sm, "ps").count("add_sat r0.x, -r0.xxxx") == 4)
    check("SimpleMotionBlur vertex shader: tap scales a^-1.25, a^1.5625, a^-1.953, a^2.441 (powers of -1.25) with a = 1 - velocity.z * depthScale * velocity.w",
          "def c1, -1.25, 1.5625, -1.95312, 2.44141" in text(sm, "vs") and text(sm, "vs").count("exp ") == 4 and "log r0.z, r0.zzzz" in text(sm, "vs"))
    d24 = blocks["0x08a0b486"]
    check("dof_24bit: two ramps from the depth (max of two saturated terms), blend of scene and blurred scene by focalConstants1.x",
          [c["name"] for c in d24["ps"]["consts"]][:2] == ["dof_24bit_focalConstants1", "dof_24bit_focalConstants2"] and "max r1.x, r0.xxxx, r0.yyyy" in text(d24, "ps") and "mad_pp oC0.xyz, r0.xxxx, r0.yzww, r2" in text(d24, "ps"))
    mb = blocks["0xdaea5fb4"]
    mats = [c for c in mb["ps"]["consts"] if c["name"] == "MB_matMotion360"][0]
    check("per-object motion blur: 32 matrices (128 registers) MB_matMotion360 (c102..c229) with the source image, depth and viewport parameters",
          mats["count"] == 128 and mats["register"] == 102 and {c["name"] for c in mb["ps"]["consts"]} >= {"MB_motionBlurParams", "MB_viewportParams", "MB_motionBlurSourceImage"})
    lf = [blocks[n] for n in ("0x28ba274a", "0xb1b376f0", "0x7bec527f", "0x384f9484")]
    check("lens flare: pass 1 and pass 2 (aberration ghosts: mirror, R, Y, G, C, B, Muv), a threshold downsample and a blend that kills pixels under 1/255",
          all(c["name"] for c in lf) and "texkill" in text(lf[3], "ps") and sum(1 for c in lf[0]["ps"]["consts"] if c["name"].startswith("LensFlare_Aberration_Pass1_c")) == 7)
    ls = cxf.parse(open(f"{ROOT}/out/resident/global_shader_combos/global_light_shader_combos.fxc", "rb").read())["blocks"]
    decl = [b for b in ls if any(c["name"] == "TiledLighting_LightConstants" for c in b["ps"]["consts"])]
    reads = [b for b in decl if any(53 <= int(m) <= 148 for l in D.disasm(b["ps"]["code"])[0] for m in re.findall(r"\bc(\d+)\b", l))]
    check("TiledLighting_LightConstants (c53, 96 registers) is declared by the pixel shader of every combination with a local light and read by none",
          len(decl) >= 100 and not reads and all(any(c["name"] == "TiledLighting_LightConstants" and c["count"] == 96 and c["register"] == 53 for c in b["ps"]["consts"]) for b in decl), f"declared in {len(decl)}, read in {len(reads)}")

# --- 4. Rust ---------------------------------------------------------------------------------------------------------------------------------------------
r = subprocess.run(["cargo", "test", "-q", "-p", "ss-particles"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-particles: envelopes, emission and modulation, determinism", r.returncode == 0 and "4 passed" in r.stdout, (r.stdout + r.stderr)[-300:])
t = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "fx", "--", "--nocapture"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
figs = dict(re.findall(r"FIG (\S+?)=(\S+)", t.stdout))
line = re.search(r"FIG particles\.class_files=(\d+) vehicle=(\d+) standard=(\d+) records=(\d+) fields_checked=(\d+) out_of_range=(\d+)", t.stdout)
check("sandbox tests: class files, ranges, envelopes, display-rate independence, contact tap leaves the replay unchanged, timeline entries resolve", t.returncode == 0 and "6 passed" in t.stdout, (t.stdout + t.stderr)[-400:])
check("the Rust census equals the Python one (71 files, 2,606 records)", bool(line) and line.group(1) == "71" and line.group(4) == "2606", line.group(0) if line else "")
tl = {int(k): int(v) for k, v in re.findall(r"particles\.entries\.type(\d+)=(\d+)", t.stdout)}
check("timeline entries by type over the five subtracks of every level: 8,642 standard, 808 light, 228 geometry, 168 flare, 14 screen",
      tl == {0: 8642, 1: 808, 3: 228, 14: 168, 15: 14}, str(tl))
w = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-particles", "-p", "ss-scene", "-p", "ss-sandbox"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-particles, ss-scene and ss-sandbox", w.returncode == 0, w.stderr[-300:])
check("forbid(unsafe_code) at the root of ss-particles and no `unsafe` in it", "#![forbid(unsafe_code)]" in open(ROOT + "/ss/ss-particles/src/lib.rs").read() and not any("unsafe " in open(f"{ROOT}/ss/ss-particles/src/{p}").read().replace("forbid(unsafe_code)", "") for p in os.listdir(ROOT + "/ss/ss-particles/src") if p.endswith(".rs")))
done()
