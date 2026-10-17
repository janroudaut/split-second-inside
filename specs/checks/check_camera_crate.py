"""SPEC cam-3: the ss-camera crate matches the executable and the data it was derived from.

  - the generated parameter structs equal tools/cameras/gen_params.py output and analysis/camera-classes.tsv
  - the vtable slot 2 (update) of the implemented behaviors is at the address cited in the Rust sources
  - the tweak-variable setters store each parameter at the offset the Rust field mapping assumes
    (a setter is read as: string literal passed to the name comparator 0xadf140, then the next store [reg+disp] = parameter)
  - the constants the maths relies on are present in the cited functions (hash multipliers, 2^-30, 60/0.01/100/20/40, 0.75, 0.2 clamp)
  - the CrashMode figures asserted by the Rust test equal analysis/camera-knowledge.json
  - the crate forbids unsafe, passes its tests and builds for wasm32-unknown-unknown
"""
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import time

from common import ROOT, check, done

sys.path.insert(0, ROOT + "/tools/cameras")
import capstone
import classes

CRATE = ROOT + "/ss/ss-camera"
cs = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
cs.detail = False
gen = open(CRATE + "/src/params_gen.rs").read()

# generated code
r = subprocess.run([sys.executable, ROOT + "/tools/cameras/gen_params.py", "--check"], capture_output=True, text=True)
check("params_gen.rs equals the generator output", r.returncode == 0, r.stdout.strip())
rows = [x for x in classes.tsv("camera-classes.tsv") if x[0] not in ("cBehaviorData", "cCameraData")]
reg = re.findall(r'ClassInfo \{ name: "(\w+)", vtable: (0x[0-9a-f]+), params: &\[([^\]]*)\] \}', gen)
want = [(c, v, " ".join(sorted(p.split()))) for c, v, _, p in rows]
got = [(c, v, " ".join(sorted(re.findall(r'"([^"]+)"', p)))) for c, v, p in reg]
check("the class registry equals camera-classes.tsv (86 classes, name, vtable, parameter set)", got == want and len(got) == 86, str(len(got)))
check("one struct per registered class", len(re.findall(r"pub struct \w+Data \{", gen)) == 86)

# update slots
vt = {}
for line in open(ROOT + "/analysis/rtti-all.txt"):
    p = line.split()
    m = re.match(r"\.\?AVc(\w+?)Behavior@Tripod@@$", p[0])
    if m and p[2] != p[3]:
        vt[m.group(1)] = int(p[3], 16)
UPDATES = {"Roll": 0xA5F470, "Zoom": 0xA5C200, "ZoomLinear": 0xA5C360, "ClipPlane": 0xA607C0, "Shake": 0xA57410, "RandomZoom": 0xA5B770,
           "NoisePosition": 0xA61820, "NoiseRotation": 0xA61670, "NoisePositionTimeBased": 0xA61BF0, "NoiseRotationTimeBased": 0xA619D0,
           "LinearMovement": 0xA5A080, "RotationMovement": 0xA5AA30, "DeltaTime": 0xA60500, "FollowSpline": 0xA609B0,
           "SpringToLocation": 0xA5D5F0, "ShakeV2": 0xA577B0}
bad = {k: hex(classes.u32(vt[k] + 8) or 0) for k, a in UPDATES.items() if classes.u32(vt[k] + 8) != a}
check("vtable slot 2 of the 16 implemented behaviors is the cited update function", not bad, str(bad))
src = "".join(open(f"{CRATE}/src/{f}").read() for f in ("behaviors.rs", "blender.rs", "noise.rs"))
check("every cited update address appears in the Rust sources", all(f"{a:#x}" in src for a in UPDATES.values()))
BLEND = {"CameraBlender": (0xC57C10, 0xA73C80), "NonLinearBlender": (0xC722D0, 0xB2D260), "OrbitalBlender": (0xC72290, 0xB2CD00)}
check("blender vtable slot 1 = blend function", all(classes.u32(v + 4) == f for v, f in BLEND.values()),
      str({k: hex(classes.u32(v + 4)) for k, (v, f) in BLEND.items()}))


SIZES = {int(x[0], 16): int(x[2]) for x in classes.tsv("functions.tsv") if re.fullmatch("[0-9a-f]+", x[0])}


def code(a):
    return [(i.address, i.mnemonic, i.op_str) for i in cs.disasm(classes.rd(a, SIZES.get(a, 0x300)), a)]


def f32at(a):
    b = classes.rd(a, 4)
    return struct.unpack("<f", b)[0] if len(b) == 4 else None


def consts(a):
    """(float constants loaded from absolute addresses, integer immediates) of the function at a."""
    fl, im = set(), set()
    for _, mn, op in code(a):
        for m in re.finditer(r"ptr \[(0x[0-9a-f]+)\]", op):
            v = f32at(int(m.group(1), 16))
            if v is not None and mn in ("fmul", "fadd", "fld", "mulss", "addss", "movss", "divss", "subss", "comiss", "fsub", "fdiv", "fsubr"):
                fl.add(round(v, 6))
        for m in re.finditer(r"(?<![\w\[+])(0x[0-9a-f]+)\b", op):
            im.add(int(m.group(1), 16))
    return fl, im


def has(a, floats=(), ints=()):
    fl, im = consts(a)
    return all(round(f, 6) in fl for f in floats) and all(i in im for i in ints)


check("seeded tap hash 0xa74df0 uses 0x653, 0x3f5, 0xec4d, 0x131071f, 0x2df722f3", has(0xA74DF0, ints=(0x653, 0x3F5, 0xEC4D, 0x131071F, 0x2DF722F3)))
check("unseeded tap hash 0x57a140 uses 0x3d73, 0xc0ae5, 0x2df722f3", has(0x57A140, ints=(0x3D73, 0xC0AE5, 0x2DF722F3)))
check("tap hash scale constants at 0xbd3384 (float) and 0xc57cc8 (double) are 2^-30",
      f32at(0xBD3384) == 2.0 ** -30 and struct.unpack("<d", classes.rd(0xC57CC8, 8))[0] == 2.0 ** -30)
check("the smoothing weights 0.5 and 0.25 are at 0xba0ec4 and 0xc6fe50", f32at(0xBA0EC4) == 0.5 and f32at(0xC6FE50) == 0.25)
check("Shake update 0xa57410 uses 60.0, 0.01, 100.0, 20.0, 40.0", has(0xA57410, floats=(60.0, 0.01, 100.0, 20.0, 40.0)), str(sorted(consts(0xA57410)[0])))
check("ZoomLinear update 0xa5c360 uses degrees-to-radians (0.017453292) and the 0.75 ratio", has(0xA5C360, floats=(0.017453, 0.75)), str(sorted(consts(0xA5C360)[0])))
seq = [m for _, m, _ in code(0xA607C0)]
check("ClipPlane update 0xa607c0: comiss against 0.2 then jbe (near = max(Near, 0.2))",
      has(0xA607C0, floats=(0.2,)) and any(seq[i] == "comiss" and "jbe" in seq[i + 1:i + 4] for i in range(len(seq))), str(seq))
check("zoom-corrected rotation noise 0xa61670: tan(fov * 0.5) / tan(0.575) (double at 0xc17a80)",
      has(0xA61670, floats=(0.5,)) and abs(struct.unpack("<d", classes.rd(0xC17A80, 8))[0] - 0.575) < 1e-6 and [m for _, m, _ in code(0xA61670)].count("fptan") == 2)
check("non-linear blend 0xb2d260: fsin with pi and 0.5", any(m == "fsin" for _, m, _ in code(0xB2D260)) and has(0xB2D260, floats=(0.5, 3.141593, 1.0)))


def setter_offsets(a):
    """{parameter name: store displacement} read from a setter that compares names with 0xadf140."""
    out, last = {}, None
    for _, mn, op in code(a):
        m = re.match(r"(0x[0-9a-f]+)$", op) if mn == "push" else None
        if m:
            s = classes.literal(int(m.group(1), 16))
            if s:
                last = s
        st = re.match(r"(?:dword|byte) ptr \[e[a-z]{2} \+ (0x[0-9a-f]+)\], (?:xmm\d|e[a-z]{2}|[a-d]l)$", op) if mn in ("mov", "movss") else None
        if st and last:
            out.setdefault(last, int(st.group(1), 16))
            last = None
    return out


SETTERS = {
    0xA779D0: {"RollAngle": 0x4C},
    0xA78500: {"ZoomAmount": 0x4C},
    0xA78530: {"StartTime": 0x4C, "EndTime": 0x50, "FoVStart": 0x54, "FoVEnd": 0x58},
    0xA77940: {"Frequency": 0x4C, "Amplitude": 0x50, "Persistence": 0x54},
    0xA779B0: {"NumberOfOctaves": 0x58},
    0xA772A0: {"Frequency": 0x4C, "Amplitude.x": 0x50, "Amplitude.y": 0x54, "Amplitude.z": 0x58, "Roughness": 0x60, "Lacunarity": 0x64},
    0xA77260: {"Octaves": 0x68, "Seed": 0x6C},
    0xA77240: {"ZoomCorrected": 0x70},
    0xB2DB80: {"Octaves": 0x7C, "Seed": 0x80},
    0xA77400: {"ScaleFrequency": 0x5C, "ZoomCorrected": 0x84},
    0xA770E0: {"StartTime": 0x4C, "StartScale": 0x50, "EndTime": 0x54, "EndScale": 0x58, "Frequency": 0x60, "Amplitude.x": 0x64,
               "Amplitude.y": 0x68, "Amplitude.z": 0x6C, "Roughness": 0x74, "Lacunarity": 0x78},
    0xA76B00: {"Direction.x": 0x50, "Direction.y": 0x54, "Direction.z": 0x58, "Speed": 0x60, "MaxDistance": 0x64},
    0xA761B0: {"Near": 0x4C, "Far": 0x50},
    0xA76340: {"CameraTimeMultiplier": 0x4C, "GameTimeDuration": 0x50},
    0xA76310: {"ContinueAfterGameDuration": 0xC4},
    0xA764C0: {"PosOnSpline": 0x54, "TimeToTraverse": 0x5C},
    0xA76460: {"UsePosOnSpline": 0x50, "Animate": 0x58},
    0xA780A0: {"Mass": 0x54, "Damping": 0x58, "Stiffness": 0x5C},
    0xA77BE0: {"PositionAmplitude.x": 0x4C, "StartTime": 0x90, "EndTime": 0x94, "StartDistance": 0x9C, "MaxShakeDistance": 0xA0},
    0xA77B00: {"TimeBasedShake": 0x8C, "TimeBasedShakeFalloff": 0x8D, "ProximityShake": 0x98},
}
for fn, exp in SETTERS.items():
    got = setter_offsets(fn)
    check(f"setter {fn:#x} stores " + ", ".join(f"{k}@{v:#x}" for k, v in exp.items()), all(got.get(k) == v for k, v in exp.items()), str(got))

# data figures
kn = json.load(open(ROOT + "/analysis/camera-knowledge.json"))["crashmode"]
tests = open(CRATE + "/tests/camera.rs").read()
styles = dict(kn["primary_styles"])
check("the Rust CrashMode test asserts the measured figures (28 scenarios, 64 enabled shots, 25 rewinds, 15 Tumble Cam)",
      kn["scenarios"] == 28 and kn["active_plans"] == 64 and kn["rewind_plans"] == 25 and styles.get("Tumble Cam") == 15
      and all(s in tests for s in ("len(), 28", "len(), 64", "count(), 25", "tumble, 15")), str((kn["scenarios"], kn["active_plans"], kn["rewind_plans"])))

# crate hygiene and build
check("#![forbid(unsafe_code)] at the crate root", open(CRATE + "/src/lib.rs").read().startswith("#![forbid(unsafe_code)]"))
check("no file I/O in the library", not re.search(r"std::(fs|io|net)\b", "".join(open(f"{CRATE}/src/{f}").read() for f in os.listdir(CRATE + "/src"))))
env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", ROOT + "/ss/target")
env.setdefault("CARGO_BUILD_JOBS", "2")


def cargo(*args):
    """Runs cargo in the ss workspace; when another agent's unfinished crate breaks workspace loading, retries in an
    isolated one-member workspace (the crate depends on nothing)."""
    for _ in range(3):
        r = subprocess.run(["cargo", *args], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
        if "failed to load manifest" not in r.stderr:
            return r
        time.sleep(10)
    iso = tempfile.mkdtemp(prefix="ss-camera-iso-")
    open(iso + "/Cargo.toml", "w").write('[workspace]\nresolver = "3"\nmembers = ["ss-camera"]\n[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n')
    os.symlink(CRATE, iso + "/ss-camera")
    print("note: ss workspace does not load, using an isolated workspace")
    return subprocess.run(["cargo", *args], cwd=iso, env=env, capture_output=True, text=True)


r = cargo("test", "-q", "-p", "ss-camera")
check("cargo test -p ss-camera passes", r.returncode == 0, (r.stdout + r.stderr)[-300:].replace("\n", " "))
r = cargo("check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-camera")
check("ss-camera builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:].replace("\n", " "))
done()
